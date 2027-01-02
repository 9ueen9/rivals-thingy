#!/usr/bin/env node
'use strict';
// Checks the generated shim against the real Electron preload: for every page, every function of window.api must reach the same channel with the same
// arguments, and every event subscription must ask for the same event. Also checks the transport (replies, errors, events, unsubscribe).
// Usage: node test-shim.js [appDir]
const fs = require('fs'), path = require('path'), vm = require('vm'), Module = require('module');
const APP = path.resolve(process.argv[2] || path.join(__dirname, '..', 'app')), { makeShim } = require('./prepare-ui');
const preload = fs.readFileSync(path.join(APP, 'preload.js'), 'utf8'), shimSrc = makeShim(preload);
const FEATURES = ['swapper', 'noimpact', 'noshake', 'hitmarker', 'display', 'ingame', 'fmenu', 'cvars', 'settings', 'conflicts', 'shell'];
let fail = 0; const ok = (c, m) => { if (!c) { fail++; console.log('FAIL', m); } };

function electronApi(F) {
  const rec = []; let api = null;
  const fakeElectron = { contextBridge: { exposeInMainWorld: (n, a) => { api = a; } }, ipcRenderer: { invoke: (ch, ...a) => { rec.push(['invoke', ch, JSON.stringify(a)]); return Promise.resolve(null); }, on: (ch) => rec.push(['on', ch]), removeListener: (ch) => rec.push(['off', ch]) } };
  const real = Module._load; Module._load = function (r, ...x) { return r === 'electron' ? fakeElectron : real.call(this, r, ...x); };
  const saved = process.argv; process.argv = [...saved, '--feature=' + F];
  try { new Function('require', 'process', preload)(require, process); } finally { Module._load = real; process.argv = saved; }
  return { api, rec };
}
function tauriApi(F) {
  const rec = []; const listeners = [];
  const hub = { postMessage(m) { if (m.op === 'invoke') { rec.push(['invoke', m.channel, m.args]); setImmediate(() => win.__deliver({ rms: 1, op: 'result', id: m.id, result: JSON.stringify({ echo: m.channel }) })); } else if (m.op === 'on') rec.push(['on', m.ch]); else if (m.op === 'off') rec.push(['off', m.ch]); } };
  const win = { top: hub, location: { pathname: F === 'shell' ? '/shell/index.html' : '/features/' + F + '/renderer/index.html' }, addEventListener: (t, f) => { if (t === 'message') listeners.push(f); }, console };
  win.__deliver = m => listeners.forEach(f => f({ data: m, source: hub }));
  win.window = win; vm.createContext(win); vm.runInContext(shimSrc, win);
  return { api: win.api, rec, win, hub, listeners };
}

for (const F of FEATURES) {
  const e = electronApi(F), t = tauriApi(F);
  const ek = Object.keys(e.api).sort(), tk = Object.keys(t.api).sort();
  ok(JSON.stringify(ek) === JSON.stringify(tk), F + ': same api functions');
  for (const k of ek) {
    const a = electronApi(F), b = tauriApi(F); const args = [{ n: 1 }, 'x', undefined, 3];
    try { a.api[k](...args, () => {}); } catch {} try { b.api[k](...args, () => {}); } catch {}
    const norm = r => r.map(x => x[0] === 'invoke' ? ['invoke', x[1], JSON.stringify(JSON.parse(x[2]).map(v => v === undefined ? null : v))] : [x[0], x[1] === 'task:event:' + F ? 'task:event' : x[1]]);
    ok(JSON.stringify(norm(a.rec)) === JSON.stringify(norm(b.rec)), `${F}.${k}: same channel and arguments  electron=${JSON.stringify(norm(a.rec))} tauri=${JSON.stringify(norm(b.rec))}`);
  }
}
// transport
(async () => {
  const t = tauriApi('swapper');
  const r = await t.api.getSettings(); ok(r && r.echo === 'settings:get', 'reply is parsed and delivered');
  const got = []; const off = t.api.onTask(d => got.push(d)); const off2 = t.api.onTask(d => got.push(['b', d]));
  ok(JSON.stringify(t.rec.filter(x => x[0] === 'on')) === '[["on","task:event:swapper"]]', 'one subscription per event name');
  t.win.__deliver({ rms: 1, op: 'event', ch: 'task:event:swapper', payload: JSON.stringify({ type: 'log', line: 'hi' }) });
  ok(JSON.stringify(got) === JSON.stringify([{ type: 'log', line: 'hi' }, ['b', { type: 'log', line: 'hi' }]]), 'events reach every listener with parsed data: ' + JSON.stringify(got));
  off(); ok(!t.rec.some(x => x[0] === 'off'), 'still subscribed while one listener is left'); off2(); ok(t.rec.some(x => x[0] === 'off' && x[1] === 'task:event:swapper'), 'unsubscribed after the last listener');
  // a frame that is not the hub cannot inject messages or answer calls
  const t2 = tauriApi('swapper'); let called = 0; t2.api.onTask(() => called++);
  t2.listeners.forEach(f => f({ data: { rms: 1, op: 'event', ch: 'task:event:swapper', payload: '{}' }, source: {} })); ok(called === 0, 'messages from another window are ignored');
  t2.win.__deliver({ rms: 1, op: 'event', ch: 'task:event:swapper', payload: '{}' }); ok(called === 1, 'messages from the hub are accepted');
  // an error from the core rejects the call
  const t3 = tauriApi('swapper'); const pr = t3.api.env().then(() => 'ok', e => 'err:' + e.message); t3.win.__deliver({ rms: 1, op: 'result', id: 1, error: 'boom' }); ok((await pr) === 'err:boom', 'an error answer rejects the call');
  // events of another page's task channel are not delivered here
  const t4 = tauriApi('noshake'); t4.api.onTask(() => {}); ok(t4.rec.some(x => x[0] === 'on' && x[1] === 'task:event:noshake'), 'task events are per page');
  // the shim must not leave names in the page's global scope: hitmarker's app.js declares its own `const F`, a clash kills the whole page
  { const w = { window: null, document: {}, location: { pathname: '/features/hitmarker/renderer/index.html' }, addEventListener() {}, postMessage() {}, top: { postMessage() {} } }; w.window = w; vm.createContext(w); vm.runInContext(shimSrc, w);
    let clash = ''; for (const n of ['F', 'on', 'inv', 'API', 'common', 'post', 'calls', 'subs', 'seq', 'hubWin']) { try { vm.runInContext('const ' + n + ' = 1;', w); } catch (e) { clash += n + ' '; } }
    ok(!clash, 'the shim leaves page-level names free (clash: ' + clash + ')'); }
  console.log(fail ? fail + ' FAILED' : 'shim test passed: ' + FEATURES.length + ' pages');
  process.exit(fail ? 1 : 0);
})();
