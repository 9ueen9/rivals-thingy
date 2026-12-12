'use strict';
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const S = { cfg: {}, env: {}, ids: null, speed: null, dataDir: '', py: null };
const PRESETS = [['White', '#ffffff'], ['Lime', '#c6f135'], ['Cyan', '#22d3ee'], ['Sky', '#4c9aff'], ['Violet', '#a78bfa'], ['Pink', '#f472b6'], ['Red', '#ff5d5d'], ['Orange', '#ff9f43'], ['Amber', '#fbbf24'], ['Emerald', '#34d399'], ['Silver', '#e5e7eb']];
const SUFFIX = /_\d+_P$/;
const save = patch => { Object.assign(S.cfg, patch); return api.setSettings(patch); };
function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const stat = (ok, yes, no) => `<span class="stat ${ok ? 'ok' : 'bad'}">${ok ? yes : no}</span>`;
const fromText = f => f === 'toolkit' ? ' (from the Rivals Toolkit settings)' : f === 'bundled' ? ' (bundled with this app)' : f === 'downloaded' ? ' (newest from the online list)' : f === 'auto' ? ' (auto-detected)' : '';
const tog = (key, title, desc, dis) => `<div class="urow"><div><div class="t">${title}</div><div class="d">${desc}</div></div><div class="ctl"><button class="utog ${S.cfg[key] ? 'on' : ''}" data-set="${key}" ${dis ? 'disabled' : ''} aria-pressed="${!!S.cfg[key]}"></button></div></div>`;
const path = (id, title, statusHtml, desc, val, ph, extra = '') => `<div class="urow col"><div><div class="t">${title}${statusHtml || ''}</div><div class="d">${desc}</div></div><div class="pf"><input class="input mono" id="${id}" value="${esc(val)}" spellcheck="false" placeholder="${esc(ph || '')}"><button class="btn" id="${id}-b">Browse</button>${extra}</div></div>`;
const card = (title, hint, body) => `<section class="ucard"><h2>${title}${hint ? `<span class="hint">${hint}</span>` : ''}</h2>${body}</section>`;

