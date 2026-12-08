'use strict';
/**
 * Shared core of Rivals Mods Suite. Everything the features have in common lives here:
 * settings (one settings.json), the rivals-cli environment (tools, game folder, usmap), the one-task-at-a-time lock,
 * the serial rivals-cli extraction queue, event routing to each feature's view, and the IPC handler helper.
 * Features (features/<name>/ipc.js) only register their own handlers on top of this.
 */
const { app, dialog } = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');
const { Cli, setLimits } = require('./lib/cli');
const X = require('./lib/extract');

// Portable layout: <app folder>/resources/app (this code), resources/engine and resources/tools (rivals-cli.exe, oo2core dll, .usmap).
// Dev layout: ../engine and ../tools. (Do not use app.isPackaged here - it turns true as soon as electron.exe is renamed.)
const findDir = (name, probe) => [path.join(process.resourcesPath || '', name), path.join(__dirname, '..', name), path.join(__dirname, '..', '..', name)]
  .find(p => fs.existsSync(path.join(p, probe)));
const ENGINE_DIR = findDir('engine', 'bridge.py') || path.join(__dirname, '..', 'engine');
const TOOLS_DIR = findDir('tools', 'rivals-cli.exe') || [path.join(process.resourcesPath || '', 'tools'), path.join(__dirname, '..', 'tools')].find(p => fs.existsSync(p)) || '';

const U = () => app.getPath('userData');
const SETTINGS_FILE = () => path.join(U(), 'settings.json');
// One settings file for every feature. Keys are unique per feature; the shared ones (accent, game folder, backups, verify...) are common on purpose.
const DEFAULTS = {
  // shared
  accent: '#ffffff', theme: 'default', zoom: 1, logOpen: true, logHeight: 188, tab: 'swapper',
  speed: 'balanced', cfAfterBuild: false,           // speed: light | balanced | fast = how many rivals-cli jobs run at once
  cliDir: '', gameRoot: '', usmap: '',            // empty = bundled tools / the Rivals Toolkit's own settings
  keepBackup: true, backupDir: '', verify: true, obfuscate: true, refraction: false,
  // skin swapper
  ids: '', autoUpdateIds: true, outDir: '', pythonPath: '', hero: '', skin: '', target: '001', sfx: 'same', swOtherSkin: false, testBuild: false, swPrefix: '', usmapNewest: false,
  source: 'game',                                 // 'game' = take the files from the game with rivals-cli; 'folder' = a vanilla folder extracted by hand
  vanilla: '', install: true, keepLoose: false,
  // no impact
  modName: 'zNoImpact_9999999_P', keywords: ['Hit'], nonAbility: ['MVP', 'Chronovium', 'Lobby', 'Emote', 'Activity', 'GameMode'], navOpen: { heroes: true, unnamed: true, other: true },
  // no shake (QoL Modding)
  nsModName: 'zzNoShake_9999999_P', nsAutoRun: false, nsAutoSfx: true, nsSfxCheck: true, heroW: 0, rightW: 0, niEnabled: false, pagesOff: null, pagesOrder: null, swSeen: null, nsSeen: null, swAuto: false, niAuto: false, niOther: false, hmAuto: false, nsHeroes: ['1059', '1041', '1057', '1031', '1055'], nsOff: [], nsHeroOff: [], nsInterp: true, nsKeepOpen: false, nsInterpZero: [], nsInterpHeroZero: [],
  // skin swap: the one shared mod that holds the MVP scene choices (the changed MVP table)
  swMvpName: 'zMvpScenes_9999999_P',
  // hitmarker tuner
  hmInstall: true
};
const KNOWN_GAME_DIRS = ['C:\\Program Files (x86)\\Steam\\steamapps\\common\\MarvelRivals', 'C:\\Program Files\\Steam\\steamapps\\common\\MarvelRivals',
  'D:\\SteamLibrary\\steamapps\\common\\MarvelRivals', 'E:\\SteamLibrary\\steamapps\\common\\MarvelRivals', 'D:\\Steam\\steamapps\\common\\MarvelRivals',
  'C:\\Program Files\\Epic Games\\MarvelRivals', 'D:\\Epic Games\\MarvelRivals'];

function crashLog(msg) {
  try { fs.mkdirSync(U(), { recursive: true }); fs.appendFileSync(path.join(U(), 'crash.log'), new Date().toISOString() + ' ' + msg + '\n'); } catch {}
}
const readJson = (f, d) => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch { return d; } };
const writeJson = (f, v) => { try { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, JSON.stringify(v, null, 1)); } catch (e) { crashLog('write ' + f + ' ' + e); } };

