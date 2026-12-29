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
// ratio: the aspect ratio lock of the resolution - w:h is the locked ratio; last: the side you edited last ('x' / 'y')
const S = { st: null, draft: { x: 1920, y: 1080, mode: 1, o: {} }, busy: false, ratio: { on: false, w: 16, h: 9 }, last: 'x', ratioInit: false };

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
/** the ratio of a size, in whole numbers of at most 999 */
function ratioOf(x, y) {
  const g = gcd(x, y) || 1; let w = x / g, h = y / g;
  if (w > 999 || h > 999) { const k = 999 / Math.max(w, h); w = Math.max(1, Math.round(w * k)); h = Math.max(1, Math.round(h * k)); }
  return [w, h];
}
/** what the ratio boxes show: the locked ratio, or - with the lock off - the ratio of the size on screen */
const shownRatio = () => (S.ratio.on ? [S.ratio.w, S.ratio.h] : ratioOf(S.draft.x, S.draft.y));
/** the lock: with it on, whichever side you change, the other one follows (a patch that sets both sides, like a preset, is left alone) */
function withLock(p) {
  if (('x' in p) !== ('y' in p)) S.last = 'x' in p ? 'x' : 'y';
  const r = S.ratio; if (!r.on || ('x' in p) === ('y' in p)) return p; const q = { ...p };
  if ('x' in p) { q.y = Math.round(p.x * r.h / r.w); if (q.y < MIN || q.y > MAX) { q.y = clamp(q.y, MIN, MAX); q.x = clamp(Math.round(q.y * r.w / r.h), MIN, MAX); } }
  else { q.x = Math.round(p.y * r.w / r.h); if (q.x < MIN || q.x > MAX) { q.x = clamp(q.x, MIN, MAX); q.y = clamp(Math.round(q.x * r.h / r.w), MIN, MAX); } }
  return q;
}
const driver = () => (S.last === 'y' ? { y: S.draft.y } : { x: S.draft.x });      // the side you edited last: it stays when the ratio changes
function saveRatio() { api.setRatio({ on: S.ratio.on, w: S.ratio.w, h: S.ratio.h }).catch(fail); }
/** a saved lock is back on at start with its ratio */
function initRatio(st) {
  if (S.ratioInit) return; S.ratioInit = true;
  const r = st.ratio; if (r && r.on && Number.isInteger(r.w) && Number.isInteger(r.h)) S.ratio = { on: true, w: clamp(r.w, 1, 999), h: clamp(r.h, 1, 999) };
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
  const st = S.st; if (!st) return; const d = S.draft, ok = ready(), dis = ok ? '' : 'disabled', r = S.ratio, [rw, rh] = shownRatio();
  const file = `<section class="ucard"><h2>File</h2>
    <div class="fileline"><span class="stat ${ok ? 'ok' : 'bad'}">${ok ? 'Found' : st.exists ? 'Cannot be read' : 'Not found'}</span><span class="path mono">${esc(st.path || '%LOCALAPPDATA%\\Marvel\\Saved\\Config\\Windows\\GameUserSettings.ini')}</span>
      <button class="btn" data-reload>Rescan</button>${st.exists ? '<button class="btn" data-folder>Open folder</button>' : ''}</div>
    ${!ok ? `<div class="banner">${esc(st.error || (st.exists ? 'The file is not plain UTF-8 text, so it is left alone.' : 'GameUserSettings.ini was not found. Start Marvel Rivals once so the game creates it, then open this page again.'))}</div>` : ''}
    ${ok && st.running ? '<div class="banner">Marvel Rivals is running. It writes this file again when it closes, so close the game first or your change is lost.</div>' : ''}
  </section>`;
  const res = `<section class="ucard"><h2>Resolution</h2>
    <div class="dim"><label for="rx">Width</label><input type="range" id="rx" min="${W_RANGE[0]}" max="${W_RANGE[1]}" step="1" value="${clamp(d.x, W_RANGE[0], W_RANGE[1])}" ${dis}><input class="input mono" id="nx" type="number" min="${MIN}" max="${MAX}" value="${d.x}" ${dis}></div>
    <div class="dim"><label for="ry">Height</label><input type="range" id="ry" min="${H_RANGE[0]}" max="${H_RANGE[1]}" step="1" value="${clamp(d.y, H_RANGE[0], H_RANGE[1])}" ${dis}><input class="input mono" id="ny" type="number" min="${MIN}" max="${MAX}" value="${d.y}" ${dis}></div>
    <div class="ratio"><b>Aspect ratio</b>
      <span class="rin"><input class="input mono" id="aw" type="number" min="1" max="999" value="${rw}" aria-label="Ratio width" ${r.on ? dis : 'disabled'}><i>:</i><input class="input mono" id="ah" type="number" min="1" max="999" value="${rh}" aria-label="Ratio height" ${r.on ? dis : 'disabled'}></span>
      <label class="instant"><span>Lock</span><button class="utog ${r.on ? 'on' : ''}" data-rlock role="switch" aria-checked="${r.on}" ${dis}></button></label></div>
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
  $('#cards').innerHTML = file + res + modCard() + win + pre + more; page.scrollTop = top;
  if (fid) { const el = document.getElementById(fid); if (el) { el.focus(); if (pos != null && el.type !== 'number') try { el.setSelectionRange(pos, pos); } catch {} } }
}

// ------------------------------------------------------------------ the in-game list mod (its own size boxes, so Instant save never touches the ini from here)
S.mi = { x: 1440, y: 1080, w: 4, h: 3, on: false };
const gm = () => S.gm || (S.gm = { sizes: [], fps: false, max: 1000, fxaa: false, ...((S.st && S.st.gameMod) || {}) });
const mbox = (k, label) => `<input class="input mono" id="m${k}" type="number" min="1" value="${S.mi[k]}" aria-label="${label}" ${(k === 'w' || k === 'h') && !S.mi.on ? 'disabled' : ''} style="width:76px">`;
function modCard() {
  const m = gm(), c = S.mi;
  if (!c.on && c.x > 0 && c.y > 0) [c.w, c.h] = ratioOf(c.x, c.y);      // unlocked: the ratio only shows what you typed
  return `<section class="ucard"><h2>In-game list (mod)</h2>
    <div class="urow"><div class="ctl" style="flex-wrap:wrap">${mbox('x', 'Width')} × ${mbox('y', 'Height')}<span class="muted">ratio</span>${mbox('w', 'Ratio width')} : ${mbox('h', 'Ratio height')}<label class="instant"><span>Lock</span><button class="utog ${c.on ? 'on' : ''}" data-mlock role="switch" aria-checked="${c.on}" aria-label="Lock the ratio"></button></label></div><button class="btn" data-madd>Add</button></div>
    ${m.sizes.map((s, i) => { const [x, y] = s.split('x').map(Number); return `<div class="urow"><div class="t">${fmt(x, y)} <span class="muted">${aspect(x, y)}</span></div><button class="btn" data-mdel="${i}">Remove</button></div>`; }).join('')}
    <div class="urow"><div class="t">Raise the Custom FPS Cap</div><div class="ctl"><input class="input mono" id="mmax" type="number" min="241" max="1000" value="${m.max}" aria-label="FPS maximum" style="width:76px"><button class="utog ${m.fps ? 'on' : ''}" data-mfps role="switch" aria-checked="${m.fps}" aria-label="Raise the FPS cap"></button></div></div>
    <div class="urow"><div class="t">Add FXAA to Anti-Aliasing</div><div class="ctl"><button class="utog ${m.fxaa ? 'on' : ''}" data-mfxaa role="switch" aria-checked="${m.fxaa}" aria-label="Add FXAA"></button></div></div>
    <div class="urow"><div class="d">Builds FPSCap_9999999_P. Close the game first.</div><button class="btn primary" data-mbuild ${S.busy ? 'disabled' : ''}>${S.busy ? 'Working…' : 'Build mod'}</button></div></section>`;
}
async function saveMod(build) {
  if (S.busy) return; S.busy = build; render();
  try { S.st = await api.gameMod({ ...gm(), build }); if (build) toast('Mod built. Start the game to see it.', 5200); } catch (e) { fail(e); }
  S.busy = false; render();
}
document.addEventListener('click', ev => {
  const t = ev.target.closest('[data-mdel],[data-madd],[data-mfps],[data-mfxaa],[data-mbuild],[data-mlock]'); if (!t || S.busy) return;
  const m = gm(), { x, y } = S.mi, d = t.dataset;
  if (d.mlock !== undefined) { S.mi.on = !S.mi.on; return render(); }
  if (d.mdel !== undefined) m.sizes.splice(Number(d.mdel), 1);
  if (d.madd !== undefined) {
    if (!Number.isInteger(x) || !Number.isInteger(y) || x < 800 || y < 600 || x > MAX || y > MAX) return toast('Use whole numbers, at least 800 × 600');
    if (!m.sizes.includes(`${x}x${y}`)) m.sizes.push(`${x}x${y}`);
  }
  if (d.mfps !== undefined) m.fps = !m.fps;
  if (d.mfxaa !== undefined) m.fxaa = !m.fxaa;
  saveMod(d.mbuild !== undefined);
});
document.addEventListener('input', ev => {      // the same maths as the ratio lock: the other side follows
  const id = ev.target.id; if (!['mx', 'my', 'mw', 'mh'].includes(id)) return;
  const c = S.mi; c[id[1]] = Number(ev.target.value);
  if (!c.on) { if (c.x > 0 && c.y > 0) { [c.w, c.h] = ratioOf(c.x, c.y); $('#mw').value = c.w; $('#mh').value = c.h; } return; }
  const k = id === 'my' ? 'x' : 'y', v = Math.round(k === 'x' ? c.y * c.w / c.h : c.x * c.h / c.w);
  if (v > 0 && Number.isFinite(v)) { c[k] = v; $('#m' + k).value = v; }
});
document.addEventListener('change', ev => { if (ev.target.id === 'mmax') { gm().max = clamp(Math.round(Number(ev.target.value)) || 1000, 241, 1000); saveMod(false); } });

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
    if (S.ratio.on) { [S.ratio.w, S.ratio.h] = ratioOf(x, y); saveRatio(); }      // the lock follows a preset's ratio
    return change({ x, y });
  }
  if (t.closest('[data-rlock]')) { S.ratio = S.ratio.on ? { ...S.ratio, on: false } : { on: true, w: shownRatio()[0], h: shownRatio()[1] }; saveRatio(); return render(); }      // turning it on locks the ratio on screen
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
  if ((id === 'nx' || id === 'ny') && S.ratio.on) {       // typing: the other side follows while you type
    const v = Number(ev.target.value); if (ev.target.value === '' || !Number.isFinite(v)) return;
    const k = id === 'nx' ? 'x' : 'y', o = k === 'x' ? 'y' : 'x', p = withLock({ [k]: clamp(Math.round(v), MIN, MAX) });
    S.draft[k] = p[k]; S.draft[o] = p[o]; $('#n' + o).value = p[o]; $('#r' + o).value = clamp(p[o], (o === 'x' ? W_RANGE : H_RANGE)[0], (o === 'x' ? W_RANGE : H_RANGE)[1]); return renderActions();
  }
  if (id === 'rx' || id === 'ry') {
    Object.assign(S.draft, withLock({ [id === 'rx' ? 'x' : 'y']: Number(ev.target.value) })); const d = S.draft;
    $('#nx').value = d.x; $('#ny').value = d.y; $('#rx').value = clamp(d.x, W_RANGE[0], W_RANGE[1]); $('#ry').value = clamp(d.y, H_RANGE[0], H_RANGE[1]);
    if (!S.ratio.on) { const [w, h] = shownRatio(); $('#aw').value = w; $('#ah').value = h; }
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
    if (!S.ratio.on) return render();
    S.ratio[id === 'aw' ? 'w' : 'h'] = clamp(v, 1, 999); saveRatio(); return change(withLock(driver()), 400);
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
