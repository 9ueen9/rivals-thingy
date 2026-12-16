'use strict';
/**
 * Reads an animation montage straight from the game's own bytes (.uasset + .uexp) and edits it - nothing stored from a working mod.
 *  - zeroCameraCurves: sets every value of the six camera-offset curves (CameraLocation/RotationOffset X/Y/Z) to zero
 *  - soundRecords / retag: the skin tag of each sound notify (same rule as the Skin Swap engine's retag_asset)
 * Anything it does not recognise is left untouched and reported.
 */
const KEY = 27;                                            // FRichCurveKey as stored in a montage: 3 flag bytes + 6 floats
const HDR = Buffer.from([0x80, 0x03, 0x01, 0x80, 0x03, 0x01]);

function fstr(b, p) {
  const n = b.readInt32LE(p); p += 4;
  if (n === 0) return ['', p];
  if (n < 0) { const len = -n; return [b.toString('utf16le', p, p + len * 2 - 2), p + len * 2]; }
  return [b.toString('latin1', p, p + n - 1), p + n];
}
/** package summary -> { names, exports:[{cls,name,size,off}], imports:[{cn,on}], hdrsize } (same offsets the Skin Swap engine reads) */
function parse(b) {
  let p = 28; const hdrsize = b.readInt32LE(p); p += 4;
  [, p] = fstr(b, p); p += 4;
  const namecnt = b.readInt32LE(p), nameoff = b.readInt32LE(p + 4); p += 8;
  p += 16;
  const expcnt = b.readInt32LE(p), expoff = b.readInt32LE(p + 4), impcnt = b.readInt32LE(p + 8), impoff = b.readInt32LE(p + 12);
  if (namecnt < 0 || namecnt > 100000 || nameoff <= 0 || nameoff >= b.length) throw new Error('not a package header this reader knows');
  const names = []; let q = nameoff;
  for (let i = 0; i < namecnt; i++) { let s; [s, q] = fstr(b, q); names.push(s); q += 4; }
  const exports = []; q = expoff;
  for (let i = 0; i < expcnt; i++) { const cls = b.readInt32LE(q), name = [b.readInt32LE(q + 16), b.readInt32LE(q + 20)]; const size = Number(b.readBigInt64LE(q + 28)), off = Number(b.readBigInt64LE(q + 36)); exports.push({ cls, name, size, off }); q += 96; }
  const imports = []; q = impoff;
  for (let i = 0; i < impcnt; i++) { imports.push({ cn: [b.readInt32LE(q + 8), b.readInt32LE(q + 12)], on: [b.readInt32LE(q + 20), b.readInt32LE(q + 24)] }); q += 32; }
  return { names, exports, imports, hdrsize };
}

/**
 * A camera curve that holds a big offset for a good part of its length is a camera MOVE (an ultimate pulling the camera back), not a shake:
 * Luna's 103171_MT runs X from 0 to -400 and stays there for ~8 of 10 seconds. A shake kicks and swings back (Star-Lord 60, -50, -3 in 1.5 s).
 * keys: [{t, v}] -> true when the curve spends at least half of its time (and 1.5 s or more) at more than half its peak, on the same side of zero.
 */
function isHold(keys) {
  if (keys.length < 3) return false;
  const span = keys[keys.length - 1].t - keys[0].t; if (!(span >= 1.5)) return false;
  let peak = 0, sign = 1; for (const k of keys) if (Math.abs(k.v) > peak) { peak = Math.abs(k.v); sign = k.v < 0 ? -1 : 1; }
  if (peak < 20) return false;
  const hi = k => sign * k.v >= peak / 2; let held = 0;
  for (let i = 1; i < keys.length; i++) if (hi(keys[i - 1]) && hi(keys[i])) held += keys[i].t - keys[i - 1].t;
  return held >= span / 2;
}

/**
 * A camera MOVE rather than a shake: a smooth swing of 1.1 s or more with a large peak that changes sign at most twice
 * (an ultimate's pull-back, a swing-kick's camera arc). Shakes jitter: small peaks, short, many sign changes.
 * Used only while the camera interp of the ability is kept as the game ships it.
 */
