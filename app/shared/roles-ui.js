'use strict';
/** Role helpers shared by every page (Vanguard / Duelist / Strategist). The roles come from the main process (game table, saved per game version). */
(function () {
  const ROLES = [{ id: 'vanguard', label: 'Vanguard', tag: 'V' }, { id: 'duelist', label: 'Duelist', tag: 'D' }, { id: 'strategist', label: 'Strategist', tag: 'S' }];
  const svg = d => `<svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const ICON = {
    vanguard: svg('<path d="M8 1.8l5 1.8v4c0 3-2.1 5.2-5 6.6-2.9-1.4-5-3.6-5-6.6v-4z"/>'),                       // shield
    duelist: svg('<path d="M6.9 7.9L13.8 2.2 8.1 9.1z"/><path d="M5.6 6.6l3.8 3.8M7.2 9.8l-3.9 3.9"/>'),                    // sword
    strategist: svg('<path d="M6.2 2h3.6v4.2H14v3.6H9.8V14H6.2V9.8H2V6.2h4.2z"/>')                          // plus
  };
  const HERO_ICON = { '1057': 'data:image/png;base64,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' };   // heroes with an icon of their own (Deadpool); drawn in the tag colour through a mask
  const R = { ROLES, map: {}, source: '', filter: null };
  const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  /** api.roles() -> fills R.map; calls done() once it has loaded (the page repaints then). Never throws. */
  R.load = async function (api, done) {
    try { const r = await api.roles(); if (r && r.roles) { R.map = r.roles; R.source = r.source || ''; } } catch (e) { /* tags just stay hidden */ }
    if (done) done();
  };
  R.of = id => R.map[String(id)] || null;
  R.label = id => { const r = ROLES.find(x => x.id === R.of(id)); return r ? r.label : ''; };
  R.tag = id => { const own = HERO_ICON[String(id)]; if (own) return `<span class="rtag own" title="Deadpool" style="-webkit-mask-image:url(${own});mask-image:url(${own})"></span>`; const r = ROLES.find(x => x.id === R.of(id)); return r ? `<span class="rtag r-${r.id}" title="${r.label}">${ICON[r.id]}</span>` : ''; };
  /** the filter chosen in a page's role bar: true when this hero passes it */
  R.matches = (id, role) => String(id) === '1057' || R.of(id) === role;          // Deadpool fights in every role
  R.passes = id => !R.filter || R.matches(id, R.filter);
  R.count = role => Object.keys(R.map).filter(k => R.matches(k, role)).length;
  /** draws the three buttons into `el`. mode 'filter': a click shows only that role (click again for all). mode 'pick': a click calls onPick(role). */
  R.bar = function (el, { mode = 'filter', onPick }) {
    const paint = () => { el.innerHTML = ROLES.map(r => `<button type="button" class="rb ${mode === 'filter' && R.filter === r.id ? 'on' : ''}" data-role="${r.id}" title="${mode === 'filter' ? 'Show only ' + r.label + 's' : 'Switch all ' + r.label + 's on or off'}">${esc(r.label)}</button>`).join(''); };
    paint();
    el.addEventListener('click', e => {
      const b = e.target.closest('[data-role]'); if (!b) return; const role = b.dataset.role;
      if (mode === 'filter') { R.filter = R.filter === role ? null : role; paint(); }
      if (onPick) onPick(role);
    });
    return { paint };
  };
  window.Roles = R;
})();
