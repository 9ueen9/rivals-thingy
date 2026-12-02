'use strict';
// The hub is the one page that is built into the exe, so it is the only page the app lets talk to the core. The real interface (ui/, loose files next to the exe)
// runs in frames inside it and asks the hub, with postMessage, to call the core (channel + JSON arguments) and to pass core events on.
const WIN = /Windows/i.test(navigator.userAgent);
const ORIGIN = WIN ? 'http://rms.localhost' : 'rms://localhost';
const T = window.__TAURI__, invoke = T.core.invoke, listen = T.event.listen;
const subs = new Map();                       // channel -> Set of frame windows
const listening = new Set();
const send = (w, m) => { try { w.postMessage(Object.assign({ rms: 1 }, m), ORIGIN); } catch (_) {} };
function want(ch, w) {
  if (!subs.has(ch)) subs.set(ch, new Set()); subs.get(ch).add(w);
  if (listening.has(ch)) return; listening.add(ch);
  listen(ch, e => { const set = subs.get(ch); if (!set) return; for (const f of [...set]) { if (f.closed) set.delete(f); else send(f, { op: 'event', ch, payload: e.payload }); } });
}
window.addEventListener('message', e => {
  const m = e.data; if (e.origin !== ORIGIN || !m || m.rms !== 1 || !e.source) return;
  if (m.op === 'invoke') invoke('ipc', { channel: String(m.channel), args: String(m.args) }).then(result => send(e.source, { op: 'result', id: m.id, result }), err => send(e.source, { op: 'result', id: m.id, error: String(err) }));
  else if (m.op === 'on') want(String(m.ch), e.source);
  else if (m.op === 'off') { const s = subs.get(String(m.ch)); if (s) s.delete(e.source); }
});
document.getElementById('ui').src = ORIGIN + '/shell/index.html';
