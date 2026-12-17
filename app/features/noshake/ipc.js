'use strict';
/** No Shake (QoL Modding): scan the camera files of the heroes in scope, per-ability switches, build/verify/install, update detection (channels prefixed "ns:"). */
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const C = require('../../core');
const X = require('../../lib/extract');
const P = require('./plan');
const { build } = require('./build');
const M = require('./montage');
const AN = require('./abilitynames');
const EDIT = require('./edit');
const TW = require('./tweaks');
const SD = require('./swapdetect');
const SK = require('./skinnames');
const { recordSwapSfx } = require('./overlap');
const { uninstallMod } = require('../../lib/install');

const F = 'noshake';
const { U, readJson, writeJson, loadSettings, saveSettings, env } = C;
const emit = evt => C.emit(F, evt);
const HERO_BASE = readJson(path.join(__dirname, '..', 'noimpact', 'data', 'heroes.json'), {});
const HEROES = { ...HERO_BASE };
/** heroes the ids lists name that the bundled list does not: they are planned, built and listed like the others */
function refreshHeroes() { if (require('../../lib/heroes').refresh(HEROES, HERO_BASE, C.heroFiles()).length || P.DEFAULT_HEROES.length !== Object.keys(HEROES).length) P.DEFAULT_HEROES.splice(0, P.DEFAULT_HEROES.length, ...Object.keys(HEROES).sort()); }
let cancelled = false;
const S = { plan: null, sig: '', hash: '', scannedAt: 0 };

// ---- persisted state: what was built, from which game files; and the manifest the Skin Swap tab reads
const stateFile = () => path.join(U(), 'noshake-state.json');
const manifestFile = () => path.join(U(), 'noshake-manifest.json');
const state = () => readJson(stateFile(), null);
const gameSig = () => { const e = env(); return e.gameFound ? X.signature(X.listContainers(e.gameRoot, true)) : ''; };

/** Reads the camera files of the heroes in scope from the game (one rivals-cli asset list per hero, several at once) and builds the plan. */
async function scanGame(cli, stopped = () => false, jobs = 1) {
  const heroes = P.activeHeroes(P.DEFAULT_HEROES);
  const got = new Array(heroes.length); let next = 0, failed = null;
  const worker = async () => {
    while (next < heroes.length && !failed && !stopped()) {
      const i = next++, h = heroes[i];
      const r = await cli.run(['asset', 'list', 'game', '--filter', `/${h}/`], { json: true });
      const l = r.docs.find(Array.isArray); if (!l) { if (!stopped()) failed = new Error(`rivals-cli returned no list for hero ${h}: ${r.error || 'no result'}`); return; }
      got[i] = l.filter(e => typeof e === 'string' && /\/(?:AbilitySystem|Characters)\//i.test(e));      // nothing else is kept in memory
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(jobs, heroes.length)) }, worker));
  if (stopped()) return null; if (failed) throw failed;
  const lists = got.flat(), montages = heroes.flatMap((h, i) => M.discoverEntries(got[i], h));
  // shared camera files (landing, taking hits ...): game-wide lists of every CameraShake / CameraInterp package; the ones outside every hero's folders become the "Misc" card
  const shared = [];
  try {
    for (const word of ['CameraShake', 'CameraInterp']) {
      if (stopped()) return null;
      const r = await cli.run(['asset', 'list', 'game', '--filter', word], { json: true }), l = r.docs.find(Array.isArray);
      if (!l) throw new Error(r.error || 'no result');
      for (const e of l) if (typeof e === 'string' && P.isSharedCamera(e)) shared.push(e);
    }
    try {                                                // shakes that are not called CameraShake (103531_Shake, VFX/BluePrint/BP_..._Shake); optional
      const r = await cli.run(['asset', 'list', 'game', '--filter', '_Shak'], { json: true }), l = r && r.docs && r.docs.find(Array.isArray);
      if (l) for (const e of l) if (typeof e === 'string' && (P.locateVfx(e) || (P.locate(e) && P.assetKind(e)))) lists.push(e);
    } catch {}
  } catch (e) { if (!stopped()) emit({ type: 'log', line: 'Misc (shared camera files) could not be listed: ' + (e && e.message || e), level: 'warn' }); }
  const plan = P.buildPlan({ abilityEntries: lists, animEntries: lists, heroes, montages, sharedEntries: shared });
  try {                                                  // ability names from the game's string tables (not fatal when unreadable)
    const t0 = Date.now(), ids = plan.heroes.map(h => h.hero).filter(h => /^\d{4}$/.test(h));
    const nm = await AN.load({ cli, heroes: ids, jobs, stopped });
    if (stopped()) return null;
    const named = AN.apply(plan, nm.names, AN.english());
    emit({ type: 'log', line: `Ability names: read ${nm.read} of ${ids.length} hero string table(s), ${named} abilities named (${((Date.now() - t0) / 1000).toFixed(1)}s)${nm.missing.length ? '; no table for ' + nm.missing.slice(0, 6).join(', ') + (nm.missing.length > 6 ? '...' : '') : ''}`, level: nm.read ? 'dim' : 'warn' });
  } catch (e) { emit({ type: 'log', line: 'Ability names could not be read: ' + (e && e.message || e), level: 'warn' }); }
  return plan;
}

