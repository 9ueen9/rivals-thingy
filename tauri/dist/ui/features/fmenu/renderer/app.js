'use strict';
// F8 menu: the CVars the in-game F8 panel offers and the ones the mod keeps locked. The list goes into a file the in-game panel reads and writes back (a value or Hold changed
// there comes back here); a held CVar is checked twice a second, so the game cannot quietly put its own value back; the mod reports what the game really has (channels fm:*).
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const S = { st: null, sent: '', drag: false };
const CLOSE = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const plural = (n, w) => `${n} ${w}${n === 1 ? '' : 's'}`;
const num = v => { const n = Number(v); return Number.isFinite(n) ? +n.toFixed(4) : 0; };

function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
const clean = e => String(e && e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, '');
const fail = e => toast(clean(e), 5200);
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}

async function load() {
  try { S.st = await api.state(); } catch (e) { S.st = { error: clean(e) }; }
  render();
}
/** a call that answers with the page state: show what it did */
const take = async (p, ok) => { try { const r = await p; if (r && r.error) throw new Error(r.error); if (r && r.cvars) S.st = r; if (ok) ok(r); } catch (e) { fail(e); } render(); };
const list = () => (S.st && S.st.cvars || []).map(c => ({ name: c.name, label: c.label, value: c.value, min: c.min, max: c.max, step: c.step, hold: !!c.hold }));

/** the line under a CVar: what the game has, in words */
function stateLine(c) {
  switch (c.status) {
    case 'held': return ['ok', `Held. The game has ${num(c.now)}.`];
    case 'reset': return ['warn', `The game has ${num(c.now)}. The mod sets it back to ${num(c.value)} within half a second.`];
    case 'nolock': return ['bad', 'The mod in your game has no lock yet. Rebuild it on the In-game page, then restart the game.'];
    case 'waiting': return ['', S.st.data && S.st.data.alive ? 'Waiting for the mod to report this CVar.' : 'Held. It is set when the game starts and kept from then on.'];
    default: return ['', 'Not held. Apply sets it once in the lobby and the game may change it again.'];
  }
}
function cvarsCard(st) {
  const L = st.cvars || [], d = st.data || {}, live = !!d.alive;
  const rows = L.map((c, i) => {
    const v = clamp(num(c.value), num(c.min), num(c.max)), [cls, text] = stateLine(c);
    return `<div class="cv" data-i="${i}">
      <span class="nm" title="${esc(c.name)}">${esc(c.label || c.name)}<span class="meta mono">${esc(c.name)}</span></span>
      <span class="ctl">
        <input type="range" data-range="${i}" min="${esc(c.min)}" max="${esc(c.max)}" step="${esc(c.step)}" value="${esc(v)}" aria-label="${esc(c.label || c.name)}">
        <input class="input mono num" type="number" data-num="${i}" min="${esc(c.min)}" max="${esc(c.max)}" step="${esc(c.step)}" value="${esc(v)}" aria-label="Value">
        <label class="instant"><span>Hold</span><button class="utog ${c.hold ? 'on' : ''}" data-hold="${i}" role="switch" aria-checked="${!!c.hold}"></button></label>
        ${c.hold ? '' : `<button class="btn sm" data-apply="${i}" ${d.found ? '' : 'disabled'}>Apply</button>`}
        <button class="ibtn" data-del="${i}" title="Remove CVar" aria-label="Remove ${esc(c.name)}">${CLOSE}</button>
      </span>
      <span class="state ${cls}">${esc(text)}</span>
    </div>`;
  }).join('');
  const link = d.found ? '' : '<div class="d">Not connected to the game yet. Start Marvel Rivals, log in, then press Find in the Connection card on the In-game page. Held CVars are saved to the game\'s folder as soon as it is found.</div>';
  const note = d.found && !live ? '<div class="d">No sign of the mod for a few seconds: the game is closed, or the mod in your game is an older build that goes quiet when a match loads. Rebuild it on the In-game page and restart the game. Held CVars are applied as soon as it runs.</div>' : '';
  return `<section class="ucard"><h2>CVars <span class="hint">held ones are kept at your value, also after the game restarts</span></h2><div class="build">
    <div class="d">Press F8 in the game to open the panel: the list below is its Graphics section, and the skin you pick there is remembered. A held CVar is set back within half a second whenever the game changes it, also in a match. Rebuild the mod on the In-game page once so it includes the panel.</div>
    ${link}${note}
  </div>
  ${rows || '<div class="empty">No CVars yet. Add one below.</div>'}
  <div class="build"><div class="addrow">
    <span class="btns">
      <input class="input mono" id="cv-name" placeholder="r.ScreenPercentage" style="width:190px" aria-label="CVar name">
      <input class="input" id="cv-label" placeholder="Label (optional)" style="width:130px" aria-label="Label">
      <span class="d">Min</span><input class="input mono" id="cv-min" type="number" step="any" value="30" title="Lowest" style="width:62px" aria-label="Lowest value">
      <span class="d">Max</span><input class="input mono" id="cv-max" type="number" step="any" value="100" title="Highest" style="width:62px" aria-label="Highest value">
      <span class="d">Step</span><input class="input mono" id="cv-step" type="number" step="any" value="1" title="Step" style="width:58px" aria-label="Step">
      <span class="d">Value</span><input class="input mono" id="cv-val" type="number" step="any" value="100" title="Value" style="width:66px" aria-label="Value">
      <button class="btn sm" data-add>Add</button>
    </span>
    <button class="btn" data-all ${d.found && L.length ? '' : 'disabled'}>Apply all once</button>
  </div>${S.sent ? `<div class="d">${esc(S.sent)}</div>` : ''}</div></section>`;
}
function render() {
  const st = S.st, page = $('#page'), top = page.scrollTop;
  if (!st) { $('#cards').innerHTML = ''; return; }
  if (st.error) { $('#cards').innerHTML = `<div class="banner">${esc(st.error)}</div>`; return; }
  const a = document.activeElement, keep = a && a.id && /^cv-(name|label|min|max|step|val)$/.test(a.id) ? [a.id, a.selectionStart] : null;
  $('#cards').innerHTML = cvarsCard(st);
  page.scrollTop = top;
  if (keep) { const el = $('#' + keep[0]); if (el) { el.focus(); try { el.setSelectionRange(keep[1], keep[1]); } catch {} } }
}

