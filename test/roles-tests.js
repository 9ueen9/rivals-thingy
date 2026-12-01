'use strict';
// Hero roles: parsing the game's MarvelHeroTable dump, the saved copy per game version, and the shared fallback.
const assert = require('assert'), fs = require('fs'), os = require('os'), path = require('path');
const R = require('../app/lib/roles');
const row = (id, role, extra = []) => ({ name: String(id), fields: [{ name: 'HeroId_1_AB', value: { kind: 'int', value: id } }, { name: 'Role_2_CD', value: { kind: 'int', value: role } }, ...extra] });
const dump = rows => ({ exports: [{ data_table: { rows } }] });
const heroes = Object.keys(require('../app/features/noimpact/data/heroes.json')), fb = require('../app/shared/roles.json');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'roles-'));
const rj = (f, d) => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch { return d; } }, wj = (f, v) => fs.writeFileSync(f, JSON.stringify(v));
let n = 0; const calls = []; const cli = docs => ({ run: async a => { calls.push(a); return { docs }; } });
const many = Array.from({ length: 12 }, (_, i) => row(1011 + i, (i % 3) + 1));
(async () => {
  const p = R.parseTable([dump([row(1011, 1), row(1014, 2), row(1016, 3), row(4060, 0), row(9999, 2), { name: 'x', fields: [] }])]);
  assert.deepStrictEqual(p, { 1011: 'vanguard', 1014: 'duelist', 1016: 'strategist', 9999: 'duelist' }); n++;        // Role 0 and bad rows drop out
  assert.strictEqual(R.roleOf('EHeroRole::Tank'), 'vanguard'); assert.strictEqual(R.roleOf('Support'), 'strategist'); assert.strictEqual(R.roleOf(7), null); n++;
  assert.ok(heroes.every(h => ['vanguard', 'duelist', 'strategist'].includes(fb[h]))); n++;                              // the fallback covers the whole roster
  const store = R.createRoles({ dir: () => tmp, readJson: rj, writeJson: wj });
  let r = await store.get(cli([dump(many)]), 'sigA'); assert.strictEqual(r.source, 'game'); assert.strictEqual(r.roles['1012'], 'duelist'); assert.strictEqual(calls.length, 1); n++;
  r = await store.get(cli([dump(many)]), 'sigA'); assert.strictEqual(calls.length, 1, 'same game version reads the saved copy'); n++;
  r = await store.get(cli([dump(many.map(x => x))]), 'sigB'); assert.strictEqual(calls.length, 2, 'a game update reads the table again'); n++;
  r = await store.get(cli([{ error: 'x' }]), 'sigC'); assert.strictEqual(r.source, 'saved'); assert.strictEqual(r.roles['1011'], 'vanguard'); n++;   // unreadable table keeps the last read
  const empty = R.createRoles({ dir: () => fs.mkdtempSync(path.join(os.tmpdir(), 'roles-')), readJson: rj, writeJson: wj });
  r = await empty.get(null, 'sigD'); assert.strictEqual(r.source, 'fallback'); assert.strictEqual(r.roles['1014'], 'duelist'); n++;
  const newHero = await empty.get(cli([dump([...many, row(1068, 3)])]), 'sigE'); assert.strictEqual(newHero.roles['1068'], 'strategist'); n++;     // a new hero appears without a patch
  console.log('roles tests: ' + n + ' passed');
})().catch(e => { console.error(e); process.exit(1); });
