'use strict';
const showStop = on => { const b = document.getElementById('btn-stop'); if (b) b.hidden = !on; };
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const S = { cfg: {}, env: {}, plan: null, status: null, hero: null, busy: false, log: [], open: new Set() };
const ok = async p => { const r = await p; if (r && r.error) throw new Error(r.error); return r; };
const save = patch => { Object.assign(S.cfg, patch); return api.setSettings(patch); };
function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }

function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const ICON = {
  warn: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>',
  err: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M15 9l-6 6M9 9l6 6"/></svg>'
};
S.problems = [];
function renderProblems() {
  const p = S.problems, errs = p.filter(x => x.level === 'error').length, b = $('#prob-badge');
  b.hidden = !p.length; b.textContent = p.length; b.classList.toggle('err', errs > 0);
  $('#problems').innerHTML = p.length ? p.map(x => `<div class="prob ${x.level}">${x.level === 'error' ? ICON.err : ICON.warn}<span>${esc(x.text)}</span></div>`).join('') : '<div class="nothing">No problems.</div>';
}
function pushLog(line, level = '') {
  S.log.push(line); if (level === 'err' || level === 'warn') { S.problems.push({ level: level === 'err' ? 'error' : 'warn', text: line }); renderProblems(); }
  const el = document.createElement('div'); el.className = 'll ' + level; el.innerHTML = `<span class="n">${S.log.length}</span><span>${esc(line)}</span>`;
  const box = $('#log'); const stick = box.scrollTop + box.clientHeight >= box.scrollHeight - 40; box.appendChild(el); if (stick) box.scrollTop = box.scrollHeight;
}
function switchTab(t) { document.querySelectorAll('.tab').forEach(b => b.classList.toggle('active', b.dataset.tab === t)); $('#log').hidden = t !== 'log'; $('#problems').hidden = t !== 'problems'; }
document.querySelector('.tabs').addEventListener('click', e => { const t = e.target.closest('.tab'); if (t) switchTab(t.dataset.tab); });
$('#btn-clear').addEventListener('click', () => { S.log = []; S.problems = []; $('#log').innerHTML = ''; renderProblems(); });
renderProblems();

// ---- resizable log panel
const LOG_MIN = 70, LOG_DEFAULT = 170;
function setLogH(h, persist) { const max = Math.max(140, window.innerHeight - 260); h = Math.round(Math.min(Math.max(h, LOG_MIN), max)); document.documentElement.style.setProperty('--log-h', h + 'px'); if (persist) save({ logHeight: h }); return h; }
function initSplitter() {
  const sp = $('#splitter'); let y0 = 0, h0 = 0, drag = false;
  sp.addEventListener('pointerdown', e => { drag = true; y0 = e.clientY; h0 = $('#bottom').offsetHeight; sp.setPointerCapture(e.pointerId); document.body.classList.add('resizing'); e.preventDefault(); });
  sp.addEventListener('pointermove', e => { if (drag) setLogH(h0 + (y0 - e.clientY), false); });
  const end = () => { if (!drag) return; drag = false; document.body.classList.remove('resizing'); save({ logHeight: $('#bottom').offsetHeight }); };
  sp.addEventListener('pointerup', end); sp.addEventListener('pointercancel', end); sp.addEventListener('dblclick', () => setLogH(LOG_DEFAULT, true));
  window.addEventListener('resize', () => setLogH($('#bottom').offsetHeight, false));
}

