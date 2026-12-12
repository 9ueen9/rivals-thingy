'use strict';
/**
 * Rivals Mods Suite. One frameless window: a title bar and a left sidebar (shell/), and one view per page on the right:
 *   Skin Swap, No Impact, No Shake, Hitmarker, Conflicts (features/<id>) and Settings (features/settings).
 * Pages load the first time they are opened and are released again after a while when hidden and idle (hardware use).
 * They share settings, the game folder, rivals-cli, backups and one-task-at-a-time locking (core.js).
 */
const { app, BrowserWindow, WebContentsView, ipcMain, dialog, shell, nativeTheme, Menu, clipboard } = require('electron');
const path = require('path');
const fs = require('fs');

const APP_NAME = 'Rivals Mods Suite', OLD_NAME = 'MR Swapper';
app.setName(APP_NAME);
try { app.setPath('userData', path.join(app.getPath('appData'), APP_NAME)); } catch {}
const C = require('./core');

Menu.setApplicationMenu(null);
process.on('uncaughtException', e => { C.crashLog(String(e && e.stack || e)); try { dialog.showErrorBox(APP_NAME + ' error', String(e && e.stack || e)); } catch {} });
process.on('unhandledRejection', e => C.crashLog('unhandledRejection ' + String(e && e.stack || e)));

const TOP_H = 38, SIDE_W = 208, RELEASE_AFTER_MS = 3 * 60 * 1000;
const PAGES = [
  { id: 'swapper', label: 'Skin Swap' }, { id: 'noimpact', label: 'No Impact' }, { id: 'noshake', label: 'No Shake' },
  { id: 'hitmarker', label: 'Hitmarker' }, { id: 'conflicts', label: 'Conflicts' }, { id: 'settings', label: 'Settings', bottom: true }
];
const rolesStore = require('./lib/roles').createRoles({ dir: () => C.U(), readJson: C.readJson, writeJson: C.writeJson });
const FEATURES = {
  swapper: require('./features/swapper/ipc'), noimpact: require('./features/noimpact/ipc'), noshake: require('./features/noshake/ipc'),
  hitmarker: require('./features/hitmarker/ipc'), conflicts: require('./features/conflicts/ipc'), settings: require('./features/settings/ipc')
};
let win = null, current = null;
const releaseTimers = {};

// ------------------------------------------------------------------ one-time move from the old "MR Swapper" data folder (copied, never deleted)
const SKIP_TOP = /^(Cache|Code Cache|GPUCache|DawnCache|DawnGraphiteCache|DawnWebGPUCache|Local Storage|Session Storage|Network|Partitions|Shared Dictionary|blob_storage|Service Worker|IndexedDB|WebStorage|SharedStorage|Crashpad|Dictionaries|Preferences|Local State|lockfile|SingletonLock|SingletonCookie|SingletonSocket|TransportSecurity|Cookies.*|Trust Tokens.*|QuotaManager.*|DIPS.*|Sessions|Visited Links|VideoDecodeStats)$/i;
function migrateOldData() {
  const marker = path.join(C.U(), '.migrated-from-mr-swapper');
  try {
    if (fs.existsSync(marker) || fs.existsSync(path.join(C.U(), 'settings.json'))) return;
    const old = path.join(app.getPath('appData'), OLD_NAME);
    if (!fs.existsSync(path.join(old, 'settings.json')) && !fs.existsSync(path.join(old, 'MRSwapperData'))) return;
    fs.mkdirSync(C.U(), { recursive: true });
    let n = 0;
    for (const name of fs.readdirSync(old)) {
      if (SKIP_TOP.test(name)) continue;
      try { fs.cpSync(path.join(old, name), path.join(C.U(), name), { recursive: true, force: false, errorOnExist: false }); n++; } catch (e) { C.crashLog('migrate ' + name + ' ' + e); }
    }
    fs.writeFileSync(marker, new Date().toISOString() + ' copied ' + n + ' item(s) from ' + old + '\n');
  } catch (e) { C.crashLog('migrate ' + (e && e.stack || e)); }
}

