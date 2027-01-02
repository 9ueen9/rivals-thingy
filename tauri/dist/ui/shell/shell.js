'use strict';
const $ = (s, r = document) => r.querySelector(s);
const ICONS = {
  swapper: '<path d="M8.5 4L3 6.8l1.6 3.9L7 9.8V20h10V9.8l2.4.9L21 6.8 15.5 4a3.6 3.6 0 0 1-7 0z"/>',
  noimpact: '<path d="M12 2.8l1.7 4.4 4.3-2-1.5 4.5 4.7.6-3.7 3 3 3.5-4.6-.6.1 4.7-3.9-2.6-3.9 2.6.1-4.7-4.6.6 3-3.5-3.7-3 4.7-.6-1.5-4.5 4.3 2z"/>',
  noshake: '<path d="M4 8h2.5l1.4-2.2h4.2L13.5 8H20a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13.2" r="3.4"/>',
  hitmarker: '<circle cx="12" cy="12" r="3"/><path d="M12 3v4M12 17v4M3 12h4M17 12h4"/>',
  display: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
  ingame: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 9h6M7 12h10M7 15h4"/>',
  cvars: '<path d="M4 7h16M4 17h16"/><circle cx="9" cy="7" r="2"/><circle cx="15" cy="17" r="2"/>',
  fmenu: '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 8h8M8 12h8M8 16h3"/><circle cx="15" cy="16" r="1.4"/>',
  conflicts: '<path d="M12 4l9 16H3z"/><path d="M12 10v4M12 17.5v.01"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19 12a7 7 0 0 0-.1-1.2l2-1.5-2-3.4-2.3.9a7 7 0 0 0-2-1.2L14 3h-4l-.6 2.6a7 7 0 0 0-2 1.2l-2.3-.9-2 3.4 2 1.5a7 7 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-.9a7 7 0 0 0 2 1.2L10 21h4l.6-2.6a7 7 0 0 0 2-1.2l2.3.9 2-3.4-2-1.5c.1-.4.1-.8.1-1.2z"/>'
};
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const btn = p => `<button class="nav" data-tab="${p.id}" title="${p.label}"><svg viewBox="0 0 24 24">${ICONS[p.id] || ''}</svg><span>${p.label}</span></button>`;
function mark(t) { const id = t && t.tab ? t.tab : t; for (const b of document.querySelectorAll('.nav')) { if (b.dataset.tab === id) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current'); } }
const slimOpen = () => { try { return localStorage.getItem('sideOpen') === '1'; } catch { return false; } };
function syncSide(s) {                         // slim sidebar only in the themes that have it; closed by default
  const t = window.Themes ? window.Themes.get(s.theme) : null, slim = !!(t && t.slim), collapsed = slim && !slimOpen(), root = document.documentElement;
  root.classList.toggle('slim-theme', slim); root.classList.toggle('side-slim', collapsed);
  const w = collapsed ? 64 : 208; root.style.setProperty('--sw', w + 'px'); api.setSide(w).catch(() => {});
  const tg = $('#side-toggle'); if (tg) { tg.title = collapsed ? 'Expand sidebar' : 'Collapse sidebar'; tg.innerHTML = '<svg viewBox="0 0 24 24"><path d="' + (collapsed ? 'M9 6l6 6-6 6' : 'M15 6l-6 6 6 6') + '"/></svg>'; }
}
async function init() {
  const s = await api.getSettings(); applyAccent(s.accent); syncSide(s);
  const pages = s.pages || []; LAYOUT = { all: s.allPages || [], shown: pages.filter(p => !p.bottom).map(p => p.id) };
  $('#nav-top').innerHTML = pages.filter(p => !p.bottom).map(btn).join('');
  $('#nav-bottom').innerHTML = pages.filter(p => p.bottom).map(btn).join('');
  $('#ver').textContent = 'v' + (s.version || '');
  mark(await api.tab()); try { GAME = await api.gameState(); paintGame(); } catch {}
}
/* ---- Launch Game: straight into the game (no launcher window); greyed while it runs or the game folder is not set */
let GAME = { running: false, ready: false }, flashT = 0;
function paintGame() {
  const b = $('#launch'); if (!b) return; b.disabled = !GAME.ready || GAME.running;
  b.title = !GAME.ready ? 'Set the game folder in Settings first' : GAME.running ? 'Marvel Rivals is running' : 'Launch Marvel Rivals without its launcher window';
}
api.onGame(s => { GAME = s; paintGame(); });
api.gameState().then(s => { GAME = s; paintGame(); }).catch(() => {});
/* ---- arrange the tabs: drag them, Alt+Up / Alt+Down, or right-click (same order as Settings > Features) */
let LAYOUT = { all: [], shown: [] };
const refill = (all, shown, next) => { let k = 0; return all.map(id => shown.includes(id) ? next[k++] : id); };   // hidden tabs stay where they are
async function setOrder(shownNext) {
  const all = LAYOUT.all.map(p => p.id), shown = LAYOUT.shown;
  const order = refill(all, shown, shownNext); await api.setSettings({ pagesOrder: order });
}
Sortable.attach($('#nav-top'), { item: '.nav', onMove: (from, to) => { const n = LAYOUT.shown.slice(); const [id] = n.splice(from, 1); n.splice(to, 0, id); setOrder(n); } });
const ctx = $('#ctx'); const closeCtx = () => { ctx.hidden = true; ctx.innerHTML = ''; };
document.addEventListener('contextmenu', e => {
  const b = e.target.closest('.nav[data-tab]'); if (!b || document.documentElement.classList.contains('side-slim')) return; e.preventDefault();
  const id = b.dataset.tab, at = LAYOUT.shown.indexOf(id), top = at >= 0, item = (k, t, off) => `<button role="menuitem" data-ctx="${k}" ${off ? 'disabled' : ''}>${t}</button>`;
  ctx.innerHTML = (top ? item('up', 'Move up', at === 0) + item('down', 'Move down', at === LAYOUT.shown.length - 1) + (id !== 'settings' ? item('hide', 'Hide tab') : '') + '<hr>' : '') + item('custom', 'Customize tabs...');
  ctx.dataset.id = id; ctx.hidden = false; const r = ctx.getBoundingClientRect(); const sw = parseInt(getComputedStyle(document.documentElement).getPropertyValue('--sw')) || 208; ctx.style.left = Math.max(4, Math.min(e.clientX, sw - r.width - 4)) + 'px'; ctx.style.top = Math.min(e.clientY, innerHeight - r.height - 6) + 'px';
});
document.addEventListener('keydown', e => { if (e.key === 'Escape') closeCtx(); });
window.addEventListener('blur', closeCtx);
document.addEventListener('click', async e => {
  const c = e.target.closest('[data-ctx]');
  if (c && !c.disabled) { const id = ctx.dataset.id, k = c.dataset.ctx; closeCtx(); const at = LAYOUT.shown.indexOf(id);
    if (k === 'up' || k === 'down') { const n = LAYOUT.shown.slice(), to = at + (k === 'up' ? -1 : 1); if (at < 0 || to < 0 || to >= n.length) return; n.splice(at, 1); n.splice(to, 0, id); return setOrder(n); }
    if (k === 'hide') { const s = await api.getSettings(), off = (s.allPages || []).filter(p => !p.on).map(p => p.id); if (!off.includes(id)) off.push(id); return api.setSettings({ pagesOff: off }); }
    if (k === 'custom') return api.switchTab('settings'); return; }
  if (!ctx.hidden) closeCtx();

  const lb = e.target.closest('#launch');
  if (lb && !lb.disabled) {
    lb.disabled = true; const r = await api.launchGame().catch(x => ({ ok: false, error: String(x && x.message || x) }));
    if (r.ok) { GAME = { ...GAME, running: true }; return paintGame(); }
    paintGame(); lb.classList.add('err'); lb.title = r.error || 'Could not launch'; lb.querySelector('span').textContent = 'Could not launch'; clearTimeout(flashT);
    flashT = setTimeout(() => { lb.classList.remove('err'); lb.querySelector('span').textContent = 'Launch Game'; paintGame(); }, 4500); return;
  }
  if (e.target.closest('#side-toggle')) { try { localStorage.setItem('sideOpen', slimOpen() ? '0' : '1'); } catch {} return syncSide(await api.getSettings()); }
  const b = e.target.closest('.nav'); if (b) return api.switchTab(b.dataset.tab);
  const w = e.target.closest('[data-win]'); if (w) api.win(w.dataset.win);
});
api.onTab(mark);
api.onSettings(async () => { const s = await api.getSettings(); applyAccent(s.accent); const t = await api.tab(), on = (s.pages || []).some(p => p.id === t || p.id === (t && t.tab)); init(); if (!on && s.pages && s.pages[0]) api.switchTab(s.pages[0].id); });      // an accent chosen in Settings recolours the sidebar too
api.onWinState(s => { $('#ic-max').innerHTML = s.maximized ? '<rect x="2" y=".5" width="7.5" height="7.5" rx="1.3" fill="none" stroke="currentColor"/><path d="M.5 2.5v6.5a1 1 0 0 0 1 1H8" fill="none" stroke="currentColor"/>' : '<rect x=".5" y=".5" width="9" height="9" rx="1.5" fill="none" stroke="currentColor"/>'; });
init();
