'use strict';
const fs = require('fs');
const path = require('path');
const { keyOf, checkChange, checkValueLine, numericBools, KINDS } = require('./plan');
const { SUFFIX, stagingName, parseOverrides, modExists, waivable, logCheckProblems } = require('../../lib/install');

const findReport = docs => docs.find(d => d && !Array.isArray(d) && typeof d.matched === 'number');
const changeText = c => (typeof c === 'string' ? c : c && (c.text || c.change || c.description || [c.name || c.path, c.from !== undefined ? c.from : c.old, '->', c.to !== undefined ? c.to : c.new].join(' ')));

/**
 * Builds the No Shake mod from the game's CURRENT files and installs it only when every check passes.
 *   ctx: { cli, sweeps, modName, keepBackup, backupDir, verify, obfuscate, dryRun, emit(evt), cancelled() }
 * -> { ok, installed, dryRun, swept, perAbility:{key:n}, failed:[], unparsed, violations:[], extra:[], emptyAbilities:[], keys:[], stage, final }
 * ok=false means nothing was installed and the previous mod (if any) is untouched.
 */
async function build(ctx) {
  const { cli, emit, cancelled } = ctx;
  const log = (line, level = '') => emit({ type: 'log', line, level });
  const final = ctx.modName, stage = stagingName(final);
  const dropStage = async () => { try { if (await modExists(cli, stage)) { const d = await cli.run(['mods', 'delete', stage]); log(d.error ? `could not remove the unfinished build ${stage}: ${d.error}` : `The unfinished build ${stage} was removed from ~mods.`, d.error ? 'warn' : 'dim'); } } catch (_) { /* nothing more to do */ } };
  const R = { ok: false, installed: false, dryRun: !!ctx.dryRun, swept: 0, perAbility: {}, failed: [], unparsed: 0, violations: [], extra: [], emptyAbilities: [], keys: [], stage, final, verified: null };
  if (!SUFFIX.test(final)) throw new Error('The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.');
  if (!ctx.sweeps.length) throw new Error('Nothing is switched on.');

  if (!ctx.dryRun && await modExists(cli, stage)) { log(`removing leftover build ${stage}`, 'dim'); const d = await cli.run(['mods', 'delete', stage]); if (d.error) throw new Error('Could not remove the old build mod: ' + d.error); }
  const mont = new Set((ctx.montageKeys || []).map(k => String(k).split('/').pop().toLowerCase()));
  if (ctx.seedDir && !ctx.dryRun) {                         // single mod: the zeroed montages go in first, the sweeps then add their packages to the same mod
    log(`Putting ${mont.size} animation montage(s) into ${stage}...`);
    const pk = await cli.run(['mods', 'pack', ctx.seedDir, '--to', stage, '--overwrite']);
    if (pk.error) { const e = new Error('could not pack the montages: ' + pk.error); e.seed = true; throw e; }
  }
  const total = ctx.sweeps.length; let done = 0; const seen = new Set();
  log(`${ctx.dryRun ? 'Preview of' : 'Building'} ${final}: ${total} sweep(s) over ${new Set(ctx.sweeps.map(s => s.ability)).size} abilities, read from the game's current files`);

  const args = (s, sets, extra = []) => ['asset', 'sweep', 'game', '--filter', s.filter, '--class', s.cls, ...sets.flatMap(x => ['--set', x]), ...(ctx.dryRun ? ['--dry-run'] : ['--into', stage]), ...extra];
  // One sweep -> its own result object (nothing shared is touched), so sweeps can run side by side and be merged in plan order.
  async function sweepOne(s) {
    const P = { failed: [], swept: 0, perAbility: {}, keys: [], extra: [], violations: [], unparsed: 0, logs: [] };
    const plog = (line, level = '') => P.logs.push([line, level]);
    let r = await cli.run(args(s, s.sets), { json: true }); let rep = findReport(r.docs);
    const boolSweep = s.sets.some(x => /=false$/i.test(x));
    if (boolSweep && (!rep || (rep.failed || []).length) && !cancelled()) {       // a CLI that wants 0/1 for a bool
      const r2 = await cli.run(args(s, numericBools(s.sets)), { json: true }); const rep2 = findReport(r2.docs);
      if (rep2 && !(rep2.failed || []).length) { r = r2; rep = rep2; plog(`${s.filter}: this rivals-cli takes bools as 0/1 - used that`, 'dim'); }
    }
    if (!rep) { P.failed.push({ entry: s.filter, reason: r.error || 'no report' }); plog(`FAILED ${s.filter} (${s.cls}): ${r.error || 'no report'}`, 'err'); return P; }
    for (const f of rep.failed || []) { P.failed.push(f); plog(`FAILED ${f.entry}: ${f.reason}`, 'err'); }
    if (r.error && !(rep.failed || []).length) { P.failed.push({ entry: s.filter, reason: r.error }); plog(`FAILED ${s.filter}: ${r.error}`, 'err'); }
    const expect = new Set(s.expect);
    for (const c of rep.changed || []) {
      const k = keyOf(c.entry); P.swept++; P.perAbility[s.ability] = (P.perAbility[s.ability] || 0) + 1; P.keys.push(k);
      if (!expect.has(k)) P.extra.push(k);                                       // a package of the right class the file-name rule did not predict
      for (const ch of c.changes || []) {
        const v = checkChange(changeText(ch), s.kind);
        if (!v.parsed) P.unparsed++;
        else if (!v.ok) P.violations.push(`${c.entry}: ${changeText(ch)}`);
      }
    }
    return P;
  }
  function merge(P) {
    for (const [l, lv] of P.logs) log(l, lv);
    R.failed.push(...P.failed); R.swept += P.swept; R.unparsed += P.unparsed; R.keys.push(...P.keys); R.extra.push(...P.extra); R.violations.push(...P.violations);
    for (const [k, n] of Object.entries(P.perAbility)) R.perAbility[k] = (R.perAbility[k] || 0) + n;
    for (const k of P.keys) seen.add(k);
  }
  const label = s => `${s.hero} ${s.ability.split('/')[1]} ${KINDS[s.kind].label}`;
  const tooManyFailed = () => { if (R.failed.length > 5 && R.swept === 0) throw new Error('The first sweeps all failed: ' + R.failed[0].reason); };

  // Sweeps run one at a time, in every Speed setting: each one adds to the same build mod, and rivals-cli reads what the mod already holds,
  // so two at once corrupt it ("failed to fill whole buffer").
  {
    for (const s of ctx.sweeps) {
      if (cancelled()) { log('Cancelled. Nothing was installed.', 'warn'); R.cancelled = true; return R; }
      merge(await sweepOne(s));
      done++; emit({ type: 'progress', done, total, label: label(s) });
      tooManyFailed();
    }
  }
  R.keys = [...new Set(R.keys)];
  for (const s of ctx.sweeps) if (!R.perAbility[s.ability] && !R.emptyAbilities.includes(s.ability)) R.emptyAbilities.push(s.ability);
  log(`${ctx.dryRun ? 'Would change' : 'Changed'} ${R.swept} package(s) in ${Object.keys(R.perAbility).length} ability folder(s)`, R.failed.length ? 'warn' : 'ok');
  if (R.extra.length) log(`${R.extra.length} package(s) held a camera shake/interp the name rule did not list - they were included (same class)`, 'dim');
  if (R.emptyAbilities.length) log(`note: nothing to change for ${R.emptyAbilities.length} ability folder(s) (${R.emptyAbilities.slice(0, 6).join(', ')}${R.emptyAbilities.length > 6 ? '...' : ''}) - the game may have renamed or reworked them`, 'warn');
  if (R.unparsed) log(`note: ${R.unparsed} change line(s) are in a format this app does not recognise - they are covered by the later checks only`, 'warn');
  if (R.violations.length) { log(`${R.violations.length} change(s) touch something other than the shake values - the mod was NOT installed:`, 'err'); R.violations.slice(0, 8).forEach(v => log('  ' + v, 'err')); return R; }
  if (R.failed.length) { log(`${R.failed.length} package(s) failed - the mod was NOT installed. Nothing was replaced.`, 'err'); return R; }
  if (!R.swept) { log('No camera shake or interp package was changed - the mod was NOT installed. (The game may have moved its camera files.)', 'err'); return R; }
  if (ctx.dryRun) { R.ok = true; return R; }

  if (ctx.obfuscate) {
    log('Obfuscating the mod...');
    const c = await cli.run(['mods', 'convert', stage, '--format', 'iostore', '--obfuscate'], { json: true });
    const doc = c.docs.find(d => d && Array.isArray(d.results)); const one = doc && doc.results[0];
    if (!one || !one.ok) { log('obfuscation failed: ' + ((one && one.error) || c.error || 'no result') + ' - the mod was NOT installed.', 'err'); return R; }
    if (!(one.report && one.report.obfuscated)) { log('obfuscation did not apply - the mod was NOT installed.', 'err'); return R; }
    log('mod obfuscated', 'ok'); R.obfuscated = true;
  }

  if (ctx.verify) {
    log('Checking the new mod (mods check)...');
    const c = await cli.run(['mods', 'check', stage]);
    if (c.code !== 0) {
      log('check failed: ' + c.error, 'err');
      const shown = logCheckProblems(log, c.out); if (!shown.length) String(c.out || '').split(/\r?\n/).filter(Boolean).slice(-10).forEach(l => log('  ' + l, 'err'));
      if (mont.size && waivable(c.out).ok) log('Only checks about the package contents flag it. Going on: the layout check below must show every package as the game has it, with only the shake values and montage camera curves different.', 'warn');
      else { log('The mod was NOT installed.', 'err'); await dropStage(); return R; }
    } else
    log('check: every package reads back and every import resolves', 'ok');
    log("Comparing with the game's current layout (mods overrides)...");
    const o = await cli.run(['mods', 'overrides', stage]);
    if (o.error && !o.out) { log('verify: ' + o.error + ' - the mod was NOT installed.', 'err'); return R; }
    const v = parseOverrides(o.out); R.verified = v;
    if (v.other.length) { log(`verify: ${v.other.length} package(s) do not match the game's layout - the mod was NOT installed:`, 'err'); v.other.slice(0, 10).forEach(x => log(`  ${x.pkg}: ${x.verdict}`, 'err')); return R; }
    let curMontage = false;                                  // value lines under a montage package are the zeroed camera curves: expected
    const bad = String(o.out || '').split(/\r?\n/).map(l => {
      if (/^ {2}\S.*\(\w+/.test(l) && /\.(uasset|umap)\b/i.test(l)) { const nm = l.trim().split('  (')[0].split('/').pop().replace(/\.(uasset|umap)$/i, '').toLowerCase(); curMontage = mont.has(nm); return null; }
      return curMontage ? null : checkValueLine(l);
    }).filter(x => x && !x.ok);
    if (bad.length) { log(`verify: ${bad.length} value(s) outside the shake settings changed (${[...new Set(bad.map(b => b.prop))].slice(0, 5).join(', ')}) - the mod was NOT installed.`, 'err'); return R; }
    log(`verify: all ${v.matching} package(s) match the game's layout and only shake values${mont.size ? ' / montage camera curves' : ''} differ`, 'ok');
    if (v.packages && v.packages !== R.swept + mont.size) log(`note: the mod holds ${v.packages} package(s) but ${R.swept + mont.size} were changed`, 'warn');
  } else log('Verification is switched off in Settings', 'dim');

  if (await modExists(cli, final)) {                        // keep the old mod until the new one is complete, then swap
    if (ctx.keepBackup && ctx.backupDir) {
      fs.mkdirSync(ctx.backupDir, { recursive: true });
      const b = await cli.run(['mods', 'copy', final, '--to', ctx.backupDir + path.sep, '--overwrite']);   // an older backup of the same mod is replaced by this newer one
      if (b.error) { log('backup failed: ' + b.error + ' - the old mod was left in place', 'err'); await dropStage(); return R; }
      log('old mod backed up to ' + ctx.backupDir, 'dim');
    }
    const d = await cli.run(['mods', 'delete', final]);
    if (d.error) { log('could not remove the old mod: ' + d.error, 'err'); await dropStage(); return R; }
  }
  const rn = await cli.run(['mods', 'rename', stage, '--to', final]);
  if (rn.error) { log(`rename failed: ${rn.error}. The new mod is installed as "${stage}".`, 'err'); R.final = stage; R.ok = true; R.installed = true; return R; }
  log(`Installed ${final}`, 'ok'); R.ok = true; R.installed = true;
  if (ctx.obfuscate) {
    const l = await cli.run(['mods', 'list'], { json: true });
    const lib = l.docs.find(d => d && Array.isArray(d.mods)); const m = lib && lib.mods.find(x => String(x.display_name || '').replace(/\.pak$/i, '') === final);
    if (m) log(m.obfuscated ? 'confirmed: the installed mod is obfuscated' : 'warning: the installed mod is NOT obfuscated', m.obfuscated ? 'ok' : 'warn');
  }
  return R;
}

module.exports = { build };