function isMove(keys) {
  if (keys.length < 3) return false;
  const span = keys[keys.length - 1].t - keys[0].t; if (!(span >= 1.1)) return false;
  let peak = 0, cross = 0, prev = 0;
  for (const k of keys) { peak = Math.max(peak, Math.abs(k.v)); const sg = k.v > 0 ? 1 : k.v < 0 ? -1 : 0; if (sg && prev && sg !== prev) cross++; if (sg) prev = sg; }
  return peak >= 40 && cross <= 2;
}

/** -> { buf, curves:[{name, keys}], skipped:[name], changed } ; buf is a copy */
function zeroCameraCurves(uasset, uexp, opts = {}) {
  const h = parse(uasset); const buf = Buffer.from(uexp); const curves = [], skipped = [], kept = [], offsets = [], info = []; let changed = 0;
  const spans = h.exports.map(e => [e.off - h.hdrsize, e.off - h.hdrsize + e.size]).filter(s => s[0] >= 0 && s[1] <= uexp.length && s[1] > s[0]);
  const zf = o => { offsets.push(o); const w = buf.readUInt32LE(o); if (w !== 0 && w !== 0x80000000) { buf.writeUInt32LE(0, o); changed++; } };
  h.names.forEach((nm, idx) => {
    if (!/Camera(?:Location|Rotation)Offset[XYZ]$/.test(nm)) return;
    const pat = Buffer.alloc(8); pat.writeInt32LE(idx, 0);
    let from = 0, hit = false, used = false;
    for (;;) {
      const p = uexp.indexOf(pat, from); if (p < 0) break; from = p + 1; used = true;
      if (p < 12 || uexp[p - 2] !== 4 || uexp[p - 1] !== 4) continue;
      // a curve record lies wholly inside ONE export. A look-alike that straddles two exports (e.g. the end of one notify and the start of the next)
      // is not a curve; zeroing it corrupts a notify and the game stops with "Serial size mismatch".
      const ex = spans.find(s => p >= s[0] && p < s[1]); if (!ex) continue;
      let best = -1;
      for (let c = 0; c < 2000; c++) {
        const q = p - 6 - KEY * c - 4; if (q < ex[0]) break;
        if (uexp.readInt32LE(q) !== c) continue;
        let ok = true; for (let k = 0; k < c && ok; k++) ok = uexp[q + 4 + KEY * k] <= 3 && uexp[q + 5 + KEY * k] <= 4 && uexp[q + 6 + KEY * k] <= 3;
        if (ok) best = c;
      }
      if (best < 0) continue;
      const q = p - 6 - KEY * best - 4;
      const ks = []; for (let k = 0; k < best; k++) ks.push({ t: uexp.readFloatLE(q + 4 + KEY * k + 3), v: uexp.readFloatLE(q + 4 + KEY * k + 7) });
      info.push({ name: nm, keys: best, peak: ks.reduce((m, k) => Math.max(m, Math.abs(k.v)), 0), span: best > 1 ? ks[best - 1].t - ks[0].t : 0, shape: isHold(ks) ? 'hold' : isMove(ks) ? 'move' : 'shake' });
      if (isHold(ks) || (opts.keepMoves && isMove(ks))) { kept.push(nm); hit = true; continue; }                 // a camera move (zoom-out), not a shake: left as the game has it
      for (let k = 0; k < best; k++) for (let f = 0; f < 6; f++) zf(q + 4 + KEY * k + 3 + 4 * f);
      zf(p - 6); curves.push({ name: nm, keys: best }); hit = true;
    }
    if (!hit && used) skipped.push(nm);                       // a name nothing in the file refers to (another skin's curve) is not a curve to miss
  });
  return { buf, curves, skipped, kept, changed, offsets, info };
}

