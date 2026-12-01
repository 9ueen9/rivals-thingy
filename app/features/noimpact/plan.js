'use strict';
/* Pure functions (no Electron, no CLI) so they can be tested on their own. */

const norm = p => String(p).replace(/\\/g, '/');
/** identity of a package: path without extension, lower case */
const keyOf = p => norm(p).replace(/\.(uasset|uexp|umap|ubulk)$/i, '').toLowerCase();
const baseName = p => norm(p).split('/').pop().replace(/\.(uasset|uexp|umap)$/i, '');
const withExt = p => (/\.uasset$/i.test(p) ? norm(p) : norm(p) + '.uasset');

const isSystemName = p => /^NS_/i.test(baseName(p));
const heroOf = p => { const m = /\/Characters\/(\d{4})(?:\/|$)/i.exec(norm(p)); return m ? m[1] : null; };

/* ---- ability vs non-ability ------------------------------------------------------------------------------------
 * A system is "non-ability" when its path/name contains one of the configured keywords as whole words
 * (MVP, Chronovium, Lobby, Emote, Activity, GameMode by default). "GameMode" matches the folder GameMode and the name
 * LobbyShow matches Lobby; plural -s is accepted (Emotes). */
const DEFAULT_NON_ABILITY = ['MVP', 'Chronovium', 'Lobby', 'Emote', 'Activity', 'GameMode'];
const CAT_LABEL = { activity: 'Event', gamemode: 'Game mode' };
const words = s => norm(s).replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
function hasWords(hay, needle) {
  if (!needle.length) return false;
  for (let i = 0; i + needle.length <= hay.length; i++) {
    let ok = true;
    for (let j = 0; j < needle.length && ok; j++) ok = hay[i + j] === needle[j] || hay[i + j] === needle[j] + 's';
    if (ok) return true;
  }
  return false;
}
/** label of the first matching keyword, or '' when the system is an ability effect */
function nonAbilityCat(p, keywords) {
  const hay = words(String(p).replace(/\.(uasset|umap)$/i, ''));
  for (const kw of keywords || []) {
    const k = String(kw).trim(); if (!k) continue;
    if (hasWords(hay, words(k))) return CAT_LABEL[k.toLowerCase().replace(/\s+/g, '')] || k;
  }
  return '';
}