// ---- rendering
const interpOn = () => S.cfg.nsInterp !== false; const cnt = (n, zeroed) => n.shake + (interpOn() || zeroed ? n.interp : 0) + (n.montage || 0);   // interpOn() = every CameraInterp is zeroed; off = only the listed ones
const heroOn = h => h.on; const abilitiesOn = h => h.abilities.filter(a => a.on).length;
function renderStatus() {
  const st = S.status || { kind: 'never', text: 'Scan the game to begin.' }; const b = $('#banner'), pill = $('#crumb-state');
  const label = { never: 'Not built', current: 'Up to date', update: 'Game updated', failed: 'Rebuild failed' }[st.kind] || '';
  pill.className = 'pill ' + st.kind; pill.textContent = label;
  const when = st.builtAt ? ` Last build: ${new Date(st.builtAt).toLocaleString()}.` : '';
  b.className = st.kind; b.hidden = st.kind === 'current' && !st.builtAt;
  b.innerHTML = esc(st.text) + `<span>${esc(when)}${st.error ? ' ' + esc(st.error) : ''}${st.kind === 'update' && S.cfg.nsAutoRun ? ' Rebuilds automatically when the app starts.' : ''}${st.kind === 'update' ? ' Press Build mod to rebuild now.' : ''}</span>`;
}
function paintSelBtns(n, filtered) {                              // Select all / Deselect all act on the heroes the list shows: say so when a search or role filter narrows the list
  const a = $('#hero-all'), b = $('#hero-none'), h = $('#selhint'); if (!a || !b) return;
  const tip = filtered ? 'only the heroes shown in the list' : 'every hero'; a.title = 'Switch on ' + tip; b.title = 'Switch off ' + tip; a.disabled = b.disabled = !n;
  if (h) { h.hidden = !filtered || !n; h.textContent = `Applies to the ${n} hero${n === 1 ? '' : 'es'} shown`; }
}
function renderHeroes() {
  const el = $('#heroes'); if (!S.plan) { el.innerHTML = ''; paintSelBtns(0, false); return; }
  const q = (S.q || '').trim().toLowerCase(), list = S.plan.heroes.filter(h => Roles.passes(h.hero) && (!q || h.hero.includes(q) || h.name.toLowerCase().includes(q)));
  paintSelBtns(list.length, !!(q || Roles.filter));
  if ((q || Roles.filter) && !list.length) { el.innerHTML = '<div class="nomatch">No hero matches.</div>'; return; }
  el.innerHTML = list.map(h => `<div class="hero ${S.hero === h.hero ? 'active' : ''}" data-hero="${h.hero}"><label class="sw" title="Switch the whole hero on/off"><input type="checkbox" data-hsw="${h.hero}" ${h.on ? 'checked' : ''}><i></i></label><span class="nm">${esc(h.name)}</span>${Roles.tag(h.hero)}${S.fresh && S.fresh[h.hero] && !S.heroSeen.has(h.hero) ? '<span class="newtag" title="New abilities">NEW</span>' : ''}<span class="ct">${abilitiesOn(h)}/${h.abilities.length}</span></div>`).join('');
}
function abilityRow(a) {
  const n = a.counts, name = a.label ? esc(a.label) : `Ability ${esc(a.dirId)}`;
  const chips = [a.gas ? '<span class="chip gas" title="Lives in the MarvelGAS plugin - mostly the team-up ability">Team-Up</span>' : '', n.shake ? `<span class="chip">${n.shake} CameraShake</span>` : '', n.interp ? `<span class="chip interp${interpOn() || a.zeroInterp ? '' : ' dim'}" title="${interpOn() ? 'Camera movement (spring arm, FOV, lag) is zeroed with the ability' : a.zeroInterp ? 'Camera movement is zeroed for this ability (it is on the list)' : 'Camera movement stays as the game has it'}">${n.interp} CameraInterp</span>` : '', n.montage ? `<span class="chip mont" title="Animation montages with camera-offset curves - zeroed with the ability">${n.montage} Montage</span>` : ''].join('');
  const files = a.assets.map(x => `<div><span class="k ${x.kind}">${x.kind === 'interp' ? 'CameraInterp' : x.kind === 'montage' ? 'Montage' : 'CameraShake'}</span>${esc(x.name)}</div>`).join('');
  return `<div class="ab ${a.on ? '' : 'off'}${S.open.has(a.key) ? ' open' : ''}" data-ab="${esc(a.key)}"><div class="ab-h"><label class="sw"><input type="checkbox" data-asw="${esc(a.key)}" ${a.on ? 'checked' : ''}><i></i></label><div class="ab-t"><span class="abi" data-abi="${esc(a.dirId)}"></span><b>${name}</b><span class="id mono">${esc(a.dirId)}</span>${S.fresh && Object.values(S.fresh).some(l => l.includes(a.key)) ? '<span class="newtag" title="New since you last looked">NEW</span>' : ''}${chips}</div>${n.interp && !interpOn() ? `<button class="keepcam${a.zeroInterp ? ' on' : ''}" data-keep="${esc(a.key)}" title="${a.zeroInterp && !a.zeroOwn ? 'The whole hero is on the list - click to take only this ability off it' : 'Zero CameraInterp for this ability'}">Zero CameraInterp</button>` : ''}<button class="more" data-more="1">files</button></div><div class="files">${files}</div></div>`;
}
function renderPlan() {
  const el = $('#plan'), empty = $('#empty');
  if (!S.plan || !S.plan.heroes.length) { el.innerHTML = ''; empty.hidden = false; empty.textContent = S.plan ? 'The game lists no camera files for these heroes.' : 'Scan the game to list each hero\'s abilities.'; return; }
  empty.hidden = true; const h = S.plan.heroes.find(x => x.hero === S.hero) || S.plan.heroes[0]; S.hero = h.hero;
  const norm = h.abilities.filter(a => !a.gas), gas = h.abilities.filter(a => a.gas);
  const grp = (title, list) => list.length ? `<div class="group"><h2>${title}</h2><span class="grow"></span><button class="btn sm" data-all="1:${esc(title)}">All on</button><button class="btn sm" data-all="0:${esc(title)}">All off</button></div>${list.map(abilityRow).join('')}` : '';
  const heroKeep = !interpOn() ? `<div class="herokeep"><span>Zero CameraInterp for every ability of ${esc(h.name)}</span><button class="utog${h.zeroInterp ? ' on' : ''}" data-keephero="${h.hero}" title="Their shake is removed as always"></button></div>` : '';
  el.innerHTML = `<h1>${esc(h.name)}</h1><div class="sub">Switch an ability off to keep its shake. Abilities the game adds later are switched on automatically.</div>${heroKeep}${grp('Primary &amp; hero abilities', norm)}${grp('Team-Up (MarvelGAS)', gas)}`;
}
function renderSummary() {
  const el = $('#summary'); if (!S.plan) { el.innerHTML = '<div class="muted">Not scanned yet</div>'; return; }
  let ab = 0, abOn = 0, pk = 0, pkOn = 0;
  for (const h of S.plan.heroes) for (const a of h.abilities) { const n = cnt(a.counts, a.zeroInterp); ab++; pk += n; if (h.on && a.on) { abOn++; pkOn += n; } }
  el.innerHTML = `<div><span>Heroes on</span><b>${S.plan.heroes.filter(heroOn).length}/${S.plan.heroes.length}</b></div><div><span>Abilities on</span><b>${abOn}/${ab}</b></div><div><span>Packages in the mod</span><b>${pkOn}/${pk}</b></div>`;
  $('#btn-build').disabled = S.busy || !abOn;
}
function renderKeep() {
  const list = $('#keep-list'), selH = $('#keep-hero'), selA = $('#keep-ab'); if (!list) return;
  const heroes = S.plan ? S.plan.heroes : [];
  const rows = heroes.map(h => {
    const own = h.abilities.filter(a => a.zeroOwn);
    if (!h.zeroInterp && !own.length) return '';
    const name = a => a.label ? esc(a.label) : `Ability ${esc(a.dirId)}`;
    return `<div class="kh"><b>${esc(h.name)}</b>${h.zeroInterp ? '<button class="x" data-unkeep-hero="' + h.hero + '" title="Remove">&times;</button>' : ''}</div>` +
      (h.zeroInterp ? '<div class="ka muted">All abilities</div>' : own.map(a => `<div class="ka"><span>${name(a)} <span class="mono muted">${esc(a.dirId)}</span></span><button class="x" data-unkeep="${esc(a.key)}" title="Remove">&times;</button></div>`).join(''));
  }).join('');
  list.className = interpOn() ? 'off' : '';
  list.innerHTML = rows || `<div class="muted small">${S.plan ? 'Nothing on the list. CameraInterp stays as the game has it.' : 'Scan to list the heroes.'}</div>`;
  const prevH = selH.value; selH.innerHTML = heroes.map(h => `<option value="${h.hero}">${esc(h.name)}</option>`).join(''); if (prevH && heroes.some(h => h.hero === prevH)) selH.value = prevH;
  const h = heroes.find(x => x.hero === selH.value) || heroes[0];
  selA.innerHTML = h ? `<option value="*">All abilities of ${esc(h.name)}</option>` + h.abilities.filter(a => a.counts.interp).map(a => `<option value="${esc(a.key)}">${a.label ? esc(a.label) : 'Ability ' + esc(a.dirId)} (${esc(a.dirId)})</option>`).join('') : '';
  $('#keep-add').disabled = !h;
  const n = heroes.reduce((t, x) => t + (x.zeroInterp ? 1 : x.abilities.filter(a => a.zeroOwn).length), 0); $('#keep-count').textContent = n ? String(n) : '';
}
function paintKeep() { const open = S.cfg.nsKeepOpen === true; $('#keep-body').hidden = !open; $('#keep-toggle').setAttribute('aria-expanded', open ? 'true' : 'false'); }
$('#keep-toggle').addEventListener('click', () => { save({ nsKeepOpen: S.cfg.nsKeepOpen !== true }); paintKeep(); });
const renderAll = () => { renderStatus(); renderHeroes(); renderPlan(); renderSummary(); renderKeep(); };

