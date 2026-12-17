'use strict';
/** Skin Swap: Python engine bridge + game extraction + hero list + build/install handlers (channels are prefixed "swap:"). */
const { net } = require('electron');
const { spawn, execFile } = require('child_process');
const path = require('path');
const fs = require('fs');
const readline = require('readline');
const C = require('../../core');
const X = require('../../lib/extract');
const { installMod, uninstallMod, SUFFIX } = require('../../lib/install');
const { pruneOverlap, readManifest, recordSwapSfx } = require('../noshake/overlap');
const EDITM = require('../noshake/edit');
const SDET = require('../noshake/swapdetect');
const HEROLIB = require('../../lib/heroes');

const F = 'swapper';
const { ENGINE_DIR, TOOLS_DIR, U, readJson, loadSettings, env } = C;
const emit = evt => C.emit(F, evt);
const BL = require('../../lib/buildlog');
const log = (line, level = '') => emit({ type: 'log', line, level });
let py = null, pyInfo = null, nextId = 1, cancelled = false;
const pending = new Map();

// NOT 'cache': Chromium owns userData/Cache and Windows paths are case-insensitive
const cache = () => new X.GameCache(path.join(U(), 'MRSwapperData', 'game-extract'));
function vanillaDir() { const s = loadSettings(); return s.source === 'game' ? cache().dir : s.vanilla; }

// ------------------------------------------------------------------ python bridge (engine)
function tryPython(cmd, args) {
  return new Promise(res => {
    execFile(cmd, [...args, '-c', 'import sys;print(sys.executable);print("%d.%d.%d"%sys.version_info[:3])'],
      { timeout: 8000, windowsHide: true }, (err, out) => {
        if (err) return res(null);
        const [exe, ver] = String(out).trim().split(/\r?\n/);
        const [maj, min] = (ver || '0.0').split('.').map(Number);
        res(maj === 3 && min >= 8 ? { cmd, args, exe, version: ver } : null);
      });
  });
}
async function detectPython(custom) {
  const cands = [];
  if (custom) cands.push([custom, []]);
  if (process.platform === 'win32') cands.push(['py', ['-3.12']], ['py', ['-3']], ['python', []], ['python3', []]);
  else cands.push(['python3', []], ['python', []]);
  for (const [c, a] of cands) { const r = await tryPython(c, a); if (r) return r; }
  return null;
}
/** the built-in (Rust) engine next to bridge.py: no Python needed. Same protocol, so the rest of the app does not care which one runs. */
const BUILTIN = path.join(ENGINE_DIR, process.platform === 'win32' ? 'rms-bridge.exe' : 'rms-bridge');
async function startBridge() {
  stopBridge();
  const builtin = fs.existsSync(BUILTIN);
  pyInfo = builtin ? { builtin: true, exe: BUILTIN, version: 'built-in' } : await detectPython(loadSettings().pythonPath);
  if (!pyInfo) return { ok: false, error: 'No Python 3.8+ found. Install Python 3.12 from python.org (tick "Add to PATH") or set its path in Settings.' };
  const me = builtin ? spawn(BUILTIN, [ENGINE_DIR], { cwd: ENGINE_DIR, windowsHide: true })
    : spawn(pyInfo.cmd, [...pyInfo.args, '-u', path.join(ENGINE_DIR, 'bridge.py')], {
      cwd: ENGINE_DIR, windowsHide: true, env: { ...process.env, PYTHONIOENCODING: 'utf-8', PYTHONUTF8: '1' }
    });
  py = me;
  readline.createInterface({ input: me.stdout }).on('line', line => {
    let m; try { m = JSON.parse(line); } catch { return; }
    if (m.event === 'log') { if (!BL.quietLine(m.line)) log(m.line); return; }
    const p = pending.get(m.id); if (!p) return; pending.delete(m.id);
    m.ok ? p.resolve(m.result) : p.reject(new Error(m.error || 'engine error'));
  });
  me.stderr.on('data', d => log('ERROR: ' + String(d).trim(), 'err'));
  me.on('error', e => { log('ERROR: engine could not start: ' + e.message, 'err'); if (py === me) { py = null; rejectAll('Engine could not start'); } });
  // only the engine that is current may clear `py` - a killed old one reports its exit late and must not wipe the new one (the built-in engine starts instantly, Python was slow enough to hide this)
  me.on('exit', () => { if (py === me) { py = null; rejectAll('Engine stopped'); } });
  return { ok: true, python: pyInfo.exe, version: pyInfo.version, builtin };
}
function rejectAll(msg) { for (const p of pending.values()) p.reject(new Error(msg)); pending.clear(); }
function stopBridge() { if (py) { try { py.kill(); } catch {} py = null; rejectAll('Engine stopped'); } }
function request(cmd, args) {
  return new Promise((resolve, reject) => {
    if (!py) return reject(new Error('Python is not running. Check Settings > Python.'));
    const id = nextId++; pending.set(id, { resolve, reject });
    py.stdin.write(JSON.stringify({ id, cmd, args }) + '\n');
  });
}

