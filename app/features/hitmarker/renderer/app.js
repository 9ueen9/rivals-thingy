'use strict';
const showStop = on => { const b = document.getElementById('btn-stop'); if (b) b.hidden = !on; };
/* Hitmarker Tuner renderer. Patches float values inside the vanilla WBP_Reticle_FeedBackUI_V2 and WBP_Reticle_Reload .uexp files. */
const T = window.TABLES;
function applyAccent(hex) {                       // the colour chosen in Settings (also on the first start)
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)), lin = (v) => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), st = document.documentElement.style;
  st.setProperty('--accent', hex); st.setProperty('--accent-rgb', `${r},${g},${b}`); st.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const $ = (s, r = document) => r.querySelector(s);
const BASE = 'Marvel/Content/Marvel/UI/Blueprints/Reticle_V3/';
const ASSET = { hit: 'WBP_Reticle_FeedBackUI_V2', rel: 'WBP_Reticle_Reload' };
const NAME_RE = { hit: /^WBP_Reticle_FeedBackUI_V2\.(uasset|uexp)$/i, rel: /^WBP_Reticle_Reload\.(uasset|uexp)$/i, tbar: /^img_reticle_reload_bar\.(uasset|uexp)$/i, tbg: /^img_reticle_reload_progressbg\.(uasset|uexp)$/i };
const TEXBASE = 'Marvel/Content/Marvel/UI/Textures/Reticle/';
const TEXNAME = { tbar: 'img_reticle_reload_bar', tbg: 'img_reticle_reload_progressbg' };
const TEX = { uexp: 11810, uasset: { tbar: 781, tbg: 802 }, dim: 107, off: 118 };
const ANGPOS_EXP = [-26, 12, 2, 12];
const ICONPOS_EXP = [40, 100];

/* ---------- definitions ---------- */
const HIT_CTRL = [
  { k: 'opacity', label: 'Opacity', hint: 'How visible the hitmarker is', min: 0, max: 100 },
  { k: 'size', label: 'Overall size', hint: 'Scales arms, gap and thickness together', min: 10, max: 200 },
  { k: 'length', label: 'Arm length', hint: 'Shortens or lengthens the arms; gap and thickness stay the same', min: 5, max: 200 },
  { k: 'width', label: 'Line width', hint: 'Thickness of the arms', min: 0, max: 200 },
  { k: 'gap', label: 'Center gap', hint: 'Space between the crosshair and the arms', min: 0, max: 300 },
];
const REL_CTRL = [
  { k: 'opacity', label: 'Opacity', hint: 'How visible the whole reload indicator is', min: 0, max: 100 },
  { k: 'ring', label: 'Ring size', hint: 'The reload ring and its angle markers. This is also its distance from the center', min: 10, max: 200 },
  { k: 'icon', label: 'Icon size', hint: 'The reload icon', min: 10, max: 200 },
  { k: 'thick', label: 'Ring thickness', hint: 'Line thickness of the ring. Grows toward the center. Needs the ring texture files', min: 30, max: 200 },
  { k: 'dist', label: 'Icon distance', hint: 'How far the reload icon sits from the crosshair center', min: 0, max: 200 },
];
const ADV_ROWS = [
  ['Opacity', 'render opacity'], ['Size', 'overall size: gap, thickness and length together'], ['Radius', 'center gap'], ['Width', 'line thickness'], ['Smooth', 'edge softness'],
];
const REL_TRACKS = [...Array(7)].map((_, i) => `Fade-in ${i + 1}`).concat([...Array(3)].map((_, i) => `Fade-out ${i + 1}`), ['Progress 1']);

