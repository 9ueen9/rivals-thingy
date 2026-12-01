'use strict';
/**
 * Ability names from the game's own string tables: Marvel/Content/Marvel/Data/StringTable/Hero_ST/<hero>/604_Ability_<hero>_ST.
 *   MarvelAbilityTable_105451_TName = "..."   (the id is the ability folder id No Shake already uses)
 * The game ships these in its source language (Chinese). English names are not readable through rivals-cli (they are in .locres files),
 * so data/ability-names-en.json can hold your own English names: { "105451": "Phoenix Force" }. Shown name: English > file-name guess > game text.
 */
const fs = require('fs');
const path = require('path');
const X = require('../../lib/extract');

const tablePath = h => `Marvel/Content/Marvel/Data/StringTable/Hero_ST/${h}/604_Ability_${h}_ST.uasset`;
/** text of `asset dump` -> { id: name } (the first name found for an id wins) */
function parse(text) {
  const out = {}; const re = /^\s*(?:MarvelAbilityTable|\d{4}_AbilityTable)_(\d{5,8})_TName\s*=\s*"(.*)"\s*$/;
  for (const l of String(text || '').split(/\r?\n/)) { const m = re.exec(l); if (m && m[2] && !(m[1] in out)) out[m[1]] = m[2]; }
  return out;
}
function english(file = path.join(__dirname, 'data', 'ability-names-en.json')) {
  try { const j = JSON.parse(fs.readFileSync(file, 'utf8')); const o = {}; for (const [k, v] of Object.entries(j)) if (/^\d{5,8}$/.test(k) && typeof v === 'string' && v.trim()) o[k] = v.trim(); return o; } catch { return {}; }
}
/** the name of an ability folder: its own id, else the first 6 digits of a longer id */
const pick = (map, id) => (map[id] !== undefined ? map[id] : (String(id).length > 6 && map[String(id).slice(0, 6)] !== undefined ? map[String(id).slice(0, 6)] : ''));

/** reads the table of each hero (one `asset dump` each); a hero with no readable table is skipped. -> { names:{id:name}, read, missing:[hero] } */
async function load({ cli, heroes, jobs = 1, stopped = () => false }) {
  const names = {}, missing = []; let read = 0;
  await X.pool(jobs, heroes.length, async i => {
    if (stopped()) return; const h = heroes[i];
    const r = await cli.run(['asset', 'dump', '--from', 'game', tablePath(h)]);
    const m = r.code === 0 ? parse(r.out) : {}; if (!Object.keys(m).length) { missing.push(h); return; }
    read++; Object.assign(names, m);
  }, stopped);
  return { names, read, missing };
}
/** puts the names on the plan's abilities: label (English > existing guess > game text) and nameZh (the game's text, always) */
function apply(plan, names, en = {}) {
  let n = 0;
  for (const h of plan.heroes) for (const a of h.abilities) {
    if (!/^\d{5,8}$/.test(a.dirId)) continue;
    const zh = pick(names, a.dirId), e = pick(en, a.dirId);
    if (zh) a.nameZh = zh;
    if (e) { a.label = e; a.named = true; n++; } else if (!a.label && zh) { a.label = zh; a.named = true; n++; } else if (a.label) n++;
  }
  return n;
}
module.exports = { tablePath, parse, english, pick, load, apply };
