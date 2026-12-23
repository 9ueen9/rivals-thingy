'use strict';
// Display: resolution, window mode and the other game settings (frame caps, latency, upscaling, HDR, quality) of GameUserSettings.ini. The file is read and written by the app (channels ds:*).
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const MIN = 320, MAX = 16384;                       // what the app accepts for a width / height
const W_RANGE = [640, 7680], H_RANGE = [360, 4320];  // the sliders (a typed value can go beyond them)
const COMMON = [
  ['16:9', [[1280, 720], [1600, 900], [1920, 1080], [2560, 1440], [3840, 2160]]],
  ['Ultrawide', [[2560, 1080], [3440, 1440]]],
  ['16:10', [[1920, 1200], [2560, 1600]]],
  ['4:3 and stretched', [[1024, 768], [1280, 960], [1440, 1080], [1280, 1024]]]
];
const MODES = [
  [0, 'Fullscreen', 'Exclusive fullscreen: the game owns the screen. Switching to another window is slower.'],
  [1, 'Borderless', 'A fullscreen window at the desktop size. Switching to another window is instant.'],
  [2, 'Windowed', 'A normal window. Pick a resolution smaller than your screen so it fits.']
];
const GROUPS = ['Frame rate', 'Latency', 'Frame generation', 'Upscaling', 'HDR', 'Quality'];     // the cards of the other settings, in this order
const LEVELS = ['Low', 'Medium', 'High', 'Epic'];
// draft.o holds only the settings you changed (id -> value): the rest follows the file
const S = { st: null, draft: { x: 1920, y: 1080, mode: 1, o: {} }, busy: false };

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
const native = () => ({ x: Math.round(screen.width * (devicePixelRatio || 1)), y: Math.round(screen.height * (devicePixelRatio || 1)) });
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
  S.st = next;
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
  if (S.st && S.st.instant) { clearTimeout(timer); timer = setTimeout(commit, wait); }
}