function cardGeneral() {
  const e = S.env, c = S.cfg, cur = (c.accent || '#ffffff').toLowerCase(), isPreset = PRESETS.some(p => p[1] === cur);
  const sw = PRESETS.map(([n, col]) => { const [r, g, b] = [1, 3, 5].map(i => parseInt(col.slice(i, i + 2), 16)); const ink = (.2126 * r + .7152 * g + .0722 * b) > 120 ? '#11150a' : '#fff';
    return `<button class="swatch ${cur === col ? 'on' : ''}" style="--c:${col};--ink:${ink}" data-accent="${col}" title="${n}"></button>`; }).join('');
  return card('General', 'shared by every tool',
    path('set-cli', 'rivals-cli', stat(e.exeFound, 'found' + (e.cliVersion ? ' (v' + esc(e.cliVersion) + ')' : ''), 'not found'), (e.exeFound ? '<span class="mono">' + esc(e.exe) + '</span>' : 'Folder with rivals-cli.exe.') + (e.exeFound && !e.oodle ? '<div class="note">oo2core_9_win64.dll is missing next to rivals-cli.exe - it cannot read the game without it.</div>' : ''), c.cliDir, 'auto (bundled with this app)') +
    path('set-game', 'Marvel Rivals folder', stat(e.gameFound, 'found', 'not found'), 'The folder that contains <span class="mono">MarvelGame</span>' + esc(fromText(e.gameFrom)) + '.' + (e.gameFound ? '<br><span class="mono">' + esc(e.gameRoot) + '</span>' : ''), c.gameRoot, e.gameRoot || 'auto-detect / Rivals Toolkit setting') +
    path('set-usmap', '.usmap mappings', stat(e.usmapFound, 'found', 'not found'), "Lets rivals-cli read the game's files" + esc(fromText(e.usmapFrom)) + '.' + (e.usmapFound ? '<br><span class="mono">' + esc(e.usmap) + '</span>' : '') + ((e.usmapBad || []).length ? '<div class="note">rivals-cli could not load ' + esc(e.usmapBad.map(b => b.name.replace(/\+\+\+.*$/, '')).join(', ')) + ' (' + esc(e.usmapBad[0].why) + '), so an older file is used. A newer rivals-cli may be needed.</div>' : '') + (S.usmapNote || ''), c.usmap, 'auto', '<button class="btn ' + (S.usmapCls || '') + '" id="set-usmap-up">' + esc(S.usmapBtn || 'Update now') + '</button>') +
    `<div class="urow col"><div><div class="t">Accent color</div><div class="d">Buttons, toggles and highlights.</div></div><div class="swatches">${sw}</div>
      <div class="cust"><input type="color" id="acc-pick" value="${cur}" title="Custom color"><input class="input mono" id="acc-hex" value="${cur}" maxlength="7" spellcheck="false"><button class="btn" id="acc-reset">Reset</button>${isPreset ? '' : '<span class="muted small">Custom color</span>'}</div></div>` +
    cardThemes() +
    tog('refraction', 'Glass refraction (experimental)', 'Bends the background at card edges. Glass themes only.') +
    tog('keepBackup', 'Back up the mod being replaced', 'Keep a copy of the old mod before a build replaces it.') +
    path('set-backup', 'Backup folder', '', "Empty = the app's data folder.", c.backupDir, 'default') +
    tog('obfuscate', 'Obfuscate mods', "Packs mods like the game's own files.") +
    tog('verify', 'Check mods before installing', 'Nothing is replaced unless the new mod passes the checks.'));
}
function cardThemes() {
  const T = window.Themes; if (!T) return ''; const cur = T.get(S.cfg.theme).id, all = !!S.themeAll;
  return `<div class="urow col"><div class="thhd" data-themetoggle><div><div class="t">Theme</div><div class="d">Also sets the accent color.</div></div><span class="thcur">${esc(T.get(cur).name)} &middot; ${all ? 'Show less' : 'Show all'} <span class="car ${all ? 'open' : ''}">&#9662;</span></span></div><div class="thsc ${all ? 'all' : ''}" id="thsc">${T.list.map(t => T.preview(t, t.id === cur)).join('')}</div></div>`;
}
function cardSpeed() {
  const sp = S.speed || { speed: 'balanced', limits: { light: 1, balanced: 2, fast: 4 }, cpus: 0 }, cur = S.cfg.speed || sp.speed || 'balanced';
  const opt = (id, name, d) => `<button class="sp ${cur === id ? 'on' : ''}" data-speed="${id}"><b>${name}</b><div class="jobs">${sp.limits[id]} rivals-cli job${sp.limits[id] === 1 ? '' : 's'} at once</div><div class="d">${d}</div></button>`;
  return card('Speed', sp.cpus ? `${sp.cpus} CPU threads detected` : '',
    `<div class="urow col"><div><div class="t">How hard the app works</div><div class="d">How many jobs run at once. Applies from the next scan or build.</div></div>
      <div class="speedcards">${opt('light', 'Light', 'Gentle on the PC, slowest.')}${opt('balanced', 'Balanced', 'Good default.')}${opt('fast', 'Fast', 'Most cores, fastest.')}</div></div>`);
}
function cardSwap() {
  const c = S.cfg, e = S.env, game = c.source !== 'folder', ids = S.ids || {}, py = S.py;
  return card('Skin Swap', '',
    tog('swAuto', 'Run automatically on start', 'Read the game when the page opens.') +
    `<div class="urow"><div><div class="t">Take the files from</div><div class="d">Game: read straight from the game. Vanilla folder: files you extracted yourself.</div></div><div class="ctl"><div class="seg"><button data-source="game" class="${game ? 'on' : ''}">Game (rivals-cli)</button><button data-source="folder" class="${game ? '' : 'on'}">Vanilla folder</button></div></div></div>` +
    (game ? '' : path('set-vanilla', 'Vanilla folder', '', "Your extracted game files.", c.vanilla, '')) +
    `<div class="urow col"><div><div class="t">Extraction cache</div><div class="d">${game ? 'Files read from the game, reused until it updates.' : 'Not used while the source is a vanilla folder.'}<br><span class="mono">${esc(c.cacheDir || '')}</span></div></div><div class="pf"><button class="btn" id="set-reextract" ${game ? '' : 'disabled'}>Clear cache (re-read the game on the next Scan)</button><button class="btn" id="set-opencache">Open folder</button></div></div>` +
    tog('install', 'Install into the game', 'Put the mod in <span class="mono">~mods</span>. Close the game first.') +
    `<div class="urow col"><div><div class="t">MVP scene mod name${S.cfg.swMvpName && !SUFFIX.test(S.cfg.swMvpName) ? ' <span class="stat warn">must end with _9999999_P</span>' : ''}</div><div class="d">Shared mod for all MVP scene swaps. Must end with <span class="mono">_&lt;number&gt;_P</span>.</div></div><input class="input mono" id="set-mvpname" value="${esc(S.cfg.swMvpName || '')}" spellcheck="false"></div>` +
    tog('keepLoose', 'Also keep a loose mod folder', 'Also save the unpacked mod folder. Always on when installing is off.', !c.install) +
    path('set-out', 'Output folder', '', 'Where loose mod folders go.', c.outDir, '') +
    `<div class="urow col"><div><div class="t">Hero names &amp; skin IDs <span class="stat ${ids.kind === 'bundled' ? 'warn' : 'ok'}">${ids.kind === 'online' ? 'online list' : ids.kind === 'custom' ? 'your file' : 'bundled copy'}</span></div>
      <div class="d">From the online list, with a bundled copy as backup.<br><span class="mono">${esc(ids.path || '')}</span>${ids.at ? '<br>Last updated ' + new Date(ids.at).toLocaleString() + (ids.meta && ids.meta.heroes ? ` - ${ids.meta.heroes} heroes, ${ids.meta.skins} skins` : '') : ''}</div></div>
      <div class="pf"><button class="btn" id="set-ids-up">Update now</button><button class="btn" id="set-ids-b">Use my own file...</button><button class="btn" id="set-ids-r">Use online list</button></div></div>` +
    tog('autoUpdateIds', 'Update the hero list automatically', 'Checked at most every 12 hours.') +
    `<div class="urow col"><div><div class="t">Python${py ? stat(py.ok, py.builtin ? 'built-in engine ready, no Python needed' : 'Python ' + esc(py.version || '') + ' ready', 'not found') : ''}</div><div class="d">${py ? (py.ok ? '<span class="mono">' + esc(py.python || '') + '</span><br>' : esc(py.error || '') + '<br>') : ''}Empty = auto-detect.</div></div>
      <div class="pf"><input class="input mono" id="set-py" value="${esc(c.pythonPath)}" spellcheck="false" placeholder="auto-detect"><button class="btn" id="set-py-b">Browse</button><button class="btn" id="set-py-r">Re-detect</button></div></div>`);
}
function cardImpact() {
  const c = S.cfg, bad = c.modName && !SUFFIX.test(c.modName);
  return card('No Impact', '',
    tog('niOther', 'Scan non-ability and unnamed assets', 'Also list MVP, Lobby, Emote and unnamed effects.') +
    tog('niAuto', 'Run automatically on start', 'Scan when the page opens.') +
    `<div class="urow col"><div><div class="t">Effect keywords</div><div class="d">Effects with these words in the name are listed. Comma separated.</div></div><input class="input mono" id="set-kw" value="${esc((c.keywords || []).join(', '))}" spellcheck="false"></div>` +
    `<div class="urow col"><div><div class="t">Non-ability keywords</div><div class="d">Effects with these words go under "Non-ability assets". Comma separated.</div></div><input class="input mono" id="set-na" value="${esc((c.nonAbility || []).join(', '))}" spellcheck="false"></div>`);
}
function cardShake() {
  return card('No Shake', '',
    tog('nsAutoRun', 'Run automatically on start', 'Scan when the page opens and rebuild after a game update.') +
    tog('nsSfxCheck', 'Check No Shake sounds for Skin Swap', 'Warn when No Shake sounds differ from Skin Swap.') +
    tog('nsAutoSfx', 'Update No Shake sounds after a Skin Swap build', 'Fix the swapped hero in No Shake automatically.'));
}
function cardHitmarker() {
  return card('Hitmarker', '',
    tog('hmAuto', 'Run automatically on start', 'Read the reticle files when the page opens.') +
    tog('hmInstall', 'Install into the game', 'Put the mod in <span class="mono">~mods</span>. Off: save a zip or folder.') +
    `<div class="urow col"><div><div class="t">Scan cache</div><div class="d">Reticle files read from the game.<br><span class="mono">${esc(S.cfg.hmCacheDir || '')}</span></div></div><div class="pf"><button class="btn" id="set-hmcache">Clear scan cache</button></div></div>`);
}
function cardConflicts() {
  return card('Conflicts', '', tog('cfAfterBuild', 'Check for conflicts after a build', 'Run the conflict check after each install.'));
}
function cardFeatures() {
  const pages = S.cfg.allPages || [], custom = S.cfg.pagesOrder != null || S.cfg.pagesOff != null;
  return `<section class="ucard"><h2>Features<span class="hint">Drag to reorder, or Alt+Up / Alt+Down on a handle. Right-click a tab in the side menu for the same.</span><button class="btn" id="feat-reset" style="margin-left:auto;height:26px" ${custom ? '' : 'disabled'}>Reset to default</button></h2>` +
    pages.map(p => `<div class="urow frow" data-fid="${esc(p.id)}"><button class="grip" data-grip="${esc(p.id)}" title="Drag to reorder (Alt+Up / Alt+Down)" aria-label="Move ${esc(p.label)}">&#8942;&#8942;</button><div><div class="t">${esc(p.label)}</div></div><div class="ctl"><button class="utog ${p.on ? 'on' : ''}" data-feat="${esc(p.id)}" aria-pressed="${!!p.on}"></button></div></div>`).join('') + '</section>';
}
function saveOrder(ids, focusId) {   // draws the new order at once, saves it in the background
  const by = new Map((S.cfg.allPages || []).map(p => [p.id, p]));
  S.cfg.allPages = ids.map(id => by.get(id)).filter(Boolean); S.cfg.pagesOrder = ids; render();
  const g = focusId && document.querySelector(`[data-grip="${focusId}"]`); if (g) g.focus();
  return api.setSettings({ pagesOrder: ids }).then(() => api.getSettings()).then(c => { S.cfg = c; render(); if (g) { const n = document.querySelector(`[data-grip="${focusId}"]`); if (n) n.focus(); } }).catch(() => {});
}
Sortable.attach(document.getElementById('cards'), { item: '.frow', handle: '.grip', onMove: (from, to, byKey) => {
  const ids = (S.cfg.allPages || []).map(p => p.id), id = ids[from]; ids.splice(from, 1); ids.splice(to, 0, id); saveOrder(ids, byKey ? id : null);
} });
function cardPreset() {
  return card('Preset', 'No Shake abilities and No Impact selection',
    `<div class="urow"><div><div class="t">Save or bring back your choices</div><div class="d">One file with which abilities are on or off in No Shake (including CameraInterp) and your No Impact selection. Import it before a new build.</div></div><div class="pf"><button class="btn" id="preset-export">Export preset</button><button class="btn" id="preset-import">Import preset</button></div></div>`);
}
function cardAbout() {
  return card('About', '', `<div class="urow"><div><div class="t">Rivals Mods Suite ${esc(S.cfg.version || '')}</div><div class="d">Data folder: <span class="mono">${esc(S.dataDir || '')}</span></div></div><div class="ctl"><button class="btn" id="open-data">Open folder</button></div></div>`);
}
function render() {
  const keep = document.activeElement && document.activeElement.id, top = $('#page').scrollTop, ts = (document.getElementById('thsc') || {}).scrollTop || 0;
  $('#cards').innerHTML = cardGeneral() + cardFeatures() + cardSpeed() + cardSwap() + cardImpact() + cardShake() + cardHitmarker() + cardConflicts() + cardPreset() + cardAbout();
  $('#page').scrollTop = top; fitThemes(ts); if (keep) { const el = document.getElementById(keep); if (el && el.focus) el.focus(); }
}
function fitThemes(ts) {
  const n = document.getElementById('thsc'); if (!n) return; const c = n.querySelector('.thc'); if (!c) return;
  if (S.themeAll) { n.style.maxHeight = ''; return; }
  n.style.maxHeight = (c.offsetHeight + 6) + 'px'; n.scrollTop = ts;
}
async function refreshEnv() { S.env = await api.env(); render(); }
async function loadAll() {
  const [cfg, env, ids, speed, dir] = await Promise.all([api.getSettings(), api.env(), api.idsInfo(), api.speedInfo(), api.dataDir()]);
  S.cfg = cfg; S.env = env; S.ids = ids && !ids.error ? ids : null; S.speed = speed && !speed.error ? speed : null; S.dataDir = typeof dir === 'string' ? dir : ''; applyAccent(S.cfg.accent);
}
const list = v => v.split(',').map(x => x.trim()).filter(Boolean);

