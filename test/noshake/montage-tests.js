// Montage step: real manifest + real patched files, stand-in rivals-cli (mods extract serves the vanilla files).
const fs = require('fs'), os = require('os'), path = require('path'), assert = require('assert');
const M = require('../../app/features/noshake/montage');
const P = require('../../app/features/noshake/plan');
const X = require('../../app/lib/extract');
const VAN = process.env.VANILLA_DIR;                 // folder holding Marvel/... of the vanilla montages
let pass = 0; const t = async (n, f) => { try { await f(); pass++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n      ' + (e.stack || e).split('\n').slice(0, 5).join('\n     ')); process.exitCode = 1; } };
const walk = (d, o = []) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; };

(async () => {
  const list = walk(VAN).filter(f => /\.uasset$/.test(f)).map(f => '/Marvel/' + f.split('/Marvel/').slice(1).join('/Marvel/'));
  await t('discoverEntries: finds a hero\'s montages in the game file list by name, no stored list', () => {
    const d = M.discoverEntries(list, '1055'); assert.ok(d.length >= 10 && d.every(x => x.hero === '1055' && /^Marvel\/Content\//.test(x.path)), JSON.stringify(d.slice(0, 2)));
    assert.ok(d.every(x => /^\d{6}$/.test(x.ability) || x.ability === 'other'));
    assert.strictEqual(M.discoverEntries(['/Marvel/Content/Marvel/Characters/1055/1055001/Animations/105511_Run_Seq.uasset'], '1055').length, 0);
    assert.strictEqual(M.discoverEntries(['/Marvel/Content/Marvel/Characters/1055/1055501/Animations/105511_Primary_MT.uasset'], '1055').length, 0, 'another skin');
  });
  const found = M.discoverEntries(list, '1055');
  const plan = P.buildPlan({ abilityEntries: [], animEntries: [], heroes: ['1055'], montages: found });
  await t('plan: Daredevil montages hang on their abilities', () => { assert.deepStrictEqual(plan.heroes.map(h => h.hero), ['1055']); assert.strictEqual(plan.total, found.length); });
  const mk = (vanillaTweak) => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'nsm-')); const gameRoot = path.join(root, 'game'); const paks = X.paksDir(gameRoot); fs.mkdirSync(paks, { recursive: true });
    fs.writeFileSync(path.join(paks, 'pakchunkCharacters-Windows.utoc'), 'x'); const mods = {}; const calls = [];
    const cli = { run: async (args, o = {}) => {
      calls.push(args.join(' ')); const r = (doc, code = 0, out = '') => ({ code, out: out || JSON.stringify(doc), err: '', docs: [doc], error: code ? 'failed' : '' });
      if (args[0] === 'mods' && args[1] === 'extract') {
        const out = args[args.indexOf('--out') + 1], fl = args.reduce((a, x, i) => x === '--filter' ? [...a, args[i + 1].toLowerCase()] : a, []); const ex = [];
        for (const f of walk(VAN)) { const rel = 'Marvel/' + f.split('/Marvel/').slice(1).join('/Marvel/'); const key = rel.toLowerCase().replace(/\.(uasset|uexp)$/, ''); if (!fl.some(x => key.includes(x))) continue;
          const dst = path.join(out, rel); fs.mkdirSync(path.dirname(dst), { recursive: true }); let b = fs.readFileSync(f); if (vanillaTweak && vanillaTweak(rel)) b = Buffer.concat([b, Buffer.from([1])]); fs.writeFileSync(dst, b); ex.push(rel); }
        return ex.length ? r({ extracted: ex, errors: [] }) : { code: 1, out: '', err: 'No matching packages', docs: [], error: 'No matching packages' };
      }
      if (args[0] === 'mods' && args[1] === 'delete') { const n = args[2], ok = !!mods[n]; if (ok && !args.includes('--dry-run')) delete mods[n]; return r({ results: [{ mod: n, ok }] }, ok ? 0 : 1); }
      if (args[0] === 'mods' && args[1] === 'pack') { mods[args[args.indexOf('--to') + 1]] = { files: walk(args[2]).length }; return r({}, 0, 'packed'); }
      if (args[0] === 'mods' && args[1] === 'check') return r({}, 0, 'ok');
      if (args[0] === 'mods' && args[1] === 'overrides') return r({}, 0, args[2]);
      if (args[0] === 'mods' && args[1] === 'rename') { mods[args[args.indexOf('--to') + 1]] = mods[args[2]]; delete mods[args[2]]; return r({}, 0, 'ok'); }
      return r({}, 1);
    } };
    return { root, gameRoot, cli, mods, calls };
  };
  const run = async (env, wanted, extra = {}) => { const ev = []; const res = await M.prepareMontages({ cli: env.cli, gameRoot: env.gameRoot, wanted, workDir: path.join(env.root, 'work'), swapSfx: [], emit: e => ev.push(e), cancelled: () => false, ...extra }); return { res, ev, files: res.ok ? walk(res.src).length : 0 }; };
  const wantedOf = pl => P.planMontages(pl, {});
  await t('Daredevil: every montage with camera curves is zeroed from the game files (no stored copy)', async () => {
    const e = mk(); const { res } = await run(e, wantedOf(plan));
    assert.ok(res.ok && res.used >= 10 && res.byHero['1055'] === res.used, JSON.stringify({ used: res.used, none: res.none, sk: res.skipped.slice(0, 2) })); assert.strictEqual(res.skipped.length, 0);
    const ME = require('../../app/lib/montage-edit');
    const SRC = walk(res.src); const get = (k, x) => fs.readFileSync(SRC.find(f => f.toLowerCase().endsWith(k + x)));
    for (const k of res.keys) { const ua = get(k, '.uasset'), ue = get(k, '.uexp'); const z = ME.zeroCameraCurves(ua, ue); assert.ok(z.curves.length === 6 && z.changed === 0, k); }
    if (process.env.NOSHAKE_DIR) { const NS = walk(process.env.NOSHAKE_DIR); let n = 0; for (const k of res.keys) { const f = NS.find(x => x.toLowerCase().endsWith(k + '.uexp')); if (!f) continue; assert.ok(fs.readFileSync(f).equals(get(k, '.uexp')), 'differs from the working mod: ' + k); n++; } assert.ok(n >= 10, 'compared ' + n); }
  });
  await t('a montage whose header cannot be read is left alone and reported; the rest is kept', async () => {
    const e = mk(); const w = wantedOf(plan); const bad = w[0].name; const orig = e.cli.run;
    e.cli.run = async (a, o) => { const r = await orig(a, o); if (a[1] === 'extract') { const out = a[a.indexOf('--out') + 1]; for (const f of walk(out)) if (f.endsWith(bad + '.uasset')) fs.writeFileSync(f, Buffer.from('garbage')); } return r; };
    const { res } = await run(e, w); assert.ok(res.ok && res.skipped.length === 1 && res.skipped[0].name === bad, JSON.stringify(res.skipped));
  });
  await t('hero switched off: its montages are not read', async () => { const e = mk(); const w = P.planMontages(plan, { heroOff: new Set(['1055']) }); assert.strictEqual(w.length, 0); const res = await M.prepareMontages({ cli: e.cli, gameRoot: e.gameRoot, wanted: w, workDir: path.join(e.root, 'work'), swapSfx: [], emit: () => {}, cancelled: () => false }); assert.ok(res.ok && res.empty); });
  await t('Skin Swap sounds: the same retag is applied to a montage made from the game files', async () => {
    const ME = require('../../app/lib/montage-edit'); let pick = null;
    for (const w of wantedOf(plan)) { const ua = fs.readFileSync(path.join(VAN, w.path + '.uasset')), ue = fs.readFileSync(path.join(VAN, w.path + '.uexp')); const rec = ME.soundRecords(ua, ue).filter(r => r.tag !== null); const tag = [...new Set(rec.map(r => r.tag))].find(x => x >= 300 && x < 900); if (tag && rec.some(r => r.tag === 1)) { pick = { w, tag }; break; } }
    assert.ok(pick, 'no Daredevil montage with a second skin\'s sounds'); const e = mk(); const sw = [{ char: '1055', sfx: String(pick.tag), target: '001', name: 'x' }];
    const { res } = await run(e, wantedOf(plan), { swapSfx: sw }); assert.ok(res.sfx.packages > 0 && res.sfx.entries.length === 1, JSON.stringify(res.sfx));
    assert.notStrictEqual(M.sigOf([]), M.sigOf(sw)); assert.deepStrictEqual(M.readSwapSfx(path.join(e.root, 'none.json')), []);
  });
  if (process.env.NOSHAKE_DIR) await t('whole roster: the zeroer reproduces the working mod\'s montages byte for byte (same-size pairs)', () => {
    const ME = require('../../app/lib/montage-edit'); const NS = new Map(walk(process.env.NOSHAKE_DIR).map(f => [f.toLowerCase().replace(/^.*?(marvel\/content\/)/, '$1'), f]));
    let match = 0, other = 0;
    for (const f of walk(VAN)) { if (!/\.uexp$/.test(f)) continue; const k = f.toLowerCase().replace(/^.*?(marvel\/content\/)/, '$1'); if (!/\/(characters|abilitysystem)\//.test(k) || !NS.has(k)) continue;
      const ua = f.slice(0, -5) + '.uasset'; if (!fs.existsSync(ua)) continue; const z = ME.zeroCameraCurves(fs.readFileSync(ua), fs.readFileSync(f)); if (!z.curves.length) continue;
      (z.buf.equals(fs.readFileSync(NS.get(k))) ? match++ : other++); }
    assert.ok(match >= 780 && match / (match + other) > 0.95, match + ' match, ' + other + ' differ');
  });
  if (process.env.NOSHAKE_DIR) await t('never writes a byte the working mod leaves alone (a look-alike curve across two exports corrupted a Niagara notify: "Serial size mismatch")', () => {
    const E = require('../../app/lib/montage-edit'); let n = 0;
    for (const f of walk(VAN).filter(x => /\.uexp$/i.test(x))) {
      const m = path.join(process.env.NOSHAKE_DIR, path.relative(VAN, f)); if (!fs.existsSync(m)) continue;
      const ue = fs.readFileSync(f), mod = fs.readFileSync(m); if (ue.length !== mod.length) continue;
      const r = E.zeroCameraCurves(fs.readFileSync(f.replace(/uexp$/i, 'uasset')), ue); n++;
      for (let i = 0; i < ue.length; i++) if (r.buf[i] !== ue[i] && mod[i] === ue[i]) assert.fail(path.basename(f) + ' byte ' + i + ' changed but the working mod keeps it');
    }
    assert.ok(n > 1000, n + ' pairs');
  });
  console.log(pass + ' passed');
  await t('camera moves that hold an offset (an ultimate pulling the camera back) are kept; kicks and swings are still zeroed', () => {
    const E = require('../../app/lib/montage-edit'), k = a => a.map(([t, v]) => ({ t, v }));
    assert.ok(E.isHold(k([[0, 0], [0.067, -5], [0.967, -400], [1.83, -275], [2.6, -362], [5.33, -381], [6.5, -350], [9, -405], [9.3, -345], [10.07, -45], [10.33, 0]])), 'Luna 103171_MT');
    assert.ok(!E.isHold(k([[0, 0], [0.33, 60], [0.83, -50], [1.27, -2.9], [1.5, 0]])), 'Star-Lord 104341_Start_MT');
    assert.ok(!E.isHold(k([[0, 0], [1, 5], [3, 5], [4, 0]])), 'small');
    assert.ok(!E.isHold(k([[0, 0], [0.5, 300], [1, 0]])), 'short');
  });
  await t('with the camera interp kept, smooth camera swings (ultimates) are kept too; jitter and weapon kicks are not', () => {
    const E = require('../../app/lib/montage-edit'), k = a => a.map(([t, v]) => ({ t, v }));
    assert.ok(E.isMove(k([[0, 0], [0.83, -60], [1.33, -170], [1.47, -670], [2.33, -750], [3.1, 0]])), 'Strange 101871');
    assert.ok(E.isMove(k([[0, 0], [0.33, 60], [0.83, -50], [1.27, -2.9], [1.5, 0]])), 'Star-Lord 104341');
    assert.ok(E.isMove(k([[0, 0], [0.4, 255], [0.8, -100], [1.23, 0]])), 'swing kick');
    assert.ok(!E.isMove(k([[0, 0], [0.1, 8], [0.2, -8], [0.3, 6], [0.4, -6], [1.3, 0]])), 'jitter');
    assert.ok(!E.isMove(k([[0, 0], [0.5, 300], [0.9, 0]])), 'short kick');
    const Z = E.zeroCameraCurves; assert.strictEqual(typeof Z, 'function');
  });
})();