function setBusy(b) { S.busy = b; $('#btn-uninstall').disabled = b; $('#progress').hidden = !b; renderSummary(); if (!S.plan) { $('#btn-build').disabled = b; } $('#btn-build').disabled = b || !S.plan; }
/* new abilities: compared with the list seen last time (the first run only records it) */
function markNew() {
  const seen = S.cfg.nsSeen, now = {}; S.fresh = {}; S.heroSeen = new Set();
  for (const h of S.plan.heroes) now[h.hero] = h.abilities.map(a => a.key);
  if (!seen) { save({ nsSeen: now }); return; }
  let changed = false;
  for (const h of S.plan.heroes) { const old = seen[h.hero]; const n = old ? now[h.hero].filter(k => !old.includes(k)) : (Object.keys(seen).length ? now[h.hero] : []); if (n.length) S.fresh[h.hero] = n; }
  S.freshAll = now;
}
function seeHero(c) { if (!S.fresh || !S.fresh[c] || S.heroSeen.has(c)) return; S.heroSeen.add(c); save({ nsSeen: { ...(S.cfg.nsSeen || {}), [c]: S.freshAll[c] } }); }
// A hero switch and its ability switches stay in step: the hero switch sets every ability, and the hero is on while at least one ability is on.
function setHero(h, on) { h.on = on; h.abilities.forEach(a => { a.on = on; }); }
function heroFollows(h) { if (!h || !h.abilities.length) return; const on = h.abilities.some(a => a.on); if (on !== h.on) { h.on = on; api.toggle({ hero: h.hero, on }); } }
function syncPlan() {                                   // older versions kept the two apart (hero off, abilities still on): make them agree once
  const fix = S.plan.heroes.filter(h => h.abilities.length && h.on !== h.abilities.some(a => a.on)); if (!fix.length) return;
  fix.forEach(h => setHero(h, false)); api.toggle({ heroes: fix.map(h => h.hero), on: false, withAbilities: true });
}
function setPlan(p, status) { if (p) { S.plan = p; syncPlan(); markNew(); } if (status) S.status = status; renderAll(); }