/** [{cls, tag, pos}] of every AN_Ak* sound notify; tag = skin tag (1 = default skin, 3 digits = that skin) */
const validSkin = v => v === 0 || v === 1 || v === 999 || (v >= 100 && v <= 899);
const tagOk = v => validSkin(v) || (v >= 2 && v <= 99);          // a tag that follows a track index: also the 00x skins' own numbers
function locateTag(d, k) {
  const hp = d.indexOf(HDR, k); if (hp < 0 || hp > k + 90) return null;
  const a = d.readInt32LE(hp + 6), b = d.readInt32LE(hp + 10);
  if (validSkin(a) && !(a === 1 && b !== 0 && tagOk(b))) return [hp + 6, a];
  if ((a >= 2 && a < 100) || (a === 1 && tagOk(b))) { if (tagOk(b)) return [hp + 10, b]; }
  return null;
}
function soundRecords(uasset, uexp) {
  const h = parse(uasset); const out = [];
  const akn = h.names.map((n, i) => [n, i]).filter(([n]) => n.startsWith('AN_Ak'));
  if (!akn.length) return out;
  h.exports.forEach((e, i) => {
    if (e.cls >= 0) return; const imp = h.imports[-e.cls - 1]; if (!imp) return;
    const cls = h.names[imp.on[0]]; if (!cls || !cls.startsWith('AN_Ak')) return;
    let k = -1;
    for (const [, ni] of akn) { const pat = Buffer.alloc(12); pat.writeInt32LE(ni, 0); pat.writeInt32LE(0, 4); pat.writeInt32LE(i + 1, 8); k = uexp.indexOf(pat); if (k >= 0) break; }
    const loc = k >= 0 ? locateTag(uexp, k) : null;
    out.push({ cls, tag: loc ? loc[1] : null, pos: loc ? loc[0] : null });
  });
  return out;
}
/** every float this run zeroed is zero in `buf` (kept curves are not touched, so they are not listed) */
const allZero = (buf, z) => z.offsets.every(o => { const w = buf.readUInt32LE(o); return w === 0 || w === 0x80000000; });

/**
 * An animation SEQUENCE (not a montage) keeps its curves in the engine's compressed curve blob, which cannot be zeroed in place. The camera reads these
 * curves by NAME ("__skin1_CameraLocationOffsetX"), so the six camera-offset names are renamed in the package's name table (same length, last letter
 * changed: X/Y/Z -> U/V/W): the game finds no such curve and the camera gets no offset. Nothing else in the file moves.
 * -> { buf, renamed:[old names] } ; buf is a copy of the .uasset
 */
function renameCameraCurves(uasset) {
  const b = Buffer.from(uasset); let p = 28; p += 4; [, p] = fstr(b, p); p += 4;
  const namecnt = b.readInt32LE(p), nameoff = b.readInt32LE(p + 4);
  if (namecnt < 0 || namecnt > 100000 || nameoff <= 0 || nameoff >= b.length) throw new Error('not a package header this reader knows');
  const to = { X: 'U', Y: 'V', Z: 'W' }, renamed = []; let q = nameoff;
  for (let i = 0; i < namecnt; i++) {
    const n = b.readInt32LE(q); if (n <= 0) { const len = n < 0 ? -n : 0; q += 4 + len * 2 + 4; continue; }
    const str = b.toString('latin1', q + 4, q + 4 + n - 1);
    if (/Camera(?:Location|Rotation)Offset[XYZ]$/.test(str)) { b[q + 4 + n - 2] = to[str[str.length - 1]].charCodeAt(0); renamed.push(str); }
    q += 4 + n + 4;
  }
  return { buf: b, renamed };
}

/** read-only look at a camera file: { kind:'montage'|'sequence'|'none', curves:[{label, keys, peak, span, shape}], names:[labels] }
 *  a montage keeps its curves as readable keys; an animation sequence keeps them compressed, so only the curve NAMES can be listed. */
function inspectCameraCurves(uasset, uexp) {
  const lab = n => n.replace(/^__skin\d+_/, '').replace(/^Camera/, '').replace(/(Location|Rotation)Offset([XYZ])$/, '$1 $2');
  const mine = n => !/^__skin\d+_/.test(n) || /^__skin1_/.test(n);                   // the default skin's curves (the others are the same, per skin)
  const z = zeroCameraCurves(uasset, uexp, {});
  const curves = z.info.filter(c => mine(c.name)).map(c => ({ label: lab(c.name), keys: c.keys, peak: c.peak, span: c.span, shape: c.shape }));
  if (curves.length) return { kind: 'montage', curves, names: [] };
  const names = parse(uasset).names.filter(n => /Camera(?:Location|Rotation)Offset[XYZ]$/.test(n) && mine(n)).map(lab);
  return { kind: names.length ? 'sequence' : 'none', curves: [], names };
}
module.exports = { inspectCameraCurves, renameCameraCurves, parse, allZero, zeroCameraCurves, isHold, isMove, soundRecords, validSkin, locateTag };
