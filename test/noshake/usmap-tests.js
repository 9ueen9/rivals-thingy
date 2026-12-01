const assert = require('assert'), U = require('../../app/lib/usmap');
const L = ['5.3.2-3962284+++depot_marvel+S10.5_release-Marvel.usmap', '5.3.2-4042190+++depot_marvel+S11.0_release-Marvel+PY.usmap', '5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap', 'PY_5.3.2-9999999+++x.usmap', 'readme.md', '5.3.2-2103117+++depot_marvel+S3.0_release-Marvel.usmap'];
assert.strictEqual(U.newest(L), '5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap');
assert.strictEqual(U.buildOf('5.3.2-3962284depot_marvelS10.5_release-Marvel.usmap'), 3962284);
assert.ok(U.looksValid(Buffer.concat([Buffer.from([0xC4, 0x30]), Buffer.alloc(200000)]))); assert.ok(!U.looksValid(Buffer.from('<html>')));
const fs = require('fs'), os = require('os'), path = require('path'), d = fs.mkdtempSync(path.join(os.tmpdir(), 'um-'));
const body = Buffer.concat([Buffer.from([0xC4, 0x30]), Buffer.alloc(200000)]);
const fetch = async u => u.includes('api.github') ? { ok: true, json: async () => L.map(n => ({ name: n, type: 'file', download_url: 'https://x/' + n })) } : { ok: true, arrayBuffer: async () => body };
(async () => { const r = await U.update(d, fetch); assert.ok(r.ok && r.fresh && r.build === 4042190); assert.strictEqual(U.buildOf(U.newestIn(d)), 4042190); const r2 = await U.update(d, fetch); assert.ok(!r2.fresh); console.log('usmap ok'); })();
(() => {
  const zlib = require('zlib'); if (typeof zlib.zstdCompressSync !== 'function') return;
  const body = Buffer.concat([require('crypto').randomBytes(150000), Buffer.from('CEXT'), Buffer.from([1, 1, 0, 0, 0]), Buffer.from('GPKG'), Buffer.alloc(5000, 9)]);
  const packed = zlib.zstdCompressSync(body), h = Buffer.alloc(16); h[0] = 0xC4; h[1] = 0x30; h[2] = 4; h[7] = 3; h.writeUInt32LE(packed.length, 8); h.writeUInt32LE(body.length, 12);
  const file = Buffer.concat([h.subarray(0, 8), h.subarray(8), packed]);
  // header is magic(2) ver(1) hasVersioning(4) comp(1) csz(4) dsz(4): rebuild properly
  const hdr = Buffer.alloc(16); hdr[0] = 0xC4; hdr[1] = 0x30; hdr[2] = 4; hdr[7] = 3; hdr.writeUInt32LE(packed.length, 8); hdr.writeUInt32LE(body.length, 12);
  const f = Buffer.concat([hdr, packed]), out = U.clean(f); assert.ok(out, 'unknown extension should be cut');
  const d = zlib.zstdDecompressSync(out.subarray(16)); assert.strictEqual(d.subarray(d.length - 9, d.length - 5).toString(), 'CEXT'); assert.strictEqual(d.length, 150000 + 9);
  assert.strictEqual(U.clean(out), null); console.log('usmap clean ok');
})();