// ---- actions
let scanning = false;
async function scan() {
  scanning = true; $('#btn-refresh').classList.add('spin');
  try { const r = await ok(api.scan()); if (r && r.cancelled) return; setPlan(r.plan, r.status); }
  catch (e) { pushLog('Scan failed: ' + e.message, 'err'); toast('Scan failed'); }
  finally { scanning = false; $('#btn-refresh').classList.remove('spin'); }
}
async function refresh() {
  const r = await api.refresh();
  if (r && r.state === 'build') return toast('A build is running - Scan only stops scans');
  if (r && r.state === 'other') return toast((r.by || 'Another task') + ' is busy');
  if (S.busy) return;
  return scan();
}
async function run() {
  if (S.busy) return; setBusy(true); showStop(true); $('#build-label').textContent = 'Building...';
  try { const r = await ok(api.build()); if (r.status) { S.status = r.status; renderStatus(); }
    toast(r.ok ? 'Installed' : (r.cancelled ? 'Cancelled' : 'Not installed - see the log')); }
  catch (e) { pushLog('Build failed: ' + e.message, 'err'); toast('Failed - see the log'); }
  finally { $('#build-label').textContent = 'Build mod'; showStop(false); setBusy(false); }
}
$('#btn-refresh').onclick = refresh; $('#btn-build').onclick = () => run();
$('#btn-mods').onclick = () => api.openMods();
$('#out-name').addEventListener('change', e => { const v = e.target.value.trim(); if (/_\d+_P$/.test(v)) save({ nsModName: v }); else { toast('The name must end with _9999999_P'); e.target.value = S.cfg.nsModName; } });
$('#btn-uninstall').onclick = async () => { if (!await AppModal.confirm('Remove the No Shake mod?', 'It is removed from the game\'s ~mods folder. You can build it again any time.', 'Remove', true)) return; const r = await api.uninstall(); if (r && (r.error || r.ok === false)) pushLog('Remove failed: ' + (r.error || ''), 'err'); else { toast('Removed'); S.status = { kind: 'never', text: 'No mod built yet.' }; renderStatus(); } };
$('#btn-copy').onclick = () => { copyText(S.log.join('\n'), $('#btn-copy')).then(ok => toast(ok ? 'Log copied' : 'Could not copy the log')); };
document.addEventListener('keydown', e => { if (!(e.ctrlKey || e.metaKey)) return; const k = e.key.toLowerCase(); if (k === 'b') { e.preventDefault(); if (!$('#btn-build').disabled) run(); } else if (k === 'r') { e.preventDefault(); refresh(); } });

