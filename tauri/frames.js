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
})();
