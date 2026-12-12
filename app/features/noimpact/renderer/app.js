'use strict';
const showStop = on => { const b = document.getElementById('btn-stop'); if (b) b.hidden = !on; };
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const ICON = {
  warn: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>',
  err: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M15 9l-6 6M9 9l6 6"/></svg>',
  info: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/></svg>',
  chev: '<svg class="chv" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 1.5 6.5 5 3 8.5"/></svg>'
};
const PRESETS = [['White', '#ffffff'], ['Lime', '#c6f135'], ['Cyan', '#22d3ee'], ['Sky', '#4c9aff'], ['Violet', '#a78bfa'], ['Pink', '#f472b6'], ['Red', '#ff5d5d'], ['Orange', '#ff9f43'], ['Amber', '#fbbf24'], ['Emerald', '#34d399'], ['Silver', '#e5e7eb']];
const PAGE = 300;

const S = { cfg: {}, env: {}, cands: [], selected: new Set(), nav: { kind: 'all', id: null }, open: { heroes: true, unnamed: true, other: true }, status: 'all', q: '', limit: PAGE, scanning: false, busy: false, scanned: false,
  log: [], buildProblems: [], view: 'plan', scanErr: '', progress: null, last: null };

const ok = async p => { const r = await p; if (r && r.error) throw new Error(r.error); return r; };
const save = patch => { Object.assign(S.cfg, patch); return api.setSettings(patch); };
function toast(msg, ms = 2400) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }

// ------------------------------------------------------------------ accent (same as the skin swapper)
function applyAccent(hex, persist = true) {
  if (!/^#[0-9a-f]{6}$/i.test(hex)) return false;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex.toLowerCase()); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
  if (persist) save({ accent: hex.toLowerCase() });
  return true;
}

// ------------------------------------------------------------------ log / problems
function pushLog(line, level = '') {
  S.log.push(line);
  if (level === 'err' || level === 'warn') S.buildProblems.push({ level: level === 'err' ? 'error' : 'warn', text: line });
  const el = document.createElement('div'); el.className = 'll ' + level;
  el.innerHTML = `<span class="n">${S.log.length}</span><span>${esc(line)}</span>`;
  const box = $('#log'); const stick = box.scrollTop + box.clientHeight >= box.scrollHeight - 40;
  box.appendChild(el); if (stick) box.scrollTop = box.scrollHeight; renderProblems();
}
function clearLog() { S.log = []; S.buildProblems = []; $('#log').innerHTML = ''; renderProblems(); }
const allProblems = () => [...checks().filter(c => c.level !== 'info'), ...S.buildProblems];
function renderProblems() {
  const p = allProblems(), errs = p.filter(x => x.level === 'error').length, b = $('#prob-badge');
  b.hidden = !p.length; b.textContent = p.length; b.classList.toggle('err', errs > 0);
  $('#problems').innerHTML = p.length ? p.map(x => `<div class="prob ${x.level}">${x.level === 'error' ? ICON.err : ICON.warn}<span>${esc(x.text)}</span></div>`).join('') : '<div class="nothing">No problems.</div>';
}

// ------------------------------------------------------------------ derived data
const heroName = id => (S.cands.find(c => c.hero === id) || {}).heroName || ('Hero ' + id);
const isSel = c => S.selected.has(c.key) && !c.missing;
/** ability effects per hero (named and unnamed heroes are listed separately) */
function heroStats() {
  const m = new Map();
  for (const c of S.cands) {
    if (c.group !== 'ability') continue;
    const h = m.get(c.hero) || { id: c.hero, name: c.heroName, named: c.named, total: 0, sel: 0, isNew: 0 }; h.total++; if (isSel(c)) h.sel++; if (c.isNew) h.isNew++; m.set(c.hero, h);
  }
  return [...m.values()].sort((a, b) => a.id.localeCompare(b.id));
}
/** non-ability effects per category (MVP, Lobby, Emote, Chronovium, ...) */
function catStats() {
  const m = new Map();
  for (const c of S.cands) {
    if (c.group !== 'other') continue;
    const x = m.get(c.cat) || { id: c.cat, total: 0, sel: 0, isNew: 0 }; x.total++; if (isSel(c)) x.sel++; if (c.isNew) x.isNew++; m.set(c.cat, x);
  }
  return [...m.values()].sort((a, b) => a.id.localeCompare(b.id));
}
const sum = arr => arr.reduce((n, x) => ({ sel: n.sel + x.sel, total: n.total + x.total, isNew: n.isNew + x.isNew }), { sel: 0, total: 0, isNew: 0 });
function counts() {
  let sel = 0, isNew = 0, missing = 0, newSel = 0, abSel = 0, abTotal = 0, otSel = 0, otTotal = 0;
  for (const c of S.cands) {
    const s = S.selected.has(c.key); if (s && !c.missing) sel++;
    if (c.isNew) { isNew++; if (s) newSel++; } if (c.missing && s) missing++;
    if (c.group === 'ability') { abTotal++; if (s && !c.missing) abSel++; } else { otTotal++; if (s && !c.missing) otSel++; }
  }
  return { sel, isNew, missing, total: S.cands.length, newSel, abSel, abTotal, otSel, otTotal };
}
function inNav(c) {
  const n = S.nav;
  if (n.kind === 'hero') return c.group === 'ability' && c.hero === n.id;
  if (n.kind === 'cat') return c.group === 'other' && c.cat === n.id;
  return true;
}
function filtered() {
  const q = S.q.trim().toLowerCase();
  return S.cands.filter(c => {
    if (!inNav(c)) return false;
    const s = S.selected.has(c.key);
    if (S.status === 'sel' && !s) return false; if (S.status === 'off' && s) return false;
    if (S.status === 'new' && !c.isNew) return false; if (S.status === 'missing' && !c.missing) return false;
    return !q || c.path.toLowerCase().includes(q) || (c.heroName || '').toLowerCase().includes(q);
  });
}
function checks() {
  const out = [], e = S.env, n = counts();
  if (!e.exeFound) out.push({ level: 'error', text: 'rivals-cli.exe not found. Set the Rivals Toolkit folder in Settings.' });
  if (e.exeFound && !e.gameFound) out.push({ level: 'error', text: 'Game folder not found. Open the Rivals Toolkit once to save it, or set it in Settings.' });
  if (e.exeFound && !e.usmapFound) out.push({ level: 'warn', text: 'No .usmap mappings file found. Set it in the Toolkit or Settings; editing needs it.' });
  if (!/_\d+_P$/.test(S.cfg.modName || '')) out.push({ level: 'error', text: 'The mod name must end with _9999999_P so the game loads it.' });
  if (S.scanned && n.sel === 0) out.push({ level: 'warn', text: 'Nothing is selected.' });
  if (n.missing) out.push({ level: 'warn', text: `${n.missing} selected effect(s) no longer exist in the game and will be skipped.` });
  if (n.isNew) out.push({ level: 'info', text: `${n.isNew} new hit effect(s) since you last reviewed. Filter by "New" to look at them.` });
  return out;
}

// ------------------------------------------------------------------ render
function accSection(key, title, items, rowFn) {
  const t = sum(items), open = S.open[key] !== false;
  return `<button class="acc ${open ? 'open' : ''}" data-acc="${key}">${ICON.chev}<span>${title}</span><span class="cnt ${t.sel ? 'some' : ''}">${t.sel}/${t.total}</span></button>` +
    `<div class="acc-body ${open ? '' : 'closed'}"><div>${items.map(rowFn).join('')}</div></div>`;
}
function renderTree() {
  const t = $('#tree');
  if (S.scanning) { t.innerHTML = '<div class="loading-row">Reading the game files…</div>'; return; }
  if (!S.cands.length) { t.innerHTML = ''; return; }
  const n = counts(), nav = S.nav, on = (k, id) => nav.kind === k && nav.id === id;
  const heroRow = h => `<div class="hero ${on('hero', h.id) ? 'open active' : ''}" data-nav="hero" data-id="${h.id}"><span class="id">${h.id}</span><span class="nm">${esc(h.name)}</span>${Roles.tag(h.id)}${h.isNew ? '<span class="newtag" title="New effects">NEW</span>' : ''}<span class="cnt ${h.sel ? 'some' : ''}">${h.sel}/${h.total}</span></div>`;
  const catRow = c => `<div class="hero cat ${on('cat', c.id) ? 'open active' : ''}" data-nav="cat" data-id="${esc(c.id)}"><span class="nm">${esc(c.id)}</span>${c.isNew ? '<span class="newtag" title="New effects">NEW</span>' : ''}<span class="cnt ${c.sel ? 'some' : ''}">${c.sel}/${c.total}</span></div>`;
  const q = (S.q || '').trim().toLowerCase(), hit = (id, name) => !q || String(id).toLowerCase().includes(q) || String(name || '').toLowerCase().includes(q);
  const heroes = heroStats(), named = heroes.filter(h => h.named && Roles.passes(h.id) && hit(h.id, h.name)), unnamed = heroes.filter(h => !h.named && Roles.passes(h.id) && hit(h.id, h.name)), cats = Roles.filter ? [] : catStats().filter(c => hit(c.id, c.id));
  let html = (q || Roles.filter) ? '' : `<div class="hero ${nav.kind === 'all' ? 'open active' : ''}" data-nav="all"><span class="nm">All assets</span><span class="cnt ${n.sel ? 'some' : ''}">${n.sel}/${n.total}</span></div>`;
  if (named.length) html += accSection('heroes', `Heroes · ${named.length}`, named, heroRow);
  if (unnamed.length) html += accSection('unnamed', `Unnamed heroes · ${unnamed.length}`, unnamed, heroRow);
  if (cats.length) html += accSection('other', 'Non-ability assets', cats, catRow);
  if (q && !named.length && !unnamed.length && !cats.length) html = '<div class="nomatch">No hero matches.</div>';
  t.innerHTML = html;
}
function renderChips() {
  const n = counts(), opts = [['all', 'All', n.total], ['sel', 'Selected', n.sel], ['off', 'Not selected', S.cands.filter(c => !S.selected.has(c.key)).length]];
  if (n.isNew) opts.push(['new', 'New', n.isNew]);
  if (S.cands.some(c => c.missing)) opts.push(['missing', 'Gone', S.cands.filter(c => c.missing).length]);
  $('#fx-chips').innerHTML = opts.map(([k, l, c]) => `<button class="fc ${S.status === k ? 'on' : ''}" data-status="${k}">${l}<span class="n">${c}</span></button>`).join('');
}
function descOf(p) { const m = /\/Characters\/(.*)\/[^/]+$/i.exec(p.replace(/\\/g, '/')); return m ? m[1] : p; }
function navTitle() {
  const n = S.nav;
  if (n.kind === 'hero') return esc(heroName(n.id));
  if (n.kind === 'cat') return 'Non-ability · ' + esc(n.id);
  return 'All assets';
}
function renderList() {
  const card = $('#plan-card'), empty = $('#empty'), title = $('#plan-title'), tools = $('#fx-tools');
  const e = S.env;
  if (!e.exeFound) { title.textContent = 'rivals-cli.exe not found'; tools.hidden = true; card.hidden = true; empty.innerHTML = 'Point the app at your <b>Rivals Toolkit folder</b> (the one containing <b>rivals-cli.exe</b>).<br><br>Open <b>Settings</b> in the left sidebar.'; return; }
  if (S.scanning) { title.textContent = 'Scanning the game…'; tools.hidden = true; card.hidden = true; empty.textContent = 'Listing every Niagara system the game ships. This can take a minute.'; return; }
  if (S.scanErr) { title.textContent = 'Scan failed'; tools.hidden = true; card.hidden = true; empty.innerHTML = esc(S.scanErr) + '<br><br>Check <b>Settings</b> in the left sidebar, then press <b>Scan</b>.'; return; }
  if (!S.scanned) { title.textContent = 'Press Scan to list hit effects'; tools.hidden = true; card.hidden = true; empty.innerHTML = 'Nothing runs by itself (Settings &gt; No Impact &gt; Run automatically on start).<br><br><button class="btn primary" id="empty-scan">Scan</button>'; return; }
  empty.textContent = ''; tools.hidden = false;
  const rows = filtered(), selShown = rows.filter(isSel).length;
  title.innerHTML = `${navTitle()} <span class="mono muted" style="font-size:13px;font-weight:500">${selShown} of ${rows.length} selected</span>`;
  renderChips(); card.hidden = false;
  const shown = rows.slice(0, S.limit);
  const grp = g => rows.filter(c => c.group === g), secHead = (g, label) => { const a = grp(g); return `<div class="prow sec ${g}"><span>${label}</span><span><b>${a.filter(isSel).length}</b> / ${a.length}</span></div>`; };
  let html = `<div class="prow head fx"><span>Use</span><span>Effect</span><span>Where</span><span class="r">Result</span></div>`, last = '';
  for (const c of shown) {
    if (S.nav.kind === 'all' && c.group !== last) { html += secHead(c.group, c.group === 'ability' ? 'Ability assets' : 'Non-ability assets (MVP, Lobby, Emote, Chronovium…)'); last = c.group; }
    const on = S.selected.has(c.key), res = c.missing ? '<span class="chip err">Gone</span>' : on ? '<span class="chip replace">Disable</span>' : '<span class="chip">Off</span>';
    const where = c.group === 'other' ? esc(c.cat) : esc(c.area) + (c.cb ? ' CB' : '');
    const desc = (c.group === 'other' ? esc(c.heroName) + ' · ' : '') + esc(descOf(c.path));
    html += `<div class="prow fx ${on ? '' : 'off'}" data-key="${esc(c.key)}"><span><button class="tog ${on ? 'on' : ''}" data-tog="${esc(c.key)}"></button></span><span><div class="t">${abiOf(c)}${esc(c.name)}</div><div class="d">${desc}</div></span><span><span class="chip">${where}</span>${c.isNew ? ' <span class="chip new">New</span>' : ''}</span><span class="r">${res}</span></div>`;
  }
  if (!shown.length) html += '<div class="prow fx"><span></span><span class="muted">Nothing matches this filter.</span><span></span><span></span></div>';
  if (rows.length > shown.length) html += `<div class="more"><button class="btn sm" id="btn-more">Show ${Math.min(PAGE, rows.length - shown.length)} more (${rows.length - shown.length} hidden)</button></div>`;
  card.innerHTML = html;
}
function abiOf(c) { if (c.group !== 'ability') return ''; const m = /\/(\d{6})\//.exec(c.path) || /NS_(\d{6})_/i.exec(c.path); return m ? `<span class="abi" data-abi="${m[1]}"></span>` : '';  }
function renderRight() {
  const n = counts(), cfg = S.cfg;
  $('#summary').innerHTML = [['Selected', n.sel, true], ['Abilities', `${n.abSel}/${n.abTotal}`], ['Other effects', `${n.otSel}/${n.otTotal}`], ['In your original mod', S.cands.filter(c => c.preset && !c.missing).length], ['New since review', n.isNew], ['No longer in game', S.cands.filter(c => c.missing).length]]
    .filter(([l, v], i) => i < 3 || +v > 0)
    .map(([l, v, hl]) => `<div class="sumrow ${hl ? 'hl' : ''}"><span class="muted">${l}</span><b>${v}</b></div>`).join('') +
    (n.isNew ? '<div><button class="btn sm" id="btn-review">Mark new as reviewed</button></div>' : '');
  const c = checks(), errs = c.filter(x => x.level === 'error').length, warns = c.filter(x => x.level === 'warn').length;
  $('#check-chips').innerHTML = `<span class="cc ${errs ? 'err' : ''}">${errs} error${errs === 1 ? '' : 's'}</span><span class="cc ${warns ? 'warn' : ''}">${warns} warning${warns === 1 ? '' : 's'}</span>`;
  const order = { error: 0, warn: 1, info: 2 };
  $('#check-list').innerHTML = [...c].sort((a, b) => order[a.level] - order[b.level]).map(x => `<div class="ck ${x.level}">${x.level === 'error' ? ICON.err : x.level === 'warn' ? ICON.warn : ICON.info}<span>${esc(x.text)}</span></div>`).join('');
}
function renderBar() {
  const n = counts();
  $('#crumb-new').textContent = S.scanned ? `${n.sel} effect${n.sel === 1 ? '' : 's'} will be disabled` : '';
  const cv = document.querySelector('.crumbs .chev'); if (cv) cv.style.display = S.scanned ? '' : 'none';
  const b = $('#btn-build'); b.disabled = !S.busy && !canBuild(); b.classList.toggle('primary', !S.busy);
  $('#build-label').textContent = S.busy ? 'Cancel' : 'Build mod';
  $('#btn-refresh').classList.toggle('spin', S.scanning); $('#btn-mods').disabled = !S.env.modsDir;
  const p = $('#progress'); p.hidden = !S.progress;
  if (S.progress) { $('#bar-fill').style.width = (S.progress.total ? 100 * S.progress.done / S.progress.total : 0) + '%'; $('#progress-label').textContent = `${S.progress.done}/${S.progress.total}`; }
  $('#vanilla-path').textContent = S.env.gameRoot || ''; $('#vanilla-path').title = S.env.gameRoot || '';
}
function canBuild() { return !S.busy && !S.scanning && S.scanned && S.env.exeFound && S.env.gameFound && counts().sel > 0 && /_\d+_P$/.test(S.cfg.modName || ''); }
function renderAll() { renderTree(); renderList(); renderRight(); renderBar(); renderProblems(); }

// ------------------------------------------------------------------ selection persistence
let saveTimer = 0;
function persistSelection() { clearTimeout(saveTimer); saveTimer = setTimeout(() => api.saveProfile({ selected: [...S.selected] }), 400); }
function applySelection(onKeys, offKeys = []) { for (const k of onKeys) S.selected.add(k); for (const k of offKeys) S.selected.delete(k); persistSelection(); renderTree(); renderList(); renderRight(); renderBar(); renderProblems(); }
function setSelected(keys, on) { on ? applySelection(keys) : applySelection([], keys); }
/** the Select menu: everything shown, abilities only (non-ability ones in view are switched off), or clear */
function openSelectMenu(anchor) {
  const pop = $('#sel-pop'); if (!pop.hidden) { pop.hidden = true; return; }
  const rows = filtered().filter(c => !c.missing), ab = rows.filter(c => c.group === 'ability').length;
  pop.innerHTML = `<div class="mi" data-sel="all"><span>Select all shown</span><small>${rows.length} effect${rows.length === 1 ? '' : 's'} in this view</small></div>` +
    `<div class="mi" data-sel="abilities"><span>Select ability assets only</span><small>${ab} ability effect${ab === 1 ? '' : 's'} on; non-ability ones in this view off</small></div>`;
  const r = anchor.getBoundingClientRect(); pop.style.left = r.left + 'px'; pop.style.top = r.bottom + 4 + 'px'; pop.hidden = false;
}
function selectAction(a) {
  $('#sel-pop').hidden = true;
  const all = filtered(), rows = all.filter(c => !c.missing);
  if (a === 'all') applySelection(rows.map(c => c.key));
  else if (a === 'abilities') applySelection(rows.filter(c => c.group === 'ability').map(c => c.key), all.filter(c => c.group !== 'ability').map(c => c.key));
  else if (a === 'clear') applySelection([], all.map(c => c.key));
}

// ---- resizable log panel
const LOG_MIN = 70, LOG_DEFAULT = 188;
function setLogHeight(h, persist) {
  const max = Math.max(140, window.innerHeight - 260); h = Math.round(Math.min(Math.max(h, LOG_MIN), max));
  document.documentElement.style.setProperty('--log-h', h + 'px'); if (persist) save({ logHeight: h }); return h;
}
function initSplitter() {
  const sp = $('#splitter'); let startY = 0, startH = 0, drag = false;
  sp.addEventListener('pointerdown', e => { drag = true; startY = e.clientY; startH = $('#bottom').offsetHeight; sp.setPointerCapture(e.pointerId); document.body.classList.add('resizing'); e.preventDefault(); });
  sp.addEventListener('pointermove', e => { if (drag) setLogHeight(startH + (startY - e.clientY), false); });
  const end = e => { if (!drag) return; drag = false; document.body.classList.remove('resizing'); save({ logHeight: $('#bottom').offsetHeight }); };
  sp.addEventListener('pointerup', end); sp.addEventListener('pointercancel', end);
  sp.addEventListener('dblclick', () => setLogHeight(LOG_DEFAULT, true));
  window.addEventListener('resize', () => setLogHeight($('#bottom').offsetHeight, false));
}

// ------------------------------------------------------------------ actions
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function scan() {
  if (S.busy || S.scanning) return;
  S.scanning = true; S.scanErr = ''; S.env = await api.env(); renderAll();
  try {
    const r = await ok(api.scan());
    if (r && r.cancelled) { pushLog('Scan stopped', 'dim'); }
    else { S.cands = r.candidates; S.scanned = true; S.limit = PAGE; if (!S.cands.some(inNav)) S.nav = { kind: 'all', id: null }; }
  } catch (e) { S.scanErr = e.message; S.scanned = false; pushLog('ERROR: ' + e.message, 'err'); }
  S.scanning = false; renderAll();
}
async function refresh() {
  const r = await api.refresh();
  if (r && r.state === 'build') return toast('A build is running - Scan only stops scans');
  if (r && r.state === 'other') return toast((r.by || 'Another task') + ' is busy');
  if (S.scanning) { for (let i = 0; i < 120 && S.scanning; i++) await sleep(50); }
  return scan();
}
async function build() {
  if (S.busy) { api.cancel(); pushLog('Cancelling after the current step…', 'warn'); return; }
  if (!canBuild()) return;
  const n = counts();
  const go = await modal('Build the mod?', `This disables <b>${n.sel}</b> effect${n.sel === 1 ? '' : 's'} from the game's <b>current</b> files and installs <span class="mono">${esc(S.cfg.modName)}</span>. An existing mod with that name is replaced only after the new one built and passed its checks${S.cfg.keepBackup ? ' (a backup is kept)' : ''}. Close Marvel Rivals first.`, [['Cancel', false], ['Build', true, 'primary']]);
  if (!go) return;
  S.busy = true; showStop(true); S.progress = { done: 0, total: 0 }; S.last = null; clearLog(); switchTab('log'); renderBar();
  try { const r = await ok(api.build([...S.selected])); S.last = r; toast(r.cancelled ? 'Build cancelled' : r.ok ? 'Mod installed' : 'Build finished with problems', 3200); if (!r.ok && !r.cancelled) switchTab('problems'); }
  catch (e) { pushLog('ERROR: ' + e.message, 'err'); toast('Build failed'); switchTab('problems'); }
  S.busy = false; showStop(false); S.progress = null; renderAll();
}
async function importKeys(res, label) {
  if (!res || res.error) { if (res && res.error) toast(res.error); return; }
  const mode = await modal('Import selection', `Found <b>${res.keys.length}</b> package(s) in ${esc(label)}. Replace your current selection, or add them to it?`, [['Cancel', false], ['Add', 'add'], ['Replace', 'replace', 'primary']]);
  if (!mode) return;
  if (mode === 'replace') S.selected = new Set(res.keys); else res.keys.forEach(k => S.selected.add(k));
  persistSelection(); await rebuildCands(); toast(`Selection now has ${S.selected.size} package(s)`);
}
async function rebuildCands() { await api.saveProfile({ selected: [...S.selected] }); const r = await ok(api.rebuildCandidates(S.cfg.keywords, S.cfg.nonAbility)); S.cands = r.candidates; renderAll(); }

// ------------------------------------------------------------------ selection tools / tabs / modal
async function act(a) {
  switch (a) {
    case 'impFolder': { const r = await api.importFolder(); return r && importKeys(r, r.folder); }
    case 'impFile': { const r = await api.importProfile(); return r && importKeys(r, 'the file'); }
    case 'expFile': { const p = await api.exportProfile([...S.selected]); if (p) toast('Exported'); return; }
    case 'reset': { if (await modal('Reset selection', `Go back to the ${S.cfg.presetCount} effects of your original working mod?`, [['Cancel', false], ['Reset', true, 'primary']])) { const r = await api.resetPreset(); S.selected = new Set(r.selected); await rebuildCands(); } return; }
  }
}
async function openMods() { if (!(await api.openMods())) toast('Mods folder not found'); }
function modal(title, html, buttons = [['OK', true]]) {
  return new Promise(res => {
    const m = $('#modal'); m.hidden = false;
    m.innerHTML = `<div class="box"><h3>${esc(title)}</h3><p>${html}</p><div class="row">${buttons.map((b, i) => `<button class="btn ${b[2] || ''}" data-i="${i}">${esc(b[0])}</button>`).join('')}</div></div>`;
    const done = v => { m.hidden = true; m.innerHTML = ''; res(v); };
    m.onclick = ev => { const b = ev.target.closest('[data-i]'); if (b) done(buttons[+b.dataset.i][1]); else if (ev.target === m) done(false); };
  });
}
function switchTab(t) { $$('.tab').forEach(b => b.classList.toggle('active', b.dataset.tab === t)); $('#log').hidden = t !== 'log'; $('#problems').hidden = t !== 'problems'; }

const syncName = () => { const el = $('#out-name'); if (el && document.activeElement !== el) el.value = S.cfg.modName || ''; };
$('#out-name').addEventListener('change', async e => { const v = e.target.value.trim(); if (/_\d+_P$/.test(v)) { S.cfg = await api.setSettings({ modName: v }); renderAll(); } else { toast('The name must end with _9999999_P'); e.target.value = S.cfg.modName || ''; } });
async function onSettingsChanged(p) {
  const keys = Array.isArray(p) ? p : Object.keys(p || {});
  S.cfg = await api.getSettings(); applyAccent(S.cfg.accent, false); S.env = await api.env();
  if (keys.includes('niPresetAt')) { const pr = await api.getProfile(); S.selected = new Set(pr.selected || []); }
  if (S.scanned && (!keys.length || keys.includes('keywords') || keys.includes('nonAbility') || keys.includes('niOther'))) { try { await rebuildCands(); return; } catch {} }
  if (!keys.length || ['gameRoot', 'cliDir', 'usmap'].some(k => keys.includes(k))) { if (!S.scanning && !S.busy) { S.scanned = false; S.cands = []; } }
  renderAll(); syncName();
}

// ------------------------------------------------------------------ events
document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if (!t.closest('#sel-pop') && !t.closest('#btn-select')) $('#sel-pop').hidden = true;
  if ((el = t.closest('#sel-pop [data-sel]'))) return selectAction(el.dataset.sel);
  if (t.closest('#btn-select')) return openSelectMenu($('#btn-select'));
  if ((el = t.closest('[data-selact]'))) return act(el.dataset.selact);
  if ((el = t.closest('[data-tog]'))) { const k = el.dataset.tog; setSelected([k], !S.selected.has(k)); return; }
  if ((el = t.closest('[data-acc]'))) { const k = el.dataset.acc; S.open[k] = S.open[k] === false; el.classList.toggle('open', S.open[k]); el.nextElementSibling.classList.toggle('closed', !S.open[k]); save({ navOpen: { ...S.open } }); return; }
  if ((el = t.closest('[data-nav]'))) { S.nav = { kind: el.dataset.nav, id: el.dataset.id || null }; S.limit = PAGE; renderTree(); renderList(); return; }
  if ((el = t.closest('[data-status]'))) { S.status = el.dataset.status; S.limit = PAGE; renderList(); return; }
  if ((el = t.closest('.tab'))) return switchTab(el.dataset.tab);
  switch (t.closest('button')?.id) {
    case 'btn-build': return build();
    case 'btn-clear': return selectAction('clear');
    case 'btn-refresh': case 'empty-scan': return refresh();
    case 'btn-mods': return openMods();
    case 'btn-more': S.limit += PAGE; return renderList();
    case 'btn-review': await api.markReviewed(); { const r = await ok(api.rebuildCandidates(S.cfg.keywords, S.cfg.nonAbility)); S.cands = r.candidates; } S.status = 'all'; renderAll(); return toast('Marked as reviewed');
    case 'btn-copy': copyText(S.log.join('\n'), $('#btn-copy')).then(ok => toast(ok ? 'Log copied' : 'Could not copy the log')); return;
  }
});
document.addEventListener('input', ev => {
  const id = ev.target.id;
  if (id === 'fx-search') { S.q = ev.target.value; S.limit = PAGE; renderList(); }
});
document.addEventListener('keydown', ev => {
  const k = ev.key.toLowerCase();
  if (ev.ctrlKey && k === 'b') { ev.preventDefault(); build(); }
  else if (ev.ctrlKey && k === 'r') { ev.preventDefault(); refresh(); }
  else if (k === 'escape') { $('#sel-pop').hidden = true; if (!$('#modal').hidden) $('#modal').hidden = true; }
});

