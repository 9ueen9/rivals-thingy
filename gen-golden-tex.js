// writes crates/rms-core/tests/tex/*.uexp (seeded pseudo-random textures) and golden.txt (fnv1a64 of the decoded raw png pixels)
const fs = require('fs'), path = require('path'), zlib = require('zlib'), P = require('./app/lib/portraits.js');
const dir = path.join(__dirname, 'crates/rms-core/tests/tex'); fs.mkdirSync(dir, { recursive: true });
let s = 12345; const rnd = () => (s = (Math.imul(s, 1103515245) + 12345) >>> 0) >>> 8 & 255;
const fnv = b => { let h = 0xcbf29ce484222325n; for (const x of b) { h ^= BigInt(x); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0'); };
const raw = png => { let o = 8, z = []; while (o < png.length) { const l = png.readUInt32BE(o), t = png.toString('ascii', o + 4, o + 8); if (t === 'IDAT') z.push(png.subarray(o + 8, o + 8 + l)); o += 12 + l; } return zlib.inflateSync(Buffer.concat(z)); };
const bs = { PF_DXT1: 8, PF_BC4: 8, PF_DXT5: 16, PF_BC5: 16, PF_BC7: 16 };
const out = []; let n = 0;
for (const [pf, w, h] of [['PF_BC7', 64, 64], ['PF_BC7', 100, 72], ['PF_BC7', 16, 16], ['PF_DXT1', 64, 48], ['PF_DXT5', 70, 70], ['PF_BC4', 128, 64], ['PF_BC5', 32, 32], ['PF_B8G8R8A8', 50, 40], ['PF_G8', 37, 61]]) {
  const need = pf === 'PF_B8G8R8A8' ? w * h * 4 : pf === 'PF_G8' ? w * h : ((w + 3) >> 2) * ((h + 3) >> 2) * bs[pf];
  const head = Buffer.alloc(60); head.writeUInt32LE(w, 24); head.writeUInt32LE(h, 28); head.write(pf, 40, 'latin1'); head.writeUInt32LE(8, 36);
  const data = Buffer.alloc(need); for (let i = 0; i < need; i++) data[i] = rnd();
  if (pf === 'PF_BC7') for (let i = 0; i < need; i += 16) if (!data[i]) data[i] = 1;
  const e = Buffer.concat([head, data]); const name = `t${n++}`; fs.writeFileSync(path.join(dir, name + '.uexp'), e);
  for (const box of [null, { w: 96, h: 96 }, { w: 360, h: 480 }]) {
    const r = P.decodeTexture(e, null, box); if (!r.png) throw new Error(name + pf + " " + r.why); out.push(`${name} ${box ? box.w + 'x' + box.h : 'sq'} ${r.png.readUInt32BE(16)}x${r.png.readUInt32BE(20)} ${fnv(raw(r.png))}`);
  }
}
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n'); console.log(out.length, 'cases');