function areaOf(p) {
  const s = norm(p);
  if (/\/Slots\/UpgradedSkinFX\//i.test(s)) return 'Skin FX';
  if (/\/VFX\/Activity\//i.test(s)) return 'Event';
  if (/\/VFX\/GameMode\//i.test(s)) return 'Game mode';
  if (/\/MarvelGAS\//i.test(s)) return 'GAS';
  if (/\/MVP\//i.test(s)) return 'MVP';
  return 'Ability';
}

/** Index of every Niagara system the game ships under a hero's folders (all of them, not just hit effects). */
function buildIndex(entries) {
  const byKey = new Map();
  for (const e of entries) {
    if (typeof e !== 'string') continue;
    const p = norm(e);
    if (!/\.uasset$/i.test(p) || !isSystemName(p) || !heroOf(p)) continue;
    byKey.set(keyOf(p), p);
  }
  return byKey;
}

function keywordRegex(words) {
  const list = (words || []).map(w => String(w).trim()).filter(Boolean).map(w => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  return list.length ? new RegExp(list.join('|'), 'i') : null;
}

/**
 * What the list shows: systems whose name matches a keyword, plus anything selected or in the preset.
 * status flags: sel (currently selected), preset (was in the original mod), isNew (not in the reviewed baseline),
 * missing (selected/preset but no longer shipped by the game).
 */
function buildCandidates({ index, keywords, selected, preset, baseline, nonAbility }) {
  const na = nonAbility || DEFAULT_NON_ABILITY;
  const re = keywordRegex(keywords);
  const sel = selected instanceof Set ? selected : new Set(selected || []);
  const pre = preset instanceof Set ? preset : new Set(preset || []);
  const base = baseline instanceof Set ? baseline : new Set(baseline || []);
  const haveBaseline = base.size > 0;
  const out = [];
  for (const [key, p] of index) {
    const wanted = (re && re.test(baseName(p))) || sel.has(key) || pre.has(key);
    if (!wanted) continue;
    const cat = nonAbilityCat(p, na);
    out.push({ key, path: p, name: baseName(p), hero: heroOf(p), area: areaOf(p), cb: /_CB$/i.test(baseName(p)),
      group: cat ? 'other' : 'ability', cat, preset: pre.has(key), isNew: haveBaseline && !base.has(key), missing: false });
  }
  const gone = new Set([...sel, ...pre].filter(k => !index.has(k)));
  for (const key of gone) { const cat = nonAbilityCat(key, na);
    out.push({ key, path: key, name: key.split('/').pop(), hero: heroOf(key), area: areaOf(key), cb: /_cb$/i.test(key),
      group: cat ? 'other' : 'ability', cat, preset: pre.has(key), isNew: false, missing: true }); }
  // abilities first (by hero), then the non-ability assets (by category, then hero)
  out.sort((a, b) => (a.group === b.group ? 0 : a.group === 'ability' ? -1 : 1)
    || (a.group === 'other' ? a.cat.localeCompare(b.cat) : 0)
    || (a.hero || '').localeCompare(b.hero || '') || a.path.toLowerCase().localeCompare(b.path.toLowerCase()));
  return out;
}

/**
 * Batches the selected packages into as few `asset sweep` calls as possible. A sweep takes ONE `--filter` text, so a
 * folder can be swept in one go only when every Niagara system inside it is selected; anything else is swept by its
 * own exact path. `allSystems` is every system the game ships (paths), `selectedPaths` the ones to change.
 */
function planGroups(selectedPaths, allSystems) {
  const sel = new Set(selectedPaths.map(keyOf));
  const dirTotal = new Map(), dirSel = new Map();
  const dirsOf = p => {
    const segs = norm(p).split('/'); segs.pop();
    const ci = segs.findIndex(s => s.toLowerCase() === 'characters');
    const dirs = []; let acc = '';
    segs.forEach((s, i) => { acc += s + '/'; if (ci >= 0 && i >= ci + 2) dirs.push(acc); });   // at least Characters/<hero>/<next>
    return dirs;
  };
  for (const p of allSystems) for (const d of dirsOf(p)) { const k = d.toLowerCase(); dirTotal.set(k, (dirTotal.get(k) || 0) + 1); }
  const selPaths = selectedPaths.map(withExt);
  for (const p of selPaths) for (const d of dirsOf(p)) { const k = d.toLowerCase(); dirSel.set(k, (dirSel.get(k) || 0) + 1); }
  // a folder is sweepable when it holds at least 2 selected systems and no unselected one
  const valid = [...dirSel.entries()].filter(([d, n]) => n >= 2 && dirTotal.get(d) === n).map(([d]) => d)
    .sort((a, b) => a.split('/').length - b.split('/').length || a.localeCompare(b));
  const chosen = [];
  for (const d of valid) if (!chosen.some(c => d.startsWith(c))) chosen.push(d);
  const groups = []; const covered = new Set();
  for (const d of chosen) {
    const members = selPaths.filter(p => p.toLowerCase().startsWith(d));
    members.forEach(p => covered.add(keyOf(p)));
    groups.push({ kind: 'dir', filter: d, expect: members.map(keyOf) });
  }
  for (const p of selPaths) if (!covered.has(keyOf(p))) groups.push({ kind: 'file', filter: p, expect: [keyOf(p)] });
  return groups;
}

module.exports = { DEFAULT_NON_ABILITY, nonAbilityCat, norm, keyOf, baseName, withExt, heroOf, areaOf, isSystemName, buildIndex, buildCandidates, planGroups, keywordRegex };
