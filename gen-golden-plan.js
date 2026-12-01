// writes crates/rms-core/tests/plan/golden.txt from app/features/noshake/plan.js (the Rust port must give the same answers)
const fs = require('fs'), path = require('path'); const P = require('./app/features/noshake/plan');
const dir = path.join(__dirname, 'crates/rms-core/tests/plan');
const lines = fs.readFileSync(path.join(dir, 'camera.txt'), 'utf8').split(/\r?\n/).filter(Boolean);
const heroes = fs.readFileSync(path.join(dir, 'heroes.txt'), 'utf8').split(/\r?\n/).filter(Boolean);
const montages = fs.readFileSync(path.join(dir, 'montages.tsv'), 'utf8').split(/\n/).filter(Boolean).map(l => { const [hero, ability, gas, p, name] = l.split('\t'); return { hero, ability, gas: gas === '1', path: p, name }; });
const out = [];
const J = v => v === undefined || v === null ? '-' : String(v);
// per-path helpers
for (const e of lines) { const l = P.locate(e), v = P.locateVfx(e), c = P.locateChar(e);
  out.push(['P', e, P.keyOf(e), P.baseName(e), J(P.assetKind(e)), J(P.assetSub(e)), P.isSharedCamera(e) ? 1 : 0, l ? [l.hero, l.dirId, l.dir, l.gas ? 1 : 0].join('|') : '-', v ? [v.hero, v.dirId, v.dir].join('|') : '-', c ? [c.hero, c.dirId, c.dir].join('|') : '-', P.miscLabel(P.baseName(e))].join('\t')); }
const plan = P.buildPlan({ abilityEntries: lines, animEntries: lines, heroes, montages, sharedEntries: lines });
out.push('TOTAL ' + plan.total);
for (const h of plan.heroes) { out.push('H ' + h.hero);
  for (const a of h.abilities) { out.push(['A', a.key, a.hero, a.dirId, a.gas ? 1 : 0, a.dir, a.label, a.named ? 1 : 0, a.slot ? a.slot.slot + ',' + a.slot.variant : '-', a.type, a.misc ? 1 : 0, a.montageOnly ? 1 : 0, a.counts.shake + ',' + a.counts.interp + ',' + a.counts.montage].join('\t'));
    for (const s of a.assets) out.push(['S', s.key, s.path, s.name, s.kind, J(s.sub), J(s.dir), J(s.hero)].join('\t')); } }
const plan2 = plan; const sw = P.planSweeps(plan2, {}); out.push('SWEEPS ' + sw.length);
for (const s of sw) out.push(['W', s.ability, s.hero, s.kind, s.filter, s.cls, s.sets.join(','), s.expect.join(',')].join('\t'));
const off = new Set(plan.heroes[2].abilities.slice(0, 2).map(a => a.key)), heroOff = new Set([plan.heroes[1].hero]);
for (const opt of [{ off, heroOff }, { interp: false, interpZero: new Set([plan.heroes[0].abilities[0].key]) }, { interp: false, interpHeroZero: new Set([plan.heroes[3].hero]), heroOff }]) {
  const s2 = P.planSweeps(plan, opt); out.push('SWEEPS2 ' + s2.length + ' ' + s2.map(s => s.ability + ':' + s.kind + ':' + s.expect.length).join(','));
  out.push('MONT ' + P.planMontages(plan, opt).map(x => x.key).join(',')); }
for (const [l, k] of [['Amplitude = 3.5 -> 0', 'shake'], ['Roll.Amplitude[2] = 2 → 0.0', 'shake'], ['AnimScale: 1 => 0', 'shake'], ['EnableCameraLag = true -> false', 'interp'], ['EnableCameraLag = true -> true', 'interp'], ['ShakePitch = 4 -> 0', 'shake'], ['nonsense', 'shake'], ['Foo = 1 -> 0', 'interp']]) { const c = P.checkChange(l, k); out.push(['C', l, k, c.ok ? 1 : 0, c.parsed ? 1 : 0, J(c.prop), J(c.to)].join('\t')); }
for (const l of ['  X Path.Amplitude: game 3, here 0', 'A SubObj.Roll[1].AnimScale: game 1.5, here 0.00', 'Y EnableFOVInterp: game true, here false', 'Y Weird: game 1, here 0', 'junk']) { const c = P.checkValueLine(l); out.push(['V', l, c ? [c.prop, c.to, c.ok ? 1 : 0].join('|') : '-'].join('\t')); }
for (const [n, id] of [['105951_Trap_MT', '105951'], ['CameraShake_Hit_Heavy', ''], ['Curve_Foo_BarBaz_01', '1'], ['105951_Start_Loop_MT', '105951']]) out.push(['D', n, id, P.descriptor(n, id)].join('\t'));
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n'); console.log(out.length, 'lines');
