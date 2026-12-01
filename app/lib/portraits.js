'use strict';
/* Hero portraits for the hero lists: the square head icons (UI/Textures/HeroPortrait/SquareHeroHead) are read from the game once,
   decoded (BC7) to small PNGs and kept in one json file in the data folder. Changes of the game's containers make it read again. */
const fs = require('fs');
const os = require('os');
const path = require('path');
const zlib = require('zlib');
const X = require('./extract');
const TEX = require('../features/hitmarker/renderer/tex.js');

const VERSION = 'p2';
const OUT = 64;                                   // shown size in px; the game's icons are 134 px, so they are scaled by box filtering

const crcTable = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = b => { let c = 0xffffffff; for (let i = 0; i < b.length; i++) c = crcTable[(c ^ b[i]) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function chunk(type, data) { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type, 'ascii'), data]); const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, crc]); }
/** RGBA bytes (w*h*4) -> PNG buffer */
function png(rgba, w, h) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 4 + 1)] = 0; Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1); }
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
/** box-filter scale of an RGBA image (alpha-weighted so transparent edges do not darken) */
function scale(src, sw, sh, stride, dw, dh) {
  const out = new Uint8Array(dw * dh * 4);
  for (let y = 0; y < dh; y++) for (let x = 0; x < dw; x++) {
    const x0 = Math.floor(x * sw / dw), x1 = Math.max(x0 + 1, Math.floor((x + 1) * sw / dw)), y0 = Math.floor(y * sh / dh), y1 = Math.max(y0 + 1, Math.floor((y + 1) * sh / dh));
    let r = 0, g = 0, b = 0, a = 0, n = 0;
    for (let yy = y0; yy < y1; yy++) for (let xx = x0; xx < x1; xx++) { const i = (yy * stride + xx) * 4, al = src[i + 3]; r += src[i] * al; g += src[i + 1] * al; b += src[i + 2] * al; a += al; n++; }
    const o = (y * dw + x) * 4; if (a) { out[o] = Math.round(r / a); out[o + 1] = Math.round(g / a); out[o + 2] = Math.round(b / a); } out[o + 3] = Math.round(a / n);
  }
  return out;
}

