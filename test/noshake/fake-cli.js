// Stand-in for rivals-cli.exe (asset list / asset sweep with --class and --set / mods ...) for the No Shake tests.
const fs = require('fs'), path = require('path');
const args = process.argv.slice(2);
const T0 = Date.now(), sleep = ms => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
if (+process.env.FAKE_DELAY_MS) sleep(+process.env.FAKE_DELAY_MS);          // artificial work time, outside the lock, so parallel runs really overlap
if (process.env.FAKE_STATE) {                                                // calls may run side by side: one at a time touches the state file
  const lock = process.env.FAKE_STATE + '.lock';
  for (;;) { try { fs.mkdirSync(lock); break; } catch { try { if (Date.now() - fs.statSync(lock).mtimeMs > 3000) fs.rmdirSync(lock); } catch {} sleep(4); } }
  process.on('exit', () => { try { fs.rmdirSync(lock); } catch {} });
}
const STATE = process.env.FAKE_STATE, GAME = JSON.parse(fs.readFileSync(process.env.FAKE_GAME, 'utf8'));
const st = fs.existsSync(STATE) ? JSON.parse(fs.readFileSync(STATE, 'utf8')) : { mods: {}, calls: [] };
const save = () => { (st.spans = st.spans || []).push([T0, Date.now()]); fs.writeFileSync(STATE, JSON.stringify(st)); };
st.calls.push(args.join(' '));
const json = args.includes('--json'); const opt = n => { const i = args.indexOf(n); return i < 0 ? null : args[i + 1]; };
const all = n => args.reduce((o, a, i) => (a === n ? [...o, args[i + 1]] : o), []);
const out = v => console.log(JSON.stringify(v, null, 2));
const fail = (msg, doc) => { if (doc) out(doc); json ? out({ ok: false, error: msg }) : console.error('error: ' + msg); save(); process.exit(1); };
const [a, b] = args;
const CLS = { LegacyCameraShakePattern: /\/camera ?shake[^/]*$/i, CameraInterp: /\/camerainterp[^/]*$/i };
if (a === 'asset' && b === 'list') {
  const f = (opt('--filter') || '').toLowerCase(); out(GAME.filter(p => p.toLowerCase().includes(f)));
} else if (a === 'asset' && b === 'sweep') {
  const f = (opt('--filter') || '').toLowerCase(), into = opt('--into'), dry = args.includes('--dry-run'), c = opt('--class'), sets = all('--set');
  if (process.env.FAKE_GAME_RUNNING && !dry) fail('Marvel Rivals is running. Close it first.');
  if (process.env.FAKE_FLAKY && f.includes(process.env.FAKE_FLAKY.toLowerCase()) && !dry && !st.flaky) { st.flaky = 1; fail('transient failure'); }
  if (!CLS[c]) fail('unknown class ' + c);
  const matched = GAME.filter(p => p.toLowerCase().includes(f));
  const hit = matched.filter(p => CLS[c].test('/' + p.replace(/\.uasset$/, '')));
  const boolSet = sets.some(s => /=(false|true)$/i.test(s));
  if (process.env.FAKE_BOOL_NUM && boolSet) { out({ matched: matched.length, changed: [], untouched: 0, failed: hit.map(p => ({ entry: p, reason: 'cannot read "false" as a bool' })) }); fail(hit.length + ' package(s) failed'); }
  const changes = sets.map(s => { const [n, v] = s.split('='); return /^Enable/.test(n) ? `${n} = true -> ${v}` : `Roll.${n} = 3.5 -> ${v}`; });
  if (process.env.FAKE_BAD_PROP && c === 'LegacyCameraShakePattern') changes.push('ShakeScale = 1 -> 0');
  const changed = hit.map(p => ({ entry: p, changes }));
  const rep = { matched: matched.length, changed, untouched: 0, other_class: matched.length - hit.length, failed: [] };
  if (!dry) { st.mods[into] = st.mods[into] || { packages: [] }; changed.forEach(ch => { if (!st.mods[into].packages.includes(ch.entry)) st.mods[into].packages.push(ch.entry); }); }
  out(rep);
} else if (a === 'mods' && b === 'delete') {
  const n = args[2], dry = args.includes('--dry-run'), ok = !!st.mods[n]; if (ok && !dry) delete st.mods[n];
  out({ results: [ok ? { mod: n, ok: true } : { mod: n, ok: false, error: 'no mod named ' + n }] }); if (!ok) fail('1 of 1 mod(s) were not deleted');
} else if (a === 'mods' && b === 'copy') { const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod ' + n); fs.mkdirSync(to, { recursive: true }); fs.writeFileSync(path.join(to, n + '.copy.json'), JSON.stringify(st.mods[n])); console.log('copied ' + n);
} else if (a === 'mods' && b === 'pack') {
  const to = opt('--to'), src = args[2]; if (process.env.FAKE_PACK_FAIL) fail('pack failed');
  const walk = (d, o = []) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); e.isDirectory() ? walk(p, o) : o.push(p); } return o; };
  st.mods[to] = { packages: walk(src).filter(p => /\.uasset$/.test(p)).map(p => path.relative(src, p).replace(/\\/g, '/')) }; console.log('packed ' + st.mods[to].packages.length);
} else if (a === 'mods' && b === 'rename') { const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod ' + n); st.mods[to] = st.mods[n]; delete st.mods[n]; console.log(`renamed ${n} to ${to}`);
} else if (a === 'mods' && b === 'check') { if (process.env.FAKE_CHECK_FAIL) { console.log('import missing: /Game/X'); fail('1 package failed'); } console.log('ok');
} else if (a === 'mods' && b === 'overrides') {
  const n = args[2]; if (!st.mods[n]) fail('no mod ' + n); console.log(n);
  st.mods[n].packages.forEach(p => { console.log(`  ${p}  (BlueprintGeneratedClass)`); console.log(process.env.FAKE_BAD_LAYOUT ? '    layout differs from the game: 1 property(ies) added' : "    matches the game's current layout"); console.log('    changes 1 value(s):'); console.log(/\/Animations\//.test(p) ? `      X FloatCurves.Time: game 0.1, here 0` : `      X Default.Roll.Amplitude: game 3.5, here 0`); if (process.env.FAKE_BAD_VALUE) console.log('      X Default.Foo.Bar: game 1, here 0'); });
} else if (a === 'mods' && b === 'convert') {
  const n = args[2]; if (!st.mods[n]) fail('no mod ' + n); if (process.env.FAKE_OBF_FAIL) { out({ results: [{ mod: n, ok: false, error: 'blocks could not be re-encrypted' }] }); fail('1 mod(s) failed'); }
  if (args.includes('--obfuscate')) st.mods[n].obf = true; out({ results: [{ mod: n, ok: true, report: { obfuscated: !!st.mods[n].obf } }] });
} else if (a === 'mods' && b === 'conflicts') {          // the Toolkit's report shape: files carried by more than one mod, the mod whose copy loads first at index 0
  const pr = n => { const m = /_(\d+)_P$/i.exec(n); return m ? +m[1] : -1; };
  const order = (x, y) => pr(y) - pr(x) || (x.toLowerCase() < y.toLowerCase() ? -1 : x.toLowerCase() > y.toLowerCase() ? 1 : 0);
  const by = {}; for (const [n, v] of Object.entries(st.mods)) for (const p of v.packages || []) (by[p.toLowerCase()] = by[p.toLowerCase()] || []).push(n);
  const asset_conflicts = Object.entries(by).filter(([, m]) => m.length > 1).map(([asset, m]) => ({ asset, mods: m.sort(order).map(x => x + '.pak'), overrides_game: true }));
  out({ groups: [], asset_conflicts, mods_scanned: Object.keys(st.mods).length });
} else if (a === 'mods' && b === 'list') { out({ mods: Object.entries(st.mods).map(([k, v]) => ({ display_name: k, obfuscated: !!v.obf })) });
} else fail('unknown fake command ' + args.join(' '));
save();
