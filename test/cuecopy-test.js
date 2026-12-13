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
assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_101401_102_BP', '1014'), 'Cue_Weapon_Loop_101401_BP'); assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_101401_BP', '1014'), 'Cue_Weapon_Loop_101401_BP');
assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_1045101_BP', '1045'), C.keyOfCue('Cue_Weapon_Loop_1045800_BP', '1045')); assert.strictEqual(C.keyOfCue('Cue_Weapon_Loop_1045101_800_BP', '1045'), 'Cue_Weapon_Loop_HS_BP');
assert.strictEqual(C.keyOfCue('Cue_Weapon_Fire_103301_300_BP', '1033'), 'Cue_Weapon_Fire_103301_BP'); assert.notStrictEqual(C.keyOfCue('Cue_Weapon_Fire_103301_BP', '1033'), C.keyOfCue('Cue_Weapon_Loop_103301_BP', '1033'));
// pairing + no crash when the files cannot be rewritten
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cue-')), mk = (skin, stem) => { const d = path.join(tmp, 'Marvel/Content/Marvel/Characters/1045', '1045' + skin, 'Cues/WeaponCue'); fs.mkdirSync(d, { recursive: true }); fs.copyFileSync(path.join(dir, '104321_Ejection_Fwd_MT.uasset'), path.join(d, stem + '.uasset')); fs.writeFileSync(path.join(d, stem + '.uexp'), 'x'); };
mk('001', 'Cue_Weapon_Loop_104501_BP'); mk('300', 'Cue_Weapon_Loop_104501_300_BP');
const logs = []; const r = C.swapWeaponCues({ vanilla: tmp, out: path.join(tmp, 'out'), char: '1045', S: '300', D: '001', log: l => logs.push(l) });
assert.strictEqual(r.n, 0); assert.strictEqual(C.listCues(tmp, '1045', '300').length, 1);
const none = []; C.swapWeaponCues({ vanilla: tmp, out: path.join(tmp, 'out'), char: '1045', S: '300', D: '777', log: l => none.push(l) }); assert(/none of its own/.test(none[0]));

