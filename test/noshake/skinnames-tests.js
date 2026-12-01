const assert = require('assert'); const SK = require('../../app/features/noshake/skinnames');
let ok = 0; const t = (n, f) => { try { f(); ok++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n  ' + e.stack); process.exitCode = 1; } };
t('reads the markdown table and the bundled tab list', () => {
  const md = SK.parseSkinNames('| 1045 | Namor | 1045501 | RETRO X-UNIFORM |\n| 1045502 | Sea Lord |');
  assert.strictEqual(md.get('1045501'), 'Retro X-Uniform'); assert.strictEqual(md.get('1045502'), 'Sea Lord');
  const tab = SK.parseSkinNames('1011\tHulk\t1011100\tMighty G-Bomb\n1011300\tMaestro\n1011800\tINFINITY HULK');
  assert.strictEqual(tab.get('1011100'), 'Mighty G-Bomb'); assert.strictEqual(tab.get('1011300'), 'Maestro'); assert.strictEqual(tab.get('1011800'), 'Infinity Hulk');
});
t('label: the skin name, Default for 001, and the number when the name is unknown', () => {
  const m = new Map([['1045501', 'Retro X-Uniform']]);
  assert.strictEqual(SK.skinLabel(m, '1045', '501'), 'Retro X-Uniform'); assert.strictEqual(SK.skinLabel(m, '1045', '001'), 'Default'); assert.strictEqual(SK.skinLabel(m, '1045', '777'), 'skin 777'); assert.strictEqual(SK.skinLabel(null, '1045', '501'), 'skin 501');
});
console.log(ok + ' passed');