$('#heroes').addEventListener('click', e => {
  const sw = e.target.closest('[data-hsw]'); if (sw) { const h = S.plan.heroes.find(x => x.hero === sw.dataset.hsw); setHero(h, sw.checked); api.toggle({ hero: h.hero, on: h.on, allHeroAbilities: { hero: h.hero, on: h.on } }); renderHeroes(); renderPlan(); renderSummary(); return; }
  const r = e.target.closest('.hero'); if (r) { S.hero = r.dataset.hero; renderHeroes(); renderPlan(); seeHero(S.hero); setTimeout(renderHeroes, 0); }
});
const setKeep = (p) => { api.toggle(p); };
// every ability that has a CameraInterp is on by itself: that is the whole hero, so the list says "All abilities" (the abilities the game adds later follow, as with the hero switch)
const allOwn = h => { const l = h.abilities.filter(a => a.counts && a.counts.interp); return l.length > 0 && l.every(a => a.zeroOwn); };
function promoteHero(h) { if (h.zeroInterp || !allOwn(h)) return; h.zeroInterp = true; for (const a of h.abilities) { a.zeroOwn = false; a.zeroInterp = true; } setKeep({ interpHero: h.hero, keep: true }); }
$('#plan').addEventListener('click', e => {
  const kc = e.target.closest('[data-keep]'); if (kc) { const h0 = S.plan.heroes.find(h => h.abilities.some(x => x.key === kc.dataset.keep)); const a = h0.abilities.find(x => x.key === kc.dataset.keep);
    if (h0.zeroInterp && !a.zeroOwn) { h0.zeroInterp = false; for (const x of h0.abilities) { x.zeroOwn = !!(x.counts && x.counts.interp) && x !== a; x.zeroInterp = x.zeroOwn; } setKeep({ interpHeroExcept: { hero: h0.hero, except: a.key } }); renderAll(); return; }
    a.zeroOwn = !a.zeroOwn; a.zeroInterp = a.zeroOwn; setKeep({ interpAbility: a.key, keep: a.zeroOwn }); promoteHero(h0); renderAll(); return; }
  const kh = e.target.closest('[data-keephero]'); if (kh) { const h = S.plan.heroes.find(x => x.hero === kh.dataset.keephero); h.zeroInterp = !h.zeroInterp; for (const a of h.abilities) { a.zeroOwn = false; a.zeroInterp = h.zeroInterp; } setKeep({ interpHero: h.hero, keep: h.zeroInterp }); renderAll(); return; }
  const sw = e.target.closest('[data-asw]'); if (sw) { const a = S.plan.heroes.flatMap(h => h.abilities).find(x => x.key === sw.dataset.asw); a.on = sw.checked; api.toggle({ ability: a.key, on: a.on }); heroFollows(S.plan.heroes.find(h => h.abilities.includes(a))); renderHeroes(); renderPlan(); renderSummary(); return; }
  if (e.target.closest('[data-more]')) { const row = e.target.closest('.ab'); row.classList.toggle('open'); const k = row.dataset.ab; row.classList.contains('open') ? S.open.add(k) : S.open.delete(k); return; }
  const all = e.target.closest('[data-all]'); if (all) {
    const [v, title] = all.dataset.all.split(':'); const on = v === '1'; const h = S.plan.heroes.find(x => x.hero === S.hero); const gas = /Team/.test(title);
    for (const a of h.abilities.filter(x => !!x.gas === gas)) { a.on = on; api.toggle({ ability: a.key, on }); } heroFollows(h); renderHeroes(); renderPlan(); renderSummary();
  }
});
const paintInterp = () => $('#opt-interp').classList.toggle('on', !interpOn());   // on = keep the game's CameraInterp
$('#opt-interp').addEventListener('click', async () => { await save({ nsInterp: !interpOn() }); paintInterp(); renderAll(); const st = await api.state(); if (st && st.status) { S.status = st.status; renderStatus(); } });

