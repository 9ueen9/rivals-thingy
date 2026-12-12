'use strict';
// Node-side tests: extraction cache + install pipeline against fake-cli.js and the real engine on synthetic game files.
const fs = require('fs'), os = require('os'), path = require('path'), assert = require('assert'), { spawnSync } = require('child_process');
const { Cli } = require('../app/lib/cli'); const X = require('../app/lib/extract'); const I = require('../app/lib/install');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mrs-')); const src = path.join(tmp, 'game-src'), state = path.join(tmp, 'state.json');
assert.strictEqual(spawnSync('python3', [path.join(__dirname, 'make_fixture.py'), src]).status, 0);
// fake game root with two containers
const gameRoot = path.join(tmp, 'game'); const paks = X.paksDir(gameRoot); fs.mkdirSync(path.join(paks, '~mods'), { recursive: true });
['pakchunk10-Windows', 'pakchunk0-Windows', 'pakchunk0-Windows_2_P', 'pakchunk0-Windows_1_P'].forEach(n => fs.writeFileSync(path.join(paks, n + '.utoc'), 'x'));
fs.writeFileSync(path.join(paks, 'global.utoc'), 'x'); ['pakchunkUI-Windows', 'pakchunkMap3-Windows', 'pakchunkVFX-Windows', 'pakchunkWwise-Windows'].forEach(n => fs.writeFileSync(path.join(paks, n + '.utoc'), 'x'));
const idle = path.join(src, 'Marvel/Content/Marvel/Characters/9999/9999001/Animations/AS_Idle'); fs.writeFileSync(idle + '.uasset', Buffer.alloc(300)); fs.writeFileSync(idle + '.uexp', Buffer.alloc(300)); fs.writeFileSync(idle + '.ubulk', Buffer.alloc(300));
process.env.FAKE_STATE = state; process.env.FAKE_SRC = src;
const mkCli = () => new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'fake-cli.js')], gameRoot, usmap: 'x.usmap' });
const events = []; const emit = e => events.push(e);
const calls = () => JSON.parse(fs.readFileSync(state, 'utf8')).calls;
(async () => {
  assert.deepStrictEqual(X.listContainers(gameRoot).map(c => c.name), ['pakchunk0-Windows', 'pakchunk0-Windows_1_P', 'pakchunk0-Windows_2_P', 'pakchunk10-Windows']);
  const cache = new X.GameCache(path.join(tmp, 'cache'));
  const ctx = { cli: mkCli(), gameRoot, cache, emit, cancelled: () => false };
  let r = await X.ensureBase(ctx); assert.ok(r.fresh);
  const n = calls().filter(c => c.startsWith('mods extract')).length; assert.strictEqual(n, 4);
  r = await X.ensureBase(ctx); assert.ok(!r.fresh, 'second scan uses the cache'); assert.strictEqual(calls().filter(c => c.startsWith('mods extract')).length, 4);
  const list = await mkCli().run(['asset', 'list', 'game', '--filter', '_ChildBP'], { json: true });
  assert.strictEqual(X.expectedSkins(list.docs.find(Array.isArray)), 4);
  // engine on the extracted cache
  const eng = spawnSync('python3', [path.join(__dirname, 'engine_via_cache.py'), cache.dir, path.join(tmp, 'work')], { encoding: 'utf8' }); assert.strictEqual(eng.status, 0, eng.stdout + eng.stderr);
  const outDir = eng.stdout.trim().split('\n').pop();
  // hero pass runs once
  await X.ensureHero(ctx, '9999'); await X.ensureHero(ctx, '9999'); assert.strictEqual(calls().filter(c => c.includes('Animations')).length, 4);
  assert.ok(fs.existsSync(path.join(cache.dir, 'Marvel/Content/Marvel/Characters/9999/9999001/Animations/AS_Walk.uasset')));
  assert.ok(!fs.existsSync(path.join(cache.dir, 'Marvel/Content/Marvel/Characters/9999/9999001/Animations/AS_Idle.uasset')), 'animation without sounds is not kept');
  assert.ok(fs.existsSync(path.join(cache.dir, 'Marvel/Content/Marvel/Characters/9999/9999001/Animations/AS_Walk.uexp')), 'sound animation kept');
  assert.ok(!fs.existsSync(path.join(path.dirname(cache.dir), 'stage-9999')), 'staging removed');
  // a game update invalidates the cache
  fs.writeFileSync(path.join(paks, 'pakchunk0-Windows_3_P.utoc'), 'new'); r = await X.ensureBase(ctx); assert.ok(r.fresh);
  // install: fresh, then replace with backup
  const bk = path.join(tmp, 'bk'); const base = { cli: mkCli(), srcDir: outDir, modName: 'Test_304_9999999_P', keepBackup: true, backupDir: bk, verify: true, emit, cancelled: () => false };
  let res = await I.installMod({ ...base, obfuscate: true }); assert.ok(calls().some(c => c.startsWith('mods pack') && c.includes('--obfuscate'))); assert.ok(res.ok && res.installed); let mods = JSON.parse(fs.readFileSync(state, 'utf8')).mods; assert.deepStrictEqual(Object.keys(mods), ['Test_304_9999999_P']);
  res = await I.installMod(base); assert.ok(res.ok); assert.ok(fs.readdirSync(bk).length === 1, 'old mod backed up');
  res = await I.installMod(base); assert.ok(res.ok && res.installed, 'a backup of the same mod from earlier does not stop the install'); assert.ok(fs.readdirSync(bk).length === 1);
  { const m0 = JSON.parse(fs.readFileSync(state, 'utf8')).mods; assert.ok(!m0['Test_304Build_9999999_P'], 'no leftover build after a good install'); }
  process.env.FAKE_CHECK_FAIL = '1'; res = await I.installMod({ ...base, modName: 'Other_1_9999999_P' }); assert.ok(!res.ok && !res.installed); delete process.env.FAKE_CHECK_FAIL;
  mods = JSON.parse(fs.readFileSync(state, 'utf8')).mods; assert.ok(!mods['Other_1_9999999_P'], 'failed check never installs'); assert.ok(!mods['Other_1Build_9999999_P'], 'the unfinished build is removed again');
  process.env.FAKE_PACK_FAIL = '1'; res = await I.installMod({ ...base, modName: 'P_1_9999999_P' }); assert.ok(!res.ok); delete process.env.FAKE_PACK_FAIL;
  await assert.rejects(I.installMod({ ...base, modName: 'bad name' }), /must end with/);
  assert.strictEqual(I.parseOverrides("x\n  a.uasset  (Blueprint)\n    matches the game's current layout\n  b.uasset  (Blueprint)\n    layout differs\n").other.length, 1);
  console.log('node tests passed;', events.filter(e => e.type === 'log').length, 'log events');
  fs.rmSync(tmp, { recursive: true, force: true });
})().catch(e => { console.error(e); process.exit(1); });