/** the block formats besides BC7 (UI icons use them): RGBA bytes with rows padded to a multiple of 4 pixels, like TEX.decode */
const BLK = { PF_DXT1: 8, PF_DXT5: 16, PF_BC4: 8, PF_BC5: 16 };
function alphaBlock(b, o, out) {            // 8 bytes -> 16 values (BC3 alpha / BC4)
  const a0 = b[o], a1 = b[o + 1], pal = [a0, a1];
  if (a0 > a1) for (let i = 1; i <= 6; i++) pal.push(((7 - i) * a0 + i * a1) / 7 | 0); else { for (let i = 1; i <= 4; i++) pal.push(((5 - i) * a0 + i * a1) / 5 | 0); pal.push(0, 255); }
  let bits = 0n; for (let i = 0; i < 6; i++) bits |= BigInt(b[o + 2 + i]) << BigInt(8 * i);
  for (let i = 0; i < 16; i++) out[i] = pal[Number((bits >> BigInt(3 * i)) & 7n)];
}
function colorBlock(b, o, px, bw, x0, y0, opaque) {
  const c0 = b[o] | b[o + 1] << 8, c1 = b[o + 2] | b[o + 3] << 8, rgb = c => [(c >> 11 & 31) * 255 / 31 | 0, (c >> 5 & 63) * 255 / 63 | 0, (c & 31) * 255 / 31 | 0];
  const p0 = rgb(c0), p1 = rgb(c1), pal = [p0, p1, null, null];
  if (c0 > c1 || opaque) { pal[2] = p0.map((v, i) => (2 * v + p1[i]) / 3 | 0); pal[3] = p0.map((v, i) => (v + 2 * p1[i]) / 3 | 0); } else { pal[2] = p0.map((v, i) => (v + p1[i]) / 2 | 0); pal[3] = [0, 0, 0]; }
  const idx = b[o + 4] | b[o + 5] << 8 | b[o + 6] << 16 | b[o + 7] << 24;
  for (let i = 0; i < 16; i++) { const c = pal[idx >>> (2 * i) & 3], q = ((y0 + (i >> 2)) * bw + x0 + (i & 3)) * 4; px[q] = c[0]; px[q + 1] = c[1]; px[q + 2] = c[2]; px[q + 3] = !opaque && c0 <= c1 && (idx >>> (2 * i) & 3) === 3 ? 0 : 255; }
}
function decodeBlocks(pf, buf, off, w, h) {
  const bw = (w + 3) & ~3, bh = (h + 3) & ~3, px = new Uint8Array(bw * bh * 4), size = BLK[pf], a = new Uint8Array(16), g = new Uint8Array(16);
  let o = off;
  for (let by = 0; by < bh; by += 4) for (let bx = 0; bx < bw; bx += 4, o += size) {
    if (pf === 'PF_DXT1') colorBlock(buf, o, px, bw, bx, by, false);
    else if (pf === 'PF_DXT5') { alphaBlock(buf, o, a); colorBlock(buf, o + 8, px, bw, bx, by, true); for (let i = 0; i < 16; i++) px[((by + (i >> 2)) * bw + bx + (i & 3)) * 4 + 3] = a[i]; }
    else { alphaBlock(buf, o, a); if (pf === 'PF_BC5') alphaBlock(buf, o + 8, g); for (let i = 0; i < 16; i++) { const q = ((by + (i >> 2)) * bw + bx + (i & 3)) * 4; px[q] = px[q + 1] = px[q + 2] = 255; px[q + 3] = a[i]; } }   // BC4/BC5: a mask -> white with that opacity
  }
  return px;
}
/** one extracted texture -> { png } or { why }. The pixels are in the .uexp, or (streamed textures) in the .ubulk next to it */
function decodeTexture(e, bulk, box) {       // box = { w, h }: fit inside it keeping the aspect (default: a square OUT px)
  if (e.length < 130) return { why: 'file too small (' + e.length + ' bytes)' };
  const at = e.toString('latin1', 0, Math.min(e.length, 400)).search(/PF_[A-Za-z0-9_]+/);
  const pf = at < 20 ? '' : (/PF_[A-Za-z0-9_]+/.exec(e.toString('latin1', at, at + 40)) || [''])[0];
  if (pf !== 'PF_BC7' && !BLK[pf] && pf !== 'PF_B8G8R8A8' && pf !== 'PF_G8') return { why: 'pixel format ' + (pf || 'unknown') + ' is not supported' };
  const w = e.readUInt32LE(at - 16), h = e.readUInt32LE(at - 12), first = at + e.readUInt32LE(at - 4) + 12; if (!w || !h || w > 2048 || h > 2048) return { why: 'odd size ' + w + 'x' + h };
  const need = pf === 'PF_B8G8R8A8' ? w * h * 4 : pf === 'PF_G8' ? w * h : ((w + 3) >> 2) * ((h + 3) >> 2) * (BLK[pf] || 16); let buf, off;
  if (e.length >= first + need) { buf = e; off = first; } else if (bulk && bulk.length >= need) { buf = bulk; off = 0; } else return { why: `pixel data missing (${w}x${h} needs ${need} bytes, uexp has ${Math.max(0, e.length - first)}${bulk ? ', ubulk ' + bulk.length : ', no ubulk'})` };
  const u8 = new Uint8Array(buf.buffer, buf.byteOffset, buf.length); let img, stride = ((w + 3) >> 2) * 4;
  if (pf === 'PF_BC7') img = TEX.decode(u8, off, w, h);
  else if (BLK[pf]) img = decodeBlocks(pf, u8, off, w, h);
  else { stride = w; img = new Uint8Array(w * h * 4); for (let i = 0; i < w * h; i++) { if (pf === 'PF_G8') { img[i * 4] = img[i * 4 + 1] = img[i * 4 + 2] = 255; img[i * 4 + 3] = u8[off + i]; } else { img[i * 4] = u8[off + i * 4 + 2]; img[i * 4 + 1] = u8[off + i * 4 + 1]; img[i * 4 + 2] = u8[off + i * 4]; img[i * 4 + 3] = u8[off + i * 4 + 3]; } } }
  if (box) { const k = Math.min(1, box.w / w, box.h / h), dw = Math.max(1, Math.round(w * k)), dh = Math.max(1, Math.round(h * k)); return { png: png(scale(img, w, h, stride, dw, dh), dw, dh), w: dw, h: dh }; }
  const side = Math.min(OUT, w, h);
  return { png: png(scale(img, w, h, stride, side, side), side, side) };
}
const decodeUexp = (e, bulk) => decodeTexture(e, bulk).png || null;
/** all portraits in a folder tree: { map: {heroId: png}, report: [text lines] }. Proficiency icons (2<hero><form>) first, lowest form first; the plain icons are the fallback. Every candidate is tried */
function collect(dir) {
  const cands = {};   // hero -> [{ rank, form, file }]
  const walk = d => { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return; }
    for (const e of es) { const p = path.join(d, e.name); if (e.isDirectory()) { walk(p); continue; }
      let m = /^img_squarehead_2(\d{4})(\d{3})_avatar\.uexp$/i.exec(e.name), rank = 0;
      if (!m) { m = /^img_squarehead_(\d{4})(\d{4})_avatar\.uexp$/i.exec(e.name); rank = 1; }
      if (m) (cands[m[1]] = cands[m[1]] || []).push({ rank, form: m[2], file: p }); } };
  walk(dir);
  const map = {}, report = [];
  for (const hero of Object.keys(cands).sort()) {
    const list = cands[hero].sort((a, b) => a.rank - b.rank || (a.form < b.form ? -1 : 1)); const why = [];
    for (const c of list) {
      let r; try { const bf = c.file.replace(/\.uexp$/i, '.ubulk'); r = decodeTexture(fs.readFileSync(c.file), fs.existsSync(bf) ? fs.readFileSync(bf) : null); } catch (err) { r = { why: 'error ' + err.message }; }
      if (r.png) { map[hero] = r.png; report.push(`${hero}: ok  ${path.basename(c.file)}`); break; }
      why.push(`${path.basename(c.file)}: ${r.why}`);
    }
    if (!map[hero]) report.push(`${hero}: FAILED  ${why.join(' | ')}`);
  }
  return { map, report };
}

