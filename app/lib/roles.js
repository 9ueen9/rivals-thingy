'use strict';
/**
 * Hero roles (Vanguard / Duelist / Strategist) read from the game's own hero table, so a new hero or a role change after a game update
 * shows up without a patch. Saved per game version (a few hundred bytes); shared/roles.json is only the fallback when the table cannot be read.
 */
const path = require('path');
const fs = require('fs');

const TABLE = 'Marvel/Content/Marvel/Data/DataTable/MarvelHeroTable.uasset';
const ROLES = [{ id: 'vanguard', label: 'Vanguard' }, { id: 'duelist', label: 'Duelist' }, { id: 'strategist', label: 'Strategist' }];
const BY_NUM = { 1: 'vanguard', 2: 'duelist', 3: 'strategist' };
const CACHE_V = 1;

function roleOf(v) {
  if (v == null) return null;
  if (typeof v === 'number' || /^\d+$/.test(String(v))) return BY_NUM[Number(v)] || null;
  const s = String(v).toLowerCase();                                  // a named enum, should the game ever switch to one
  if (/tank|vanguard/.test(s)) return 'vanguard'; if (/duel|damage|dps/.test(s)) return 'duelist'; if (/support|strateg|heal/.test(s)) return 'strategist';
  return null;
}
const fieldName = n => String(n).split('_')[0];
const plain = v => (v && typeof v === 'object') ? (v.value !== undefined ? v.value : v.display) : v;

/** parsed `asset dump --json` documents of MarvelHeroTable -> { heroId: 'vanguard' | 'duelist' | 'strategist' } */
function parseTable(docs) {
  const out = {};
  for (const d of docs || []) for (const ex of (d && d.exports) || []) {
    const t = ex && ex.data_table; if (!t || !Array.isArray(t.rows)) continue;
    for (const r of t.rows) {
      const f = {}; for (const x of r.fields || []) f[fieldName(x.name)] = plain(x.value);
      const id = String(f.HeroId != null ? f.HeroId : r.name), role = roleOf(f.Role);
      if (/^\d{4}$/.test(id) && role) out[id] = role;                  // 4-digit hero ids only; bots and placeholders (Role 0) fall out
    }
  }
  return out;
}

function createRoles({ dir, fallbackFile = path.join(__dirname, '..', 'shared', 'roles.json'), readJson, writeJson }) {
  const file = () => path.join(dir(), 'hero-roles.json');
  const fallback = () => { const j = readJson(fallbackFile, {}); return (j && typeof j === 'object') ? j : {}; };
  /** sig = the game version signature. Same version -> the saved table; otherwise read the game; if that fails -> the fallback. */
  async function get(cli, sig) {
    const c = readJson(file(), null);
    if (c && c.v === CACHE_V && sig && c.sig === sig && c.roles && Object.keys(c.roles).length) return { roles: { ...fallback(), ...c.roles }, source: 'game' };
    if (cli) {
      try {
        const r = await cli.run(['asset', 'dump', TABLE, '--from', 'game'], { json: true });
        const roles = parseTable(r.docs);
        if (Object.keys(roles).length >= 10) { if (sig) { try { writeJson(file(), { v: CACHE_V, sig, roles }); } catch {} } return { roles: { ...fallback(), ...roles }, source: 'game' }; }
      } catch {}
    }
    if (c && c.roles && Object.keys(c.roles).length) return { roles: { ...fallback(), ...c.roles }, source: 'saved' };   // older read of the game beats the fallback
    return { roles: fallback(), source: 'fallback' };
  }
  return { get, file };
}
module.exports = { TABLE, ROLES, parseTable, roleOf, createRoles };