/* ---------- state ---------- */
const defAdvRow = () => Object.fromEntries(ADV_ROWS.map(([k]) => [k, 100]));
const defAdvHit = () => [0, 1, 2].map(defAdvRow);
const cleanRow = (x) => Object.fromEntries(ADV_ROWS.map(([k]) => [k, typeof (x && x[k]) === 'number' ? x[k] : 100]));   // old saves held Length_VX / TurningPoint, which are gone
const DEF = () => ({
  hit: { opacity: 100, size: 100, length: 100, width: 100, gap: 100 },
  rel: { opacity: 100, ring: 100, icon: 100, dist: 100, thick: 100 },
  advHit: defAdvHit(), advRel: REL_TRACKS.map(() => 100),
  advOn: [true, true, true], advSaved: [null, null, null], last: null,
  names: { hit: 'zHitmarker_9999999_P', rel: 'zReloadIndicator_9999999_P' }, tab: 'hit',
});
function loadState() {
  const s = DEF();
  try {
    const p = JSON.parse(localStorage.getItem('hm-desktop-v1') || 'null'); if (!p) return s;
    for (const g of ['hit', 'rel']) for (const k of Object.keys(s[g])) if (typeof p[g]?.[k] === 'number') s[g][k] = p[g][k];
    s.advHit.forEach((set, i) => Object.keys(set).forEach((k) => { if (typeof p.advHit?.[i]?.[k] === 'number') set[k] = p.advHit[i][k]; }));
    s.advRel.forEach((_, i) => { if (typeof p.advRel?.[i] === 'number') s.advRel[i] = p.advRel[i]; });
    if (Array.isArray(p.advOn)) s.advOn = [0, 1, 2].map((i) => p.advOn[i] !== false);
    if (Array.isArray(p.advSaved)) s.advSaved = [0, 1, 2].map((i) => (p.advSaved[i] && typeof p.advSaved[i] === 'object') ? p.advSaved[i] : null);
    if (p.last && typeof p.last === 'object' && p.last.hit && p.last.rel) s.last = p.last;
    if (p.names && typeof p.names === 'object') for (const k of ['hit', 'rel']) { if (typeof p.names[k] === 'string' && p.names[k]) s.names[k] = p.names[k]; }
    else if (typeof p.name === 'string' && p.name && p.name !== 'Hitmarker Custom') s.names.hit = p.name;
    if (p.tab === 'rel') s.tab = 'rel';
  } catch (e) { /* fall back to defaults */ }
  return s;
}
const S = loadState();
const persist = () => { try { localStorage.setItem('hm-desktop-v1', JSON.stringify(S)); } catch (e) { /* ignore */ } paintInstall(); };
/* each marker is its own mod with its own name: the one you are on is what gets built, as long as its files are ready */
const included = (k) => F[k].ok && S.tab === k;
const MARKER = { hit: 'Hitmarker', rel: 'Reload indicator' };
function paintInstall() {
  const ins = $('#install'); if (!ins) return;
  ins.disabled = busy || !F[S.tab].ok; ins.textContent = 'Install ' + MARKER[S.tab].toLowerCase();
  const w = $('#willinstall'); if (w) w.textContent = F[S.tab].ok ? '' : MARKER[S.tab] + ' files are not ready (see Status).';
}
const mkF = () => ({ uasset: null, uexp: null, err: null, ok: false });
const F = { hit: mkF(), rel: mkF(), tbar: mkF(), tbg: mkF() };

/* ---------- binary helpers ---------- */
const TEXLIB = window.TEX;
const view = (u8) => new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
const near = (a, b) => Math.abs(a - b) < 1e-3;
function scaleF32(dv, off, m) { dv.setFloat32(off, dv.getFloat32(off, true) * m, true); }

/* ---------- validation ---------- */
const isUasset = (a) => a.length > 64 && a[0] === 0xC1 && a[1] === 0x83 && a[2] === 0x2A && a[3] === 0x9E;
const MODDED = ' It may already be modded; load the original file.';
function checkHit(a, e) {
  const t = T.hit;
  if (e.length !== t.uexpSize) return `The .uexp is ${e.length} bytes, expected ${t.uexpSize}. Use the unmodified vanilla file from the same game version.`;
  if (!isUasset(a)) return 'The .uasset is not an Unreal package. Use the file from the game.';   // its size changes with game updates (names are added); only the .uexp values are patched
  const dv = view(e);
  for (const [o, v] of t.opacity) if (!near(dv.getFloat32(o, true), v)) return 'The opacity values are not the vanilla ones.' + MODDED;
  for (const o of t.slots) if (!near(dv.getFloat32(o, true), 460) || !near(dv.getFloat32(o + 4, true), 460)) return 'The image sizes are not the vanilla ones.' + MODDED;
  for (const [c, , vals] of t.channels) for (let i = 0; i < vals.length; i++) if (!near(dv.getFloat32(c + 8 + 28 * i, true), vals[i])) return 'The shape values are not the vanilla ones.' + MODDED;
  return null;
}
function checkRel(a, e) {
  const t = T.rel;
  if (e.length !== t.uexpSize) return `The .uexp is ${e.length} bytes, expected ${t.uexpSize}. Use the unmodified vanilla file from the same game version.`;
  if (!isUasset(a)) return 'The .uasset is not an Unreal package. Use the file from the game.';   // its size changes with game updates (names are added); only the .uexp values are patched
  const dv = view(e);
  for (const [c, vals] of t.opacity) for (let i = 0; i < vals.length; i++) if (!near(dv.getFloat32(c + 8 + 28 * i, true), vals[i])) return 'The fade values are not the vanilla ones.' + MODDED;
  const pairs = [[t.ring, 84], [t.angle, 24], [t.icon, 30]];
  for (const [list, v] of pairs) for (const o of list) if (!near(dv.getFloat32(o, true), v) || !near(dv.getFloat32(o + 4, true), v)) return 'The image sizes are not the vanilla ones.' + MODDED;
  t.angpos.forEach((o, i) => { if (!near(dv.getFloat32(o, true), ANGPOS_EXP[i])) throw new Error('layout'); });
  t.iconpos.forEach((o, i) => { if (!near(dv.getFloat32(o, true), ICONPOS_EXP[i])) throw new Error('layout'); });
  return null;
}
function checkTex(kind, a, e) {
  if (e.length !== TEX.uexp) return `The .uexp is ${e.length} bytes, expected ${TEX.uexp}. Use the unmodified vanilla texture.`;
  if (a.length !== TEX.uasset[kind]) return `The .uasset is ${a.length} bytes, expected ${TEX.uasset[kind]}. Use the unmodified vanilla texture.`;
  const dv = view(e);
  if (String.fromCharCode(...e.subarray(99, 105)) !== 'PF_BC7') return 'The texture is not BC7.';
  if (dv.getUint32(83, true) !== TEX.dim || dv.getUint32(87, true) !== TEX.dim) return 'The texture size is not 107x107.';
  const img = TEXLIB.decode(e, TEX.off, TEX.dim, TEX.dim); let mx = 0;
  for (let i = 3; i < img.length; i += 4) if (img[i] > mx) mx = img[i];
  if (mx < 100) return 'This texture is empty (the removed version). Load the vanilla one.';
  return null;
}
function validate(kind) {
  const f = F[kind]; f.ok = false; f.err = null;
  if (!f.uasset || !f.uexp) return;
  try { f.err = kind === 'tbar' || kind === 'tbg' ? checkTex(kind, f.uasset, f.uexp) : (kind === 'hit' ? checkHit : checkRel)(f.uasset, f.uexp); }
  catch (e) { f.err = 'The layout values are not the vanilla ones.' + MODDED; }
  f.ok = !f.err;
}

