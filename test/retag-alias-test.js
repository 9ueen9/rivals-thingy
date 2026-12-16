// No Shake montages apply Skin Swap's sound tags with the same rule as the engine's retag_asset. The alias 00x -> 5xx (002 = Lady Loki = 502) is decided by Skin Swap
// (only for a skin with a SoundTable of its own) and recorded as the effective tag, so No Shake just retags with the tag it is given.
const assert = require('assert');
const { retagBytes } = require('../app/features/noshake/montage');
const rec = (cls, tag, pos) => ({ cls, tag, pos });
const run = (sounds, sfx, tgt = 1) => { const buf = Buffer.alloc(64); sounds.forEach(s => buf.writeUInt16LE(s.tag, s.pos)); const r = retagBytes(buf, sounds, sfx, tgt); return { r, tags: sounds.map(s => buf.readUInt16LE(s.pos)) }; };
let n = 0; const t = (name, f) => { f(); n++; console.log('  ok  ' + name); };

t('a skin that has its own tag is promoted as before', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 1, 2), rec('AN_AkEvent', 301, 4), rec('AN_AkEvent', 301, 6)], 301);
  assert.deepStrictEqual(x.tags, [999, 999, 1, 1]); assert.deepStrictEqual(x.r, { parked: 2, promoted: 2 });
});
t('502 (the recorded tag of Lady Loki, skin 002) is promoted', () => {
  const x = run([rec('AN_AkEventBreath', 1, 0), rec('AN_AkEventBreath', 502, 2), rec('AN_AkEvent', 1, 4), rec('AN_AkEvent', 1, 6), rec('AN_AkEvent', 502, 8), rec('AN_AkEvent', 502, 10)], 502);
  assert.deepStrictEqual(x.tags, [999, 1, 999, 999, 1, 1]); assert.deepStrictEqual(x.r, { parked: 3, promoted: 3 });
});
t('a plain 004 never borrows the 504 skin\'s sounds', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 504, 2)], 4);
  assert.deepStrictEqual(x.tags, [1, 504]); assert.deepStrictEqual(x.r, { parked: 0, promoted: 0 });
});
t('the default having more entries than the sound skin leaves the class alone', () => {
  const x = run([rec('AN_AkEvent', 1, 0), rec('AN_AkEvent', 1, 2), rec('AN_AkEvent', 502, 4)], 502);
  assert.deepStrictEqual(x.tags, [1, 1, 502]); assert.deepStrictEqual(x.r, { parked: 0, promoted: 0 });
});
const { locateTag } = require('../app/lib/montage-edit');
const HDR = Buffer.from([0x80, 0x03, 0x01, 0x80, 0x03, 0x01]);
const rec2 = (a, b) => { const x = Buffer.alloc(64); HDR.copy(x, 4); x.writeInt32LE(a, 10); x.writeInt32LE(b, 14); return x; };
t('a 00x skin\'s own tag (002) after a track index is read, not "unreadable"', () => {
  assert.deepStrictEqual(locateTag(rec2(7, 2), 0), [14, 2]); assert.deepStrictEqual(locateTag(rec2(1, 4), 0), [14, 4]);
});
t('the layouts seen before still read the same', () => {
  assert.deepStrictEqual(locateTag(rec2(5, 1), 0), [14, 1]); assert.deepStrictEqual(locateTag(rec2(1, 0), 0), [10, 1]); assert.deepStrictEqual(locateTag(rec2(502, 0), 0), [10, 502]);
  assert.strictEqual(locateTag(rec2(2, -1), 0), null);          // no skin tag at all
});
console.log('retag alias test passed: ' + n);
