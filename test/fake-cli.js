// Stand-in for rivals-cli.exe (command shapes read from the Rivals Toolkit source). FAKE_STATE = json file, FAKE_SRC = folder holding "game" loose files.
const fs = require('fs'), path = require('path');
const args = process.argv.slice(2).filter((a, i, all) => !(['--game-root', '--usmap'].includes(all[i - 1]) || ['--game-root', '--usmap'].includes(a)));
const T0 = Date.now(), sleep = ms => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
if (+process.env.FAKE_DELAY_MS) sleep(+process.env.FAKE_DELAY_MS);          // artificial work time, outside the lock, so parallel runs overlap
if (process.env.FAKE_STATE) {                                                // calls may run side by side: one at a time touches the state file
  const lock = process.env.FAKE_STATE + '.lock';
  for (;;) { try { fs.mkdirSync(lock); break; } catch { try { if (Date.now() - fs.statSync(lock).mtimeMs > 3000) fs.rmdirSync(lock); } catch {} sleep(4); } }
  process.on('exit', () => { try { fs.rmdirSync(lock); } catch {} });
}
const STATE = process.env.FAKE_STATE, SRC = process.env.FAKE_SRC;
const st = fs.existsSync(STATE) ? JSON.parse(fs.readFileSync(STATE, 'utf8')) : { mods: {}, calls: [] };
const save = () => { (st.spans = st.spans || []).push([T0, Date.now()]); fs.writeFileSync(STATE, JSON.stringify(st)); };
st.calls.push(args.join(' '));
const json = args.includes('--json'); const out = v => console.log(JSON.stringify(v, null, 2));
const opts = n => args.flatMap((a, i) => a === n ? [args[i + 1]] : []); const opt = n => opts(n)[0] ?? null;
const fail = (msg) => { json ? out({ ok: false, error: msg }) : console.error('error: ' + msg); save(); process.exit(1); };
const walk = (d, o = []) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; };
const [a, b] = args;
if (a === 'asset' && b === 'list') {
  const f = (opt('--filter') || '').toLowerCase();
  out(walk(SRC).map(p => path.relative(SRC, p).replace(/\\/g, '/')).filter(p => p.endsWith('.uasset') && p.toLowerCase().includes(f)));
} else if (a === 'mods' && b === 'extract') {
  const utoc = args[2], dest = opt('--out'), filters = opts('--filter').map(x => x.toLowerCase());
  if (/pakchunk_bad/.test(utoc)) fail('container not found');
  const only = process.env.FAKE_CONTAINER_HAS; if (only && !utoc.includes(only)) { out({ out: dest, extracted: [], loose: [], shader_libraries: [], errors: [], unresolved: {} }); process.exit(0); }
  const got = [];
  for (const p of walk(SRC)) { const rel = path.relative(SRC, p).replace(/\\/g, '/'); if (!filters.some(f => rel.toLowerCase().includes(f.replace(/\\/g, '/')))) continue;
    fs.mkdirSync(path.dirname(path.join(dest, rel)), { recursive: true }); if (process.env.FAKE_TAG) fs.writeFileSync(path.join(dest, rel), Buffer.concat([fs.readFileSync(p), Buffer.from('#' + path.basename(utoc))])); else fs.copyFileSync(p, path.join(dest, rel)); if (rel.endsWith('.uasset')) got.push(rel); }   // FAKE_TAG: each container leaves its own mark, so 'the later container wins' is visible
  out({ out: dest, extracted: got, loose: [], shader_libraries: [], errors: [], unresolved: {} });
} else if (a === 'mods' && b === 'pack') {
  const dir = args[2], to = opt('--to'); if (process.env.FAKE_PACK_FAIL) fail('pack refused');
  st.mods[to] = { files: walk(dir).map(p => path.relative(dir, p).replace(/\\/g, '/')) }; console.log('packed ' + to);
} else if (a === 'mods' && b === 'check') {
  if (!st.mods[args[2]]) fail('no mod ' + args[2]); if (process.env.FAKE_CHECK_FAIL) { console.log('import missing: x'); fail('1 import not found'); } console.log('ok');
} else if (a === 'mods' && b === 'overrides') {
  const n = args[2]; console.log(n);
  st.mods[n].files.filter(f => f.endsWith('.uasset')).slice(0, 2).forEach(p => { console.log(`  ${p}  (Blueprint)`); console.log("    matches the game's current layout"); });
} else if (a === 'mods' && b === 'delete') {
  const n = args[2], dry = args.includes('--dry-run'), ok = !!st.mods[n]; if (ok && !dry) delete st.mods[n];
  out({ results: [ok ? { mod: n, ok: true } : { mod: n, ok: false, error: 'no mod' }] }); if (!ok) fail('not deleted');
} else if (a === 'mods' && b === 'copy') {
  const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod'); fs.mkdirSync(to, { recursive: true });
  const dst = path.join(to, n + '.json'); if (fs.existsSync(dst) && !args.includes('--overwrite')) fail(dst + ' is already there: pass --overwrite to write over it');   // like the real rivals-cli
  fs.writeFileSync(dst, JSON.stringify(st.mods[n]));
} else if (a === 'mods' && b === 'rename') {
  const n = args[2], to = opt('--to'); if (!st.mods[n]) fail('no mod'); st.mods[to] = st.mods[n]; delete st.mods[n];
} else fail('unknown fake command ' + args.join(' '));
save();