/* ---------- patching ---------- */
function patchHit(e, s, adv) {
  const out = new Uint8Array(e), dv = view(out);
  const L = s.length / 100, Sz = s.size / 100;
  const base = { Radius: (s.gap / 100) / L, Width: (s.width / 100) / L, Length_VX: 1, TurningPoint: 1, Smooth: 1 }, GEOM = ['Radius', 'Width', 'Length_VX', 'TurningPoint'];
  for (const [o, , g] of T.hit.opacity) dv.setFloat32(o, dv.getFloat32(o, true) * (s.opacity / 100) * (adv[g].Opacity / 100), true);
  for (const [c, name, vals, g] of T.hit.channels) {
    const m = base[name] * (name in adv[g] ? adv[g][name] / 100 : 1) * (GEOM.includes(name) ? adv[g].Size / 100 : 1);   // the set's Overall size scales the gap, thickness and both length channels together
    vals.forEach((_, i) => { const k = c + 8 + 28 * i; for (const f of [0, 4, 8]) scaleF32(dv, k + f, m); });
  }
  for (const o of T.hit.slots) for (const j of [0, 4]) scaleF32(dv, o + j, Sz * L);
  return out;
}
function patchRel(e, s, adv) {
  const out = new Uint8Array(e), dv = view(out), t = T.rel;
  const op = s.opacity / 100, R = s.ring / 100, I = s.icon / 100, D = s.dist / 100;
  t.opacity.forEach(([c, vals], ti) => {
    const m = op * (adv[ti] / 100);
    vals.forEach((_, i) => { const k = c + 8 + 28 * i; for (const f of [0, 4, 8]) scaleF32(dv, k + f, m); });
  });
  for (const o of t.ring.concat(t.angle)) for (const j of [0, 4]) scaleF32(dv, o + j, R);
  for (const o of t.angpos) scaleF32(dv, o, R);
  for (const o of t.icon) for (const j of [0, 4]) scaleF32(dv, o + j, I);
  for (const o of t.iconpos) scaleF32(dv, o, D);
  return out;
}

function patchTex(e, k) {
  const out = new Uint8Array(e), n = TEX.dim;
  const img = TEXLIB.decode(e, TEX.off, n, n), rm = TEXLIB.remap(img, n, n, k, 53, 53, 49.5), blk = TEXLIB.encode(rm, n, n);
  out.set(blk, TEX.off);
  return out;
}

