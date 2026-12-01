'use strict';
// Scan: one list call per hero, non-ability assets dropped, compact saved scan reused while the game files are unchanged.
const Module = require('module'), path = require('path'), fs = require('fs'), os = require('os'), assert = require('assert'), zlib = require('zlib');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'nss-')); const userData = path.join(tmp, 'ud'); fs.mkdirSync(userData, { recursive: true });
const fake = { app: { setName() {}, setPath() {}, getPath: () => userData, getVersion: () => '0', whenReady: () => ({ then() {} }), on() {}, requestSingleInstanceLock: () => true, quit() {} }, ipcMain: { handle() {} }, dialog: {}, shell: {}, BrowserWindow: class {}, nativeTheme: {}, Menu: {} };
const orig = Module._load; Module._load = function (r, ...a) { return r === 'electron' ? fake : orig.call(this, r, ...a); };
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 5).join('\n      ')); process.exitCode = 1; } };
const C = require('../../app/core'); const X = require('../../app/lib/extract'); const ns = require('../../app/features/noshake/ipc')._t; const P = require('../../app/features/noshake/plan');
const root = path.join(tmp, 'game'); const paks = X.paksDir(root); fs.mkdirSync(paks, { recursive: true }); fs.writeFileSync(path.join(paks, 'pakchunk0-Windows.utoc'), 'x'); C.saveSettings({ gameRoot: root });
const M = 'Marvel/Content/Marvel/'; const heroOf = p => (/\/(10\d\d)\//.exec(p) || [])[1];
const GAME = [
  `${M}AbilitySystem/1059/105951/CameraShake_105951_01.uasset`, `${M}AbilitySystem/1059/105951/CameraInterp_105951_01.uasset`,
  `${M}Characters/1059/1059001/Animations/105951_Trap_MT.uasset`, `${M}Characters/1059/1059001/Animations/105999_Strange_MT.uasset`,
  `${M}Characters/1059/1059001/Animations/MVP_Pose_MT.uasset`, `${M}Characters/1059/1059001/Emote/105900_Dance_MT.uasset`, `${M}Characters/1059/1059001/Lobby/105901_Idle_MT.uasset`,
  `${M}Characters/1059/1059001/Animations/Chronovium_Show_Montage.uasset`, `${M}Audio/1059/x.uasset`, `${M}VFX/1059/y.uasset`,
  `${M}Characters/Common/SubGraphs/CameraShake_Land_Heavy.uasset`, `${M}Characters/Common/SubGraphs/CameraShake_Land_Light.uasset`, `${M}AbilitySystem/Common/HitCamshake/CameraShakeHitheavy.uasset`, `${M}AbilitySystem/GameMode/2208/1055/105511/CameraShake_g.uasset`,
  `${M}AbilitySystem/1055/105511/CameraShake_105511_01.uasset`, `${M}Characters/1055/1055001/Animations/105511_HeavyPunch_01_MT.uasset`
];
const calls = [], dumps = []; const cli = { run: async args => { if (args[1] === 'dump') { dumps.push(args.join(' ')); return { code: 0, out: 'MarvelAbilityTable_105951_TName = "Test Name"\n', err: '', docs: [], error: '' }; } calls.push(args.join(' ')); const f = args[args.indexOf('--filter') + 1].toLowerCase(); return { code: 0, out: '', err: '', docs: [GAME.filter(p => p.toLowerCase().includes(f))], error: '' }; } };
(async () => {
  const heroes = P.activeHeroes(P.DEFAULT_HEROES);
  await t('scan: one asset list per hero, run several at once', async () => {
    const plan = await ns.scanGame(cli, () => false, 4); const heroCalls = calls.filter(c => /--filter \/\d{4}\/$/.test(c)); assert.strictEqual(heroCalls.length, heroes.length); assert.deepStrictEqual(calls.filter(c => !/--filter \/\d{4}\/$/.test(c)).sort(), ['asset list game --filter CameraInterp', 'asset list game --filter CameraShake', 'asset list game --filter _Shak']); assert.strictEqual(dumps.length, plan.heroes.filter(h => h.hero !== 'misc').length, 'one string table read per hero with abilities'); assert.ok(plan.heroes.flatMap(h => h.abilities).some(a => a.nameZh === 'Test Name'), 'game ability names are attached'); assert.ok(heroCalls.every(c => /^asset list game --filter \/10\d\d\/$/.test(c)));
    const misc = plan.heroes[plan.heroes.length - 1]; assert.strictEqual(misc.hero, 'misc'); assert.deepStrictEqual(misc.abilities.map(a => a.label), ['Landing', 'Taking hits']); assert.deepStrictEqual(misc.abilities.map(a => a.assets.length), [2, 1]); assert.ok(!plan.heroes.flatMap(h => h.abilities).some(a => a.assets.some(x => /GameMode/.test(x.path))), 'game-mode copies stay out');
    ns.S.plan = plan;
  });
  await t('non-ability assets (MVP, emote, lobby, Chronovium) are left out; "other" animations and real montages stay', async () => {
    const plan = ns.S.plan; const names = plan.heroes.flatMap(h => h.abilities.flatMap(a => a.assets.filter(x => x.kind === 'montage').map(x => x.name)));
    assert.deepStrictEqual(names.sort(), ['105511_HeavyPunch_01_MT', '105951_Trap_MT', '105999_Strange_MT']);
  });
  await t('saved scan: small, compressed, reused for the same game files, dropped when they change', async () => {
    const plan = ns.S.plan; const sig = require('../../app/lib/extract').signature(X.listContainers(root, true)); assert.ok(sig);
    ns.saveScan(plan, sig); const f = ns.cacheFile(); assert.ok(fs.existsSync(f)); assert.ok(fs.statSync(f).size < 20000, String(fs.statSync(f).size));
    assert.strictEqual(JSON.parse(zlib.gunzipSync(fs.readFileSync(f))).v, 6);
    const hashBefore = P.planHash(plan, require('crypto')); ns.S.plan = null; ns.S.sig = '';
    assert.ok(ns.useSaved()); assert.strictEqual(P.planHash(ns.S.plan, require('crypto')), hashBefore); assert.strictEqual(calls.length, heroes.length + 3, 'no further CLI call');
    fs.appendFileSync(path.join(paks, 'pakchunk0-Windows.utoc'), 'changed game'); ns.S.plan = null; ns.S.sig = ''; assert.ok(!ns.useSaved(), 'a changed game file invalidates the saved scan');
  });
  await t('saved scan: English names are applied when it is loaded, not only when it is made', async () => {
    const sig = require('../../app/lib/extract').signature(X.listContainers(root, true)); const ab = { key: '1031/103171', hero: '1031', dirId: '103171', gas: false, dir: 'x/', assets: [], counts: { shake: 0, interp: 0, montage: 0 }, label: '命运交响', nameZh: '命运交响', named: true };
    ns.saveScan({ heroes: [{ hero: '1031', abilities: [ab] }], total: 0 }, sig); ns.S.plan = null; ns.S.sig = '';
    assert.ok(ns.useSaved()); const a = ns.S.plan.heroes[0].abilities[0]; assert.strictEqual(a.label, 'Fate Symphony'); assert.strictEqual(a.nameZh, '命运交响');
  });
  console.log(pass + ' passed');
})();
