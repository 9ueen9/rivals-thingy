// Stand-in for rivals-cli.exe for tests. Mirrors the JSON/text shapes read from the real source (main.rs, sweep.rs).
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
const out = v => console.log(JSON.stringify(v, null, 2));
const cls = p => /\/(NS|FX)_[^/]*$/i.test(p) ? 'NiagaraSystem' : 'Other';
const fail = (msg, doc) => { if (doc) out(doc); json ? out({ ok: false, error: msg }) : console.error('error: ' + msg); save(); process.exit(1); };
const [a, b] = args;
if (a === 'asset' && b === 'list') {
  const f = (opt('--filter') || '').toLowerCase().replace(/\\/g, '/');
  out(GAME.filter(p => p.toLowerCase().includes(f)));
} else if (a === 'asset' && b === 'sweep') {
  const f = (opt('--filter') || '').toLowerCase(), into = opt('--into'), dry = args.includes('--dry-run'), c = opt('--class');
  if (process.env.FAKE_GAME_RUNNING && !dry) fail('Marvel Rivals is running. Close it first.');
  if (process.env.FAKE_FLAKY && f.includes(process.env.FAKE_FLAKY.toLowerCase()) && !dry && !st.flaky) { st.flaky = 1; fail('transient failure'); }
  const matched = GAME.filter(p => p.toLowerCase().includes(f));
  const hit = matched.filter(p => !c || cls(p) === c);
  const failed = hit.filter(p => /FAILME/.test(p)).map(p => ({ entry: p, reason: 'could not patch' }));
  const changed = hit.filter(p => !/FAILME/.test(p)).map(p => ({ entry: p, changes: ['QualityLevelMask = 63 -> 0', 'QualityLevelMask = 28 -> 0'] }));
  const rep = { matched: matched.length, changed, untouched: 0, other_class: matched.length - hit.length, replaced: 0, layered: true, failed, skipped: {}, written: dry ? null : 'x', carried_chunks: 0 };
  if (!dry) { st.mods[into] = st.mods[into] || { packages: [] }; changed.forEach(ch => { if (!st.mods[into].packages.includes(ch.entry)) st.mods[into].packages.push(ch.entry); }); }
  out(rep); if (failed.length) fail(`${failed.length} package(s) failed`);
} else if (a === 'mods' && b === 'delete') {
  const n = args[2], dry = args.includes('--dry-run'), ok = !!st.mods[n];
  if (ok && !dry) delete st.mods[n];
  out({ results: [ok ? { mod: n, ok: true, files: ['~mods/' + n + '.pak'] } : { mod: n, ok: false, error: 'no mod named ' + n }] });
  if (!ok) fail('1 of 1 mod(s) were not deleted');
} else if (a === 'mods' && b === 'copy') {
  const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod ' + n);
  fs.mkdirSync(to, { recursive: true }); fs.writeFileSync(path.join(to, n + '.copy.json'), JSON.stringify(st.mods[n])); console.log('copied ' + n);
} else if (a === 'mods' && b === 'rename') {
  const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod ' + n); if (st.mods[to]) fail(to + ' already exists');
  st.mods[to] = st.mods[n]; delete st.mods[n]; console.log(`renamed ${n} to ${to}`);
} else if (a === 'mods' && b === 'overrides') {
  const n = args[2]; if (!st.mods[n]) fail('no mod ' + n);
  console.log(n);
  st.mods[n].packages.forEach(p => { console.log(`  ${p}  (NiagaraSystem)`); console.log(process.env.FAKE_BAD_LAYOUT && /Hit_02/.test(p) ? '    layout differs from the game: 2 property(ies) added' : "    matches the game's current layout"); console.log('    changes 2 value(s):'); console.log('      X VersionData[0].Platforms.QualityLevelMask: game 63, here 0'); });
} else if (a === 'mods' && b === 'convert') {
  const n = args[2]; if (!st.mods[n]) fail('no mod ' + n);
  if (process.env.FAKE_OBF_FAIL) { out({ results: [{ mod: n, ok: false, error: 'blocks could not be re-encrypted' }] }); fail('1 mod(s) failed'); }
  if (args.includes('--obfuscate')) st.mods[n].obf = true; if (args.includes('--no-obfuscate')) st.mods[n].obf = false;
  out({ results: [{ mod: n, ok: true, report: { obfuscated: !!st.mods[n].obf, assets_in: st.mods[n].packages.length, assets_out: st.mods[n].packages.length, direct: true } }] });
} else if (a === 'mods' && b === 'list') {
  out({ mods_folder_exists: true, mods: Object.entries(st.mods).map(([k, v]) => ({ display_name: k, enabled: true, obfuscated: process.env.FAKE_LIST_PLAIN ? false : !!v.obf })) });
} else fail('unknown fake command ' + args.join(' '));
save();
