/* Hero portraits in the hero lists: every ".hero" row with a 4 digit hero id (data-hero / data-h) gets its square head icon in front of the name. */
(() => {
  let map = null, started = false;
  const idOf = r => { const v = r.dataset.hero || r.dataset.h || (r.dataset.nav === 'hero' ? r.dataset.id : '') || ''; return /^\d{4}$/.test(v) ? v : ''; };
  function decorate(root) {
    if (!map) return;
    (root || document).querySelectorAll('.hero[data-hero], .hero[data-h], .hero[data-nav="hero"]').forEach(r => {
      const id = idOf(r); if (!id || !map[id]) return;
      let img = r.querySelector(':scope > img.pt');
      if (img) { if (img.dataset.id === id) return; img.src = map[id]; img.dataset.id = id; return; }
      img = document.createElement('img'); img.className = 'pt'; img.alt = ''; img.draggable = false; img.dataset.id = id; img.src = map[id];
      const anchor = r.querySelector(':scope > .id, :scope > .nm'); r.insertBefore(img, anchor);
    });
  }
  let queued = false;
  const later = () => { if (queued) return; queued = true; requestAnimationFrame(() => { queued = false; decorate(); }); };
  async function start() {
    if (started) return; started = true;
    new MutationObserver(later).observe(document.body, { childList: true, subtree: true });
    try { map = await api.portraits(); } catch { map = null; }
    if (map && Object.keys(map).length) { document.documentElement.classList.add('has-portraits'); decorate(); }
  }
  document.addEventListener('DOMContentLoaded', () => setTimeout(start, 50));
  window.Portraits = { decorate };
})();