api.onTask(m => {
  if (m.type === 'log') pushLog(m.line, m.level || '');
  else if (m.type === 'progress') { $('#bar-fill').style.width = (m.total ? Math.round(100 * m.done / m.total) : 0) + '%'; $('#progress-label').textContent = m.total ? `${m.done}/${m.total}` : (m.label || ''); $('#progress').hidden = false; if (!S.busy) setBusy(true); }
  else if (m.type === 'plan') setPlan(m.plan, m.status);
  else if (m.type === 'done') { if (m.result && m.result.status) { S.status = m.result.status; } setBusy(false); renderAll(); }
});

async function reloadCfg() { S.cfg = await api.getSettings(); S.env = await api.env(); applyAccent(S.cfg.accent); $('#out-name').value = S.cfg.nsModName; paintKeep(); paintInterp(); const st = await api.state(); if (st && !st.error) { S.status = st.status; } renderAll(); }
api.onSettings(() => { reloadCfg(); });
(async function init() {
  S.cfg = await api.getSettings(); S.env = await api.env(); applyAccent(S.cfg.accent); $('#out-name').value = S.cfg.nsModName; paintKeep();
  setLogH(S.cfg.logHeight || 170); initSplitter(); paintInterp();
  const st = await api.state(); if (st && !st.error) setPlan(st.plan, st.status); else renderAll();
  if (!S.env.exeFound || !S.env.gameFound || !S.env.usmapFound) pushLog('rivals-cli, the game folder or the .usmap is missing - set them in Settings (left sidebar).', 'warn');
  else if (!S.plan && S.cfg.nsAutoRun) scan();
  else if (!S.plan) pushLog('Press Scan to read the game (Settings > No Shake > Run automatically on start is off).', 'dim');
})();
document.getElementById('btn-stop').addEventListener('click', () => { api.cancel(); pushLog('Cancelling after the current step...', 'warn'); });

