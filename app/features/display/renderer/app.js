'use strict';
// Display: resolution, window mode and the other game settings (frame caps, latency, upscaling, HDR, quality) of GameUserSettings.ini. The file is read and written by the app (channels ds:*).
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const MIN = 320, MAX = 16384;                       // what the app accepts for a width / height
const W_RANGE = [640, 7680], H_RANGE = [360, 4320];  // the sliders (a typed value can go beyond them)
const MODES = [[0, 'Fullscreen'], [1, 'Borderless'], [2, 'Windowed']];
const GROUPS = ['Frame rate', 'Latency', 'Frame generation', 'Upscaling', 'Quality'];     // the cards of the other settings, in this order (HDR is left out on purpose)
const LEVELS = ['Low', 'Medium', 'High', 'Epic'];
// draft.o holds only the settings you changed (id -> value): the rest follows the file
// ratio: the aspect ratio lock of the resolution - w:h is the ratio, fill the side ('x' width / 'y' height) that is calculated from the other
const S = { st: null, draft: { x: 1920, y: 1080, mode: 1, o: {} }, busy: false, ratio: { on: false, w: 16, h: 9, fill: 'y' }, ratioInit: false };

function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
const fail = e => toast(String(e && e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, ''), 5200);
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const fmt = (x, y) => `${x} \u00d7 ${y}`;
function aspect(x, y) {
  const r = x / y; for (const [a, b] of [[16, 9], [16, 10], [21, 9], [32, 9], [4, 3], [5, 4], [3, 2], [1, 1]]) if (Math.abs(r - a / b) < .02) return `${a}:${b}`;
  return r.toFixed(2) + ':1';
}
const gcd = (a, b) => (b ? gcd(b, a % b) : a);
/** the lock: with it on, the side that is filled in follows the other one (a patch that sets both sides, like a preset, is left alone) */
function withLock(p) {
  const r = S.ratio; if (!r.on || ('x' in p) === ('y' in p)) return p; const q = { ...p };
  if (r.fill === 'y' && 'x' in p) { q.y = Math.round(p.x * r.h / r.w); if (q.y < MIN || q.y > MAX) { q.y = clamp(q.y, MIN, MAX); q.x = clamp(Math.round(q.y * r.w / r.h), MIN, MAX); } }
  if (r.fill === 'x' && 'y' in p) { q.x = Math.round(p.y * r.w / r.h); if (q.x < MIN || q.x > MAX) { q.x = clamp(q.x, MIN, MAX); q.y = clamp(Math.round(q.x * r.h / r.w), MIN, MAX); } }
  return q;
}
const driver = () => (S.ratio.fill === 'y' ? { x: S.draft.x } : { y: S.draft.y });      // the side you set
function saveRatio() { api.setRatio({ ...S.ratio }).catch(fail); }
/** the ratio starts as the saved one, else the ratio of the resolution in the file */
function initRatio(st) {
  if (S.ratioInit) return; S.ratioInit = true;
  const r = st.ratio; if (r && Number.isInteger(r.w) && Number.isInteger(r.h)) { S.ratio = { on: !!r.on, w: r.w, h: r.h, fill: r.fill === 'x' ? 'x' : 'y' }; return; }
  if (Number.isInteger(st.x) && Number.isInteger(st.y)) { const g = gcd(st.x, st.y); if (st.x / g <= 999 && st.y / g <= 999) { S.ratio.w = st.x / g; S.ratio.h = st.y / g; } }
}
const ready = () => !!(S.st && S.st.exists && S.st.readable);
const saved = () => ({ x: S.st && S.st.x, y: S.st && S.st.y, mode: S.st && S.st.mode });
const savedO = () => Object.fromEntries(((S.st && S.st.opts) || []).map(o => [o.id, o.v]));
const ov = id => (id in S.draft.o ? S.draft.o[id] : savedO()[id]);                     // what the page shows for a setting
const editedO = () => { const sv = savedO(); return Object.fromEntries(Object.entries(S.draft.o).filter(([k, v]) => k in sv && v !== sv[k])); };
const dirty = () => { const s = saved(); return ready() && (S.draft.x !== s.x || S.draft.y !== s.y || S.draft.mode !== s.mode || Object.keys(editedO()).length > 0); };

