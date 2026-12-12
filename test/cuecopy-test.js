// Weapon cue copy: the package writer may shorten names (header size stays, zero padded) and every table must still resolve; cue pairing.
const fs = require('fs'), path = require('path'), os = require('os'), assert = require('assert');
const C = require('../app/lib/cuecopy.js');
const dir = path.join(__dirname, '..', 'crates', 'rms-core', 'tests', 'fixtures');
const tables = (b, h) => { const ex = [], im = []; for (let i = 0; i < h.expcnt; i++) { const o = h.expoff + i * 96; ex.push([b.readInt32LE(o + 16), Number(b.readBigInt64LE(o + 28)), Number(b.readBigInt64LE(o + 36))]); } for (let i = 0; i < h.impcnt; i++) { const o = h.impoff + i * 32; im.push([b.readInt32LE(o), b.readInt32LE(o + 8), b.readInt32LE(o + 20)]); } return { ex, im }; };
let n = 0;
for (const f of fs.readdirSync(dir).filter(x => /\.uasset$/.test(x))) {
  const b = fs.readFileSync(path.join(dir, f)), h = C.parse(b), stem = h.pkgname.split('/').pop();
  const map = x => x.split(stem).join('Zx_MT');
  const nb = C.rewriteAsset(b, map, map), h2 = C.parse(nb);
  assert.strictEqual(nb.length, b.length, f + ': header size kept');
  assert.strictEqual(h2.pkgname, map(h.pkgname));
  const t0 = tables(b, h), t1 = tables(nb, h2);
  assert.deepStrictEqual(t0.ex.map(e => [e[1], e[2]]), t1.ex.map(e => [e[1], e[2]]), f + ': export sizes/offsets');
  assert(t0.ex.every((e, i) => map(h.names[e[0]]) === h2.names[t1.ex[i][0]]), f + ': export names');
  assert(t0.im.every((e, i) => [0, 1, 2].every(k => map(h.names[e[k]]) === h2.names[t1.im[i][k]])), f + ': import names');
  assert.strictEqual(C.rewriteAsset(b, x => x, x => x), null);
  assert.throws(() => C.rewriteAsset(b, x => x.split(stem).join(stem + '_much_longer_than_the_room_there_is'), x => x), /does not fit|moved/);
  n++;
}
assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_101401_102_BP'), '101401'); assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_1045101_BP'), 'hero'); assert.strictEqual(C.keyOfCue('Cue_Other'), null);
// pairing + no crash when the files cannot be rewritten
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cue-')), mk = (skin, stem) => { const d = path.join(tmp, 'Marvel/Content/Marvel/Characters/1045', '1045' + skin, 'Cues/WeaponCue'); fs.mkdirSync(d, { recursive: true }); fs.copyFileSync(path.join(dir, '104321_Ejection_Fwd_MT.uasset'), path.join(d, stem + '.uasset')); fs.writeFileSync(path.join(d, stem + '.uexp'), 'x'); };
mk('001', 'Cue_Weapon_Loop_104501_BP'); mk('300', 'Cue_Weapon_Loop_104501_300_BP');
const logs = []; const r = C.swapWeaponCues({ vanilla: tmp, out: path.join(tmp, 'out'), char: '1045', S: '300', D: '001', log: l => logs.push(l) });
assert.strictEqual(r.n, 0); assert.strictEqual(C.listCues(tmp, '1045', '300').length, 1);
const none = []; C.swapWeaponCues({ vanilla: tmp, out: path.join(tmp, 'out'), char: '1045', S: '300', D: '777', log: l => none.push(l) }); assert(/none of its own/.test(none[0]));
console.log('cuecopy test passed: ' + n + ' packages');
