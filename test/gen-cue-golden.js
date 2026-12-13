'use strict';
// Writes crates/rms-core/tests/cues/<scenario>/{vanilla/..., golden.txt}: synthetic weapon-cue packages (made from a montage fixture) and what the JS cuecopy makes of them.
// The Rust port (cuecopy.rs) must write the same files and the same log lines (tests/cue_golden.rs). Run: node test/gen-cue-golden.js
const fs = require('fs'), path = require('path');
const C = require('../app/lib/cuecopy.js');
const fix = path.join(__dirname, '..', 'crates', 'rms-core', 'tests', 'fixtures'), dest = path.join(__dirname, '..', 'crates', 'rms-core', 'tests', 'cues');
const base = '105553_DevilThrow_Loop_MT', bb = fs.readFileSync(path.join(fix, base + '.uasset')), hb = C.parse(bb);
const own0 = hb.names[44], expName0 = hb.names[39], par0 = hb.names[47], parObj0 = hb.names[50], tag0 = hb.names[8];
const G = '/Game/Marvel/Characters/';
const pk = (char, skin, stem) => `${G}${char}/${char}${skin}/Cues/WeaponCue/${stem}`;
function mk(root, char, skin, stem, parent, tag) {
  const m = new Map([[own0, pk(char, skin, stem)], [expName0, stem]]);
  hb.names.slice(2, 8).forEach((x, i) => m.set(x, 'W' + i));
  if (parent) { m.set(par0, parent.pkg); m.set(parObj0, parent.stem); }
  if (tag) m.set(tag0, tag);
  const nb = C.rewriteAsset(bb, x => m.has(x) ? m.get(x) : x, x => m.has(x) ? m.get(x) : x);
  const d = path.join(root, 'Marvel/Content/Marvel/Characters', char, char + skin, 'Cues/WeaponCue'); fs.mkdirSync(d, { recursive: true });
  fs.writeFileSync(path.join(d, stem + '.uasset'), nb); fs.copyFileSync(path.join(fix, base + '.uexp'), path.join(d, stem + '.uexp'));
}
const fnv = b => { let h = 0xcbf29ce484222325n; for (const x of b) h = ((h ^ BigInt(x)) * 0x100000001b3n) & 0xffffffffffffffffn; return h.toString(16).padStart(16, '0'); };
const walk = (d, out = []) => { for (const e of fs.readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name < b.name ? -1 : 1)) { const p = path.join(d, e.name); e.isDirectory() ? walk(p, out) : out.push(p); } return out; };
const tree = root => walk(root).map(f => { const b = fs.readFileSync(f); return `F\t${path.relative(root, f).split(path.sep).join('/')}\t${b.length}\t${fnv(b)}`; });

const SC = {
  // Black Widow like: the new skin's 2nd cue builds on another skin's cue, which builds on the default's
  loop: { char: '1033', S: '004', D: '001', build(root) {
    const c = '1033';
    mk(root, c, '001', 'Cue_Weapon_Loop_103311_BP', null, 'GameplayCue.Weapon.Loop.103311'); mk(root, c, '001', 'Cue_Weapon_Loop_103312_BP', null, 'GameplayCue.Weapon.Loop.103312');
    mk(root, c, '003', 'Cue_Weapon_Loop_103311_003_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103311_BP'), stem: 'Cue_Weapon_Loop_103311_BP_C' });
    mk(root, c, '003', 'Cue_Weapon_Loop_103312_003_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103312_BP'), stem: 'Cue_Weapon_Loop_103312_BP_C' });
    mk(root, c, '004', 'Cue_Weapon_Loop_103311_004_BP', { pkg: pk(c, '001', 'Cue_Weapon_Loop_103311_BP'), stem: 'Cue_Weapon_Loop_103311_BP_C' });
    mk(root, c, '004', 'Cue_Weapon_Loop_103312_004_BP', { pkg: pk(c, '003', 'Cue_Weapon_Loop_103312_003_BP'), stem: 'Cue_Weapon_Loop_103312_003_BP_C' });
  } },
  // Punisher like: the new skin's cue and another skin's cue have the SAME short name as the default's cue they build on
  same: { char: '1014', S: '300', D: '001', build(root) {
    const c = '1014', st = 'Cue_Weapon_Loop_101401_BP', dp = pk(c, '001', st);
    mk(root, c, '001', st, null, 'GameplayCue.Weapon.Loop.101401'); mk(root, c, '300', st, { pkg: dp, stem: st }); mk(root, c, '301', st, { pkg: dp, stem: st });
  } },
  // Namor like: the new skin's cue builds on the default's with a different name (BQ copy), another skin's cue follows the original
  bq: { char: '1045', S: '800', D: '001', build(root) {
    const c = '1045', st = 'Cue_Weapon_Loop_104501_BP', dp = pk(c, '001', st);
    mk(root, c, '001', st, null, 'GameplayCue.Weapon.Loop.104501'); mk(root, c, '800', 'Cue_Weapon_Loop_104501_800_BP', { pkg: dp, stem: st + '_C' });
    mk(root, c, '300', 'Cue_Weapon_Loop_104501_300_BP', { pkg: dp, stem: st + '_C' });
  } },
  // nothing builds on the default's cue and the new skin's cue stands alone: a plain copy; a cue with another kind of name pairs up too
  plain: { char: '1043', S: '800', D: '001', build(root) {
    const c = '1043';
    mk(root, c, '001', 'Cue_Weapon_Loop_104301_BP', null, 'GameplayCue.Weapon.Loop.104301'); mk(root, c, '800', 'Cue_Weapon_Loop_104301_800_BP', null);
    mk(root, c, '001', 'Cue_Weapon_Fire_104302_BP', null); mk(root, c, '800', 'Cue_Weapon_Fire_104302_800_BP', null);
  } },
};
module.exports = { SC, mk, pk, tree };
if (require.main === module) {
  fs.rmSync(dest, { recursive: true, force: true });
  for (const [name, sc] of Object.entries(SC)) {
    const root = path.join(dest, name, 'vanilla'); fs.mkdirSync(root, { recursive: true }); sc.build(root);
    const out = fs.mkdtempSync(path.join(require('os').tmpdir(), 'cueg-')), logs = [];
    const r = C.swapWeaponCues({ vanilla: root, out, char: sc.char, S: sc.S, D: sc.D, log: (l, lv) => logs.push(`L\t${lv || ''}\t${l}`) });
    fs.writeFileSync(path.join(dest, name, 'golden.txt'), [`C\t${sc.char}\t${sc.S}\t${sc.D}\t${r.n}`, ...logs, ...tree(out)].join('\n') + '\n');
    console.log(name, r.n, 'cues,', tree(out).length, 'files');
  }
}
