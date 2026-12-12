'use strict';
const fs = require('fs');
const path = require('path');
const { keyOf, planGroups } = require('./plan');

const { SUFFIX, stagingName, parseOverrides, modExists } = require('../../lib/install');
const X = require('../../lib/extract');

function findReport(docs) { return docs.find(d => d && !Array.isArray(d) && typeof d.matched === 'number'); }

/**
 * Builds the no-impact mod from the game's CURRENT files: every selected Niagara system gets QualityLevelMask = 0
 * (the same edit as the original mod, which `mods overrides --values` showed on every emitter).
 *   ctx: { cli, selectedPaths, allSystems, modName, keepBackup, backupDir, verify, obfuscate, pathOf, emit(evt), cancelled() }
 */
async function build(ctx) {
  const { cli, emit, cancelled } = ctx;
  const log = (line, level = '') => emit({ type: 'log', line, level });
  const final = ctx.modName, stage = stagingName(final);
  const dropStage = async () => { try { if (await modExists(cli, stage)) { const d = await cli.run(['mods', 'delete', stage]); log(d.error ? `could not remove the unfinished build ${stage}: ${d.error}` : `The unfinished build ${stage} was removed from ~mods.`, d.error ? 'warn' : 'dim'); } } catch (_) { /* nothing more to do */ } };
  const result = { ok: false, swept: 0, edits: 0, failed: [], untouched: 0, stage, final, verified: null, steps: 0 };
  if (!SUFFIX.test(final)) throw new Error('The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.');
  if (!ctx.selectedPaths.length) throw new Error('Nothing is selected.');

  const groups = planGroups(ctx.selectedPaths, ctx.allSystems);
  const total = groups.length; let done = 0;
  log(`Building ${final}: ${ctx.selectedPaths.length} effects in ${total} sweep(s) from the game's current files`);
  log('Mappings: ' + (cli.usmap ? require('path').basename(cli.usmap) : 'none set') + (cli.usmap && !require('fs').existsSync(cli.usmap) ? '  (FILE NOT FOUND)' : ''));

  if (await modExists(cli, stage)) { log(`removing leftover build folder ${stage}`, 'dim'); const d = await cli.run(['mods', 'delete', stage]); if (d.error) throw new Error('Could not remove the old build mod: ' + d.error); }
  const expectedAll = new Set(ctx.selectedPaths.map(keyOf));
  const sweepArgs = (filter, extra = []) => ['asset', 'sweep', 'game', '--filter', filter, '--class', 'NiagaraSystem', '--set', 'QualityLevelMask=0', '--into', stage, ...extra];

  // One group -> its own result object, so groups can run side by side and be merged in plan order.
  const newPart = () => ({ swept: 0, untouched: 0, edits: 0, failed: [], logs: [] });
  async function runSweep(g, P) {
    const plog = (line, level = '') => P.logs.push([line, level]);
    if (g.kind === 'dir' && g.expect.length > 1) {                    // a folder sweep is dry-run first; it must touch only selected systems
      const dry = await cli.run(sweepArgs(g.filter, ['--dry-run']), { json: true });
      const rep = findReport(dry.docs);
      const unexpected = rep ? rep.changed.map(c => keyOf(c.entry)).filter(k => !expectedAll.has(k)) : null;
      if (!rep || unexpected.length) {
        plog(`${g.filter}: ${rep ? unexpected.length + ' unselected system(s) would change' : 'dry run failed (' + dry.error + ')'} - sweeping its ${g.expect.length} files one by one`, 'warn');
        for (const k of g.expect) { if (cancelled()) return; await runSweep({ kind: 'file', filter: ctx.pathOf(k), expect: [k] }, P); }
        return;
      }
    }
    const r = await cli.run(sweepArgs(g.filter), { json: true });
    const rep = findReport(r.docs);
    { const w = /warning: reading without mappings: ([^\r\n]*)/.exec(String(r.err || '')); if (w && !P.warned) { P.warned = true; plog('rivals-cli could not load the .usmap: ' + w[1] + ' (Settings > .usmap mappings shows which file is used)', 'err'); } }
    if (!rep) { P.failed.push({ entry: g.filter, reason: r.error || 'no report' }); plog(`FAILED ${g.filter}: ${r.error || 'no report'}`, 'err'); return; }
    P.swept += rep.changed.length; P.untouched += rep.untouched || 0;
    P.edits += rep.changed.reduce((n, c) => n + (c.changes || []).length, 0);
    for (const f of rep.failed || []) { P.failed.push(f); plog(`FAILED ${f.entry}: ${f.reason}`, 'err'); }
    if (r.error && !(rep.failed || []).length) { P.failed.push({ entry: g.filter, reason: r.error }); plog(`FAILED ${g.filter}: ${r.error}`, 'err'); }
    if (g.kind === 'file' && rep.changed.length === 0 && !(rep.failed || []).length) (P.nochange = P.nochange || []).push(g.filter.split('/').pop());
  }
  const merge = P => { for (const [l, lv] of P.logs) log(l, lv); result.swept += P.swept; result.untouched += P.untouched; result.edits += P.edits; result.failed.push(...P.failed); (result.nochange = result.nochange || []).push(...(P.nochange || [])); };
  const labelOf = g => g.kind === 'dir' ? g.filter.split('/').slice(-3, -1).join('/') : g.filter.split('/').pop();
  const tooManyFailed = () => { if (result.failed.length > 5 && result.swept === 0) throw new Error('The first sweeps all failed: ' + result.failed[0].reason); };
  const cancelNote = () => { log('Cancelled. The partly built mod "' + stage + '" is left in ~mods; the next build removes it.', 'warn'); result.cancelled = true; return result; };

  // Sweeps run one at a time, in every Speed setting: each one adds to the same build mod, and rivals-cli reads what the mod already holds,
  // so two at once corrupt it ("failed to fill whole buffer").
  {
    for (const g of groups) {
      if (cancelled()) return cancelNote();
      const P = newPart(); await runSweep(g, P); merge(P);
      done++; emit({ type: 'progress', done, total, label: labelOf(g) });
      tooManyFailed();
    }
  }
  if (result.nochange && result.nochange.length) log(`${result.nochange.length} effect file(s) hold no QualityLevelMask to change (nothing to do for them): ${result.nochange.slice(0, 4).join(', ')}${result.nochange.length > 4 ? ', ...' : ''}`, 'dim');
  log(`Swept ${result.swept} system(s), ${result.edits} value(s) set to 0`, result.failed.length ? 'warn' : 'ok');
  if (result.failed.length) { log(`${result.failed.length} package(s) failed - the finished mod was NOT installed. Fix the errors above or deselect those effects.`, 'err'); return result; }

  if (!result.edits) { log('Nothing was changed, so no mod was made. Either these effects already have no quality mask to remove, or the game files could not be read the way they used to (check the Mappings line above: it should be the newest .usmap).', 'warn'); return result; }

  if (ctx.obfuscate) {                      // obfuscate the container the way the game's own are (README: mods convert --obfuscate)
    log('Obfuscating the mod...');
    // the step moves the mod's .ucas; Windows refuses while something else holds it open (os error 32: the game, an antivirus scan, a file indexer), so it is tried again a few times
    let c, doc, one, tries = 0;
    for (;;) {
      c = await cli.run(['mods', 'convert', stage, '--format', 'iostore', '--obfuscate'], { json: true });
      doc = c.docs.find(d => d && Array.isArray(d.results)); one = doc && doc.results[0];
      const why = String((one && one.error) || c.error || '');
      if ((one && one.ok) || !/os error 32|being used by another process|sharing violation/i.test(why) || ++tries > 6 || cancelled()) break;
      log(`The mod file is in use by another program - trying again (${tries}/6)...`, 'warn');
      await new Promise(r => setTimeout(r, 1500 * tries));
    }
    if (!one || !one.ok) {
      const why = (one && one.error) || c.error || 'no result';
      log('obfuscation failed: ' + why + ' - the finished mod was NOT installed.', 'err');
      if (/os error 32|another process/i.test(String(why))) log('Close Marvel Rivals (and the launcher) and let any antivirus scan finish, or exclude the game\'s ~mods folder from it, then build again.', 'warn');
      result.obfuscated = false; return result;
    }
    result.obfuscated = !!(one.report && one.report.obfuscated);
    if (!result.obfuscated) { log('obfuscation did not apply - the finished mod was NOT installed.', 'err'); return result; }
    log('mod obfuscated', 'ok');
  }

  if (ctx.verify) {
    log('Checking the new mod against the game...');
    const o = await cli.run(['mods', 'overrides', stage]);
    if (o.error && !o.out) { log('verify: ' + o.error, 'warn'); }
    else {
      const v = parseOverrides(o.out); result.verified = v;
      if (v.other.length) { log(`verify: ${v.other.length} package(s) do not match the game's layout`, 'err'); v.other.slice(0, 10).forEach(x => log(`  ${x.pkg}: ${x.verdict}`, 'err')); }
      else log(`verify: all ${v.matching} package(s) match the game's current layout`, 'ok');
      if (v.packages && v.packages !== result.swept) log(`note: the mod holds ${v.packages} package(s) but ${result.swept} were swept`, 'warn');
    }
    if (result.verified && result.verified.other.length) { log('The finished mod was NOT installed because of the layout mismatches above.', 'err'); return result; }
  }

  // install: keep the old mod until the new one is complete, then swap
  if (await modExists(cli, final)) {
    if (ctx.keepBackup && ctx.backupDir) {
      fs.mkdirSync(ctx.backupDir, { recursive: true });
      const b = await cli.run(['mods', 'copy', final, '--to', ctx.backupDir + path.sep, '--overwrite']);   // an older backup of the same mod is replaced by this newer one
      if (b.error) { log('backup failed: ' + b.error + ' - the old mod was left in place', 'err'); await dropStage(); return result; }
      log('old mod backed up to ' + ctx.backupDir, 'dim');
    }
    const d = await cli.run(['mods', 'delete', final]);
    if (d.error) { log('could not remove the old mod: ' + d.error, 'err'); await dropStage(); return result; }
  }
  const rn = await cli.run(['mods', 'rename', stage, '--to', final]);
  if (rn.error) { log(`rename failed: ${rn.error}. The new mod is installed as "${stage}".`, 'err'); result.final = stage; result.ok = true; return result; }
  log(`Installed ${final}`, 'ok'); result.ok = true;
  if (ctx.obfuscate) {                      // the rename rebuilds the container; confirm it kept its obfuscation
    const l = await cli.run(['mods', 'list'], { json: true });
    const lib = l.docs.find(d => d && Array.isArray(d.mods)); const m = lib && lib.mods.find(x => String(x.display_name || '').replace(/\.pak$/i, '') === final);
    if (m) { result.confirmedObfuscated = !!m.obfuscated; log(m.obfuscated ? 'confirmed: the installed mod is obfuscated' : 'warning: the installed mod is NOT obfuscated', m.obfuscated ? 'ok' : 'warn'); }
    else log('note: could not confirm obfuscation from the mod list', 'warn');
  }
  return result;
}

module.exports = { build, parseOverrides, stagingName, modExists };