// ------------------------------------------------------------------ views
let sideW = SIDE_W;                               // 208, or the slim width when the sidebar is collapsed (themes with a collapsible sidebar)
function layout() {
  if (!win || win.isDestroyed()) return;
  const [w, h] = win.getContentSize();
  for (const v of Object.values(C.ctx.views)) v.setBounds({ x: sideW, y: TOP_H, width: Math.max(0, w - sideW), height: Math.max(0, h - TOP_H) });
}
const pageOff = id => { const o = C.loadSettings().pagesOff; return Array.isArray(o) ? o.includes(id) : id === 'noimpact' && C.loadSettings().niEnabled !== true; };
const pageOn = id => id === 'settings' || !pageOff(id);
const pageOf = id => PAGES.find(p => p.id === id);
/** the pages in the order the user arranged them in Settings (new pages go last; Settings stays at the bottom) */
function ordered() {
  const o = C.loadSettings().pagesOrder, rank = id => { const i = Array.isArray(o) ? o.indexOf(id) : -1; return i < 0 ? 999 : i; };
  return [...PAGES].sort((a, b) => rank(a.id) - rank(b.id) || PAGES.indexOf(a) - PAGES.indexOf(b));
}

function ensureView(id) {
  clearTimeout(releaseTimers[id]);
  if (C.ctx.views[id]) return C.ctx.views[id];
  const t = pageOf(id); if (!t) return null;
  const v = new WebContentsView({ webPreferences: { preload: path.join(__dirname, 'preload.js'), additionalArguments: ['--feature=' + id], contextIsolation: true, nodeIntegration: false, sandbox: false, backgroundThrottling: true } });
  v.setBackgroundColor('#060607');
  const wc = v.webContents;
  wc.loadFile(path.join(__dirname, 'features', id, 'renderer', 'index.html'));
  wc.on('did-finish-load', () => { try { wc.setZoomFactor(C.loadSettings().zoom || 1); } catch {} });
  wc.on('did-fail-load', (_e, code, desc) => { C.crashLog(id + ' did-fail-load ' + code + ' ' + desc); dialog.showErrorBox(APP_NAME, 'Could not load ' + t.label + ': ' + desc); });
  wc.on('render-process-gone', (_e, d) => C.crashLog(id + ' render-process-gone ' + JSON.stringify(d)));
  wc.on('preload-error', (_e, p, err) => { C.crashLog(id + ' preload-error ' + err); dialog.showErrorBox(APP_NAME + ' preload error', String(err)); });
  wc.setWindowOpenHandler(() => ({ action: 'deny' }));
  C.ctx.views[id] = v; win.contentView.addChildView(v); layout();
  return v;
}
/** frees a hidden page once it has been idle for a while; a page with a task running stays */
function scheduleRelease(id) {
  clearTimeout(releaseTimers[id]);
  releaseTimers[id] = setTimeout(() => {
    const v = C.ctx.views[id]; if (!v || id === current) return;
    const b = C.busy(); if (b && b.feature === id) return scheduleRelease(id);
    try { win.contentView.removeChildView(v); } catch {}
    try { v.webContents.close(); } catch {}
    delete C.ctx.views[id];
  }, RELEASE_AFTER_MS);
}

function showTab(id) {
  if (!pageOf(id) || !pageOn(id)) id = (ordered().find(p => pageOn(p.id)) || PAGES[0]).id;
  const v = ensureView(id);
  for (const [k, other] of Object.entries(C.ctx.views)) { other.setVisible(k === id); if (k !== id) scheduleRelease(k); }
  current = id; C.saveSettings({ tab: id });
  if (win && !win.isDestroyed()) win.webContents.send('shell:tab', { tab: id });
  try { v.webContents.focus(); } catch {}
  return id;
}

function createWindow() {
  nativeTheme.themeSource = 'dark';
  win = new BrowserWindow({
    width: 1320, height: 900, minWidth: 1040, minHeight: 680, frame: false, backgroundColor: '#060607', title: APP_NAME, icon: path.join(__dirname, 'shell', 'logo.png'),
    webPreferences: { preload: path.join(__dirname, 'preload.js'), additionalArguments: ['--feature=shell'], contextIsolation: true, nodeIntegration: false, sandbox: false }
  });
  C.ctx.win = win;
  win.loadFile(path.join(__dirname, 'shell', 'index.html'));
  win.webContents.on('did-fail-load', (_e, code, desc) => { C.crashLog('shell did-fail-load ' + code + ' ' + desc); dialog.showErrorBox(APP_NAME, 'Could not load the interface: ' + desc); });
  win.webContents.on('preload-error', (_e, p, err) => { C.crashLog('shell preload-error ' + err); dialog.showErrorBox(APP_NAME + ' preload error', String(err)); });
  win.on('resize', layout); win.on('maximize', () => { layout(); win.webContents.send('win:state', { maximized: true }); }); win.on('unmaximize', () => { layout(); win.webContents.send('win:state', { maximized: false }); });
  win.on('enter-full-screen', layout); win.on('leave-full-screen', layout);
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('did-finish-load', () => showTab(C.loadSettings().tab));
}

