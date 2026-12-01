'use strict';
/**
 * No Impact - Edit: switch effects of the INSTALLED No Impact mod on or off without a rebuild.
 *   on  = the package is in the mod with QualityLevelMask 0 (what the build does)
 *   off = the package is taken out of the mod (`asset revert`), so the game's own effect loads again
 * An effect switched off here is remembered (per mod) so it can be switched on again: it is swept from the game's files into the mod.
 * No `mods check` runs: the packages are only copied, reverted or swept the same way the build does it, and the old mod is backed up.
 */
const fs = require('fs');
const path = require('path');
const P = require('./plan');
const { stagingName, SUFFIX, modExists } = require('../../lib/install');
const NS = require('../noshake/edit');

const isZero = v => /^-?0+(\.0+)?(e[+-]?\d+)?$/i.test(String(v).trim());
const abilityOf = p => { const m = /\/(\d{6})\//.exec(p) || /\/NS_(\d{6})_/i.exec(p); return m ? m[1] : ''; };

/** `mods overrides MOD --values` text -> [{path, name, hero, ability, area, on, values:[game->here]}] (Niagara systems only) */
function parse(text) {
  return NS.parseModOverrides(text).filter(it => /^NiagaraSystem$/i.test(it.cls) || P.isSystemName(it.path)).map(it => {
    const q = it.changes.filter(c => /QualityLevelMask/i.test(c.prop));
    return { path: it.path, name: it.name, hero: P.heroOf(it.path) || NS.modHero(it.path), ability: abilityOf(it.path), area: P.areaOf(it.path), cb: /_CB$/i.test(it.name),
      on: q.length > 0 ? q.every(c => isZero(c.here)) : true,                      // no listed value: still part of the mod
      masks: q.map(c => c.game + ' > ' + c.here), partial: q.length > 0 && !q.every(c => isZero(c.here)) && q.some(c => isZero(c.here)) };
  });
}

const offFile = dir => path.join(dir, 'ni-edit-off.json');
function readOff(dir) { try { return JSON.parse(fs.readFileSync(offFile(dir), 'utf8')) || {}; } catch { return {}; } }
function writeOff(dir, o) { try { fs.mkdirSync(dir, { recursive: true }); fs.writeFileSync(offFile(dir), JSON.stringify(o)); } catch { /* not remembered */ } }

/** the mod's packages plus the ones an earlier edit switched off: [{..., on, gone}] */
async function loadMod(cli, mod, dir) {
  const r = await cli.run(['mods', 'overrides', mod, '--values']);
  if (r.error && !r.out) throw new Error('rivals-cli: ' + r.error);
  const items = parse(r.out); const have = new Set(items.map(i => P.keyOf(i.path)));
  for (const p of (readOff(dir)[mod] || [])) {
    if (have.has(P.keyOf(p))) continue;
    items.push({ path: P.withExt(p), name: P.baseName(p), hero: P.heroOf(p), ability: abilityOf(p), area: P.areaOf(p), cb: /_CB$/i.test(p), on: false, gone: true, masks: [] });
  }
  return items;
}

/**
 * ctx = { cli, dir, mod, on:[path], off:[path], keepBackup, backupDir, emit, cancelled }
 * -> { ok, switchedOn, switchedOff, failed:[{path,reason}] }
 */
async function applyStaged(ctx) {
  const { cli, emit } = ctx, log = (l, lv = '') => emit({ type: 'log', line: l, level: lv });
  const R = { ok: false, switchedOn: 0, switchedOff: 0, failed: [] };
  if (!SUFFIX.test(ctx.mod)) throw new Error('The mod name must end with _<number>_P.');
  const on = [...new Set(ctx.on || [])], off = [...new Set(ctx.off || [])];
  if (!on.length && !off.length) { log('Nothing to change.', 'warn'); return R; }
  const stage = stagingName(ctx.mod), t0 = Date.now();
  if (await modExists(cli, stage)) { const d = await cli.run(['mods', 'delete', stage]); if (d.error) throw new Error('Could not remove the leftover copy ' + stage + ': ' + d.error); }
  const orig = await cli.run(['mods', 'list'], { json: true }); const lib = orig.docs.find(d => d && Array.isArray(d.mods));
  const wasObf = !!(lib && lib.mods.find(m => String(m.display_name || '').replace(/\.pak$/i, '') === ctx.mod && m.obfuscated));
  log(`Making a working copy of ${ctx.mod}...`);
  const cp = await cli.run(['mods', 'copy', ctx.mod, '--to', stage, '--overwrite']); if (cp.error) throw new Error('Could not copy the mod: ' + cp.error);
  const cleanup = async () => { if (await modExists(cli, stage)) await cli.run(['mods', 'delete', stage]); };
  for (const p of off) {
    if (ctx.cancelled && ctx.cancelled()) { log('Cancelled. The installed mod was not changed.', 'warn'); await cleanup(); R.cancelled = true; return R; }
    const r = await cli.run(['asset', 'revert', P.withExt(p), '--from', stage]);
    if (r.error) { R.failed.push({ path: p, reason: r.error }); log(`FAILED ${P.baseName(p)}: ${r.error}`, 'err'); } else R.switchedOff++;
  }
  for (const p of on) {
    if (ctx.cancelled && ctx.cancelled()) { log('Cancelled. The installed mod was not changed.', 'warn'); await cleanup(); R.cancelled = true; return R; }
    const r = await cli.run(['asset', 'sweep', 'game', '--filter', P.withExt(p), '--class', 'NiagaraSystem', '--set', 'QualityLevelMask=0', '--into', stage], { json: true });
    const rep = r.docs.find(d => d && !Array.isArray(d) && typeof d.matched === 'number');
    if (!rep || (rep.failed || []).length || !rep.changed.length) { const why = (rep && rep.failed && rep.failed[0] && rep.failed[0].reason) || r.error || 'nothing changed'; R.failed.push({ path: p, reason: why }); log(`FAILED ${P.baseName(p)}: ${why}`, 'err'); } else R.switchedOn++;
  }
  if (R.failed.length) { log(`${R.failed.length} change(s) failed - the installed mod was NOT changed.`, 'err'); await cleanup(); return R; }
  if (!(await modExists(cli, stage))) { log('Every effect was switched off, so the mod is empty. It was removed.', 'warn'); const d = await cli.run(['mods', 'delete', ctx.mod]); R.ok = !d.error; R.emptied = true; return R; }
  if (wasObf) {                                                                   // the copy keeps its obfuscation; if it was lost, do it again
    const l2 = await cli.run(['mods', 'list'], { json: true }); const lb2 = l2.docs.find(d => d && Array.isArray(d.mods)); const m2 = lb2 && lb2.mods.find(m => String(m.display_name || '').replace(/\.pak$/i, '') === stage);
    if (m2 && !m2.obfuscated) {
      log('Obfuscating the mod...');
      for (let t = 0; t <= 5; t++) {
        const c = await cli.run(['mods', 'convert', stage, '--format', 'iostore', '--obfuscate'], { json: true }); const doc = c.docs.find(d => d && Array.isArray(d.results)), one = doc && doc.results[0];
        if (one && one.ok) break; const why = String((one && one.error) || c.error || '');
        if (!/os error 32|another process|sharing violation/i.test(why) || t === 5) { log('obfuscation failed: ' + why + ' - the installed mod was NOT changed.', 'err'); await cleanup(); R.failed.push({ path: '', reason: 'obfuscation failed' }); return R; }
        await new Promise(r => setTimeout(r, 1200 * (t + 1)));
      }
    }
  }
  if (ctx.keepBackup && ctx.backupDir) {
    fs.mkdirSync(ctx.backupDir, { recursive: true });
    const b = await cli.run(['mods', 'copy', ctx.mod, '--to', ctx.backupDir + path.sep, '--overwrite']);
    if (b.error) { log('backup failed: ' + b.error + ' - the installed mod was left as it was', 'err'); await cleanup(); R.failed.push({ path: '', reason: 'backup failed' }); return R; }
  }
  const d = await cli.run(['mods', 'delete', ctx.mod]); if (d.error) { log('could not remove the old mod: ' + d.error, 'err'); await cleanup(); R.failed.push({ path: '', reason: 'delete failed' }); return R; }
  const rn = await cli.run(['mods', 'rename', stage, '--to', ctx.mod]);
  if (rn.error) { log(`rename failed: ${rn.error}. The edited mod is installed as "${stage}".`, 'warn'); R.name = stage; R.ok = true; return R; }
  log(`Updated ${ctx.mod}: ${R.switchedOff} switched off, ${R.switchedOn} switched on (${((Date.now() - t0) / 1000).toFixed(1)}s)`, 'ok'); R.ok = true; R.name = ctx.mod;
  if (ctx.dir) { const o = readOff(ctx.dir), cur = new Set((o[ctx.mod] || []).map(P.keyOf)); for (const p of off) cur.add(P.keyOf(p)); for (const p of on) cur.delete(P.keyOf(p)); o[ctx.mod] = [...cur]; writeOff(ctx.dir, o); }
  return R;
}
/**
 * Direct edit (the default): every change goes straight into the installed mod - rivals-cli rewrites it in one step per change and reads every chunk back
 * before it replaces the mod - so there is no copy of the whole mod, no second rebuild for a backup and no swap. A failed change leaves the earlier ones in the mod.
 * ctx = { cli, dir, mod, on:[path], off:[path], emit, cancelled, staged? (the old way: edit a copy, back it up, swap) }
 * -> { ok, switchedOn, switchedOff, failed:[{path,reason}], emptied, ms }
 */
async function applyEdits(ctx) {
  if (ctx.staged) return applyStaged(ctx);
  const { cli, emit } = ctx, log = (l, lv = '') => emit({ type: 'log', line: l, level: lv }), t0 = Date.now();
  const R = { ok: false, switchedOn: 0, switchedOff: 0, failed: [], name: ctx.mod };
  if (!SUFFIX.test(ctx.mod)) throw new Error('The mod name must end with _<number>_P.');
  const on = [...new Set(ctx.on || [])], off = [...new Set(ctx.off || [])];
  if (!on.length && !off.length) { log('Nothing to change.', 'warn'); return R; }
  const obf = async () => { const l = await cli.run(['mods', 'list'], { json: true }); const lb = l.docs.find(d => d && Array.isArray(d.mods)); return !!(lb && lb.mods.find(m => String(m.display_name || '').replace(/\.pak$/i, '') === ctx.mod && m.obfuscated)); };
  const wasObf = await obf(); const doneOff = [], doneOn = []; const total = on.length + off.length; let n = 0;
  const step = (p, what) => { n++; if (total > 1) emit({ type: 'progress', done: n, total, label: P.baseName(p) }); log(`${P.baseName(p)}: ${what}`, 'dim'); };
  for (const p of off) {
    if (ctx.cancelled && ctx.cancelled()) { log(`Cancelled after ${n} change(s) - those are in the mod.`, 'warn'); R.cancelled = true; break; }
    const r = await cli.run(['asset', 'revert', P.withExt(p), '--from', ctx.mod]);
    if (r.error) { R.failed.push({ path: p, reason: r.error }); log(`FAILED ${P.baseName(p)}: ${r.error}`, 'err'); } else { R.switchedOff++; doneOff.push(p); step(p, 'switched off'); }
  }
  for (const p of on) {
    if (R.cancelled) break;
    if (ctx.cancelled && ctx.cancelled()) { log(`Cancelled after ${n} change(s) - those are in the mod.`, 'warn'); R.cancelled = true; break; }
    const r = await cli.run(['asset', 'sweep', 'game', '--filter', P.withExt(p), '--class', 'NiagaraSystem', '--set', 'QualityLevelMask=0', '--into', ctx.mod], { json: true });
    const rep = r.docs.find(d => d && !Array.isArray(d) && typeof d.matched === 'number');
    if (!rep || (rep.failed || []).length || !rep.changed.length) { const why = (rep && rep.failed && rep.failed[0] && rep.failed[0].reason) || r.error || 'nothing changed'; R.failed.push({ path: p, reason: why }); log(`FAILED ${P.baseName(p)}: ${why}`, 'err'); } else { R.switchedOn++; doneOn.push(p); step(p, 'switched on'); }
  }
  const remember = () => { if (!ctx.dir) return; const o = readOff(ctx.dir), cur = new Set((o[ctx.mod] || []).map(P.keyOf)); for (const p of doneOff) cur.add(P.keyOf(p)); for (const p of doneOn) cur.delete(P.keyOf(p)); o[ctx.mod] = [...cur]; writeOff(ctx.dir, o); };
  if (!(await modExists(cli, ctx.mod))) { log('Every effect was switched off, so the mod is empty. It was removed.', 'warn'); R.emptied = true; R.ok = true; remember(); R.ms = Date.now() - t0; return R; }
  if (wasObf && (doneOff.length || doneOn.length) && !(await obf())) {            // a rewrite keeps the obfuscation; if it was lost, do it again
    log('Obfuscating the mod...');
    for (let t = 0; t <= 5; t++) {
      const c = await cli.run(['mods', 'convert', ctx.mod, '--format', 'iostore', '--obfuscate'], { json: true }); const doc = c.docs.find(d => d && Array.isArray(d.results)), one = doc && doc.results[0];
      if (one && one.ok) break; const why = String((one && one.error) || c.error || '');
      if (!/os error 32|another process|sharing violation/i.test(why) || t === 5) { log('obfuscation failed: ' + why + ' - the mod is edited but not obfuscated.', 'err'); R.failed.push({ path: '', reason: 'obfuscation failed' }); break; }
      await new Promise(r => setTimeout(r, 1200 * (t + 1)));
    }
  }
  remember();
  R.ms = Date.now() - t0; R.ok = doneOff.length + doneOn.length > 0;
  if (R.failed.length) log(`${R.failed.length} change(s) failed - ${doneOff.length + doneOn.length} other change(s) are in the mod.`, 'warn');
  log(`Updated ${ctx.mod}: ${R.switchedOff} switched off, ${R.switchedOn} switched on`, 'ok');
  log(`Finished in ${((R.ms) / 1000).toFixed(1)}s`, R.ok ? 'ok' : 'warn');
  return R;
}
module.exports = { parse, loadMod, applyEdits, abilityOf, readOff, writeOff };
