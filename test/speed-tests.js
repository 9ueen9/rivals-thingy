'use strict';
// Speed: parallel extraction gives the same result as the serial path; sweeps always run one at a time (two at once corrupt the build mod) (stand-in rivals-cli with artificial delay).
const fs = require('fs'), os = require('os'), path = require('path'), assert = require('assert');
const { Cli, setLimits } = require('../app/lib/cli'); const X = require('../app/lib/extract');
const NSP = require('../app/features/noshake/plan'); const { build: nsBuild } = require('../app/features/noshake/build');
const NIP = require('../app/features/noimpact/plan'); const { build: niBuild } = require('../app/features/noimpact/build');
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 5).join('\n      ')); process.exitCode = 1; } };
setLimits({ limit: 8, lowPriority: false });
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'speed-'));
const walk = (d, o = []) => { try { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } } catch {} return o; };
const tree = d => Object.fromEntries(walk(d).map(f => [path.relative(d, f).replace(/\\/g, '/'), fs.readFileSync(f).toString('latin1')]));
const maxOverlap = spans => { let m = 0; for (const [s] of spans) m = Math.max(m, spans.filter(([a, b]) => a <= s && s < b).length); return m; };
const setEnv = o => { for (const k of ['FAKE_DELAY_MS', 'FAKE_TAG', 'FAKE_FLAKY']) delete process.env[k]; Object.assign(process.env, o); };