// ------------------------------------------------------------------ game extraction glue
function extractCtx() {
  const e = C.requireGame();
  return { cli: C.makeCli(F), gameRoot: e.gameRoot, cache: cache(), emit, cancelled: () => cancelled, jobs: C.jobLimit(loadSettings().speed) };
}
async function prepareHero(char) {
  if (loadSettings().source !== 'game') return;
  await C.serial(async () => { const ctx = extractCtx(); await X.ensureHero(ctx, char); });
}
/** every file below `dir` (relative, forward slashes) */
function walkRel(dir) { const out = []; (function w(d) { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch (_) { } for (const e of es) { const p = path.join(d, e.name); if (e.isDirectory()) w(p); else out.push(path.relative(dir, p).split(path.sep).join('/')); } })(dir); return out; }
// ------------------------------------------------------------------ hero names / skin IDs (donutman07/MarvelRivalsCharacterIDs, kept up to date)
const IDS_URL = 'https://raw.githubusercontent.com/donutman07/MarvelRivalsCharacterIDs/main/MarvelRivalsCharacterIDs.md';
const BUNDLED_IDS = path.join(ENGINE_DIR, 'hero_id.txt');
const dataDir = () => path.join(U(), 'MRSwapperData');
const idsFile = () => path.join(dataDir(), 'MarvelRivalsCharacterIDs.md'), idsMeta = () => path.join(dataDir(), 'ids-meta.json');
function activeIds() {
  const s = loadSettings();
  if (s.ids && s.ids !== BUNDLED_IDS && fs.existsSync(s.ids)) return { path: s.ids, kind: 'custom' };
  if (fs.existsSync(idsFile())) return { path: idsFile(), kind: 'online', at: readJson(idsMeta(), {}).at || 0 };
  return { path: BUNDLED_IDS, kind: 'bundled' };
}
/** downloads the list when it is older than 12 h (or force); keeps the old copy when offline or the format looks wrong */
async function updateIds(force) {
  const s = loadSettings(); const meta = readJson(idsMeta(), {});
  if (!force && (!s.autoUpdateIds || (fs.existsSync(idsFile()) && Date.now() - (meta.at || 0) < 12 * 3600e3))) return { skipped: true };
  try {
    const res = await net.fetch(IDS_URL, { signal: AbortSignal.timeout(8000) });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const text = await res.text();
    const heroes = (text.match(/^\|\s*\d{4}\s*\|/gm) || []).length, skins = (text.match(/\|\s*\d{7}\s*\|/g) || []).length;
    if (heroes < 20 || skins < 100) throw new Error('unexpected file format');
    fs.mkdirSync(dataDir(), { recursive: true }); fs.writeFileSync(idsFile(), text); fs.writeFileSync(idsMeta(), JSON.stringify({ at: Date.now(), heroes, skins }));
    return { ok: true, heroes, skins };
  } catch (e) { return { error: String(e && e.message || e) }; }
}
const engineArgs = a => ({ ...a, vanilla: vanillaDir(), ids: activeIds().path });

const uniqueDir = (parent, name) => { let p = path.join(parent, name), n = 2; while (fs.existsSync(p)) p = path.join(parent, `${name}_${n++}`); return p; };

const modsFile = () => path.join(U(), 'swap-mods.json');
const swapMods = () => new Set(((readJson(modsFile(), {}) || {}).names) || []);
const noPak = n => String(n || '').replace(/\.pak$/i, '');
function rememberMod(name, add) {                 // the Conflicts page labels these as Skin Swap mods
  const set = swapMods(), n = noPak(name); if (!n) return;
  add ? set.add(n) : set.delete(n); C.writeJson(modsFile(), { names: [...set] });
}

const MODEXT = /\.(pak|utoc|ucas)(\.disabled)?$/i;
function modFiles() {                              // name -> [{file,size}] for the files in ~mods (two folder levels)
  const out = new Map(), root = C.env().modsDir; if (!root) return out;
  const walk = (dir, depth) => { let ents = []; try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch { return; }
    for (const e of ents) { const f = path.join(dir, e.name);
      if (e.isDirectory()) { if (depth < 2) walk(f, depth + 1); } else if (MODEXT.test(e.name)) { let size = 0; try { size = fs.statSync(f).size; } catch { /* gone */ } const k = e.name.replace(MODEXT, '').toLowerCase(); (out.get(k) || out.set(k, []).get(k)).push({ file: f, size }); } } };
  walk(root, 0); return out;
}