// ------------------------------------------------------------------ boot
(async function init() {
  S.cfg = await api.getSettings(); applyAccent(S.cfg.accent, false); syncName();
  if (S.cfg.logOpen === false) $('#bottom').style.display = 'none';
  setLogHeight(S.cfg.logHeight || LOG_DEFAULT, false); initSplitter();
  S.open = { ...S.open, ...(S.cfg.navOpen || {}) };
  api.onTask(e => {
    if (e.type === 'log') pushLog(e.line, e.level || '');
    else if (e.type === 'progress') { S.progress = { done: e.done, total: e.total }; renderBar(); }
  });
  api.onSettings(onSettingsChanged);
  S.env = await api.env();
  const p = await api.getProfile(); S.selected = new Set(p.selected || []);
  pushLog('Ready. Your original mod (' + (S.cfg.presetCount || 559) + ' effects) is the starting selection.', 'dim');
  renderAll();
  if (S.env.exeFound && S.env.gameFound && S.cfg.niAuto) scan();
})();
document.getElementById('btn-stop').addEventListener('click', () => { api.cancel(); pushLog('Cancelling after the current step…', 'warn'); });

try { api.onTask(e => { if (e && e.type === 'build-state') showStop(e.on); }); } catch (e) { /* no event channel */ }
$('#hero-search').addEventListener('input', e => { S.q = e.target.value; renderTree(); });
$('#hero-search').addEventListener('keydown', e => { if (e.key === 'Escape') { e.target.value = ''; S.q = ''; renderTree(); } });

Roles.bar(document.getElementById('rolebar'), { mode: 'filter', onPick: () => renderTree() });
Roles.load(api, () => renderTree());