// ---- saved scan: the plan only (package names per hero and ability), compressed, valid while the game files stay the same
const zlib = require('zlib');
const CACHE_V = 7;
const cacheFile = () => path.join(U(), 'noshake-scan.json.gz');
const rosterSig = () => crypto.createHash('sha1').update(P.activeHeroes(P.DEFAULT_HEROES).join(',')).digest('hex').slice(0, 12);
function saveScan(plan, sig) {
  if (!sig) return;
  try {
    const slim = JSON.parse(JSON.stringify(plan)); for (const h of slim.heroes) for (const a of h.abilities) for (const x of a.assets) if (x.key === String(x.path).toLowerCase()) delete x.key;   // rebuilt on load
    fs.writeFileSync(cacheFile(), zlib.gzipSync(JSON.stringify({ v: CACHE_V, sig, roster: rosterSig(), at: Date.now(), plan: slim }), { level: 9 }));
  } catch (e) { C.crashLog('noshake scan cache save ' + (e && e.message || e)); }
}
function loadScan() {
  try {
    const sig = gameSig(); if (!sig || !fs.existsSync(cacheFile())) return null;
    const c = JSON.parse(zlib.gunzipSync(fs.readFileSync(cacheFile())).toString('utf8'));
    if (c.v !== CACHE_V || c.sig !== sig || c.roster !== rosterSig() || !c.plan || !Array.isArray(c.plan.heroes)) return null;
    for (const h of c.plan.heroes) for (const a of h.abilities) for (const x of a.assets) if (!x.key) x.key = x.path.toLowerCase();
    try { AN.apply(c.plan, {}, AN.english()); } catch {}               // English names are applied on every load: the saved scan holds the labels of the day it was made
    return { plan: c.plan, sig, at: c.at };
  } catch { return null; }
}
/** the plan to use: the one in memory or the saved one while the game files are unchanged, else a scan of the game */
function useSaved() {
  if (S.plan && S.sig && S.sig === gameSig()) return true;
  const c = loadScan(); if (!c) return false;
  S.plan = c.plan; S.sig = c.sig; S.hash = P.planHash(c.plan, crypto); S.scannedAt = c.at; return true;
}

/** everything about camera movement that changes what a build contains: the global switch (keep the game's CameraInterp or zero it) and the heroes/abilities on the zero list (old state files held just the boolean) */
const interpTok = s => `${s.nsInterp !== false ? 1 : 0}|${[...(s.nsInterpHeroZero || [])].sort().join(',')}|${[...(s.nsInterpZero || [])].sort().join(',')}`;
const stInterp = st => (st && typeof st.interp === 'boolean') ? `${st.interp ? 1 : 0}||` : (st ? st.interp : undefined);
function view(plan) {
  const s = loadSettings(); const off = new Set(s.nsOff || []), heroOff = new Set(s.nsHeroOff || []), kOff = new Set(s.nsInterpZero || []), kHero = new Set(s.nsInterpHeroZero || []);
  return {
    heroes: plan.heroes.filter(h => h.hero !== P.MISC).map(h => ({ hero: h.hero, name: HEROES[h.hero] || ('Hero ' + h.hero), on: !heroOff.has(h.hero), zeroInterp: kHero.has(h.hero),
      abilities: h.abilities.map(a => ({ key: a.key, dirId: a.dirId, label: a.label, nameZh: a.nameZh || '', named: a.named, type: a.type, gas: a.gas, slot: a.slot, counts: a.counts, on: !off.has(a.key), zeroOwn: kOff.has(a.key), zeroInterp: kOff.has(a.key) || kHero.has(h.hero),
        assets: a.assets.map(x => ({ name: x.name, kind: x.kind })) })) })),
    total: plan.heroes.filter(h => h.hero !== P.MISC).reduce((n, h) => n + h.abilities.reduce((m, x) => m + x.assets.length, 0), 0), interp: s.nsInterp !== false
  };
}
function status() {
  const st = state(); const sig = S.sig || gameSig(); const e = env();
  if (!st) return { kind: 'never', text: 'No mod built yet.' };
  const changedGame = !!sig && st.sig !== sig, changedPlan = !!S.hash && st.hash !== S.hash, curSfx = M.sigOf(currentSwapSfx()), changedSfx = loadSettings().nsSfxCheck !== false && st.sfxSig !== undefined && st.sfxSig !== curSfx;
  if (st.failedSig && (st.failedSig === sig + '|' + curSfx + '|' + interpTok(loadSettings()) || st.failedSig === sig + '|' + curSfx)) return { kind: 'failed', text: 'The last rebuild after a game update failed checks. The installed mod is from the old game files.', builtAt: st.at, error: st.error };
  const changedInterp = stInterp(st) !== undefined && stInterp(st) !== interpTok(loadSettings());
  if (changedInterp && !changedGame && !changedPlan && !changedSfx) return { kind: 'update', text: 'The camera movement settings (the switch or the zero list) changed since the last build - rebuild to apply them.', builtAt: st.at };
  if (changedSfx && !changedGame && !changedPlan) return { kind: 'update', text: "Skin Swap's sound choice changed since the last build - rebuild so the montages keep the swapped sounds.", builtAt: st.at };
  if (changedGame || changedPlan) return { kind: 'update', text: changedPlan ? 'The game added, removed or renamed camera files since the last build.' : 'The game files changed since the last build (update).', builtAt: st.at };
  return { kind: 'current', text: 'Up to date with the game files.', builtAt: st.at, packages: st.packages, modsFound: e.modsFound };
}

function pruneBadSettings() { const s = loadSettings(); if (!/_\d+_P$/.test(s.nsModName || '')) saveSettings({ nsModName: C.DEFAULTS.nsModName }); }