document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if ((el = t.closest('[data-set]')) && !el.disabled) { await save({ [el.dataset.set]: !S.cfg[el.dataset.set] }); return render(); }
  if (t.closest('#feat-reset')) { await save({ pagesOrder: null, pagesOff: null }); S.cfg = await api.getSettings(); return render(); }
  if ((el = t.closest('[data-feat]'))) { const off = (S.cfg.allPages || []).filter(p => !p.on).map(p => p.id), id = el.dataset.feat, i = off.indexOf(id); if (i < 0) off.push(id); else off.splice(i, 1); await save({ pagesOff: off }); S.cfg = await api.getSettings(); return render(); }
  if ((el = t.closest('[data-speed]'))) { await save({ speed: el.dataset.speed }); S.speed = await api.speedInfo(); toast('Speed: ' + el.dataset.speed); return render(); }
  if ((el = t.closest('[data-source]'))) { if (el.dataset.source === (S.cfg.source || 'game')) return; await save({ source: el.dataset.source, hero: '', skin: '' }); return refreshEnv(); }
  if ((el = t.closest('[data-themetoggle]'))) { S.themeAll = !S.themeAll; return render(); }
  if ((el = t.closest('button.thc[data-theme]'))) { const th = window.Themes.get(el.dataset.theme); window.Themes.apply(th.id); applyAccent(th.accent); await save({ theme: th.id, accent: th.accent }); return render(); }
  if ((el = t.closest('[data-accent]'))) { applyAccent(el.dataset.accent); await save({ accent: el.dataset.accent }); return render(); }
  const id = (t.closest('button') || {}).id;
  const pickDir = async (key, title, after) => { const p = await api.pickFolder(title, S.cfg[key]); if (p) { await save({ [key]: p }); if (after) await after(); render(); } };
  switch (id) {
    case 'set-cli-b': return pickDir('cliDir', 'Rivals Toolkit folder (contains rivals-cli.exe)', refreshEnv);
    case 'set-game-b': return pickDir('gameRoot', 'Marvel Rivals folder (contains MarvelGame)', refreshEnv);
    case 'set-usmap-up': { const b = $('#set-usmap-up'); b.disabled = true; b.textContent = 'Checking...'; let r; try { r = await api.usmapUpdate(); } catch (e) { r = { error: String(e.message || e) }; } S.cfg = await api.getSettings(); await refreshEnv();
      const rej = (r.rejected || []).map(x => `<div>rivals-cli could not load ${esc(String(x.name).replace(/\+\+\+.*$/, ''))}: ${esc(x.why)}</div>`).join('');
      const upd = r.ok && r.used && (r.fresh || r.replaced);                  // the file in use just changed
      S.usmapNote = upd ? `<div class="note ok">Updated! Now using build ${r.build}.${rej}</div>` : r.ok ? `<div class="note${r.used !== false && !(r.rejected || []).length ? ' ok' : ''}">Newest on GitHub: build ${r.build}${r.listed ? ' (' + r.listed + ' files listed)' : ''}. ${r.fresh ? 'Downloaded just now.' : 'Already downloaded.'} ${r.replaced ? 'The older file you had picked (' + esc(r.replaced) + ') is no longer pinned. ' : ''}${r.used === false ? 'Not in use (a file picked by hand, or an older one is preferred).' : r.used ? 'In use.' : ''}${rej}</div>` : `<div class="note">Update failed: ${esc(String(r.error || 'unknown error'))}</div>`;
      S.usmapBtn = upd ? 'Updated!' : r.ok ? (r.fresh ? 'Downloaded and in use: ' : r.used === false ? 'Newest is ' + r.build + ' - not used: ' : 'Up to date: ') + r.build : 'Failed - see below'; S.usmapCls = upd ? 'okbtn' : !r.ok ? 'badbtn' : ''; render && render(); clearTimeout(S.usmapT); S.usmapT = setTimeout(() => { S.usmapBtn = S.usmapCls = ''; render && render(); }, 8000); return; }
    case 'set-usmap-b': { const p = await api.pickFile('Mappings file (.usmap)', [{ name: 'usmap', extensions: ['usmap'] }]); if (p) { await save({ usmap: p }); await refreshEnv(); } return; }
    case 'set-backup-b': return pickDir('backupDir', 'Backup folder');
    case 'set-out-b': return pickDir('outDir', 'Folder for loose mods');
    case 'set-vanilla-b': { const p = await api.pickFolder('Folder with the vanilla Blueprint files (searched recursively)', S.cfg.vanilla); if (p) { await save({ vanilla: p, hero: '', skin: '' }); render(); } return; }
    case 'acc-reset': applyAccent('#ffffff'); await save({ accent: '#ffffff' }); return render();
    case 'preset-export': { const f = await api.presetExport(); if (f) toast('Preset saved', 3000); return; }
    case 'preset-import': {
      let r; try { r = await api.presetImport(); } catch (e) { return toast(String(e && e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, ''), 4200); }
      if (!r) return;
      await save({ ...r.noshake, niPresetAt: Date.now() }); toast('Preset imported - the next build uses it', 3600); return;
    }
    case 'set-reextract': await api.clearSwapCache(); return toast('Cache cleared - press Scan in Skin Swap to read the game again', 4200);
    case 'set-opencache': return (await api.openPath(S.cfg.cacheDir)) || toast('Nothing extracted yet');
    case 'set-hmcache': await api.clearHitmarkerCache(); return toast('Scan cache cleared - press Scan in Hitmarker', 4200);
    case 'set-ids-b': { const p = await api.pickFile('Hero ID list (MarvelRivalsCharacterIDs.md)', [{ name: 'markdown / text', extensions: ['md', 'txt'] }]); if (p) { await save({ ids: p }); S.ids = await api.idsInfo(); render(); } return; }
    case 'set-ids-r': await save({ ids: '' }); S.ids = await api.idsInfo(); return render();
    case 'set-ids-up': { toast('Downloading...'); const r = await api.idsUpdate(); S.ids = await api.idsInfo(); render(); toast(r && r.ok ? `Updated: ${r.heroes} heroes, ${r.skins} skins` : 'Could not update: ' + ((r && r.error) || 'unknown error'), 4200); return; }
    case 'set-py-b': { const p = await api.pickFile('Python executable', [{ name: 'python', extensions: ['exe', '*'] }]); if (p) { await save({ pythonPath: p }); return redetect(); } return; }
    case 'set-py-r': return redetect();
    case 'open-data': return api.openPath(S.dataDir);
  }
});
async function redetect() { S.py = await api.startPython(); render(); }