document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if ((el = t.closest('[data-hold]'))) { const l = list(), i = Number(el.dataset.hold); if (!l[i]) return; l[i].hold = !l[i].hold; return take(api.save(l), () => toast(l[i].hold ? 'Held. The mod keeps it at your value.' : 'Not held any more. The game may change it again.')); }
  if ((el = t.closest('[data-apply]'))) {
    const c = (S.st.cvars || [])[Number(el.dataset.apply)]; if (!c) return; S.sent = '';
    try { const o = await api.apply({ name: c.name, value: Number(c.value) }); if (o && o.error) throw new Error(o.error);
      S.sent = o.live ? `Sent ${c.name} ${num(c.value)}. The game applies it within a second.` : `Queued ${c.name} ${num(c.value)}. The game applies it once the mod runs.`; toast(o.live ? 'Sent to the game' : 'Queued'); }
    catch (e) { fail(e); }
    return render();
  }
  if (t.closest('[data-all]')) {
    S.sent = '';
    try { const o = await api.applyAll(); if (o && o.error) throw new Error(o.error);
      S.sent = o.live ? `Sent ${plural(o.count || 0, 'CVar')} to the running game.` : `Queued ${plural(o.count || 0, 'CVar')}.`; toast(o.live ? 'Sent to the game' : 'Queued'); }
    catch (e) { fail(e); }
    return render();
  }
  if ((el = t.closest('[data-del]'))) { const l = list(); l.splice(Number(el.dataset.del), 1); return take(api.save(l)); }
  if (t.closest('[data-add]')) {
    const name = ($('#cv-name').value || '').trim();
    if (!/^[A-Za-z0-9._-]+$/.test(name)) return toast('Use a valid CVar name, for example r.ScreenPercentage');
    const label = ($('#cv-label').value || '').trim() || name;
    let min = Number($('#cv-min').value), max = Number($('#cv-max').value), step = Math.abs(Number($('#cv-step').value)) || 1, value = Number($('#cv-val').value);
    if (!Number.isFinite(min)) min = 0; if (!Number.isFinite(max)) max = 100; if (max < min) [min, max] = [max, min];
    if (!Number.isFinite(value)) value = min; value = clamp(value, min, max);
    const l = list(); if (l.some(c => c.name.toLowerCase() === name.toLowerCase())) return toast('That CVar is already in the list.');
    l.push({ name, label, min, max, step, value, hold: true });
    return take(api.save(l), () => { S.sent = `Added ${name}. It is held at ${num(value)}.`; });
  }
});
document.addEventListener('change', ev => {
  const el = ev.target; if (!el || !el.dataset) return; S.drag = false;
  if (el.dataset.range !== undefined || el.dataset.num !== undefined) {
    const i = Number(el.dataset.range !== undefined ? el.dataset.range : el.dataset.num), l = list(); if (!l[i]) return;
    l[i].value = clamp(Number(el.value) || 0, Number(l[i].min), Number(l[i].max)); S.sent = '';
    return take(api.save(l));
  }
});
document.addEventListener('input', ev => {      // the number follows the slider while you drag, and the slider follows the number while you type
  const el = ev.target; if (!el || !el.dataset) return;
  const i = el.dataset.range !== undefined ? Number(el.dataset.range) : el.dataset.num !== undefined ? Number(el.dataset.num) : -1; if (i < 0) return; S.drag = true;
  const other = $(el.dataset.range !== undefined ? `[data-num="${i}"]` : `[data-range="${i}"]`); if (other) other.value = el.value;
  if (S.st && S.st.cvars && S.st.cvars[i]) S.st.cvars[i].value = Number(el.value);
});
document.addEventListener('keydown', ev => { if (ev.key === 'Enter' && ev.target && ev.target.tagName === 'INPUT') ev.target.blur(); });
window.addEventListener('focus', load);
// what the game has changes on its own: look again every couple of seconds, but never while a value is being edited
setInterval(() => {
  if (document.visibilityState !== 'visible' || S.drag) return; const a = document.activeElement; if (a && a.tagName === 'INPUT') return;
  api.state().then(s => { if (s && !s.error && !S.drag) { S.st = s; render(); } }).catch(() => {});
}, 2500);
api.onSettings(async () => { try { applyAccent((await api.getSettings()).accent); } catch {} });

(async function init() {
  try { applyAccent((await api.getSettings()).accent); } catch {}
  await load();
})();
