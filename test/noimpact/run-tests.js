const fs = require('fs'), os = require('os'), path = require('path');
const assert = require('assert');
const { parseJsonDocs } = require('../../app/lib/json');
const P = require('../../app/features/noimpact/plan');
const { Cli } = require('../../app/lib/cli');
const { build, parseOverrides, stagingName } = require('../../app/features/noimpact/build');
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 4).join('\n      ')); process.exitCode = 1; } };

// ---- fixture game: heroes 1034/1035, several skins; some folders fully selected, some partly
const R = 'Marvel/Content/Marvel/VFX/Particles/Characters/';
const game = [];
for (const hero of ['1034', '1035']) for (const skin of ['1', '2', '3']) for (const n of ['Hit_01', 'Hit_02', 'Skill_Cast', 'Fly_Loop']) game.push(`${R}${hero}/${hero}001/${hero}${skin}/NS_${hero}${skin}_${n}.uasset`);
game.push(`${R}1034/1034001/10341/FX_Odd.uasset`, `${R}1034/1034001/10341/T_Tex.uasset`, `${R}1034/1034001/10341/NE_Emitter.uasset`, 'Marvel/Content/Marvel/UI/WBP_X.uasset', `${R}1035/1035001/10351/NS_FAILME_Hit_01.uasset`);