/* ---------- controls ---------- */
function buildControls(root, defs, group) {
  defs.forEach((d) => {
    const el = document.createElement('div'); el.className = 'ctrl';
    el.innerHTML = `<div class="ctrl-top"><label for="r-${group}-${d.k}">${d.label}<small>${d.hint}</small></label>
      <span class="num"><input type="number" id="n-${group}-${d.k}" min="${d.min}" max="${d.max}" step="1" aria-label="${d.label} percent"><span>%</span></span></div>
      <input type="range" id="r-${group}-${d.k}" min="${d.min}" max="${d.max}" step="1">`;
    root.appendChild(el);
    const r = $(`#r-${group}-${d.k}`), n = $(`#n-${group}-${d.k}`);
    r.addEventListener('input', () => { S[group][d.k] = +r.value; sync(); });
    n.addEventListener('input', () => { if (n.value !== '') { S[group][d.k] = Math.min(d.max, Math.max(d.min, +n.value)); sync(`${group}.${d.k}`); } });
  });
}
const fmtLast = () => S.last ? new Date(S.last.at).toLocaleString() : '';
function snapshot(k) {                                            // the two mods are installed separately, so each keeps its own last build
  const d = DEF(), L = S.last || { hit: d.hit, rel: d.rel, advHit: d.advHit, advOn: d.advOn, advRel: d.advRel };
  return k === 'hit' ? { ...L, at: Date.now(), hit: { ...S.hit }, advHit: S.advHit.map((x) => ({ ...x })), advOn: [...S.advOn] } : { ...L, at: Date.now(), rel: { ...S.rel }, advRel: [...S.advRel] };
}
function loadLast(group) {                                       // puts the settings of the last successful install back so they can be adjusted
  const L = S.last; if (!L) return;
  Object.assign(S[group], L[group]);
  if (group === 'hit') { S.advHit = L.advHit.map(cleanRow); S.advOn = [...L.advOn]; S.advSaved = [null, null, null]; syncAdvHit(); } else { S.advRel = [...L.advRel]; S.advRel.forEach((v, i) => { $(`#ar-${i}`).value = v; }); }
  sync();
}
function buildPresets(root, group) {
  const b = document.createElement('button'); b.type = 'button'; b.className = 'lastbtn'; b.id = 'last-' + group;
  b.addEventListener('click', () => loadLast(group));
  const r = document.createElement('button'); r.type = 'button'; r.textContent = 'Reset to vanilla'; r.title = 'Back to the original values';
  r.addEventListener('click', () => { Object.assign(S[group], DEF()[group]); if (group === 'hit') { S.advHit = defAdvHit(); S.advOn = [true, true, true]; S.advSaved = [null, null, null]; syncAdvHit(); } else { S.advRel = REL_TRACKS.map(() => 100); S.advRel.forEach((v, i) => { $(`#ar-${i}`).value = v; }); } sync(); });
  root.append(b, r);
}
function paintLast() {
  for (const g of ['hit', 'rel']) { const b = $('#last-' + g); if (!b) continue; b.disabled = !S.last; b.textContent = S.last ? 'Load last build' : 'No build yet'; b.title = S.last ? 'Settings of your last install, from ' + fmtLast() : 'Appears after the first install'; }
}
const SET_NAMES = ['Shield / breakable', 'Headshot', 'Bodyshot'];
function syncAdvHit() {
  [0, 1, 2].forEach((g) => {
    $(`#set-on-${g}`).classList.toggle('on', S.advOn[g]);
    ADV_ROWS.forEach(([k]) => { const e = $(`#ah-${g}-${k}`); e.value = S.advHit[g][k]; e.disabled = !S.advOn[g]; });
    document.querySelectorAll(`[data-setcol="${g}"]`).forEach((c) => c.classList.toggle('setoff', !S.advOn[g]));
  });
  persist();
}
function toggleSet(g) {
  if (S.advOn[g]) { S.advSaved[g] = { ...S.advHit[g] }; ADV_ROWS.forEach(([k]) => { S.advHit[g][k] = 0; }); S.advOn[g] = false; }
  else { ADV_ROWS.forEach(([k]) => { S.advHit[g][k] = S.advSaved[g] && typeof S.advSaved[g][k] === 'number' ? S.advSaved[g][k] : 100; }); S.advSaved[g] = null; S.advOn[g] = true; }
  syncAdvHit();
}
function buildAdvHit() {
  const tb = $('#adv-hit');
  tb.innerHTML = `<tr><th>Parameter</th>${[0, 1, 2].map((g) => `<th data-setcol="${g}"><div class="sethead"><span><b>Set ${g + 1}</b><small>${SET_NAMES[g]}</small></span><button type="button" class="utog on" id="set-on-${g}" title="Turn ${SET_NAMES[g]} off (all its values become 0%)" aria-label="Set ${g + 1}, ${SET_NAMES[g]}"></button></div></th>`).join('')}</tr>` +
    ADV_ROWS.map(([k, h]) => `<tr><td>${k}<small>${h}</small></td>${[0, 1, 2].map((g) => `<td data-setcol="${g}"><input type="number" min="0" max="1000" step="1" id="ah-${g}-${k}" aria-label="${k}, ${SET_NAMES[g]}, percent"></td>`).join('')}</tr>`).join('');
  [0, 1, 2].forEach((g) => $(`#set-on-${g}`).addEventListener('click', () => toggleSet(g)));
  [0, 1, 2].forEach((g) => ADV_ROWS.forEach(([k]) => {
    const e = $(`#ah-${g}-${k}`); e.value = S.advHit[g][k];
    e.addEventListener('input', () => { if (e.value !== '') { S.advHit[g][k] = Math.max(0, Math.min(1000, +e.value)); persist(); } });
  }));
  $('#adv-hit-reset').addEventListener('click', () => { S.advHit = defAdvHit(); S.advOn = [true, true, true]; S.advSaved = [null, null, null]; syncAdvHit(); });
  syncAdvHit();
}
function buildAdvRel() {
  const tb = $('#adv-rel');
  tb.innerHTML = '<tr><th>Track</th><th>Multiplier</th></tr>' + REL_TRACKS.map((n, i) => `<tr><td>${n}</td><td><input type="number" min="0" max="1000" step="1" id="ar-${i}" aria-label="${n}, percent"></td></tr>`).join('');
  REL_TRACKS.forEach((_, i) => {
    const e = $(`#ar-${i}`); e.value = S.advRel[i];
    e.addEventListener('input', () => { if (e.value !== '') { S.advRel[i] = Math.max(0, Math.min(1000, +e.value)); persist(); } });
  });
  $('#adv-rel-reset').addEventListener('click', () => { S.advRel = REL_TRACKS.map(() => 100); S.advRel.forEach((v, i) => { $(`#ar-${i}`).value = v; }); persist(); });
}
const texOk = () => F.tbar.ok && F.tbg.ok;
function sync(skip) {
  for (const [group, defs] of [['hit', HIT_CTRL], ['rel', REL_CTRL]]) defs.forEach((d) => {
    const v = S[group][d.k], r = $(`#r-${group}-${d.k}`), n = $(`#n-${group}-${d.k}`);
    r.value = v; r.style.setProperty('--pct', `${((v - d.min) / (d.max - d.min)) * 100}%`);
    if (skip !== `${group}.${d.k}`) n.value = v;
    if (d.k === 'thick' && group === 'rel') { r.disabled = n.disabled = !texOk(); r.closest('.ctrl').classList.toggle('off', !texOk()); }
  });
  persist(); draw();
}

