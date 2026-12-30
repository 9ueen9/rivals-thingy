// Golden output of core.js (settings + environment) and main.js's page logic (the original Electron code, run with a stub 'electron') for crates/rms-core/tests/app/scenario.txt.
// Run from the repo root:  node gen-golden-app.js
const fs = require('fs'), path = require('path'), os = require('os'), Module = require('module');
const ROOT = __dirname, T = path.join(ROOT, 'crates/rms-core/tests/app'), APP = process.env.APP_DIR || path.join(ROOT, 'app');
const R = fs.mkdtempSync(path.join(os.tmpdir(), 'rms-app-')) + '/r/x'; fs.mkdirSync(R, { recursive: true });
const cp = (a, b) => { fs.mkdirSync(b, { recursive: true }); for (const e of fs.readdirSync(a, { withFileTypes: true })) { const s = path.join(a, e.name), d = path.join(b, e.name); e.isDirectory() ? cp(s, d) : fs.copyFileSync(s, d); } };
fs.mkdirSync(path.join(R, 'app'), { recursive: true }); fs.copyFileSync(path.join(APP, 'core.js'), path.join(R, 'app/core.js')); cp(path.join(APP, 'lib'), path.join(R, 'app/lib'));
const real = Module._load;
Module._load = function (req, ...a) { if (req === 'electron') return { app: { getPath: n => n === 'userData' ? path.join(R, 'userData') : n === 'appData' ? path.join(R, 'appData') : R, getVersion: () => '9.9.9' }, dialog: {} }; return real.call(this, req, ...a); };
process.resourcesPath = path.join(R, 'resources');
const C = require(path.join(R, 'app/core.js'));
// the page logic of main.js, taken from its source text
const msrc = fs.readFileSync(path.join(APP, 'main.js'), 'utf8');
// the Display and In-game pages exist only in the Rust app (the Electron app is no longer developed): they sit after Hitmarker in the list
const pagesSrc = /const PAGES = \[[\s\S]*?\];/.exec(msrc)[0].replace("{ id: 'hitmarker', label: 'Hitmarker' },", "{ id: 'hitmarker', label: 'Hitmarker' }, { id: 'display', label: 'Display' }, { id: 'ingame', label: 'In-game' }, { id: 'fmenu', label: 'F8 menu' },");
if (!pagesSrc.includes("id: 'display'") || !pagesSrc.includes("id: 'ingame'") || !pagesSrc.includes("id: 'fmenu'")) throw new Error('the page list in main.js changed: add the Display, In-game and F8 menu pages to it here');
const logicSrc = msrc.slice(msrc.indexOf('const pageOff'), msrc.indexOf('function ensureView'));
const L = new Function('C', pagesSrc + '\n' + logicSrc + '\nreturn { pageOff, pageOn, ordered, PAGES };')(C);
const sub = s => s.split('$R').join(R);
const norm = s => s.split(R).join('$R');
const out = []; const extrasFor = f => f === 'swapper' ? { engineDir: C.ENGINE_DIR, toolsDir: C.TOOLS_DIR, cacheDir: path.join(C.U(), 'MRSwapperData', 'game-extract') } : f === 'settings' ? { cacheDir: path.join(C.U(), 'MRSwapperData', 'game-extract'), hmCacheDir: path.join(C.U(), 'MRSwapperData', 'hm-game-extract') } : {};
const settingsGet = f => ({ ...C.loadSettings(), version: '9.9.9', pages: L.ordered().filter(p => L.pageOn(p.id)), allPages: L.ordered().filter(p => p.id !== 'settings').map(p => ({ id: p.id, label: p.label, on: L.pageOn(p.id) })), ...extrasFor(f) });
const line = (k, v) => out.push(k + ' ' + norm(typeof v === 'string' ? v : JSON.stringify(v)));
for (const raw of fs.readFileSync(path.join(T, 'scenario.txt'), 'utf8').split('\n').filter(Boolean)) {
  if (raw.startsWith('##')) { out.push(raw); continue; }
  const sp = raw.indexOf(' '), op = sp < 0 ? raw : raw.slice(0, sp), rest = sp < 0 ? '' : raw.slice(sp + 1);
  if (op === 'mk') { const i = rest.indexOf(' '), f = path.join(R, rest.slice(0, i)); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, sub(rest.slice(i + 1))); out.push('mk ' + rest.slice(0, i)); }
  else if (op === 'mkdir') { fs.mkdirSync(path.join(R, rest), { recursive: true }); out.push(raw); }
  else if (op === 'rmr') { fs.rmSync(path.join(R, rest), { recursive: true, force: true }); out.push(raw); }
  else if (op === 'settings-file') { fs.mkdirSync(path.join(R, 'userData'), { recursive: true }); fs.writeFileSync(path.join(R, 'userData/settings.json'), sub(rest)); out.push('settings-file'); }
  else if (op === 'save') line('save', C.saveSettings(JSON.parse(sub(rest))));
  else if (op === 'set') { const patch = JSON.parse(sub(rest)), before = C.loadSettings(); const s = C.saveSettings(patch); line('set', { changed: Object.keys(patch).filter(k => JSON.stringify(before[k]) !== JSON.stringify(s[k])), s }); }
  else if (op === 'load') line('load', C.loadSettings());
  else if (op === 'file') out.push('file ' + norm(fs.existsSync(path.join(R, 'userData/settings.json')) ? JSON.stringify(fs.readFileSync(path.join(R, 'userData/settings.json'), 'utf8')) : 'none'));
  else if (op === 'env') line('env', C.env());
  else if (op === 'get') line('get ' + rest, settingsGet(rest));
  else if (op === 'tab-set') { const id0 = rest; let id = id0; if (!L.PAGES.find(p => p.id === id) || !L.pageOn(id)) id = (L.ordered().find(p => L.pageOn(p.id)) || L.PAGES[0]).id; C.saveSettings({ tab: id }); line('tab-set', id); }
  else if (op === 'tab-get') line('tab-get', C.loadSettings().tab);
  else throw new Error('op ' + op);
}
fs.writeFileSync(path.join(T, 'golden.txt'), out.join('\n') + '\n'); fs.rmSync(path.dirname(path.dirname(R)), { recursive: true, force: true }); console.log('app golden written', out.length, 'lines');
