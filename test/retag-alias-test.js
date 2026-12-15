// No Shake montages apply Skin Swap's sound tags with the same rule as the engine's retag_asset, including the 00x = 5xx rule
// (sounds of skin 002 sit in the animations under 502 - Lady Loki's melee voice).
const assert = require('assert');
const { retagBytes } = require('../app/features/noshake/montage');
const rec = (cls, tag, pos) => ({ cls, tag, pos });
const run = (sounds, sfx, tgt = 1) => { const buf = Buffer.alloc(64); sounds.forEach(s => buf.writeUInt16LE(s.tag, s.pos)); const r = retagBytes(buf, sounds, sfx, tgt); return { r, tags: sounds.map(s => buf.readUInt16LE(s.pos)) }; };
let n = 0; const t = (name, f) => { f(); n++; console.log('  ok  ' + name); };

t('a skin that has its own tag is promoted as before', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 1, 2), rec('AN_AkEvent', 301, 4), rec('AN_AkEvent', 301, 6)], 301);
  assert.deepStrictEqual(x.tags, [999, 999, 1, 1]); assert.deepStrictEqual(x.r, { parked: 2, promoted: 2 });
});
t('002: no tag 2 in the animation, so the 502 entries are used', () => {
  const x = run([rec('AN_AkEventBreath', 1, 0), rec('AN_AkEventBreath', 502, 2), rec('AN_AkEvent', 1, 4), rec('AN_AkEvent', 1, 6), rec('AN_AkEvent', 502, 8), rec('AN_AkEvent', 502, 10)], 2);
  assert.deepStrictEqual(x.tags, [999, 1, 999, 999, 1, 1]); assert.deepStrictEqual(x.r, { parked: 3, promoted: 3 });
});
t('a real tag 2 beats the 502 entries', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 2, 2), rec('AN_AkEvent', 502, 4)], 2);
  assert.deepStrictEqual(x.tags, [999, 1, 502]);
});
t('the default having more entries than the 502 skin leaves the class alone', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 1, 2), rec('AN_AkEvent', 502, 4)], 2);
  assert.deepStrictEqual(x.tags, [1, 1, 502]); assert.deepStrictEqual(x.r, { parked: 0, promoted: 0 });
});
t('skins from 100 up never use the +500 rule', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 601, 2)], 101);
  assert.deepStrictEqual(x.tags, [1, 601]);
});
console.log('retag alias test passed: ' + n);
