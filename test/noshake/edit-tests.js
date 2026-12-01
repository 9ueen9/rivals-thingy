const assert = require('assert');
const E = require('../../app/features/noshake/edit');
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e)); process.exitCode = 1; } };
const TXT = `PuniMod_9999999_P
  Marvel/Content/Marvel/AbilitySystem/1014/101401/CameraShake_101401_End.uasset  (Blueprint)
    matches the game's current layout
    changes 2 value(s):
      Default__CameraShake_101401_End_C RotOscillation.Pitch.Amplitude: game 2.0, here 0.0
      Default__CameraShake_101401_End_C AnimScale: game 0.5, here 0.0
  Marvel/Content/Marvel/AbilitySystem/1014/101433/CameraInterp_10143301.uasset  (CameraInterp)
    matches the game's current layout
    changes 2 value(s):
      CameraInterp_10143301 EnableInterpSpringArmLength: game true, here false
      CameraInterp_10143301 EnableFOVInterp: game true, here true
  Marvel/Content/Marvel/Characters/1014/1014001/Animations/101433_PistolFire_MT.uasset  (AnimMontage)
    matches the game's current layout
    changes 40 value(s):
      101433_PistolFire_MT RawCurveData.FloatCurves[0].FloatCurve.Keys[1].Value: game 3.0, here 0.0
      and 38 more
  Marvel/Content/Marvel/AbilitySystem/1014/101441/Weapon_PunisherShotgun.uasset  (Blueprint)
    matches the game's current layout
    changes 1 value(s):
      Default__Weapon_PunisherShotgun_C:WeaponCrosshairSpec_1 CrosshairShake.ShakePitch: game 4.0, here 0.0
`;
const items = E.parseModOverrides(TXT).map(it => ({ ...it, hero: E.modHero(it.path), ...E.describe(it) }));
const stub = (fail = {}) => { const calls = []; let staged = false; return { calls, async run(args) { calls.push(args.join(' ')); const k = args.slice(0, 2).join(' ');
  if (k === 'mods delete' && args.includes('--dry-run')) return { docs: [{ results: [{ ok: staged }] }], out: '', code: 0 };
  if (k === 'mods copy' && /Build_/.test(args[4] || '')) staged = true;
  if (k === 'mods delete' && /Build_/.test(args[2])) staged = false;
  if (fail[k]) return { error: 'boom', code: 1, out: 'x', docs: [] };
  return { docs: [], out: '', code: 0 }; } }; };
