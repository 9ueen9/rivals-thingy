'use strict';
/**
 * Skin Swap mods built before the sound choice was recorded (or renamed by hand) leave no entry in swap-sfx.json.
 * The swapper names its mods <Hero>_<skin>_9999999_P  (or <Hero>_<skin>_on_<slot>_9999999_P), so the installed mods
 * tell which hero wears which skin - the sound choice is that skin, onto the slot the look was put on.
 */
const norm = s => String(s || '').replace(/[^A-Za-z0-9]+/g, '').toLowerCase();

/** the hero a mod name starts with once a prefix of the user's own ("zz_", "!!") is left out: the longest hero name the name ends with */
function heroOf(byName, text) {
  const t = norm(text); if (byName.has(t)) return byName.get(t);
  let best = '';
  for (const k of byName.keys()) if (k.length > best.length && t.endsWith(k)) best = k;
  return best ? byName.get(best) : '';
}
/** -> [{char, sfx, target, name, detected:true}] one per hero (the first mod found); heroes = { '1045': 'Namor', ... } */
function detectSwapMods(modNames, heroes) {
  const byName = new Map(Object.entries(heroes || {}).map(([id, n]) => [norm(n), id]));
  const out = new Map();
  for (const raw of modNames || []) {
    const name = String(raw || '').replace(/\.pak$/i, '');
    const m = /^!*(.+?)_(\d{3})(?:_on_(\d{3}))?_\d+_P$/i.exec(name); if (!m) continue;
    const char = heroOf(byName, m[1]); if (!char || out.has(char)) continue;
    out.set(char, { char, sfx: m[2], target: m[3] || '001', name, detected: true });
  }
  return [...out.values()];
}
/** recorded entries first; a hero without one takes the detected entry */
function mergeSwapSfx(recorded, detected) {
  const have = new Set((recorded || []).map(e => e.char));
  return [...(recorded || []), ...(detected || []).filter(e => !have.has(e.char))];
}
module.exports = { detectSwapMods, mergeSwapSfx, heroOf };
