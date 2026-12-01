'use strict';
/**
 * Mod conflict check for ~mods, built on `rivals-cli mods conflicts --assets --json` (the same check the Rivals Toolkit runs).
 * One call lists every file that more than one switched-on mod carries, with the mods in load order. No electron imports here.
 *
 * Load order (the Toolkit's rule): the highest _<number>_P patch number loads first (wins); with the same number the name that
 * sorts FIRST alphabetically wins. In every list below, index 0 is the mod whose copy of the file the game uses.
 *
 * "Merged": a file shared only by the No Shake mod and Skin Swap mods. That is intended: No Shake's montages carry Skin Swap's
 * sound retag, and Skin Swap leaves the shared files out of its own output. Everything else is a real conflict.
 */
const fs = require('fs');
const path = require('path');

/** `Name_9999999_P.pak`, `sub/Name_100_P.utoc.disabled` -> `name_9999999_p` (compare key) */
const baseName = n => String(n || '').replace(/\\/g, '/').split('/').pop().replace(/\.disabled$/i, '').replace(/\.(pak|utoc|ucas)$/i, '');
const nameKey = n => baseName(n).toLowerCase();
const prio = n => { const m = /_(\d+)_P$/i.exec(baseName(n)); return m ? +m[1] : -1; };       // a name without _N_P sits below every patch
/** sort() comparator: the mod that wins comes first */
const loadOrder = (a, b) => prio(b) - prio(a) || (nameKey(a) < nameKey(b) ? -1 : nameKey(a) > nameKey(b) ? 1 : 0);

/** the document of `mods conflicts --assets --json` -> a clean report, or throws */
function parseReport(doc) {
  if (!doc || typeof doc !== 'object' || !Array.isArray(doc.asset_conflicts)) throw new Error('rivals-cli returned no conflict report');
  const asset_conflicts = doc.asset_conflicts.filter(c => c && c.asset && Array.isArray(c.mods) && c.mods.length > 1)
    .map(c => ({ asset: String(c.asset), mods: [...c.mods].map(String).sort(loadOrder), overrides_game: !!c.overrides_game }));
  return { mods_scanned: Number(doc.mods_scanned) || 0, asset_conflicts, groups: Array.isArray(doc.groups) ? doc.groups : [] };
}
const findDoc = docs => (docs || []).find(d => d && !Array.isArray(d) && Array.isArray(d.asset_conflicts));

/** the mods No Shake installs: its name, and the `...Anim` variant of the old two-mod layout */
function noShakeNames(modName) {
  const n = baseName(modName || ''); if (!n) return [];
  const m = /^(.*)(_\d+_P)$/i.exec(n);
  return m ? [n, m[1] + 'Anim' + m[2]] : [n];
}
/** the Skin Swap mods recorded by the app: swap-mods.json {names:[...]} and swap-sfx.json {entries:[{name}]} */
function readSwapNames(dir) {
  const out = new Set(), rd = f => { try { return JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')); } catch { return null; } };
  const a = rd('swap-mods.json'); for (const n of (a && a.names) || []) out.add(String(n));
  const b = rd('swap-sfx.json'); for (const e of (b && b.entries) || []) if (e && e.name) out.add(String(e.name));
  return [...out];
}

/**
 * report (parseReport) + { noShakeNames, swapNames } -> {
 *   merged:[{asset, mods, overridesGame}], real:[{asset, mods, overridesGame}],
 *   mods:[{name, files, wins, overridden, merged, with:[names]}]   // real conflicts per mod, most files first
 *   scanned, summary }
 */
function classify(report, { noShakeNames: ns = [], swapNames: sw = [] } = {}) {
  const NS = new Set(ns.map(nameKey)), SW = new Set(sw.map(nameKey));
  const merged = [], real = [];
  for (const c of report.asset_conflicts) {
    const keys = c.mods.map(nameKey), item = { asset: c.asset, mods: c.mods, overridesGame: !!c.overrides_game };
    (keys.some(k => NS.has(k)) && keys.every(k => NS.has(k) || SW.has(k)) ? merged : real).push(item);
  }
  const by = new Map(), row = n => { const k = nameKey(n); if (!by.has(k)) by.set(k, { name: baseName(n), files: 0, wins: 0, overridden: 0, merged: 0, with: new Set() }); return by.get(k); };
  for (const c of real) c.mods.forEach((m, i) => { const r = row(m); r.files++; if (i === 0) r.wins++; else r.overridden++; for (const o of c.mods) if (o !== m) r.with.add(baseName(o)); });
  for (const c of merged) for (const m of c.mods) row(m).merged++;
  const mods = [...by.values()].map(r => ({ ...r, with: [...r.with].sort((a, b) => a.toLowerCase() < b.toLowerCase() ? -1 : 1) }))
    .sort((a, b) => b.files - a.files || b.merged - a.merged || (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : 1));
  const byCount = (a, b) => b.mods.length - a.mods.length || (a.asset < b.asset ? -1 : a.asset > b.asset ? 1 : 0);
  real.sort(byCount); merged.sort(byCount);
  const scanned = report.mods_scanned;
  let summary;
  if (scanned < 2) summary = `${scanned} switched-on mod${scanned === 1 ? '' : 's'} in ~mods: at least two are needed for a conflict.`;
  else if (!real.length && !merged.length) summary = `No file is carried by more than one of the ${scanned} switched-on mods.`;
  else summary = `${real.length} conflicting file${real.length === 1 ? '' : 's'}${merged.length ? `, ${merged.length} merged (Skin Swap + No Shake)` : ''} across ${scanned} switched-on mods.`;
  return { merged, real, mods, scanned, summary };
}

/** cli = Cli (app/lib/cli.js). One call; resolves to the parsed report (throws on a CLI error). */
async function checkConflicts(cli) {
  const r = await cli.run(['mods', 'conflicts', '--assets'], { json: true });
  const doc = findDoc(r.docs);
  if (!doc) throw new Error(r.error ? 'rivals-cli: ' + r.error : 'rivals-cli returned no conflict report');
  return parseReport(doc);
}

/** plain text of a classified result (for "Copy report") */
function toText(res, max = 100000) {
  const L = [res.summary, ''];
  if (res.real.length) { L.push('Conflicts (the first mod in each list is the one the game uses):'); for (const c of res.real.slice(0, max)) { L.push(`${c.asset}${c.overridesGame ? '  (the game\'s own file)' : ''}`); c.mods.forEach((m, i) => L.push(`    ${m}${i === 0 ? '  loads' : ''}`)); } L.push(''); }
  if (res.merged.length) { L.push(`Merged by design (${res.merged.length} file(s), Skin Swap + No Shake):`); for (const c of res.merged.slice(0, max)) L.push(`  ${c.asset}  <-  ${c.mods.join(', ')}`); L.push(''); }
  L.push('Load order: the highest _<number>_P loads first; with the same number the name that sorts first alphabetically.');
  return L.join('\n');
}

module.exports = { baseName, nameKey, prio, loadOrder, parseReport, findDoc, noShakeNames, readSwapNames, classify, checkConflicts, toText };
