const fs = require('fs'), os = require('os'), path = require('path'), crypto = require('crypto'), assert = require('assert');
const P = require('../../app/features/noshake/plan');
const { build } = require('../../app/features/noshake/build');
const { pruneOverlap, keyOfFile } = require('../../app/features/noshake/overlap');
const { Cli } = require('../../app/lib/cli');
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 5).join('\n      ')); process.exitCode = 1; } };

// ---- fixture: file names taken from the NoShake mod's own packages (real names), plus noise the maker must ignore
const AB = 'Marvel/Content/Marvel/AbilitySystem/', GAS = 'Marvel/Plugins/MarvelGAS/Content/Marvel/AbilitySystem/', CH = 'Marvel/Content/Marvel/Characters/';
const game = [];
const add = (root, hero, id, names) => names.forEach(n => game.push(`${root}${hero}/${id}/${n}.uasset`));
add(AB, 1059, 105921, ['CameraShake_105921', 'CameraShake_105921_02', 'CameraShake_105921_03', 'CameraInterp_105921_01', 'Curve_105921']);
add(AB, 1059, 105951, ['CameraShake_105951', 'CameraShake_105951_02', 'CameraShake_105951_Release']); add(AB, 1059, 105961, ['Camerashake_105961']);
add(AB, 1059, 105952, ['CameraInterp_105951', 'Curve_10595201_Dash']); add(GAS, 1059, 105904, ['CameraShake_105904_01', 'CameraShake_105904_02', 'CameraInterp_105904_01']);
add(AB, 1041, 104141, ['CameraShake_104141', 'CameraShake_10414101', 'CameraShake_104141_Grab', 'CameraInterp_104141', 'Curve_104141_Dash']); add(GAS, 1041, 104183, ['CameraShake_104183']);
add(AB, 1057, 105771, ['CameraShake_105771', 'CameraShake_105771_02_BP', 'CameraInterp_105771_BP', 'Curve_105711_CameraInterp_01']);
add(AB, 1031, 103131, ['CameraShake_103131_BP', 'CameraShake_103131_Hit']); add(GAS, 1031, 103103, ['CameraShake_103103_01_Hit']);
add(AB, 1011, 101111, ['CameraShake_101111_Hit']);                                  // a hero outside the first version's scope
game.push(AB + '1059/105921/BP_Whatever.uasset', 'Marvel/Content/Marvel/UI/WBP_X.uasset');
const anims = ['1059/1059001/Animations/105951_Trap_MT', '1059/1059001/Animations/105952_TrapSprint_MT', '1059/1059001/Animations/105921_Combo_Montage', '1059/1059001/Animations/105981_UltimateHunting_Call_MT',
  '1041/1041001/Animations/104141_Attack_MT', '1041/1041001/Animations/104131_Start_MT', '1057/1057001/Animations/105771_Judgment_MT', '1031/1031001/Animations/103131_FlowFlame_End_L_Montage'].map(n => CH + n + '.uasset');
const GAME = [...game, ...anims];