/** tells every open page (and the sidebar) which settings changed */
function broadcast(keys) {
  const send = wc => { try { if (wc && !wc.isDestroyed()) wc.send('settings:changed', keys); } catch {} };
  send(win && win.webContents);
  for (const v of Object.values(C.ctx.views)) send(v.webContents);
}

const gotLock = app.requestSingleInstanceLock();
if (!gotLock) app.quit();
else app.on('second-instance', () => { if (win) { if (win.isMinimized()) win.restore(); win.focus(); } });

app.whenReady().then(() => {
  if (!gotLock) return;
  migrateOldData();
  C.applySpeed();
  createWindow();
  const h = C.handler(ipcMain);

  h('settings:get', feature => ({ ...C.loadSettings(), version: app.getVersion(), pages: ordered().filter(p => pageOn(p.id)), allPages: ordered().filter(p => p.id !== 'settings').map(p => ({ id: p.id, label: p.label, on: pageOn(p.id) })), ...((C.extras[feature] && C.extras[feature]()) || {}) }));
  h('settings:set', p => {
    const before = C.loadSettings(); const s = C.saveSettings(p);
    const changed = Object.keys(p || {}).filter(k => JSON.stringify(before[k]) !== JSON.stringify(s[k]));
    if (changed.length) broadcast(changed);
    return s;
  });
  h('scan:refresh', feature => C.refreshScan(feature));
  h('env:get', () => C.env());
  // the game's mappings file: the newest one from the repository (checked at start, at most every 12 h)
  const USM = require('./lib/usmap'), { net } = require('electron'), { Cli } = require('./lib/cli');
  const usmapMeta = () => path.join(C.usmapDir(), 'meta.json');
  /** does rivals-cli load this mappings file? It says so on stderr when it does not ("warning: reading without mappings: ..."). -> '' when fine */
  async function probeUsmap(file) {
    const e = C.env(); if (!e.exeFound || !e.gameFound) return '';
    const cli = new Cli({ exe: e.exe, gameRoot: e.gameRoot, usmap: file });
    const r = await cli.run(['asset', 'info', '/Game/Marvel/UI/Textures/Reticle/img_reticle_reload_bar']);
    const m = /warning: reading without mappings: ([^\r\n]*)/.exec(String(r.err || '')); return m ? m[1].trim() : '';
  }
  const updateUsmap = async force => {
    const s = C.loadSettings(); if (!force && s.usmap) return { skipped: true };       // a mappings file picked by hand is never replaced
    const meta = C.readJson(usmapMeta(), {}); const ver = require('./package.json').version, fresh = meta.v !== ver; meta.v = ver;
    meta.bad = (force || fresh) ? {} : (meta.bad || {});          // "Update now" tries every file again (rivals-cli may have been updated)
    if (!force && !fresh && USM.newestIn(C.usmapDir(), C.usmapBad()) && Date.now() - (meta.at || 0) < 12 * 3600e3) return { skipped: true };
    let r = { error: 'no usable mappings file' };
    for (let i = 0; i < 4; i++) {                                    // newest first; one rivals-cli cannot load is skipped and remembered
      r = await USM.update(C.usmapDir(), (u, o) => net.fetch(u, o), new Set(Object.keys(meta.bad)));
      if (!r.ok) break;
      const file = path.join(C.usmapDir(), USM.saveName(r.name));
      let why = await probeUsmap(file);
      if (why) { const fixed = USM.clean(fs.readFileSync(file)); if (fixed) { fs.writeFileSync(file, fixed); why = await probeUsmap(file); } }   // a file saved before the clean-up existed
      if (!why) { r.loads = true; break; }
      meta.bad[USM.saveName(r.name)] = why; r.rejected = (r.rejected || []).concat([{ name: r.name, why }]);
      try { fs.rmSync(path.join(C.usmapDir(), USM.saveName(r.name)), { force: true }); } catch {}
    }
    try { fs.mkdirSync(C.usmapDir(), { recursive: true }); fs.writeFileSync(usmapMeta(), JSON.stringify({ ...meta, at: Date.now(), name: r.name })); } catch {}
    if (r.fresh) C.crashLog('usmap updated: ' + r.name);
    if (r.ok && r.loads && s.usmap && USM.buildOf(r.name) > USM.buildOf(s.usmap)) { r.replaced = path.basename(s.usmap); C.saveSettings({ usmap: '' }); s.usmap = ''; }   // a file picked earlier is older than the one just downloaded: let the newest be used
    if (r.ok && r.loads) r.used = !s.usmap && C.env().usmap && path.basename(C.env().usmap).startsWith(USM.saveName(r.name).replace(/\.usmap$/i, ''));   // is the downloaded file the one in use?
    return r;
  };
  h('usmap:update', () => updateUsmap(true));
  updateUsmap(false).catch(() => {});
  h('roles:get', async () => {                       // hero roles from the game's hero table (saved per game version; shared/roles.json if unreadable)
    const e = C.env(); let cli = null; try { if (e.exeFound && e.gameFound && e.usmapFound) cli = C.makeCli('roles'); } catch {}
    const X = require('./lib/extract'); const sig = e.gameFound ? X.signature(X.listContainers(e.gameRoot, true)) : '';
    return rolesStore.get(cli, sig);
  });
  h('shell:side', w => { w = Math.max(56, Math.min(SIDE_W, Math.round(+w) || SIDE_W)); if (w !== sideW) { sideW = w; layout(); for (const v of Object.values(C.ctx.views)) { try { v.webContents.send('layout', { side: sideW }); } catch {} } } return sideW; });
  h('layout:get', () => ({ side: sideW }));
  // the colour a page view shows for a moment at its edges (a 1px line on scaled screens): the theme's own base colour
  ipcMain.handle('view:bg', (e, c) => { if (!/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(c || '')) return false; try { for (const v of Object.values(C.ctx.views)) if (v.webContents === e.sender) v.setBackgroundColor(c); if (win && !win.isDestroyed() && win.webContents === e.sender) win.setBackgroundColor(c); } catch {} return true; });
  // Launch Game (left panel): straight into the game without its launcher window; greyed while the game runs
  const L = require('./lib/launcher'); let gameRunning = false, launchingUntil = 0;
  const gameState = () => { const e = C.env(); return { running: gameRunning || Date.now() < launchingUntil, ready: !!e.gameFound }; };
  let lastSent = '';
  const pollGame = async () => { gameRunning = await L.isRunning(); if (gameRunning) launchingUntil = 0; const s = JSON.stringify(gameState()); if (s !== lastSent && win && !win.isDestroyed()) { lastSent = s; win.webContents.send('shell:game', gameState()); } };
  setInterval(pollGame, 3000); pollGame();
  h('game:state', () => gameState());
  h('game:launch', async () => {
    const e = C.env(); if (!e.gameFound) return { ok: false, error: 'Set the game folder in Settings first.' };
    if (await L.isRunning()) return { ok: false, error: 'Marvel Rivals is already running.' };
    try {
      L.skipLauncher(e.gameRoot);
      const url = L.launchUrl(e.gameRoot); if (!url) return { ok: false, error: 'Could not tell if the game is from Steam, Epic or Loading Bay.' };
      await shell.openExternal(url); launchingUntil = Date.now() + 90000; pollGame(); return { ok: true };
    } catch (err) { return { ok: false, error: String(err && err.message || err) }; }
  });
  h('shell:tab:get', () => current);
  h('shell:tab:set', id => showTab(id));
  // Copy log buttons: the page's own navigator.clipboard is refused in these views, so the text goes through here
  h('clipboard:write', t => { try { clipboard.writeText(String(t == null ? '' : t).slice(0, 5000000)); return true; } catch { return false; } });
  h('dialog:folder', (t, d) => C.dialogs.folder(t, d));
  h('dialog:file', (t, f) => C.dialogs.file(t, f));
  h('shell:open', async p => (p && fs.existsSync(p)) ? (await shell.openPath(p)) === '' : false);
  h('mods:open', async () => { const e = C.env(); return e.modsDir && fs.existsSync(e.modsDir) ? (await shell.openPath(e.modsDir)) === '' : false; });
  // hero portraits for the hero lists: read once from the game (SquareHeroHead textures), kept as small PNGs, empty when the game is not found
  h('portraits:get', async () => {
    const e = C.env(); if (!e.gameFound) return {};
    try { return await require('./lib/portraits').ensure({ cli: C.makeCli('portraits'), gameRoot: e.gameRoot, cacheFile: path.join(C.U(), 'MRSwapperData', 'portraits.json'), tmpDir: path.join(C.U(), 'MRSwapperData'), jobs: C.jobLimit(C.loadSettings().speed) }); } catch { return {}; }
  });
  // small ability icons (UI/Textures/Ability), read from the game once and cached; {} when not available
  h('abicons:get', async () => {
    const e = C.env(); if (!e.gameFound) return {};
    try { return await require('./lib/abilityicons').ensure({ cli: C.makeCli('abicons'), gameRoot: e.gameRoot, cacheFile: path.join(C.U(), 'MRSwapperData', 'abilityicons.json'), tmpDir: path.join(C.U(), 'MRSwapperData'), jobs: C.jobLimit(C.loadSettings().speed) }); } catch { return {}; }
  });
  // skin pictures of one hero (head icons + half body pictures), read from the game once and cached; {} when not available
  h('skin:art', async hero => {
    const e = C.env(); if (!e.gameFound) return { heads: {}, shows: {} };
    try { const dir = path.join(C.U(), 'MRSwapperData'); return await require('./lib/skinart').ensure({ cli: C.makeCli('skinart'), gameRoot: e.gameRoot, cacheDir: dir, tmpDir: dir, hero: String(hero || ''), jobs: C.jobLimit(C.loadSettings().speed) }); } catch { return { heads: {}, shows: {} }; }
  });
  h('fs:exists', p => !!p && fs.existsSync(p));
  ipcMain.handle('win:do', (e, a) => {
    if (!win) return;
    const wc = Object.values(C.ctx.views).map(v => v.webContents).find(w => w === e.sender) || (current && C.ctx.views[current] && C.ctx.views[current].webContents);
    const zoom = f => { for (const v of Object.values(C.ctx.views)) try { v.webContents.setZoomFactor(f); } catch {} C.saveSettings({ zoom: f }); };
    const z = () => (wc ? wc.getZoomFactor() : 1);
    switch (a) {
      case 'minimize': win.minimize(); break;
      case 'maximize': win.isMaximized() ? win.unmaximize() : win.maximize(); break;
      case 'close': win.close(); break;
      case 'reload': if (wc) wc.reloadIgnoringCache(); break;
      case 'devtools': if (wc) wc.toggleDevTools(); break;
      case 'zoomIn': zoom(Math.min(z() + 0.1, 2)); break;
      case 'zoomOut': zoom(Math.max(z() - 0.1, 0.6)); break;
      case 'zoomReset': zoom(1); break;
      case 'quit': app.quit(); break;
    }
  });
  for (const f of Object.values(FEATURES)) f.register(h);
  C.setAfterBuild(async who => {
    if (who === 'swapper') { try { await FEATURES.noshake.autoSfx(evt => C.emit('swapper', evt)); } catch (e) { C.emit('swapper', { type: 'log', line: 'No Shake sounds were not updated: ' + (e && e.message || e), level: 'warn' }); } }
    if (C.loadSettings().cfAfterBuild) FEATURES.conflicts.checkAfterBuild();
  });
  // a game update since the last No Shake build: rebuild by itself (only with "Run automatically on start" on for No Shake)
  win.webContents.once('did-finish-load', () => setTimeout(() => { FEATURES.noshake.autoCheck(); }, 4000));
});
const stopAll = () => { for (const f of Object.values(FEATURES)) try { f.stop(); } catch {} };
app.on('window-all-closed', () => { stopAll(); app.quit(); });
app.on('before-quit', stopAll);