let running = null;
/** { heroId: 'data:image/png;base64,...' }. cacheFile: the json this keeps; read again when the game's containers changed */
function ensure({ cli, gameRoot, cacheFile, tmpDir, jobs = 1, log = () => {} }) {
  if (running) return running;
  running = (async () => {
    const containers = X.listContainers(gameRoot, true); if (!containers.length) return {};
    const sig = X.signature(containers) + VERSION;
    try { const c = JSON.parse(fs.readFileSync(cacheFile, 'utf8')); if (c && c.sig === sig && c.map && Object.keys(c.map).length) return c.map; } catch { /* read the game */ }
    const tmp = fs.mkdtempSync(path.join(tmpDir || os.tmpdir(), 'mr-portraits-'));
    try {
      const res = await X.extractPass({ cli, containers, out: tmp, filters: ['img_squarehead_'], emit: e => { if (e && e.type === 'log') log(e.line); }, cancelled: () => false, label: 'Portraits', jobs });
      const got = collect(tmp), map = {};
      for (const [h, b] of Object.entries(got.map)) map[h] = 'data:image/png;base64,' + b.toString('base64');
      try { fs.mkdirSync(path.dirname(cacheFile), { recursive: true }); fs.writeFileSync(path.join(path.dirname(cacheFile), 'portraits-report.txt'), `extracted ${res.extracted} file(s), ${Object.keys(map).length} portrait(s)\n` + got.report.join('\n') + '\n'); } catch { /* report is optional */ }
      if (Object.keys(map).length) { fs.mkdirSync(path.dirname(cacheFile), { recursive: true }); fs.writeFileSync(cacheFile, JSON.stringify({ sig, at: new Date().toISOString(), map })); }
      return map;
    } finally { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch { /* temp folder */ } }
  })().finally(() => { running = null; });
  return running;
}
module.exports = { decodeBlocks, ensure, collect, decodeUexp, decodeTexture, png, scale };
