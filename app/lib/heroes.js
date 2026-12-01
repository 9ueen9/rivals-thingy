'use strict';
/* Hero names: the bundled list (noimpact/data/heroes.json) plus every hero the ids lists name, so a hero added to the game shows up
   as soon as the list the Skin Swap page uses has it. Lists: the one set in the settings, the downloaded one, the bundled one. */
const fs = require('fs');
const path = require('path');
const pretty = n => { n = String(n || '').trim(); if (!n || n !== n.toUpperCase()) return n; return n.toLowerCase().replace(/(^|[\s\-(:])([a-z])/g, (_m, a, b) => a + b.toUpperCase()); };
/** text of an ids list (markdown table or tab list) -> { '1067': 'Gorr' } */
function parseHeroes(text) {
  const out = {};
  for (const line of String(text || '').split(/\r?\n/)) {
    const cells = (line.includes('|') ? line.trim().replace(/^\||\|$/g, '').split('|') : line.split('\t')).map(c => c.trim());
    if (cells.length >= 3 && /^\d{4}$/.test(cells[0]) && /^\d{7}$/.test(cells[2]) && cells[1] && !out[cells[0]]) out[cells[0]] = pretty(cells[1]);
  }
  return out;
}
/** base names + the lists' heroes ('1067' -> 'Gorr'); a list never renames a hero the base list already names */
function load(base, files) {
  const out = { ...base };
  for (const f of files) { try { const h = parseHeroes(fs.readFileSync(f, 'utf8')); for (const [id, n] of Object.entries(h)) if (!out[id]) out[id] = n; } catch { /* list not there */ } }
  return out;
}
/** change `target` (an object other code holds on to) into the current names, and return the ids that are new */
const seen = new WeakMap();
function refresh(target, base, files) {
  const sig = files.map(f => { try { const st = fs.statSync(f); return f + ':' + st.size + ':' + st.mtimeMs; } catch { return f + ':-'; } }).join('|');
  if (seen.get(target) === sig) return [];
  seen.set(target, sig);
  const now = load(base, files), added = [];
  for (const k of Object.keys(now)) if (!(k in target)) added.push(k);
  for (const k of Object.keys(target)) if (!(k in now)) delete target[k];
  Object.assign(target, now);
  return added;
}
module.exports = { parseHeroes, load, refresh, pretty };
