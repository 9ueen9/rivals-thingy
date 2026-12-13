'use strict';
// weaponsweep.js: the report equals the golden text (the Rust port is held to the same files, crates/rms-core/tests/cue_golden.rs), and ensure() writes it once per game version.
const fs = require('fs'), path = require('path'), os = require('os'), assert = require('assert');
const WS = require('../app/lib/weaponsweep.js'), { GameCache } = require('../app/lib/extract.js');
const dir = path.join(__dirname, '..', 'crates', 'rms-core', 'tests', 'cues');
const lines = f => fs.readFileSync(f, 'utf8').split('\n').filter(Boolean);
(async () => {
  for (const n of fs.readdirSync(dir)) {
    const d = path.join(dir, n); if (!fs.statSync(d).isDirectory()) continue;
    assert.strictEqual(WS.build({ cues: lines(path.join(d, 'cues.txt')), weapons: lines(path.join(d, 'weapons.txt')), vanilla: path.join(d, 'vanilla'), version: 'T.1' }), fs.readFileSync(path.join(d, 'sweep.txt'), 'utf8'), n);
  }
  // without the cue files read, the report still lists the game's packages
  const t = WS.build({ cues: ['/Game/Marvel/Characters/1011/1011001/Cues/WeaponCue/Cue_A_BP'], weapons: [] });
  assert(/Builds on: weapon cue files not read yet|WeaponCue per skin/.test(t) && !/Builds on/.test(t), t);
  // ensure(): once per game version, only after the weapon cues were read, nothing when the game lists nothing
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wsweep-')), cache = new GameCache(path.join(tmp, 'game-extract')); let calls = 0, list = ['/Game/Marvel/Characters/1011/1011001/Cues/WeaponCue/Cue_A_BP'];
  const cli = { run: async a => { calls++; assert.deepStrictEqual(a.slice(0, 3), ['asset', 'list', 'game']); return { docs: [a[4] === '/Cues/' ? list : []] }; } }, logs = [];
  assert.strictEqual(await WS.ensure({ cli, cache, log: l => logs.push(l) }), '', 'no stamp yet'); assert.strictEqual(calls, 0);
  cache.writeStamp({ sig: 'x', base: true });
  assert.strictEqual(await WS.ensure({ cli, cache }), '', 'cues not read yet'); assert.strictEqual(calls, 0);
  cache.writeStamp({ sig: 'x', base: true, cues: 2 });
  list = []; assert.strictEqual(await WS.ensure({ cli, cache }), '', 'the game listed nothing'); assert.strictEqual(cache.readStamp().sweep, undefined);
  list = ['/Game/Marvel/Characters/1011/1011001/Cues/WeaponCue/Cue_A_BP']; calls = 0;
  const f = await WS.ensure({ cli, cache, version: '9.9.9', log: l => logs.push(l) });
  assert.strictEqual(f, path.join(tmp, 'weapon-sweep.txt')); assert(fs.readFileSync(f, 'utf8').startsWith('Rivals Mods Suite weapon sweep (9.9.9)')); assert.strictEqual(calls, 2); assert.strictEqual(cache.readStamp().sweep, WS.SWEEP_VERSION); assert.strictEqual(cache.readStamp().cues, 2);
  assert(logs.some(l => l.includes('weapon-sweep.txt')), logs.join('|'));
  calls = 0; assert.strictEqual(await WS.ensure({ cli, cache }), '', 'second time'); assert.strictEqual(calls, 0);
  fs.rmSync(f); assert.strictEqual(await WS.ensure({ cli, cache }), f, 'the file is gone: written again');
  const bad = { run: async () => ({ docs: [], error: 'boom' }) }; cache.writeStamp({ sig: 'x', base: true, cues: 2 });
  await assert.rejects(WS.ensure({ cli: bad, cache }), /no list for \/Cues\//);
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log('weaponsweep test passed');
})().catch(e => { console.error(e); process.exit(1); });
