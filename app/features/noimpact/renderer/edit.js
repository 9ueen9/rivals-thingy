'use strict';
/* No Impact > Edit installed mod: switch effects on/off in place. Off = taken out of the mod (the game's effect loads), on = swept into the mod again. */
const ED = { mods: null, mod: '', items: [], want: new Map(), hero: null, loaded: false, busy: false, names: {} };
const star = '<span class="star" title="Unsaved change">*</span>';
const stateOf = it => (ED.want.has(it.path) ? ED.want.get(it.path) : it.on);
const changed = it => stateOf(it) !== it.on;
const heroKey = it => it.hero || 'other';
const heroLabel = (k, list) => (list.find(x => x.heroName) || {}).heroName || (k === 'other' ? 'Other files' : 'Hero ' + k);

function setTab(tab) {
  const edit = tab === 'edit'; document.body.classList.toggle('edit-mode', edit); $('#edit').hidden = !edit;
  document.querySelectorAll('#tabs button').forEach(b => b.classList.toggle('on', b.dataset.tab === tab));
  if (edit && !ED.mods) loadMods();
}
document.querySelectorAll('#tabs button').forEach(b => b.addEventListener('click', () => setTab(b.dataset.tab)));

async function loadMods() {
  try {
    const r = await ok(api.editMods()); ED.mods = r.mods; const sel = $('#ed-mod'), names = r.mods.map(m => m.name);
    const pick = names.includes(r.current) ? r.current : (names.find(n => /impact/i.test(n)) || names[0] || '');
    sel.innerHTML = r.mods.length ? r.mods.map(m => `<option value="${esc(m.name)}"${m.name === pick ? ' selected' : ''}>${esc(m.name)}${m.enabled ? '' : ' (off)'}</option>`).join('') : '<option value="">No mods in ~mods</option>';
  } catch (e) { toast(e.message); pushLog('Could not list the installed mods: ' + e.message, 'err'); }
}

function renderEdit() {   // keeps the hero list and the asset list where they were (an applied edit re-reads the mod and re-draws)
  const hs = $('#ed-heroes'), ls = $('#ed-list'); const st = ED._scr || (ED._scr = { h: 0, l: 0 });
  renderEditInner(); hs.scrollTop = st.h; ls.scrollTop = st.l;
}
function renderEditInner() {
  const q = ($('#ed-q').value || '').trim().toLowerCase(), kf = $('#ed-kind').value, hq = ($('#ed-hq').value || '').trim().toLowerCase(), box = $('#ed-list'), side = $('#ed-heroes');
  const pend = ED.items.filter(changed); $('#tab-star').hidden = !pend.length;
  if (!ED.loaded) { side.innerHTML = ''; box.innerHTML = '<div class="empty">Pick the No Impact mod and press Read mod.</div>'; }
  else {
    const byHero = new Map(); for (const it of ED.items) (byHero.get(heroKey(it)) || byHero.set(heroKey(it), []).get(heroKey(it))).push(it);
    const heroes = [...byHero.entries()].map(([k, list]) => ({ k, name: heroLabel(k, list), n: list.length, p: list.filter(changed).length })).sort((a, b) => (a.k === 'other') - (b.k === 'other') || a.name.localeCompare(b.name));
    if (!heroes.some(h => h.k === ED.hero)) ED.hero = heroes[0] && heroes[0].k;
    side.innerHTML = heroes.filter(h => !hq || h.name.toLowerCase().includes(hq) || h.k.includes(hq)).map(h => `<div class="hero ${ED.hero === h.k ? 'active' : ''}" data-h="${esc(h.k)}"><div class="nm">${esc(h.name)}${h.p ? ' ' + star : ''}</div><span class="ct">${h.n}</span></div>`).join('') || '<div class="hint">No hero matches.</div>';
    const list = (byHero.get(ED.hero) || []).filter(it => (!kf || (kf === 'pending' ? changed(it) : kf === 'absent' ? it.absent : kf === 'inmod' ? !it.absent : kf === 'on' ? stateOf(it) : !stateOf(it))) && (!q || (it.name + ' ' + (ED.names[it.ability] || it.label || '')).toLowerCase().includes(q)));
    const by = new Map(); for (const it of list) (by.get(it.ability) || by.set(it.ability, []).get(it.ability)).push(it);
    const h = heroes.find(x => x.k === ED.hero);
    const cards = [...by.entries()].sort((a, b) => (!a[0]) - (!b[0]) || a[0].localeCompare(b[0])).map(([k, rows]) => {
      const label = ED.names[k] || (rows.find(r => r.label) || {}).label, any = rows.some(changed), allOn = rows.every(stateOf);
      return `<div class="edcard${any ? ' pend' : ''}" data-k="${esc(k)}"><div class="edh">${k ? `<span class="abi" data-abi="${esc(k)}"></span>` : ''}<b>${esc(label || (k ? 'Ability ' + k : 'Other effects'))}${any ? ' ' + star : ''}</b>${label && k ? `<span class="id">${esc(k)}</span>` : ''}<span class="grow"></span>
        <button class="btn sm" data-card="${allOn ? 'off' : 'on'}" title="${allOn ? 'Give every effect of this ability back to the game' : 'Switch every effect of this ability on'}">${allOn ? 'Switch all off' : 'Switch all on'}</button></div>
        ${rows.map(it => { const on = stateOf(it); return `<div class="edrow${changed(it) ? ' pend' : ''}${on ? '' : ' off'}" data-p="${esc(it.path)}"><button class="tog${on ? ' on' : ''}" type="button" data-tog="1" title="${on ? 'On: the effect has no quality mask. Click to give it back to the game' : 'Off: the effect of the game. Click to switch it on'}"></button><span class="nm" title="${esc(it.path)}">${esc(it.name)}${changed(it) ? ' ' + star + '<button class="rv" type="button" data-rv="1" title="Undo this change" aria-label="Undo this change">&#8630;</button>' : ''}</span>${it.cb ? '<span class="tag">CB</span>' : ''}${it.absent ? '<span class="tag" title="The build left this effect out, so the game\'s own copy loads">not in the mod</span>' : ''}${it.area !== 'Ability' ? `<span class="tag">${esc(it.area)}</span>` : ''}${it.gone ? '<span class="tag">off earlier</span>' : ''}${it.partial ? '<span class="tag" title="Only some emitters are changed">partial</span>' : ''}</div>`; }).join('')}</div>`;
    });
    box.innerHTML = h ? `<h1>${esc(h.name)}</h1>` + (cards.join('') || '<div class="empty">Nothing matches.</div>') : '<div class="empty">Nothing in this mod.</div>';
  }
  const n = pend.length, on = ED.items.filter(stateOf).length;
  $('#ed-count').innerHTML = ED.loaded ? `${on} on, ${ED.items.filter(i => !i.absent).length - on} off${ED.items.some(i => i.absent) ? ' &middot; ' + ED.items.filter(i => i.absent).length + ' not in the mod' : ''}${n ? ` &middot; ${n} unsaved ${star}` : ''}` : '';
  $('#ed-apply').innerHTML = n ? `Apply changes ${star} ${n}` : 'Apply changes'; $('#ed-apply').disabled = ED.busy || !n; $('#ed-reset').disabled = !n || ED.busy;
}