// ---- the MVP scene swap: ONE shared mod holds the changed MVP table for every hero (each swap mod carrying its own copy would let only one of them win)
const mvpModName = () => { const n = String(loadSettings().swMvpName || '').trim(); return /_\d+_P$/.test(n) ? n : 'zMvpScenes_9999999_P'; };
const mvpFile = () => path.join(U(), 'swap-mvp.json');
const mvpRecords = () => { const j = readJson(mvpFile(), {}) || {}; return Array.isArray(j.entries) ? j.entries : []; };
function setMvpRecord(e) {                       // { char, skin, target, chain, name } sets (one per hero and base skin), { char, target, name, clear:true } drops it and notes the swap as "no MVP wanted", { removeName } drops a deleted swap
  const j = readJson(mvpFile(), {}) || {}; let list = mvpRecords(), skip = (Array.isArray(j.skipped) ? j.skipped : []).filter(n => n !== e.name && n !== e.removeName);
  const same = x => x.char === e.char && String(x.target || '001') === String(e.target || '001');
  if (e.removeName) list = list.filter(x => x.name !== e.removeName);
  else { list = list.filter(x => !same(x)); if (e.clear) { if (e.name) skip.push(e.name); } else list.push(e); }
  C.writeJson(mvpFile(), { ...j, entries: list, skipped: skip });
}
/** the game's MVP table (UIHeroMVPTable) as files + a JSON dump of its rows */
async function extractMvp(dir) {
  const ctx = extractCtx(), containers = X.listContainers(ctx.gameRoot, true); if (!containers.length) return 0;
  const r = await X.extractPass({ cli: ctx.cli, containers, out: dir, filters: ['UIHeroMVPTable', 'UISkinTable', 'UIHeroTable', 'Data/DataTable/MarvelItemTable', 'Data/DataTable/MarvelHeroSkinTable'], emit, cancelled: () => false, label: 'MVP / skin tables', jobs: ctx.jobs });
  if (!r.extracted) return 0;
  let ok = 0;                                    // the MVP table (scene) and the lobby table (Costumes-page background), each with a JSON dump of its rows
  for (const [name, rel] of [['UIHeroMVPTable', 'UI/HeroSkin/UIHeroMVPTable'], ['UISkinTable', 'HeroGallery/UISkinTable'], ['MarvelHeroSkinTable', 'MarvelHeroSkinTable']]) {
    try {
      const d = await ctx.cli.run(['asset', 'dump', `Marvel/Content/Marvel/Data/DataTable/${rel}.uasset`, '--from', 'game'], { json: true });
      const doc = (d.docs || []).find(x => x && x.exports);
      if (!doc) { log(`${name}: the dump gave no data (${String(d.error || d.err || 'no error text').slice(0, 220)}; ${(d.out || '').length} bytes, ${(d.docs || []).length} document(s))`, 'warn'); continue; }
      fs.writeFileSync(path.join(dir, name + '.json'), JSON.stringify(doc)); ok++;
    } catch (e) { log(`${name}: could not be dumped (${e && e.message || e})`, 'warn'); }
  }
  return ok;
}
function names0(out) { const n = []; (function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) e.isDirectory() ? walk(path.join(d, e.name)) : /\.uasset$/i.test(e.name) && n.push(e.name.replace(/\.uasset$/i, '')); })(out); return n; }
/** rebuild the shared MVP table mod from the records of the swap mods that are still installed (none left: remove it) */
async function syncMvpTable(cli, cancelledFn, opts = {}) {      // opts.fresh: read the game's tables again (not the saved copy); opts.hero: the build log shows only this hero's lines. Returns { ok, edits, warns }
  const info = { ok: false, edits: 0, warns: [] };
  const have = modFiles(), s = loadSettings(), MVP_MOD = mvpModName(), old = String((readJson(mvpFile(), {}) || {}).mod || '');
  if (old && old !== MVP_MOD && have.has(old.toLowerCase())) { const r = await uninstallMod(cli, old); if (r.ok) log('MVP: removed the MVP scene mod under its old name ' + old, 'dim'); }
  const keep = mvpRecords().filter(x => have.has(String(x.name).toLowerCase()));
  if (keep.length !== mvpRecords().length) C.writeJson(mvpFile(), { ...(readJson(mvpFile(), {}) || {}), entries: keep });
  if (!keep.length) { if (have.has(MVP_MOD.toLowerCase())) { const r = await uninstallMod(cli, MVP_MOD); if (r.ok) log('MVP: no MVP scene swap is left - removed ' + MVP_MOD + ' from ~mods', 'dim'); } return info; }
  const dir = path.join(U(), 'work', 'mvp' + Date.now()), tdir = path.join(dir, 't'), out = path.join(dir, 'out'); fs.mkdirSync(tdir, { recursive: true });
  try {
    const t0 = Date.now(), cdir = path.join(U(), 'mvp-cache'), ctx0 = extractCtx(), sig = (() => { try { return X.signature(X.listContainers(ctx0.gameRoot, true)); } catch { return ''; } })();
    const cst = readJson(path.join(cdir, 'stamp.json'), null);
    if (!opts.fresh && sig && cst && cst.sig === sig && fs.existsSync(path.join(cdir, 't', 'UIHeroMVPTable.json')) && fs.existsSync(path.join(cdir, 't', 'MarvelHeroSkinTable.json'))) {
      fs.cpSync(path.join(cdir, 't'), tdir, { recursive: true }); log('MVP: using the saved game tables (the game has not changed)', 'dim');
    } else {
      log('Reading the game\'s MVP table...', 'dim');
      if (!await C.serial(() => extractMvp(tdir))) { log('MVP: the game\'s MVP table was not found - the MVP scene is not swapped', 'warn'); return info; }
      if (sig) { try { fs.rmSync(cdir, { recursive: true, force: true }); fs.mkdirSync(cdir, { recursive: true }); fs.cpSync(tdir, path.join(cdir, 't'), { recursive: true }); C.writeJson(path.join(cdir, 'stamp.json'), { sig }); } catch { /* the cache is only a speed-up */ } }
    }
    let vanilla = '';                                                      // the game files the animation data switch reads (read once, only when a swap uses it)
    if (keep.some(x => x.look && x.lookFiles)) {
      try { await C.serial(() => X.ensureAnimData(extractCtx())); vanilla = cache().dir; } catch (e) { if (/Cancelled/.test(String(e && e.message))) throw e; log('Animation data files: could not be read from the game (' + (e && e.message || e) + ')', 'warn'); }
    }
    const r = await request('mvptable', { out, mvpDir: tdir, vanilla, records: keep.map(x => ({ char: x.char, skin: x.skin, target: x.target, sources: x.chain, mvp: x.mvp !== false, bg: !!x.bg, portrait: !!x.pt, voice: x.voice || '', look: !!x.look, lookState: x.lookState !== false, lookRes: x.lookRes !== false, lookFiles: !!x.lookFiles, have: x.have || [] })) });
    const others = new Set();                                              // the table mod holds every swapped hero: a build shows only its own hero
    (r.log || []).forEach(l => { const hr = opts.hero ? BL.tableLineHero(l) : null; if (hr && hr !== opts.hero) others.add(hr); else log(l, l.includes('left unchanged') ? 'warn' : 'dim'); if (l.includes('left unchanged')) info.warns.push(l); });
    if (others.size) log(`MVP scene / Costumes background / voice / portrait of the ${others.size} other hero(es) in the table mod: kept as they were`, 'dim');
    info.edits = r.edits || 0;
    if (!r.ok) { if (have.has(MVP_MOD.toLowerCase())) await uninstallMod(cli, MVP_MOD); return info; }
    try { const names = []; (function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) e.isDirectory() ? walk(path.join(d, e.name)) : /\.uasset$/i.test(e.name) && names.push(e.name.replace(/\.uasset$/i, '')); })(out); log('Tables in the mod: ' + names.join(', '), 'dim'); } catch (_) { /* only a log line */ }
    const tabKey = [...names0(out)].sort().join('|'), prev = readJson(mvpFile(), {}) || {};
    if (have.has(MVP_MOD.toLowerCase()) && prev.mod === MVP_MOD && prev.tables === tabKey) {     // same tables as before: put the new ones straight into the installed mod (the pack step reads it back before replacing)
      const pk = await cli.run(['mods', 'pack', out, '--into', MVP_MOD]);
      if (!pk.error) { C.writeJson(mvpFile(), { ...prev, mod: MVP_MOD, tables: tabKey }); log(`MVP scene mod ${MVP_MOD} updated in place (${r.edits} hero(es), ${((Date.now() - t0) / 1000).toFixed(1)}s)`, 'ok'); info.ok = true; return info; }
      log('MVP: could not update the mod in place (' + pk.error + ') - rebuilding it', 'warn');
    }
    const inst = await installMod({ cli, srcDir: out, modName: MVP_MOD, keepBackup: false, backupDir: s.backupDir || path.join(U(), 'backups'), verify: s.verify, obfuscate: s.obfuscate, emit, cancelled: cancelledFn || (() => false) });
    if (inst.installed) C.writeJson(mvpFile(), { ...(readJson(mvpFile(), {}) || {}), mod: MVP_MOD, tables: tabKey });
    info.ok = !!inst.installed;
    log(inst.installed ? `MVP scene mod ${MVP_MOD} installed (${r.edits} hero(es), ${((Date.now() - t0) / 1000).toFixed(1)}s)` : 'MVP: the MVP table mod could not be installed', inst.installed ? 'ok' : 'warn');
  } finally { try { fs.rmSync(dir, { recursive: true, force: true }); } catch {} }
  return info;
}

