'use strict';
/**
 * No Shake - Edit: change an INSTALLED No Shake mod without a full rebuild.
 *
 * rivals-cli edits an installed IoStore mod in place and re-packs it itself, so nothing is unpacked here:
 *   mods overrides MOD --values        what the mod changes (game value -> mod value), per package
 *   mods copy MOD --to STAGE           the mod is edited as a copy; the installed one stays until the copy checks out
 *   asset revert PATH --from STAGE     take one package out of the mod: the game's own copy loads again
 *   asset sweep game --filter PATH --class C --set P=V --into STAGE
 *                                      set properties of one package; a package the mod holds is read from the mod
 *   mods check STAGE, then the copy replaces the mod (the old one is backed up)
 *
 * Edits are one-time: a full build starts again from the game's files and replaces them.
 * Every value comes from the mod itself and the game's current files - nothing is copied from another mod.
 */
const fs = require('fs');
const path = require('path');
const P = require('./plan');
const { stagingName, SUFFIX, modExists } = require('../../lib/install');

const KIND_OF_CLASS = { AnimMontage: 'montage', CameraInterp: 'interp' };
const FLAGS = P.INTERP.props;                                       // the common CameraInterp switches
const isZero = v => /^-?0+(\.0+)?(e[+-]?\d+)?$/i.test(String(v).trim()) || /^(false|off)$/i.test(String(v).trim());