/* ---------- preview ---------- */
const svgNS = (html) => { $('#stage').innerHTML = html; };
const gridDefs = '<defs><pattern id="g" width="25" height="25" patternUnits="userSpaceOnUse"><path d="M25 0H0V25" fill="none" stroke="#151b25" stroke-width="1"/></pattern></defs><rect width="300" height="300" fill="url(#g)"/>';
function drawHit() {
  const s = S.hit, k = 1.5, o = s.opacity / 100, Z = s.size / 100;
  const g = Math.max(0, (14 + (s.gap - 100) * 0.18) * Z) * k, L = 26 * (s.length / 100) * Z * k, W = Math.max(0.6, 4 * (s.width / 100) * Z * k), r = Math.SQRT1_2;
  let h = gridDefs + '<circle cx="150" cy="150" r="2" fill="#e7ebf1" opacity=".8"/>';
  h += `<g opacity="${o}" stroke="#ffffff" stroke-width="${W.toFixed(2)}" stroke-linecap="butt">`;
  [[1, 1], [1, -1], [-1, 1], [-1, -1]].forEach(([sx, sy]) => {
    h += `<line x1="${(150 + sx * r * g).toFixed(1)}" y1="${(150 + sy * r * g).toFixed(1)}" x2="${(150 + sx * r * (g + L)).toFixed(1)}" y2="${(150 + sy * r * (g + L)).toFixed(1)}"/>`;
  });
  svgNS(h + '</g>');
  $('#readout').innerHTML = HIT_CTRL.map((d) => `<dt>${d.label}</dt><dd>${S.hit[d.k]}%</dd>`).join('');
}
function drawRel() {
  const s = S.rel, k = 1.0, o = s.opacity / 100, R = 42 * (s.ring / 100) * k, I = 30 * (s.icon / 100) * k, D = s.dist / 100;
  const cx = 150, cy = 150, ix = cx + 40 * D * k, iy = cy + 100 * D * k, a1 = -Math.PI / 2, a2 = a1 + Math.PI * 2 * 0.68;
  const pt = (a) => `${(cx + R * Math.cos(a)).toFixed(1)} ${(cy + R * Math.sin(a)).toFixed(1)}`;
  let h = gridDefs + `<circle cx="${cx}" cy="${cy}" r="2" fill="#e7ebf1" opacity=".8"/>`;
  h += `<g opacity="${o}"><circle cx="${cx}" cy="${cy}" r="${R.toFixed(1)}" fill="none" stroke="#2c3646" stroke-width="${Math.max(1, 3 * s.thick / 100 * 1.2).toFixed(1)}"/>`;
  h += `<path d="M ${pt(a1)} A ${R.toFixed(1)} ${R.toFixed(1)} 0 1 1 ${pt(a2)}" fill="none" stroke="#ff5a43" stroke-width="${Math.max(1, 3 * s.thick / 100 * 1.2).toFixed(1)}" stroke-linecap="round"/>`;
  h += `<circle cx="${(cx + R * Math.cos(a2)).toFixed(1)}" cy="${(cy + R * Math.sin(a2)).toFixed(1)}" r="${Math.max(1.5, 4 * (s.ring / 100)).toFixed(1)}" fill="#ffffff"/>`;
  h += `<rect x="${(ix - I / 2).toFixed(1)}" y="${(iy - I / 2).toFixed(1)}" width="${I.toFixed(1)}" height="${I.toFixed(1)}" rx="${(I * 0.2).toFixed(1)}" fill="#1b2230" stroke="#ffffff" stroke-width="1.6"/>`;
  const q = I * 0.28, ar = `M ${ix + q} ${iy - q * 0.2} A ${q} ${q} 0 1 1 ${ix + q * 0.2} ${iy - q}`;
  h += `<path d="${ar}" fill="none" stroke="#ffffff" stroke-width="${Math.max(0.8, I * 0.07).toFixed(1)}" stroke-linecap="round"/></g>`;
  svgNS(h);
  $('#readout').innerHTML = REL_CTRL.map((d) => `<dt>${d.label}</dt><dd>${S.rel[d.k]}%</dd>`).join('');
}
function draw() { (S.tab === 'rel' ? drawRel : drawHit)(); }