$('#keep-hero').addEventListener('change', renderKeep);
$('#keep-add').addEventListener('click', () => {
  const h = S.plan && S.plan.heroes.find(x => x.hero === $('#keep-hero').value); if (!h) return; const v = $('#keep-ab').value;
  if (v === '*') { h.zeroInterp = true; for (const a of h.abilities) { a.zeroOwn = false; a.zeroInterp = true; } setKeep({ interpHero: h.hero, keep: true }); }
  else { const a = h.abilities.find(x => x.key === v); if (!a) return; a.zeroOwn = a.zeroInterp = true; setKeep({ interpAbility: a.key, keep: true }); promoteHero(h); }
  S.hero = h.hero; renderAll(); refreshStatusSoon();
});
$('#keep-list').addEventListener('click', e => {
  const u = e.target.closest('[data-unkeep]'), uh = e.target.closest('[data-unkeep-hero]');
  if (u) { const a = S.plan.heroes.flatMap(h => h.abilities).find(x => x.key === u.dataset.unkeep); a.zeroOwn = false; const h = S.plan.heroes.find(x => x.abilities.includes(a)); a.zeroInterp = !!h.zeroInterp; setKeep({ interpAbility: a.key, keep: false }); }
  else if (uh) { const h = S.plan.heroes.find(x => x.hero === uh.dataset.unkeepHero); h.zeroInterp = false; for (const a of h.abilities) { a.zeroOwn = false; a.zeroInterp = false; } setKeep({ interpHero: h.hero, keep: false }); }
  else return; renderAll(); refreshStatusSoon();
});
async function refreshStatusSoon() { const st = await api.state(); if (st && st.status) { S.status = st.status; renderStatus(); } }

try { api.onTask(e => { if (e && e.type === 'build-state') showStop(e.on); }); } catch (e) { /* no event channel */ }
function setShown(on) {                                         // the heroes the list shows (search + role filter); all of them when neither is set
  if (!S.plan) return; const q = (S.q || '').trim().toLowerCase();
  const list = S.plan.heroes.filter(h => Roles.passes(h.hero) && (!q || h.hero.includes(q) || h.name.toLowerCase().includes(q))); if (!list.length) return;
  list.forEach(h => setHero(h, on)); api.toggle({ heroes: list.map(h => h.hero), on, withAbilities: true });
  renderHeroes(); renderPlan(); renderSummary();
}
Roles.bar($('#rolebar'), { mode: 'filter', onPick: () => renderHeroes() });      // a role button only shows that role's heroes (click again for all)
Roles.load(api, () => { if (S.plan) renderHeroes(); });
$('#hero-all').addEventListener('click', () => setShown(true)); $('#hero-none').addEventListener('click', () => setShown(false));
$('#hero-search').addEventListener('input', e => { S.q = e.target.value; renderHeroes(); });
$('#hero-search').addEventListener('keydown', e => { if (e.key === 'Escape') { e.target.value = ''; S.q = ''; renderHeroes(); } });
