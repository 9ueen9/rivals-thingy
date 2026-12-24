'use strict';
const showStop = on => { const b = document.getElementById('btn-stop'); if (b) b.hidden = !on; };
/* MR Swapper renderer. Talks to the main process only through window.api:
     main -> rivals-cli (takes the files out of the game, packs + installs the mod)  and  bridge.py -> mrswap.py (the swap engine). */
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const REPLACE_SKIN_OPTION = false;  // "Replace another skin": hidden for now (true shows it again); builds then always replace the default skin
const KEEP_BOTH_OPTION = false;     // "Keep both skins' sounds (test)": switched off for now
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

const ICON = {
  snd: '<svg width="14" height="12" viewBox="0 0 14 12" fill="currentColor"><rect x="0" y="4" width="1.6" height="4" rx=".8"/><rect x="3" y="1.5" width="1.6" height="9" rx=".8"/><rect x="6.2" y="0" width="1.6" height="12" rx=".8"/><rect x="9.4" y="2.5" width="1.6" height="7" rx=".8"/><rect x="12.4" y="4.5" width="1.6" height="3" rx=".8"/></svg>',
  warn: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>',
  err: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M15 9l-6 6M9 9l6 6"/></svg>',
  info: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/></svg>',
  chev: '<svg class="chv" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 1.5 6.5 5 3 8.5"/></svg>',
  down: '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 4.5 6 8l3.5-3.5"/></svg>'
};
const PRESETS = [
  ['White', '#ffffff'], ['Lime', '#c6f135'], ['Cyan', '#22d3ee'], ['Sky', '#4c9aff'], ['Violet', '#a78bfa'], ['Pink', '#f472b6'],
  ['Red', '#ff5d5d'], ['Orange', '#ff9f43'], ['Amber', '#fbbf24'], ['Emerald', '#34d399'], ['Silver', '#e5e7eb']
];
const SUFFIX = /_\d+_P$/;
const LOG_DEFAULT = 188;

/** Skin Swap lists only named heroes, and not Galacta */
const shown = h => !!h.name && !/^galacta$/i.test(h.name);
const S = {
  cfg: {}, env: {}, heroes: [], heroData: {}, open: new Set(), hero: null, skin: null, target: '001', sfx: 'same',
  parts: { child: true, show: true, like: true, soundTable: true, gas: true, anim: true, mvp: true, bg: true, lookState: true, lookRes: true, lookFiles: true, both: false },
  checks: [], busy: false, lastResult: null, log: [], buildProblems: [], view: 'plan', pyOk: false, pyError: '',
  nameTouched: false, showUnnamed: false, scanning: false, scanErr: '', logH: LOG_DEFAULT, logTall: false, prevLogH: LOG_DEFAULT
};

