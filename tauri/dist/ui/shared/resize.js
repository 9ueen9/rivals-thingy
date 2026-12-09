/* Resizable hero list: drag the right edge of the hero list (any page). One width for every page, kept in the settings. Double click = default. */
(() => {
  const MIN = 180, MAX = 560; let timer = null;
  const set = w => document.documentElement.style.setProperty('--heroW', w ? Math.round(w) + 'px' : '');
  const save = w => { clearTimeout(timer); timer = setTimeout(() => { try { api.setSettings({ heroW: w || 0 }); } catch { /* not saved */ } }, 250); };
  function attachRight(side) {                       // the right panel: drag its left edge, width kept in the settings (rightW)
    if (!side || (side.previousElementSibling && side.previousElementSibling.classList.contains('rz'))) return;
    const h = document.createElement('div'); h.className = 'rz l'; h.title = 'Drag to resize. Double click: default width'; side.parentNode.insertBefore(h, side);
    const setR = w => document.documentElement.style.setProperty('--rightW', w ? Math.round(w) + 'px' : '');
    let tm = null; const saveR = w => { clearTimeout(tm); tm = setTimeout(() => { try { api.setSettings({ rightW: w || 0 }); } catch { /* not saved */ } }, 250); };
    h.addEventListener('dblclick', () => { setR(0); saveR(0); });
    h.addEventListener('pointerdown', e => {
      e.preventDefault(); h.setPointerCapture(e.pointerId); const x0 = e.clientX, w0 = side.getBoundingClientRect().width; document.body.classList.add('rzing'); let w = w0;
      const mv = ev => { w = Math.min(640, Math.max(240, w0 - (ev.clientX - x0))); setR(w); };
      const up = () => { h.removeEventListener('pointermove', mv); h.removeEventListener('pointerup', up); document.body.classList.remove('rzing'); saveR(w); };
      h.addEventListener('pointermove', mv); h.addEventListener('pointerup', up);
    });
    api.getSettings().then(c => { if (c && c.rightW) setR(Math.min(640, Math.max(240, +c.rightW))); }).catch(() => {});
  }
  function attach(side) {
    if (!side || side.querySelector(':scope > .rz')) return;
    side.classList.add('hasrz');
    const h = document.createElement('div'); h.className = 'rz'; h.title = 'Drag to resize. Double click: default width'; side.appendChild(h);
    h.addEventListener('dblclick', () => { set(0); save(0); });
    h.addEventListener('pointerdown', e => {
      e.preventDefault(); h.setPointerCapture(e.pointerId); const x0 = e.clientX, w0 = side.getBoundingClientRect().width; document.body.classList.add('rzing'); let w = w0;
      const mv = ev => { w = Math.min(MAX, Math.max(MIN, w0 + ev.clientX - x0)); set(w); };
      const up = () => { h.removeEventListener('pointermove', mv); h.removeEventListener('pointerup', up); document.body.classList.remove('rzing'); save(w); };
      h.addEventListener('pointermove', mv); h.addEventListener('pointerup', up);
    });
  }
  async function start() {
    try { const c = await api.getSettings(); if (c && c.heroW) set(Math.min(MAX, Math.max(MIN, +c.heroW))); } catch { /* default width */ }
    ['#sidebar', '#side', '#ed-side'].forEach(s => attach(document.querySelector(s)));
    attachRight(document.querySelector('#right[data-rz="left"]'));
  }
  document.addEventListener('DOMContentLoaded', start);
  window.addEventListener('focus', async () => { try { const c = await api.getSettings(); set(c && c.heroW ? Math.min(MAX, Math.max(MIN, +c.heroW)) : 0); } catch { /* keep */ } });
})();
