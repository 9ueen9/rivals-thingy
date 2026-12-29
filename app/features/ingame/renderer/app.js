'use strict';
// In-game: our own swapper mod (pps + FOVv2 + the in-game logic in ONE mod), the library of skin swaps it mounts at login, and the live link to the running game
// (a change of resolution, or of a hero's skin, reaches the game within a second). The work is done by the app (channels ig:*).
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const MIN = 200, MAX = 16384;
const S = { st: null, busy: false, log: [], gl: null, res: null, ratioInit: false, last: 'x', save: true, sent: '', q: '', cvarSent: '' };
const CLOSE = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';

function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
const clean = e => String(e && e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, '');
const fail = e => toast(clean(e), 5200);
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const when = ms => { try { return new Date(ms).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }); } catch { return ''; } };
const plural = (n, w) => `${n} ${w}${n === 1 ? '' : 's'}`;
const kb = n => (n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB');
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// ------------------------------------------------------------------ the resolution (the same aspect ratio lock as the Display page)
const gcd = (a, b) => (b ? gcd(b, a % b) : a);
function ratioOf(x, y) { const g = gcd(x, y) || 1; let w = x / g, h = y / g; if (w > 999 || h > 999) { const k = 999 / Math.max(w, h); w = Math.max(1, Math.round(w * k)); h = Math.max(1, Math.round(h * k)); } return [w, h]; }
const R = () => S.res;
const shownRatio = () => (R().ratio.on ? [R().ratio.w, R().ratio.h] : ratioOf(R().x, R().y));
/** with the lock on, whichever side changes, the other one follows */
function withLock(p) {
  if (('x' in p) !== ('y' in p)) S.last = 'x' in p ? 'x' : 'y';
  const r = R().ratio; if (!r.on || ('x' in p) === ('y' in p)) return p; const q = { ...p };
  if ('x' in p) { q.y = Math.round(p.x * r.h / r.w); if (q.y < MIN || q.y > MAX) { q.y = clamp(q.y, MIN, MAX); q.x = clamp(Math.round(q.y * r.w / r.h), MIN, MAX); } }
  else { q.x = Math.round(p.y * r.w / r.h); if (q.x < MIN || q.x > MAX) { q.x = clamp(q.x, MIN, MAX); q.y = clamp(Math.round(q.x * r.h / r.w), MIN, MAX); } }
  return q;
}
const driver = () => (S.last === 'y' ? { y: R().y } : { x: R().x });
function saveRatio() { api.setRatio({ on: R().ratio.on, w: R().ratio.w, h: R().ratio.h }).catch(fail); }
function initRes(st) {
  if (S.ratioInit || !st.res) return; S.ratioInit = true; const r = st.res.ratio;
  S.res = { x: Number.isInteger(st.res.x) ? st.res.x : 1920, y: Number.isInteger(st.res.y) ? st.res.y : 1080, mode: [0, 1, 2].includes(st.res.mode) ? st.res.mode : 1, ratio: { on: false, w: 16, h: 9 } };
  if (r && r.on && Number.isInteger(r.w) && Number.isInteger(r.h)) S.res.ratio = { on: true, w: clamp(r.w, 1, 999), h: clamp(r.h, 1, 999) };
}

// ------------------------------------------------------------------ state
async function load() {
  try { S.st = await api.state(); if (S.st && !S.st.error) initRes(S.st); } catch (e) { S.st = { error: clean(e) }; }
  render();
}
/** a call that answers with the page state: show what it did */
const take = async (p, ok) => { try { const r = await p; if (r && r.error) throw new Error(r.error); if (r && r.gameFound !== undefined) S.st = r; if (ok) ok(r); } catch (e) { fail(e); } render(); };

// ------------------------------------------------------------------ cards
function modCard(st) {
  const b = st.built, opts = (cur, none) => `${none ? `<option value="" ${cur ? '' : 'selected'}>${none}</option>` : ''}${(st.mods || []).map(m => `<option value="${esc(m.name)}" ${m.name === cur ? 'selected' : ''}>${esc(m.name)}${m.enabled ? '' : ' (switched off)'}</option>`).join('')}`;
  const cur = (n) => n && !(st.mods || []).some(m => m.name === n) ? `<option value="${esc(n)}" selected>${esc(n)}</option>` : '';
  const status = st.exists ? `<span class="stat ok">${esc(st.file)} is in ~mods${b && b.at ? `, built ${esc(when(b.at))}` : ''}</span>` : `<span class="stat muted">Will be saved as ${esc(st.file)}</span>`;
  return `<section class="ucard"><h2>Swapper mod</h2><div class="build">
    <div class="d">One mod with the mod loader (pps), the FOV changer and the swapper inside it, so only this one stays switched on.</div>
    <div class="frow"><span>Mod loader (pps)</span><select class="input" id="spps" ${S.busy ? 'disabled' : ''}>${cur(st.pps)}${opts(st.pps, st.pps ? '' : 'Choose...')}</select></div>
    <div class="frow"><span>FOV changer</span><select class="input" id="sfov" ${S.busy ? 'disabled' : ''}>${cur(st.fov)}${opts(st.fov, 'None')}</select></div>
    <div class="frow">${status}<span class="btns">${st.exists ? `<button class="btn danger" data-unbuild ${S.busy ? 'disabled' : ''}>Remove mod</button>` : ''}${S.busy ? '<button class="btn" data-cancel>Stop</button>' : ''}<button class="btn primary" data-build ${!st.pps || S.busy ? 'disabled' : ''}>${st.exists ? 'Rebuild mod' : 'Build mod'}</button></span></div>
    ${S.log.length ? `<div class="blog" id="blog">${S.log.map(l => `<div class="${esc(l.level || '')}">${esc(l.line)}</div>`).join('')}</div>` : ''}
  </div></section>`;
}
function linkCard(st) {
  const d = st.data || {}; let stat;
  if (d.alive) stat = '<span class="stat ok">The game is running with the mod</span>';
  else if (d.found) stat = `<span class="stat muted">The mod is not running now${d.age != null ? ` (last seen ${d.age < 120 ? d.age + ' s' : d.age < 7200 ? Math.round(d.age / 60) + ' min' : Math.round(d.age / 3600) + ' h'} ago)` : ''}</span>`;
  else stat = '<span class="stat warn">Not connected yet</span>';
  const g = S.gl, lines = g && g.lines && g.lines.length ? `<div class="blog" id="glog">${g.lines.map(l => `<div>${esc(l)}</div>`).join('')}</div>` : '';
  return `<section class="ucard"><h2>Connection <span class="hint">how the app talks to the game</span></h2><div class="build">
    <div class="frow">${stat}<span class="btns"><button class="btn sm" data-find ${S.busy ? 'disabled' : ''}>Find</button><button class="btn sm" data-choose ${S.busy ? 'disabled' : ''}>Choose folder...</button><button class="btn sm" data-glog ${d.found ? '' : 'disabled'}>Show the mod's log</button></span></div>
    ${d.found ? `<div class="d mono">${esc(d.dir)}</div>` : '<div class="d">Start Marvel Rivals, log in and wait for the message that mods are loaded. The mod leaves a file behind; Find looks for it.</div>'}
    ${g && !g.lines.length ? '<div class="d">No lines from the mod in the log yet.</div>' : lines}
  </div></section>`;
}
function skinsCard(st) {
  const K = st.skins || {}, hs = K.heroes || [], picks = K.picks || {}, d = st.data || {};
  if (!hs.length) return '<section class="ucard"><h2>Live skins</h2><div class="empty">No skin list found yet. Open Settings and update the hero names, then come back.</div></section>';
  const q = S.q.trim().toLowerCase(), shown = hs.filter(h => !q || h.name.toLowerCase().includes(q) || h.id.includes(q)), n = Object.keys(picks).length;
  const age = K.statusAge == null ? '' : K.statusAge < 120 ? `${K.statusAge} s ago` : K.statusAge < 7200 ? `${Math.round(K.statusAge / 60)} min ago` : `${Math.round(K.statusAge / 3600)} h ago`;
  const rep = K.status ? `<div class="d mono">Game says: ${esc(K.status)}${age ? ` (${age})` : ''}</div>` : d.found ? '<div class="d">The game has not reported any skin yet. Rebuild the mod, restart the game and log in.</div>' : '';
  const rows = shown.map(h => { const cur = picks[h.id] || '';
    return `<div class="mrow"><span class="nm" title="${esc(h.id)}">${esc(h.name)}</span><select class="input" data-skin="${esc(h.id)}"><option value="" ${cur ? '' : 'selected'}>The skin you have equipped</option>${h.skins.map(s => `<option value="${esc(s.id)}" ${s.id === cur ? 'selected' : ''}>${esc(s.name || 'Skin')} (${esc(s.id)})</option>`).join('')}</select></div>`; }).join('');
  return `<section class="ucard"><h2>Live skins <span class="hint">every skin, changed in the running game, kept for the next start</span></h2><div class="build">
    <div class="frow"><input class="input" id="lf" type="search" placeholder="Find a hero" value="${esc(S.q)}" aria-label="Find a hero"><label class="instant"><span>Also change the character's skin (sounds)</span><button class="utog ${K.meshOnly ? '' : 'on'}" data-skinmode role="switch" aria-checked="${!K.meshOnly}"></button></label></div>
    <div class="d">Pick a skin for a hero and play that hero: the skin changes within a second of spawning. ${n ? `${plural(n, 'hero')} picked.` : ''} Going back to your equipped skin takes effect at the next spawn.</div>${rep}
  </div>${rows || '<div class="empty">No hero matches.</div>'}</section>`;
}
function swapsCard(st) {
  const L = st.lib || {}, hs = L.heroes || [], rs = L.rows || [];
  const label = r => `${r.skin}${r.target ? ' replaces ' + r.target : ' (default skin)'}${r.present ? '' : ' - files missing'}`;
  const rows = hs.map(h => { const mine = rs.filter(r => r.hero.toLowerCase() === h.toLowerCase()), cur = (L.picks || {})[h] || '';
    return `<div class="mrow"><span class="nm">${esc(h)}</span><select class="input" data-pick="${esc(h)}" ${S.busy ? 'disabled' : ''}><option value="" ${cur ? '' : 'selected'}>The game's own skin</option>${mine.map(r => `<option value="${esc(r.id)}" ${r.id === cur ? 'selected' : ''} ${r.present ? '' : 'disabled'}>${esc(label(r))}</option>`).join('')}</select></div>`; }).join('');
  const old = rs.filter(r => r.newer).length;
  return `<section class="ucard"><h2>Skin swaps <span class="hint">one pick per hero, kept after the game closes</span> ${old ? `<button class="btn sm" data-sync>Update ${plural(old, 'swap')}</button>` : ''}</h2>${rows || '<div class="empty">No swaps yet. Build swaps on the Skin Swap page, then add them below.</div>'}
    ${rs.length ? `<div class="libhead">Library <span class="d mono">${esc(L.dir)}</span></div>${rs.map(r => `<div class="mrow"><span class="nm">${esc(r.name)}</span>${r.present ? '' : '<span class="tag bad">files missing</span>'}${r.newer ? '<span class="tag warn">newer build in ~mods</span>' : ''}<button class="ibtn" data-rm="${esc(r.id)}" title="Take out of the library" ${S.busy ? 'disabled' : ''}>${CLOSE}</button></div>`).join('')}` : ''}</section>`;
}
function addCard(st) {
  const c = (st.lib && st.lib.cand) || []; if (!c.length) return '';
  return `<section class="ucard"><h2>Swaps in ~mods <span class="hint">built on the Skin Swap page</span> <button class="btn sm" data-addall ${S.busy ? 'disabled' : ''}>Add all</button></h2>${c.map(m => `<div class="mrow"><span class="nm" title="${esc(m.name)}">${esc(m.name)}</span><span class="meta">${esc(m.hero)}, skin ${esc(m.skin)}${m.target ? ' on ' + esc(m.target) : ''}</span><span class="meta">${kb(m.size)}</span><button class="btn sm" data-add="${esc(m.name)}" ${S.busy ? 'disabled' : ''}>Add</button></div>`).join('')}
    <div class="d pad">Adding copies a swap into the library and switches its copy in ~mods off, so the game does not load it twice.</div></section>`;
}
function cvarsCard(st) {
  const list = Array.isArray(st.cvars) ? st.cvars : [];
  const ok = !!(st.data && st.data.found);
  const rows = list.map((c, i) => {
    const v = clamp(Number(c.value) || 0, Number(c.min) || 0, Number(c.max) || 100);
    const lk = c.locked !== false;
    return `<div class="mrow" data-cvi="${i}">
      <span class="nm" title="${esc(c.name)}">${esc(c.label || c.name)} <span class="meta mono">${esc(c.name)}</span></span>
      <span class="ctl" style="display:inline-flex;align-items:center;gap:6px;flex-wrap:wrap">
        <input type="range" data-cvrange="${i}" min="${esc(c.min)}" max="${esc(c.max)}" step="${esc(c.step)}" value="${esc(v)}" style="width:110px">
        <input class="input mono" type="number" data-cvnum="${i}" min="${esc(c.min)}" max="${esc(c.max)}" step="${esc(c.step)}" value="${esc(v)}" style="width:70px">
        <label class="instant" title="Save slider value to RMS_Lock_*.txt and re-apply on startup and every spawn"><span>Lock</span><button class="utog ${lk ? 'on' : ''}" data-cvlock="${i}" role="switch" aria-checked="${lk}"></button></label>
        <button class="btn sm" data-cvapply="${i}" ${ok ? '' : 'disabled'}>Apply</button>
        <button class="ibtn" data-cvdel="${i}" title="Remove CVar">${CLOSE}</button>
      </span>
    </div>`;
  }).join('');
  const sent = S.cvarSent ? `<div class="d">${esc(S.cvarSent)}</div>` : '';
  return `<section class="ucard"><h2>Live CVars <span class="hint">in-game Settings → Other sliders (needs FOV changer)</span></h2><div class="build">
    <div class="d">CVars below are built directly into <b>Settings → Other</b> when you click <b>Rebuild mod</b>. Locked CVars save their value to <code>RMS_Lock_*.txt</code> and re-apply on startup and spawn so the game can't override them.</div>
    ${rows || '<div class="empty">No CVars added yet.</div>'}
    <div class="frow" style="flex-wrap:wrap;gap:6px">
      <span class="btns" style="flex-wrap:wrap;gap:6px">
        <input class="input mono" id="cv-name" placeholder="r.ScreenPercentage" style="width:190px">
        <input class="input" id="cv-label" placeholder="Label (optional)" style="width:130px">
        <input class="input mono" id="cv-min" type="number" step="any" value="30" title="Min" style="width:62px">
        <input class="input mono" id="cv-max" type="number" step="any" value="100" title="Max" style="width:62px">
        <input class="input mono" id="cv-step" type="number" step="any" value="1" title="Step" style="width:58px">
        <input class="input mono" id="cv-val" type="number" step="any" value="100" title="Value" style="width:66px">
        <button class="btn sm" data-cvadd>Add</button>
      </span>
      <button class="btn primary" data-cvall ${ok && list.length ? '' : 'disabled'}>Apply all</button>
    </div>${sent}
  </div></section>`;
}
function resCard(st) {
  if (!S.res) return ''; const r = R(), [rw, rh] = shownRatio(), on = r.ratio.on, ok = !!(st.data && st.data.found) || S.save;
  const presets = (st.res && st.res.presets) || [], sent = S.sent ? `<div class="d">${esc(S.sent)}</div>` : '';
  return `<section class="ucard"><h2>Resolution now <span class="hint">changes the running game without a restart</span></h2><div class="build">
    <div class="frow"><span>Width and height</span><span class="rin"><input class="input mono" id="rx" type="number" min="${MIN}" max="${MAX}" value="${r.x}" aria-label="Width"><i>\u00d7</i><input class="input mono" id="ry" type="number" min="${MIN}" max="${MAX}" value="${r.y}" aria-label="Height"></span></div>
    <div class="frow"><span>Aspect ratio</span><span class="rin"><input class="input mono" id="aw" type="number" min="1" max="999" value="${rw}" ${on ? '' : 'disabled'} aria-label="Ratio width"><i>:</i><input class="input mono" id="ah" type="number" min="1" max="999" value="${rh}" ${on ? '' : 'disabled'} aria-label="Ratio height"><label class="instant"><span>Lock</span><button class="utog ${on ? 'on' : ''}" data-rlock role="switch" aria-checked="${on}"></button></label></span></div>
    <div class="frow"><span>Window mode</span><select class="input" id="rmode"><option value="0" ${r.mode === 0 ? 'selected' : ''}>Fullscreen</option><option value="1" ${r.mode === 1 ? 'selected' : ''}>Borderless</option><option value="2" ${r.mode === 2 ? 'selected' : ''}>Windowed</option></select></div>
    ${presets.length ? `<div class="chips">${presets.map(p => `<button class="chip" data-preset="${p.x}x${p.y}">${esc(p.name)}</button>`).join('')}</div>` : ''}
    <div class="frow"><label class="instant"><span>Also save it for the next start</span><button class="utog ${S.save ? 'on' : ''}" data-rsave role="switch" aria-checked="${S.save}"></button></label>
      <span class="btns"><button class="btn primary" data-apply ${ok ? '' : 'disabled'}>Apply now</button></span></div>${sent}
  </div></section>`;
}
function render() {
  const st = S.st, page = $('#page'), top = page.scrollTop;
  if (!st) { $('#cards').innerHTML = ''; return; }
  if (st.error) { $('#cards').innerHTML = `<div class="banner">${esc(st.error)}</div>`; return; }
  if (!st.gameFound) { $('#cards').innerHTML = '<div class="banner">Set the Marvel Rivals folder in Settings first.</div>'; return; }
  const a = document.activeElement, keep = a && a.id && /^(rx|ry|aw|ah|lf|cv-name|cv-label|cv-min|cv-max|cv-step|cv-val)$/.test(a.id) ? [a.id, a.selectionStart] : null;
  $('#cards').innerHTML = modCard(st) + linkCard(st) + cvarsCard(st) + skinsCard(st) + swapsCard(st) + addCard(st) + resCard(st);
  page.scrollTop = top; for (const id of ['blog', 'glog']) { const bl = $('#' + id); if (bl) bl.scrollTop = bl.scrollHeight; }
  if (keep) { const el = $('#' + keep[0]); if (el) { el.focus(); try { el.setSelectionRange(keep[1], keep[1]); } catch {} } }
}

// ------------------------------------------------------------------ actions
document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if (t.closest('[data-build]')) {
    S.log = []; S.busy = true; render();
    try { const r = await api.build(); if (r && r.error) throw new Error(r.error); if (r && r.cancelled) toast('Stopped'); else if (r && r.ok) toast('Mod built. Start the game once, log in, then press Find.', 5000); }
    catch (e) { fail(e); S.log.push({ line: clean(e), level: 'err' }); }
    S.busy = false; return load();
  }
  if (t.closest('[data-cancel]')) { api.cancel(); return; }
  if (t.closest('[data-unbuild]')) {
    if (!await AppModal.confirm('Remove the swapper mod?', `<span class="mono">${AppModal.esc(S.st.file)}</span> is taken out of ~mods and the mods it was built from are switched back on.`, 'Remove', true)) return;
    S.log = []; S.busy = true; render();
    try { const r = await api.unbuild(); if (r && r.error) throw new Error(r.error); toast('Mod removed'); } catch (e) { fail(e); }
    S.busy = false; return load();
  }
  if (t.closest('[data-find]')) return take(api.find(), r => { if (r && r.data && r.data.found) { toast('Connected'); loadLog(); } });
  if (t.closest('[data-choose]')) return take(api.find({ choose: true }), r => { if (r && r.data && r.data.found) { toast('Connected'); loadLog(); } });
  if (t.closest('[data-glog]')) return loadLog();
  if ((el = t.closest('[data-add]'))) return take(api.libAdd([el.dataset.add]), r => { if (r && r.skipped && r.skipped.length) toast(r.skipped.join('\n'), 6000); });
  if (t.closest('[data-addall]')) return take(api.libAdd(((S.st.lib || {}).cand || []).map(c => c.name)), r => { if (r && r.skipped && r.skipped.length) toast(r.skipped.join('\n'), 6000); });
  if ((el = t.closest('[data-rm]'))) return take(api.libRemove(el.dataset.rm));
  if (t.closest('[data-sync]')) return take(api.libSync(), r => toast(`Updated ${plural(r.synced || 0, 'swap')}`));
  if (t.closest('[data-skinmode]')) return take(api.skinMode(!((S.st.skins || {}).meshOnly)));
  if (t.closest('[data-rsave]')) { S.save = !S.save; return render(); }
  if (t.closest('[data-rlock]')) { const r = R(); r.ratio = r.ratio.on ? { ...r.ratio, on: false } : { on: true, w: shownRatio()[0], h: shownRatio()[1] }; saveRatio(); return render(); }
  if ((el = t.closest('[data-preset]'))) { const [x, y] = el.dataset.preset.split('x').map(Number); const r = R(); r.x = x; r.y = y; if (r.ratio.on) { [r.ratio.w, r.ratio.h] = ratioOf(x, y); saveRatio(); } return render(); }
  if ((el = t.closest('[data-cvapply]'))) {
    const i = Number(el.dataset.cvapply), c = (S.st.cvars || [])[i]; if (!c) return;
    S.cvarSent = '';
    try { const o = await api.cvarApply({ name: c.name, value: Number(c.value) }); if (o && o.error) throw new Error(o.error);
      S.cvarSent = o.live ? `Sent ${c.name} ${c.value}. The game applies it within a second.` : `Queued ${c.name} ${c.value}.`; toast(o.live ? 'Applied in game' : 'Queued'); }
    catch (e) { fail(e); }
    return render();
  }
  if (t.closest('[data-cvall]')) {
    S.cvarSent = '';
    try { const o = await api.cvarApplyAll(); if (o && o.error) throw new Error(o.error);
      S.cvarSent = o.live ? `Sent ${plural(o.count || 0, 'CVar')} to the running game.` : `Queued ${plural(o.count || 0, 'CVar')}.`; toast(o.live ? 'Applied all CVars' : 'Queued'); }
    catch (e) { fail(e); }
    return render();
  }
  if ((el = t.closest('[data-cvlock]'))) {
    const i = Number(el.dataset.cvlock);
    const list = (S.st.cvars || []).map((c, idx) => idx === i ? { ...c, locked: c.locked === false } : c);
    return take(api.cvarSave(list));
  }
  if ((el = t.closest('[data-cvdel]'))) {
    const list = (S.st.cvars || []).slice(); list.splice(Number(el.dataset.cvdel), 1);
    return take(api.cvarSave(list));
  }
  if (t.closest('[data-cvadd]')) {
    const name = ($('#cv-name').value || '').trim();
    if (!/^[A-Za-z0-9._-]+$/.test(name)) return toast('Use a valid CVar name (e.g. r.ScreenPercentage)');
    const label = ($('#cv-label').value || '').trim() || name;
    let min = Number($('#cv-min').value), max = Number($('#cv-max').value), step = Math.abs(Number($('#cv-step').value)) || 1, value = Number($('#cv-val').value);
    if (!Number.isFinite(min)) min = 0; if (!Number.isFinite(max)) max = 100; if (max < min) [min, max] = [max, min];
    if (!Number.isFinite(value)) value = min; value = clamp(value, min, max);
    const list = (S.st.cvars || []).slice();
    if (list.some(c => c.name.toLowerCase() === name.toLowerCase())) return toast('That CVar is already in the list.');
    list.push({ name, label, min, max, step, value, locked: true });
    return take(api.cvarSave(list), () => { S.cvarSent = `Added ${name}.`; });
  }
  if (t.closest('[data-apply]')) {
    const r = R(); S.sent = '';
    try { const o = await api.setRes({ x: r.x, y: r.y, mode: r.mode, save: S.save }); if (o && o.error) throw new Error(o.error);
      S.sent = o.sent ? (o.live ? 'Sent. The game changes within a second.' : 'Sent, but the game has not answered lately. It changes once the mod runs.') : '';
      if (o.saved) S.sent += (S.sent ? ' ' : '') + 'Saved for the next start.'; toast(o.sent && o.live ? 'Applied in game' : 'Done'); }
    catch (e) { fail(e); }
    return render();
  }
});
async function loadLog() { try { S.gl = await api.gameLog(); } catch (e) { S.gl = { lines: [] }; fail(e); } render(); }
document.addEventListener('change', ev => {
  const el = ev.target; if (!el) return;
  if (el.id === 'spps' || el.id === 'sfov') return take(api.setSources({ [el.id === 'spps' ? 'pps' : 'fov']: el.value }));
  if (el.dataset && el.dataset.pick !== undefined) return take(api.pick(el.dataset.pick, el.value), r => toast(!r.saved && el.value ? 'Saved. Connect the game (Connection) for it to take effect.' : r.live ? 'Sent to the running game' : el.value ? 'Saved, applies at the next login' : 'Back to the game\'s own skin at the next login'));
  if (el.dataset && el.dataset.skin !== undefined) return take(api.skin(el.dataset.skin, el.value), r => toast(!r.saved ? 'Saved. Connect the game (Connection) for it to take effect.' : r.live ? 'Sent. It changes within a second.' : 'Saved. It applies when the game runs with the mod.'));
  if (el.dataset && (el.dataset.cvrange !== undefined || el.dataset.cvnum !== undefined)) {
    const i = Number(el.dataset.cvrange !== undefined ? el.dataset.cvrange : el.dataset.cvnum);
    const list = (S.st.cvars || []).map((c, idx) => idx === i ? { ...c, value: clamp(Number(el.value) || 0, Number(c.min) || 0, Number(c.max) || 100) } : c);
    return take(api.cvarSave(list));
  }
  if (el.id === 'rmode') { R().mode = Number(el.value); return; }
  if (el.id === 'aw' || el.id === 'ah') { const v = Math.round(Number(el.value)); if (!(v >= 1 && v <= 999)) return render(); R().ratio[el.id === 'aw' ? 'w' : 'h'] = clamp(v, 1, 999); saveRatio(); Object.assign(R(), withLock(driver())); return render(); }
  if (el.id === 'rx' || el.id === 'ry') { const v = Math.round(Number(el.value)); if (!(v >= MIN && v <= MAX)) return render(); Object.assign(R(), withLock({ [el.id === 'rx' ? 'x' : 'y']: v })); return render(); }
});
document.addEventListener('input', ev => {      // typing: the other side follows while you type
  const el = ev.target;
  if (el && el.dataset && el.dataset.cvrange !== undefined) {
    const i = Number(el.dataset.cvrange), n = $(`[data-cvnum="${i}"]`); if (n) n.value = el.value;
    if (S.st && S.st.cvars && S.st.cvars[i]) S.st.cvars[i].value = Number(el.value); return;
  }
  if (el && el.dataset && el.dataset.cvnum !== undefined) {
    const i = Number(el.dataset.cvnum), rg = $(`[data-cvrange="${i}"]`); if (rg) rg.value = el.value;
    if (S.st && S.st.cvars && S.st.cvars[i]) S.st.cvars[i].value = Number(el.value); return;
  }
  if (el && el.id === 'lf') { S.q = el.value; return render(); } if (!el || !R() || !R().ratio.on || (el.id !== 'rx' && el.id !== 'ry')) return;
  const v = Math.round(Number(el.value)); if (!(v >= MIN && v <= MAX)) return; const k = el.id === 'rx' ? 'x' : 'y', o = k === 'x' ? 'y' : 'x', p = withLock({ [k]: v }); R()[k] = p[k]; R()[o] = p[o]; const other = $('#' + (o === 'x' ? 'rx' : 'ry')); if (other) other.value = p[o];
});
document.addEventListener('keydown', ev => { if (ev.key === 'Enter' && ev.target && ev.target.tagName === 'INPUT') ev.target.blur(); });
window.addEventListener('focus', () => { if (!S.busy) load(); });
setInterval(() => { if (!S.busy && document.visibilityState === 'visible' && S.st && S.st.gameFound) api.state().then(s => { if (s && !s.error && !S.busy) { const was = S.st.data && S.st.data.alive; S.st = s; if (!document.activeElement || !/^(INPUT|SELECT)$/.test(document.activeElement.tagName) || (s.data && s.data.alive) !== was) render(); } }).catch(() => {}); }, 4000);
api.onSettings(async () => { try { applyAccent((await api.getSettings()).accent); } catch {} });
try { api.onTask(e => { if (!e) return; if (e.type === 'log' && e.line) { S.log.push({ line: e.line, level: e.level || '' }); if (S.busy) render(); } }); } catch { /* no event channel */ }

(async function init() {
  try { applyAccent((await api.getSettings()).accent); } catch {}
  await load();
})();
