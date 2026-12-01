'use strict';
// Loads app/main.js against a fake `electron` and checks the wiring: handlers, page list, settings broadcast, one-time data migration.
const Module = require('module'), path = require('path'), fs = require('fs'), os = require('os');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rms-'));
const appData = path.join(tmp, 'AppData'); fs.mkdirSync(path.join(appData, 'MR Swapper', 'MRSwapperData'), { recursive: true });
fs.writeFileSync(path.join(appData, 'MR Swapper', 'settings.json'), JSON.stringify({ accent: '#ff0000', gameRoot: 'D:/g' }));
fs.writeFileSync(path.join(appData, 'MR Swapper', 'MRSwapperData', 'x.txt'), 'cache'); fs.mkdirSync(path.join(appData, 'MR Swapper', 'Cache')); fs.writeFileSync(path.join(appData, 'MR Swapper', 'Cache', 'junk'), 'j');
const handlers = {}, sent = [], views = []; let userData = '', ready;
const wc = () => ({ send: (c, p) => sent.push([c, p]), loadFile() {}, on() {}, once(ev, f) { if (ev === 'did-finish-load') setTimeout(f, 0); }, setWindowOpenHandler() {}, isDestroyed: () => false, setZoomFactor() {}, focus() {}, close() {}, getZoomFactor: () => 1 });
const fake = {
  app: { setName() {}, setPath(n, p) { if (n === 'userData') userData = p; }, getPath: n => n === 'appData' ? appData : userData || path.join(appData, 'x'), whenReady: () => new Promise(r => { ready = r; }), requestSingleInstanceLock: () => true, on() {}, quit() {}, getVersion: () => '4.0.0' },
  BrowserWindow: class { constructor() { this.webContents = wc(); this.contentView = { addChildView: v => views.push(v), removeChildView() {} }; } loadFile() {} on() {} isDestroyed() { return false; } isMaximized() { return false; } getContentSize() { return [1300, 900]; } },
  WebContentsView: class { constructor() { this.webContents = wc(); this.bounds = null; } setBounds(b) { this.bounds = b; } setVisible() {} setBackgroundColor() {} },
  ipcMain: { handle: (ch, fn) => { handlers[ch] = fn; } }, dialog: {}, shell: {}, nativeTheme: {}, Menu: { setApplicationMenu() {} }, net: {}
};
const orig = Module._load; Module._load = function (r, ...a) { return r === 'electron' ? fake : orig.call(this, r, ...a); };
const results = []; const t = (n, c) => { results.push(c); console.log((c ? '  ok  ' : '  FAIL ') + n); };
require('../app/main.js'); ready();
setTimeout(async () => {
  for (const ch of ['settings:get', 'settings:set', 'scan:refresh', 'env:get', 'shell:tab:set', 'cf:check', 'cf:last', 'speed:info', 'app:datadir', 'swap:scan', 'ni:scan', 'ns:scan', 'hm:scan']) t('handler ' + ch, typeof handlers[ch] === 'function');
  t('no old conflict/preview handlers', !handlers['conflicts:check'] && !handlers['ns:preview:start']);
  const s = await handlers['settings:get']({}, 'shell'); t('userData is the new folder', /Rivals Mods Suite$/.test(userData)); t('No Impact is hidden until switched on; Settings at the bottom', s.pages.length === 5 && !s.pages.some(p => p.id === 'noimpact') && s.pages[4].id === 'settings' && s.pages[4].bottom);
  t('settings migrated from MR Swapper', s.accent === '#ff0000' && s.gameRoot === 'D:/g'); t('cache folder copied', fs.existsSync(path.join(userData, 'MRSwapperData', 'x.txt'))); t('chromium junk not copied', !fs.existsSync(path.join(userData, 'Cache')));
  t('old folder untouched', fs.existsSync(path.join(appData, 'MR Swapper', 'settings.json')));
  t('new settings defaults off', s.swAuto === false && s.niAuto === false && s.nsAutoRun === false && s.hmAuto === false && s.cfAfterBuild === false && s.speed === 'balanced');
  await handlers['shell:tab:set']({}, 'noshake'); t('only the opened pages exist (lazy), placed at x=208,y=38', views.length === 1 && views.every(v => v.bounds && v.bounds.x === 208 && v.bounds.y === 38));
  await handlers['shell:tab:set']({}, 'settings'); t('another page is created only when opened', views.length === 2);
  sent.length = 0; await handlers['settings:set']({}, { swAuto: true }); t('settings:changed broadcast to shell + open pages', sent.filter(x => x[0] === 'settings:changed').length === 3);
  sent.length = 0; await handlers['settings:set']({}, { swAuto: true }); t('no broadcast when nothing changed', sent.filter(x => x[0] === 'settings:changed').length === 0);
  await handlers['settings:set']({}, { speed: 'fast' }); const si = await handlers['speed:info'](); t('speed fast saved', si.speed === 'fast' && si.limits.fast >= 3);
  await handlers['ns:toggle']({}, { interpAbility: 'k1', keep: true }); await handlers['ns:toggle']({}, { interpHero: '1059', keep: true }); let ss = await handlers['settings:get']({}, 'x');
  t('CameraInterp zero-list choices are saved', ss.nsInterpZero.join() === 'k1' && ss.nsInterpHeroZero.join() === '1059');
  await handlers['ns:toggle']({}, { interpAbility: 'k1', keep: false }); await handlers['ns:toggle']({}, { interpHero: '1059', keep: false }); ss = await handlers['settings:get']({}, 'x');
  t('and removed again', !ss.nsInterpZero.length && !ss.nsInterpHeroZero.length);
  t('refresh when idle', (await handlers['scan:refresh']({}, 'swapper')).state === 'idle');
  console.log(results.every(Boolean) ? '\nall passed' : '\nFAILURES'); process.exit(results.every(Boolean) ? 0 : 1);
}, 200);
