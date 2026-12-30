'use strict';
// Wiring test without Electron: loads main.js against a stub 'electron', then checks that every IPC channel the preload uses has a handler,
// every feature's renderer files exist, and the handlers don't collide.
const Module = require('module'), path = require('path'), fs = require('fs'), os = require('os'), assert = require('assert');
const handlers = new Map(), calls = [];
const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'mrs-ud-'));
let ready = null;
const wcStub = () => ({ loadFile() {}, on() {}, once() {}, send() {}, isDestroyed: () => false, setZoomFactor() {}, getZoomFactor: () => 1, setWindowOpenHandler() {}, focus() {} });
class View { constructor(o) { this.webContents = wcStub(); this.opts = o; calls.push(['view', o.webPreferences.additionalArguments[0]]); } setBackgroundColor() {} setBounds() {} setVisible(v) { this.visible = v; } }
class Win { constructor() { this.webContents = wcStub(); this.contentView = { addChildView() {} }; } loadFile() {} on() {} getContentSize() { return [1280, 900]; } isMaximized() { return false; } isDestroyed() { return false; } }
const stub = {
  app: { setName() {}, setAppUserModelId() {}, requestSingleInstanceLock: () => true, getName: () => 'x', commandLine: { appendSwitch() {} }, getPath: n => n === 'userData' ? userData : os.tmpdir(), getVersion: () => '3.0.0', whenReady: () => ({ then: f => { ready = f; } }), on() {}, quit() {} },
  BrowserWindow: Win, WebContentsView: View, ipcMain: { handle: (ch, fn) => { assert(!handlers.has(ch), 'duplicate handler ' + ch); handlers.set(ch, fn); } },
  dialog: { showErrorBox() {}, showOpenDialog: async () => ({ canceled: true }), showSaveDialog: async () => ({ canceled: true }) }, shell: { openPath: async () => '' },
  nativeTheme: {}, clipboard: { writeText() {} }, Menu: { setApplicationMenu() {} }, net: { fetch: async () => { throw new Error('offline'); } }
};
const orig = Module._load; Module._load = function (req, ...r) { return req === 'electron' ? stub : orig.call(this, req, ...r); };
process.on = () => process;           // main.js installs crash handlers
require('../app/main.js'); ready();
const preload = fs.readFileSync(path.join(__dirname, '../app/preload.js'), 'utf8');
const used = [...preload.matchAll(/inv\('([^']+)'/g)].map(m => m[1]);
const RUST_ONLY = /^(ds|ig|fm):/;      // the Display, In-game and F8 menu pages exist only in the Rust app (the Electron app is no longer developed)
const missing = used.filter(c => !handlers.has(c) && !RUST_ONLY.test(c)); assert.deepStrictEqual(missing, [], 'preload channels without a handler: ' + missing);
for (const f of ['swapper', 'noimpact', 'noshake', 'hitmarker']) assert(fs.existsSync(path.join(__dirname, '../app/features', f, 'renderer/index.html')), f + ' renderer');
assert(fs.existsSync(path.join(__dirname, '../app/shell/index.html')));
(async () => {
  const get = await handlers.get('settings:get')(null, 'noimpact'); if (get.error) console.log(get.error); assert.strictEqual(get.presetCount, 559);
  const sw = await handlers.get('settings:get')(null, 'swapper'); assert('engineDir' in sw && 'cacheDir' in sw);
  const tab = await handlers.get('shell:tab:set')(null, 'hitmarker'); assert.strictEqual(tab, 'hitmarker'); assert.strictEqual((await handlers.get('settings:get')(null, 'shell')).tab, 'hitmarker');
  await handlers.get('shell:tab:set')(null, 'swapper'); await handlers.get('shell:tab:set')(null, 'hitmarker');
  assert.deepStrictEqual(calls.filter(c => c[0] === 'view').map(c => c[1]).sort(), ['--feature=hitmarker', '--feature=swapper']);   // views are created lazily, once each
  // shared lock: while one tool works another is refused
  const C = require('../app/core'); C.acquire('swapper'); assert.throws(() => C.acquire('noimpact'), /Skin Swap/); C.release('swapper'); C.acquire('noimpact'); C.release('noimpact');
  console.log('wiring test passed: ' + handlers.size + ' handlers, ' + used.length + ' preload channels'); process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