/** how many rivals-cli jobs may run at once, from Settings > Speed (never more than the machine can feed) */
function jobLimit(speed) {
  const n = Math.max(2, (os.cpus() || []).length || 4);
  const byCpu = speed === 'light' ? 1 : speed === 'fast' ? Math.min(8, Math.max(3, Math.floor(n / 2))) : Math.min(4, Math.max(2, Math.floor(n / 4)));
  let byRam = byCpu; try { byRam = Math.max(1, Math.floor(os.totalmem() / (3 * 1024 ** 3))); } catch { /* unknown: no cap */ }    // about one job per 3 GB of RAM, so a small PC is never pushed into swapping
  return Math.min(byCpu, byRam);
}
function applySpeed(s = loadSettings()) { setLimits({ limit: jobLimit(s.speed), lowPriority: s.speed !== 'fast' }); }
const loadSettings = () => ({ ...DEFAULTS, ...readJson(SETTINGS_FILE(), {}) });
function saveSettings(patch) {
  const s = { ...loadSettings(), ...patch };
  writeJson(SETTINGS_FILE(), s);
  if ('speed' in patch) applySpeed(s);
  return s;
}

// ------------------------------------------------------------------ rivals-cli environment
function findCliExe(s) {
  const exeDir = path.dirname(process.execPath);
  const dirs = [s.cliDir, TOOLS_DIR, path.join(exeDir, 'resources', 'tools'), path.join(exeDir, 'tools'), path.join(__dirname, '..', 'tools')].filter(Boolean);   // the zip's own tools first - never the Toolkit installed on this PC
  for (const d of dirs) {
    try {
      if (/\.exe$/i.test(d) && fs.existsSync(d)) return d;
      const e = path.join(d, 'rivals-cli.exe'); if (fs.existsSync(e)) return e;
    } catch {}
  }
  return '';
}
const toolkitSettings = () => readJson(path.join(app.getPath('appData'), 'rivals-toolkit', 'settings.json'), {});
const USMAP = require('./lib/usmap');
const usmapDir = () => path.join(U(), 'MRSwapperData', 'usmap');
/** the newest of: the one downloaded from the repository, the bundled one (a newer game build wins) */
const usmapBad = () => new Set(Object.keys((readJson(path.join(usmapDir(), 'meta.json'), {}) || {}).bad || {}));   // files rivals-cli could not load
function pickUsmap(s) {
  const b = bundledUsmap(s), d = USMAP.newestIn(usmapDir(), usmapBad());
  if (d && (!b || USMAP.buildOf(d) > USMAP.buildOf(b))) return { file: d, from: 'downloaded' };      // on a tie the bundled one wins: it is known to load
  return b ? { file: needClean ? ensureClean(b) : b, from: 'bundled' } : { file: '', from: '' };       // the original first: rivals-cli 0.17+ reads it; an older one makes makeCli() switch to the cleaned copy
}
const PINNED_BUILD = '4042190';          // the S11.0 mappings (with the unknown trailing block removed): they read the current game files, unlike S10.5
const fixedMemo = new Map();
let needClean = false;                   // set once a rivals-cli refused the original mappings
function ensureClean(file) {              // a copy of the S11 file that still carries the unknown "GPKG" block cannot be read by rivals-cli 0.16: use a cleaned copy
  if (!file) return file;
  try {
    const st = fs.statSync(file), key = `${file}|${st.size}|${st.mtimeMs}`; if (fixedMemo.has(key)) return fixedMemo.get(key);
    const out = USMAP.clean(fs.readFileSync(file)); let res = file;
    if (out) { fs.mkdirSync(usmapDir(), { recursive: true }); res = path.join(usmapDir(), path.basename(file).replace(/\.usmap$/i, '') + '.fixed.usmap'); fs.writeFileSync(res, out); }
    fixedMemo.set(key, res); return res;
  } catch { return file; }
}
function bundledUsmap(s = loadSettings()) {
  // the tools folder next to the CLI, and the one this app ships in (they can be different folders)
  const dirs = [...new Set([TOOLS_DIR, path.join(__dirname, '..', 'tools'), path.join(process.resourcesPath || '', 'tools')].filter(d => d && fs.existsSync(d)).map(d => path.resolve(d)))];
  const all = [];
  for (const d of dirs) { try { for (const n of fs.readdirSync(d)) if (/\.usmap$/i.test(n)) all.push({ n, f: path.join(d, n) }); } catch { /* skip */ } }
  const pin = all.find(x => x.n.includes(PINNED_BUILD)); if (pin) return pin.f;      // of the bundled files; a newer downloaded one still wins in pickUsmap
  const best = USMAP.newest(all.map(x => x.n)); const hit = all.find(x => x.n === best) || all.sort((a, b) => a.n.localeCompare(b.n)).pop();
  return hit ? hit.f : '';
}
const cliVerMemo = new Map();
/** the version rivals-cli reports (--version), remembered per file; '' when it cannot be read */
function cliVersion(exe) {
  if (!exe) return '';
  try {
    const st = fs.statSync(exe), key = `${exe}|${st.size}|${st.mtimeMs}`; if (cliVerMemo.has(key)) return cliVerMemo.get(key);
    let v = ''; try { const o = require('child_process').execFileSync(exe, ['--version'], { timeout: 4000, windowsHide: true, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }); const m = /(\d+\.\d+\.\d+)/.exec(o || ''); v = m ? m[1] : ''; } catch {}
    cliVerMemo.set(key, v); return v;
  } catch { return ''; }
}
const isGameRoot = r => !!r && fs.existsSync(X.paksDir(r));
function env() {
  const s = loadSettings(), tk = toolkitSettings(), exe = findCliExe(s);
  let gameRoot = s.gameRoot || tk.game_path || '', gameFrom = s.gameRoot ? 'settings' : tk.game_path ? 'toolkit' : '';
  if (!isGameRoot(gameRoot)) { const g = KNOWN_GAME_DIRS.find(isGameRoot); if (g && !s.gameRoot) { gameRoot = g; gameFrom = 'auto'; } }
  let usmap = s.usmap || '', usmapFrom = s.usmap ? 'settings' : '';
  if (!usmap || !fs.existsSync(usmap)) { const pk = pickUsmap(s); usmap = pk.file; usmapFrom = pk.from; if (!usmap && tk.usmap_path && fs.existsSync(tk.usmap_path)) { usmap = tk.usmap_path; usmapFrom = 'toolkit'; } }
  const modsDir = gameRoot ? path.join(gameRoot, 'MarvelGame', 'Marvel', 'Content', 'Paks', '~mods') : '';
  return { exe, exeFound: !!exe, cliVersion: cliVersion(exe), gameRoot, gameFrom, gameFound: isGameRoot(gameRoot), usmap, usmapFrom, usmapFound: !!usmap && fs.existsSync(usmap), modsDir,
    usmapBad: Object.entries((readJson(path.join(usmapDir(), 'meta.json'), {}) || {}).bad || {}).map(([n, why]) => ({ name: n, why })),
    modsFound: !!modsDir && fs.existsSync(modsDir), oodle: !!exe && fs.existsSync(path.join(path.dirname(exe), 'oo2core_9_win64.dll')),
    fromToolkit: { gameRoot: gameFrom === 'toolkit', usmap: usmapFrom === 'toolkit' } };
}

