/* In-app confirmation dialog (same look as the Skin Swap delete confirmation). Never use the browser's confirm()/alert(). */
(() => {
  const css = `#app-modal{position:fixed;inset:0;background:rgba(0,0,0,.6);display:grid;place-items:center;z-index:200}
#app-modal .box{width:420px;max-width:calc(100vw - 40px);background:#121215;border:1px solid var(--line2,#26262b);border-radius:12px;padding:22px;color:var(--txt,#ececee)}
#app-modal h3{margin:0 0 8px}#app-modal p{color:var(--muted,#96969f);margin:0 0 18px;line-height:1.55}
#app-modal .row{display:flex;gap:8px;justify-content:flex-end}#app-modal .mono{font-family:var(--mono,monospace);color:var(--txt,#ececee);word-break:break-all}
#app-modal .btn.danger{color:#ff8f8f;border-color:rgba(255,122,122,.35)}`;
  const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  /** AppModal.confirm(title, html, okLabel, danger) -> Promise<boolean> (Esc / click outside / Cancel = false) */
  function confirm(title, html, ok = 'OK', danger = false) {
    return new Promise(res => {
      if (!document.getElementById('app-modal-css')) { const st = document.createElement('style'); st.id = 'app-modal-css'; st.textContent = css; document.head.appendChild(st); }
      const m = document.createElement('div'); m.id = 'app-modal';
      m.innerHTML = `<div class="box"><h3>${esc(title)}</h3><p>${html}</p><div class="row"><button class="btn" data-v="0">Cancel</button><button class="btn ${danger ? 'danger' : 'primary'}" data-v="1">${esc(ok)}</button></div></div>`;
      const done = v => { document.removeEventListener('keydown', key, true); m.remove(); res(v); };
      const key = e => { if (e.key === 'Escape') { e.preventDefault(); done(false); } else if (e.key === 'Enter') { e.preventDefault(); done(true); } };
      m.onclick = e => { const b = e.target.closest('[data-v]'); if (b) done(b.dataset.v === '1'); else if (e.target === m) done(false); };
      document.addEventListener('keydown', key, true); document.body.appendChild(m); m.querySelector('[data-v="1"]').focus();
    });
  }
  window.AppModal = { confirm, esc };
})();
