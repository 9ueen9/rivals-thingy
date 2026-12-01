// writes crates/rms-core/tests/golden.txt from the JavaScript implementation (the Rust port must give the same answers)
const fs = require('fs'), path = require('path'); const ME = require('./app/lib/montage-edit');
const dir = path.join(__dirname, 'crates/rms-core/tests/fixtures');
const fnv = b => { let h = 0xcbf29ce484222325n; for (const x of b) { h ^= BigInt(x); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16); };
const out = [];
// montages in the sample set are already zeroed, so make copies carrying real curves: shake / hold / move shapes written into the key slots
{ const base = '105521_RapidStrikes_01_MT', ua = fs.readFileSync(path.join(dir, base + '.uasset')), ue = fs.readFileSync(path.join(dir, base + '.uexp')), z = ME.zeroCameraCurves(ua, ue, {});
  const pats = { shake: (k, n) => [0.25 * k, [60, -50, -3, 20, -8, 1, 0, 0, 0][k % 9]], hold: (k, n) => [10 * k / (n - 1 || 1), k === 0 ? 0 : -400], move: (k, n) => [1.5 * k / (n - 1 || 1), 70 * k / (n - 1 || 1)] };
  for (const [name, f] of Object.entries(pats)) {
    const b = Buffer.from(ue); let at = 0;
    for (const c of z.curves) { const n = c.keys; for (let k = 0; k < n; k++) { const o = z.offsets[at + k * 6]; const [t, v] = f(k, n); b.writeFloatLE(t, o); b.writeFloatLE(v, o + 4); for (let j = 2; j < 6; j++) b.writeFloatLE(0.5, o + 4 * j); } at += n * 6 + 1; }
    fs.writeFileSync(path.join(dir, `syn_${name}.uasset`), ua); fs.writeFileSync(path.join(dir, `syn_${name}.uexp`), b);
  } }
for (const f of fs.readdirSync(dir).filter(x => x.endsWith('.uasset')).sort()) {
  const ua = fs.readFileSync(path.join(dir, f)), ue = fs.readFileSync(path.join(dir, f.replace('.uasset', '.uexp')));
  out.push('FILE ' + f);
  const h = ME.parse(ua); out.push(`PARSE ${h.names.length} ${h.exports.length} ${h.imports.length} ${h.hdrsize}`);
  for (const keep of [false, true]) {
    const z = ME.zeroCameraCurves(ua, ue, { keepMoves: keep });
    out.push(`ZERO ${keep} changed=${z.changed} curves=${z.curves.map(c => c.name + ':' + c.keys).join(',')} skipped=${z.skipped.join(',')} kept=${z.kept.join(',')} offsets=${z.offsets.length} hash=${fnv(z.buf)}`);
    for (const i of z.info) out.push(`INFO ${keep} ${i.name} ${i.keys} ${i.peak} ${i.span} ${i.shape}`);
  }
  const r = ME.renameCameraCurves(ua); out.push(`RENAME ${r.renamed.join(',')} hash=${fnv(r.buf)}`);
  const ins = ME.inspectCameraCurves(ua, ue); out.push(`INSPECT ${ins.kind} ${ins.curves.map(c => [c.label, c.keys, c.peak, c.span, c.shape].join(':')).join(';')} names=${ins.names.join(';')}`);
}
fs.writeFileSync(path.join(__dirname, 'crates/rms-core/tests/golden.txt'), out.join('\n') + '\n'); console.log(out.length, 'lines');