/** `mods overrides MOD --values` text -> [{path, cls, kind, sub, changes:[{prop, game, here}], more, layout}] */
function parseModOverrides(text) {
  const items = []; let cur = null;
  for (const l of String(text || '').split(/\r?\n/)) {
    const h = /^ {2}(Marvel\/\S+\.uasset)\s+\((\w+)\)\s*$/.exec(l);
    if (h) {
      const p = h[1], name = P.baseName(p), cls = h[2];
      const kind = KIND_OF_CLASS[cls] || P.assetKind(p) || (require('./montage').isCameraAnim(p) ? 'montage' : 'other');
      cur = { path: p, name, cls, kind, sub: P.assetSub(p), changes: [], more: 0, layout: '' };
      items.push(cur); continue;
    }
    if (!cur) continue;
    const c = /^\s{6}(\S+) (\S+): game (.+?), here (.+?)\s*$/.exec(l);
    if (c) { cur.changes.push({ obj: c[1], prop: c[2], game: c[3], here: c[4] }); continue; }
    const m = /^\s+and (\d+) more/.exec(l); if (m) { cur.more = +m[1]; continue; }
    const v = /^\s{4}(matches the game's current layout|differs.*|.*layout.*)$/i.exec(l); if (v) cur.layout = v[1];
  }
  return items;
}

/** what the page shows for one package */
function describe(it) {
  const leaf = x => String(x.prop).split('.').pop().replace(/\[\d+\]/g, '');
  if (it.kind === 'shake') {
    const zeroed = it.changes.length > 0 && it.changes.every(c => isZero(c.here));
    return { state: zeroed ? 'removed' : 'changed', options: ['removed', 'game'] };
  }
  if (it.kind === 'interp') {
    const flags = {};
    for (const f of FLAGS) { const c = it.changes.find(x => leaf(x) === f); flags[f] = c ? !isZero(c.here) : null; }      // null: not changed, so the game's value
    return { state: Object.values(flags).some(v => v === false) ? 'removed' : 'game', flags, options: ['flags', 'game'] };
  }
  if (it.kind === 'montage') return { state: 'removed', options: ['removed', 'game'] };
  return { state: 'changed', options: ['game'] };
}

const modHero = p => { const m = /\/(?:AbilitySystem|Characters)\/(?:Activity\/\d+\/|GameMode\/\d+\/)?(\d{4})\//.exec(p); return m ? m[1] : ''; };

/** installed mods, for the picker: [{name, kind, enabled}] */
async function listMods(cli) {
  const r = await cli.run(['mods', 'list'], { json: true });
  const doc = r.docs.find(d => d && Array.isArray(d.mods)); if (!doc) throw new Error(r.error ? 'rivals-cli: ' + r.error : 'rivals-cli returned no mod list');
  return doc.mods.map(m => ({ name: String(m.display_name || m.name || '').replace(/\.pak$/i, ''), kind: m.kind || '', enabled: m.enabled !== false })).filter(m => m.name);
}

/** every package a mod holds, from its container index only (rivals-cli asset list MOD): quick, nothing is read or compared. -> ['Marvel/Content/....uasset', ...] */
async function listPackages(cli, mod) {
  const r = await cli.run(['asset', 'list', mod], { json: true });
  const l = (r.docs || []).find(Array.isArray);
  if (!l) throw new Error('rivals-cli could not list ' + mod + ': ' + (r.error || 'no result'));
  return l.filter(e => typeof e === 'string');
}
const dur = ms => { const t = Math.max(0, ms) / 1000; return t < 60 ? t.toFixed(1) + 's' : `${Math.floor(t / 60)}m ${Math.round(t % 60)}s`; };

/** reads what the mod changes. -> { items:[{...describe, hero}], counts } */
async function loadMod(cli, mod, opts = {}) {
  const r = await cli.run(opts.values === false ? ['mods', 'overrides', mod] : ['mods', 'overrides', mod, '--values']);
  if (r.error && !r.out) throw new Error('rivals-cli: ' + r.error);
  const items = parseModOverrides(r.out).map(it => ({ ...it, hero: modHero(it.path), ...describe(it) }));
  const counts = { shake: 0, interp: 0, montage: 0, other: 0 }; for (const it of items) counts[counts[it.kind] === undefined ? 'other' : it.kind]++;
  return { items, counts };
}

/** one edit -> the rivals-cli calls that make it. edit = { path, action:'game'|'removed'|'flags', flags?:{Prop:bool} } */
function opsFor(item, edit, stage) {
  if (edit.action === 'add') edit = { ...edit, action: 'removed' };              // a file the build left out: the same sweep the build would have done
  const filter = P.norm(item.path).replace(/\.uasset$/i, '');
  if (edit.action === 'game') return [{ args: ['asset', 'revert', P.norm(item.path), '--from', stage], what: 'back to the game', revert: true }];
  if (item.kind === 'montage') return [];                                              // a montage is zeroed by the build only
  if (edit.action === 'values') {                                                       // single parameters, as the asset editor sets them
    return Object.entries(edit.values || {}).map(([k, v], i) => {
      const [obj, prop] = k.split('|'); const val = String(v).trim();
      return { args: ['asset', 'set', P.norm(item.path), '--from', item.tweak && !item.inMod && i === 0 ? 'game' : stage, '--into', stage, '--export', obj, '--path', prop, '--value', val], what: `${prop} = ${val}` };
    }).filter(o => o.args[o.args.indexOf('--export') + 1] && o.args[o.args.indexOf('--path') + 1] && o.args[o.args.length - 1] !== '');
  }
  if (edit.action === 'removed') {
    const sub = item.sub, cls = sub ? P.SUBS[sub].cls : P.KINDS[item.kind] && P.KINDS[item.kind].cls, sets = sub ? P.SUBS[sub].sets : P.KINDS[item.kind] && P.KINDS[item.kind].sets;
    if (!cls) return [];
    return [{ args: ['asset', 'sweep', 'game', '--filter', filter, '--class', cls, ...sets.flatMap(x => ['--set', x]), '--into', stage], what: 'removed', sets }];
  }
  if (edit.action === 'flags' && item.kind === 'interp') {
    const sets = Object.entries(edit.flags || {}).filter(([k]) => FLAGS.includes(k)).map(([k, v]) => `${k}=${v ? 'true' : 'false'}`);
    if (!sets.length) return [];
    return [{ args: ['asset', 'sweep', 'game', '--filter', filter, '--class', 'CameraInterp', ...sets.flatMap(x => ['--set', x]), '--into', stage], what: 'camera interp switches', sets }];
  }
  return [];
}

/** `mods check` text -> { code, steps:[{status:'ok'|'warn'|'fail', name, desc}] } */
function parseCheck(r) {
  const steps = []; const lines = String(r.out || '').split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) { const m = /^\s{2,6}(ok|warn|fail)\s+(.+?)\s*$/i.exec(lines[i]); if (m) steps.push({ status: m[1].toLowerCase(), name: m[2], desc: (lines[i + 1] || '').trim() }); }
  return { code: r.code, steps, out: r.out };
}
/** the check the edit needs: the audit (it reads every package and writes each script back) is the slow part and is left out */
const checkMod = async (cli, name) => parseCheck(await cli.run(['mods', 'check', name, '--skip-audit']));

/** a working copy of the mod; the installed one is replaced only after the copy has been changed and checked */
async function openStage(ctx, log) {
  const { cli } = ctx; const stage = stagingName(ctx.mod);
  if (await modExists(cli, stage)) { const d = await cli.run(['mods', 'delete', stage]); if (d.error) throw new Error('Could not remove the leftover copy ' + stage + ': ' + d.error); }
  log(`Making a working copy of ${ctx.mod}...`);
  const cp = await cli.run(['mods', 'copy', ctx.mod, '--to', stage, '--overwrite']); if (cp.error) throw new Error('Could not copy the mod: ' + cp.error);
  return stage;
}
/** check the copy, back the old mod up, put the copy in its place. -> true when the copy is now the mod */
const knownFails = new Map();                                                    // mod name -> check steps it already failed, so the second check is skipped
async function closeStage(ctx, stage, R, log) {
  const { cli } = ctx; const cleanup = async () => { if (await modExists(cli, stage)) await cli.run(['mods', 'delete', stage]); };
  if (!(await modExists(cli, stage))) { R.emptied = true; log('Every package was given back to the game, so the mod is empty. It was removed.', 'warn'); const d = await cli.run(['mods', 'delete', ctx.mod]); R.ok = !d.error; return false; }
  log('Checking the edited mod...');
  const c = await checkMod(cli, stage); const bad = c.steps.filter(x => x.status === 'fail');
  if (c.code !== 0) {
    bad.forEach(x => log(`check failed: ${x.name}${x.desc ? ' - ' + x.desc : ''}`, 'err'));
    let fresh = bad;
    if (bad.length) {                                                            // did the installed mod fail the same way before this edit?
      let had = knownFails.get(ctx.mod); if (!had) { const o = await checkMod(cli, ctx.mod); had = new Set(o.steps.filter(x => x.status === 'fail').map(x => x.name)); knownFails.set(ctx.mod, had); } fresh = bad.filter(x => !had.has(x.name));
      if (!fresh.length) log('The installed mod already failed the same step(s) before this edit, so the edit did not cause it - going on.', 'warn');
    } else String(c.out || '').split(/\r?\n/).filter(Boolean).slice(-6).forEach(l => log('  ' + l, 'err'));
    if (fresh.length || !bad.length) { log('The installed mod was NOT changed.', 'err'); await cleanup(); R.failed.push({ path: '', reason: 'mods check failed' }); return false; }
  } else { log('check: ok', 'ok'); knownFails.delete(ctx.mod); }
  if (ctx.keepBackup && ctx.backupDir) {
    fs.mkdirSync(ctx.backupDir, { recursive: true });
    const b = await cli.run(['mods', 'copy', ctx.mod, '--to', ctx.backupDir + path.sep, '--overwrite']);
    if (b.error) { log('backup failed: ' + b.error + ' - the installed mod was left as it was', 'err'); await cleanup(); R.failed.push({ path: '', reason: 'backup failed' }); return false; }
    log('old mod backed up to ' + ctx.backupDir, 'dim');
  }
  const d = await cli.run(['mods', 'delete', ctx.mod]); if (d.error) { log('could not remove the old mod: ' + d.error, 'err'); await cleanup(); R.failed.push({ path: '', reason: 'delete failed' }); return false; }
  const rn = await cli.run(['mods', 'rename', stage, '--to', ctx.mod]);
  if (rn.error) { log(`rename failed: ${rn.error}. The edited mod is installed as "${stage}".`, 'warn'); R.name = stage; R.ok = true; return false; }
  log(`Updated ${ctx.mod}`, 'ok'); R.ok = true; return true;
}

/**
 * ctx = { cli, mod, edits:[{path, action:'game'|'removed'|'flags'|'values'|'add', flags?, values?}], items (from loadMod, plus the files the mod lacks), swapSfx:[{char}], emit, cancelled,
 *         addMontages?: async items => {used, ...}   (montages the mod lacks are made by the caller: they are read from the game),  staged?: true (the old way: edit a copy, check it, swap) }
 * Edits go straight into the installed mod: rivals-cli rewrites it in one step per edit and reads every chunk back before it replaces the mod,
 * so there is no copy of the whole mod and no whole-mod check. A failed edit leaves the mod as it was after the edits before it.
 * -> { ok, applied, failed:[], warnings:[], emptied, ms }
 */
async function applyEdits(ctx) {
  const { cli, emit } = ctx; const log = (line, level = '') => emit({ type: 'log', line, level }); const t0 = Date.now();
  const R = { ok: false, applied: 0, failed: [], warnings: [], emptied: false, name: ctx.mod };
  if (!SUFFIX.test(ctx.mod)) throw new Error('The mod name must end with _<number>_P.');
  const byPath = new Map((ctx.items || []).map(i => [P.norm(i.path).toLowerCase(), i]));
  const jobs = [], mont = [];
  for (const e of ctx.edits || []) {
    const it = byPath.get(P.norm(e.path).toLowerCase()); if (!it) { R.failed.push({ path: e.path, reason: 'not in the mod' }); continue; }
    if (e.action === 'add' && it.kind === 'montage') { mont.push(it); continue; }
    const ops = opsFor(it, e, null); if (!ops.length) { R.failed.push({ path: e.path, reason: 'this value cannot be edited here' }); continue; }
    jobs.push({ it, e });
  }
  if (!jobs.length && !mont.length) { log('Nothing to change.', 'warn'); return R; }
  const swap = new Set((ctx.swapSfx || []).map(x => String(x.char)));
  for (const { it, e } of jobs) if (it.kind === 'montage' && e.action === 'game' && swap.has(it.hero)) R.warnings.push(`${it.name}: hero ${it.hero} has a Skin Swap sound choice - giving this montage back to the game also gives back the original skin's sounds. "Fix sound effects" puts them back.`);
  const staged = !!ctx.staged; const stage = staged ? await openStage(ctx, log) : ctx.mod;
  const cleanup = async () => { if (staged && await modExists(cli, stage)) await cli.run(['mods', 'delete', stage]); };
  let n = 0; const total = jobs.length;
  for (const { it, e } of jobs) {
    if (ctx.cancelled && ctx.cancelled()) { log(staged ? 'Cancelled. The installed mod was not changed.' : `Cancelled after ${R.applied} edit(s) - those are in the mod.`, 'warn'); await cleanup(); R.cancelled = true; R.ok = !staged && R.applied > 0; return R; }
    for (const op of opsFor(it, e, stage)) {
      const t1 = Date.now();
      let r = await cli.run(op.args, { json: true });
      if (r.error && op.sets && op.sets.some(s => /=(true|false)$/i.test(s))) { r = await cli.run(op.args.map(a => /=(true|false)$/i.test(a) ? P.numericBools([a])[0] : a), { json: true }); }
      if (r.error && op.args[1] === 'set' && /^(true|false)$/i.test(op.args[op.args.length - 1])) r = await cli.run(op.args.map((x, i) => i === op.args.length - 1 ? (/^true$/i.test(x) ? '1' : '0') : x), { json: true });   // a bool the CLI wants as 1 / 0
      if (r.error) { R.failed.push({ path: it.path, reason: r.error }); log(`FAILED ${it.name}: ${r.error}`, 'err'); continue; }
      if (op.args[1] === 'sweep') {                                  // a sweep that matched or wrote nothing is not an edit (the file then stays out of the mod)
        const rep = (r.docs || []).find(d => d && !Array.isArray(d) && typeof d.matched === 'number');
        if (rep && (rep.matched === 0 || (e.action === 'add' && !(rep.changed || []).length))) {
          const why = rep.matched === 0 ? 'rivals-cli found no package for this name in the game' : 'nothing to change: this file states no shake or recoil values of its own (it uses the game\'s defaults), and rivals-cli cannot write values a file does not state';
          R.failed.push({ path: it.path, reason: why }); log(`FAILED ${it.name}: ${why} [${op.args.slice(3, 5).join(' ')}]`, 'err'); continue;
        }
      }
      R.applied++; log(`${it.name}: ${op.what} (${dur(Date.now() - t1)})`, 'dim');
    }
    n++; if (total > 1) emit({ type: 'progress', done: n, total, label: it.name });
  }
  if (mont.length && ctx.addMontages) {
    try { const r = await ctx.addMontages(mont); R.applied += r.used || 0; for (const f of r.failed || []) R.failed.push(f); }
    catch (err) { for (const it of mont) R.failed.push({ path: it.path, reason: err.message }); log('Montages were not added: ' + err.message, 'err'); }
  } else if (mont.length) for (const it of mont) R.failed.push({ path: it.path, reason: 'montages are made by the app, not here' });
  if (staged) {
    if (R.failed.length) { log(`${R.failed.length} edit(s) failed - the installed mod was NOT changed.`, 'err'); await cleanup(); return R; }
    await closeStage(ctx, stage, R, log);
  } else {
    if (R.failed.length) log(`${R.failed.length} edit(s) failed - ${R.applied} other edit(s) are in the mod.`, 'warn');
    if (!(await modExists(cli, ctx.mod))) { R.emptied = true; log('Every package was given back to the game, so the mod is empty. It was removed.', 'warn'); }
    R.ok = R.applied > 0 || R.emptied;
  }
  R.ms = Date.now() - t0; log(`Finished in ${dur(R.ms)}`, R.ok ? 'ok' : 'warn');
  return R;
}

module.exports = { dur, listPackages, knownFails, openStage, closeStage, checkMod, parseCheck, parseModOverrides, describe, listMods, loadMod, opsFor, applyEdits, modHero, FLAGS };