/* ---------- tabs ---------- */
function setTab(t) {
  S.tab = t; $('#modname').value = S.names[t]; showName(); persist();
  $('#panel-hit').hidden = t !== 'hit'; $('#panel-rel').hidden = t !== 'rel';
  $('#nav-hit').setAttribute('aria-pressed', String(t === 'hit')); $('#nav-rel').setAttribute('aria-pressed', String(t === 'rel'));
  draw();
}

/* ---------- files ---------- */
function log(line, cls) {
  const box = $('#log'), d = document.createElement('div'); d.className = 'll' + (cls ? ' ' + cls : '');
  d.innerHTML = '<span class="n">›</span><span></span>'; d.lastChild.textContent = line; box.appendChild(d);
  while (box.children.length > 400) box.removeChild(box.firstChild); box.scrollTop = box.scrollHeight;
}
function status(text, cls) {
  const e = $('#status'); e.textContent = text || ''; e.className = 'status' + (cls ? ' ' + cls : '');
  if (text) log(text, cls === 'bad' ? 'err' : cls === 'ok' ? 'ok' : '');
}
const fmtAt = (t) => { try { return new Date(t).toLocaleString(); } catch (e) { return ''; } };
function crumb() {
  const n = ['hit', 'rel'].filter((k) => F[k].ok).length;
  $('#crumb-new').textContent = busy ? 'Reading the game…' : n === 2 ? (S.tab === 'rel' ? 'Reload indicator' : 'Hitmarker') + ' · both widgets ready' : n === 1 ? 'One widget ready' : 'Files not ready';
}
function renderFiles() {
  for (const k of ['hit', 'rel']) {
    const f = F[k];
    $('#card-' + k).className = 'fcard' + (f.ok ? ' ok' : f.err ? ' bad' : '');
    $('#badge-' + k).textContent = f.ok ? 'ready' : 'not ready';
    $('#note-' + k).textContent = f.err || (f.ok ? '' : (f.uasset || f.uexp) ? 'One of the two files is missing.' : 'Not found yet. Press Scan or select the files manually.');
  }
  const tx = ['tbar', 'tbg'], terr = tx.map((k) => F[k].err).find(Boolean), tany = tx.some((k) => F[k].uasset || F[k].uexp);
  $('#card-tex').className = 'fcard' + (texOk() ? ' ok' : terr ? ' bad' : '');
  $('#badge-tex').textContent = texOk() ? 'ready' : 'not ready';
  $('#note-tex').textContent = terr || (texOk() ? '' : tany ? 'One of the four files is missing.' : 'Optional. Only needed for Ring thickness.');
  const tn = $('#thick-note'); if (tn) tn.textContent = texOk() ? 'Thickness edits the ring textures, so the export also includes those two texture files when thickness is not 100%.' : 'Thickness is optional. To enable it, the ring texture files must be ready (see Status).';
  sync();
  crumb();
}
function loadFiles(list, fromScan) {
  let ignored = 0;
  for (const { name, data } of list) {
    let hit = false;
    for (const k of ['hit', 'rel', 'tbar', 'tbg']) { const m = NAME_RE[k].exec(name); if (m) { F[k][m[1].toLowerCase()] = data; hit = true; } }
    if (!hit) ignored++;
  }
  ['hit', 'rel', 'tbar', 'tbg'].forEach(validate); renderFiles();
  const ready = ['hit', 'rel'].filter((k) => F[k].ok).length;
  if (ready) status(`${ready} of 2 widgets ready` + (fromScan && texOk() ? ' (ring textures found too).' : fromScan ? '.' : '.') + (ignored ? ` ${ignored} other file${ignored > 1 ? 's' : ''} ignored.` : ''), 'ok');
  else if (ignored && !list.length === false) status(ignored + ' file' + (ignored > 1 ? 's were' : ' was') + ' not recognized. Look for WBP_Reticle_FeedBackUI_V2, WBP_Reticle_Reload and the img_reticle_reload_bar / progressbg textures.', 'bad');
  else status('');
}
async function dropFiles(fileList) {
  const out = [];
  for (const f of fileList) out.push({ name: f.name, data: new Uint8Array(await f.arrayBuffer()) });
  loadFiles(out);
}

