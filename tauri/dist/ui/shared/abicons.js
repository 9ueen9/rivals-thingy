/* Small ability icons: every ".abi[data-abi]" placeholder gets the icon of that ability id (UI/Textures/Ability/<hero>/icon_<id>). No icon = the box stays empty.
   Hovering an icon shows a bigger preview next to the cursor. */
(() => {
  let map = null, started = false, queued = false, pop = null;
  function decorate() {
    if (!map) return;
    document.querySelectorAll('.abi[data-abi]:not([data-done])').forEach(e => { const u = map[e.dataset.abi]; if (u) { e.style.backgroundImage = 'url(' + u + ')'; e.classList.add('has'); } e.dataset.done = '1'; });
  }
  const later = () => { if (queued) return; queued = true; requestAnimationFrame(() => { queued = false; decorate(); }); };
  function place(e) {
    if (!pop) return; const w = 150, pad = 14;
    let x = e.clientX + pad, y = e.clientY + pad; if (x + w > innerWidth) x = e.clientX - w - pad; if (y + w > innerHeight) y = innerHeight - w - 6;
    pop.style.left = x + 'px'; pop.style.top = y + 'px';
  }
  function hover() {
    document.addEventListener('mouseover', e => {
      const a = e.target.closest && e.target.closest('.abi.has'); if (!a) return;
      if (!pop) { pop = document.createElement('div'); pop.id = 'abi-pop'; document.body.appendChild(pop); }
      pop.style.backgroundImage = 'url(' + (map['big:' + a.dataset.abi] || map[a.dataset.abi] || '') + ')'; pop.dataset.id = a.dataset.abi; pop.classList.add('on'); place(e);
    });
    document.addEventListener('mousemove', e => { if (pop && pop.classList.contains('on')) place(e); });
    document.addEventListener('mouseout', e => { const a = e.target.closest && e.target.closest('.abi.has'); if (a && pop) pop.classList.remove('on'); });
  }
  async function start() {
    if (started) return; started = true;
    try { map = await api.abilityIcons(); } catch { map = null; }
    if (map && Object.keys(map).length) { document.documentElement.classList.add('has-abicons'); decorate(); hover(); }
    new MutationObserver(later).observe(document.body, { childList: true, subtree: true });
  }
  document.addEventListener('DOMContentLoaded', () => setTimeout(start, 80));
})();