// One Cli per feature, so "Cancel" in one tool never stops another tool's work.
const activeCli = {};
function makeCli(feature) {
  const e = env();
  if (!e.exeFound) throw new Error('rivals-cli.exe not found. Set the tools folder in Settings.');
  const c = new Cli({ exe: e.exe, gameRoot: e.gameRoot, usmap: e.usmapFound ? e.usmap : '' });
  c.usmapFallback = f => { const alt = ensureClean(f); if (alt && alt !== f) { needClean = true; crashLog('rivals-cli could not load ' + path.basename(f) + ': using the cleaned copy'); } return alt; };
  if (feature) activeCli[feature] = c;
  return c;
}
const cancelCli = feature => { if (activeCli[feature]) activeCli[feature].cancel(); };

/** environment check shared by everything that reads the game */
function requireGame() {
  const e = env();
  if (!e.exeFound) throw new Error('rivals-cli.exe not found. Set the tools folder in Settings.');
  if (!e.gameFound) throw new Error('Marvel Rivals folder not found. Set it in Settings (the folder that contains MarvelGame).');
  if (!e.usmapFound) throw new Error('No .usmap mappings file found. Set it in Settings (rivals-cli needs it to read the game).');
  return e;
}

// ------------------------------------------------------------------ one task at a time (two tools must not write ~mods or read the game together)
let lockedBy = null, lockedKind = null;
const scanHooks = {};                                // feature -> function that makes its running scan stop (set by the feature while it scans)
/** kind: 'build' (default) or 'scan'. Only a scan can be stopped by Refresh. */
let lockedAt = 0;
const fmtDur = ms => { const t = Math.max(0, Math.round(ms / 1000)), h = Math.floor(t / 3600), m = Math.floor(t % 3600 / 60), sec = t % 60; return h ? `${h}h ${m}m ${sec}s` : m ? `${m}m ${sec}s` : `${sec}s`; };
function acquire(feature, kind = 'build') {
  if (lockedBy) throw new Error(lockedBy === feature ? 'Another task is running.' : `Another task is running in ${LABEL[lockedBy] || lockedBy}. Wait for it to finish.`);
  lockedBy = feature; lockedKind = kind; lockedAt = Date.now();
  if (kind === 'build') emit(feature, { type: 'build-state', on: true });
}
let afterBuild = null;                               // set by main: runs once a build/install task has finished (conflict check after build)
const setAfterBuild = fn => { afterBuild = fn; };
const runAfterBuild = who => { if (afterBuild) setTimeout(() => { try { afterBuild(who); } catch {} }, 300); };   // for changes that are not a build but need the same follow-up (a deleted swap drops its sound choice)
const release = feature => {
  if (!feature || lockedBy === feature) {
    const wasBuild = lockedBy && lockedKind === 'build' && lockedBy !== 'conflicts' && lockedBy !== 'shell';
    const who = lockedBy; lockedBy = null; lockedKind = null; delete scanHooks[feature];
    if (wasBuild) emit(who, { type: 'log', line: `Finished in ${fmtDur(Date.now() - lockedAt)}`, level: 'ok' });
    if (wasBuild || (who && who !== 'conflicts')) emit(who, { type: 'build-state', on: false });
    if (wasBuild && afterBuild) setTimeout(() => { try { afterBuild(who); } catch {} }, 500);
  }
};
const busy = () => lockedBy ? { feature: lockedBy, kind: lockedKind } : null;
const onScanCancel = (feature, fn) => { scanHooks[feature] = fn; };
const wait = ms => new Promise(r => setTimeout(r, ms));
/**
 * Refresh: stops this page's running scan (never a build) so the page can scan again.
 * -> { state: 'idle' | 'stopped' | 'build' | 'other', by? }
 */