let autoSfxRef = null;
const emitDefault = evt => emit(evt);
const dur = EDIT.dur;
const swapSfxFile = () => path.join(U(), 'swap-sfx.json');
/** the skins whose montages the swapped abilities play (Skin Swap's skin-table records): No Shake zeroes their camera curves too */
const swapSkins = swapSfx => { let recs = []; try { recs = (readJson(path.join(U(), 'swap-mvp.json'), {}) || {}).entries || []; } catch { /* none recorded */ } return M.skinsByHero(recs, swapSfx); };
/** Skin Swap's sound choice for the heroes in scope (what the montages must carry) */
const currentSwapSfx = () => { const act = new Set(P.activeHeroes(P.DEFAULT_HEROES)); return M.readSwapSfx(swapSfxFile()).filter(e => act.has(e.char)); };
/** the recorded sound choice plus Skin Swap mods found by name for heroes that have none. Detected ones are recorded, so later steps agree. */
async function effectiveSwapSfx(cli, emit, record = true) {
  let rec = currentSwapSfx(); let found = [];
  try {
    const act = new Set(P.activeHeroes(P.DEFAULT_HEROES)), names = (await EDIT.listMods(cli)).map(m => m.name); found = SD.detectSwapMods(names, HEROES).filter(e => act.has(e.char));
    // a Skin Swap mod that was deleted (by hand, outside the app) must not keep its sound choice: the No Shake mod would go on carrying it
    const live = new Set(names.map(n => String(n).replace(/(\.disabled)?$/i, '').replace(/\.pak$/i, '').toLowerCase()));
    const gone = rec.filter(e => e.name && !live.has(String(e.name).replace(/\.pak$/i, '').toLowerCase()));
    for (const e of gone) { if (record) recordSwapSfx(swapSfxFile(), { removeName: e.name }); if (emit && record) emit({ type: 'log', line: `Skin Swap mod ${e.name} is no longer installed - its sound choice for ${HEROES[e.char] || e.char} is dropped`, level: 'dim' }); }
    if (gone.length) rec = rec.filter(e => !gone.includes(e));
  } catch { /* the mod list is only a help here */ }
  const add = SD.mergeSwapSfx(rec, found).filter(e => e.detected);
  if (!record) { const all = SD.mergeSwapSfx(rec, found); all.recBefore = rec; return all; }
  for (const e of add) { recordSwapSfx(swapSfxFile(), e); if (emit) emit({ type: 'log', line: `Skin Swap mod ${e.name}: sound choice ${HEROES[e.char] || e.char} <- ${SK.skinLabel(skinNames(), e.char, e.sfx)} found from its name`, level: 'dim' }); }
  const all = add.length ? currentSwapSfx() : rec.slice(); all.recBefore = rec; return all;
}
const mapOf = list => Object.fromEntries((list || []).map(e => [e.char, e.sfx + '/' + e.target]));
/** which heroes' montages must be made again: new, changed or dropped sound choices. recBefore: the recorded choice before name detection. */
function sfxTodo(st, mod, recBefore, all) {
  const ours = st && st.name === mod, cur = mapOf(all);
  if (ours && st.sfxMap) return Object.keys({ ...cur, ...st.sfxMap }).filter(c => cur[c] !== st.sfxMap[c]);
  if (ours && st.sfxSig !== undefined && st.sfxSig === M.sigOf(recBefore)) return all.filter(e => !recBefore.some(r => r.char === e.char)).map(e => e.char);
  return Object.keys(cur);
}
const skinNames = () => { const st = loadSettings(); return SK.loadSkinNames([st.ids, path.join(U(), 'MRSwapperData', 'MarvelRivalsCharacterIDs.md'), path.join(C.ENGINE_DIR, 'hero_id.txt')].filter(Boolean)); };
const animName = s => String(s.nsModName).replace(/_\d+_P$/, m => 'Anim' + m);          // only the fallback / old two-mod layout