/* ---------- export ---------- */
function modName() {                                                // like the other tools: no spaces, ends with _<number>_P so the game loads it
  let n = $('#modname').value.replace(/[^A-Za-z0-9_.\-!]/g, '').replace(/^\.+|\.+$/g, '').slice(0, 70);
  if (!n) n = S.tab === 'rel' ? 'zReloadIndicator' : 'zHitmarker';
  return /_\d+_P$/.test(n) ? n : n + '_9999999_P';
}
function showName() { const n = modName(); $('#namepreview').textContent = `Installs as ${n}  >  ~mods`; S.names[S.tab] = $('#modname').value; persist(); }
function collect() {
  const files = [];
  if (included('hit')) { files.push({ path: BASE + ASSET.hit + '.uasset', data: F.hit.uasset }, { path: BASE + ASSET.hit + '.uexp', data: patchHit(F.hit.uexp, S.hit, S.advHit) }); }
  if (included('rel')) { files.push({ path: BASE + ASSET.rel + '.uasset', data: F.rel.uasset }, { path: BASE + ASSET.rel + '.uexp', data: patchRel(F.rel.uexp, S.rel, S.advRel) }); }
  if (included('rel') && texOk() && S.rel.thick !== 100) {
    for (const k of ['tbar', 'tbg']) files.push({ path: TEXBASE + TEXNAME[k] + '.uasset', data: F[k].uasset }, { path: TEXBASE + TEXNAME[k] + '.uexp', data: patchTex(F[k].uexp, S.rel.thick / 100) });
  }
  return files;
}

let busy = false, hmLoaded = false, scanning = false;
function setProgress(p) { const e = $('#progress'); e.hidden = !p; if (p) { $('#bar-fill').style.width = (p.total ? 100 * p.done / p.total : 0) + '%'; $('#progress-label').textContent = p.total ? p.done + '/' + p.total : ''; } }
/** Reads the widgets from the game's UI / HQ containers. The first run extracts and caches them; after that they come straight from the cache. */
async function scanGame(force) {
  if (busy) return;
  busy = true; scanning = true; $('#btn-refresh').classList.add('spin'); $('#open').disabled = true; paintInstall(); crumb();
  log(force ? 'Rescanning the game (UI / HQ containers)…' : 'Looking for the vanilla reticle files…');
  try {
    const r = await window.api.scan(force);
    if (r && r.cancelled) { log('Scan stopped', 'dim'); }
    else if (r && r.error) { status(r.error, 'bad'); $('#srcline').textContent = ''; }
    else {
      loadFiles(r.files, true); hmLoaded = true;
      const from = r.containers && r.containers.length ? ' from ' + r.containers.join(', ') : '';
      $('#srcline').textContent = (r.cached ? 'Loaded from the saved scan' : 'Read from the game') + (r.at ? ' (' + fmtAt(r.at) + ')' : '') + from + '. It is rescanned automatically after a game update.';
      log(r.cached ? 'Loaded the saved scan, no need to read the game again.' : 'Scan finished and saved for next time.', 'ok');
      if (r.note) log(r.note, 'warn');
    }
  } catch (e) { status('Could not read the game: ' + (e && e.message || e), 'bad'); }
  setProgress(null); busy = false; scanning = false; $('#btn-refresh').classList.remove('spin'); $('#open').disabled = false; renderFiles();
}
async function installMod() {
  const files = collect(), k = S.tab; if (!files.length) return;
  busy = true; showStop(true); paintInstall(); status('Packing and installing (obfuscated)...');
  try {
    const r = await window.api.install(modName(), files.map((f) => ({ path: f.path, data: f.data })));
    if (r && r.error) status(r.error, 'bad');
    else if (r.ok && r.installed) { S.last = snapshot(k); persist(); paintLast(); status('Installed ' + r.name + ' in the game\'s ~mods folder.', 'ok'); }
    else { const bad = (r.lines || []).filter((l) => l.level === 'err').map((l) => l.line); status('Not installed. ' + (bad.slice(-2).join(' ') || 'See the details in rivals-cli.'), 'bad'); }
  } catch (e) { status('Could not install: ' + (e && e.message || e), 'bad'); }
  busy = false; showStop(false); renderFiles();
}