(async () => {
  await t('parses packages, kinds, values and the "and N more" line', () => {
    assert.deepStrictEqual(items.map(i => i.kind), ['shake', 'interp', 'montage', 'shake']);
    assert.strictEqual(items[0].changes.length, 2); assert.strictEqual(items[2].more, 38); assert.strictEqual(items[3].sub, 'weapon'); assert.strictEqual(items[0].hero, '1014');
  });
  await t('shake state: zeroed is "removed"; interp keeps per-switch values', () => {
    assert.strictEqual(items[0].state, 'removed'); assert.strictEqual(items[1].flags.EnableInterpSpringArmLength, false); assert.strictEqual(items[1].flags.EnableFOVInterp, true); assert.strictEqual(items[1].flags.EnableCameraLag, null);
  });
  await t('edits become rivals-cli calls on the working copy', () => {
    const g = E.opsFor(items[0], { action: 'game' }, 'S_9')[0].args; assert.deepStrictEqual(g.slice(0, 2), ['asset', 'revert']); assert.ok(g.includes('--from') && g.includes('S_9'));
    const z = E.opsFor(items[0], { action: 'removed' }, 'S_9')[0].args; assert.ok(z.includes('LegacyCameraShakePattern') && z.includes('Amplitude=0') && z.includes('--into') && z.includes('S_9') && z.includes('game'));
    const w = E.opsFor(items[3], { action: 'removed' }, 'S_9')[0].args; assert.ok(w.includes('WeaponCrosshairSpec') && w.includes('ShakePitch=0'));
    const f = E.opsFor(items[1], { action: 'flags', flags: { EnableFOVInterp: false, EnableCameraLag: true, Nope: true } }, 'S_9')[0].args; assert.ok(f.includes('EnableFOVInterp=false') && f.includes('EnableCameraLag=true') && !f.join(' ').includes('Nope'));
    assert.deepStrictEqual(E.opsFor(items[2], { action: 'removed' }, 'S_9'), []);
  });
  await t('apply: copy, edit the copy, check, back up, swap; the installed mod is only replaced after the check', async () => {
    const cli = stub(), logs = []; const r = await E.applyEdits({ staged: true, cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'game' }, { path: items[1].path, action: 'flags', flags: { EnableFOVInterp: false } }], swapSfx: [], keepBackup: true, backupDir: require('os').tmpdir(), emit: e => logs.push(e) });
    assert.ok(r.ok && r.applied === 2, JSON.stringify(r));
    const c = cli.calls; const idx = s => c.findIndex(x => x.startsWith(s));
    assert.ok(idx('mods copy PuniMod_9999999_P --to PuniModBuild_9999999_P') < idx('asset revert'), c.join('\n')); assert.ok(idx('mods check') > idx('asset sweep')); assert.ok(idx('mods delete PuniMod_9999999_P') > idx('mods check')); assert.ok(idx('mods rename') > idx('mods delete PuniMod'));
  });
  await t('a failed edit or a failed check leaves the installed mod alone', async () => {
    let cli = stub({ 'asset revert': 1 }); let r = await E.applyEdits({ staged: true, cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'game' }], emit() {} });
    assert.ok(!r.ok && r.failed.length === 1 && !cli.calls.some(x => x.startsWith('mods rename')) && !cli.calls.some(x => x === 'mods delete PuniMod_9999999_P'), cli.calls.join('\n'));
    cli = stub({ 'mods check': 1 }); r = await E.applyEdits({ staged: true, cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'removed' }], emit() {} });
    assert.ok(!r.ok && !cli.calls.some(x => x.startsWith('mods rename')) && !cli.calls.includes('mods delete PuniMod_9999999_P'));
  });
  await t('giving a montage back to a hero with a Skin Swap sound choice is warned about', async () => {
    const cli = stub(); const r = await E.applyEdits({ cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[2].path, action: 'game' }], swapSfx: [{ char: '1014' }], emit() {} });
    assert.ok(r.ok && r.warnings.length === 1 && /Skin Swap/.test(r.warnings[0]));
  });
  await t('single parameters are set with asset set on the working copy; mods check skips the slow audit', async () => {
    const ops = E.opsFor(items[0], { action: 'values', values: { 'Default__CameraShake_101401_End_C|RotOscillation.Pitch.Amplitude': '1.5' } }, 'S_9');
    assert.strictEqual(ops.length, 1); const a = ops[0].args; assert.deepStrictEqual(a.slice(0, 2), ['asset', 'set']); assert.ok(a.includes('--export') && a.includes('Default__CameraShake_101401_End_C') && a.includes('--path') && a.includes('RotOscillation.Pitch.Amplitude') && a[a.length - 1] === '1.5' && a.includes('--into'));
    const cli = stub(); await E.applyEdits({ staged: true, cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'values', values: { 'Default__CameraShake_101401_End_C|AnimScale': '0.2' } }], emit() {} });
    assert.ok(cli.calls.some(x => x.startsWith('mods check') && x.includes('--skip-audit')), cli.calls.join('\n'));
  });
  await t('parses the check report; a step the installed mod already failed does not block the edit', async () => {
    const REP = '    ok    pak entries\n          fine\n    fail  unused things\n          no Blueprint holds a member nothing uses\n  6 ok, 1 fail\n';
    const c = E.parseCheck({ code: 1, out: REP }); assert.deepStrictEqual(c.steps.map(x => x.status + ':' + x.name), ['ok:pak entries', 'fail:unused things']);
    const calls = []; const cli = { async run(args) { calls.push(args.join(' ')); if (args[0] === 'mods' && args[1] === 'check') return { code: 1, out: REP, docs: [] }; if (args[0] === 'mods' && args[1] === 'copy') return { docs: [], out: '', code: 0 }; if (args[0] === 'mods' && args[1] === 'delete' && args.includes('--dry-run')) return { docs: [{ results: [{ ok: true }] }], out: '', code: 0 }; return { docs: [], out: '', code: 0 }; } };
    const r = await E.applyEdits({ staged: true, cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'game' }], emit() {} });
    assert.ok(r.ok, JSON.stringify(r) + calls.join('\n'));
  });
  await t('apply goes straight into the installed mod: no copy, no whole-mod check, no rename; the log says how long it took', async () => {
    const cli = stub(), logs = []; const r = await E.applyEdits({ cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[0].path, action: 'removed' }, { path: items[1].path, action: 'flags', flags: { EnableFOVInterp: false } }], emit: e => logs.push(e) });
    assert.ok(r.ok && r.applied === 2, JSON.stringify(r));
    const c = cli.calls; assert.ok(!c.some(x => /^mods (copy|check|rename)/.test(x)), c.join('\n')); assert.ok(c.some(x => x.startsWith('asset sweep game') && x.includes('--into PuniMod_9999999_P')), c.join('\n'));
    assert.ok(logs.some(e => /^Finished in \d/.test(e.line)), JSON.stringify(logs.map(l => l.line)));
  });
  await t('a failed edit in the direct mode keeps the ones before it and says so', async () => {
    const cli = stub({ 'asset revert': 1 }); const logs = []; const r = await E.applyEdits({ cli, mod: 'PuniMod_9999999_P', items, edits: [{ path: items[1].path, action: 'flags', flags: { EnableFOVInterp: false } }, { path: items[0].path, action: 'game' }], emit: e => logs.push(e) });
    assert.ok(r.ok && r.applied === 1 && r.failed.length === 1 && logs.some(e => /1 other edit\(s\) are in the mod/.test(e.line)), JSON.stringify(r));
  });
  await t('a file the mod lacks is added with the sweep the build would have run; a montage goes to the app', async () => {
    const ab = [{ path: 'Marvel/Content/Marvel/AbilitySystem/1014/101402/CameraShake_101402_Hit.uasset', name: 'CameraShake_101402_Hit', kind: 'shake', hero: '1014', absent: true }, { path: 'Marvel/Content/Marvel/AbilitySystem/1014/101402/CameraInterp_10140201.uasset', name: 'CameraInterp_10140201', kind: 'interp', hero: '1014', absent: true }, { path: 'Marvel/Content/Marvel/Characters/1014/1014001/Animations/101402_Hit_MT.uasset', name: '101402_Hit_MT', kind: 'montage', hero: '1014', absent: true }];
    const cli = stub(); let got = null;
    const r = await E.applyEdits({ cli, mod: 'PuniMod_9999999_P', items: ab, edits: ab.map(a => ({ path: a.path, action: 'add' })), addMontages: async its => { got = its; return { used: 1, failed: [] }; }, emit() {} });
    assert.ok(r.ok && r.applied === 3 && got.length === 1 && got[0].kind === 'montage', JSON.stringify(r));
    const sw = cli.calls.filter(x => x.startsWith('asset sweep game')); assert.strictEqual(sw.length, 2); assert.ok(sw[0].includes('LegacyCameraShakePattern') && sw[1].includes('CameraInterp') && sw.every(x => x.includes('--into PuniMod_9999999_P')), sw.join('\n'));
  });
  await t('listPackages reads the container index only', async () => {
    const cli = { calls: [], async run(a) { this.calls.push(a.join(' ')); return { docs: [['Marvel/Content/A.uasset', 'Marvel/Content/B.uasset']], out: '', code: 0 }; } };
    const l = await E.listPackages(cli, 'PuniMod_9999999_P'); assert.deepStrictEqual(l, ['Marvel/Content/A.uasset', 'Marvel/Content/B.uasset']); assert.deepStrictEqual(cli.calls, ['asset list PuniMod_9999999_P']);
    await assert.rejects(E.listPackages({ async run() { return { docs: [], error: 'nope' }; } }, 'X_9999999_P'), /nope/);
  });
  await t('durations read well', () => { assert.strictEqual(E.dur(1234), '1.2s'); assert.strictEqual(E.dur(125000), '2m 5s'); });
  await t('a mod name without _<number>_P is refused', async () => { await assert.rejects(E.applyEdits({ cli: stub(), mod: 'Bad', items, edits: [], emit() {} }), /_<number>_P/); });
  console.log(pass + ' passed');
})();