async function runBuild({ dryRun = false, auto = false } = {}) {
  const cli = C.makeCli(F); C.acquire(F); cancelled = false; const s = loadSettings(); let prep = null;
  try {
    if (auto) emit({ type: 'log', line: 'The game files or Skin Swap\'s sound choice changed since the last No Shake build - rebuilding automatically', level: 'warn' });
    let plan;
    if (!auto && useSaved()) { plan = S.plan; emit({ type: 'log', line: 'Using the saved scan (the game files have not changed since it was made)', level: 'dim' }); }
    else { emit({ type: 'log', line: 'Reading the camera files from the game (rivals-cli asset list)...' }); plan = await scanGame(cli, () => cancelled, C.jobLimit(s.speed)); S.plan = plan; S.sig = gameSig(); S.hash = P.planHash(plan, crypto); S.scannedAt = Date.now(); saveScan(plan, S.sig); }
    emit({ type: 'plan', plan: view(plan), status: status() });
    const off = new Set(s.nsOff || []), heroOff = new Set(s.nsHeroOff || []);
    const sweeps = P.planSweeps(plan, { off, heroOff, interp: s.nsInterp !== false, interpZero: new Set(s.nsInterpZero || []), interpHeroZero: new Set(s.nsInterpHeroZero || []) });
    const wanted = P.planMontages(plan, { off, heroOff });
    if (!sweeps.length && !wanted.length) throw new Error('Nothing is switched on.');
    const swapSfx = await effectiveSwapSfx(cli, emit);
    const common = { cli, jobs: C.jobLimit(s.speed), keepBackup: s.keepBackup, backupDir: s.backupDir || path.join(U(), 'backups'), verify: s.verify, dryRun, emit, cancelled: () => cancelled };
    const sweepArgs = { ...common, sweeps, modName: s.nsModName, obfuscate: s.obfuscate };
    if (wanted.length) prep = await M.prepareMontages({ cli, jobs: C.jobLimit(s.speed), gameRoot: env().gameRoot, wanted: M.withSkinCopies(wanted, swapSkins(swapSfx)), workDir: path.join(U(), 'ns-montage-work'), labelOf: e => `${HEROES[e.char] || e.char} <- ${SK.skinLabel(skinNames(), e.char, e.sfx)}`, swapSfx, keepMoves: s.nsInterp === false, keepMovesOff: [...(s.nsInterpHeroZero || [])], emit, cancelled: () => cancelled });
    let res;
    if (prep && prep.cancelled) { emit({ type: 'log', line: 'Cancelled. Nothing was installed.', level: 'warn' }); res = { ok: false, cancelled: true, installed: false, failed: [], violations: [], keys: [], perAbility: {} }; }
    else {
      const useMont = !!(prep && prep.ok);
      if (sweeps.length) {
        try { res = await build({ ...sweepArgs, seedDir: useMont ? prep.src : null, montageKeys: useMont ? prep.keys : [] }); }
        catch (e) { if (!(e && e.seed && useMont)) throw e; emit({ type: 'log', line: e.message, level: 'err' }); res = { ok: false, installed: false, failed: [{ entry: 'montages', reason: e.message }], violations: [], keys: [], perAbility: {} }; }
        if (useMont && !res.ok && !res.cancelled) {          // fall back to the old layout: shake mod + a montage mod of its own
          emit({ type: 'log', line: 'The single-mod build did not work - building the camera mod and the montages as two mods instead', level: 'warn' });
          res = await build(sweepArgs);
          if (res.ok && !res.cancelled && !dryRun) {
            const r = await M.installSeparate({ ...common, modName: animName(s) }, prep); res.twoMods = true;
            if (r.ok) { res.installed = res.installed || r.installed; res.keys = [...(res.keys || []), ...prep.keys]; } else { res.ok = false; res.failed = [...(res.failed || []), { entry: 'montages', reason: 'the montage mod was not installed - see the log' }]; }
          } else if (res.ok && dryRun) res.keys = [...(res.keys || []), ...prep.keys];
        } else if (useMont && res.ok) res.keys = [...(res.keys || []), ...prep.keys];
        else if (prep && !useMont) emit({ type: 'log', line: 'No montage could be used - only the camera shake/interp part was built', level: 'warn' });
      } else {                                               // only montages are switched on
        emit({ type: 'log', line: 'Only montages are switched on - the camera shake/interp part is not built', level: 'dim' });
        res = { ok: false, installed: false, dryRun, swept: 0, perAbility: {}, failed: [], violations: [], keys: [], emptyAbilities: [], final: s.nsModName };
        if (!useMont) res.failed.push({ entry: 'montages', reason: 'no montage matches the game files' });
        else if (dryRun) { res.ok = true; res.keys = prep.keys; }
        else { const r = await M.installSeparate({ ...common, modName: s.nsModName }, prep); res.ok = r.ok; res.installed = r.installed; res.final = r.name; res.cancelled = r.cancelled; if (r.ok) res.keys = prep.keys; }
      }
      if (res.ok && res.installed && !dryRun && !res.twoMods) {      // clear out the old two-mod layout
        for (const n of new Set([animName(s), 'zzNoShakeAnim_9999999_P'])) if (n !== s.nsModName) { const rm = await uninstallMod(cli, n); if (rm.ok) emit({ type: 'log', line: `removed the old separate montage mod ${n} - the montages are now inside ${s.nsModName}`, level: 'dim' }); }
      }
    }
    if (!dryRun) {
      const prev = state() || {};
      if (res.ok && res.installed) {
        writeJson(stateFile(), { sig: S.sig, hash: S.hash, sfxSig: M.sigOf(swapSfx), sfxMap: mapOf(swapSfx), interp: interpTok(s), at: new Date().toISOString(), packages: res.keys.length, name: res.final, perAbility: res.perAbility, montages: prep && prep.ok ? prep.used : 0, sfxChars: swapSfx.map(e => e.char), sfxClean: [...new Set(wanted.map(w => w.hero))].filter(h => !swapSfx.some(e => e.char === h)), twoMods: !!res.twoMods });
        writeJson(manifestFile(), { name: res.final, at: new Date().toISOString(), keys: res.keys });
      } else if (!res.cancelled && prev.sig && (prev.sig !== S.sig || prev.sfxSig !== M.sigOf(swapSfx) || (stInterp(prev) !== undefined && stInterp(prev) !== interpTok(s)))) {
        writeJson(stateFile(), { ...prev, failedSig: S.sig + '|' + M.sigOf(swapSfx) + '|' + interpTok(s), error: (res.violations && res.violations[0]) || (res.failed && res.failed[0] && res.failed[0].reason) || 'checks failed' });
      }
    }
    res.status = status(); emit({ type: 'done', result: { ...res, keys: undefined } }); return { ...res, keys: undefined };
  } finally { if (prep) try { prep.cleanup(); } catch {} C.release(F); }
}

