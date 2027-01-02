'use strict';
// Shell page, Tauri build: one frame per page on the right of the sidebar (the Electron app uses one view per page). A page loads the first time it is opened
// and is released again after 3 idle minutes while hidden (same as main.js). The core answers shell:tab:set with a "shell:tab" event; the sidebar already listens to it.
(function () {
  const RELEASE_MS = 3 * 60 * 1000, frames = {}, timers = {};
  const host = document.createElement('div'); host.id = 'pages';
  host.style.cssText = 'position:fixed;left:var(--sw,208px);top:38px;right:0;bottom:0;background:var(--bg,#060607)';
  document.body.appendChild(host);
  const url = id => '../features/' + id + '/renderer/index.html';
  function show(id) {
    clearTimeout(timers[id]);
    if (!frames[id]) { const f = document.createElement('iframe'); f.src = url(id); f.title = id; f.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;border:0;background:var(--bg,#060607)'; host.appendChild(f); frames[id] = f; }
    for (const [k, f] of Object.entries(frames)) { f.style.display = k === id ? 'block' : 'none'; if (k !== id) release(k); }
    try { frames[id].contentWindow.focus(); } catch (_) {}
  }
  function release(id) { clearTimeout(timers[id]); timers[id] = setTimeout(() => { const f = frames[id]; if (f && f.style.display === 'none') { f.remove(); delete frames[id]; } }, RELEASE_MS); }
  window.api.onTab(t => show(t && t.tab ? t.tab : t));
  window.api.tab().then(t => { if (t) show(t); }).catch(() => {});
  // when the sidebar width changes (slim themes) the frame area follows: --sw is set on <html> by shell.js

  // Moving the window. This page runs in a frame of the hub, where neither -webkit-app-region nor data-tauri-drag-region does anything, so the core is asked to
  // start the drag. It asks once a press on the title bar has moved a few pixels: a plain click never starts one, and a double click still arrives.
  const bar = document.getElementById('bar'), onBar = t => !!(t && bar.contains(t) && !t.closest('button'));
  let press = null;
  window.addEventListener('mousedown', e => { press = e.button === 0 && onBar(e.target) ? { x: e.screenX, y: e.screenY } : null; });
  window.addEventListener('mousemove', e => {
    if (!press) return;
    if (!(e.buttons & 1)) { press = null; return; }
    if (Math.abs(e.screenX - press.x) + Math.abs(e.screenY - press.y) > 3) { press = null; window.api.win('drag'); }
  });
  window.addEventListener('mouseup', () => { press = null; });
  window.addEventListener('dblclick', e => { if (onBar(e.target)) window.api.win('maximize'); });
  // pulling the bar must not mark its text (no preventDefault on mousedown: the move events would then stop at the frame's edge)
  window.addEventListener('selectstart', e => { if (press) e.preventDefault(); });
})();