// ------------------------------------------------------------------ drawing
/** a setting's number as shown: with the decimals its step has */
const shown = (o, v) => { const d = (String(o.step).split('.')[1] || '').length; return Number(v).toFixed(d); };
function setOpt(id, v, wait = 0) { S.draft.o = { ...S.draft.o, [id]: v }; change({}, wait); }
function optRow(o) {
  const v = ov(o.id), dis = ready() ? '' : 'disabled', head = `<div class="otxt"><b>${esc(o.label)}</b>${o.help ? `<small>${esc(o.help)}</small>` : ''}</div>`;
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
    <label class="instant" title="Write every change to the file straight away"><span>Instant save</span><button class="utog ${st.instant ? 'on' : ''}" data-instant role="switch" aria-checked="${!!st.instant}" ${ready() ? '' : 'disabled'}></button></label>
    ${st.instant ? '' : `<button class="btn" data-revert ${d ? '' : 'disabled'}>Revert</button><button class="btn primary" data-save ${d && !S.busy ? '' : 'disabled'}>Save changes</button>`}`;
}
function render() {
  renderActions();
  const st = S.st; if (!st) return; const d = S.draft, ok = ready(), dis = ok ? '' : 'disabled', n = native();
  const file = `<section class="ucard"><h2>File</h2>
    <div class="fileline"><span class="stat ${ok ? 'ok' : 'bad'}">${ok ? 'Found' : st.exists ? 'Cannot be read' : 'Not found'}</span><span class="path mono">${esc(st.path || '%LOCALAPPDATA%\\Marvel\\Saved\\Config\\Windows\\GameUserSettings.ini')}</span>
      <button class="btn" data-reload title="Read the file again now">Reload from file</button>${st.exists ? '<button class="btn" data-folder>Open folder</button>' : ''}${st.hasBackup ? '<button class="btn" data-restore title="Put the file back the way it was before this app first changed it">Restore original</button>' : ''}</div>
    ${!ok ? `<div class="banner">${esc(st.error || (st.exists ? 'The file is not plain UTF-8 text, so it is left alone.' : 'GameUserSettings.ini was not found. Start Marvel Rivals once so the game creates it, then open this page again.'))}</div>` : ''}
    ${ok && st.running ? '<div class="banner">Marvel Rivals is running. It writes this file again when it closes, so close the game first or your change is lost.</div>' : ''}
    ${ok && st.readOnly ? '<div class="banner info">The file is read-only. It is unlocked for each save and locked again right after.</div>' : ''}
  </section>`;
  const res = `<section class="ucard"><h2>Resolution<span class="hint">${ok ? 'what the game starts with' : ''}</span></h2>
    <div class="readout"><span class="big">${d.x}<i>\u00d7</i>${d.y}</span><span class="meta">${aspect(d.x, d.y)}</span></div>
    <div class="infile">${ok ? `In the game file now: <b>${Number.isInteger(st.x) && Number.isInteger(st.y) ? esc(fmt(st.x, st.y)) : 'not set'}</b> &middot; <b>${esc((MODES.find(m => m[0] === st.mode) || ['', 'not set'])[1])}${[0, 1, 2].includes(st.mode) ? ` (${st.mode})` : ''}</b>${dirty() ? ' &middot; <span class="stat warn">your changes are not saved yet</span>' : ''}` : 'The file cannot be read.'}</div>
    <div class="dim"><label for="rx">Width</label><input type="range" id="rx" min="${W_RANGE[0]}" max="${W_RANGE[1]}" step="1" value="${clamp(d.x, W_RANGE[0], W_RANGE[1])}" ${dis}><input class="input mono" id="nx" type="number" min="${MIN}" max="${MAX}" value="${d.x}" ${dis}></div>
    <div class="dim"><label for="ry">Height</label><input type="range" id="ry" min="${H_RANGE[0]}" max="${H_RANGE[1]}" step="1" value="${clamp(d.y, H_RANGE[0], H_RANGE[1])}" ${dis}><input class="input mono" id="ny" type="number" min="${MIN}" max="${MAX}" value="${d.y}" ${dis}></div>
    <div class="saveas"><input class="input" id="pname" maxlength="40" placeholder="Preset name (optional)" ${dis}><button class="btn" data-savepreset ${dis}>Save ${esc(fmt(d.x, d.y))} as preset</button></div>
  </section>`;
  const mine = (st.presets || []).map(p => chip(p.x, p.y, p.name, true, p.id)).join('');
  const pre = `<section class="ucard"><h2>Presets<span class="hint">click one to use it${st.instant ? '' : ', then Save changes'}</span></h2>
    <div class="group"><h3>Your monitor</h3><div class="chips">${chip(n.x, n.y, 'Native ' + aspect(n.x, n.y))}</div></div>
    <div class="group"><h3>Your presets</h3>${mine ? `<div class="chips">${mine}</div>` : '<div class="empty">Nothing saved yet. Set a size above and press "Save as preset".</div>'}</div>
    ${COMMON.map(([g, l]) => `<div class="group"><h3>${g}</h3><div class="chips">${l.map(([x, y]) => chip(x, y, '')).join('')}</div></div>`).join('')}
  </section>`;
  const mode = MODES.find(m => m[0] === d.mode) || MODES[1];
  const win = `<section class="ucard"><h2>Window mode<span class="hint">FullscreenMode in the file: ${d.mode}</span></h2>
    <div class="modes"><div class="seg">${MODES.map(m => `<button class="${d.mode === m[0] ? 'on' : ''}" data-mode="${m[0]}" ${dis}>${m[1]} (${m[0]})</button>`).join('')}</div></div>
    <div class="modehelp">${esc(mode[2])}</div></section>`;
  // keep the scroll position and the focused field while the cards are redrawn
  const page = $('#page'), top = page.scrollTop, a = document.activeElement, fid = a && a.id && a.tagName === 'INPUT' ? a.id : '', pos = fid && a.type !== 'range' ? a.selectionStart : null;
  const more = GROUPS.map(g => { const list = (st.opts || []).filter(o => o.group === g); return list.length ? `<section class="ucard"><h2>${g === 'Quality' ? 'Quality levels' : g}${g === 'Quality' ? '<span class="hint">the game\'s own Low to Epic choices</span>' : ''}</h2>${list.map(optRow).join('')}</section>` : ''; }).join('');
  $('#cards').innerHTML = file + res + pre + win + more; page.scrollTop = top;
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
  if ((el = t.closest('[data-size]'))) { const [x, y] = el.dataset.size.split('x').map(Number); return change({ x, y }); }
  if ((el = t.closest('[data-mode]'))) return change({ mode: Number(el.dataset.mode) });
  if ((el = t.closest('[data-opt]'))) return setOpt(el.dataset.opt, !ov(el.dataset.opt));
  if ((el = t.closest('[data-lvl]'))) { const [id, n] = el.dataset.lvl.split(':'); return setOpt(id, Number(n)); }
  if (t.closest('[data-instant]')) {
    const on = !S.st.instant; try { S.st = await api.setInstant(on); } catch (e) { return fail(e); } render();
    if (on && dirty()) return commit();                // turning it on writes what is waiting
    return;
  }
  if (t.closest('[data-save]')) return commit();
  if (t.closest('[data-revert]')) { setDraftFrom(S.st); return render(); }
  if (t.closest('[data-reload]')) { await load(false); return toast('Read from the file'); }
  if (t.closest('[data-folder]')) { const p = S.st.path || ''; return api.openPath(p.replace(/[\\/][^\\/]*$/, '')); }
  if (t.closest('[data-restore]')) {
    if (!await AppModal.confirm('Restore the original file?', 'GameUserSettings.ini goes back to the way it was before this app first changed it. Every game setting changed since then (graphics, controls) goes back too. Close the game first.', 'Restore')) return;
    try { S.st = await api.restore(); setDraftFrom(S.st); toast('Original file restored'); } catch (e) { fail(e); } return render();
  }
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
    const k = id === 'rx' ? 'x' : 'y'; S.draft[k] = Number(ev.target.value);
    $('#' + (k === 'x' ? 'nx' : 'ny')).value = S.draft[k]; const big = $('.readout .big'); if (big) big.innerHTML = `${S.draft.x}<i>\u00d7</i>${S.draft.y}`;
    document.querySelectorAll('.chip').forEach(c => c.classList.toggle('on', c.dataset.size === `${S.draft.x}x${S.draft.y}`)); renderActions();
  }
});
document.addEventListener('change', ev => {
  const id = ev.target.id, d = ev.target.dataset || {};
  if (d.o) return setOpt(d.o, Number(ev.target.value), 250);
  if (d.on) {
    const o = optOf(d.on), v = Number(ev.target.value); if (!o || ev.target.value === '' || !Number.isFinite(v)) return render();
    return setOpt(d.on, Math.round(clamp(v, o.min, o.max) * 1e6) / 1e6, 400);
  }
  if (id === 'rx' || id === 'ry') return change({ [id === 'rx' ? 'x' : 'y']: Number(ev.target.value) }, 250);
  if (id === 'nx' || id === 'ny') {
    const v = Math.round(Number(ev.target.value)); if (!Number.isFinite(v)) return render();
    return change({ [id === 'nx' ? 'x' : 'y']: clamp(v, MIN, MAX) }, 400);
  }
});
// the game may have rewritten the file (or been started) while this page was in the background
window.addEventListener('focus', () => load(true));
api.onSettings(async () => { try { applyAccent((await api.getSettings()).accent); } catch {} });

(async function init() {
  try { applyAccent((await api.getSettings()).accent); } catch {}
  await load(false);
})();