(async () => {
  console.log('json');
  await t('parses concatenated docs, strings with brackets', () => {
    const d = parseJsonDocs('{"a":"x]}[{"}\n{"ok":false,"error":"boom"}\n["p","q"]'); assert.deepStrictEqual(d, [{ a: 'x]}[{' }, { ok: false, error: 'boom' }, ['p', 'q']]);
  });
  console.log('plan');
  const index = P.buildIndex(game);
  await t('index holds only NS_ systems under a hero', () => { assert.ok(!index.has(P.keyOf('Marvel/Content/Marvel/UI/WBP_X.uasset'))); assert.ok(!index.has(P.keyOf(`${R}1034/1034001/10341/T_Tex.uasset`))); assert.strictEqual(index.size, 24 + 1); });
  const all = [...index.values()];
  await t('whole folder selected -> one dir sweep; partial folder -> exact files', () => {
    const sel = all.filter(p => /\/10341\//.test(p) && /NS_/.test(p));          // 10341 holds NS_ x4 (+FX_Odd, not selected, not named NS_)
    const g = P.planGroups(sel, all); assert.strictEqual(g.length, 1); assert.strictEqual(g[0].kind, 'dir'); assert.strictEqual(g[0].expect.length, 4);
    const sel2 = all.filter(p => /Hit_0[12]/.test(p) && !/FAILME/.test(p));                          // two of four per folder -> never a dir
    const g2 = P.planGroups(sel2, all); assert.ok(g2.every(x => x.kind === 'file')); assert.strictEqual(g2.length, 12);
  });
  await t('whole skin folder collapses to a higher folder when all its children are selected', () => {
    const sel = all.filter(p => /\/1034\/1034001\//.test(p)); const g = P.planGroups(sel, all);
    assert.strictEqual(g.length, 1); assert.ok(/1034\/1034001\/$/.test(g[0].filter)); assert.strictEqual(g[0].expect.length, 12);
  });
  await t('candidates flag new / missing / preset', () => {
    const preset = [P.keyOf(all[0]), 'marvel/content/marvel/vfx/particles/characters/1034/1034001/10341/ns_gone_hit_01'];
    const baseline = new Set(all.filter(p => !/1035/.test(p)).map(P.keyOf));
    const c = P.buildCandidates({ index, keywords: ['hit'], selected: new Set(preset), preset, baseline });
    assert.ok(c.find(x => x.missing && x.name.includes('gone'))); assert.ok(c.filter(x => x.isNew).every(x => x.hero === '1035')); assert.ok(c.find(x => x.preset && !x.missing));
  });

  await t('non-ability classification: whole words, plural, camelCase, custom list', () => {
    const k = P.DEFAULT_NON_ABILITY, f = n => `${R}1034/1034001/10341/${n}.uasset`;
    assert.strictEqual(P.nonAbilityCat(f('NS_1033300_MVP_Hit_01'), k), 'MVP'); assert.strictEqual(P.nonAbilityCat(f('NS_LobbyShow_01'), k), 'Lobby');
    assert.strictEqual(P.nonAbilityCat(f('NS_103411_Emotes_Hit'), k), 'Emote'); assert.strictEqual(P.nonAbilityCat(f('NS_103411_Emotion_Hit'), k), '');
    assert.strictEqual(P.nonAbilityCat('Marvel/Content/Marvel/VFX/Activity/10130/Particles/Characters/1014/101431/NS_X_Hit', k), 'Event');
    assert.strictEqual(P.nonAbilityCat('Marvel/Content/Marvel/VFX/GameMode/2212/Particles/Characters/1033/103311/NS_X_Hit', k), 'Game mode');
    assert.strictEqual(P.nonAbilityCat(f('NS_103411_Hit_01'), k), ''); assert.strictEqual(P.nonAbilityCat(f('NS_103411_Hit_01'), []), '');
    assert.strictEqual(P.nonAbilityCat(f('NS_103411_Taunt_Hit'), ['Taunt']), 'Taunt');
  });
  await t('candidates: abilities first, non-ability grouped after by category', () => {
    const idx = P.buildIndex([...game, `${R}1034/MVP/1034300/NS_1034300_MVP_Hit_01.uasset`, `${R}1034/Chronovium/NS_103411_Chronovium_Hit_01.uasset`]);
    const c = P.buildCandidates({ index: idx, keywords: ['hit'], selected: [], preset: [], baseline: [] });
    const firstOther = c.findIndex(x => x.group === 'other'); assert.ok(firstOther > 0 && c.slice(firstOther).every(x => x.group === 'other') && c.slice(0, firstOther).every(x => x.group === 'ability'));
    assert.deepStrictEqual([...new Set(c.slice(firstOther).map(x => x.cat))], ['Chronovium', 'MVP']);
  });
  console.log('build (against fake CLI)');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ni-')); const gameFile = path.join(dir, 'game.json'); fs.writeFileSync(gameFile, JSON.stringify(game));
  const stateFile = path.join(dir, 'state.json');
  const mk = () => new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'fake-cli.js')] });
  process.env.FAKE_GAME = gameFile; process.env.FAKE_STATE = stateFile;
  const run = async (sel, over = {}) => { const ev = []; const r = await build({ cli: mk(), selectedPaths: sel, allSystems: all, modName: 'zNoImpact_9999999_P', keepBackup: true, backupDir: path.join(dir, 'bk'), verify: true, obfuscate: true, emit: e => ev.push(e), cancelled: () => false, pathOf: k => index.get(k), ...over }); return { r, ev }; };
  const state = () => JSON.parse(fs.readFileSync(stateFile, 'utf8'));
  const calls = () => state().calls;

  await t('build installs the mod under its final name with the right packages', async () => {
    const sel = all.filter(p => /Hit_0[12]/.test(p) && /1034/.test(p)); const { r } = await run(sel);
    assert.ok(r.ok, JSON.stringify(r)); const s = state(); assert.deepStrictEqual(Object.keys(s.mods), ['zNoImpact_9999999_P']);
    assert.strictEqual(s.mods['zNoImpact_9999999_P'].packages.length, sel.length); assert.strictEqual(r.edits, sel.length * 2);
    assert.ok(calls().some(c => c.includes('--set QualityLevelMask=0') && c.includes('--class NiagaraSystem')));
  });
  await t('rebuild replaces the old mod and keeps a backup', async () => {
    const sel = all.filter(p => /Hit_01/.test(p) && /1034/.test(p)); const { r } = await run(sel);
    assert.ok(r.ok); assert.strictEqual(state().mods['zNoImpact_9999999_P'].packages.length, sel.length);
    assert.ok(fs.readdirSync(path.join(dir, 'bk')).some(f => f.startsWith('zNoImpact_9999999_P')));
  });
  await t('folder sweep is used and dry-run-verified when a whole folder is selected', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] }));
    const sel = all.filter(p => /\/10342\//.test(p)); const { r } = await run(sel);
    assert.ok(r.ok); const c = calls(); assert.ok(c.filter(x => x.includes('--dry-run') && x.includes('asset sweep')).length >= 1);
    assert.ok(c.filter(x => x.startsWith('asset sweep') && !x.includes('--dry-run')).length < sel.length);
  });
  await t('an unexpected system inside a folder falls back to per-file sweeps (FX_Odd is a system not named NS_)', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] }));
    const sel = all.filter(p => /\/10341\//.test(p)); const { r, ev } = await run(sel);
    assert.ok(r.ok); assert.ok(ev.some(e => e.type === 'log' && /unselected system/.test(e.line)));
    const pk = state().mods['zNoImpact_9999999_P'].packages; assert.ok(!pk.some(p => /FX_Odd/.test(p)), 'FX_Odd must not be changed'); assert.strictEqual(pk.length, 4);
  });
  await t('a failing package blocks installation and leaves the old mod alone', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: { 'zNoImpact_9999999_P': { packages: ['old'] } }, calls: [] }));
    const bad = game.find(p => /FAILME/.test(p)); index.set(P.keyOf(bad), bad); const { r } = await run([...all.filter(p => /10341/.test(p)).slice(0, 2), bad], { allSystems: [...all, bad] });
    assert.ok(!r.ok); assert.deepStrictEqual(state().mods['zNoImpact_9999999_P'].packages, ['old']); assert.strictEqual(r.failed.length, 1);
  });
  await t('layout mismatch from verification blocks installation', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] })); process.env.FAKE_BAD_LAYOUT = '1';
    const { r } = await run(all.filter(p => /Hit_02/.test(p)).slice(0, 2)); delete process.env.FAKE_BAD_LAYOUT;
    assert.ok(!r.ok); assert.ok(!state().mods['zNoImpact_9999999_P']);
  });
  await t('game-running error surfaces as an exception-free failure', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] })); process.env.FAKE_GAME_RUNNING = '1';
    const { r, ev } = await run(all.slice(0, 2)); delete process.env.FAKE_GAME_RUNNING;
    assert.ok(!r.ok); assert.ok(ev.some(e => /Marvel Rivals is running/.test(e.line)));
  });
  await t('cancel stops between sweeps', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] })); let n = 0;
    const { r } = await run(all.filter(p => /Hit_01/.test(p)), { cancelled: () => ++n > 3 }); assert.ok(r.cancelled);
  });
  await t('rejects a bad mod name and empty selection', async () => {
    await assert.rejects(run(all.slice(0, 1), { modName: 'bad name' })); await assert.rejects(run([]));
  });
  await t('obfuscation runs after the sweeps and before verify, and is confirmed after install', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] }));
    const { r, ev } = await run(all.filter(p => /Hit_01/.test(p) && /1034/.test(p)));
    assert.ok(r.ok); assert.strictEqual(r.obfuscated, true); assert.strictEqual(r.confirmedObfuscated, true);
    const c = calls(); const iConv = c.findIndex(x => x.startsWith('mods convert')), iOv = c.findIndex(x => x.startsWith('mods overrides')), iRen = c.findIndex(x => x.startsWith('mods rename'));
    const lastSweep = c.map(x => x.startsWith('asset sweep') && !x.includes('--dry-run')).lastIndexOf(true);
    assert.ok(lastSweep < iConv && iConv < iOv && iOv < iRen, c.join(' / '));
    assert.ok(/mods convert zNoImpactBuild_9999999_P --format iostore --obfuscate/.test(c[iConv]));
    assert.strictEqual(state().mods['zNoImpact_9999999_P'].obf, true);
    assert.ok(ev.some(e => /confirmed: the installed mod is obfuscated/.test(e.line)));
  });
  await t('with obfuscation off there is no convert call', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] }));
    const { r } = await run(all.filter(p => /Hit_01/.test(p) && /1034/.test(p)), { obfuscate: false });
    assert.ok(r.ok); assert.ok(!calls().some(x => x.startsWith('mods convert')));
  });
  await t('a failed obfuscation blocks installation and keeps the old mod', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: { 'zNoImpact_9999999_P': { packages: ['old'] } }, calls: [] })); process.env.FAKE_OBF_FAIL = '1';
    const { r, ev } = await run(all.filter(p => /Hit_01/.test(p) && /1034/.test(p))); delete process.env.FAKE_OBF_FAIL;
    assert.ok(!r.ok); assert.deepStrictEqual(state().mods['zNoImpact_9999999_P'].packages, ['old']); assert.ok(ev.some(e => /obfuscation failed/.test(e.line)));
  });
  await t('a mod list that says plain after install produces a warning, not a crash', async () => {
    fs.writeFileSync(stateFile, JSON.stringify({ mods: {}, calls: [] })); process.env.FAKE_LIST_PLAIN = '1';
    const { r, ev } = await run(all.filter(p => /Hit_01/.test(p) && /1034/.test(p))); delete process.env.FAKE_LIST_PLAIN;
    assert.ok(r.ok); assert.strictEqual(r.confirmedObfuscated, false); assert.ok(ev.some(e => /NOT obfuscated/.test(e.line)));
  });
  await t('parseOverrides reads the real output shape', () => {
    const f = '/mnt/user-data/uploads/overrides.txt'; if (!fs.existsSync(f)) return;      // real-output fixture from the original author's machine; skipped elsewhere
    const txt = fs.readFileSync(f, 'utf8'); const v = parseOverrides(txt);
    assert.strictEqual(v.packages, 559); assert.strictEqual(v.matching, 559); assert.strictEqual(v.other.length, 0); assert.strictEqual(v.changes > 4000, true);
  });
  await t('stagingName', () => assert.strictEqual(stagingName('zNoImpact_9999999_P'), 'zNoImpactBuild_9999999_P'));
  console.log(`\n${pass} passed`);
})();