// ---- synthetic cue packages (made from a montage fixture): parents, cycles, same-name parents ----
{
  const base = '105553_DevilThrow_Loop_MT', bb = fs.readFileSync(path.join(dir, base + '.uasset')), hb = C.parse(bb);
  const own0 = hb.names[44], expName0 = hb.names[39], par0 = hb.names[47], parObj0 = hb.names[50], tag0 = hb.names[8];
  const G = '/Game/Marvel/Characters/';
  const pk = (char, skin, stem) => `${G}${char}/${char}${skin}/Cues/WeaponCue/${stem}`;
  const mk = (root, char, skin, stem, parent /* {pkg, stem} | null */, tag) => {
    const m = new Map([[own0, pk(char, skin, stem)], [expName0, stem]]);
    hb.names.slice(2, 8).forEach((x, i) => m.set(x, 'W' + i));
    if (parent) { m.set(par0, parent.pkg); m.set(parObj0, parent.stem); }
    if (tag) m.set(tag0, tag);
    const nb = C.rewriteAsset(bb, x => m.has(x) ? m.get(x) : x, x => m.has(x) ? m.get(x) : x);
    const d = path.join(root, 'Marvel/Content/Marvel/Characters', char, char + skin, 'Cues/WeaponCue'); fs.mkdirSync(d, { recursive: true });
    fs.writeFileSync(path.join(d, stem + '.uasset'), nb); fs.copyFileSync(path.join(dir, base + '.uexp'), path.join(d, stem + '.uexp'));
  };
  // the parent of a cue file = the other cue package path in its name table (null when it has none)
  const parentOf = f => { const h = C.parse(fs.readFileSync(f)); return h.names.filter(x => /\/Cues\//.test(x) && x !== h.pkgname)[0] || null; };
  const fileOf = (root, pkg) => { const m = /Characters\/(\d+)\/(\d+)\/Cues\/(\w+)\/(.+)$/.exec(pkg); return path.join(root, 'Marvel/Content/Marvel/Characters', m[1], m[2], 'Cues', m[3], m[4] + '.uasset'); };
  const chain = (roots, pkg) => {                                           // walk the parents (out first, then the game's files) - fails on a loop
    const seen = []; while (pkg) {
      assert(!seen.includes(pkg), 'cue loop: ' + seen.concat(pkg).join(' -> ')); seen.push(pkg);
      const f = roots.map(r => fileOf(r, pkg)).find(x => fs.existsSync(x)); assert(f, 'missing cue ' + pkg);
      pkg = parentOf(f);
    } return seen;
  };
  // 1. Black Widow like: the new skin's 2nd cue builds on another skin's cue, which builds on the default's
  {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cue1-')), out = path.join(root, 'out'), c = '1033';
    mk(root, c, '001', 'Cue_Weapon_Loop_103311_BP', null, 'GameplayCue.Weapon.Loop.103311'); mk(root, c, '001', 'Cue_Weapon_Loop_103312_BP', null, 'GameplayCue.Weapon.Loop.103312');
    mk(root, c, '003', 'Cue_Weapon_Loop_103311_003_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103311_BP'), stem: 'Cue_Weapon_Loop_103311_BP_C' });
    mk(root, c, '003', 'Cue_Weapon_Loop_103312_003_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103312_BP'), stem: 'Cue_Weapon_Loop_103312_BP_C' });
    mk(root, c, '004', 'Cue_Weapon_Loop_103311_004_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103311_BP'), stem: 'Cue_Weapon_Loop_103311_BP_C' });
    mk(root, c, '004', 'Cue_Weapon_Loop_103312_004_BP', { pkg: pk(c, '003', 'Cue_Weapon_Loop_103312_003_BP'), stem: 'Cue_Weapon_Loop_103312_003_BP_C' });
    // the game as it is has no loop; after the swap, with the new files on top, there is still none
    const logs = []; const r = C.swapWeaponCues({ vanilla: root, out, char: c, S: '004', D: '001', log: l => logs.push(l) });
    assert.strictEqual(r.n, 2, logs.join('\n'));
    for (const stem of ['Cue_Weapon_Loop_103311_BP', 'Cue_Weapon_Loop_103312_BP', 'Cue_Weapon_Loop_103311_003_BP', 'Cue_Weapon_Loop_103312_003_BP', 'Cue_Weapon_Loop_103312_004_BP', 'Cue_Weapon_Loop_103311_004_BP']) {
      const skin = /_(\d{3})_BP$/.test(stem) ? RegExp.$1 : '001'; chain([out, root], pk(c, skin, stem));
    }
    assert(fs.existsSync(fileOf(out, pk(c, '001', 'Cue_Weapon_Loop_103312_BQ'))), 'the original default cue is kept even when only another skin\'s cue builds on it');
    assert(chain([out, root], pk(c, '001', 'Cue_Weapon_Loop_103312_BP')).length === 3, 'default(new) -> 003 cue -> original');
    assert(logs.some(l => /\d+ cue\(s\) of other skins now build on the original/.test(l)), logs.join('\n'));
  }
  // 2. Punisher like: the new skin's cue and another skin's cue have the SAME short name as the default's cue they build on
  {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cue2-')), out = path.join(root, 'out'), c = '1014', st = 'Cue_Weapon_Loop_101401_BP', dp = pk(c, '001', st);
    mk(root, c, '001', st, null, 'GameplayCue.Weapon.Loop.101401');
    mk(root, c, '300', st, { pkg: dp, stem: st }); mk(root, c, '301', st, { pkg: dp, stem: st });
    const logs = []; const r = C.swapWeaponCues({ vanilla: root, out, char: c, S: '300', D: '001', log: l => logs.push(l) });
    assert.strictEqual(r.n, 1, logs.join('\n')); assert(!logs.some(x => /not supported|could not/.test(x)), logs.join('\n'));
    const moved = dp.replace('/WeaponCue/', '/WeaponCve/'); assert.strictEqual(moved.length, dp.length);
    assert(fs.existsSync(fileOf(out, moved)), 'the original default cue is kept under the same name in the sibling folder');
    assert.strictEqual(C.parse(fs.readFileSync(fileOf(out, moved))).pkgname, moved);
    const nd = C.parse(fs.readFileSync(fileOf(out, dp)));
    assert.strictEqual(nd.pkgname, dp); assert(nd.names.includes(moved) && nd.names.includes(dp), 'new default cue builds on the kept original');
    assert.strictEqual(parentOf(fileOf(out, dp)), moved);
    assert.strictEqual(parentOf(fileOf(out, pk(c, '301', st))), moved, 'the other skin\'s cue follows the original');
    assert.deepStrictEqual(chain([out, root], dp), [dp, moved]); assert.deepStrictEqual(chain([out, root], pk(c, '301', st)), [pk(c, '301', st), moved]);
    assert.deepStrictEqual(chain([root], pk(c, '300', st)), [pk(c, '300', st), dp], 'the new skin\'s own cue file is not touched');
    // the rewritten tables still resolve and the export layout is exactly the source's (same header size, offsets, sizes)
    for (const [o, v] of [[fileOf(out, dp), fileOf(root, pk(c, '300', st))], [fileOf(out, moved), fileOf(root, dp)], [fileOf(out, pk(c, '301', st)), fileOf(root, pk(c, '301', st))]]) {
      const ob = fs.readFileSync(o), vb = fs.readFileSync(v), oh = C.parse(ob), vh = C.parse(vb), ot = tables(ob, oh), vt = tables(vb, vh);
      assert.strictEqual(ob.length, vb.length); assert.deepStrictEqual(ot.ex.map(e => [e[1], e[2]]), vt.ex.map(e => [e[1], e[2]]));
      assert(ot.ex.every(e => oh.names[e[0]] !== undefined) && ot.im.every(e => [0, 1, 2].every(k => oh.names[e[k]] !== undefined)), 'every table entry names something');
      assert(fs.readFileSync(o.slice(0, -7) + '.uexp').equals(fs.readFileSync(v.slice(0, -7) + '.uexp')), 'export data copied byte for byte');
    }
  }
  // 3. nothing builds on the default's cue and the new skin's cue stands alone: plain copy, no extra files
  {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cue3-')), out = path.join(root, 'out'), c = '1045';
    mk(root, c, '001', 'Cue_Weapon_Loop_104501_BP', null, 'GameplayCue.Weapon.Loop.104501'); mk(root, c, '800', 'Cue_Weapon_Loop_104501_800_BP', null);
    const logs = []; const r = C.swapWeaponCues({ vanilla: root, out, char: c, S: '800', D: '001', log: l => logs.push(l) });
    assert.strictEqual(r.n, 1); assert(!fs.existsSync(fileOf(out, pk(c, '001', 'Cue_Weapon_Loop_104501_BQ'))));
    assert.strictEqual(C.parse(fs.readFileSync(fileOf(out, pk(c, '001', 'Cue_Weapon_Loop_104501_BP')))).pkgname, pk(c, '001', 'Cue_Weapon_Loop_104501_BP'));
  }
}

console.log('cuecopy test passed: ' + n + ' packages');