function setDraftFrom(st) {
  const d = S.draft; S.draft = { x: Number.isInteger(st.x) ? st.x : d.x, y: Number.isInteger(st.y) ? st.y : d.y, mode: [0, 1, 2].includes(st.mode) ? st.mode : d.mode, o: {} };
}
/** read the file now. The page follows the file unless there are changes of your own waiting to be saved (keepDraft) */
async function load(keepDraft) {
  const waiting = keepDraft && dirty();           // judged against what the page showed BEFORE this read
  let next; try { next = await api.state(); } catch (e) { next = { exists: false, readable: false, presets: [], error: String(e.message || e) }; }
  if (keepDraft && S.st && JSON.stringify(next) === JSON.stringify(S.st)) return;       // the file did not change: nothing to redraw
  S.st = next; initRatio(next);
  if (!waiting) setDraftFrom(S.st);
  render();
}
/** the game (or you) can change the file at any time: read it again when this page is shown and every few seconds while it is open */
let dragging = false;
document.addEventListener('pointerdown', ev => { if (ev.target.type === 'range') dragging = true; });
document.addEventListener('pointerup', () => { dragging = false; });
function idle() { const a = document.activeElement; return document.visibilityState === 'visible' && !S.busy && !dragging && !(a && a.tagName === 'INPUT' && a.type !== 'range'); }
document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') load(true); });
setInterval(() => { if (idle()) load(true); }, 2500);

// ------------------------------------------------------------------ writing
async function commit() {
  if (!ready() || S.busy) return; S.busy = true;
  try {
    const o = editedO(), r = await api.apply({ x: S.draft.x, y: S.draft.y, mode: S.draft.mode, ...(Object.keys(o).length ? { o } : {}) });
    S.st = r; setDraftFrom(r); toast(r.changed ? 'Saved to GameUserSettings.ini' : 'Already saved');
    if (r.running) toast('Saved - close the game first, it rewrites the file when it quits', 5200);
  } catch (e) { fail(e); }
  S.busy = false; render();
}
let timer = 0;
/** change the draft; with Instant save the change is written now (typing waits a moment) */
function change(patch, wait = 0) {
  Object.assign(S.draft, patch); render();
  if (S.st && S.st.instant && dirty()) { clearTimeout(timer); timer = setTimeout(commit, wait); }
}

