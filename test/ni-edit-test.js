// No Impact edit: reading the mod, switching effects off/on in a working copy, no `mods check`, the old mod replaced
const assert = require('assert'), fs = require('fs'), os = require('os'), path = require('path');
const E = require('../app/features/noimpact/edit');
const calls = []; const gone = new Set(); const mods = new Set(['zNoImpact_9999999_P']); const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'nied-'));
const ovr = '  Marvel/Content/Marvel/Characters/1014/1014001/101431/NS_101431_Hit_01.uasset (NiagaraSystem)\n      E_0 QualityLevelMask: game 63, here 0\n  Marvel/Content/Marvel/Characters/1014/1014001/101431/NS_101431_Hit_02.uasset (NiagaraSystem)\n      E_0 QualityLevelMask: game 63, here 0\n';
const cli = { async run(a) {
  calls.push(a.join(' '));
  if (a[0] === 'mods' && a[1] === 'list') return { docs: [{ mods: [...mods].map(n => ({ display_name: n + '.pak', obfuscated: true })) }], out: '' };
  if (a[0] === 'mods' && a[1] === 'overrides') return { out: ovr.split('  Marvel').filter(Boolean).map(b => '  Marvel' + b).filter(b => ![...gone].some(g => b.includes(g))).join(''), docs: [] };
  if (a[0] === 'asset' && a[1] === 'revert') { gone.add(a[2].split('/').pop()); return {}; }
  if (a[0] === 'mods' && a[1] === 'copy') { if (a[3] === '--to' && /\.\.|[\\/]/.test(a[4])) return {}; mods.add(a[4]); return {}; }
  if (a[0] === 'mods' && a[1] === 'delete') { if (a.includes('--dry-run')) return { docs: [{ results: [{ ok: mods.has(a[2]) }] }] }; mods.delete(a[2]); return { docs: [] }; }
  if (a[0] === 'mods' && a[1] === 'rename') { mods.delete(a[2]); mods.add(a[4]); return {}; }
  if (a[0] === 'asset' && a[1] === 'sweep') { gone.delete(a[4].split('/').pop()); } if (a[0] === 'asset' && a[1] === 'sweep') return { docs: [{ matched: 1, changed: [{ entry: 'x' }], failed: [] }] };
  return { docs: [], out: '' };
} };
const _run = cli.run; cli.run = async (a, o) => { const r = await _run(a, o); return { docs: [], out: '', ...r }; };
(async () => {
  const items = await E.loadMod(cli, 'zNoImpact_9999999_P', dir); assert.strictEqual(items.length, 2); assert.ok(items.every(i => i.on && i.hero === '1014' && i.ability === '101431'));
  const logs = []; const emit = e => logs.push(e.line);
  const r = await E.applyEdits({ cli, dir, mod: 'zNoImpact_9999999_P', off: [items[0].path], on: [], emit });
  assert.ok(r.ok && r.switchedOff === 1, JSON.stringify(r)); assert.ok(!calls.some(c => /mods check/.test(c)), 'no check');
  assert.ok(calls.some(c => /^asset revert .*NS_101431_Hit_01\.uasset --from/.test(c)));
  assert.ok(mods.has('zNoImpact_9999999_P') && mods.size === 1, [...mods].join());
  const again = await E.loadMod(cli, 'zNoImpact_9999999_P', dir); assert.strictEqual(again.filter(i => i.gone && !i.on).length, 1);   // remembered as off
  const r2 = await E.applyEdits({ cli, dir, mod: 'zNoImpact_9999999_P', off: [], on: [items[0].path], emit });
  assert.ok(r2.ok && r2.switchedOn === 1 && calls.some(c => /^asset sweep game --filter .*NS_101431_Hit_01\.uasset --class NiagaraSystem --set QualityLevelMask=0 --into/.test(c)));
  assert.strictEqual((await E.loadMod(cli, 'zNoImpact_9999999_P', dir)).filter(i => i.gone).length, 0);
  assert.ok(!calls.some(c => /^mods (copy|rename)/.test(c) || /^mods delete (?!.*--dry-run)/.test(c)), 'direct edit: no copy, no swap, no delete\n' + calls.filter(c => /^mods/.test(c)).join('\n'));
  assert.ok(logs.some(l => /^Finished in \d/.test(l)), logs.join('\n'));
  const before = calls.length; const rs = await E.applyEdits({ staged: true, cli, dir, mod: 'zNoImpact_9999999_P', off: [items[1].path], on: [], emit });
  assert.ok(rs.ok && calls.slice(before).some(c => /^mods copy zNoImpact_9999999_P --to/.test(c)), 'the old staged way is still there when asked for');
  console.log('ni edit ok');
})().catch(e => { console.error(e); process.exit(1); });