async function refreshScan(feature) {
  if (!lockedBy) return { state: 'idle' };
  if (lockedBy !== feature) return { state: 'other', by: LABEL[lockedBy] || lockedBy };
  if (lockedKind !== 'scan') return { state: 'build' };
  try { if (scanHooks[feature]) scanHooks[feature](); } catch {}
  cancelCli(feature);
  for (let i = 0; i < 100 && lockedBy === feature; i++) await wait(50);
  return lockedBy === feature ? { state: 'build' } : { state: 'stopped' };
}
const LABEL = { swapper: 'Skin Swap', noimpact: 'No Impact', noshake: 'No Shake', hitmarker: 'Hitmarker', shell: 'the conflict check', conflicts: 'the conflict check' };

// all rivals-cli extractions run one after another
let chain = Promise.resolve();
const serial = fn => { const p = chain.then(fn, fn); chain = p.catch(() => {}); return p; };

// ------------------------------------------------------------------ windows / events (filled in by main.js)
const ctx = { win: null, views: {} };
function emit(feature, evt) {
  const v = ctx.views[feature];
  if (v && v.webContents && !v.webContents.isDestroyed()) v.webContents.send('task:event', evt);
}

/** ipcMain.handle with error capture: a thrown error comes back as {error} so the renderers can show it */
function handler(ipcMain) {
  return (ch, fn) => ipcMain.handle(ch, async (_e, ...a) => { try { return await fn(...a); } catch (e) { crashLog(ch + ' ' + (e && e.stack || e)); return { error: String(e && e.message || e) }; } });
}

const extras = {};      // per feature: extra fields added to settings:get
const dialogs = {
  folder: async (t, d) => { const r = await dialog.showOpenDialog(ctx.win, { title: t, defaultPath: d || undefined, properties: ['openDirectory', 'createDirectory'] }); return r.canceled ? null : r.filePaths[0]; },
  file: async (t, f) => { const r = await dialog.showOpenDialog(ctx.win, { title: t, filters: f, properties: ['openFile'] }); return r.canceled ? null : r.filePaths[0]; }
};

/** the ids lists the hero names come from: the one set in the settings, the downloaded one, the bundled one */
const heroFiles = () => { const s = loadSettings(); return [s.ids, path.join(U(), 'MRSwapperData', 'MarvelRivalsCharacterIDs.md'), path.join(ENGINE_DIR, 'hero_id.txt')].filter(Boolean); };
module.exports = { usmapDir, usmapBad, heroFiles, ENGINE_DIR, TOOLS_DIR, DEFAULTS, U, readJson, writeJson, crashLog, loadSettings, saveSettings, env, makeCli, cancelCli, requireGame,
  fmtDur, acquire, release, busy, setAfterBuild, runAfterBuild, onScanCancel, refreshScan, jobLimit, applySpeed, serial, ctx, emit, handler, extras, dialogs, LABEL };