// ------------------------------------------------------------------ drawing
/** a setting's number as shown: with the decimals its step has */
const shown = (o, v) => { const d = (String(o.step).split('.')[1] || '').length; return Number(v).toFixed(d); };
function setOpt(id, v, wait = 0) { S.draft.o = { ...S.draft.o, [id]: v }; change({}, wait); }
function optRow(o) {
  const v = ov(o.id), dis = ready() ? '' : 'disabled', head = `<div class="otxt"><b>${esc(o.label)}</b></div>`;
  if (o.toggle) return `<div class="orow">${head}<button class="utog ${v ? 'on' : ''}" data-opt="${o.id}" role="switch" aria-checked="${!!v}" aria-label="${esc(o.label)}" ${dis}></button></div>`;
  if (o.group === 'Quality') return `<div class="orow">${head}<div class="seg small">${LEVELS.map((n, i) => `<button class="${Math.round(v) === i ? 'on' : ''}" data-lvl="${o.id}:${i}" ${dis}>${n}</button>`).join('')}</div></div>`;
  return `<div class="orow">${head}<div class="octl"><input type="range" id="o-${o.id}" data-o="${o.id}" min="${o.min}" max="${o.max}" step="${o.step}" value="${clamp(v, o.min, o.max)}" ${dis}><input class="input mono" id="n-${o.id}" data-on="${o.id}" type="number" min="${o.min}" max="${o.max}" step="${o.step}" value="${shown(o, v)}" ${dis}></div></div>`;
}
const chip = (x, y, name, own, id) => {
  const on = S.draft.x === x && S.draft.y === y;
  return `<span class="chipwrap"><button class="chip ${on ? 'on' : ''} ${own ? 'own' : ''}" data-size="${x}x${y}" ${ready() ? '' : 'disabled'}><b>${fmt(x, y)}</b><small>${esc(name || aspect(x, y))}</small></button>${own ? `<button class="x" data-del="${esc(id)}" title="Delete this preset" aria-label="Delete preset ${esc(name)}">\u00d7</button>` : ''}</span>`;
};
function renderActions() {
  const st = S.st || {}, d = dirty();
  $('#actions').innerHTML = `${d && !st.instant ? '<span class="stat warn">Unsaved changes</span>' : ''}
    <label class="instant"><span>Read only</span><button class="utog ${st.readOnly ? 'on' : ''}" data-readonly role="switch" aria-checked="${!!st.readOnly}" ${st.exists ? '' : 'disabled'}></button></label>
    <label class="instant"><span>Instant save</span><button class="utog ${st.instant ? 'on' : ''}" data-instant role="switch" aria-checked="${!!st.instant}" ${ready() ? '' : 'disabled'}></button></label>
    ${st.instant ? '' : `<button class="btn" data-revert ${d ? '' : 'disabled'}>Revert</button><button class="btn primary" data-save ${d && !S.busy ? '' : 'disabled'}>Save changes</button>`}`;
}
function render() {
  renderActions();
  const st = S.st; if (!st) return; const d = S.draft, ok = ready(), dis = ok ? '' : 'disabled', r = S.ratio;
  const lockX = ok && r.on && r.fill === 'x' ? 'disabled' : dis, lockY = ok && r.on && r.fill === 'y' ? 'disabled' : dis;
  const file = `<section class="ucard"><h2>File</h2>
    <div class="fileline"><span class="stat ${ok ? 'ok' : 'bad'}">${ok ? 'Found' : st.exists ? 'Cannot be read' : 'Not found'}</span><span class="path mono">${esc(st.path || '%LOCALAPPDATA%\\Marvel\\Saved\\Config\\Windows\\GameUserSettings.ini')}</span>
      <button class="btn" data-reload>Rescan</button>${st.exists ? '<button class="btn" data-folder>Open folder</button>' : ''}</div>
    ${!ok ? `<div class="banner">${esc(st.error || (st.exists ? 'The file is not plain UTF-8 text, so it is left alone.' : 'GameUserSettings.ini was not found. Start Marvel Rivals once so the game creates it, then open this page again.'))}</div>` : ''}
    ${ok && st.running ? '<div class="banner">Marvel Rivals is running. It writes this file again when it closes, so close the game first or your change is lost.</div>' : ''}
  </section>`;
  const res = `<section class="ucard"><h2>Resolution</h2>
    <div class="readout"><span class="big">${d.x}<i>\u00d7</i>${d.y}</span><span class="meta">${aspect(d.x, d.y)}</span></div>
    <div class="infile">${ok ? `In the game file now: <b>${Number.isInteger(st.x) && Number.isInteger(st.y) ? esc(fmt(st.x, st.y)) : 'not set'}</b> &middot; <b>${esc((MODES.find(m => m[0] === st.mode) || ['', 'not set'])[1])}${[0, 1, 2].includes(st.mode) ? ` (${st.mode})` : ''}</b>${dirty() ? ' &middot; <span class="stat warn">your changes are not saved yet</span>' : ''}` : 'The file cannot be read.'}</div>
    <div class="dim"><label for="rx">Width</label><input type="range" id="rx" min="${W_RANGE[0]}" max="${W_RANGE[1]}" step="1" value="${clamp(d.x, W_RANGE[0], W_RANGE[1])}" ${lockX}><input class="input mono" id="nx" type="number" min="${MIN}" max="${MAX}" value="${d.x}" ${lockX}></div>
    <div class="dim"><label for="ry">Height</label><input type="range" id="ry" min="${H_RANGE[0]}" max="${H_RANGE[1]}" step="1" value="${clamp(d.y, H_RANGE[0], H_RANGE[1])}" ${lockY}><input class="input mono" id="ny" type="number" min="${MIN}" max="${MAX}" value="${d.y}" ${lockY}></div>
    <div class="ratio"><b>Aspect ratio</b>
      <span class="rin"><input class="input mono" id="aw" type="number" min="1" max="999" value="${r.w}" aria-label="Ratio width"><i>:</i><input class="input mono" id="ah" type="number" min="1" max="999" value="${r.h}" aria-label="Ratio height"></span>
      <label class="instant"><span>Lock</span><button class="utog ${r.on ? 'on' : ''}" data-rlock role="switch" aria-checked="${r.on}" ${dis}></button></label>
      <span class="rfill"><span>Fill in</span><span class="seg small"><button class="${r.fill === 'y' ? 'on' : ''}" data-fill="y">Height</button><button class="${r.fill === 'x' ? 'on' : ''}" data-fill="x">Width</button></span></span></div>
    <div class="saveas"><input class="input" id="pname" maxlength="40" placeholder="Preset name (optional)" ${dis}><button class="btn" data-savepreset ${dis}>Save ${esc(fmt(d.x, d.y))} as preset</button></div>
  </section>`;
  const win = `<section class="ucard"><h2>Window mode</h2>
    <div class="modes"><div class="seg">${MODES.map(m => `<button class="${d.mode === m[0] ? 'on' : ''}" data-mode="${m[0]}" ${dis}>${m[1]} (${m[0]})</button>`).join('')}</div></div></section>`;
  const mine = (st.presets || []).map(p => chip(p.x, p.y, p.name, true, p.id)).join('');
  const pre = `<section class="ucard"><h2>Presets</h2>
    <div class="group">${mine ? `<div class="chips">${mine}</div>` : '<div class="empty">No presets yet</div>'}</div></section>`;
  // keep the scroll position and the focused field while the cards are redrawn
  const page = $('#page'), top = page.scrollTop, a = document.activeElement, fid = a && a.id && a.tagName === 'INPUT' ? a.id : '', pos = fid && a.type !== 'range' ? a.selectionStart : null;
  const more = GROUPS.map(g => { const list = (st.opts || []).filter(o => o.group === g); return list.length ? `<section class="ucard"><h2>${g === 'Quality' ? 'Quality levels' : g}</h2>${list.map(optRow).join('')}</section>` : ''; }).join('');
  $('#cards').innerHTML = file + res + win + pre + more; page.scrollTop = top;
  if (fid) { const el = document.getElementById(fid); if (el) { el.focus(); if (pos != null && el.type !== 'number') try { el.setSelectionRange(pos, pos); } catch {} } }
}

