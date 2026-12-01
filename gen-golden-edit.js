// writes crates/rms-core/tests/edit/golden.txt from app/features/noshake/{montage,edit}.js (the Rust ports must give the same answers)
const fs = require('fs'), path = require('path'); const M = require('./app/features/noshake/montage'), E = require('./app/features/noshake/edit');
const dir = path.join(__dirname, 'crates/rms-core/tests/edit'), rd = f => fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r/g, '');
const paths = rd('paths.txt').split('\n').filter(Boolean), heroes = rd('../plan/heroes.txt').split('\n').filter(Boolean);
const edge = ['Marvel/Content/Marvel/Characters/1043/1043001/Animations/Ability/104321_Ejection_Fwd.uasset', 'Marvel/Content/Marvel/Characters/1043/1043001/Animations/104321_Ejection_Fwd_MT.uasset', 'Marvel/Content/Marvel/Characters/1043/1043001/Animations/104321_Ejection_Fwd_X.uasset',
  'Marvel/Content/Marvel/Characters/1034/1034001/Animations/A/WP_103419_Combo_1.uasset', 'Marvel/Content/Marvel/Characters/1034/1034001/Animations/A/B/WP_103419_Combo_1.uasset', 'Marvel/Content/Marvel/Characters/1034/1034001/Animations/ABCD_103419_Combo_1.uasset',
  'Marvel/Content/Marvel/Characters/1034/1034001/Animations/103419_Combo_12.uasset', 'Marvel/Content/Marvel/Characters/1034/1034001/Animations/1034190_Throwing.uasset', 'Marvel/Content/Marvel/Characters/1034/1034001/Animations/123456789_Throwing.uasset',
  'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_BuildShield.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_Fight_Out2.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_Bulletproof_End_x9.uasset',
  'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_Start_Jump.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Attack_MT.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Attack_MT_2.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Attack_Montage12.uasset',
  'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Attack_mt_1.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Attack_Montage_12.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Mt.uasset',
  'Marvel/Plugins/MarvelGAS/Content/AbilitySystem/1053/105331/105331_Attack_MT.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Emote_MT.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/Pose_105331_MT.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Dance2_MT.uasset', 'Marvel/Content/Marvel/AbilitySystem/1053/105331/105331_Sprays_MT.uasset',
  'Marvel/Content/Marvel/Characters/1053/1053001/Animations/MVP/105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053002/Animations/105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/105331_Attack_MT.UASSET',
  'Marvel/Content/Marvel/Characters/1053/1053001/Animations/Ab_105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/Abcd_105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/_105331_Attack_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/Foo_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/1053_Foo_MT.uasset', 'Marvel/Content/Marvel/Characters/1053/1053001/Animations/X_1053_Foo_MT_01.uasset',
  'Marvel\\Content\\Marvel\\Characters\\1053\\1053001\\Animations\\105331_Attack_MT.uasset'];
const all = [...new Set([...paths, ...edge])];
const out = [];
for (const p of all) out.push(['M', p, M.isCameraAnim(p) ? 1 : 0].join('\t'));
for (const h of heroes) for (const m of M.discoverEntries(all, h)) out.push(['E', m.hero, m.ability, m.gas ? 1 : 0, m.path, m.name].join('\t'));
const J = v => v === undefined || v === null ? '-' : String(v);
const sampleValues = { 'Obj|Prop': '1.5', 'Obj2|Prop2': ' 2 ', 'bad': '3', 'X|': '4', '|Y': '5', 'Z|W': '' };
const sampleFlags = { EnableCameraLag: true, EnableFOVInterp: false, Bogus: true };
for (const f of ['overrides-a.txt', 'overrides-b.txt', 'overrides-c.txt']) {
  for (const it of E.parseModOverrides(rd(f))) {
    out.push(['I', it.path, it.name, it.cls, it.kind, J(it.sub), it.more, it.layout, it.changes.length, E.modHero(it.path)].join('\t'));
    for (const c of it.changes) out.push(['C', c.obj, c.prop, c.game, c.here].join('\t'));
    const d = E.describe(it); out.push(['D', d.state, d.options.join(','), d.flags ? Object.entries(d.flags).map(([k, v]) => k + '=' + v).join(',') : '-'].join('\t'));
    for (const variant of [{}, { tweak: true, inMod: false }]) { const item = { ...it, ...variant };
      for (const edit of [{ action: 'game' }, { action: 'removed' }, { action: 'add' }, { action: 'flags', flags: sampleFlags }, { action: 'flags', flags: { Bogus: true } }, { action: 'values', values: sampleValues }, { action: 'nope' }])
        for (const o of E.opsFor(item, edit, 'STG')) out.push(['O', variant.tweak ? 1 : 0, edit.action, o.args.join(' '), o.what, o.revert ? 1 : 0, (o.sets || []).join(',')].join('\t')); }
  }
}
for (const t of ['  ok   step one\n    all fine\n  warn  step two  \n    be careful\n      fail   deep\nxx ok no\n  okay nope\n  FAIL   upper\n  ok\n  ok   x\n']) { const r = E.parseCheck({ code: 0, out: t }); for (const s of r.steps) out.push(['K', s.status, s.name, s.desc].join('\t')); }
out.push('Z ' + E.modHero('Marvel/Content/Marvel/AbilitySystem/Activity/12/1043/x') + ' ' + E.modHero('Marvel/Content/Marvel/Characters/GameMode/7/1044/x') + ' ' + E.modHero('Marvel/Content/Marvel/Characters/ab/1044/x'));
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n'); fs.writeFileSync(path.join(dir, 'edge-paths.txt'), edge.join('\n') + '\n'); console.log(out.length, 'lines');