(async () => {
  console.log('parallel extract');
  const src = path.join(tmp, 'src'), rel = 'Marvel/Content/Marvel/Characters/1059/1059001/Animations/A_Idle';
  for (const n of ['A_Idle', 'A_Run', 'A_Jump']) { const f = path.join(src, rel.replace('A_Idle', n)); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f + '.uasset', 'ua-' + n); fs.writeFileSync(f + '.uexp', 'ue-' + n); }
  const containers = ['pakchunk0-Windows', 'pakchunk0-Windows_1_P', 'pakchunk0-Windows_2_P', 'pakchunk10-Windows'].map(n => ({ name: n, utoc: path.join(tmp, n + '.utoc') }));
  const exState = path.join(tmp, 'ex-state.json'); process.env.FAKE_STATE = exState; process.env.FAKE_SRC = src;
  const mkEx = () => new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'fake-cli.js')] });
  const pass1 = async (out, jobs, cancelled = () => false, cli = mkEx()) => { const ev = []; try { fs.rmSync(exState); } catch {} const r = await X.extractPass({ cli, containers, out, filters: ['/Animations/'], emit: e => ev.push(e), cancelled, label: 'T', jobs }); return { r, ev }; };
  await t('same cache, counts and logs as serial; the later container still wins; faster', async () => {
    setEnv({ FAKE_DELAY_MS: '150', FAKE_TAG: '1' });
    let t0 = Date.now(); const s = await pass1(path.join(tmp, 'o-serial'), 1); const tSerial = Date.now() - t0;
    t0 = Date.now(); const p = await pass1(path.join(tmp, 'o-par'), 4); const tPar = Date.now() - t0;
    assert.deepStrictEqual(tree(path.join(tmp, 'o-par')), tree(path.join(tmp, 'o-serial')));
    assert.ok(Object.values(tree(path.join(tmp, 'o-par'))).every(v => v.endsWith('#pakchunk10-Windows.utoc')), 'newest container wins');
    for (const k of ['containers', 'extracted', 'overwritten', 'errors', 'failedContainers']) assert.deepStrictEqual(p.r[k], s.r[k], k);
    assert.strictEqual(p.r.overwritten, 3 * 3);   // 3 packages seen again in each of the 3 later containers
    assert.deepStrictEqual(p.ev.filter(e => e.type === 'log'), s.ev.filter(e => e.type === 'log'));
    assert.ok(p.ev.some(e => e.type === 'progress' && e.done === 4 && e.total === 4));
    assert.ok(!fs.readdirSync(path.join(tmp, 'o-par')).some(n => n.startsWith('.part-')), 'no leftovers');
    assert.ok(tPar < tSerial * 0.7, `parallel ${tPar} ms vs serial ${tSerial} ms`);
  });
  await t('jobs 1 is the untouched serial path (one container at a time)', async () => {
    setEnv({ FAKE_DELAY_MS: '40' }); await pass1(path.join(tmp, 'o-one'), 1); assert.strictEqual(maxOverlap(JSON.parse(fs.readFileSync(exState, 'utf8')).spans), 1);
    await pass1(path.join(tmp, 'o-four'), 4); assert.ok(maxOverlap(JSON.parse(fs.readFileSync(exState, 'utf8')).spans) >= 2);
  });
  await t('cancel mid-pool stops quickly and leaves no part folders', async () => {
    setEnv({ FAKE_DELAY_MS: '600' }); const cli = mkEx(); let flag = false; setTimeout(() => { flag = true; cli.cancel(); }, 120);
    const t0 = Date.now(); const { r } = await pass1(path.join(tmp, 'o-cancel'), 4, () => flag, cli);
    assert.ok(r.cancelled && Date.now() - t0 < 450, `took ${Date.now() - t0} ms`); assert.ok(!walk(path.join(tmp, 'o-cancel')).length);
  });
  await t('a container that fails is reported the same way in parallel', async () => {
    setEnv({}); const bad = [...containers, { name: 'pakchunk_bad', utoc: path.join(tmp, 'pakchunk_bad.utoc') }]; const run = jobs => { try { fs.rmSync(exState); } catch {} return X.extractPass({ cli: mkEx(), containers: bad, out: path.join(tmp, 'o-bad' + jobs), filters: ['/Animations/'], emit: () => {}, cancelled: () => false, label: 'T', jobs }); };
    const a = await run(1), b = await run(4); assert.deepStrictEqual(b.failedContainers, a.failedContainers); assert.strictEqual(b.failedContainers.length, 1); assert.deepStrictEqual(tree(path.join(tmp, 'o-bad4')), tree(path.join(tmp, 'o-bad1')));
  });

  console.log('sweeps stay one at a time: No Shake');
  const AB = 'Marvel/Content/Marvel/AbilitySystem/', GAS = 'Marvel/Plugins/MarvelGAS/Content/Marvel/AbilitySystem/', g = [];
  const add = (root, hero, id, names) => names.forEach(n => g.push(`${root}${hero}/${id}/${n}.uasset`));
  add(AB, 1059, 105921, ['CameraShake_105921', 'CameraShake_105921_02', 'CameraInterp_105921_01']); add(AB, 1059, 105951, ['CameraShake_105951', 'CameraInterp_105951']); add(GAS, 1059, 105904, ['CameraShake_105904_01', 'CameraInterp_105904_01']);
  add(AB, 1041, 104141, ['CameraShake_104141', 'CameraInterp_104141']); add(AB, 1057, 105771, ['CameraShake_105771', 'CameraInterp_105771_BP']); add(AB, 1031, 103131, ['CameraShake_103131_BP', 'CameraShake_103131_Hit']);
  const plan = NSP.buildPlan({ abilityEntries: g, animEntries: g }), sweeps = NSP.planSweeps(plan, {});
  const nsDir = fs.mkdtempSync(path.join(tmp, 'ns-')), nsState = path.join(nsDir, 'state.json'), nsGame = path.join(nsDir, 'game.json'); fs.writeFileSync(nsGame, JSON.stringify(g));
  const nsRun = async (jobs, over = {}) => { try { fs.rmSync(nsState); } catch {} process.env.FAKE_STATE = nsState; process.env.FAKE_GAME = nsGame; const ev = [];
    const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'noshake', 'fake-cli.js')] });
    const r = await nsBuild({ cli, jobs, sweeps, modName: 'zzNoShake_9999999_P', keepBackup: true, backupDir: path.join(nsDir, 'bk'), verify: true, obfuscate: true, emit: e => ev.push(e), cancelled: () => false, ...over }); const st = JSON.parse(fs.readFileSync(nsState, 'utf8'));
    return { r, ev, st, logs: ev.filter(e => e.type === 'log' && !/^Fast:/.test(e.line)).map(e => e.line) }; };
  assert.ok(sweeps.length >= 6);
  await t('sweeps never overlap, even in Fast: same report, packages and log in every Speed setting', async () => {
    setEnv({ FAKE_DELAY_MS: '80' }); const s = await nsRun(1), p = await nsRun(4);
    assert.ok(s.r.ok && p.r.ok, p.logs.join('\n'));
    for (const k of ['ok', 'installed', 'swept', 'perAbility', 'failed', 'violations', 'extra', 'emptyAbilities', 'unparsed', 'keys']) assert.deepStrictEqual(p.r[k], s.r[k], k);
    assert.deepStrictEqual(p.logs, s.logs); assert.deepStrictEqual(Object.keys(p.st.mods), Object.keys(s.st.mods));
    assert.deepStrictEqual([...p.st.mods['zzNoShake_9999999_P'].packages].sort(), [...s.st.mods['zzNoShake_9999999_P'].packages].sort());
    const sw = st => st.calls.map((c, i) => [c, st.spans[i]]).filter(([c]) => c.startsWith('asset sweep')).map(x => x[1]);
    assert.strictEqual(maxOverlap(sw(s.st)), 1); assert.strictEqual(maxOverlap(sw(p.st)), 1, 'sweeps overlapped'); assert.ok(!p.ev.some(e => e.type === 'log' && /^Fast:/.test(e.line)));
    assert.ok(p.ev.filter(e => e.type === 'progress').length === sweeps.length);
  });
  await t('jobs 2 (Balanced) stays serial', async () => { setEnv({ FAKE_DELAY_MS: '30' }); const s = await nsRun(2); assert.ok(s.r.ok); assert.ok(!s.ev.some(e => /^Fast:/.test(e.line || ''))); });
  await t('a sweep that fails every time still blocks the install (Fast)', async () => {
    setEnv({ FAKE_GAME_RUNNING: '' }); process.env.FAKE_BAD_PROP = '1'; const p = await nsRun(4); delete process.env.FAKE_BAD_PROP; assert.ok(!p.r.ok && !p.r.installed && p.r.violations.length > 0);
  });
  await t('cancel while sweeps run (Fast): stops fast, nothing installed', async () => {
    setEnv({ FAKE_DELAY_MS: '400' }); try { fs.rmSync(nsState); } catch {} let flag = false; const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'noshake', 'fake-cli.js')] });
    setTimeout(() => { flag = true; cli.cancel(); }, 150); const t0 = Date.now(); const ev = [];
    const r = await nsBuild({ cli, jobs: 4, sweeps, modName: 'zzNoShake_9999999_P', keepBackup: true, backupDir: path.join(nsDir, 'bk'), verify: true, obfuscate: true, emit: e => ev.push(e), cancelled: () => flag });
    assert.ok(r.cancelled && !r.installed && Date.now() - t0 < 1500, `took ${Date.now() - t0} ms`); let fin = null; try { fin = JSON.parse(fs.readFileSync(nsState, 'utf8')).mods['zzNoShake_9999999_P']; } catch {} assert.ok(!fin, 'nothing installed under the final name');
  });

  console.log('sweeps stay one at a time: No Impact');
  const R = 'Marvel/Content/Marvel/VFX/Particles/Characters/', ng = [];
  for (const hero of ['1034', '1035']) for (const skin of ['1', '2', '3']) for (const n of ['Hit_01', 'Hit_02', 'Skill_Cast', 'Fly_Loop']) ng.push(`${R}${hero}/${hero}001/${hero}${skin}/NS_${hero}${skin}_${n}.uasset`);
  const index = NIP.buildIndex(ng), all = [...index.values()], sel = all.filter(p => /Hit_0[12]/.test(p));
  const niDir = fs.mkdtempSync(path.join(tmp, 'ni-')), niState = path.join(niDir, 'state.json'), niGame = path.join(niDir, 'game.json'); fs.writeFileSync(niGame, JSON.stringify(ng));
  const niRun = async (jobs) => { try { fs.rmSync(niState); } catch {} process.env.FAKE_STATE = niState; process.env.FAKE_GAME = niGame; const ev = [];
    const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'noimpact', 'fake-cli.js')] });
    const r = await niBuild({ cli, jobs, selectedPaths: sel, allSystems: all, modName: 'zNoImpact_9999999_P', keepBackup: true, backupDir: path.join(niDir, 'bk'), verify: true, obfuscate: true, emit: e => ev.push(e), cancelled: () => false, pathOf: k => index.get(k) });
    return { r, ev, st: JSON.parse(fs.readFileSync(niState, 'utf8')), logs: ev.filter(e => e.type === 'log' && !/^Fast:/.test(e.line)).map(e => e.line) }; };
  await t('sweeps never overlap, even in Fast: same result and packages in every Speed setting', async () => {
    setEnv({ FAKE_DELAY_MS: '70' }); const s = await niRun(1), p = await niRun(5); assert.ok(s.r.ok && p.r.ok, p.logs.join('\n'));
    for (const k of ['ok', 'swept', 'edits', 'failed', 'untouched']) assert.deepStrictEqual(p.r[k], s.r[k], k);
    assert.deepStrictEqual(p.logs, s.logs); assert.deepStrictEqual([...p.st.mods['zNoImpact_9999999_P'].packages].sort(), [...s.st.mods['zNoImpact_9999999_P'].packages].sort());
    const sw = st => st.calls.map((c, i) => [c, st.spans[i]]).filter(([c]) => c.startsWith('asset sweep')).map(x => x[1]);
    assert.strictEqual(maxOverlap(sw(s.st)), 1); assert.strictEqual(maxOverlap(sw(p.st)), 1, 'sweeps overlapped'); assert.ok(!p.ev.some(e => /^Fast:/.test(e.line || '')));
  });
  await t('a permanently failing sweep still blocks the install (Fast)', async () => {
    setEnv({}); const bad = [...ng, `${R}1035/1035001/10351/NS_FAILME_Hit_01.uasset`]; fs.writeFileSync(niGame, JSON.stringify(bad)); const idx2 = NIP.buildIndex(bad), all2 = [...idx2.values()];
    const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'noimpact', 'fake-cli.js')] }); try { fs.rmSync(niState); } catch {} const ev = [];
    const r = await niBuild({ cli, jobs: 5, selectedPaths: all2.filter(p => /Hit_0[12]/.test(p)), allSystems: all2, modName: 'zNoImpact_9999999_P', keepBackup: true, backupDir: path.join(niDir, 'bk'), verify: true, obfuscate: true, emit: e => ev.push(e), cancelled: () => false, pathOf: k => idx2.get(k) });
    assert.ok(!r.ok && r.failed.length > 0); fs.writeFileSync(niGame, JSON.stringify(ng));
  });
  await t('cancel mid-build (Fast)', async () => {
    setEnv({ FAKE_DELAY_MS: '400' }); try { fs.rmSync(niState); } catch {} let flag = false; const cli = new Cli({ exe: process.execPath, prefixArgs: [path.join(__dirname, 'noimpact', 'fake-cli.js')] }); setTimeout(() => { flag = true; cli.cancel(); }, 150);
    const t0 = Date.now(); const r = await niBuild({ cli, jobs: 4, selectedPaths: sel, allSystems: all, modName: 'zNoImpact_9999999_P', keepBackup: true, backupDir: path.join(niDir, 'bk'), verify: true, obfuscate: true, emit: () => {}, cancelled: () => flag, pathOf: k => index.get(k) });
    assert.ok(r.cancelled && !r.ok && Date.now() - t0 < 1500, `took ${Date.now() - t0} ms`);
  });
  console.log(`\n${pass} speed tests passed`); fs.rmSync(tmp, { recursive: true, force: true });
})();
