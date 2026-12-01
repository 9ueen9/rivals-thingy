'use strict';
/** Skin names for messages ("Retro X-Uniform" instead of "skin 501"), from the list the Skin Swap page uses. */
const fs = require('fs');
const pretty = n => { n = String(n || '').trim(); if (!n || n !== n.toUpperCase()) return n; return n.toLowerCase().replace(/(^|[\s\-(:])([a-z])/g, (_m, a, b) => a + b.toUpperCase()); };
/** text of the ids list (markdown table or the bundled tab list) -> Map('1045501' -> 'Retro X-Uniform') */
function parseSkinNames(text) {
  const m = new Map();
  for (const line of String(text || '').split(/\r?\n/)) {
    const cells = line.split(/\t|\|/).map(x => x.trim()).filter(Boolean);
    for (let i = 0; i + 1 < cells.length; i++) if (/^\d{7}$/.test(cells[i]) && !/^\d+$/.test(cells[i + 1]) && !m.has(cells[i])) m.set(cells[i], pretty(cells[i + 1]));
  }
  return m;
}
const loadSkinNames = files => { for (const f of files) { try { const m = parseSkinNames(fs.readFileSync(f, 'utf8')); if (m.size > 50) return m; } catch { /* next file */ } } return new Map(); };
/** 'Retro X-Uniform' for hero 1045 + skin 501; the default skin is 'Default'; unknown -> 'skin 501' */
const skinLabel = (names, char, skin) => skin === '001' ? 'Default' : (names && names.get(String(char) + String(skin))) || 'skin ' + skin;
module.exports = { parseSkinNames, loadSkinNames, skinLabel, pretty };