/** On start (and on the tab's first scan): when the game changed since the last build, rebuild by itself - unless the user turned that off. */
async function autoCheck() {
  try {
    const s = loadSettings(), e = env(); const st = state();
    if (!s.nsAutoRun || !st || !e.exeFound || !e.gameFound || !e.usmapFound) return { skipped: true };
    const sig = gameSig(); const full = sig + '|' + M.sigOf(currentSwapSfx()) + '|' + interpTok(s); const interpSame = stInterp(st) === undefined || stInterp(st) === interpTok(s);
    if (!sig || (st.sig === sig && interpSame && (loadSettings().nsSfxCheck === false || st.sfxSig === undefined || st.sfxSig === M.sigOf(currentSwapSfx()))) || st.failedSig === full) return { skipped: true };
    return await runBuild({ auto: true });
  } catch (err) { C.crashLog('noshake autoCheck ' + (err && err.stack || err)); emit({ type: 'log', line: 'Automatic rebuild did not start: ' + (err && err.message || err), level: 'warn' }); return { error: String(err && err.message || err) }; }
}

function register(h0) {
  const h = (name, fn) => h0(name, (...a) => { refreshHeroes(); return fn(...a); });
  pruneBadSettings();
  C.extras[F] = () => ({ userData: U(), defaultHeroes: P.DEFAULT_HEROES });
  h('ns:state', () => { if (!S.plan) useSaved(); return { status: status(), plan: S.plan ? view(S.plan) : null, state: state() }; });
  h('ns:scan', async () => {
    const cli = C.makeCli(F); C.acquire(F, 'scan'); cancelled = false; C.onScanCancel(F, () => { cancelled = true; C.cancelCli(F); });
    try {
      emit({ type: 'log', line: 'Reading the camera files from the game (rivals-cli asset list)...' });
      const t0 = Date.now(); const plan = await scanGame(cli, () => cancelled, C.jobLimit(loadSettings().speed));
      if (cancelled) { emit({ type: 'log', line: 'Scan stopped', level: 'dim' }); return { cancelled: true }; }
      S.plan = plan; S.sig = gameSig(); S.hash = P.planHash(plan, crypto); S.scannedAt = Date.now(); saveScan(plan, S.sig);
      const abilities = plan.heroes.reduce((n, x) => n + x.abilities.length, 0);
      emit({ type: 'log', line: `Found ${plan.total} camera shake / interp / montage packages in ${abilities} ability folders of ${plan.heroes.length} hero(es) (${((Date.now() - t0) / 1000).toFixed(1)}s)`, level: 'ok' });
      return { plan: view(plan), status: status() };
    } catch (e) { if (cancelled) { emit({ type: 'log', line: 'Scan stopped', level: 'dim' }); return { cancelled: true }; } throw e; }
    finally { C.release(F); }
  });
  h('ns:toggle', p => {                                // { ability?:key, hero?:id, on:boolean }
    const s = loadSettings(); const off = new Set(s.nsOff || []), hoff = new Set(s.nsHeroOff || []);
    if (p.ability) { p.on ? off.delete(p.ability) : off.add(p.ability); }
    if (p.hero) { p.on ? hoff.delete(p.hero) : hoff.add(p.hero); }
    if (Array.isArray(p.heroes)) {                      // { heroes:[id], on, withAbilities?: also every ability of those heroes }
      const ids = new Set(p.heroes.map(String)); for (const x of ids) p.on ? hoff.delete(x) : hoff.add(x);
      if (p.withAbilities && S.plan) for (const hh of S.plan.heroes) if (ids.has(hh.hero)) for (const a of hh.abilities) p.on ? off.delete(a.key) : off.add(a.key);
    }
    if (p.allHeroAbilities && S.plan) for (const hh of S.plan.heroes) if (hh.hero === p.allHeroAbilities.hero) for (const a of hh.abilities) p.allHeroAbilities.on ? off.delete(a.key) : off.add(a.key);
    const ko = new Set(s.nsInterpZero || []), kh = new Set(s.nsInterpHeroZero || []);            // CameraInterp exclusion list (abilities / heroes zeroed while the global switch keeps the default): { interpAbility:key | interpHero:id, keep:boolean = on the list }
    if (p.interpAbility) { p.keep ? ko.add(p.interpAbility) : ko.delete(p.interpAbility); }
    if (p.interpHero) { p.keep ? kh.add(p.interpHero) : kh.delete(p.interpHero); if (S.plan) for (const hh of S.plan.heroes) if (hh.hero === p.interpHero) for (const a of hh.abilities) ko.delete(a.key); }       // the hero as a whole replaces its single abilities (on) / goes with them (off)
    if (p.interpHeroExcept) {                           // the hero was on the list as a whole: expand it into its own abilities, minus this one
      const { hero, except } = p.interpHeroExcept; kh.delete(hero);
      if (S.plan) for (const hh of S.plan.heroes) if (hh.hero === hero) for (const a of hh.abilities) if (a.counts && a.counts.interp) a.key === except ? ko.delete(a.key) : ko.add(a.key);
    }
    saveSettings({ nsOff: [...off], nsHeroOff: [...hoff], nsInterpZero: [...ko], nsInterpHeroZero: [...kh] }); return true;
  });
  h('ns:build:start', () => runBuild({}));
  h('ns:build:cancel', () => { cancelled = true; C.cancelCli(F); return true; });
  h('ns:uninstall', async () => { const s = loadSettings(); const r0 = await uninstallMod(C.makeCli(F), animName(s)); await uninstallMod(C.makeCli(F), 'zzNoShakeAnim_9999999_P'); const r = await uninstallMod(C.makeCli(F), s.nsModName); if (!r.ok && r0.ok) r.ok = true; if (r.ok) { try { fs.rmSync(stateFile(), { force: true }); fs.rmSync(manifestFile(), { force: true }); } catch {} emit({ type: 'log', line: `Removed ${s.nsModName} from ~mods`, level: 'ok' }); } return r; });
  // ---- Edit: change an installed No Shake mod without a full rebuild (edits are one-time: the next full build replaces them)
  h('ns:edit:mods', async () => {
    const s = loadSettings(); const cli = C.makeCli(F); const mods = await EDIT.listMods(cli);
    return { mods, current: s.nsModName, built: (state() || {}).name || '' };
  });
  let EDITC = { mod: '', items: [] };                       // what the last Read mod showed (the files in the mod and the ones it lacks), so Apply does not read the mod again
  h('ns:edit:load', async p => {
    const mod = String(p && p.mod || ''); if (!mod) throw new Error('Pick a mod first.');
    const cli = C.makeCli(F); C.acquire(F, 'edit'); const t0 = Date.now();
    try {
      emit({ type: 'log', line: `Reading what ${mod} changes (mods overrides)...` });
      const r = await EDIT.loadMod(cli, mod);
      const label = new Map(); if (S.plan) for (const hh of S.plan.heroes) for (const a of hh.abilities) for (const x of a.assets) label.set(String(x.path || '').toLowerCase().replace(/\.uasset$/i, ''), a.label || '');
      const items = r.items.map(it => ({ path: it.path, name: it.name, kind: it.kind, cls: it.cls, hero: it.hero, heroName: HEROES[it.hero] || '', label: label.get(P.norm(it.path).toLowerCase().replace(/\.uasset$/i, '')) || '', state: it.state, options: it.options, flags: it.flags || null, changes: it.changes.length + (it.more || 0), sub: it.sub, params: it.kind === 'montage' ? [] : it.changes.map(c => ({ obj: c.obj, prop: c.prop, game: c.game, here: c.here })) }));
      // the camera files the mod does NOT hold (an ability or hero switched off when it was built): listed from the saved scan so they can be added without a rebuild
      const absent = []; let noScan = false;
      if (S.plan || useSaved()) {
        const have = new Set(items.map(it => P.norm(it.path).toLowerCase().replace(/\.uasset$/i, '')));
        for (const hh of S.plan.heroes) for (const a of hh.abilities) for (const x of a.assets) {
          const k = P.norm(x.path).toLowerCase().replace(/\.uasset$/i, ''); if (have.has(k)) continue; have.add(k);
          const hero = hh.hero === P.MISC ? '' : hh.hero;
          absent.push({ path: P.norm(x.path).replace(/(\.uasset)?$/i, '.uasset'), name: x.name, kind: x.kind, sub: x.sub, cls: '', hero, heroName: HEROES[hero] || '', label: a.label || '', state: 'absent', absent: true, options: ['add'], flags: null, changes: 0, params: [] });
        }
      } else noScan = true;
      const shown = TW.withTweaks(items, h => HEROES[h] || '');                    // + the extra ability values (gravity, shake switches), shown with the game's value
      EDITC = { mod, items: [...shown, ...absent] };
      const swapAll = await effectiveSwapSfx(cli, emit, false); const st = state(); const swapNow = M.sigOf(swapAll);
      const swapChanged = !!(st && st.name === mod && st.sfxSig !== undefined && st.sfxSig !== swapNow);
      emit({ type: 'log', line: `${mod}: ${items.length} package(s) - ${r.counts.shake} shake, ${r.counts.interp} CameraInterp, ${r.counts.montage} montage; ${absent.length} camera file(s) of the game are not in it${noScan ? ' (scan the game on the Main tab to list them)' : ''} (${dur(Date.now() - t0)})`, level: 'ok' });
      return { mod, items: [...shown, ...absent], counts: r.counts, absent: absent.length, noScan, swapChanged, swapHeroes: swapAll.map(e => e.char) };
    } finally { C.release(F); }
  });
  h('ns:edit:curves', async p => {                       // the camera curves of one montage / animation, read from the game (the row's detail panel)
    if (!p || !p.path) throw new Error('no file');
    const s = loadSettings(); return M.inspectGame({ cli: C.makeCli(F), jobs: C.jobLimit(s.speed), gameRoot: env().gameRoot, path: p.path, workDir: path.join(U(), 'ns-curves-work') });
  });
  h('ns:edit:apply', async p => {
    const s = loadSettings(); const cli = C.makeCli(F); C.acquire(F, 'edit'); cancelled = false; let prep;
    try {
      const mod = String(p.mod || ''); const edits = Array.isArray(p.edits) ? p.edits : [];
      const items = EDITC.mod === mod && EDITC.items.length ? EDITC.items : (await EDIT.loadMod(cli, mod)).items;
      const swapSfx = await effectiveSwapSfx(cli, emit, false);
      const addMontages = async its => {                                            // montages the mod lacks: read from the game, zeroed (with the swapped sound where there is one), put into the mod
        const wanted = its.map(it => ({ key: it.path.toLowerCase().replace(/\.uasset$/i, ''), path: it.path.replace(/\.uasset$/i, ''), name: it.name, hero: it.hero }));
        prep = await M.prepareMontages({ cli, jobs: C.jobLimit(s.speed), gameRoot: env().gameRoot, wanted, workDir: path.join(U(), 'ns-edit-work'), labelOf: e => `${HEROES[e.char] || e.char} <- ${SK.skinLabel(skinNames(), e.char, e.sfx)}`, swapSfx, keepMoves: s.nsInterp === false, keepMovesOff: [...(s.nsInterpHeroZero || [])], emit, cancelled: () => cancelled });
        if (prep.cancelled) return { used: 0, failed: [] };
        const failed = wanted.filter(w => !prep.keys.includes(w.path.toLowerCase())).map(w => ({ path: w.path, reason: (prep.skipped.find(x => x.name === w.name) || {}).why || 'it has no camera curves to zero, so there is nothing to add' }));
        if (!prep.used) return { used: 0, failed };
        const pk = await cli.run(['mods', 'pack', prep.src, '--into', mod]);
        if (pk.error) throw new Error('could not put the montages into the mod: ' + pk.error);
        return { used: prep.used, failed };
      };
      const res = await EDIT.applyEdits({ cli, mod, edits, items, swapSfx, addMontages, emit, cancelled: () => cancelled });
      for (const w of res.warnings) emit({ type: 'log', line: 'note: ' + w, level: 'warn' });
      if (res.ok && s.conflictsAfterBuild) emit({ type: 'log', line: 'Open Conflicts to check this mod against Skin Swap and your other mods.', level: 'dim' });
      const st = state(); if (res.ok && st && st.name === mod) writeJson(stateFile(), { ...st, edited: new Date().toISOString() }); touched();
      return res;
    } finally { try { prep && prep.cleanup(); } catch { /* nothing to clean */ } C.release(F); }
  });

  // ---- Skin Swap sounds in the No Shake montages: check, and fix without a full build (only the montages of the swapped heroes are read from the game again)
  async function sfxState(modArg) {
    const s = loadSettings(), st = state() || {}; const mod = String(modArg || st.name || s.nsModName || '');
    const cli = C.makeCli(F); let mods = []; try { mods = await EDIT.listMods(cli); } catch { /* the check below says it */ }
    const rec = currentSwapSfx(); const act = new Set(P.activeHeroes(P.DEFAULT_HEROES)); const found = SD.detectSwapMods(mods.map(m => m.name), HEROES).filter(e => act.has(e.char));
    const fresh = found.filter(e => !rec.some(r => r.char === e.char)); const swap = SD.mergeSwapSfx(rec, found);
    const installed = mods.some(m => m.name === mod); const todo = new Set(sfxTodo(st, mod, rec.filter(r => !r.detected), swap));
    const SN = skinNames(); const show = e => ({ char: e.char, sfx: e.sfx, target: e.target, heroName: HEROES[e.char] || '', skinName: SK.skinLabel(SN, e.char, e.sfx) });
    const ours = st.name === mod && (st.sfxMap || st.sfxSig !== undefined);
    const entries = (ours ? swap.filter(e => todo.has(e.char)) : swap).map(show);
    let status;
    if (!installed) status = 'nomod'; else if (!swap.length && !todo.size) status = 'none';
    else if (!ours) status = 'unknown'; else status = todo.size ? 'stale' : 'ok';
    const sw = new Set(swap.map(e => e.char));
    let built = null; try { if (installed) { const list = await modPackages(cli, mod); built = new Set([...act].filter(id => M.discoverEntries(list, id).length)); } } catch { /* the whole roster is shown then */ }
    const clean = new Set(st.name === mod ? st.sfxClean || [] : []);                  // heroes whose montages were made without a swapped sound (by a build or a reset) and have none since
    const heroes = [...(built || act)].filter(id => sw.has(id) || !clean.has(id)).map(id => ({ id, name: HEROES[id] || id, sw: sw.has(id) })).sort((a, b) => String(a.name).localeCompare(String(b.name)));
    return { mod, status, entries, heroes, all: swap.length, built: st.name === mod, found: fresh.map(e => ({ ...show(e), name: e.name })) };
  }
  h('ns:sfx:state', p => sfxState(p && p.mod));
  // what the installed mod holds, read from its container index only (rivals-cli asset list MOD): quick, and kept until the mod changes
  const PK = { key: '', list: null, at: 0 };
  const pkKey = mod => { const st = state() || {}; return [mod, st.at, st.edited, st.sfxFixed].join('|'); };
  const touched = () => { PK.key = ''; };
  async function modPackages(cli, mod) {
    const k = pkKey(mod); if (PK.key === k && PK.list && Date.now() - PK.at < 300000) return PK.list;
    const l = await EDIT.listPackages(cli, mod); PK.key = k; PK.list = l; PK.at = Date.now(); return l;
  }
  /** the montages of these heroes that the mod holds: [{key, path, name, hero}] */
  const montagesIn = (list, heroes) => [...heroes].flatMap(h => M.discoverEntries(list, h)).map(e => ({ key: e.path.toLowerCase(), path: e.path, name: e.name, hero: e.hero }));

  async function sfxFix(p, emit = emitDefault) {
    const t0 = Date.now(); const log = (line, level = '') => emit({ type: 'log', line, level });
    let r;
    try { r = await sfxFixRun(p, emit, log, t0); } catch (e) { log(`Stopped after ${dur(Date.now() - t0)}`, 'warn'); throw e; }
    log(`Finished in ${dur(Date.now() - t0)}`, r && r.ok ? 'ok' : 'warn'); return r;
  }
  /** only the montages of the chosen heroes that hold sounds are made again, and they are put straight into the installed mod: no copy of the mod, no check of every file in it */
  async function sfxFixRun(p, emit, log, t0) {
    const s = loadSettings(); const cli = C.makeCli(F); C.acquire(F, 'sfx'); cancelled = false; let prep;
    try {
      const st = state() || {}; const mod = String(p && p.mod || st.name || s.nsModName || ''); const swap = await effectiveSwapSfx(cli, emit);
      if (!mod) throw new Error('No No Shake mod to fix.');
      const reset = p && Array.isArray(p.reset) && p.reset.length ? new Set(p.reset.map(String)) : null;        // "Reset sounds": these heroes' montages are made again WITHOUT any swapped sound
      const swapUse = reset ? swap.filter(e => !reset.has(e.char)) : swap;
      const chars = reset || new Set(sfxTodo(st, mod, swap.recBefore.filter(r => !r.detected), swap));
      if (!reset && !chars.size && !swap.length) { log('No Skin Swap sound choice is recorded, so there is nothing to fix.', 'dim'); return { ok: true, none: true }; }
      if (!reset && !chars.size) { log('Every Skin Swap sound choice is already in the mod - nothing to make again.', 'ok'); return { ok: true, none: true }; }
      log(`${reset ? 'Resetting the sounds of' : 'Making the montages of'} ${chars.size} hero(es)${reset ? ' to the game\'s own' : ' again'}: ${[...chars].map(c => HEROES[c] || c).join(', ')}`);
      const t1 = Date.now(); const all = await modPackages(cli, mod);
      const wanted = montagesIn(all, chars);
      log(`${mod} holds ${all.length} package(s), ${wanted.length} of them montages of these heroes (${dur(Date.now() - t1)})`, 'dim');
      const saveState = () => { const cur = state() || {}; if (cur.name !== mod) return; const clean = new Set(cur.sfxClean || []); for (const c of chars) swapUse.some(e => e.char === c) ? clean.delete(c) : clean.add(c);
        writeJson(stateFile(), { ...cur, sfxSig: M.sigOf(swapUse), sfxMap: mapOf(swapUse), sfxChars: swapUse.map(e => e.char), sfxClean: [...clean], sfxFixed: new Date().toISOString() }); touched(); };
      if (!wanted.length) { saveState(); log('The mod holds no montage of these heroes, so there is nothing to make again. The check is now up to date.', 'ok'); return { ok: true, none: true }; }
      const t2 = Date.now();
      prep = await M.prepareMontages({ cli, jobs: C.jobLimit(s.speed), gameRoot: env().gameRoot, wanted, soundOnly: true, workDir: path.join(U(), 'ns-sfx-work'), labelOf: e => `${HEROES[e.char] || e.char} <- ${SK.skinLabel(skinNames(), e.char, e.sfx)}`, swapSfx: swapUse, keepMoves: s.nsInterp === false, keepMovesOff: [...(s.nsInterpHeroZero || [])], emit, cancelled: () => cancelled });
      if (prep.cancelled) { log('Cancelled. The mod was not changed.', 'warn'); return { ok: false, cancelled: true }; }
      log(`Read and prepared in ${dur(Date.now() - t2)}`, 'dim');
      if (!prep.used) { saveState(); return { ok: true, none: true }; }                   // none of them holds a sound Skin Swap could have changed
      const t3 = Date.now(); log(`Putting ${prep.used} montage(s) into ${mod} (nothing else in the mod is read or changed)...`);
      const pk = await cli.run(['mods', 'pack', prep.src, '--into', mod]);
      if (pk.error) { log('Could not put the montages into the mod: ' + pk.error + ' - the mod was not changed.', 'err'); throw new Error('Could not put the montages into the mod: ' + pk.error); }
      log(`${prep.used} montage(s) made again ${reset ? 'with the game\'s own sounds' : 'with the current Skin Swap sounds'} (${dur(Date.now() - t3)})`, 'ok');
      saveState();
      return { ok: true, applied: prep.used, name: mod, failed: [], warnings: [] };
    } finally { try { prep && prep.cleanup(); } catch { /* nothing to clean */ } C.release(F); }
  }
  h('ns:sfx:fix', p => sfxFix(p, p && p.log ? evt => C.emit(String(p.log), evt) : undefined));   // p.log: the page whose log shows the steps
  /** after a Skin Swap build: only the swapped hero's montages are made again, no button needed */
  async function autoSfx(emitTo) {
    const s = loadSettings(); if (s.nsAutoSfx === false) return { skipped: true };
    const st = state(); if (!st || !st.name || !st.sfxMap) return { skipped: true };
    const cli = C.makeCli(F); const mods = await EDIT.listMods(cli); if (!mods.some(m => m.name === st.name)) return { skipped: true };
    const swap = await effectiveSwapSfx(cli, null, false); if (!sfxTodo(st, st.name, swap.recBefore, swap).length) return { skipped: true };
    emitTo({ type: 'log', line: `No Shake sounds: the Skin Swap sound choice changed, so ${st.name} is updated now (only those heroes' montages).`, level: '' });
    return sfxFix({ mod: st.name }, emitTo);
  }
  autoSfxRef = autoSfx;
  h('ns:auto', () => autoCheck());
}

module.exports = { id: F, register, stop: () => C.cancelCli(F), autoCheck, autoSfx: (...a) => autoSfxRef ? autoSfxRef(...a) : null, manifestFile, _t: { sfxTodo, mapOf, scanGame, saveScan, loadScan, useSaved, cacheFile, S } };