/* ---------- wiring ---------- */
buildControls($('#controls-hit'), HIT_CTRL, 'hit'); buildControls($('#controls-rel'), REL_CTRL, 'rel');
buildPresets($('#presets-hit'), 'hit'); buildPresets($('#presets-rel'), 'rel');
buildAdvHit(); buildAdvRel();
$('#modname').value = S.names[S.tab]; showName(); $('#modname').addEventListener('input', showName);
$('#nav-hit').addEventListener('click', () => setTab('hit')); $('#nav-rel').addEventListener('click', () => setTab('rel'));
$('#open').addEventListener('click', async () => { try { loadFiles(await window.api.openFiles()); } catch (e) { status('Could not open files: ' + (e && e.message || e), 'bad'); } });
$('#install').addEventListener('click', installMod);
async function refresh() {
  const r = await window.api.refresh();
  if (r && r.state === 'build') return status('A build is running - Scan only stops scans', 'bad');
  if (r && r.state === 'other') return status((r.by || 'Another task') + ' is busy', 'bad');
  for (let i = 0; i < 120 && scanning; i++) await new Promise((res) => setTimeout(res, 50));
  if (busy) return;
  return scanGame(hmLoaded);          // first press loads the saved scan, later presses read the game again
}
$('#btn-refresh').addEventListener('click', refresh);
window.addEventListener('keydown', (e) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r') { e.preventDefault(); refresh(); } });
$('#btn-mods').addEventListener('click', () => { try { window.api.openMods(); } catch (e) { /* ignore */ } });
$('#btn-copy').addEventListener('click', () => { try { navigator.clipboard.writeText($('#log').innerText); } catch (e) { /* ignore */ } });
try { window.api.onTask((e) => { if (!e) return; if (e.type === 'progress') setProgress({ done: e.done, total: e.total }); else if (e.type === 'log' && e.line) log(e.line, e.level === 'err' ? 'err' : e.level === 'dim' ? 'dim' : ''); }); } catch (e) { /* no event channel */ }
try { window.api.getSettings().then((s) => { if (s) { document.documentElement.style.setProperty('--log-h', (s.logHeight || 188) + 'px'); applyAccent(s.accent); } }); } catch (e) { /* ignore */ }
(function splitter() {
  const sp = $('#splitter'), root = document.documentElement; let y0 = 0, h0 = 0;
  const move = (e) => { root.style.setProperty('--log-h', Math.max(70, Math.min(window.innerHeight - 220, h0 + (y0 - e.clientY))) + 'px'); };
  const up = () => { document.body.classList.remove('resizing'); window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
  sp.addEventListener('mousedown', (e) => { y0 = e.clientY; h0 = $('#bottom').offsetHeight; document.body.classList.add('resizing'); window.addEventListener('mousemove', move); window.addEventListener('mouseup', up); e.preventDefault(); });
  sp.addEventListener('dblclick', () => root.style.setProperty('--log-h', '188px'));
})();
window.addEventListener('dragover', (e) => e.preventDefault());
window.addEventListener('drop', (e) => { e.preventDefault(); if (e.dataTransfer && e.dataTransfer.files.length) dropFiles(e.dataTransfer.files); });
renderFiles(); sync(); setTab(S.tab); paintLast();
try { window.api.getSettings().then((s) => { const on = !!(s && s.hmAuto); if (on) scanGame(false); else log('Press Scan to read the vanilla reticle files (Settings > Hitmarker > Run automatically on start is off).', 'dim'); }); } catch (e) { /* ignore */ }
try { window.api.onSettings(() => { window.api.getSettings().then((s) => { if (s) applyAccent(s.accent); }); }); } catch (e) { /* ignore */ }
window.__t = { S, F, T, patchHit, patchRel, patchTex, loadFiles, collect, sync };
document.getElementById('btn-stop').addEventListener('click', () => { try { window.api.cancel(); status('Cancelling...'); } catch (e) { /* ignore */ } });

try { window.api.onTask(e => { if (e && e.type === 'build-state') showStop(e.on); }); } catch (e) { /* no event channel */ }
(function rightSplitter() {
  const sp = $('#rsplit'), root = document.documentElement, KEY = 'hm-right-w';
  const set = (w) => root.style.setProperty('--right-w', Math.max(280, Math.min(760, w)) + 'px');
  try { const w = +localStorage.getItem(KEY); if (w) set(w); } catch (e) { /* ignore */ }
  let x0 = 0, w0 = 0;
  const move = (e) => set(w0 + (x0 - e.clientX));
  const up = () => { document.body.classList.remove('resizing-x'); window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); try { localStorage.setItem(KEY, String(parseInt(getComputedStyle($('#right')).width, 10))); } catch (e) { /* ignore */ } };
  sp.addEventListener('mousedown', (e) => { x0 = e.clientX; w0 = $('#right').offsetWidth; document.body.classList.add('resizing-x'); window.addEventListener('mousemove', move); window.addEventListener('mouseup', up); e.preventDefault(); });
  sp.addEventListener('dblclick', () => { root.style.removeProperty('--right-w'); try { localStorage.removeItem(KEY); } catch (e) { /* ignore */ } });
})();