(async () => {
  console.log('plan');
  const plan = P.buildPlan({ abilityEntries: GAME, animEntries: GAME, heroes: ['1059', '1041', '1057', '1031'] });
  const ab = k => plan.heroes.flatMap(h => h.abilities).find(a => a.key === k);
  await t('only heroes in scope; camera assets only (no Curve_ / BP_ / UI)', () => {
    assert.deepStrictEqual(plan.heroes.map(h => h.hero), ['1031', '1041', '1057', '1059']);
    assert.strictEqual(plan.total, 23); assert.ok(plan.heroes.flatMap(h => h.abilities).flatMap(a => a.assets).every(x => /camera ?shake|camerainterp/i.test(x.name)));
    assert.ok(!ab('1011/101111'));
  });
  await t('abilities keep shake and CameraInterp counts; Marvel GAS folders are Team-Up', () => {
    assert.deepStrictEqual(ab('1059/105921').counts, { shake: 3, interp: 1, montage: 0 }); assert.strictEqual(ab('1059/105921').type, 'Ability');
    assert.strictEqual(ab('1059/105904/gas').type, 'Team-Up'); assert.deepStrictEqual(ab('1059/105904/gas').counts, { shake: 2, interp: 1, montage: 0 }); assert.ok(ab('1041/104183/gas').gas);
  });
  await t('lower-case "Camerashake_" is found', () => assert.strictEqual(ab('1059/105961').counts.shake, 1));
  await t('ability names come from the hero animations (Trap, Combo...), fall back to the shake names, else none', () => {
    assert.strictEqual(ab('1059/105951').label, 'Trap'); assert.strictEqual(ab('1059/105921').label, 'Combo'); assert.strictEqual(ab('1057/105771').label, 'Judgment');
    assert.strictEqual(ab('1031/103131').label, 'Flow Flame'); assert.strictEqual(ab('1041/104141').label, 'Attack'); assert.strictEqual(ab('1059/105961').label, '');
  });
  await t('descriptor drops ids and noise words', () => { assert.strictEqual(P.descriptor('UltimateHunting_Call_MT', '105981'), 'Ultimate Hunting Call'); assert.strictEqual(P.descriptor('105951_Trap_MT', '105951'), 'Trap'); assert.strictEqual(P.descriptor('104141_Grab', '104141'), 'Grab'); });
  await t('abilities sorted: normal first, then team-up', () => assert.deepStrictEqual(plan.heroes.find(h => h.hero === '1059').abilities.map(a => a.gas), [false, false, false, false, true]));
  await t('sweeps: one per ability folder and kind, class + whole folder; off switches respected', () => {
    const all = P.planSweeps(plan, {}); const s = all.find(x => x.ability === '1059/105921' && x.kind === 'shake');
    assert.strictEqual(s.cls, 'LegacyCameraShakePattern'); assert.strictEqual(s.filter, AB + '1059/105921/'); assert.strictEqual(s.expect.length, 3);
    assert.ok(all.find(x => x.ability === '1059/105921' && x.kind === 'interp').sets.every(v => /^Enable\w+=false$/.test(v)));
    const some = P.planSweeps(plan, { off: new Set(['1059/105921']), heroOff: new Set(['1041']) });
    assert.ok(!some.some(x => x.ability === '1059/105921' || x.hero === '1041')); assert.ok(some.some(x => x.hero === '1059'));
  });
  await t('plan hash changes when the game adds a camera file', () => {
    const h1 = P.planHash(plan, crypto), p2 = P.buildPlan({ abilityEntries: [...GAME, AB + '1059/105921/CameraShake_105921_04.uasset'], animEntries: GAME, heroes: ['1059', '1041', '1057', '1031'] });
    assert.notStrictEqual(h1, P.planHash(p2, crypto)); assert.strictEqual(h1, P.planHash(P.buildPlan({ abilityEntries: [...GAME].reverse(), animEntries: GAME, heroes: ['1059', '1041', '1057', '1031'] }), crypto));
  });
  await t('change checks: only shake values, only to zero/false', () => {
    assert.ok(P.checkChange('Amplitude = 3.5 -> 0', 'shake').ok); assert.ok(P.checkChange('RotOscillation.Pitch.AmplitudeEnhanced = 2 -> 0.0', 'shake').ok); assert.ok(P.checkChange('EnableCameraLag = true -> false', 'interp').ok);
    assert.ok(!P.checkChange('ShakeScale = 1 -> 0', 'shake').ok); assert.ok(!P.checkChange('Amplitude = 3 -> 5', 'shake').ok); assert.ok(!P.checkChange('Amplitude = 3 -> 0', 'interp').ok); assert.strictEqual(P.checkChange('something else', 'shake').parsed, false);
    assert.ok(P.checkValueLine('      X Default.Roll.Amplitude: game 3.5, here 0').ok); assert.ok(!P.checkValueLine('      X Default.Foo: game 1, here 0').ok); assert.strictEqual(P.checkValueLine('    matches the game'), null);
  });

  console.log('build (against fake CLI)');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ns-')); const gameFile = path.join(dir, 'game.json'); fs.writeFileSync(gameFile, JSON.stringify(GAME));
  const stateFile = path.join(dir, 'state.json'); process.env.FAKE_GAME = gameFile; process.env.FAKE_STATE = stateFile;
  const mk = () => new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'fake-cli.js')] });
  const mods = () => JSON.parse(fs.readFileSync(stateFile, 'utf8')).mods; const calls = () => JSON.parse(fs.readFileSync(stateFile, 'utf8')).calls;
  const reset = () => { try { fs.rmSync(stateFile); } catch {} for (const k of ['FAKE_PACK_FAIL', 'FAKE_BOOL_NUM', 'FAKE_BAD_PROP', 'FAKE_BAD_LAYOUT', 'FAKE_BAD_VALUE', 'FAKE_OBF_FAIL', 'FAKE_CHECK_FAIL', 'FAKE_GAME_RUNNING']) delete process.env[k]; };
  const FINAL = 'zzNoShake_9999999_P', events = [];
  const run = (o = {}, sweepOpts = {}) => { events.length = 0; return build({ cli: mk(), sweeps: P.planSweeps(plan, sweepOpts), modName: FINAL, keepBackup: true, backupDir: path.join(dir, 'bk'), verify: true, obfuscate: true, emit: e => events.push(e), cancelled: () => false, ...o }); };
  const logs = () => events.filter(e => e.type === 'log').map(e => e.line).join('\n');

  await t('builds, obfuscates, checks and installs under the final name', async () => {
    reset(); const r = await run(); assert.ok(r.ok && r.installed, logs()); assert.deepStrictEqual(Object.keys(mods()), [FINAL]);
    assert.strictEqual(r.swept, 23); assert.strictEqual(r.keys.length, r.swept); assert.ok(mods()[FINAL].obf);
    assert.ok(/verify: all \d+ package\(s\) match the game's layout and only shake values differ/.test(logs())); assert.ok(r.keys.every(k => /\/camera(shake|interp)_/i.test(k)));
    const sw = calls().filter(c => c.startsWith('asset sweep')); assert.ok(sw.every(c => /--class (LegacyCameraShakePattern|CameraInterp)/.test(c) && /--into zzNoShakeBuild_9999999_P/.test(c)));
  });
  await t('a switched-off ability and hero are not in the mod', async () => {
    reset(); const r = await run({}, { off: new Set(['1059/105921']), heroOff: new Set(['1041']) }); assert.ok(r.ok, logs());
    const pk = mods()[FINAL].packages.join('\n'); assert.ok(!/105921/.test(pk) && !/\/1041\//.test(pk) && /105951/.test(pk) && /1031/.test(pk));
  });
  await t('preview (dry run) writes and installs nothing', async () => {
    reset(); const r = await run({ dryRun: true }); assert.ok(r.ok && !r.installed && r.dryRun); assert.deepStrictEqual(Object.keys(mods()), []);
    assert.ok(calls().every(c => !/--into|mods (pack|convert|rename)/.test(c)));
  });
  await t('an old mod is backed up and replaced only after the new one passes', async () => {
    reset(); await run(); const before = JSON.stringify(mods()[FINAL].packages); const r = await run(); assert.ok(r.ok); assert.ok(fs.readdirSync(path.join(dir, 'bk')).some(f => f.startsWith(FINAL))); assert.strictEqual(JSON.stringify(mods()[FINAL].packages), before);
  });
  await t('CLI that wants bools as 0/1: retried automatically', async () => {
    reset(); process.env.FAKE_BOOL_NUM = '1'; const r = await run(); assert.ok(r.ok, logs()); assert.ok(/takes bools as 0\/1/.test(logs()));
  });
  const refuses = (name, env, re) => t(name, async () => {
    reset(); await run(); const old = JSON.stringify(mods()); Object.assign(process.env, env); const r = await run(); assert.ok(!r.ok && !r.installed, logs()); assert.ok(re.test(logs()), logs());
    assert.strictEqual(JSON.stringify(Object.fromEntries(Object.entries(mods()).filter(([k]) => k === FINAL))), JSON.stringify(JSON.parse(old)[FINAL] ? { [FINAL]: JSON.parse(old)[FINAL] } : {}), 'installed mod must be untouched');
  });
  await refuses('refuses a change outside the shake values (sweep report)', { FAKE_BAD_PROP: '1' }, /touch something other than the shake values/);
  await refuses('refuses when mods check fails', { FAKE_CHECK_FAIL: '1' }, /check failed/);
  await refuses('refuses a layout mismatch', { FAKE_BAD_LAYOUT: '1' }, /do not match the game's layout/);
  await refuses('refuses an unexpected value in mods overrides', { FAKE_BAD_VALUE: '1' }, /outside the shake settings changed/);
  await refuses('refuses when obfuscation fails', { FAKE_OBF_FAIL: '1' }, /obfuscation failed/);
  await t('game running: sweep fails, nothing installed', async () => { reset(); process.env.FAKE_GAME_RUNNING = '1'; let e; try { await run(); } catch (x) { e = x; } assert.ok(e || !(Object.keys(mods()).includes(FINAL))); });
  await t('a game update that removes an ability folder is reported, the rest still builds', async () => {
    reset(); const p2 = P.buildPlan({ abilityEntries: GAME, animEntries: GAME, heroes: ['1059', '1041', '1057', '1031'] }); const sw = P.planSweeps(p2, {}); sw.push({ ability: '1059/999999', hero: '1059', kind: 'shake', filter: AB + '1059/999999/', cls: 'LegacyCameraShakePattern', sets: P.SHAKE.sets, expect: [] });
    const r = await run({ sweeps: sw }); assert.ok(r.ok && r.emptyAbilities.includes('1059/999999'), logs()); assert.ok(/nothing to change for 1 ability folder/.test(logs()));
  });
  await t('nothing changed at all -> not installed', async () => { reset(); const sw = [{ ability: '1059/999999', hero: '1059', kind: 'shake', filter: AB + '1059/999999/', cls: 'LegacyCameraShakePattern', sets: P.SHAKE.sets, expect: [] }]; const r = await run({ sweeps: sw }); assert.ok(!r.ok && /No camera shake or interp package was changed/.test(logs())); });
  await t('rejects a mod name the game would not load', async () => { reset(); let e; try { await run({ modName: 'NoShake' }); } catch (x) { e = x; } assert.ok(e && /_9999999_P/.test(e.message)); });

    console.log('single mod (montages seeded into the same mod)');
  const seed = fs.mkdtempSync(path.join(os.tmpdir(), 'ns-seed-')); const MK = ['Marvel/Content/Marvel/Characters/1059/1059001/Animations/105951_Trap_MT', 'Marvel/Content/Marvel/Characters/1059/1059001/Animations/105911_Shoot_Montage'];
  for (const k of MK) { fs.mkdirSync(path.dirname(path.join(seed, k)), { recursive: true }); fs.writeFileSync(path.join(seed, k + '.uasset'), 'a'); fs.writeFileSync(path.join(seed, k + '.uexp'), 'b'); }
  await t('montages are packed first, the sweeps add to the same mod, one mod is installed', async () => {
    reset(); const r = await run({ seedDir: seed, montageKeys: MK.map(k => k.toLowerCase()) }); assert.ok(r.ok && r.installed, logs());
    assert.deepStrictEqual(Object.keys(mods()), [FINAL]); const c = calls(); const iPack = c.findIndex(x => x.startsWith('mods pack')), iSweep = c.findIndex(x => x.startsWith('asset sweep'));
    assert.ok(iPack >= 0 && iPack < iSweep, 'pack must come before the first sweep'); assert.ok(!/--obfuscate/.test(c[iPack]));
    const pk = mods()[FINAL].packages; assert.ok(MK.every(k => pk.includes(k + '.uasset')) && pk.length === 2 + 23, String(pk.length)); assert.ok(mods()[FINAL].obf);
    assert.ok(/montage camera curves/.test(logs()), logs());
  });
  await t('a changed value under a montage package is accepted, the same value under a camera package is not', async () => {
    reset(); process.env.FAKE_BAD_VALUE = '1'; const r = await run({ seedDir: seed, montageKeys: MK.map(k => k.toLowerCase()) }); assert.ok(!r.installed && /outside the shake settings changed/.test(logs()));
  });
  await t('preview with montages writes nothing', async () => { reset(); const r = await run({ seedDir: seed, montageKeys: MK, dryRun: true }); assert.ok(r.ok && !calls().some(c => /^mods (pack|rename)/.test(c)) && !Object.keys(mods()).length); });
  await t('montage pack failure throws a seed error (the app then falls back to two mods)', async () => {
    reset(); process.env.FAKE_PACK_FAIL = '1'; let err = null; try { await run({ seedDir: seed, montageKeys: MK }); } catch (e) { err = e; } assert.ok(err && err.seed, String(err)); assert.deepStrictEqual(Object.keys(mods() || {}), []);
  });

console.log('camera movement switch');
  await t('planSweeps leaves out CameraInterp when the switch is off, shake stays', () => {
    const on = P.planSweeps(plan, {}), off = P.planSweeps(plan, { interp: false });
    assert.ok(on.some(x => x.kind === 'interp')); assert.ok(off.length && off.every(x => x.kind === 'shake'));
    assert.strictEqual(off.length, on.filter(x => x.kind === 'shake').length);
    assert.strictEqual(P.planSweeps(plan, { interp: true }).length, on.length);
  });

console.log('CameraInterp zero list (switch = keep the default)');
  await t('with the switch keeping the default, only listed abilities / heroes get their CameraInterp zeroed; shake is unchanged', () => {
    const all = P.planSweeps(plan, {}); const withInterp = all.filter(x => x.kind === 'interp'); assert.ok(withInterp.length >= 2);
    const ab = withInterp[0].ability, hero = withInterp[withInterp.length - 1].hero;
    const one = P.planSweeps(plan, { interp: false, interpZero: new Set([ab]) });
    assert.ok(one.filter(x => x.ability === ab && x.kind === 'interp').length >= 1); assert.strictEqual(one.filter(x => x.kind === 'interp').length, all.filter(x => x.ability === ab && x.kind === 'interp').length, 'nothing else is zeroed');
    assert.strictEqual(one.filter(x => x.kind === 'shake').length, all.filter(x => x.kind === 'shake').length, 'shake sweeps must not change');
    const h = P.planSweeps(plan, { interp: false, interpHeroZero: new Set([hero]) });
    assert.ok(h.filter(x => x.hero === hero && x.kind === 'interp').length >= 1); assert.ok(h.filter(x => x.hero !== hero).every(x => x.kind === 'shake'));
    assert.strictEqual(h.filter(x => x.kind === 'shake').length, all.filter(x => x.kind === 'shake').length);
  });
  await t('with the switch off (zero everything) the list changes nothing', () => {
    const all = P.planSweeps(plan, {}); const ab = all.find(x => x.kind === 'interp').ability;
    assert.strictEqual(P.planSweeps(plan, { interp: true, interpZero: new Set([ab]) }).length, all.length);
  });
  await t('a switched-off ability stays off (no shake or interp), the list does not bring it back', () => {
    const all = P.planSweeps(plan, {}); const ab = all[0].ability;
    assert.strictEqual(P.planSweeps(plan, { off: new Set([ab]), interp: false, interpZero: new Set([ab]) }).filter(x => x.ability === ab).length, 0);
  });

console.log('swap overlap');
  await t('packages No Shake changes are removed from the swapper output, nothing else', () => {
    const out = fs.mkdtempSync(path.join(dir, 'swap-')); const mk2 = (rel, d = 'x') => { const f = path.join(out, rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, d); };
    mk2('Marvel/Content/Marvel/AbilitySystem/1059/105921/CameraShake_105921.uasset'); mk2('Marvel/Content/Marvel/AbilitySystem/1059/105921/CameraShake_105921.uexp');
    mk2('Marvel/Content/Marvel/Characters/1059/1059001/Animations/105911_Shoot_Montage.uasset'); mk2('Marvel/Plugins/MarvelGAS/Content/Marvel/AbilitySystem/1059/105904/CameraShake_105904_01.uasset');
    const keys = [keyOfFile('Marvel/Content/Marvel/AbilitySystem/1059/105921/CameraShake_105921.uasset'), 'marvel/plugins/marvelgas/content/marvel/abilitysystem/1059/105904/camerashake_105904_01'];
    const r = pruneOverlap(out, keys); assert.strictEqual(r.removed.length, 2); assert.strictEqual(r.files, 3);
    assert.ok(fs.existsSync(path.join(out, 'Marvel/Content/Marvel/Characters/1059/1059001/Animations/105911_Shoot_Montage.uasset'))); assert.ok(!fs.existsSync(path.join(out, 'Marvel/Content/Marvel/AbilitySystem')));
    assert.deepStrictEqual(pruneOverlap(out, []).removed, []);
  });
  await t('Misc: shared camera files (landing, taking hits) form one hidden group that is always built; hero and game-mode copies stay out', () => {
    const M = 'Marvel/Content/Marvel/', sh = [`${M}Characters/Common/SubGraphs/CameraShake_Land_Heavy.uasset`, `${M}Characters/Common/SubGraphs/CameraShake_Land_Light.uasset`, `${M}AbilitySystem/Common/HitCamshake/CameraShakeHitheavy.uasset`, `${M}AbilitySystem/Common/HitCamshake/CameraShakeHitlow.uasset`, `${M}AbilitySystem/GameMode/2208/1059/105921/CameraShake_x.uasset`, `${M}AbilitySystem/Common/QA/CameraShake_q.uasset`];
    const pl = P.buildPlan({ abilityEntries: sh, animEntries: [], heroes: ['1059'], montages: [], sharedEntries: sh });
    const misc = pl.heroes.find(h => h.hero === 'misc'); assert.ok(misc); assert.deepStrictEqual(misc.abilities.map(a => [a.key, a.label, a.assets.length]), [['misc/landing', 'Landing', 2], ['misc/taking-hits', 'Taking hits', 2]]);
    const sw = P.planSweeps(pl, {}); assert.deepStrictEqual(sw.map(x => [x.ability, x.kind]), [['misc/landing', 'shake'], ['misc/taking-hits', 'shake']]);
    assert.strictEqual(P.planSweeps(pl, { off: new Set(['misc/landing']), heroOff: new Set(['misc']) }).length, 2, 'Misc is hidden in the list and always built: no switch turns it off');
    assert.ok(sw[0].filter.endsWith('Characters/Common/SubGraphs/'));
  });
  await t('Character-folder shakes (Cues/<ability>, Weapons) join their ability or a Weapon entry and get their own folder sweep', () => {
    const M = 'Marvel/Content/Marvel/', e = [`${M}AbilitySystem/1045/104561/CameraShake_a.uasset`, `${M}Characters/1045/1045001/Cues/104561/CameraShake_104561.uasset`, `${M}Characters/1045/1045002/Cues/104561/CameraShake_skin.uasset`, `${M}Characters/1014/1014001/Weapons/CameraShake_Rifle.uasset`, `${M}Characters/1014/1014001/Cues/101421/CameraShake_x.uasset`];
    const pl = P.buildPlan({ abilityEntries: e, animEntries: [], heroes: ['1045', '1014'], montages: [] });
    const nam = pl.heroes.find(h => h.hero === '1045').abilities; assert.strictEqual(nam.length, 1); assert.strictEqual(nam[0].assets.length, 2);
    const sw = P.planSweeps(pl, {}).filter(x => x.hero === '1045'); assert.strictEqual(sw.length, 2); assert.ok(sw.some(x => /\/Cues\/104561\/$/.test(x.filter)) && sw.some(x => /AbilitySystem\/1045\/104561\/$/.test(x.filter)));
    const pun = pl.heroes.find(h => h.hero === '1014').abilities; assert.ok(pun.some(a => a.dirId === 'weapon' && a.label === 'Weapon')); assert.ok(pun.some(a => a.dirId === '101421'));
    assert.strictEqual(P.planSweeps(pl, { off: new Set(['1045/104561']) }).filter(x => x.hero === '1045').length, 0);
  });
  await t('more places: Rogue copied abilities, a hero\'s Animations/Camera, numbered CameraInterp names', () => {
    const M = 'Marvel/Content/Marvel/', e = [`${M}AbilitySystem/1065/CopiedAbility/1064/CameraShake_1065_106401_BP.uasset`, `${M}Characters/1023/1023001/Animations/Camera/CameraShake_102300_Hit.uasset`, `${M}AbilitySystem/1035/103501/103501CameraInterp_Run.uasset`, `${M}AbilitySystem/1057/105711/Curve_105711_CameraInterp_01.uasset`];
    const pl = P.buildPlan({ abilityEntries: e, animEntries: [], heroes: ['1065', '1023', '1035', '1057'], montages: [] });
    const f = h => pl.heroes.find(x => x.hero === h); assert.ok(f('1065').abilities.some(a => a.dirId === 'copied-1064'));
    assert.ok(f('1023').abilities.some(a => a.dirId === 'camera' && a.label === 'Camera animations')); assert.strictEqual(f('1035').abilities[0].counts.interp, 1); assert.ok(!f('1057'), 'a Curve_ file is not a CameraInterp');
    const sw = P.planSweeps(pl, {}); assert.ok(sw.some(x => x.hero === '1065' && /CopiedAbility\/1064\/$/.test(x.filter)));
  });
  await t('odd shake names: 103531_Shake in an ability folder, BP_<hero>..._Shake(ing) next to the effects, swept by their own file', () => {
    const M = 'Marvel/Content/Marvel/', e = [`${M}AbilitySystem/1035/103531/103531_Shake.uasset`, `${M}VFX/BluePrint/BP_1021301306_Shake.uasset`, `${M}VFX/BluePrint/BP_1021301306_Shake_01.uasset`, `${M}VFX/BluePrint/BP_1048303_Shaking_01.uasset`, `${M}VFX/BluePrint/BP_1062501_Texture.uasset`];
    const pl = P.buildPlan({ abilityEntries: e, animEntries: [], heroes: ['1035', '1021', '1048', '1062'], montages: [], sharedEntries: e.filter(P.isSharedCamera) });
    const f = h => pl.heroes.find(x => x.hero === h); assert.strictEqual(f('1035').abilities[0].dirId, '103531');
    const v = f('1021').abilities.find(a => a.dirId === 'vfx'); assert.strictEqual(v.assets.length, 2); assert.strictEqual(v.label, 'Effect shakes'); assert.ok(f('1048').abilities.some(a => a.dirId === 'vfx')); assert.ok(!f('1062'));
    assert.ok(!pl.heroes.some(h => h.hero === P.MISC), 'effect shakes are not "Misc"');
    const sw = P.planSweeps(pl, {}).filter(x => x.hero === '1021'); assert.strictEqual(sw.length, 2); assert.ok(sw.every(x => /BP_1021301306_Shake(_01)?$/.test(x.filter)));
  });
  await t('the game\'s default aim shakes (Prototype/Camera/CameraShake/...) join Misc', () => {
    const M = 'Marvel/Content/Marvel/', e = [`${M}Prototype/Camera/CameraShake/WeakAim/Prototype_CS_WeakAim_Hit.uasset`, `${M}Prototype/Camera/CameraShake/StrongAim/Prototype_CS_StrongAim_Hit.uasset`];
    assert.ok(e.every(P.isSharedCamera)); const pl = P.buildPlan({ abilityEntries: [], animEntries: [], heroes: [], montages: [], sharedEntries: e });
    const m = pl.heroes.find(h => h.hero === P.MISC); assert.strictEqual(m.abilities.length, 2); assert.ok(m.abilities.every(a => /^Aim shakes/.test(a.miscLabel || a.label)));
  });
  await t('a CameraShakeScaleToDamageCurve is a CurveFloat sweep of its own, next to the folder\'s shake sweep', () => {
    const M = 'Marvel/Content/Marvel/Characters/1037/1037001/Cues/103761/', e = [`${M}CameraShake_103761.uasset`, `${M}CameraShakeScaleToDamageCurve_103761.uasset`];
    const pl = P.buildPlan({ abilityEntries: e, animEntries: [], heroes: ['1037'], montages: [] }); const sw = P.planSweeps(pl, {});
    assert.strictEqual(sw.length, 2); const c = sw.find(x => x.cls === 'CurveFloat'), sh = sw.find(x => x.cls === 'LegacyCameraShakePattern');
    assert.ok(c && sh); assert.deepStrictEqual(c.sets, ['Value=0']); assert.ok(/CameraShakeScaleToDamageCurve_103761$/.test(c.filter)); assert.ok(/\/103761\/$/.test(sh.filter));
  });
  await t('a Weapon_* blueprint gets a WeaponCrosshairSpec sweep of its own (Blade primary fire: crosshair/aim kick)', () => {
    const M = 'Marvel/Content/Marvel/AbilitySystem/1044/104421/', e = [`${M}CameraShake_104421.uasset`, `${M}Weapon_BladeShotgun.uasset`];
    const pl = P.buildPlan({ abilityEntries: e, animEntries: [], heroes: ['1044'], montages: [] }); const sw = P.planSweeps(pl, {});
    assert.strictEqual(sw.length, 2); const w = sw.find(x => x.cls === 'WeaponCrosshairSpec'); assert.ok(w); assert.ok(/104421\/Weapon_BladeShotgun$/.test(w.filter)); assert.ok(w.sets.includes('ShakeAmplitudePerShotMax=0') && w.sets.includes('ShakePitch=0'));
    assert.strictEqual(pl.heroes[0].abilities[0].counts.shake, 2);
  });
  console.log(`\n${pass} passed`);
})();