function register(h) {
  C.extras[F] = () => ({ engineDir: ENGINE_DIR, toolsDir: TOOLS_DIR, cacheDir: cache().dir });
  h('swap:ids:info', () => ({ ...activeIds(), meta: readJson(idsMeta(), {}), url: IDS_URL }));
  h('swap:ids:update', async () => { const r = await updateIds(true); if (r.ok) log(`Hero names updated from GitHub (${r.heroes} heroes, ${r.skins} skins)`, 'ok'); return r; });
  h('swap:python:start', () => startBridge());

  const scanFile = () => path.join(U(), 'swap-scan.json');
  const scanSaved = key => { const j = readJson(scanFile(), null); return j && j.key === key && j.result ? j.result : null; };
  const SCAN_FORMAT = 1;                                  // bump when the saved scan / hero list change shape
  function scanKey(s) {                                  // what the scan answer depends on (game mode only)
    if (s.source !== 'game') return '';
    try {
      const st = extractCtx().cache.readStamp(); if (!st || !st.base) return ''; const ids = fs.statSync(activeIds().path);
      return JSON.stringify([SCAN_FORMAT, st.sig, st.at || '', ids.size, Math.floor(ids.mtimeMs)]);   // the same text in the Rust app (app_swapper.rs): the saved lists of one app are valid for the other
    } catch { return ''; }
  }
  // Scan = make sure the game's hero Blueprints + sound tables are extracted, then let the engine describe them.
  h('swap:scan', async (opts = {}) => {
    C.acquire(F, 'scan'); cancelled = false; let expected = 0; C.onScanCancel(F, () => { cancelled = true; C.cancelCli(F); });
    try {
      const s = loadSettings();
      const u = await updateIds(false);
      if (u.ok) log(`Hero names updated from GitHub (${u.heroes} heroes, ${u.skins} skins)`, 'dim'); else if (u.error) log(`Hero list not updated (${u.error}) - using the saved list`, 'dim');
      if (s.source === 'game') {
        await C.serial(async () => {
          const ctx = extractCtx(); ctx.force = !!opts.force;
          if (!ctx.force && X.isFresh(ctx.gameRoot, ctx.cache)) { log('Game files unchanged - using the saved extraction (no game scan needed)', 'dim'); return; }
          // quick smoke test + expected count: rivals-cli lists every Blueprint the game ships (only when the game changed)
          log('Listing hero Blueprints in the game files (rivals-cli asset list)...');
          const t0 = Date.now(); const l = await ctx.cli.run(['asset', 'list', 'game', '--filter', '_Child'], { json: true });
          const list = l.docs.find(Array.isArray);
          if (!list) throw new Error('rivals-cli could not list the game files: ' + (l.error || 'no list') + '\nCheck the .usmap and the game folder in Settings.');
          expected = X.expectedSkins(list);
          log(`The game ships ${expected} hero skin(s) with Blueprints (${((Date.now() - t0) / 1000).toFixed(1)}s)`, 'dim');
          await X.ensureBase(ctx);
        });
      } else if (!s.vanilla || !fs.existsSync(s.vanilla)) throw new Error('Choose the vanilla folder in Settings, or switch the source to "Game (rivals-cli)".');
      if (cancelled) { log('Scan stopped', 'dim'); return { cancelled: true }; }
      // the skin list only changes when the game files, the hero-name list or this app change: keep the answer and hand it back at once
      const key = scanKey(s); const t1 = Date.now(); let r = !opts.force && !opts.fresh && key ? scanSaved(key) : null;
      if (r) { log(`Skin list loaded from the saved scan (${((Date.now() - t1) / 1000).toFixed(1)}s) - the Scan button reads it again`, 'dim'); request('scan', { vanilla: vanillaDir(), ids: activeIds().path }).catch(() => {}); }   // the engine reads the folder in the background, so picking a skin does not wait for it
      else { r = await request('scan', { vanilla: vanillaDir(), ids: activeIds().path }); log(`Skin list read in ${((Date.now() - t1) / 1000).toFixed(1)}s`, 'dim'); if (key && !r.error && r.heroes && r.heroes.length) { try { C.writeJson(scanFile(), { key, result: r }); } catch { /* not saved: the next scan reads it again */ } } }
      if (s.source === 'game' && expected && r.childBps < expected)
        log(`${expected - r.childBps} of the game's ${expected} hero skin(s) were not extracted - they are shown as incomplete or missing`, 'warn');
      return { ...r, source: s.source, expected };
    } catch (e) { if (cancelled) { log('Scan stopped', 'dim'); return { cancelled: true }; } throw e; }
    finally { C.release(F); }
  });
  h('swap:cache:clear', () => { cache().clear(); try { fs.rmSync(scanFile(), { force: true }); fs.rmSync(path.join(U(), 'swap-hero-light.json'), { force: true }); lightMem = null; } catch { /* none */ } return true; });
  h('swap:mvp:sync', async () => {                // Settings: the MVP scene mod name changed - rename the installed mod now (removes the old name, installs the new one)
    if (!mvpRecords().length) return { ok: true, none: true };
    const cli = C.makeCli(F), have = modFiles(), nw = mvpModName(), old = String((readJson(mvpFile(), {}) || {}).mod || '');
    if (old && old !== nw && have.has(old.toLowerCase()) && !have.has(nw.toLowerCase())) {     // just rename the installed files (pak/utoc/ucas): nothing needs rebuilding
      const rn = await cli.run(['mods', 'rename', old, '--to', nw]);
      if (!rn.error) { C.writeJson(mvpFile(), { ...(readJson(mvpFile(), {}) || {}), mod: nw }); rememberMod(old, false); rememberMod(nw, true); log(`MVP scene mod renamed ${old} -> ${nw}`, 'ok'); return { ok: true }; }
      log('MVP: could not rename ' + old + ' (' + rn.error + ') - rebuilding it under the new name', 'warn');
    }
    await syncMvpTable(cli); return { ok: true };
  });
  h('swap:mvp:recheck', async () => {            // the refresh icon on the MVP mod card: every installed swap is looked at again; the ones with no MVP scene recorded get one, the game's tables are read again and the shared mod is rebuilt
    if (loadSettings().source !== 'game') throw new Error('MVP scenes are read from the game files - set the source to "Game (rivals-cli)" in Settings first.');
    C.acquire(F, 'scan');
    try {
      const cli = C.makeCli(F), skipped = new Set(((readJson(mvpFile(), {}) || {}).skipped) || []);
      const swaps = (await installedSwaps(cli)).filter(m => m.hero && m.skin).sort((a, b) => (b.enabled !== false) - (a.enabled !== false));   // the skin list: hero + skin + base skin, read from the swap's name
      const tg = m => String(m.target || '001'), sfxRec = (() => { try { return (readJson(path.join(U(), 'swap-sfx.json'), {}) || {}).entries || []; } catch { return []; } })();
      const added = [], clash = [], failed = [];
      log(`MVP: checking ${swaps.length} installed swap(s) against the game's skin list...`, 'dim');
      for (const m of swaps) {
        const recs = mvpRecords();
        if (recs.some(r => r.name === m.name) || skipped.has(m.name)) continue;                          // already in the MVP mod, or built without an MVP scene on purpose
        if (recs.some(r => r.char === m.hero && String(r.target || '001') === tg(m))) { clash.push(m.name); continue; }   // another swap already owns this base skin's scene (only one of them loads)
        let chain = [m.skin];
        try { await prepareHero(m.hero); } catch (e) { failed.push(m.name); log(`MVP: ${m.name} skipped - the game files of ${m.heroName || m.hero} could not be read (${e && e.message || e})`, 'warn'); continue; }
        try { const c = await request('mvpchain', { vanilla: vanillaDir(), char: m.hero, skin: m.skin }); if (c && c.chain && c.chain.length) chain = c.chain.map(String); } catch (_) { /* no parent info: only the skin itself */ }
        const sf = sfxRec.find(e => e && e.name === m.name), voice = sf && /^\d{3}$/.test(String(sf.sfx)) && String(sf.sfx) !== tg(m) ? String(sf.sfx) : '';
        setMvpRecord({ char: m.hero, skin: m.skin, target: tg(m), chain, name: m.name, mvp: true, bg: true, pt: false, look: true, voice, have: [] });
        added.push(m.name); log(`MVP: ${m.heroName || m.hero} skin ${m.skin} (${m.name}) had no MVP scene recorded - added`, 'dim');
      }
      if (clash.length) log(`MVP: ${clash.length} swap(s) share a base skin with another swap and were left out (${clash.slice(0, 3).join(', ')}${clash.length > 3 ? '...' : ''})`, 'dim');
      const info = await syncMvpTable(cli, () => false, { fresh: true });
      const total = mvpRecords().length;
      log(info.ok ? `MVP recheck done: ${added.length ? added.length + ' scene(s) added, ' : 'nothing was missing, '}${total} swap(s) in the MVP mod${info.warns.length ? ', ' + info.warns.length + ' without a scene in the game' : ''}` : 'MVP recheck: the MVP scene mod was not changed (see above)', info.ok ? 'ok' : 'warn');
      return { ok: !!info.ok || !total, checked: swaps.length, added, clash, failed, total, noScene: info.warns.length };
    } finally { C.release(F); }
  });

  // the skin list of a hero (light) only depends on the game's Blueprints: keep every answer on disk next to the saved scan, so expanding the list after a restart is instant
  const lightFile = () => path.join(U(), 'swap-hero-light.json'); let lightMem = null, lightTimer = null;
  const lightLoad = key => { if (!key) return null; if (!lightMem || lightMem.key !== key) { const j = readJson(lightFile(), null); lightMem = { key, heroes: j && j.key === key && j.heroes ? j.heroes : {} }; } return lightMem; };
  const lightSave = () => { clearTimeout(lightTimer); lightTimer = setTimeout(() => { try { if (lightMem) C.writeJson(lightFile(), lightMem); } catch { /* not saved: read again next time */ } }, 800); };
  h('swap:hero', async a => {
    if (!a.light) { await prepareHero(a.char); return request('hero', engineArgs(a)); }
    const lm = lightLoad(scanKey(loadSettings())); if (lm && lm.heroes[a.char]) return lm.heroes[a.char];
    const r = await request('hero', engineArgs(a)); if (lm && r && !r.error && r.skins) { lm.heroes[a.char] = r; lightSave(); } return r;
  });
  h('swap:preflight', a => request('preflight', engineArgs(a)));

  const buildSwap = async a => {
    C.acquire(F); cancelled = false;
    let work = '';
    try {
      const s = loadSettings(), e = env();
      const name = String(a.name || '').trim().replace(/[\\/:*?"<>|]+/g, '_');
      if (!name) throw new Error('Give the mod a name.');
      const wantInstall = s.install, wantLoose = !!(s.keepLoose || !s.install);
      if (wantInstall && !SUFFIX.test(name)) throw new Error('The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.');
      if (wantInstall && !e.exeFound) throw new Error('Installing needs rivals-cli.exe. Set the Rivals Toolkit folder in Settings, or switch off "Install into the game".');
      if (wantInstall && !e.gameFound) throw new Error('Marvel Rivals folder not found. Set it in Settings.');
      if (wantLoose && !s.outDir) throw new Error('Choose an output folder first (Settings > Output).');
      await prepareHero(a.char);

      work = path.join(U(), 'work', String(Date.now())); fs.mkdirSync(work, { recursive: true });
      let appVer = ''; try { appVer = require('../../package.json').version; } catch { /* unknown */ }
      log(`Building in a temporary folder, then ${wantInstall ? 'installing with rivals-cli' : 'saving the loose folder'}...${appVer ? ' (Rivals Mods Suite ' + appVer + ')' : ''}`, 'dim');
      if (a.parts && a.parts.test) log('TEST BUILD: Blueprints only - no sounds, skin-table changes, MVP, intro or portrait. Turn "Test build" off and build again for a normal swap.', 'warn');
      let ptHave = [];
      let mvpChain = null;                           // the MVP scene / Costumes background swap is written later, into the one shared table mod (syncMvpTable)
      const wantVoice = loadSettings().source === 'game' && String(a.sfx || 'same') !== 'default' && !(a.parts && a.parts.anim === false) ? (String(a.sfx || 'same') === 'same' ? String(a.newSkin || '') : String(a.sfx)) : '';   // the skin whose spoken lines (hero voice, breathing) the swap takes
      const wantLook = loadSettings().source === 'game' && !(a.parts && a.parts.child === false) && !(a.parts && a.parts.test);   // the skin's hair/cloth collision shapes + accessory sockets (game skin table) follow its model
      const wantMvp = !!(a.parts && a.parts.mvp), wantBg = !!(a.parts && a.parts.bg), wantPt = !!(a.parts && a.parts.pt) && String(a.target || '001') === '001';
      if ((wantMvp || wantBg || wantPt || wantLook || /^\d{3}$/.test(wantVoice)) && loadSettings().source === 'game') {
        mvpChain = [String(a.newSkin)];
        try { const c = await request('mvpchain', { vanilla: vanillaDir(), char: String(a.char), skin: String(a.newSkin) }); if (c && c.chain && c.chain.length) mvpChain = c.chain.map(String); } catch (_) { /* no parent info: only the skin itself */ }
        if (wantPt) { try { const art = await require('../../lib/skinart').ensure({ cli: C.makeCli(F), gameRoot: e.gameRoot, cacheDir: path.join(U(), 'MRSwapperData'), tmpDir: path.join(U(), 'MRSwapperData'), hero: String(a.char), jobs: 1 }); ptHave = Object.keys(art.shows || {}).filter(k => k.startsWith(String(a.char))).map(k => k.slice(4)); } catch (_) { /* no pictures: the portrait stays as it is */ } }
      }
      const r = await request('build', { ...engineArgs(a), outDir: work, name });
      const res = { ok: !!r.ok, name, engineOk: !!r.ok, installed: false, loose: '', modsDir: e.modsDir };
      if (!r.ok) log('The engine reported problems (see above) - nothing was installed.', 'err');
      if (r.ok && !(loadSettings().source === 'game' && !(a.parts && (a.parts.child === false || a.parts.test)))) log('Weapon cues: not copied (' + (loadSettings().source !== 'game' ? 'the Blueprint source is a folder, not the game' : 'the Blueprints option is off or this is a test build') + ')', 'dim');
      if (r.ok && loadSettings().source === 'game' && !(a.parts && (a.parts.child === false || a.parts.test))) {   // the weapon in a match comes from per-skin cue Blueprints, which the engine does not touch
        try { require('../../lib/cuecopy').swapWeaponCues({ vanilla: vanillaDir(), out: r.out, char: String(a.char), S: String(a.newSkin), D: String(a.target || '001'), log }); }
        catch (e) { log('Weapon cues: skipped (' + (e && e.message || e) + ')', 'warn'); }
        try { await require('../../lib/weaponsweep').ensure({ cli: C.makeCli(F), cache: cache(), version: appVer, log }); }       // once per game version: a per-hero list of the weapon files, for checking
        catch (e) { log('Weapon sweep: not written (' + (e && e.message || e) + ')', 'dim'); }
      }
      if (r.ok) {                                  // No Shake has priority: drop any package it also changes from the swap
        const ov = pruneOverlap(r.out, readManifest(path.join(U(), 'noshake-manifest.json')));
        if (ov.removed.length) log(`No Shake takes priority: ${ov.removed.length} package(s) also used by the No Shake mod were left out of this swap (${ov.removed.slice(0, 3).map(k => k.split('/').pop()).join(', ')}${ov.removed.length > 3 ? '...' : ''})`, 'warn');
      }

      if (r.ok && wantInstall) {
        const inst = await installMod({ cli: C.makeCli(F), srcDir: r.out, modName: name, keepBackup: s.keepBackup, backupDir: s.backupDir || path.join(U(), 'backups'),
          verify: s.verify, obfuscate: s.obfuscate, emit, cancelled: () => cancelled });
        res.installed = inst.installed; res.name = inst.name; res.ok = inst.ok; res.verified = inst.verified; res.cancelled = !!inst.cancelled;
        if (inst.installed && inst.ok) rememberMod(inst.name, true);
      }
      if (r.ok && wantInstall && res.installed && res.ok) {   // this hero's MVP scene choice goes into the one shared MVP table mod
        const had = mvpRecords().some(x => x.char === String(a.char) && String(x.target || '001') === String(a.target || '001'));
        setMvpRecord(mvpChain ? { char: String(a.char), skin: String(a.newSkin), target: String(a.target || '001'), chain: mvpChain, name: res.name, mvp: wantMvp, bg: wantBg, pt: wantPt, look: wantLook, lookState: !(a.parts && a.parts.lookState === false), lookRes: !(a.parts && a.parts.lookRes === false), lookFiles: !(a.parts && a.parts.lookFiles === false), voice: /^\d{3}$/.test(wantVoice) && wantVoice !== String(a.target || '001') ? wantVoice : '', have: ptHave } : { char: String(a.char), target: String(a.target || '001'), name: res.name, clear: true });
        if (mvpChain || had) { try { await syncMvpTable(C.makeCli(F), () => cancelled, { hero: a.char }); } catch (e) { log('MVP: could not update the MVP table mod (' + (e.message || e) + ')', 'warn'); } }
      }
      if (r.ok && (res.installed || !wantInstall)) {   // remember the sound choice: No Shake's montages must carry it too
        let eff = String(a.sfx || 'same') === 'same' ? String(a.newSkin || '') : String(a.sfx);
        if (r && /^\d{3}$/.test(String(r.animTag || ''))) eff = String(r.animTag);     // the tag the sounds carry inside the animations (002 -> 502 for a skin with its own SoundTable): No Shake's montages must use that one
        const animOn = !(a.parts && a.parts.anim === false) && String(a.sfx || 'same') !== 'default' && /^\d{3}$/.test(eff);
        recordSwapSfx(path.join(U(), 'swap-sfx.json'), animOn && wantInstall ? { char: String(a.char), sfx: eff, target: String(a.target || '001'), name: res.name } : { char: String(a.char), clear: true });
      }
      // a loose folder is kept when asked for, when not installing, and for inspection when something went wrong
      if (s.outDir && (wantLoose || !res.ok)) {
        fs.mkdirSync(s.outDir, { recursive: true });
        const dest = uniqueDir(s.outDir, path.basename(r.out)); fs.cpSync(r.out, dest, { recursive: true }); res.loose = dest;
        log(`Loose mod folder saved: ${dest}`, 'dim');
        if (!wantInstall && r.ok) log(`Next: repack the folder "${path.basename(dest)}" into your pak as usual.`, 'dim');
      }
      emit({ type: 'done', result: res }); return res;
    } finally {
      C.release(F);
      if (work) try { fs.rmSync(work, { recursive: true, force: true }); } catch {}
    }
  };
  h('swap:build:start', buildSwap);
  h('swap:build:cancel', () => { cancelled = true; C.cancelCli(F); return true; });

  // ---- installed Skin Swap mods: find them by name (a prefix of the user's own is fine), check them, remove the broken or all of them
  const heroNames = () => HEROLIB.load(C.readJson(path.join(__dirname, '..', 'noimpact', 'data', 'heroes.json'), {}), C.heroFiles());
  async function installedSwaps(cli) {
    const names = heroNames(), byName = new Map(Object.entries(names).map(([id, n]) => [String(n).replace(/[^A-Za-z0-9]+/g, '').toLowerCase(), id])), mine = swapMods();
    const all = await EDITM.listMods(cli), out = [], files = modFiles();
    const mvpName = String((readJson(mvpFile(), {}) || {}).mod || mvpModName()).toLowerCase();
    for (const m of all) {
      if (m.name.toLowerCase() === mvpName) continue;                              // the shared MVP scene mod has its own card
      const x = /^!*(.+?)_(\d{3})(?:_on_(\d{3}))?_\d+_P$/i.exec(m.name); const hero = x ? SDET.heroOf(byName, x[1]) : '';
      if (hero || mine.has(m.name)) out.push({ name: m.name, enabled: m.enabled, hero, heroName: names[hero] || '', skin: x ? x[2] : '', target: x && x[3] || '', remembered: mine.has(m.name), size: (files.get(m.name.toLowerCase()) || []).reduce((a, f) => a + f.size, 0) });
    }
    return out;
  }
  async function mvpInfo(cli) {                    // the shared MVP scene / hero intro mod, if it is installed
    const name = String((readJson(mvpFile(), {}) || {}).mod || mvpModName()), m = (await EDITM.listMods(cli)).find(x => x.name.toLowerCase() === name.toLowerCase());
    return m ? { name: m.name, enabled: m.enabled !== false, heroes: new Set(mvpRecords().map(r => r.char)).size, size: (modFiles().get(m.name.toLowerCase()) || []).reduce((a, f) => a + f.size, 0) } : null;
  }
  h('swap:mods:list', async () => { const cli = C.makeCli(F); return { mods: await installedSwaps(cli), mvp: await mvpInfo(cli) }; });
  h('swap:mods:enable', async ({ name, on }) => {   // switch a mod on/off the way the mod managers do: files get / lose a .disabled ending
    const list = modFiles().get(String(name || '').toLowerCase()) || []; if (!list.length) return { ok: false, error: 'files not found in ~mods' };
    try { for (const { file } of list) { const dis = /\.disabled$/i.test(file); if (on && dis) fs.renameSync(file, file.replace(/\.disabled$/i, '')); else if (!on && !dis) fs.renameSync(file, file + '.disabled'); } return { ok: true }; }
    catch (e) { return { ok: false, error: String(e.message || e) }; }
  });
  h('swap:mods:broken', async list => {            // which of these mods do not pass `mods check` (several at once, like the extraction; progress goes to the log)
    const cli = C.makeCli(F), names = (list || []).slice(0, 200), n = names.length, why = new Array(n).fill(null), jobs = C.jobLimit(loadSettings().speed); let done = 0;
    log(`Checking ${n} swap mod(s) with rivals-cli (mods check${jobs > 1 ? ', ' + Math.min(jobs, n) + ' at a time' : ''})...`, 'dim');
    await X.pool(jobs, n, async i => {
      const name = names[i];
      try { const c = await EDITM.checkMod(cli, name), f = (c.steps || []).find(x => x.status === 'fail'); if (c.code !== 0 || f) why[i] = (f || {}).name || 'check failed'; }
      catch (e) { why[i] = String(e.message || e).slice(0, 120); }
      done++; emit({ type: 'progress', done, total: n, label: 'Checking' }); log(`${done}/${n}: ${name} - ${why[i] ? 'BROKEN (' + why[i] + ')' : 'ok'}`, why[i] ? 'warn' : 'dim');
    });
    const bad = names.map((name, i) => why[i] ? { name, why: why[i] } : null).filter(Boolean);
    emit({ type: 'progress', done: 0, total: 0, label: '' });
    log(bad.length ? `Check done: ${bad.length} of ${n} broken. Press "Fix ${bad.length} broken" to build them again.` : `Check done: all ${n} swap mod(s) are fine.`, bad.length ? 'warn' : 'ok');
    return { bad };
  });
  h('swap:mods:fix', async list => {               // each broken swap is built again from its name (hero, skin, base skin) with the current settings, then checked
    const cli = C.makeCli(F), names = (list || []).slice(0, 200), n = names.length, fixed = [], still = [], gm = loadSettings().source === 'game';
    const by = new Map((await installedSwaps(cli)).map(m => [m.name, m]));
    log(`Fixing ${n} broken swap mod(s): each is built again from its name with your current Skin Swap settings and checked.`, 'dim');
    for (let i = 0; i < n; i++) {
      const name = names[i], m = by.get(name); emit({ type: 'progress', done: i, total: n, label: 'Fixing ' + name });
      if (!m || !m.hero || !m.skin) { still.push({ name, why: 'its name does not show the hero and skin it was built from' }); log(`${i + 1}/${n}: ${name} - cannot be rebuilt (the name does not show the hero and skin)`, 'warn'); continue; }
      log(`${i + 1}/${n}: ${name} - building ${m.heroName || m.hero} skin ${m.skin}${m.target && m.target !== '001' ? ' on ' + m.target : ''} again...`, 'dim');
      try {
        const r = await buildSwap({ char: m.hero, newSkin: m.skin, target: m.target || '001', sfx: 'same', name, parts: { child: true, show: true, like: true, soundTable: true, gas: true, anim: true, mvp: gm, bg: gm, pt: gm } });
        if (!r || !r.ok || !r.installed) throw new Error(r && r.cancelled ? 'cancelled' : 'the build did not finish (see the log above)');
        const c = await EDITM.checkMod(cli, name), f = (c.steps || []).find(x => x.status === 'fail');
        if (c.code !== 0 || f) { const why = (f || {}).name || 'check failed'; still.push({ name, why }); log(`${i + 1}/${n}: ${name} - rebuilt, but the check still fails (${why})`, 'warn'); }
        else { fixed.push(name); log(`${i + 1}/${n}: ${name} - fixed`, 'ok'); }
      } catch (e) { const why = String(e.message || e).slice(0, 160); still.push({ name, why }); log(`${i + 1}/${n}: ${name} - could not be fixed (${why})`, 'err'); }
    }
    emit({ type: 'progress', done: 0, total: 0, label: '' });
    log(`Fix done: ${fixed.length} fixed${still.length ? ', ' + still.length + ' still broken' : ''}.`, still.length ? 'warn' : 'ok');
    return { fixed, still };
  });
  h('swap:mods:delete', async list => {
    const cli = C.makeCli(F), done = [], failed = [], nRec = mvpRecords().length;
    for (const name of list || []) {
      try { const r = await uninstallMod(cli, name); if (r.ok) { recordSwapSfx(path.join(U(), 'swap-sfx.json'), { removeName: name }); setMvpRecord({ removeName: name }); rememberMod(name, false); done.push(name); } else failed.push({ name, why: r.error || 'not removed' }); }
      catch (e) { failed.push({ name, why: String(e.message || e) }); }
    }
    if (done.length) { log(`Removed ${done.length} Skin Swap mod(s) from ~mods`, 'ok'); if (mvpRecords().length !== nRec) { try { await syncMvpTable(cli); } catch (e) { log('MVP: could not update the MVP table mod (' + (e.message || e) + ')', 'warn'); } } else log('No MVP scene, background or portrait in these swaps - the MVP table was left alone', 'dim'); C.runAfterBuild(F); }
    return { done, failed };
  });
  h('swap:mod:uninstall', async name => { const nRec = mvpRecords().length; const r = await uninstallMod(C.makeCli(F), name); if (r.ok) { recordSwapSfx(path.join(U(), 'swap-sfx.json'), { removeName: name }); setMvpRecord({ removeName: name }); rememberMod(name, false); } if (r.ok) { log(`Removed ${name} from ~mods`, 'ok'); if (mvpRecords().length !== nRec) { try { await syncMvpTable(C.makeCli(F)); } catch (e) { log('MVP: could not update the MVP table mod (' + (e.message || e) + ')', 'warn'); } } else log('No MVP scene, background or portrait in this swap - the MVP table was left alone', 'dim'); C.runAfterBuild(F); } return r; });

}

module.exports = { id: F, register, stop: () => { stopBridge(); C.cancelCli(F); } };
