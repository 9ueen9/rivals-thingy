// writes crates/rms-core/tests/ni/golden.txt from app/features/noimpact/{plan,edit}.js and app/lib/install.js (the Rust port must give the same answers)
const fs = require('fs'), path = require('path'); const P = require('./app/features/noimpact/plan'), NE = require('./app/features/noimpact/edit'), I = require('./app/lib/install');
const dir = path.join(__dirname, 'crates/rms-core/tests/ni'), rd = f => fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r/g, '');
const all = rd('paths.txt').split('\n').filter(Boolean), preset = rd('preset.txt').split('\n').filter(Boolean).map(P.keyOf);
const out = []; const J = v => v === undefined || v === null ? '-' : String(v);
const index = P.buildIndex(all); for (const [k, p] of index) out.push(['X', k, p, J(P.heroOf(p)), P.areaOf(p), P.baseName(p)].join('\t'));
const keys = [...index.keys()];
const sets = [
  { name: 'hit', keywords: ['Hit', 'Impact'], selected: keys.filter((_, i) => i % 7 === 0).concat(['marvel/content/marvel/characters/1099/gone_ns_x', 'marvel/content/marvel/vfx/mvp/ns_gone_mvp']), preset, baseline: keys.filter((_, i) => i % 3 === 0), na: undefined },
  { name: 'empty', keywords: [], selected: [], preset: [], baseline: [], na: undefined },
  { name: 'gat', keywords: ['Gatling', ' skill ', 'a.b(c'], selected: keys.slice(0, 30), preset: preset.slice(0, 50), baseline: [], na: ['Lobby', 'Game Mode', 'Hit', ''] },
  { name: 'none-na', keywords: ['Hit'], selected: [], preset, baseline: keys.slice(0, 5), na: [] },
];
for (const s of sets) {
  const c = P.buildCandidates({ index, keywords: s.keywords, selected: new Set(s.selected), preset: s.preset, baseline: new Set(s.baseline), nonAbility: s.na });
  out.push('CANDS ' + s.name + ' ' + c.length);
  for (const x of c) out.push(['N', s.name, x.key, x.path, x.name, J(x.hero), x.area, x.cb ? 1 : 0, x.group, x.cat, x.preset ? 1 : 0, x.isNew ? 1 : 0, x.missing ? 1 : 0].join('\t'));
}
for (const w of ['LobbyShow_01', 'Hit_MVPEmotes', 'marvel/Content/VFX/GameMode/NS_x', 'Activity', 'x/y/z.uasset']) out.push(['W', w, P.nonAbilityCat(w, P.DEFAULT_NON_ABILITY)].join('\t'));
const sweepSets = [
  { name: 'hit', sel: P.buildCandidates({ index, keywords: ['Hit'], selected: new Set(), preset: [], baseline: new Set() }).map(c => c.path) },
  { name: 'every2', sel: [...index.values()].filter((_, i) => i % 2 === 0) },
  { name: 'hero1', sel: [...index.values()].filter(p => P.heroOf(p) === '1022') },
  { name: 'all', sel: [...index.values()] },
  { name: 'dup', sel: [...index.values()].slice(0, 40).concat([...index.values()].slice(0, 5)) },
  { name: 'empty', sel: [] },
];
for (const s of sweepSets) { const g = P.planGroups(s.sel, [...index.values()]); out.push('GROUPS ' + s.name + ' ' + g.length); for (const x of g) out.push(['G', x.kind, x.filter, x.expect.join(',')].join('\t')); }
for (const f of ['overrides-b.txt', 'overrides-c.txt']) { const t = rd(f);
  for (const r of NE.parse(t)) out.push(['R', r.path, r.name, J(r.hero), r.ability, r.area, r.cb ? 1 : 0, r.on ? 1 : 0, r.masks.join(';'), r.partial ? 1 : 0].join('\t'));
  const o = I.parseOverrides(t); out.push(['O', f, o.packages, o.matching, o.changes, o.other.length, o.other.map(x => x.pkg + '=' + x.verdict).join(';')].join('\t')); }
const extra = ['Marvel/x/NS_104301_Hit.uasset', 'Marvel/x/104302/NS_Foo.uasset', 'Marvel/x/1043021/NS_Foo.uasset', 'Marvel/ns_104303_x/NS_Foo.uasset', 'NS_abc'];
for (const p of extra) out.push(['A', p, NE.abilityOf(p)].join('\t'));
for (const n of ['Punisher_501_9999999_P', 'Punisher_501_P', 'x_1_2_P', 'x_P', 'a_12_p', '_5_P', 'Name_9999999_P_P']) out.push(['B', n, I.stagingName(n)].join('\t'));
const ov = '  Marvel/Content/a/b.uasset  (NiagaraSystem)\n    matches the game\'s CURRENT layout\n    changes 3 values:\n  Marvel/Content/a/c.umap  (World)\n    differs: x\n   changes 12 value(s)\n  Marvel/Content/a/d.uassetx  (Foo)\n    ok\n  Marvel/Content/a/e.UASSET  (Foo9)\n  ( odd\n  x(\n  y (a)\n';
const o = I.parseOverrides(ov); out.push(['O2', o.packages, o.matching, o.changes, o.other.map(x => x.pkg + '=' + x.verdict).join(';')].join('\t'));
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n'); console.log(out.length, 'lines');