document.addEventListener('input', ev => {
  const id = ev.target.id;
  if (id === 'acc-pick') { applyAccent(ev.target.value); $('#acc-hex').value = ev.target.value; document.querySelectorAll('.swatch').forEach(b => b.classList.remove('on')); }
  else if (id === 'acc-hex') { let v = ev.target.value.trim(); if (v && v[0] !== '#') v = '#' + v; if (/^#[0-9a-f]{6}$/i.test(v)) { applyAccent(v); $('#acc-pick').value = v.toLowerCase(); document.querySelectorAll('.swatch').forEach(b => b.classList.toggle('on', b.dataset.accent === v.toLowerCase())); save({ accent: v.toLowerCase() }); } }
});
document.addEventListener('change', async ev => {
  const id = ev.target.id, v = (ev.target.value || '').trim();
  if (id === 'acc-pick') { await save({ accent: v.toLowerCase() }); return render(); }
  if (id === 'set-cli') { await save({ cliDir: v }); return refreshEnv(); }
  if (id === 'set-game') { await save({ gameRoot: v }); return refreshEnv(); }
  if (id === 'set-usmap') { await save({ usmap: v }); return refreshEnv(); }
  if (id === 'set-backup') return save({ backupDir: v });
  if (id === 'set-out') return save({ outDir: v });
  if (id === 'set-vanilla' && v !== S.cfg.vanilla) return save({ vanilla: v, hero: '', skin: '' });
  if (id === 'set-py') { await save({ pythonPath: v }); return redetect(); }
  if (id === 'set-mvpname') {
    if (!SUFFIX.test(v)) { toast('The name must end with _9999999_P (or another _<number>_P)', 4200); return render(); }
    const old = S.cfg.swMvpName || 'zMvpScenes_9999999_P'; if (v === old) return render();
    if (!await AppModal.confirm('Rename the MVP scene mod?', `<span class="mono">${AppModal.esc(old)}</span><br>becomes<br><span class="mono">${AppModal.esc(v)}</span><br><br>The installed mod's files are renamed now. Close Marvel Rivals first.`, 'Rename')) return render();
    await save({ swMvpName: v });
    try { const r = await api.mvpSync(); toast(r && r.none ? 'Name saved (no MVP scene swap is installed yet)' : 'MVP scene mod renamed to ' + v, 3600); } catch (e) { toast('Name saved, but the mod could not be renamed: ' + (e.message || e), 5000); }
    return render(); }
  if (id === 'set-kw') return save({ keywords: list(v) });
  if (id === 'set-na') return save({ nonAbility: list(v) });
});
// another page changed a setting (for example the accent): follow it
api.onSettings(async keys => { try { const cfg = await api.getSettings(); S.cfg = cfg; applyAccent(cfg.accent); if (!document.activeElement || document.activeElement.tagName !== 'INPUT') render(); } catch {} });

(async function init() { try { await loadAll(); } catch (e) { toast('Could not read the settings: ' + e.message); } render(); })();
