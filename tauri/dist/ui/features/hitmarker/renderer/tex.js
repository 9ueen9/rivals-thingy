'use strict';
/* BC7 helpers (decode modes 0-7; encode mode 6) and the radial thickness remap for the reload ring textures. */
(function (root) {
  const P2 = (root.PART2 || (typeof require !== 'undefined' ? (require('./part2.js'), globalThis.PART2) : null));
  const W2 = [0, 21, 43, 64], W3 = [0, 9, 18, 27, 37, 46, 55, 64], W4 = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
  const WT = { 2: W2, 3: W3, 4: W4 };
  const ANCHOR2 = [15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15];
  const part2 = (p, i) => (P2[p] >> i) & 1;
  const PART3 = [2858963024,1784303680,1515864576,1414570152,2779054080,2694860880,1431675040,1515868240,2857697280,2857719040,2863289600,2425393296,2492765332,2762253476,2846200912,705315408,2777960512,172118100,2779096320,1436590240,2829603924,1785348160,2762231808,437912832,5285028,2862977168,342452500,1768494080,2693105056,2860651540,1352967248,1784283648,2846195712,1351655592,2829094992,606348324,11162880,613566756,608801316,1352993360,1342874960,2863285316,1717960704,2778768800,1352683680,1764256040,1152035396,1717986816,2856600644,1420317864,2508232064,2526451200,2824098984,2157286784,2853442580,2526412800,2863272980,2689618080,2695210400,2516582400,1082146944,2846402984,2863311428,709513812], ANCHOR3_1 = [3,3,15,15,8,3,15,15,8,8,6,6,6,5,3,3,3,3,8,15,3,3,6,10,5,8,8,6,8,5,15,15,8,15,3,5,6,10,8,15,15,3,15,5,15,15,15,15,3,15,5,5,5,8,5,10,5,10,8,13,15,12,3,3], ANCHOR3_2 = [15,8,8,3,15,15,3,8,15,15,15,15,15,15,15,8,15,8,15,3,15,8,15,8,3,15,6,10,15,15,10,8,15,3,15,10,10,8,9,10,6,15,8,15,3,6,6,8,15,3,15,15,15,15,15,15,15,15,15,15,3,15,15,8];
  const part3 = (p, i) => (PART3[p] >> (2 * i)) & 3;
  // mode table: ns subsets, pb partition bits, rb rotation bits, isb index-sel bit, cb color bits, ab alpha bits, epb 0/1 unique pbit, spb shared pbit, ib idx bits, ib2 second idx bits
  const M = {
    0: { ns: 3, pb: 4, rb: 0, isb: 0, cb: 4, ab: 0, ep: 1, sp: 0, ib: 3, ib2: 0 },
    2: { ns: 3, pb: 6, rb: 0, isb: 0, cb: 5, ab: 0, ep: 0, sp: 0, ib: 2, ib2: 0 },
    1: { ns: 2, pb: 6, rb: 0, isb: 0, cb: 6, ab: 0, ep: 0, sp: 1, ib: 3, ib2: 0 },
    3: { ns: 2, pb: 6, rb: 0, isb: 0, cb: 7, ab: 0, ep: 1, sp: 0, ib: 2, ib2: 0 },
    4: { ns: 1, pb: 0, rb: 2, isb: 1, cb: 5, ab: 6, ep: 0, sp: 0, ib: 2, ib2: 3 },
    5: { ns: 1, pb: 0, rb: 2, isb: 0, cb: 7, ab: 8, ep: 0, sp: 0, ib: 2, ib2: 2 },
    6: { ns: 1, pb: 0, rb: 0, isb: 0, cb: 7, ab: 7, ep: 1, sp: 0, ib: 4, ib2: 0 },
    7: { ns: 2, pb: 6, rb: 0, isb: 0, cb: 5, ab: 5, ep: 1, sp: 0, ib: 2, ib2: 0 },
  };
  function reader(b, o) { let pos = 0; return { get(n) { let v = 0; for (let i = 0; i < n; i++, pos++) v |= ((b[o + (pos >> 3)] >> (pos & 7)) & 1) << i; return v >>> 0; } }; }
  const expand = (v, bits) => (bits >= 8 ? v : ((v << (8 - bits)) | (v >> (2 * bits - 8))));
  const lerp = (a, b, w) => ((64 - w) * a + w * b + 32) >> 6;

  function decodeBlock(b, o, out) { // out: Uint8Array(64) RGBA 4x4
    let mode = 0; const f = b[o]; while (mode < 8 && !((f >> mode) & 1)) mode++;
    const m = M[mode]; if (!m) throw new Error('Unsupported BC7 mode ' + mode);
    const r = reader(b, o); r.get(mode + 1);
    const part = m.pb ? r.get(m.pb) : 0, rot = m.rb ? r.get(m.rb) : 0, isel = m.isb ? r.get(1) : 0;
    const ne = m.ns * 2, ep = [];
    for (let i = 0; i < ne; i++) ep.push([0, 0, 0, 255]);
    for (let c = 0; c < 3; c++) for (let i = 0; i < ne; i++) ep[i][c] = r.get(m.cb);
    if (m.ab) for (let i = 0; i < ne; i++) ep[i][3] = r.get(m.ab);
    const pbits = [];
    if (m.ep) for (let i = 0; i < ne; i++) pbits.push(r.get(1));
    else if (m.sp) for (let s = 0; s < m.ns; s++) { const p = r.get(1); pbits.push(p, p); }
    const hasP = pbits.length > 0;
    for (let i = 0; i < ne; i++) for (let c = 0; c < 4; c++) {
      let bits = c < 3 ? m.cb : m.ab; if (!bits) continue; let v = ep[i][c];
      if (hasP) { v = (v << 1) | pbits[i]; bits++; }
      ep[i][c] = expand(v, bits);
    }
    const anch = (px) => { if (px === 0) return 0; return m.ns === 2 ? ANCHOR2[part] : 0; };
    const subsetOf = (i) => (m.ns === 2 ? part2(part, i) : m.ns === 3 ? part3(part, i) : 0);
    const isAnchor = (i) => i === 0 || (m.ns === 2 && i === ANCHOR2[part] && subsetOf(i) === 1) || (m.ns === 3 && ((i === ANCHOR3_1[part] && subsetOf(i) === 1) || (i === ANCHOR3_2[part] && subsetOf(i) === 2)));
    const idx1 = [], idx2 = [];
    for (let i = 0; i < 16; i++) idx1.push(r.get(m.ib - (isAnchor(i) ? 1 : 0)));
    if (m.ib2) for (let i = 0; i < 16; i++) idx2.push(r.get(m.ib2 - (i === 0 ? 1 : 0)));
    for (let i = 0; i < 16; i++) {
      const s = subsetOf(i), e0 = ep[s * 2], e1 = ep[s * 2 + 1];
      let ci = idx1[i], ai = idx1[i], cbits = m.ib, abits = m.ib;
      if (m.ib2) { if (isel) { ci = idx2[i]; cbits = m.ib2; ai = idx1[i]; abits = m.ib; } else { ci = idx1[i]; cbits = m.ib; ai = idx2[i]; abits = m.ib2; } }
      const px = [lerp(e0[0], e1[0], WT[cbits][ci]), lerp(e0[1], e1[1], WT[cbits][ci]), lerp(e0[2], e1[2], WT[cbits][ci]), m.ab ? lerp(e0[3], e1[3], WT[abits][ai]) : 255];
      if (rot) { const t = px[3]; px[3] = px[rot - 1]; px[rot - 1] = t; }
      out.set(px, i * 4);
    }
  }
  function decode(bytes, off, w, h) { // returns RGBA Uint8Array of padded size (bw*4 x bh*4)
    const bw = (w + 3) >> 2, bh = (h + 3) >> 2, W = bw * 4, img = new Uint8Array(W * bh * 16), blk = new Uint8Array(64);
    for (let by = 0; by < bh; by++) for (let bx = 0; bx < bw; bx++) {
      decodeBlock(bytes, off + (by * bw + bx) * 16, blk);
      for (let y = 0; y < 4; y++) img.set(blk.subarray(y * 16, y * 16 + 16), ((by * 4 + y) * W + bx * 4) * 4);
    }
    return img;
  }

  /* ---- mode 6 encoder ---- */
  function writer() { const a = new Uint8Array(16); let pos = 0; return { put(v, n) { for (let i = 0; i < n; i++, pos++) if ((v >> i) & 1) a[pos >> 3] |= 1 << (pos & 7); }, bytes: a }; }
  function encodeBlock6(px, o) { // px: RGBA padded image, o: pointer array of 16 pixel offsets
    const P = []; for (let i = 0; i < 16; i++) P.push([px[o[i]], px[o[i] + 1], px[o[i] + 2], px[o[i] + 3]]);
    const mean = [0, 0, 0, 0]; P.forEach((p) => p.forEach((v, c) => { mean[c] += v / 16; }));
    // principal axis by power iteration
    let ax = [1, 1, 1, 1];
    for (let it = 0; it < 8; it++) {
      const n = [0, 0, 0, 0];
      P.forEach((p) => { let d = 0; for (let c = 0; c < 4; c++) d += (p[c] - mean[c]) * ax[c]; for (let c = 0; c < 4; c++) n[c] += d * (p[c] - mean[c]); });
      const L = Math.hypot(...n); if (L < 1e-6) break; ax = n.map((v) => v / L);
    }
    let lo = 1e9, hi = -1e9, pl = null, ph = null;
    P.forEach((p) => { let d = 0; for (let c = 0; c < 4; c++) d += (p[c] - mean[c]) * ax[c]; if (d < lo) { lo = d; pl = p; } if (d > hi) { hi = d; ph = p; } });
    let e0 = pl.slice(), e1 = ph.slice();
    const quant = (e) => { // returns {q:[7bit x4], pb, dec:[8bit x4]} best pbit for the endpoint
      let best = null;
      for (let pb = 0; pb < 2; pb++) {
        const q = [], dec = []; let err = 0;
        for (let c = 0; c < 4; c++) {
          let v = Math.round((e[c] - pb * 1) / 2); v = Math.max(0, Math.min(127, v));
          const full = (v << 1) | pb, d = (full << 0) | 0; // 8-bit value
          q.push(v); dec.push(d); err += (d - e[c]) * (d - e[c]);
        }
        if (!best || err < best.err) best = { q, pb, dec, err };
      }
      return best;
    };
    let q0, q1, idx;
    for (let iter = 0; iter < 4; iter++) {
      q0 = quant(e0); q1 = quant(e1);
      const pal = []; for (let i = 0; i < 16; i++) pal.push([0, 1, 2, 3].map((c) => lerp(q0.dec[c], q1.dec[c], W4[i])));
      idx = P.map((p) => { let bi = 0, be = 1e18; for (let i = 0; i < 16; i++) { let e = 0; for (let c = 0; c < 4; c++) { const d = p[c] - pal[i][c]; e += d * d; } if (e < be) { be = e; bi = i; } } return bi; });
      // least squares refinement
      let a11 = 0, a12 = 0, a22 = 0; const b1 = [0, 0, 0, 0], b2 = [0, 0, 0, 0];
      P.forEach((p, k) => { const t = W4[idx[k]] / 64, u = 1 - t; a11 += u * u; a12 += u * t; a22 += t * t; for (let c = 0; c < 4; c++) { b1[c] += u * p[c]; b2[c] += t * p[c]; } });
      const det = a11 * a22 - a12 * a12; if (Math.abs(det) < 1e-6) break;
      e0 = [0, 1, 2, 3].map((c) => Math.max(0, Math.min(255, (b1[c] * a22 - b2[c] * a12) / det)));
      e1 = [0, 1, 2, 3].map((c) => Math.max(0, Math.min(255, (b2[c] * a11 - b1[c] * a12) / det)));
    }
    q0 = quant(e0); q1 = quant(e1);
    const pal = []; for (let i = 0; i < 16; i++) pal.push([0, 1, 2, 3].map((c) => lerp(q0.dec[c], q1.dec[c], W4[i])));
    idx = P.map((p) => { let bi = 0, be = 1e18; for (let i = 0; i < 16; i++) { let e = 0; for (let c = 0; c < 4; c++) { const d = p[c] - pal[i][c]; e += d * d; } if (e < be) { be = e; bi = i; } } return bi; });
    if (idx[0] >= 8) { const t = q0; q0 = q1; q1 = t; idx = idx.map((v) => 15 - v); }
    const w = writer(); w.put(0x40, 7);
    for (let c = 0; c < 4; c++) { w.put(q0.q[c], 7); w.put(q1.q[c], 7); }
    w.put(q0.pb, 1); w.put(q1.pb, 1);
    idx.forEach((v, i) => w.put(v, i === 0 ? 3 : 4));
    return w.bytes;
  }
  function encode(img, w, h) { // img padded RGBA
    const bw = (w + 3) >> 2, bh = (h + 3) >> 2, W = bw * 4, out = new Uint8Array(bw * bh * 16);
    for (let by = 0; by < bh; by++) for (let bx = 0; bx < bw; bx++) {
      const o = []; for (let y = 0; y < 4; y++) for (let x = 0; x < 4; x++) o.push(((by * 4 + y) * W + bx * 4 + x) * 4);
      out.set(encodeBlock6(img, o), (by * bw + bx) * 16);
    }
    return out;
  }

  /* ---- radial thickness remap: keeps the outer edge fixed and grows or shrinks the band toward the center ---- */
  function remap(img, w, h, k, cx, cy, ro) {
    const W = ((w + 3) >> 2) * 4, H = ((h + 3) >> 2) * 4, out = new Uint8Array(img.length);
    const px = (x, y) => { x = Math.max(0, Math.min(w - 1, x)); y = Math.max(0, Math.min(h - 1, y)); return (y * W + x) * 4; };
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const dx = x - cx, dy = y - cy, r = Math.hypot(dx, dy);
      const rs = r >= ro ? r : ro - (ro - r) / k;
      if (rs <= 0) continue;
      const f = r > 1e-6 ? rs / r : 1, sx = cx + dx * f, sy = cy + dy * f;
      const x0 = Math.floor(sx), y0 = Math.floor(sy), fx = sx - x0, fy = sy - y0;
      let A = 0, R = 0, G = 0, B = 0;
      for (const [ox, oy, wt] of [[0, 0, (1 - fx) * (1 - fy)], [1, 0, fx * (1 - fy)], [0, 1, (1 - fx) * fy], [1, 1, fx * fy]]) {
        const p = px(x0 + ox, y0 + oy), a = img[p + 3] * wt; A += a; R += img[p] * a; G += img[p + 1] * a; B += img[p + 2] * a;
      }
      const o = (y * W + x) * 4;
      if (A > 1e-6) { out[o] = Math.round(R / A); out[o + 1] = Math.round(G / A); out[o + 2] = Math.round(B / A); }
      out[o + 3] = Math.round(A);
    }
    return out;
  }
  const api = { decode, encode, remap, BLOCKS_OFF: 118 };
  if (typeof module !== 'undefined' && module.exports) module.exports = api; else root.TEX = api;
})(typeof window !== 'undefined' ? window : globalThis);
