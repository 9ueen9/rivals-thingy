'use strict';
/* No Shake > Edit installed mod. Edits are sent to rivals-cli, which changes the installed mod in place; a full build replaces them. */
const FLAG_LABEL = { EnableInterpSpringArmLength: 'Arm length', EnableInterpSpringArmSocketOffset: 'Arm offset', EnableCameraLag: 'Lag', EnableFOVInterp: 'FOV', EnableCameraCurves: 'Curves' };
const ED = { curves: new Map(), mod: '', items: [], sel: new Map(), open: new Set(), sfx: null, swapHeroes: [], loaded: false, busy: false };
const kindName = k => ({ shake: 'Shake', interp: 'CameraInterp', montage: 'Camera offset', tweak: 'Ability' }[k] || 'File');

function setTab(tab) {
  const edit = tab === 'edit'; document.body.classList.toggle('edit-mode', edit); $('#edit').hidden = !edit;
  document.querySelectorAll('#tabs button').forEach(b => b.classList.toggle('on', b.dataset.tab === tab));
  if (edit && !ED.mods) loadMods();
}
document.querySelectorAll('#tabs button').forEach(b => b.addEventListener('click', () => setTab(b.dataset.tab)));

async function loadMods() {
  try {
    const r = await ok(api.editMods()); ED.mods = r.mods; const sel = $('#ed-mod');
    const names = r.mods.map(m => m.name); const pick = names.includes(r.built) ? r.built : names.includes(r.current) ? r.current : (names.find(n => /shake/i.test(n)) || names[0] || '');
    sel.innerHTML = r.mods.map(m => `<option value="${esc(m.name)}"${m.name === pick ? ' selected' : ''}>${esc(m.name)}${m.enabled ? '' : ' (off)'}</option>`).join('');
    if (!r.mods.length) sel.innerHTML = '<option value="">No mods in ~mods</option>';
  } catch (e) { toast(e.message); pushLog('Could not list the installed mods: ' + e.message, 'err'); }
}

// a pending edit per path: { action:'game'|'removed'|'flags', flags }
const pending = it => ED.sel.get(it.path);
const fmtv = v => { const n = Number(v); return v !== '' && Number.isFinite(n) && /^-?[\d.]+(e[+-]?\d+)?$/i.test(String(v).trim()) ? String(+n.toPrecision(6)) : String(v); };
const pkey = x => x.obj + '|' + x.prop;
function itemAction(it) {                    // what Apply would do for this row, or null
  const s = ED.sel.get(it.path); if (!s) return null;
  if (it.absent) return s.action === 'add' ? { path: it.path, action: 'add' } : null;
  if (s.action === 'values') { const v = {}; for (const x of it.params || []) { const k = pkey(x); if (s.values && k in s.values && String(s.values[k]).trim() !== String(x.here).trim()) v[k] = s.values[k]; } return Object.keys(v).length ? { path: it.path, action: 'values', values: v } : null; }
  if (s.action === 'game') return { path: it.path, action: 'game' };
  if (s.action === 'removed') return it.state === 'removed' ? null : { path: it.path, action: 'removed' };
  if (s.action === 'flags') { const f = {}; for (const [k, v] of Object.entries(s.flags || {})) { const cur = it.flags && it.flags[k] !== null && it.flags[k] !== undefined ? it.flags[k] : true; if (v !== cur) f[k] = v; } return Object.keys(f).length ? { path: it.path, action: 'flags', flags: f } : null; }
  return null;
}
const pendingList = () => ED.items.map(itemAction).filter(Boolean);