async function readMod() {
  const mod = $('#ed-mod').value; if (!mod || ED.busy) return; ED.busy = true; $('#ed-load').disabled = true;
  try {
    const same = ED.loaded && ED.mod === mod; const r = await ok(api.editLoad({ mod })); ED.mod = mod; ED.items = r.items; ED.want.clear(); if (!same) ED.hero = null; ED.loaded = true;   /* re-reading after an edit keeps the hero where it was */
    api.editNames({ heroes: r.heroes }).then(x => { if (x && x.names) { ED.names = x.names; renderEdit(); } }).catch(() => {});      // ability names come in the background
  } catch (e) { toast(e.message); pushLog('Could not read the mod: ' + e.message, 'err'); }
  finally { ED.busy = false; $('#ed-load').disabled = false; renderEdit(); }
}
async function applyEdits() {
  if (ED.busy || !ED.loaded) return; const pend = ED.items.filter(changed); if (!pend.length) return;
  ED.busy = true; renderEdit(); $('#ed-apply').textContent = 'Applying...';
  try {
    const r = await ok(api.editApply({ mod: ED.mod, on: pend.filter(stateOf).map(i => i.path), off: pend.filter(i => !stateOf(i)).map(i => i.path) }));
    toast(r.ok ? (r.emptied ? 'The mod is empty and was removed' : 'Mod updated') : (r.failed && r.failed[0] ? r.failed[0].reason : 'Nothing was changed'));
  } catch (e) { toast(e.message); pushLog('Apply failed: ' + e.message, 'err'); }
  finally { ED.busy = false; await readMod(); }
}
const keepScroll = fn => { const k = $('#ed-list').scrollTop; fn(); renderEdit(); $('#ed-list').scrollTop = k; };
$('#ed-load').addEventListener('click', readMod); $('#ed-apply').addEventListener('click', applyEdits);
$('#ed-reset').addEventListener('click', () => { ED.want.clear(); renderEdit(); });
$('#ed-q').addEventListener('input', renderEdit); $('#ed-hq').addEventListener('input', renderEdit); $('#ed-kind').addEventListener('change', renderEdit);
$('#ed-heroes').addEventListener('click', e => { const h = e.target.closest('[data-h]'); if (!h) return; ED.hero = h.dataset.h; (ED._scr || (ED._scr = { h: 0, l: 0 })).l = 0; renderEdit(); $('#ed-list').scrollTop = 0; });
const setWant = (it, v) => { if (v === it.on) ED.want.delete(it.path); else ED.want.set(it.path, v); };
$('#ed-list').addEventListener('click', e => {
  const rv = e.target.closest('[data-rv]'); if (rv) { ED.want.delete(rv.closest('[data-p]').dataset.p); keepScroll(renderEdit); return; }
  const t = e.target.closest('[data-tog]');
  if (t) { const it = ED.items.find(i => i.path === t.closest('[data-p]').dataset.p); if (it) keepScroll(() => setWant(it, !stateOf(it))); return; }
  const c = e.target.closest('[data-card]'); if (!c) return; const k = c.closest('[data-k]').dataset.k, v = c.dataset.card === 'on';
  keepScroll(() => { for (const it of ED.items) if (heroKey(it) === ED.hero && it.ability === k) setWant(it, v); });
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
