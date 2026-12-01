// Conflict check (lib/conflicts.js): the report of `rivals-cli mods conflicts --assets --json`, load order, merged vs real.
const assert = require('assert'), fs = require('fs'), os = require('os'), path = require('path');
const K = require('../../app/lib/conflicts'); const { Cli } = require('../../app/lib/cli');
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 4).join('\n     ')); process.exitCode = 1; } };
// shaped like the Toolkit's ConflictReport
const DOC = { groups: [], mods_scanned: 5, asset_conflicts: [
  { asset: 'marvel/characters/1057/a.uasset', mods: ['zzNoShake_9999999_P.pak', '!lol_9999999_P.pak'], overrides_game: true },
  { asset: 'marvel/ui/shared.uasset', mods: ['Low_100_P.pak', 'High_9999999_P.pak', 'beta_9999999_P.pak'], overrides_game: false },
  { asset: 'marvel/ui/two.uasset', mods: ['Low_100_P.pak', 'zzNoShake_9999999_P.pak'] },
  { asset: 'single.uasset', mods: ['only_9999999_P.pak'] }
] };
(async () => {
  console.log('conflicts');
  await t('load order: higher patch number first, then the name that sorts FIRST', () => {
    assert.ok(K.loadOrder('b_9999999_P.pak', 'a_100_P.pak') < 0); assert.ok(K.loadOrder('!lol_9999999_P', 'zzNoShake_9999999_P') < 0);
    assert.ok(K.loadOrder('Alpha_5_P.pak', 'beta_5_P.pak') < 0); assert.ok(K.loadOrder('plain.pak', 'x_1_P.pak') > 0); assert.strictEqual(K.loadOrder('a_9999999_P.pak', 'A_9999999_P.utoc'), 0);
    assert.deepStrictEqual(['Low_100_P', 'zz_9999999_P', 'a_9999999_P', 'B_9999999_P'].sort(K.loadOrder), ['a_9999999_P', 'B_9999999_P', 'zz_9999999_P', 'Low_100_P']);
  });
  await t('parseReport keeps shared files, puts the winner first, rejects other documents', () => {
    const r = K.parseReport(DOC); assert.strictEqual(r.asset_conflicts.length, 3); assert.strictEqual(r.mods_scanned, 5);
    assert.deepStrictEqual(r.asset_conflicts[1].mods, ['beta_9999999_P.pak', 'High_9999999_P.pak', 'Low_100_P.pak']);
    assert.throws(() => K.parseReport({ mods: [] })); assert.throws(() => K.parseReport(null));
    assert.strictEqual(K.findDoc([[], { ok: true }, DOC]), DOC);
  });
  await t('noShakeNames and the swap-mod record', () => {
    assert.deepStrictEqual(K.noShakeNames('zzNoShake_9999999_P'), ['zzNoShake_9999999_P', 'zzNoShakeAnim_9999999_P']); assert.deepStrictEqual(K.noShakeNames(''), []);
    const d = fs.mkdtempSync(path.join(os.tmpdir(), 'cf-')); fs.writeFileSync(path.join(d, 'swap-mods.json'), JSON.stringify({ names: ['!lol_9999999_P'] })); fs.writeFileSync(path.join(d, 'swap-sfx.json'), JSON.stringify({ entries: [{ name: 'Elsa_9999999_P' }] }));
    assert.deepStrictEqual(K.readSwapNames(d).sort(), ['!lol_9999999_P', 'Elsa_9999999_P']); assert.deepStrictEqual(K.readSwapNames(path.join(d, 'nope')), []); fs.rmSync(d, { recursive: true, force: true });
  });
  const res = K.classify(K.parseReport(DOC), { noShakeNames: K.noShakeNames('zzNoShake_9999999_P'), swapNames: ['!lol_9999999_P'] });
  await t('No Shake + Skin Swap only = merged; anything else = real conflict', () => {
    assert.deepStrictEqual(res.merged.map(c => c.asset), ['marvel/characters/1057/a.uasset']); assert.ok(res.merged[0].overridesGame);
    assert.deepStrictEqual(res.real.map(c => c.asset), ['marvel/ui/shared.uasset', 'marvel/ui/two.uasset']);      // most shared first; No Shake + an unknown mod is real
    assert.strictEqual(res.real[0].mods[0], 'beta_9999999_P.pak'); assert.ok(/2 conflicting files, 1 merged/.test(res.summary), res.summary);
  });
  await t('per-mod rows: files, wins, overridden, who it shares with', () => {
    const m = n => res.mods.find(x => x.name === n);
    assert.deepStrictEqual([m('Low_100_P').files, m('Low_100_P').wins, m('Low_100_P').overridden], [2, 0, 2]); assert.deepStrictEqual(m('Low_100_P').with, ['beta_9999999_P', 'High_9999999_P', 'zzNoShake_9999999_P']);
    assert.strictEqual(m('beta_9999999_P').wins, 1); assert.strictEqual(m('!lol_9999999_P').merged, 1); assert.strictEqual(m('!lol_9999999_P').files, 0); assert.strictEqual(res.mods[0].name, 'Low_100_P');
  });
  await t('the old two-mod layout (…Anim) counts as No Shake; a lone No Shake pair is merged too', () => {
    const r = K.classify(K.parseReport({ mods_scanned: 3, asset_conflicts: [{ asset: 'x.uasset', mods: ['zzNoShake_9999999_P.pak', 'zzNoShakeAnim_9999999_P.pak'] }, { asset: 'y.uasset', mods: ['zzNoShakeAnim_9999999_P.pak', 'Other_9999999_P.pak'] }] }), { noShakeNames: K.noShakeNames('zzNoShake_9999999_P'), swapNames: [] });
    assert.deepStrictEqual([r.merged.length, r.real.length], [1, 1]);
  });
  await t('empty / too few mods give a plain message', () => {
    assert.ok(/No file is carried/.test(K.classify(K.parseReport({ mods_scanned: 4, asset_conflicts: [] })).summary));
    const one = K.classify(K.parseReport({ mods_scanned: 1, asset_conflicts: [] })); assert.ok(/at least two/.test(one.summary)); assert.deepStrictEqual([one.real, one.merged, one.mods], [[], [], []]);
    assert.ok(/Load order/.test(K.toText(res)) && /loads/.test(K.toText(res)));
  });
  await t('checkConflicts through the fake CLI (one call, installed mods)', async () => {
    const st = path.join(os.tmpdir(), 'cf-state-' + process.pid + '.json'), game = path.join(os.tmpdir(), 'cf-game-' + process.pid + '.json'); fs.writeFileSync(game, '[]');
    fs.writeFileSync(st, JSON.stringify({ calls: [], mods: { 'A_9999999_P': { packages: ['m/x.uasset', 'm/y.uasset'] }, 'B_100_P': { packages: ['m/x.uasset'] }, 'zzNoShake_9999999_P': { packages: ['m/y.uasset'] } } }));
    process.env.FAKE_STATE = st; process.env.FAKE_GAME = game;
    const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'fake-cli.js')] });
    const rep = await K.checkConflicts(cli); const c = K.classify(rep, { noShakeNames: ['zzNoShake_9999999_P'], swapNames: ['A_9999999_P'] });
    assert.strictEqual(rep.mods_scanned, 3); assert.deepStrictEqual(c.real.map(x => x.asset), ['m/x.uasset']); assert.deepStrictEqual(c.real[0].mods, ['A_9999999_P.pak', 'B_100_P.pak']); assert.strictEqual(c.merged.length, 1);
    const calls = JSON.parse(fs.readFileSync(st, 'utf8')).calls.filter(x => /^mods conflicts/.test(x)); assert.strictEqual(calls.length, 1); assert.ok(/--assets/.test(calls[0]));
    fs.rmSync(st, { force: true }); fs.rmSync(game, { force: true });
  });
  await t('a CLI failure is thrown with its message', async () => {
    const cli = new Cli({ exe: process.execPath, prefixArgs: ['-e', 'console.error("boom");process.exit(2)'] });
    await assert.rejects(() => K.checkConflicts(cli), /boom|rivals-cli/);
  });
  console.log(pass + ' passed');
})();