const abilityOf = it => { const m = /\/(\d{6})\//.exec(it.path) || /^(\d{6})_/.exec(it.name) || /(?:^|_)(\d{6})(?:_|$)/.exec(it.name); return m ? m[1] : ''; };
const star = '<span class="star" title="Unsaved edit">*</span>';
const rvBtn = (attr, tip) => `<button class="rv" ${attr} title="${tip}" aria-label="${tip}">&#8630;</button>`;
const shapeName = s => ({ shake: 'shake', move: 'camera move', hold: 'held still' }[s] || s || '');
function curveHtml(p) {
  const c = ED.curves.get(p);
  if (!c) return '<div class="edparams"><div class="muted small">Reading the camera curves from the game...</div></div>';
  if (c.error) return `<div class="edparams"><div class="muted small">Could not read them: ${esc(c.error)}</div></div>`;
  if (c.curves && c.curves.length) return `<div class="edparams">${c.curves.map(x => `<div class="edp"><span class="pn">${esc(x.label)}</span><span class="pg" title="Biggest value">${esc(fmtv(x.peak))}</span><span class="arr"></span><span class="pg" title="How long it lasts">${esc(fmtv(x.span))}s ${esc(shapeName(x.shape))}</span></div>`).join('')}<div class="muted small">Camera offset curves: zeroing them stops the camera moving or shaking in this animation. Pick Game original to keep the game's FOV and camera.</div></div>`;
  if (c.names && c.names.length) return `<div class="edparams"><div class="muted small">${c.names.map(esc).join(', ')}</div><div class="muted small">Stored compressed in the animation, so no sizes are shown. Zeroing renames them so the game finds none. Pick Game original to keep the game's camera.</div></div>`;
  return '<div class="edparams"><div class="muted small">No camera offset curves in this file.</div></div>';
}
function rowHtml(it) {
  const act = itemAction(it); let ctl;
  if (it.absent) {
    const s = ED.sel.get(it.path); const val = s && s.action === 'add' ? 'add' : 'absent';
    ctl = `<select data-act="1" class="input" title="The build left this file out, so the game's own copy loads"><option value="absent"${val === 'absent' ? ' selected' : ''}>Not in the mod</option><option value="add"${val === 'add' ? ' selected' : ''}>${it.kind === 'montage' ? 'Add: camera curves zeroed' : 'Add: shake removed'}</option></select>`;
    return `<div class="edrow absent${act ? ' pend' : ''}" data-p="${esc(it.path)}"><button class="chv" disabled aria-hidden="true">&#9656;</button><span class="k ${it.kind}">${kindName(it.kind)}</span><div class="nm" title="${esc(it.path)}">${esc(it.name)}${act ? ' ' + star + rvBtn('data-rv="1"', 'Undo this edit') : ''}</div>${ctl}</div>`;
  }
  if (it.tweak) {
    const s = ED.sel.get(it.path); const val = s && s.action === 'game' ? 'game' : 'edit';
    ctl = `<select data-act="1" class="input"><option value="edit"${val === 'edit' ? ' selected' : ''}>Values below</option>${it.inMod ? `<option value="game"${val === 'game' ? ' selected' : ''}>Back to the game</option>` : ''}</select>`;
  } else if (it.kind === 'interp') {
    const s = ED.sel.get(it.path); const flags = (s && s.flags) || {};
    const cur = k => (k in flags ? flags[k] : (it.flags && it.flags[k] !== null && it.flags[k] !== undefined ? it.flags[k] : true));
    ctl = `<div class="flags">${Object.keys(FLAG_LABEL).map(k => `<label title="${esc(k)} - ticked: as the game has it, unticked: zeroed"><input type="checkbox" data-flag="${esc(k)}" ${cur(k) ? 'checked' : ''}>${FLAG_LABEL[k]}</label>`).join('')}</div><button class="btn sm" data-game="1" title="Take this package out of the mod: the game's own copy loads">Game original</button>`;
  } else {
    const s = ED.sel.get(it.path); const val = s && s.action ? s.action : (it.state === 'removed' ? 'removed' : 'changed');
    ctl = `<select data-act="1" class="input"><option value="removed"${val === 'removed' ? ' selected' : ''}>${it.kind === 'montage' ? 'Camera curves zeroed' : 'Shake removed'}</option>${it.state === 'changed' ? `<option value="changed"${val === 'changed' ? ' selected' : ''} disabled>Partly changed</option>` : ''}<option value="game"${val === 'game' ? ' selected' : ''}>Game original</option></select>`;
  }
  const camOff = it.kind === 'montage' && !it.tweak;
  const open = ED.open.has(it.path) || !!it.tweak, can = (it.params && it.params.length) || camOff;
  const sv = ED.sel.get(it.path); const vals = (sv && sv.action === 'values' && sv.values) || {};
  const detail = open && camOff ? curveHtml(it.path) : open && can ? `<div class="edparams">${it.params.map(x => { const k = pkey(x), v = k in vals ? vals[k] : x.here, edited = k in vals && String(vals[k]).trim() !== String(x.here).trim(); return `<div class="edp${edited ? ' pend' : ''}"><span class="pn" title="${esc(x.obj)}">${esc(x.prop)}${edited ? ' ' + star + rvBtn('data-rvp="' + esc(k) + '"', 'Undo this value') : ''}</span><span class="pg" title="The game's value: ${esc(x.game)}">${esc(fmtv(x.game))}</span><span class="arr">&rarr;</span><input class="pv mono" data-pk="${esc(k)}" value="${esc(v)}" spellcheck="false" aria-label="${esc(x.prop)}"></div>`; }).join('')}${it.changes > it.params.length ? `<div class="muted small">${it.changes - it.params.length} more value(s) not listed</div>` : ''}</div>` : '';
  return `<div class="edrow${act ? ' pend' : ''}" data-p="${esc(it.path)}"><button class="chv${open ? ' open' : ''}" data-open="1" ${can ? '' : 'disabled'} title="${camOff ? 'Show the camera curves' : can ? 'Show every changed value' : 'No values listed'}" aria-label="Show values">&#9656;</button><span class="k ${it.kind}">${kindName(it.kind)}</span><div class="nm" title="${esc(it.path)}">${esc(it.name)}${act ? ' ' + star + rvBtn('data-rv="1"', 'Undo this edit') : ''}</div>${ctl}</div>${detail}`;
}
const heroKey = it => it.hero || 'other';
const heroLabel = (k, list) => list.find(x => x.heroName) ? list.find(x => x.heroName).heroName : (k === 'other' ? 'Other files' : 'Hero ' + k);

function renderEdit() {   // keeps the hero list and the asset list where they were (an applied edit re-reads the mod and re-draws)
  const hs = $('#ed-heroes'), ls = $('#ed-list'); const st = ED._scr || (ED._scr = { h: 0, l: 0 });
  renderEditInner(); hs.scrollTop = st.h; ls.scrollTop = st.l;
}
function shownItems(items, pendPaths) {                  // the rows the list shows: the Show filter and the search box
  const q = ($('#ed-q').value || '').trim().toLowerCase(), kf = $('#ed-kind').value; pendPaths = pendPaths || new Set(pendingList().map(e => e.path));
  return items.filter(it => (!kf || (kf === 'pending' ? pendPaths.has(it.path) : kf === 'absent' ? it.absent : kf === 'inmod' ? !it.absent : it.kind === kf)) && (!q || (it.name + ' ' + it.label).toLowerCase().includes(q)));
}
function bulkSet(mode) {                                  // one choice for every row shown (the open hero, after the Show filter and the search)
  const rows = shownItems(ED.items.filter(it => heroKey(it) === ED.hero)); let n = 0;
  for (const it of rows) {
    if (mode === 'game') { if (it.absent) ED.sel.delete(it.path); else if (!it.tweak || it.inMod) { ED.sel.set(it.path, { action: 'game' }); n++; } }
    else if (it.absent) { ED.sel.set(it.path, { action: 'add' }); n++; }
    else if (it.tweak) continue;
    else if (it.kind === 'interp') { ED.sel.set(it.path, { action: 'flags', flags: Object.fromEntries(Object.keys(FLAG_LABEL).map(k => [k, false])) }); n++; }
    else { ED.sel.set(it.path, { action: 'removed' }); n++; }
  }
  if (!n && mode !== 'game') toast('Nothing shown can be changed'); renderEdit();
}
function renderEditInner() {
  const q = ($('#ed-q').value || '').trim().toLowerCase(), kf = $('#ed-kind').value, hq = ($('#ed-hq').value || '').trim().toLowerCase(); const box = $('#ed-list'), side = $('#ed-heroes');
  const pend = ED.loaded ? pendingList() : []; const pendPaths = new Set(pend.map(e => e.path));
  $('#tab-star').hidden = !pend.length;
  if (!ED.loaded) { side.innerHTML = ''; box.innerHTML = '<div class="empty">Pick the No Shake mod and press Read mod.</div>'; }
  else {
    const byHero = new Map(); for (const it of ED.items) (byHero.get(heroKey(it)) || byHero.set(heroKey(it), []).get(heroKey(it))).push(it);
    const heroes = [...byHero.entries()].map(([k, list]) => ({ k, name: heroLabel(k, list), n: list.filter(i => !i.absent).length, m: list.filter(i => i.absent).length, p: list.filter(i => pendPaths.has(i.path)).length })).filter(h => h.n > 0).sort((a, b) => (a.k === 'other') - (b.k === 'other') || a.name.localeCompare(b.name));   // heroes the mod has no file of are left out
    if (!heroes.some(h => h.k === ED.hero)) ED.hero = heroes[0] && heroes[0].k;
    side.innerHTML = heroes.filter(h => !hq || h.name.toLowerCase().includes(hq) || h.k.includes(hq)).map(h => `<div class="hero ${ED.hero === h.k ? 'active' : ''}" data-h="${esc(h.k)}"><div class="nm">${esc(h.name)}${h.p ? ' ' + star : ''}</div><span class="ct" title="${h.n} in the mod${h.m ? ', ' + h.m + ' the build left out' : ''}">${h.n}${h.m ? ' <i class="mm">+' + h.m + '</i>' : ''}</span></div>`).join('') || '<div class="nomatch">No hero matches.</div>';
    const list = shownItems(byHero.get(ED.hero) || [], pendPaths);
    const by = new Map(); for (const it of list) { const k = abilityOf(it); (by.get(k) || by.set(k, []).get(k)).push(it); }
    const h = heroes.find(x => x.k === ED.hero);
    const cards = [...by.entries()].sort((a, b) => (!a[0]) - (!b[0]) || a[0].localeCompare(b[0])).map(([k, rows]) => {
      const label = (rows.find(r => r.label) || {}).label; const p = rows.some(r => pendPaths.has(r.path));
      const n = { shake: 0, interp: 0, montage: 0 }; for (const r of rows) if (!r.absent && n[r.kind] !== undefined) n[r.kind]++; const miss = rows.filter(r => r.absent).length, here = rows.length - miss;
      const chips = [n.shake ? `<span class="chip">${n.shake} CameraShake</span>` : '', n.interp ? `<span class="chip interp">${n.interp} CameraInterp</span>` : '', n.montage ? `<span class="chip mont">${n.montage} Camera offset</span>` : '', miss ? `<span class="chip miss" title="Files of this ability the build left out">${miss} not in the mod</span>` : ''].join('');
      return `<div class="edcard${p ? ' pend' : ''}" data-k="${esc(k)}"><div class="edh">${k ? `<span class="abi" data-abi="${esc(k)}"></span>` : ''}<b>${esc(label || (k ? 'Ability ' + k : 'Other files'))}${p ? ' ' + star : ''}</b>${label && k ? `<span class="id">${esc(k)}</span>` : ''}${chips}<span class="grow"></span>${miss ? `<button class="btn sm" data-card-add="${esc(k)}" title="Put the ${miss} file(s) the build left out into the mod, zeroed like the rest">Add ${miss} missing</button>` : ''}${here ? `<button class="btn sm" data-card-game="${esc(k)}" title="Give every file of this ability back to the game">All game original</button>` : ''}</div>${rows.map(rowHtml).join('')}</div>`;
    });
    box.innerHTML = h ? `<h1>${esc(h.name)}</h1>` + (cards.join('') || '<div class="empty">Nothing matches.</div>') : '<div class="empty">Nothing in this mod.</div>';
  }
  const n = pend.length; $('#ed-count').innerHTML = ED.loaded ? `${ED.items.filter(i => !i.absent).length} package(s)${ED.items.some(i => i.absent) ? ' &middot; ' + ED.items.filter(i => i.absent).length + ' not in the mod' : ''}${n ? ` &middot; ${n} unsaved ${star}` : ''}` : '';
  const need = ED.sfx && (ED.sfx.status === 'stale' || ED.sfx.status === 'unknown') && ED.sfx.entries.length; ED.mode = n ? 'apply' : need ? 'fix' : 'check';
  $('#ed-apply').innerHTML = n ? `Apply edits ${star} ${n}` : need ? 'Fix sound effects' : 'Skin Swap check'; $('#ed-apply').disabled = ED.busy || !ED.loaded; $('#ed-reset').disabled = !ED.sel.size || ED.busy;
  const find = p => ED.items.find(i => i.path === p) || {};
  const montageBack = pend.filter(e => e.action === 'game' && find(e.path).kind === 'montage' && ED.swapHeroes.includes(find(e.path).hero)).length;
  const w = $('#ed-warn'); const msgs = [];
  const who = e => `<li><b>${esc(e.heroName || e.char)}</b> <span>&larr; ${esc(e.skinName || 'skin ' + e.sfx)}</span></li>`;
  const sf = ED.sfx; if (sf && ED.loaded) {
    const list = a => `<ul class="swlist">${a.map(who).join('')}</ul>`;
    if (sf.status === 'ok') msgs.push(esc('Skin Swap check: the montages carry the current Skin Swap sounds.'));
    else if (sf.status === 'stale' && sf.found && sf.found.length) msgs.push(esc('Skin Swap check: Skin Swap mods with no recorded sound choice were found. Their montage sounds are still the default in this mod. Press Fix sound effects.') + list(sf.found));
    else if (sf.status === 'stale') msgs.push(esc("Skin Swap check: the sound choice changed since this mod was built. Press Fix sound effects: only these heroes' montages are made again.") + list(sf.entries));
    else if (sf.status === 'unknown') msgs.push(esc('Skin Swap check: this mod was not built by No Shake here, so its sounds cannot be compared. Fix sound effects makes the montages of these heroes again with the current choice.') + list(sf.entries));
    else if (sf.status === 'none') msgs.push(esc('Skin Swap check: no sound choice is recorded, nothing to fix.'));
  }
  if (montageBack) msgs.push(esc(`${montageBack} montage(s) belong to a hero with a Skin Swap sound choice. Giving them back to the game also gives back the original skin's sounds.`));
  w.hidden = !msgs.length; w.className = 'warn-box' + (sf && sf.status === 'ok' && msgs.length === 1 ? ' good' : ''); w.innerHTML = msgs.join('<br>');
}

async function readMod(onlySfx) {
  const mod = $('#ed-mod').value; if (!mod || ED.busy) return; ED.busy = true; $('#ed-load').disabled = true;
  try { const sfxP = ok(api.sfxState({ mod })).catch(() => null); if (onlySfx === true && ED.loaded && ED.mod === mod) { ED.sfx = await sfxP; return; } const same = ED.loaded && ED.mod === mod; const r = await ok(api.editLoad({ mod })); ED.mod = mod; ED.items = r.items; ED.sel.clear(); if (!same) ED.hero = null;   /* re-reading after an edit keeps the hero (and what was open) where it was */ ED.swapHeroes = r.swapHeroes || []; ED.swapChanged = !!r.swapChanged; ED.loaded = true; if (!same) ED.open.clear(); ED.sfx = await sfxP; }
  catch (e) { toast(e.message); pushLog('Could not read the mod: ' + e.message, 'err'); }
  finally { ED.busy = false; $('#ed-load').disabled = false; renderEdit(); }
}
async function applyEdits() {
  if (ED.busy || !ED.loaded) return; const mode = ED.mode;
  if (mode === 'check') { try { ED.sfx = await ok(api.sfxState({ mod: ED.mod })); } catch (e) { toast(e.message); } renderEdit(); const st = ED.sfx && ED.sfx.status; toast(st === 'ok' ? 'Skin Swap sounds are up to date' : st === 'none' ? 'No Skin Swap sound choice recorded' : 'Skin Swap sounds need a fix'); return; }
  ED.busy = true; renderEdit(); const label = $('#ed-apply').innerHTML; $('#ed-apply').textContent = mode === 'fix' ? 'Fixing...' : 'Applying...';
  try {
    const r = mode === 'fix' ? await ok(api.sfxFix({ mod: ED.mod })) : await ok(api.editApply({ mod: ED.mod, edits: pendingList() }));
    if (r.ok) toast(r.emptied ? 'The mod is empty and was removed' : r.none ? 'Nothing to fix' : mode === 'fix' ? 'Sound effects fixed' : 'Mod updated'); else toast(r.failed && r.failed[0] ? r.failed[0].reason : 'Nothing was changed');
  } catch (e) { toast(e.message); pushLog((mode === 'fix' ? 'Fix failed: ' : 'Apply failed: ') + e.message, 'err'); }
  finally { ED.busy = false; await readMod(mode === 'fix'); }
}

$('#ed-bulk').addEventListener('change', e => { const v = e.target.value; e.target.value = ''; if (v && ED.loaded && !ED.busy) bulkSet(v); });
$('#ed-load').addEventListener('click', () => readMod()); $('#ed-apply').addEventListener('click', applyEdits);
$('#ed-reset').addEventListener('click', () => { ED.sel.clear(); renderEdit(); });
$('#ed-q').addEventListener('input', renderEdit); $('#ed-hq').addEventListener('input', renderEdit);
$('#ed-heroes').addEventListener('click', e => { const h = e.target.closest('[data-h]'); if (!h) return; ED.hero = h.dataset.h; (ED._scr || (ED._scr = { h: 0, l: 0 })).l = 0; renderEdit(); $('#ed-list').scrollTop = 0; }); $('#ed-kind').addEventListener('change', renderEdit);
$('#ed-list').addEventListener('input', e => {
  const i = e.target.closest('[data-pk]'); if (!i) return; const row = i.closest('.edparams').previousElementSibling; const it = ED.items.find(x => x.path === (row && row.dataset.p)); if (!it) return;
  const s = ED.sel.get(it.path); const values = { ...((s && s.action === 'values' && s.values) || {}) }; values[i.dataset.pk] = i.value; ED.sel.set(it.path, { action: 'values', values });
  const p = pendingList().length; const ap = $('#ed-apply'); if (ED.mode !== 'apply') { renderEdit(); const again = document.querySelector(`[data-pk="${CSS.escape(i.dataset.pk)}"]`); if (again) { again.focus(); again.setSelectionRange(again.value.length, again.value.length); } } else { ap.innerHTML = `Apply edits ${star} ${p}`; i.closest('.edp').classList.toggle('pend', true); }
});
$('#ed-list').addEventListener('change', e => {
  if (e.target.matches('[data-pk]')) { const k = e.target.dataset.pk; const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep; return; }
  const row = e.target.closest('[data-p]'); if (!row) return; const it = ED.items.find(i => i.path === row.dataset.p); if (!it) return;
  if (e.target.matches('[data-act]')) { const v = e.target.value; if (v === 'changed') return; v === 'absent' || v === 'edit' ? ED.sel.delete(it.path) : ED.sel.set(it.path, { action: v }); }
  else if (e.target.matches('[data-flag]')) { const s = ED.sel.get(it.path); const flags = { ...((s && s.action === 'flags' && s.flags) || {}) }; flags[e.target.dataset.flag] = e.target.checked; ED.sel.set(it.path, { action: 'flags', flags }); }
  const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep;
});
function loadCurves(p) {
  ED.curves.set(p, null); ED.curves.delete(p); const mark = {}; ED._cl = ED._cl || new Set(); if (ED._cl.has(p)) return; ED._cl.add(p);
  api.editCurves({ path: p }).then(r => ED.curves.set(p, r || { error: 'no answer' })).catch(err => ED.curves.set(p, { error: err.message })).finally(() => { ED._cl.delete(p); const k = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = k; });
}
$('#ed-list').addEventListener('click', e => {
  const rp = e.target.closest('[data-rvp]');
  if (rp) { const p = rp.closest('[data-p]').dataset.p, s = ED.sel.get(p); if (s && s.values) { delete s.values[rp.dataset.rvp]; if (!Object.keys(s.values).length) ED.sel.delete(p); } const k = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = k; return; }
  const rv = e.target.closest('[data-rv]');
  if (rv) { ED.sel.delete(rv.closest('[data-p]').dataset.p); const k = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = k; return; }
  const op = e.target.closest('[data-open]'); if (op && !op.disabled) { const p = op.closest('[data-p]').dataset.p; ED.open.has(p) ? ED.open.delete(p) : ED.open.add(p); if (ED.open.has(p) && !ED.curves.has(p) && !ED.items.some(i => i.path === p && i.tweak) && /montage/.test((ED.items.find(i => i.path === p) || {}).kind)) loadCurves(p); const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep; return; }
  const ca = e.target.closest('[data-card-add]');
  if (ca) { const k = ca.dataset.cardAdd; for (const it of ED.items) if (it.absent && heroKey(it) === ED.hero && abilityOf(it) === k) ED.sel.set(it.path, { action: 'add' }); const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep; return; }
  const cg = e.target.closest('[data-card-game]');
  if (cg) { const k = cg.dataset.cardGame; for (const it of ED.items) if (!it.absent && heroKey(it) === ED.hero && abilityOf(it) === k) ED.sel.set(it.path, { action: 'game' }); const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep; return; }
  const b = e.target.closest('[data-game]'); if (!b) return; const row = e.target.closest('[data-p]'); ED.sel.set(row.dataset.p, { action: 'game' });
  const keep = $('#ed-list').scrollTop; renderEdit(); $('#ed-list').scrollTop = keep;
});
renderEdit();

{ const st = () => ED._scr || (ED._scr = { h: 0, l: 0 }); $('#ed-heroes').addEventListener('scroll', e => { if (e.target.scrollHeight > e.target.clientHeight) st().h = e.target.scrollTop; }); $('#ed-list').addEventListener('scroll', e => { if (e.target.scrollHeight > e.target.clientHeight) st().l = e.target.scrollTop; }); }


// ---- switch the picked mod on / off (like the installed list of Skin Swap): its files get / lose .disabled
function paintOnOff() {
  const m = (ED.mods || []).find(x => x.name === $('#ed-mod').value), b = $('#ed-onoff'); b.disabled = !m || !!ED.busy;
  b.classList.toggle('on', !!m && m.enabled !== false); $('#ed-onoff-l').textContent = !m ? '' : m.enabled === false ? 'Off' : 'On';
}
$('#ed-mod').addEventListener('change', paintOnOff); new MutationObserver(paintOnOff).observe($('#ed-mod'), { childList: true });
$('#ed-onoff').addEventListener('click', async () => {
  const name = $('#ed-mod').value, m = (ED.mods || []).find(x => x.name === name); if (!m || ED.busy) return; const on = m.enabled === false; $('#ed-onoff').disabled = true;
  try { const r = await api.modsEnable({ name, on }); if (r && r.ok) { m.enabled = on; const o = [...$('#ed-mod').options].find(x => x.value === name); if (o) o.textContent = name + (on ? '' : ' (off)'); toast(`${name} switched ${on ? 'on' : 'off'}`); } else toast((r && r.error) || 'Could not switch it'); }
  catch (err) { toast(err.message); }
  paintOnOff();
});
