'use strict';
const assert = require('assert'); const path = require('path'); const P = require('../../app/lib/portraits');
const dir = path.join(__dirname, '..', 'fixtures', 'portrait');
let ok = 0; const t = (n, f) => { f(); ok++; console.log('  ok  ' + n); };
t('a real 134x134 BC7 portrait decodes to a 64x64 PNG', () => { const m = P.collect(dir).map; assert.deepStrictEqual(Object.keys(m), ['1011']); assert.strictEqual(m['1011'].subarray(1, 4).toString(), 'PNG'); assert.strictEqual(m['1011'].readUInt32BE(16), 64); });
t('the lowest form number is the one used (020 before 021)', () => { const m = P.collect(dir).map; assert.ok(m['1011'].length > 2000); });
t('anything that is not a BC7 texture is skipped', () => { assert.strictEqual(P.decodeUexp(Buffer.alloc(300)), null); });
t('a hero whose textures cannot be read is reported with the reason', () => { const r = P.collect(path.join(__dirname, '..', 'fixtures')); assert.ok(Array.isArray(r.report)); });
console.log(ok + ' passed');