// ------------------------------------------------------------------ helpers
function pretty(n) {                      // "AQUA ARSENAL" -> "Aqua Arsenal"; leaves mixed-case names alone
  if (!n) return '';
  if (n !== n.toUpperCase()) return n;
  return n.toLowerCase().replace(/(^|[\s\-(:])([a-z])/g, (_m, a, b) => a + b.toUpperCase());
}
const heroName = c => (S.heroes.find(h => h.id === c) || {}).name || 'Hero';
const skinInfo = (c, s) => ((S.heroData[c] || {}).skins || []).find(x => x.id === s);
const skinName = (c, s) => s === '001' ? 'Default' : (pretty(skinInfo(c, s)?.name) || 'Skin ' + s);
// "the new look" sounds: the skin's own, or - for a recolor that has none - its parent's (what the game plays for it)
function sameSfx() {
  const c = S.hero, i = skinInfo(c, S.skin), hd = S.heroData[c] || {};
  const has = x => !!(x && (x.sounds || x.soundTable || x.gas || x.animSounds));
  if (has(i) || !i || !i.parent) return S.skin;
  const par = skinInfo(c, i.parent); return has(par) || (hd.soundSkins || []).includes(i.parent) ? i.parent : S.skin;
}
const hasSnd = x => !!(x && (x.sounds || x.soundTable || x.gas || x.animSounds));
const sameNoSnd = () => { const c = S.hero, same = sameSfx(); return !!(S.heroData[c] && skinInfo(c, S.skin) && !hasSnd(skinInfo(c, same)) && !((S.heroData[c].soundSkins || []).includes(same))); };   // neither the skin nor its parent has sounds: "same" is the default's own
const sfxOn = () => S.cfg.swSfxOn !== false && S.sfx !== 'default';          // the Sound switch (off = the skin keeps its own sounds)
const sfxEff = () => !sfxOn() ? 'default' : S.sfx === 'same' ? (sameNoSnd() ? 'default' : sameSfx()) : S.sfx;
const sfxSkin = () => sfxEff() === 'default' ? null : sfxEff();
const isDefaultTarget = () => S.target === '001';
const targetLabel = () => isDefaultTarget() ? 'The default skin' : `Skin ${S.target}`;
function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
const save = patch => { Object.assign(S.cfg, patch); return api.setSettings(patch); };
/** main-process handlers answer a failure with {error}; turn that back into an exception */
async function call(p) {
  const r = await p;
  if (r && typeof r === 'object' && !Array.isArray(r) && typeof r.error === 'string' && Object.keys(r).length === 1) throw new Error(r.error);
  return r;
}
const gameMode = () => S.cfg.source !== 'folder';
const envOk = () => !gameMode() || !!(S.env.exeFound && S.env.gameFound && S.env.usmapFound);
const srcReady = () => gameMode() ? envOk() : !!S.cfg.vanilla;
const canInstall = () => !!(S.env.exeFound && S.env.gameFound);
const wantsLoose = () => !!(S.cfg.keepLoose || !S.cfg.install);

// ------------------------------------------------------------------ accent
function applyAccent(hex, persist = true) {
  if (!/^#[0-9a-f]{6}$/i.test(hex)) return false;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b);
  const root = document.documentElement.style;
  root.setProperty('--accent', hex.toLowerCase());
  root.setProperty('--accent-rgb', `${r},${g},${b}`);
  root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');   // readable text/icon on top of the accent
  if (persist) save({ accent: hex.toLowerCase() });
  return true;
}

// ------------------------------------------------------------------ log + problems
function classify(line) {
  if (/^(!!|ERROR)|PROBLEM|CYCLE/.test(line)) return 'err';
  if (/\bnote:/.test(line)) return 'warn';
  if (/^(SFX|OK|check:)/.test(line)) return 'ok';
  if (/^Next:/.test(line)) return 'dim';
  return '';
}
function pushLog(line, level) {
  if (S.view !== -1) viewLog(-1);
  S.log.push(line); stageFromLog(line);
  const cls = level || classify(line);
  if (cls === 'err' || cls === 'warn') S.buildProblems.push({ level: cls === 'err' ? 'error' : 'warn', text: line.replace(/^!!\s*/, '').trim() });
  const el = document.createElement('div'); el.className = 'll ' + cls;
  el.innerHTML = `<span class="n">${S.log.length}</span><span>${esc(line)}</span>`;
  const box = $('#log'); const stick = box.scrollTop + box.clientHeight >= box.scrollHeight - 40;
  box.appendChild(el); if (stick) box.scrollTop = box.scrollHeight;
  renderProblems();
}
// earlier builds of this session: kept in the window's session storage (gone when the app closes), newest first, 20 at most
const PREV_KEY = 'swPrevLogs';
S.prev = (() => { try { return JSON.parse(sessionStorage.getItem(PREV_KEY)) || []; } catch { return []; } })(); S.view = -1;
const savePrev = () => { try { sessionStorage.setItem(PREV_KEY, JSON.stringify(S.prev)); } catch { } };
function paintPrev() {
  const sel = $('#prev-logs'); sel.hidden = !S.prev.length; $('#btn-copyall').hidden = !S.prev.length;
  sel.innerHTML = '<option value="-1">This build</option>' + S.prev.map((p, i) => `<option value="${i}">${esc(p.title)}</option>`).join(''); sel.value = String(S.view);
}
function showLog(lines) { const box = $('#log'); box.innerHTML = lines.map((l, i) => `<div class="ll ${classify(l)}"><span class="n">${i + 1}</span><span>${esc(l)}</span></div>`).join(''); box.scrollTop = 0; }
function viewLog(i) { S.view = i; if (i < 0) { showLog(S.log); $('#log').scrollTop = $('#log').scrollHeight; } else showLog(S.prev[i].lines); paintPrev(); }
// every build of this session in one text, oldest first, each under its own heading
function allLogsText() {
  const parts = S.prev.slice().reverse().map(p => `===== ${p.title} =====\n${p.lines.join('\n')}`);
  if (S.log.length) parts.push(`===== This build =====\n${S.log.join('\n')}`);
  return parts.join('\n\n');
}
const viewedLines = () => S.view >= 0 && S.prev[S.view] ? S.prev[S.view].lines : S.log;
function archiveLog() {
  if (!S.log.length) return; const t = new Date(), hh = String(t.getHours()).padStart(2, '0') + ':' + String(t.getMinutes()).padStart(2, '0');
  const b = S.log.find(l => /^Building \d+/.test(l)), title = hh + ' ' + (b ? b.replace(/^Building /, '').replace(/ -> .*$/, '').replace(/\(sounds:[^)]*\)/, '').trim() : 'build');
  S.prev.unshift({ title, lines: S.log.slice() }); S.prev.length = Math.min(S.prev.length, 20); savePrev();
}
function clearLog(keep) { if (keep) archiveLog(); S.log = []; S.buildProblems = []; S.view = -1; $('#log').innerHTML = ''; renderProblems(); paintPrev(); }
// the bar: reading the game files fills the first part, then the engine's log lines mark its stages
const STAGES = [[/^Building \d+/, 30, 'Preparing'], [/^BQ |^BP /, 38, 'Blueprints'], [/^CUE /, 42, 'Effects'], [/^SFX /, 52, 'Sounds'], [/^check:/, 60, 'Checking'],
  [/^Packing/, 68, 'Packing'], [/^packed /, 76, 'Installing'], [/^Installed /, 80, 'Tables'], [/^(MVP|BG|VOICE|PORTRAIT) /, 88, 'Tables'], [/^Tables in the mod/, 92, 'Tables'], [/^Finished/, 90, 'Done'], [/^No Shake sounds:/, 91, 'No Shake'], [/^Making the montages/, 93, 'No Shake'], [/^Montages: reading/, 95, 'No Shake'], [/^Putting \d+ montage/, 97, 'No Shake'], [/^\d+ montage\(s\) made again/, 99, 'No Shake']];
function setBar(pct, label) {
  const w = $('#progress'); if (!w) return; if (pct == null) { w.hidden = true; $('#bar-fill').style.width = '0'; S.pct = 0; return; }
  S.pct = Math.max(S.pct || 0, pct); w.hidden = false; $('#bar-fill').style.width = S.pct + '%'; if (label) $('#prog').textContent = label;
}
function stageFromLog(line) { if (!S.busy) return; for (const [rx, pct, label] of STAGES) if (rx.test(line)) { setBar(pct, label); return; } }
function setProgress(p) {
  if (!p) { setBar(null); $('#prog').textContent = ''; return; }
  const label = `${p.label || ''} ${p.total ? p.done + '/' + p.total : ''}`.trim();
  if (S.busy) setBar(p.total ? Math.round(30 * p.done / p.total) : 0, label); else $('#prog').textContent = label;
}
function allProblems() { return [...S.checks.filter(c => c.level !== 'info'), ...S.buildProblems]; }
function renderProblems() {
  const p = allProblems(), errs = p.filter(x => x.level === 'error').length;
  const b = $('#prob-badge'); b.hidden = !p.length; b.textContent = p.length; b.classList.toggle('err', errs > 0);
  $('#problems').innerHTML = p.length
    ? p.map(x => `<div class="prob ${x.level}">${x.level === 'error' ? ICON.err : ICON.warn}<span>${esc(x.text)}</span></div>`).join('')
    : '<div class="nothing">No problems.</div>';
}
function setBusy(on) {
  S.busy = on; $('#btn-cancel').hidden = !on; if (!on) setProgress(null); else { S.pct = 0; setBar(3, 'Starting'); }
  updateBuildState();
}

// ------------------------------------------------------------------ resizable log panel
function setLogH(px, persist) {
  const max = Math.max(180, Math.round(innerHeight * .82));
  px = Math.max(84, Math.min(max, Math.round(px)));
  document.documentElement.style.setProperty('--log-h', px + 'px'); S.logH = px;
  if (persist) save({ logHeight: px });
  return px;
}
function toggleLogTall() {
  if (!S.logTall) { S.prevLogH = S.logH; setLogH(innerHeight * .6); } else setLogH(S.prevLogH, true);
  S.logTall = !S.logTall; $('#btn-logsize').innerHTML = S.logTall ? '&#9660;' : '&#9650;';
  if (!S.logTall) save({ logHeight: S.logH });
}
function initLogResize() {
  const hnd = $('#log-resize'); let y0 = 0, h0 = 0;
  hnd.addEventListener('pointerdown', e => { y0 = e.clientY; h0 = $('#bottom').getBoundingClientRect().height; hnd.setPointerCapture(e.pointerId); hnd.classList.add('drag'); document.body.classList.add('resizing'); e.preventDefault(); });
  hnd.addEventListener('pointermove', e => { if (hnd.classList.contains('drag')) { setLogH(h0 + (y0 - e.clientY)); S.logTall = false; $('#btn-logsize').innerHTML = '&#9650;'; } });
  const end = () => { if (!hnd.classList.contains('drag')) return; hnd.classList.remove('drag'); document.body.classList.remove('resizing'); save({ logHeight: S.logH }); };
  hnd.addEventListener('pointerup', end); hnd.addEventListener('pointercancel', end);
  hnd.addEventListener('dblclick', () => { S.logTall = false; $('#btn-logsize').innerHTML = '&#9650;'; setLogH(LOG_DEFAULT, true); });
  addEventListener('resize', () => setLogH(S.logH));
}

// ------------------------------------------------------------------ sidebar
function renderTree() {                                   // the list keeps its scroll position while rows are rebuilt (hero opens, skins finish loading)
  const t = $('#tree'), top = t.scrollTop;
  renderTreeRows(t);
  if (t.scrollTop !== top) t.scrollTop = top;
}
function renderTreeRows(t) {
  if (S.scanning) { t.innerHTML = `<div class="loading-row">${gameMode() ? 'Reading the game files…' : 'Scanning folder…'}</div>`; return; }
  if (!S.heroes.length) { t.innerHTML = ''; return; }
  const row = h => {
    const open = S.open.has(h.id), hd = S.heroData[h.id];
    let html = `<div class="hero ${open ? 'open' : ''} ${(S.focus || S.hero) === h.id ? 'active' : ''}" data-hero="${h.id}">${ICON.chev}<span class="id">${h.id}</span><span class="nm">${esc(h.name || 'Unnamed')}</span>${Roles.tag(h.id)}${S.fresh && S.fresh[h.id] ? `<span class="newtag" title="${S.fresh[h.id].length} new skin(s)">NEW</span>` : ''}${h.defaultOk ? '' : '<span class="warn-dot" title="Default skin is incomplete">!</span>'}</div>`;
    if (open) {
      if (!hd) html += `<div class="loading-row">${gameMode() ? 'Reading skins from the game…' : 'Reading skins…'}</div>`;
      else html += hd.skins.map(s => {
        const sel = S.hero === h.id && S.skin === s.id, isT = S.hero === h.id && S.skin && !isDefaultTarget() && S.target === s.id;
        const tip = s.complete ? '' : `Missing ${s.missingKinds.length ? s.missingKinds.join('/') + ' Blueprint(s)' : 'all Blueprints'} in the ${gameMode() ? 'game files' : 'folder'}`;
        return `<div class="skin ${sel ? 'sel' : ''} ${s.complete ? '' : 'off'} ${isT ? 'tgt-row' : ''}" data-hero="${h.id}" data-skin="${s.id}" title="${esc(isT ? 'This skin is being replaced' : tip)}"><span class="rad"></span>${isNew(h.id, s.id) ? '<span class="newtag">NEW</span>' : ''}${(ART.by[h.id] && ART.by[h.id].heads[h.id + s.id]) ? `<img class="sth" alt="" draggable="false" src="${ART.by[h.id].heads[h.id + s.id]}">` : ''}<span class="id">${s.id}</span><span class="nm">${esc(pretty(s.name) || 'Skin ' + s.id)}</span>${isT ? '<span class="tgt">REPLACED</span>' : ''}${s.sounds ? `<span class="snd" title="Has its own sounds">${ICON.snd}</span>` : ''}</div>`;
      }).join('');
    }
    return html;
  };
  const q = (S.q || '').trim().toLowerCase(), hit = h => Roles.passes(h.id) && (!q || String(h.id).includes(q) || (h.name || '').toLowerCase().includes(q));
  const named = S.heroes.filter(h => shown(h) && hit(h)), unnamed = [];
  if ((q || Roles.filter) && !named.length && !unnamed.length) { t.innerHTML = '<div class="nomatch">No hero matches.</div>'; return; }
  const unOpen = S.showUnnamed || !!q || (S.hero && unnamed.some(h => h.id === S.hero));
  t.innerHTML = named.map(row).join('') + (unnamed.length
    ? `<div class="group" data-group="unnamed">${ICON.chev.replace('class="chv"', 'class="chv" style="' + (unOpen ? 'transform:rotate(90deg)' : '') + '"')}<span>Unnamed assets</span><span class="cnt">${unnamed.length}</span></div>` + (unOpen ? unnamed.map(row).join('') : '')
    : '');
}

async function loadHero(c, light = false) {
  if (S.heroData[c]) return;
  try { S.heroData[c] = await call(api.hero({ char: c, light })); if (gameMode()) loadArt(c); }
  catch (e) { S.heroData[c] = { skins: [], animAssets: 0, soundSkins: [], error: e.message }; pushLog('ERROR: ' + e.message, 'err'); }
}

async function toggleHero(c) {
  S.focus = c;                                                  // the row you clicked is the highlighted one; the swap itself stays on the hero whose skin you picked
  if (S.open.has(c)) S.open.delete(c); else S.open.add(c);
  renderTree();
  if (S.open.has(c)) { if (S.heroData[c]?.light) delete S.heroData[c]; await loadHero(c); renderTree(); }
}
/** expand every NAMED hero. Skin lists only (no animation extraction); a hero's sound data is read when you pick one of its skins. */
async function expandAll() {
  const named = S.heroes.filter(shown); named.forEach(h => S.open.add(h.id)); renderTree();
  await Promise.all(named.filter(h => !S.heroData[h.id]).map(h => loadHero(h.id, true))); renderTree();
}
function collapseAll() { S.focus = null; S.open = new Set(S.hero ? [S.hero] : []); renderTree(); }

async function selectSkin(c, s) {
  if (S.heroData[c]?.light) delete S.heroData[c];           // skin list was loaded without sound data: load it fully now
  await loadHero(c);
  const si = skinInfo(c, s); if (!si || !si.complete) return;
  if (S.hero !== c || S.target === s) S.target = '001';       // another hero starts over; the new look cannot also be the skin being replaced
  seeSkin(c, s); S.hero = S.focus = c; S.skin = s; S.sfx = 'same'; S.nameTouched = false; S.open.add(c);
  save({ hero: c, skin: s, sfx: S.sfx, target: S.target });
  renderAll(); runChecks();
}

// ------------------------------------------------------------------ plan (center) + right column
function planRows() {
  const c = S.hero, s = S.skin, hd = S.heroData[c]; if (!hd) return [];
  const rows = [], D = c + S.target, e = sfxSkin(), ei = e ? skinInfo(c, e) : null, tgtInfo = isDefaultTarget() ? null : skinInfo(c, S.target);
  [['child', 'In-match model', 'ChildBP'], ['show', 'Lobby model', 'ShowBP'], ['like', 'Lobby like pose', 'LikeBP']].forEach(([k, t, d]) =>
    rows.push({ key: k, title: t, desc: d, src: `${c}${s}_${d}`, on: S.parts[k], avail: true }));
  if (!e) {
    rows.push({ key: 'sfx', title: 'Sound effects', desc: `${targetLabel()} keeps its own sounds`, src: `${D}/*`, on: false, avail: false });
  } else if (!ei || !(ei.soundTable || ei.gas || ei.animSounds)) {
    rows.push({ key: 'sfx', title: 'Sound effects', desc: `Skin ${e} has no sounds of its own - pick another skin on the right`, src: `${c}${e}`, on: false, avail: false });
  } else {
    if (ei.soundTable) rows.push({ key: 'soundTable', title: 'Sound table', desc: 'Skin sound events (SoundTable)', src: `${c}${e}_SoundTable`, on: S.parts.soundTable, avail: true });
    const gasOk = hd.hasGasRows && ei.gas && (isDefaultTarget() || tgtInfo?.gas);
    if (gasOk) rows.push({ key: 'gas', title: 'Team-up primary fire', desc: `Team-up rifle and shotgun shots (rows ${hd.gasRows.join(', ')})`, src: `${c}${e}_GAS_SoundTable`, on: S.parts.gas, avail: true });
    const animOk = hd.animAssets > 0 && ei.animSounds > 0;
    if (animOk || hd.animAssets === 0 || hd.hasGasRows || !ei.soundTable)
      rows.push({ key: 'anim', title: 'Animation sounds', desc: animOk ? 'Footsteps and weapon notifies' : (hd.animAssets === 0 ? `Footsteps and weapon notifies (${gameMode() ? 'no animation files in the game data' : 'files not in folder'})` : 'Footsteps and weapon notifies (none for this skin)'),
        src: `${c}001/Animations, Weapons`, on: animOk && S.parts.anim, avail: animOk });
  }
  if (gameMode()) rows.push({ key: 'mvp', title: 'MVP scene', desc: '', src: `${c}${s}/Animations/Mvp`, on: !!S.parts.mvp, avail: true });
  if (gameMode()) rows.push({ key: 'bg', title: 'Hero intro', desc: '', src: 'Data/DataTable/HeroGallery/UISkinTable', on: !!S.parts.bg, avail: true });
  if (gameMode() && S.parts.child) {           // the skin table's animation settings: switch them one by one to find which one changes a skin's walk / abilities in the game
    rows.push({ key: 'lookState', title: 'Walk and jump animations', desc: 'Skin table: state animation data', src: 'MarvelHeroSkinTable/HeroStateAnimData', on: S.parts.lookState !== false, avail: true });
    rows.push({ key: 'lookRes', title: 'Ability animations', desc: 'Skin table: AbilityResTable', src: 'MarvelHeroSkinTable/ResTable', on: S.parts.lookRes !== false, avail: true });
    rows.push({ key: 'lookFiles', title: 'Animation data files', desc: 'Replaces the default\'s walk / hit / aim sets and ability animation tables with this skin\'s', src: 'AnimationDataAssets, AbilityResTable, GAS_AbilityResTable', on: S.parts.lookFiles !== false, avail: true });
  }
  // "Keep both skins' sounds (test)" is switched off for now (set KEEP_BOTH_OPTION to true to show it again): the row is hidden and builds never send it
  if (KEEP_BOTH_OPTION && gameMode() && e) rows.push({ key: 'both', title: 'Keep both skins\' sounds (test)', desc: 'Also keeps the sounds of your other swap of this hero (the default skin\'s and a replaced skin\'s), so the mod that loads last does not undo the other. Build both swaps with this on.', src: `${c}001/Animations (shared by all skins)`, on: !!S.parts.both, avail: true, opt: true });
  // the 'other skins' step is always on and not changeable, so it is not shown
  return rows;
}

function envProblems() {
  const e = S.env, out = [];
  if (!e.exeFound) out.push('<b>rivals-cli.exe</b> was not found. Set the Rivals Toolkit folder in Settings.');
  if (!e.gameFound) out.push('The <b>Marvel Rivals folder</b> was not found. Set the folder that contains <span class="mono">MarvelGame</span> in Settings.');
  if (!e.usmapFound) out.push('No <b>.usmap</b> mappings file was found. Set it in Settings.');
  return out;
}

function renderPrev() {                                  // the hero picture of the new look (big), its name, and the skin that gets replaced
  const el = $('#skin-prev'); if (!el) return;
  if (!S.hero || !S.skin) { el.hidden = true; el.innerHTML = ''; return; }
  const art = ART.by[S.hero], src = art && art.shows[S.hero + S.skin];
  const skins = (S.heroData[S.hero] || {}).skins || [], sk = skins.find(x => x.id === S.skin), nm = sk ? pretty(sk.name) : '';
  let rep = '';
  if (!isDefaultTarget()) {
    const tk = skins.find(x => x.id === S.target), head = art && art.heads[S.hero + S.target];
    rep = `<div class="rep">${head ? `<img alt="" draggable="false" src="${head}">` : ''}<div><div class="k">Replaces</div><div class="v">${esc(S.target)} ${esc(tk ? pretty(tk.name) : '')}</div></div></div>`;
  }
  const hp = PORT.map[S.hero], bgOn = true;                 // preview only: the Hero intro background itself is always part of the build
  const bgBtn = '';                                                       // the Background switch is hidden (the preview keeps its background)
  el.hidden = false;
  el.innerHTML = src
    ? `<div class="stage ${bgOn ? '' : 'nobg'}" style="--art:url(${src})">${bgBtn}<span class="badge">${esc(heroName(S.hero))}</span><img alt="" draggable="false" src="${src}"><div class="cap"><span class="n">${esc(nm || 'Skin ' + S.hero + S.skin)}</span><span class="mono">${S.skin}</span></div></div>${rep}`
    : `<div class="stage noimg ${bgOn ? '' : 'nobg'}">${bgBtn}<span class="badge">${esc(heroName(S.hero))}</span>${hp ? `<img class="hp" alt="" draggable="false" src="${hp}">` : ''}<div class="cap"><span class="n">${esc(nm || (S.skin === '001' ? 'Default' : 'Skin ' + S.hero + S.skin))}</span><span class="mono">${S.skin}</span></div></div>${rep}`;
}
function renderSoundBar() {
  const bar = $('#sound-bar'); if (!bar) return;
  bar.hidden = !(S.hero && S.skin); if (bar.hidden) return;
  const on = sfxOn(); bar.classList.toggle('off', !on); $('#sfx-tog').classList.toggle('on', on);
  renderSelect('sfx');
}
function renderPlan() {
  const card = $('#plan-card'), empty = $('#empty'), title = $('#plan-title');
  { const sb = $('#sound-bar'), pv = $('#skin-prev'); if (sb) sb.hidden = true; if (pv) pv.hidden = true; }
  if (gameMode() && !envOk()) {
    title.textContent = 'Set up rivals-cli to begin'; card.hidden = true;
    empty.innerHTML = envProblems().map(x => '• ' + x).join('<br>') + '<br><br>Open <b>Settings</b> in the left sidebar to fix this.';
    return;
  }
  if (!gameMode() && !S.cfg.vanilla) {
    title.textContent = 'Choose a vanilla folder to begin'; card.hidden = true;
    empty.innerHTML = 'Pick the folder with your <b>extracted vanilla Blueprint files</b>, or switch the source to <b>Game (rivals-cli)</b> in <b>Settings</b> (left sidebar).<br><br><button class="btn primary" id="empty-pick">Choose folder…</button>';
    return;
  }
  if (S.scanning) { title.textContent = 'Reading the game…'; card.hidden = true; empty.innerHTML = 'rivals-cli is taking the hero Blueprints out of the game files. The first time this takes a minute or two; afterwards it is cached until the game updates. Progress is in the log below.'; return; }
  if (S.scanErr || !S.pyOk) {
    title.textContent = !S.pyOk ? 'Python is not available' : 'Nothing found'; card.hidden = true;
    empty.innerHTML = esc(!S.pyOk ? S.pyError : S.scanErr) + '<br><br>Check <b>Settings</b> in the left sidebar, then press <b>Scan</b>.'; return;
  }
  if (!S.scanTried && !S.heroes.length && srcReady() && S.pyOk) {
    title.textContent = 'Press Scan to read the game'; card.hidden = true;
    empty.innerHTML = 'Nothing runs by itself (Settings > Skin Swap > Run automatically on start).<br><br><button class="btn primary" id="empty-rescan">Scan</button>'; return;
  }
  if (!S.hero || !S.skin) {
    title.textContent = 'Pick a skin on the left'; card.hidden = true;
    empty.innerHTML = S.heroes.length ? 'Expand a hero in the list and choose the skin whose <b>look you want</b>. By default it replaces the default skin; pick another skin under <b>Skin to replace</b> on the right to swap it onto that skin instead.' : '';
    return;
  }
  empty.innerHTML = '';
  renderPrev();
  { const nmOf = id => id === '001' ? 'Default' : pretty(skinInfo(S.hero, id)?.name) || 'Skin';       // header: replaced skin > the look it gets
    const from = isDefaultTarget() ? '001' : S.target;
    title.innerHTML = `${esc(nmOf(from))} <span class="mono">${from}</span><span class="arr" aria-hidden="true"> &rsaquo; </span><span class="hl">${esc(nmOf(S.skin))}</span> <span class="mono hl">${S.skin}</span>`; }
  card.hidden = true; renderSoundBar();
}

// ---- custom selects: "skin to replace" and "sound effects from"
function targetOptions() {
  const c = S.hero, hd = S.heroData[c]; if (!hd) return [];
  const o = [{ v: '001', label: 'Default skin', mono: '001', sub: hd.defaultOk === false ? 'incomplete' : '' }];
  hd.skins.filter(x => x.complete && x.id !== S.skin).forEach(x => o.push({ v: x.id, label: pretty(x.name) || 'Skin', mono: x.id }));
  return o;
}
function sfxOptions() {
  const c = S.hero, hd = S.heroData[c]; if (!hd) return [];
  const same = sameSfx(), viaParent = same !== S.skin;
  const o = [sameNoSnd() ? { v: 'same', label: 'Default', sub: `${S.skin} has no sounds`, snd: false } : { v: 'same', label: skinName(c, same), mono: same, sub: viaParent ? `parent of ${S.skin}` : 'new look', snd: skinInfo(c, same)?.sounds }];
  hd.soundSkins.filter(s => s !== same && s !== S.skin && s !== S.target).forEach(s => o.push({ v: s, label: pretty(skinInfo(c, s)?.name) || 'Skin', mono: s, snd: true }));
  return o;
}
function renderSelect(kind) {
  const box = $(kind === 'target' ? '#target-select' : '#sfx-select'), opts = kind === 'target' ? targetOptions() : sfxOptions();
  if (!opts.length) { box.innerHTML = '<button class="sel-btn" disabled><span class="val muted">-</span></button>'; return; }
  const curV = kind === 'target' ? S.target : S.sfx, cur = opts.find(o => o.v === curV) || opts[0];
  box.innerHTML = `<button class="sel-btn" data-open="${kind}"><span class="val">${esc(cur.label)}${cur.mono ? ` <span class="mono">${cur.mono}</span>` : ''}</span>${ICON.down}</button>`;
}
function openSel(kind) {
  const box = $(kind === 'target' ? '#target-select' : '#sfx-select'); if ($('.sel-pop', box)) return closeSel();
  closeSel();
  const opts = kind === 'target' ? targetOptions() : sfxOptions(), curV = kind === 'target' ? S.target : S.sfx;
  const pop = document.createElement('div'); pop.className = 'sel-pop';
  pop.innerHTML = opts.map(o => `<div class="sel-opt ${o.v === curV ? 'on' : ''}" data-sel="${kind}" data-v="${o.v}"><span>${esc(o.label)}</span>${o.mono ? `<span class="mono">${o.mono}</span>` : ''}${o.sub ? `<span class="sub">${esc(o.sub)}</span>` : ''}${o.snd ? `<span class="tag">${ICON.snd}</span>` : ''}</div>`).join('');
  box.appendChild(pop);
}
const closeSel = () => $$('.sel-pop').forEach(p => p.remove());
function pickOption(kind, v) {
  closeSel();
  if (kind === 'target') {
    S.target = v; if (S.sfx === v) S.sfx = 'same';
    save({ target: S.target, sfx: S.sfx }); if (S.hero && S.skin && !S.nameTouched) S.cfg._name = suggestName();
    renderAll(); runChecks();
  } else { S.sfx = v; save({ sfx: S.sfx }); renderSelect('sfx'); renderPlan(); runChecks(); }
}

function renderRight() {
  $('#out-name').value = S.cfg._name ?? '';
  if (document.activeElement !== $('#out-prefix')) $('#out-prefix').value = S.cfg.swPrefix || '';
  $('#out-dir').value = S.cfg.outDir || '';
  const loose = wantsLoose();
  $('#opt-install').classList.toggle('on', !!S.cfg.install);
  $('#opt-loose').classList.toggle('on', loose); $('#opt-loose').disabled = !S.cfg.install;
  $('[data-opt="keepLoose"]').classList.toggle('dis', !S.cfg.install);
  $('#opt-loose-t').textContent = S.cfg.install ? 'Also keep a loose folder' : 'Save as a loose folder';
  $('#out-row').hidden = !loose;
  const oth = REPLACE_SKIN_OPTION && !!S.cfg.swOtherSkin; $('#swap-card').hidden = !REPLACE_SKIN_OPTION; $('#opt-other').classList.toggle('on', oth); $('#tgt-label').hidden = $('#target-select').hidden = !oth;
  if (!oth && S.target !== '001') { S.target = '001'; if (S.sfx !== 'same' && !sfxOptions().some(o => o.v === S.sfx)) S.sfx = 'same'; save({ target: '001', sfx: S.sfx }); runChecks(); }
  const hint = $('#target-hint'); hint.hidden = !oth;
  hint.innerHTML = !S.hero || !S.skin ? '' : isDefaultTarget()
    ? `The default skin <b>${S.hero}001</b> takes on the new look. Every other skin keeps its own look.`
    : `Skin <b>${S.hero}${S.target}</b> is overwritten in place. The default skin and all other skins are not touched.`;
  $('#sfx-warn').hidden = !(S.hero && S.skin && oth && !isDefaultTarget() && sfxOn());
  renderSelect('target'); renderSelect('sfx'); renderChecks();
}
/* ---- installed swaps: list, find the broken ones, delete */
const ART = { by: {}, asked: new Set() };               // skin pictures per hero: { heads:{skinId:url}, shows:{skinId:url} }
/* larger picture while the pointer is on an installed swap's icon */
document.addEventListener('mouseover', e => {
  const i = e.target.closest && e.target.closest('.inst .iph[data-big]'); let p = document.getElementById('inst-pop');
  if (!i) { if (p) p.hidden = true; return; }
  if (!p) { p = document.createElement('img'); p.id = 'inst-pop'; p.alt = ''; document.body.appendChild(p); }
  p.src = i.dataset.big; p.hidden = false; const r = i.getBoundingClientRect(), w = 220, h = 300;
  p.style.left = Math.max(8, r.left - w - 12) + 'px'; p.style.top = Math.max(8, Math.min(innerHeight - h - 8, r.top - 40)) + 'px';
});
async function loadArt(hero) {
  if (!hero || ART.asked.has(hero)) return; ART.asked.add(hero);
  try { const r = await api.skinArt(hero); if (r && (Object.keys(r.heads || {}).length || Object.keys(r.shows || {}).length)) { ART.by[hero] = r; renderTree(); renderPlan(); if (INST.loaded) renderInst(); } else ART.asked.delete(hero); } catch { ART.asked.delete(hero); /* no pictures, the list stays as it is */ }
}
const INST = { mvp: null, mods: [], bad: new Map(), busy: false, loaded: false, sel: new Set(), pt: null };
const fmtSize = n => !n ? '' : n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB';
const PORT = { map: {}, names: null };                 // hero portraits, to put the hero's icon in front of an installed swap
const cleanName = s => String(s || '').replace(/[^A-Za-z0-9]+/g, '').toLowerCase();
function instHero(modName) {                            // the hero a swap mod is for, from its name ("<prefix><Hero>_<skin>_9999999_P"); '' when it cannot be told
  if (!PORT.names || PORT.names.n !== S.heroes.length) PORT.names = { n: S.heroes.length, list: S.heroes.filter(h => h.name).map(h => [cleanName(h.name), h.id]).filter(x => x[0]).sort((a, b) => b[0].length - a[0].length) };
  const pre = cleanName(S.cfg.swPrefix), nm = cleanName(String(modName).replace(/_\d+_P$/i, ''));
  const rest = pre && nm.startsWith(pre) ? nm.slice(pre.length) : nm;
  const hit = PORT.names.list.find(x => rest.startsWith(x[0])) || PORT.names.list.find(x => nm.includes(x[0]));
  return hit ? hit[1] : '';
}
function instClashes() {                                // enabled swaps that replace the same base skin of the same hero: only one of them can load
  const g = new Map();
  for (const m of INST.mods) { if (m.enabled === false || !m.hero) continue; const k = m.hero + '|' + (m.target || '001'); (g.get(k) || g.set(k, []).get(k)).push(m); }
  return [...g.values()].filter(a => a.length > 1);
}
function instRow(m) {                                   // "<prefix>Name" + greyed "_9999999_P"
  const x = /^(.*?)(_\d+_P)$/i.exec(m.name) || [, m.name, ''];
  const off = m.enabled === false;
  const clash = !off && INST.clash && INST.clash.has(m.name);
  return `<div class="inst ${INST.bad.has(m.name) ? 'bad' : ''} ${off ? 'off' : ''} ${clash ? 'clash' : ''}" title="${esc(INST.bad.get(m.name) || m.name)}">
    <input type="checkbox" class="ick" data-inst-sel="${esc(m.name)}" ${INST.sel.has(m.name) ? 'checked' : ''}>
    ${(() => { const hid = instHero(m.name), art = hid && ART.by[hid], key = hid + (m.skin || ''), head = (art && art.heads[key]) || (hid && PORT.map[hid]), big = (art && (art.shows[key] || art.heads[key])) || head; return head ? `<img class="iph" alt="" draggable="false" src="${head}" data-big="${big}">` : '<span class="iph none"></span>'; })()}
    <span class="iname">${esc(x[1])}<i>${esc(x[2])}</i></span>${clash ? '<span class="iclash" title="Another switched-on swap replaces the same base skin">!</span>' : ''}
    <button class="tog ${off ? '' : 'on'}" type="button" data-inst-on="${esc(m.name)}" ${INST.busy ? 'disabled' : ''} title="${off ? 'Switched off - click to switch on' : 'Switched on - click to switch off'}"></button>
    <button class="itrash" type="button" data-inst-del="${esc(m.name)}" ${INST.busy ? 'disabled' : ''} title="Delete from ~mods"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6M10 11v6M14 11v6"/></svg></button></div>`;
}
function renderMvpCard() {                              // the shared MVP scene / hero intro mod: one mod for every hero, so its own small list with a switch
  const card = $('#mvp-card'), el = $('#mvp-list'); if (!card || !el) return;
  const m = INST.mvp; card.hidden = !m; if (!m) { el.innerHTML = ''; return; }
  const off = m.enabled === false, x = /^(.*?)(_\d+_P)$/i.exec(m.name) || [, m.name, ''];
  el.innerHTML = `<div class="inst ${off ? 'off' : ''}" title="${esc(m.name)}"><span class="iph mvp" aria-hidden="true">&#9733;</span>
    <span class="iname">${esc(x[1])}<i>${esc(x[2])}</i><small>${m.heroes ? m.heroes + ' hero' + (m.heroes === 1 ? '' : 'es') : 'no swaps'}${m.size ? ' - ' + fmtSize(m.size) : ''}</small></span>
    <button class="irefresh ${INST.mvpBusy ? 'spin' : ''}" type="button" data-mvp-recheck="1" ${INST.busy ? 'disabled' : ''} title="Recheck: finds installed swaps that have no MVP scene yet, reads the game's skin tables again and rebuilds this mod"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 1-15.5 6.2M3 12A9 9 0 0 1 18.5 5.8"/><path d="M18.5 2v3.8H14.7M5.5 22v-3.8h3.8"/></svg></button>
    <button class="tog ${off ? '' : 'on'}" type="button" data-mvp-on="1" ${INST.busy ? 'disabled' : ''} title="${off ? 'Switched off - click to switch on' : 'Switched on - click to switch off'}"></button></div>`;
}
function renderInst() {
  renderMvpCard();
  const el = $('#inst-list'); if (!el) return;
  $('#inst-count').textContent = INST.loaded ? `(${INST.mods.length})` : '';
  $('#btn-inst-all').disabled = $('#btn-inst-find').disabled = INST.busy || !INST.mods.length;
  const n = INST.sel.size; $('#btn-inst-all').textContent = n ? `Delete ${n} selected` : 'Delete all';
  const cl = INST.loaded ? instClashes() : []; INST.clash = new Set(cl.flat().map(m => m.name));
  const w = $('#inst-warn'); if (w) { w.hidden = !cl.length; w.innerHTML = cl.map(a => { const hn = a[0].heroName || heroName(a[0].hero), b = a[0].target || '001';
    return `<div class="ck warn">${ICON.warn}<span>${esc(hn)} ${esc(b)}: ${a.length} swaps on at once (${a.map(m => esc(m.skin || '?')).join(', ')}). Only one loads.</span></div>`; }).join(''); }
  el.innerHTML = !INST.loaded ? '<div class="hint">Loading...</div>' : !INST.mods.length ? '<div class="hint">No Skin Swap mods in ~mods.</div>' : INST.mods.map(instRow).join('');
}
async function loadInst() {
  try { const r = await call(api.modsList()); INST.mods = (r.mods || []).sort((a, b) => a.name.localeCompare(b.name)); INST.mvp = r.mvp || null; } catch (e) { INST.mods = []; INST.mvp = null; }
  INST.sel = new Set([...INST.sel].filter(n => INST.mods.some(m => m.name === n)));
  INST.loaded = true; renderInst();
  for (const h of new Set(INST.mods.map(m => m.hero).filter(Boolean))) if (gameMode()) loadArt(h).then(() => renderInst());
}
async function askDelete(names, what) {                  // one styled confirmation for every delete in the list
  const list = names.slice(0, 5).map(n => `<span class="mono">${esc(n)}</span>`).join('<br>') + (names.length > 5 ? `<br>and ${names.length - 5} more` : '');
  return modal(names.length === 1 ? 'Delete this swap mod?' : `Delete ${names.length} ${what || 'swap mods'}?`, `${list}<br><br>They are removed from your ~mods folder. This cannot be undone.`, [['Cancel', false], ['Delete', true, 'danger']]);
}
async function instDelete(names) {
  if (!names.length) return; INST.busy = true; renderInst(); INST.busy = true; renderInst();
  try { const r = await call(api.modsDelete(names)); for (const n of r.done || []) INST.bad.delete(n); } finally { INST.busy = false; }
  await loadInst();
}
const findLabel = () => INST.bad.size ? `Fix ${INST.bad.size} broken` : 'Find broken';
async function instFind() {
  INST.busy = true; $('#btn-inst-find').textContent = 'Checking...'; renderInst(); switchTab('log');
  try { const r = await call(api.modsBroken(INST.mods.map(m => m.name))); INST.bad = new Map((r.bad || []).map(b => [b.name, b.why])); }
  finally { INST.busy = false; $('#btn-inst-find').textContent = findLabel(); renderInst(); setProgress(null); }
}
async function instFix(names) {                         // the broken swaps are built again; the ones that still fail stay marked
  INST.busy = true; $('#btn-inst-find').textContent = 'Fixing...'; renderInst(); switchTab('log');
  try { const r = await call(api.modsFix(names)); for (const n of r.fixed || []) INST.bad.delete(n); for (const x of r.still || []) INST.bad.set(x.name, x.why); }
  finally { INST.busy = false; $('#btn-inst-find').textContent = findLabel(); setProgress(null); await loadInst(); }
}
function suggestName() {
  const n = String(heroName(S.hero)).replace(/[^A-Za-z0-9]+/g, '') || S.hero;
  const pre = String(S.cfg.swPrefix || '').replace(/[^A-Za-z0-9_!\-]/g, '');
  return pre + (isDefaultTarget() ? `${n}_${S.skin}_9999999_P` : `${n}_${S.skin}_on_${S.target}_9999999_P`);
}
function renderNewBar() {
  const b = $('#btn-bp-update'); if (!b) return;
  const has = !!(S.hero && S.fresh && S.fresh[S.hero]) || (S.upd && S.upd.length);
  b.hidden = !has; b.title = 'New skin(s) came with the game update. Re-reads the game and rebuilds the shared MVP table so they are included.';
}
function renderChecks() {
  renderNewBar();
  const list = $('#check-list'), chips = $('#check-chips');
  if (!S.hero || !S.skin) { chips.innerHTML = ''; list.innerHTML = ''; return; }
  const errs = S.checks.filter(c => c.level === 'error').length, warns = S.checks.filter(c => c.level === 'warn').length;
  chips.innerHTML = `<span class="cc ${errs ? 'err' : ''}">${errs} error${errs === 1 ? '' : 's'}</span><span class="cc ${warns ? 'warn' : ''}">${warns} warning${warns === 1 ? '' : 's'}</span>`;
  const order = { error: 0, warn: 1, info: 2 };
  list.innerHTML = [...S.checks].sort((a, b) => order[a.level] - order[b.level])
    .map(c => `<div class="ck ${c.level}">${c.level === 'error' ? ICON.err : c.level === 'warn' ? ICON.warn : ICON.info}<span>${esc(c.text)}</span></div>`).join('');
}

let checkTimer = 0, checkSeq = 0;
function runChecks() {
  clearTimeout(checkTimer);
  checkTimer = setTimeout(async () => {
    if (!S.hero || !S.skin) { S.checks = []; renderChecks(); updateBuildState(); renderProblems(); return; }
    const seq = ++checkSeq;
    try {
      const r = await call(api.preflight({ char: S.hero, newSkin: S.skin, target: S.target, sfx: sfxEff()}));
      if (seq !== checkSeq) return; S.checks = r;
    } catch (e) { S.checks = [{ level: 'error', text: e.message }]; }
    renderChecks(); updateBuildState(); renderProblems();
  }, 60);
}

function buildHint() {
  if (!S.hero || !S.skin) return '';
  if (S.cfg.install && !canInstall()) return 'Installing needs rivals-cli and the game folder (Settings) - or switch off "Install into the game"';
  if (S.cfg.install && !SUFFIX.test(S.cfg._name || '')) return 'The mod name must end with _9999999_P';
  if (wantsLoose() && !S.cfg.outDir) return 'Choose a folder for the loose mod first';
  return '';
}
function canBuild() {
  if (S.busy || S.scanning || !S.pyOk || !S.hero || !S.skin) return false;
  if (S.checks.some(c => c.level === 'error')) return false;
  if (!(S.cfg._name || '').trim() || buildHint()) return false;
  return planRows().some(r => !r.auto && !r.opt && r.on);       // an option (Keep both skins' sounds) alone builds nothing
}
function updateBuildState() {
  $('#btn-build').disabled = !canBuild();
  $('#build-label').textContent = S.busy ? 'Working…' : (S.cfg.install ? 'Build & install' : 'Build mod');
  $('#btn-open').disabled = !(S.env.modsFound || S.lastResult?.loose);
  $('#btn-build').title = buildHint();
  $('#btn-refresh').classList.toggle('spin', S.scanning);
}
function renderCrumbs() {
  $('#crumb-hero').textContent = S.hero ? heroName(S.hero) : 'Skin Swap'; $('#crumb-id').textContent = S.hero || '';
  $('#crumb-new').textContent = !S.skin ? 'Pick a skin'
    : isDefaultTarget() ? `New default: ${S.skin} ${skinName(S.hero, S.skin)}` : `${S.target} ${skinName(S.hero, S.target)} → ${S.skin} ${skinName(S.hero, S.skin)}`;
  $('.chev').style.display = S.skin ? '' : 'none';
}
function renderAll() {
  if (S.hero && S.skin && !S.nameTouched) S.cfg._name = suggestName();
  const src = gameMode() ? (S.env.gameRoot || '') : (S.cfg.vanilla || '');
  $('#src-label').textContent = gameMode() ? 'Game files (rivals-cli)' : 'Vanilla folder';
  $('#vanilla-path').textContent = src; $('#vanilla-path').title = src;
  renderTree(); renderCrumbs(); renderPlan(); renderRight(); updateBuildState(); renderProblems(); if (INST.loaded) renderInst();     // the installed list needs the hero names for its icons
}

// ------------------------------------------------------------------ scan
async function refreshEnv() { try { S.env = await call(api.env()); } catch { S.env = {}; } try { S.ids = await call(api.idsInfo()); } catch { S.ids = {}; } return S.env; }
/* new skins: compare the skins the game ships with the list seen last time (the first scan only records it) */
const isNew = (c, id) => !!(S.fresh && S.fresh[c] && S.fresh[c].includes(id));
function markNew() {
  const seen = S.cfg.swSeen, now = {}; S.fresh = {};
  for (const h of S.heroes) now[h.id] = h.skinIds || [];
  if (!seen) { save({ swSeen: now }); return; }
  for (const h of S.heroes) { const old = seen[h.id]; if (!old) { if (Object.keys(seen).length) S.fresh[h.id] = (h.skinIds || []).slice(); continue; } const n = (h.skinIds || []).filter(x => !old.includes(x)); if (n.length) S.fresh[h.id] = n; }
}
function seeSkin(c, id) { const f = S.fresh && S.fresh[c]; if (!f || !f.includes(id)) return; S.fresh[c] = f.filter(x => x !== id); if (!S.fresh[c].length) delete S.fresh[c]; save({ swSeen: { ...(S.cfg.swSeen || {}), [c]: [...new Set([...((S.cfg.swSeen || {})[c] || []), id])] } }); }
const b0 = on => { const b = $('#btn-bp-update'); if (b) b.disabled = on; };
async function rescan(force = false, keepSelection = true, fresh = false) {
  if (S.busy || S.scanning) return;
  await refreshEnv();
  if (!srcReady()) { renderAll(); return; }
  S.scanTried = true; S.scanning = true; S.scanErr = ''; S.heroData = {}; S.checks = []; setBusy(true); renderAll();
  try {
    if (!S.pyOk) throw new Error(S.pyError || 'Python is not available');
    const r = await call(api.scan(force, fresh));
    if (r && r.cancelled) { pushLog('Scan stopped', 'dim'); S.scanning = false; setBusy(false); renderAll(); return; }
    S.heroes = r.heroes; markNew();
    if (!r.heroes.length) S.scanErr = r.error === 'folder not found' ? 'That folder does not exist any more.' : (gameMode()
      ? 'rivals-cli ran, but no <hero><skin>_ChildBP / _ShowBP / _LikeBP files came out of the game. Check the game folder and the .usmap in Settings, then clear the extraction cache there and press Scan.'
      : 'No <hero><skin>_ChildBP / _ShowBP / _LikeBP files were found in that folder (it is searched recursively).');
    pushLog(r.heroes.length ? `Found ${r.bpFiles} Blueprint files for ${r.heroes.length} hero(es)${gameMode() ? ' in the game' : ' in ' + S.cfg.vanilla}` : 'ERROR: ' + S.scanErr, r.heroes.length ? 'ok' : 'err');
  } catch (e) { S.heroes = []; S.scanErr = e.message; pushLog('ERROR: ' + e.message, 'err'); }
  S.scanning = false; setBusy(false);
  const prev = keepSelection && S.cfg.hero && S.heroes.find(h => h.id === S.cfg.hero) ? { hero: S.cfg.hero, skin: S.cfg.skin, sfx: S.cfg.sfx, target: S.cfg.target || '001' } : null;
  S.hero = S.skin = S.focus = null; S.open = new Set(); S.target = '001';
  if (prev) {
    S.open.add(prev.hero); renderAll(); await loadHero(prev.hero);
    if (prev.skin && skinInfo(prev.hero, prev.skin)?.complete) {
      S.hero = prev.hero; S.skin = prev.skin;
      S.target = REPLACE_SKIN_OPTION && S.cfg.swOtherSkin && prev.target && prev.target !== prev.skin && skinInfo(prev.hero, prev.target)?.complete ? prev.target : '001';
      S.sfx = sfxOptions().some(o => o.v === prev.sfx) ? prev.sfx : 'same';
    }
  }
  renderAll(); runChecks();
}

// ------------------------------------------------------------------ build
async function build() {
  if (!canBuild()) return;
  if (!INST.loaded) await loadInst();
  const nm0 = String(S.cfg._name || '').trim().toLowerCase(), clash = INST.mods.filter(m => m.enabled !== false && m.hero === S.hero && (m.target || '001') === S.target && m.name.toLowerCase() !== nm0);
  if (clash.length) {                                   // the same base skin of this hero is already swapped: replace (delete) the old mod(s) or stop
    const list = clash.slice(0, 5).map(m => `<span class="mono">${esc(m.name)}</span>`).join('<br>') + (clash.length > 5 ? `<br>and ${clash.length - 5} more` : '');
    if (!await modal('Replace the existing swap?', `${esc(heroName(S.hero))} skin ${esc(S.target)} is already replaced by:<br><br>${list}<br><br>Building this swap deletes ${clash.length === 1 ? 'that mod' : 'those mods'} completely from your ~mods folder, so only the new one is left.`, [['Cancel', false], ['Replace', true, 'danger']])) return;
    await instDelete(clash.map(m => m.name));
  }
  const hd = S.heroData[S.hero], e = sfxSkin(), ei = e ? skinInfo(S.hero, e) : null, ti = isDefaultTarget() ? null : skinInfo(S.hero, S.target);
  const avail = { soundTable: !!ei?.soundTable, gas: !!(hd.hasGasRows && ei?.gas && (isDefaultTarget() || ti?.gas)), anim: !!(hd.animAssets > 0 && ei?.animSounds > 0) };
  const parts = { child: S.parts.child, show: S.parts.show, like: S.parts.like, mvp: !!S.parts.mvp && gameMode(), bg: !!S.parts.bg && gameMode(), pt: gameMode(), lookState: S.parts.lookState !== false, lookRes: S.parts.lookRes !== false, lookFiles: S.parts.lookFiles !== false, both: KEEP_BOTH_OPTION && !!S.parts.both };
  ['soundTable', 'gas', 'anim'].forEach(k => parts[k] = avail[k] ? S.parts[k] : true);   // unavailable parts must not force the custom path
  S.lastResult = null; clearLog(true); switchTab('log'); setBusy(true); showStop(true);
  save({ hero: S.hero, skin: S.skin, target: S.target, sfx: S.sfx, outDir: S.cfg.outDir });
  try {
    const r = await call(api.build({ char: S.hero, newSkin: S.skin, target: S.target, sfx: sfxEff(), parts, name: S.cfg._name }));
    S.lastResult = r;
    if (r.ok && r.installed) toast(`Installed ${r.name} - start the game to see it`, 4200);
    else if (r.ok) toast('Mod folder built - all checks passed');
    else { toast('Not installed - see the log'); switchTab('problems'); }
  } catch (err) { pushLog('ERROR: ' + err.message, 'err'); toast('Build failed'); switchTab('problems'); }
  showStop(false); await refreshEnv(); setBusy(false);
}

function modal(title, html, buttons = [['OK', true]]) {
  return new Promise(res => {
    const m = $('#modal'); m.hidden = false;
    m.innerHTML = `<div class="box"><h3>${esc(title)}</h3><p>${html}</p><div class="row">${buttons.map((b, i) => `<button class="btn ${b[2] || ''}" data-i="${i}">${esc(b[0])}</button>`).join('')}</div></div>`;
    const done = v => { m.hidden = true; m.innerHTML = ''; res(v); };
    m.onclick = ev => { const b = ev.target.closest('[data-i]'); if (b) done(buttons[+b.dataset.i][1]); else if (ev.target === m) done(false); };
  });
}
function switchTab(t) {
  $$('.tab').forEach(b => b.classList.toggle('active', b.dataset.tab === t));
  $('#log').hidden = t !== 'log'; $('#problems').hidden = t !== 'problems';
}
async function pickOut() {
  const p = await api.pickFolder('Where to save the loose mod folder', S.cfg.outDir);
  if (p) { await save({ outDir: p }); renderRight(); updateBuildState(); }
}
async function openMods() { if (await api.openMods()) return; toast('The game\'s ~mods folder was not found - set the game folder in Settings'); }
async function openLoose() {
  if (S.lastResult?.loose && await api.openPath(S.lastResult.loose)) return;
  if (S.cfg.outDir && await api.openPath(S.cfg.outDir)) return;
  toast('No loose folder yet');
}
async function openOut() {
  if (S.lastResult?.loose && !S.lastResult.installed && await api.openPath(S.lastResult.loose)) return;
  return openMods();
}

async function startPython() {
  const r = await api.startPython();
  S.pyOk = !!r.ok; S.pyError = r.error || ''; S.cfg._pyver = r.version; S.cfg._pyexe = r.python;
  return r;
}
// ------------------------------------------------------------------ refresh + settings changes
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function refresh() {
  const r = await api.refresh();
  if (r && r.state === 'build') return toast('A build is running - Scan only stops scans');
  if (r && r.state === 'other') return toast((r.by || 'Another task') + ' is busy');
  if (S.scanning) { for (let i = 0; i < 120 && S.scanning; i++) await sleep(50); }   // the stopped scan unwinds first
  if (S.busy) return;
  return rescan(false, true, true);                       // the Scan button: read the skin list again (the startup scan may use the saved one)
}
async function onSettingsChanged(p) {
  const keys = Array.isArray(p) ? p : Object.keys(p || {});
  const keep = { _name: S.cfg._name, _pyver: S.cfg._pyver, _pyexe: S.cfg._pyexe };
  S.cfg = { ...(await api.getSettings()), ...keep }; applyAccent(S.cfg.accent, false);
  if (!keys.length || keys.includes('pythonPath')) await startPython();
  await refreshEnv();
  if (!keys.length || ['source', 'vanilla', 'gameRoot', 'cliDir', 'usmap', 'ids'].some(k => keys.includes(k))) { if (!S.scanning && !S.busy) { S.heroes = []; S.hero = S.skin = null; S.scanTried = false; S.scanErr = ''; } }
  renderAll();
}

// ------------------------------------------------------------------ events
document.addEventListener('click', async ev => {
  const t = ev.target;
  if (!t.closest('.select')) closeSel();
  let el;
  if ((el = t.closest('[data-group]'))) { S.showUnnamed = !S.showUnnamed; return renderTree(); }
  if ((el = t.closest('.skin'))) { return selectSkin(el.dataset.hero, el.dataset.skin); }
  if ((el = t.closest('.hero'))) return toggleHero(el.dataset.hero);
  if ((el = t.closest('[data-tog]'))) { S.parts[el.dataset.tog] = !S.parts[el.dataset.tog]; renderPlan(); updateBuildState(); return; }
  if ((el = t.closest('.sel-opt'))) return pickOption(el.dataset.sel, el.dataset.v);
  if ((el = t.closest('[data-open]'))) return openSel(el.dataset.open);
  if ((el = t.closest('[data-opt]'))) {
    const k = el.dataset.opt; if ((k === 'keepLoose' || k === 'obfuscate') && !S.cfg.install) return;
    await save({ [k]: !S.cfg[k] }); if (k === 'swOtherSkin') { renderAll(); runChecks(); } else renderRight(); updateBuildState(); return;
  }
  if ((el = t.closest('[data-inst-sel]'))) { const n = el.dataset.instSel; if (el.checked) INST.sel.add(n); else INST.sel.delete(n); const b = $('#btn-inst-all'); b.textContent = INST.sel.size ? `Delete ${INST.sel.size} selected` : 'Delete all'; return; }
  if (t.closest('[data-bgtog]')) { S.prevBg = S.prevBg === false; renderPrev(); return; }
  if (t.closest('#sfx-tog')) { await save({ swSfxOn: !sfxOn() }); if (S.sfx === 'default') S.sfx = 'same'; renderSoundBar(); runChecks(); updateBuildState(); return; }
  if ((el = t.closest('[data-mvp-recheck]'))) {                       // refresh icon: look for swaps with no MVP scene, read the game's tables again, rebuild the shared mod
    if (INST.busy) return; INST.busy = INST.mvpBusy = true; renderInst();
    try {
      const r = await call(api.mvpRecheck()), n = (r.added || []).length;
      toast(`MVP recheck: ${n ? n + ' missing scene' + (n === 1 ? '' : 's') + ' added' : 'nothing was missing'}${r.noScene ? ' - ' + r.noScene + ' skin' + (r.noScene === 1 ? ' has' : 's have') + ' no scene in the game' : ''}${(r.failed || []).length ? ' - ' + r.failed.length + ' could not be read (scan the game first)' : ''}`, 5600);
    } catch (e) { toast('MVP recheck failed: ' + (e.message || e), 6000); }
    finally { INST.busy = INST.mvpBusy = false; }
    await loadInst(); return; }
  if ((el = t.closest('[data-mvp-on]'))) { const m = INST.mvp; if (!m) return; const on = m.enabled === false;
    if (!on && !await modal('Disable the MVP scene mod?', 'Disabling this mod will disable MVP scenes.<br><br>The hero intro backgrounds on the Costumes page are part of the same mod, so they go back to normal too.', [['Cancel', false], ['Disable', true, 'danger']])) return;
    INST.busy = true; renderInst(); try { const r = await call(api.modsEnable({ name: m.name, on })); if (r && r.ok) m.enabled = on; else toast((r && r.error) || 'Could not switch it'); } finally { INST.busy = false; renderInst(); } return; }
  if ((el = t.closest('[data-inst-on]'))) { const m = INST.mods.find(x => x.name === el.dataset.instOn); if (!m) return; const on = m.enabled === false; INST.busy = true; renderInst(); try { const r = await call(api.modsEnable({ name: m.name, on })); if (r && r.ok) m.enabled = on; else toast((r && r.error) || 'Could not switch it'); } finally { INST.busy = false; renderInst(); } return; }
  if ((el = t.closest('[data-inst-del]'))) { if (await askDelete([el.dataset.instDel])) await instDelete([el.dataset.instDel]); return; }
  if ((el = t.closest('.tab'))) return switchTab(el.dataset.tab);
  switch (t.closest('button')?.id) {
    case 'btn-inst-find': {
      const n = [...INST.bad.keys()];
      if (n.length && /^Fix/.test($('#btn-inst-find').textContent)) {
        const list = n.slice(0, 5).map(x => `<span class="mono">${esc(x)}</span>`).join('<br>') + (n.length > 5 ? `<br>and ${n.length - 5} more` : '');
        if (await modal(n.length === 1 ? 'Fix this swap mod?' : `Fix ${n.length} broken swap mods?`, `${list}<br><br>Each one is built again from its name (hero, skin, base skin) with your current Skin Swap settings and replaces the broken mod in ~mods. It can take a while; the log shows the progress.`, [['Cancel', false], ['Fix', true]])) await instFix(n);
        return;
      }
      return instFind();
    }
    case 'btn-inst-all': { const names = INST.sel.size ? [...INST.sel] : INST.mods.map(m => m.name); if (names.length && await askDelete(names, INST.sel.size ? 'selected swap mods' : 'swap mods')) { await instDelete(names); INST.sel.clear(); renderInst(); } return; }
    case 'btn-build': return build();
    case 'btn-refresh': return refresh();
    case 'btn-bp-update': { const c = S.hero, ids = (S.fresh && S.fresh[c]) || []; b0(true); try { await rescan(true); pushLog('Blueprints updated from the game', 'ok'); await api.mvpSync(); ids.forEach(x => seeSkin(c, x)); renderTree(); renderNewBar(); toast('Blueprints updated - rebuild the installed swaps of this hero to use the new skins', 5200); } catch (e) { toast('Update failed: ' + (e.message || e)); } b0(false); return; }
    case 'btn-expand': return expandAll();
    case 'btn-collapse': return collapseAll();
    case 'btn-open': return openOut();
    case 'btn-cancel': case 'btn-stop': api.cancel(); pushLog('Cancelling…', 'warn'); return;
    case 'btn-clear': return clearLog();
    case 'btn-logsize': return toggleLogTall();
    case 'btn-out-browse': return pickOut();
    case 'btn-copy': copyText(viewedLines().join('\n'), $('#btn-copy')).then(ok => toast(ok ? 'Log copied' : 'Could not copy the log')); return;
    case 'btn-copyall': copyText(allLogsText(), $('#btn-copyall')).then(ok => toast(ok ? `Copied the logs of ${S.prev.length + (S.log.length ? 1 : 0)} builds` : 'Could not copy the logs')); return;
    case 'empty-rescan': return refresh();
    case 'empty-pick': { const p = await api.pickFolder('Folder with the vanilla Blueprint files (searched recursively)', S.cfg.vanilla); if (p) { await save({ vanilla: p, hero: '', skin: '' }); await rescan(false, false); } return; }
  }
});

document.addEventListener('input', async ev => {
  const id = ev.target.id;
  if (id === 'out-prefix') {
    const v = ev.target.value.replace(/[^A-Za-z0-9_!\-]/g, ''); if (v !== ev.target.value) ev.target.value = v;
    await save({ swPrefix: v }); if (S.hero && S.skin && !S.nameTouched) { S.cfg._name = suggestName(); $('#out-name').value = S.cfg._name; updateBuildState(); } return;
  }
  if (id === 'out-name') { S.cfg._name = ev.target.value; S.nameTouched = true; updateBuildState(); }
});
document.addEventListener('change', async ev => {
  const id = ev.target.id, v = ev.target.value.trim();
  if (id === 'prev-logs') { viewLog(parseInt(ev.target.value, 10)); return; }
  if (id === 'out-dir') { await save({ outDir: v }); renderRight(); updateBuildState(); }
});
document.addEventListener('keydown', ev => {
  const k = ev.key.toLowerCase();
  if (ev.ctrlKey && k === 'b') { ev.preventDefault(); build(); }
  else if (ev.ctrlKey && k === 'r') { ev.preventDefault(); refresh(); }
  else if (k === 'escape') { closeSel(); if (!$('#modal').hidden) $('#modal').hidden = true; }
});

// ------------------------------------------------------------------ boot
paintPrev();
(async function init() {
  S.cfg = await api.getSettings();
  applyAccent(S.cfg.accent, false);
  S.target = '001';
  initLogResize(); setLogH(S.cfg.logHeight || LOG_DEFAULT);
  if (S.cfg.logOpen === false) $('#bottom').style.display = 'none';
  api.onTask(evt => {
    if (evt.type === 'log') pushLog(evt.line, evt.level);
    else if (evt.type === 'progress') setProgress(evt);
    else if (evt.type === 'done') loadInst();   // the bar goes when the build call returns (No Shake's follow-up still logs after this)
  });
  api.onSettings(onSettingsChanged);
  refreshSfx(); loadInst();
  pushLog('Ready. Pick a hero and the skin whose look you want, then press Build & install.', 'dim');
  await refreshEnv();
  await startPython();
  if (!S.pyOk) pushLog('ERROR: ' + S.pyError, 'err');
  renderAll();
  if (srcReady() && S.pyOk && S.cfg.swAuto) rescan();
})();

try { api.onTask(e => { if (e && e.type === 'build-state') showStop(e.on); }); } catch (e) { /* no event channel */ }
$('#hero-search').addEventListener('input', e => { S.q = e.target.value; renderTree(); });
$('#hero-search').addEventListener('keydown', e => { if (e.key === 'Escape') { e.target.value = ''; S.q = ''; renderTree(); } });

Roles.bar(document.getElementById('rolebar'), { mode: 'filter', onPick: () => renderTree() });
Roles.load(api, () => renderTree());
api.portraits().then(m => { if (m) { PORT.map = m; renderInst(); } }).catch(() => {});

/* ---- No Shake sounds: is the installed No Shake mod's montage audio the Skin Swap choice? Fix makes only those montages again. */
const nsOk = async p => { const r = await p; if (r && r.error) throw new Error(r.error); return r; };
const refreshSfx = a => window.SfxCheck && window.SfxCheck.paint(a);