// ------------------------------------------------------------------ events
document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if ((el = t.closest('[data-del]'))) {
    const p = (S.st.presets || []).find(x => x.id === el.dataset.del); if (!p) return;
    if (!await AppModal.confirm('Delete this preset?', `<span class="mono">${AppModal.esc(p.name)}</span> (${AppModal.esc(fmt(p.x, p.y))})`, 'Delete', true)) return;
    try { S.st = await api.deletePreset(p.id); setDraftFrom(S.st); } catch (e) { fail(e); } return render();
  }
  if ((el = t.closest('[data-size]'))) {
    const [x, y] = el.dataset.size.split('x').map(Number);
    if (S.ratio.on) { const g = gcd(x, y); if (x / g <= 999 && y / g <= 999) { S.ratio.w = x / g; S.ratio.h = y / g; saveRatio(); } }      // the lock follows a preset's ratio
    return change({ x, y });
  }
  if (t.closest('[data-rlock]')) { S.ratio.on = !S.ratio.on; saveRatio(); return S.ratio.on ? change(withLock(driver())) : render(); }
  if ((el = t.closest('[data-fill]'))) { S.ratio.fill = el.dataset.fill; saveRatio(); return S.ratio.on ? change(withLock(driver())) : render(); }
  if ((el = t.closest('[data-mode]'))) return change({ mode: Number(el.dataset.mode) });
  if ((el = t.closest('[data-opt]'))) return setOpt(el.dataset.opt, !ov(el.dataset.opt));
  if ((el = t.closest('[data-lvl]'))) { const [id, n] = el.dataset.lvl.split(':'); return setOpt(id, Number(n)); }
  if (t.closest('[data-instant]')) {
    const on = !S.st.instant; try { S.st = await api.setInstant(on); } catch (e) { return fail(e); } render();
    if (on && dirty()) return commit();                // turning it on writes what is waiting
    return;
  }
  if (t.closest('[data-readonly]')) { try { S.st = await api.setReadOnly(!S.st.readOnly); } catch (e) { fail(e); } return render(); }
  if (t.closest('[data-save]')) return commit();
  if (t.closest('[data-revert]')) { setDraftFrom(S.st); return render(); }
  if (t.closest('[data-reload]')) { await load(false); return toast('Rescanned'); }
  if (t.closest('[data-folder]')) { const p = S.st.path || ''; return api.openPath(p.replace(/[\\/][^\\/]*$/, '')); }
  if (t.closest('[data-savepreset]')) {
    try { S.st = await api.savePreset({ name: ($('#pname').value || '').trim(), x: S.draft.x, y: S.draft.y }); toast('Preset saved'); } catch (e) { fail(e); } return render();
  }
});
// the sliders follow the finger; the number boxes take a typed value when it is finished
const optOf = id => ((S.st && S.st.opts) || []).find(o => o.id === id);
document.addEventListener('input', ev => {
  const id = ev.target.id, oid = ev.target.dataset && ev.target.dataset.o;
  if (oid) { const o = optOf(oid); if (!o) return; S.draft.o = { ...S.draft.o, [oid]: Number(ev.target.value) }; $('#n-' + oid).value = shown(o, S.draft.o[oid]); return renderActions(); }
  if (id === 'rx' || id === 'ry') {
    Object.assign(S.draft, withLock({ [id === 'rx' ? 'x' : 'y']: Number(ev.target.value) })); const d = S.draft;
    $('#nx').value = d.x; $('#ny').value = d.y; $('#rx').value = clamp(d.x, W_RANGE[0], W_RANGE[1]); $('#ry').value = clamp(d.y, H_RANGE[0], H_RANGE[1]);
    const big = $('.readout .big'); if (big) big.innerHTML = `${d.x}<i>\u00d7</i>${d.y}`; const meta = $('.readout .meta'); if (meta) meta.textContent = aspect(d.x, d.y);
    document.querySelectorAll('.chip').forEach(c => c.classList.toggle('on', c.dataset.size === `${d.x}x${d.y}`)); renderActions();
  }
});
document.addEventListener('change', ev => {
  const id = ev.target.id, d = ev.target.dataset || {};
  if (d.o) return setOpt(d.o, Number(ev.target.value), 250);
  if (d.on) {
    const o = optOf(d.on), v = Number(ev.target.value); if (!o || ev.target.value === '' || !Number.isFinite(v)) return render();
    return setOpt(d.on, Math.round(clamp(v, o.min, o.max) * 1e6) / 1e6, 400);
  }
  if (id === 'aw' || id === 'ah') {
    const v = Math.round(Number(ev.target.value)); if (!Number.isFinite(v) || v < 1) return render();
    S.ratio[id === 'aw' ? 'w' : 'h'] = clamp(v, 1, 999); saveRatio(); return S.ratio.on ? change(withLock(driver()), 400) : render();
  }
  if (id === 'rx' || id === 'ry') return change(withLock({ [id === 'rx' ? 'x' : 'y']: Number(ev.target.value) }), 250);
  if (id === 'nx' || id === 'ny') {
    const v = Math.round(Number(ev.target.value)); if (!Number.isFinite(v)) return render();
    return change(withLock({ [id === 'nx' ? 'x' : 'y']: clamp(v, MIN, MAX) }), 400);
  }
});
// the game may have rewritten the file (or been started) while this page was in the background
window.addEventListener('focus', () => load(true));
api.onSettings(async () => { try { applyAccent((await api.getSettings()).accent); } catch {} });

(async function init() {
  try { applyAccent((await api.getSettings()).accent); } catch {}
  await load(false);
})();
