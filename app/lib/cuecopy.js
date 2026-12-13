'use strict';
/**
 * Weapon cues for Skin Swap.
 * In the lobby a hero shows the skin's weapon through its ShowBP (which a swap replaces). In a match the weapon is shown by a gameplay cue Blueprint that lives in the
 * skin's own folder, Cues/WeaponCue/Cue_Weapon_Loop_<ability>[_<skin>]_BP, and the game picks it by skin ID - so a swapped default skin kept its own weapon.
 * This copies the new skin's weapon cues over the replaced skin's, under the replaced skin's names (the same idea as the BQ copies of the Blueprints).
 *
 * The package writer is a port of rewrite_asset() in engine/mrswap.py, widened so the package name may get SHORTER (the header size stays the same, zero padded).
 */
const fs = require('fs');
const path = require('path');

function fstrAt(b, p) {
  const n = b.readInt32LE(p); p += 4;
  if (n === 0) return ['', p];
  if (n < 0) { const len = -n; return [b.toString('utf16le', p, p + len * 2 - 2), p + len * 2]; }
  return [b.toString('latin1', p, p + n - 1), p + n];
}
function fstrBytes(s) {
  if (/^[\x00-\xff]*$/.test(s)) { const e = Buffer.concat([Buffer.from(s, 'latin1'), Buffer.from([0])]); const h = Buffer.alloc(4); h.writeInt32LE(e.length); return Buffer.concat([h, e]); }
  const e = Buffer.concat([Buffer.from(s, 'utf16le'), Buffer.from([0, 0])]); const h = Buffer.alloc(4); h.writeInt32LE(-(e.length / 2)); return Buffer.concat([h, e]);
}

/** the package summary the engine reads (same offsets as parse() in mrswap.py) */
function parse(b) {
  let p = 28; const h = {};
  h.hdrsize = b.readInt32LE(p); p += 4;
  h.pkgnamePos = p; [h.pkgname, p] = fstrAt(b, p); p += 4;
  h.namePos = p; h.namecnt = b.readInt32LE(p); h.nameoff = b.readInt32LE(p + 4); p += 8;
  h.softPos = p; p += 16;
  h.expcnt = b.readInt32LE(p); h.expoff = b.readInt32LE(p + 4); h.impcnt = b.readInt32LE(p + 8); h.impoff = b.readInt32LE(p + 12); p += 16;
  h.tail = p + 20;
  if (h.namecnt < 0 || h.namecnt > 200000 || h.nameoff <= 0 || h.nameoff >= b.length) throw new Error('not a package header this reader knows');
  h.namesref = b.readInt32LE(h.tail + 100);
  const names = [], hashes = []; let q = h.nameoff;
  for (let i = 0; i < h.namecnt; i++) { let s; [s, q] = fstrAt(b, q); names.push(s); hashes.push(b.subarray(q, q + 4)); q += 4; }
  h.names = names; h.hashes = hashes; h.nameEnd = q;
  return h;
}

/**
 * New .uasset bytes with every name passed through nameFn (and the package name through pkgFn), or null when nothing changed.
 * Names that became identical are merged; the header keeps its size (zero padded), so the .uexp and every export offset stay valid.
 * Throws when the new header would not fit.
 */
function rewriteAsset(b, nameFn, pkgFn) {
  const h = parse(b); const old = h.names.slice(), neu = old.map(nameFn);
  const pkg = (pkgFn || nameFn)(h.pkgname);
  if (pkg === h.pkgname && neu.every((n, i) => n === old[i])) return null;
  const oldEnd = h.nameEnd, oldHdr = h.hdrsize, oldCnt = old.length;
  const newset = new Set(neu), pos = new Map(), final = [], remap = [], tombs = [];
  for (let i = 0; i < neu.length; i++) {
    const n = neu[i];
    if (!pos.has(n)) { pos.set(n, final.length); final.push([n, h.hashes[i]]); remap.push(pos.get(n)); }
    else if (i >= h.namesref) remap.push(pos.get(n));
    else { let t = old[i]; while (newset.has(t) || pos.has(t)) t += '_'; final.push([t, h.hashes[i]]); remap.push(pos.get(n)); tombs.push(i); }
  }
  for (let i = 0; i < h.namesref; i++) if (!tombs.includes(i) && remap[i] !== i) throw new Error('export-data names moved');
  const nb = Buffer.concat(final.map(([t, hs]) => Buffer.concat([fstrBytes(t), hs])));
  const a = fstrBytes(h.pkgname), c = fstrBytes(pkg), shift = c.length - a.length;
  const nameoffNew = h.nameoff + shift, deltaNames = (oldEnd - h.nameoff) - nb.length;     // bytes the name table lost
  const hdr = Buffer.concat([b.subarray(0, h.pkgnamePos), c, b.subarray(h.pkgnamePos + a.length, h.nameoff)]);
  hdr.writeInt32LE(final.length, h.namePos + shift); hdr.writeInt32LE(nameoffNew, h.namePos + shift + 4);
  const npos = h.tail + 100 + shift;
  for (let p = h.softPos + shift; p + 4 <= nameoffNew; p += 4) {
    const v = hdr.readInt32LE(p);
    if (p === npos && v === oldCnt) hdr.writeInt32LE(final.length, p);
    else if (p !== npos && oldEnd <= v && v < oldHdr) hdr.writeInt32LE(v + shift - deltaNames, p);
  }
  const body = Buffer.from(b.subarray(oldEnd, oldHdr));
  for (let i = 0; i < h.impcnt; i++) { const o = h.impoff - oldEnd + i * 32; for (const fo of [0, 8, 20]) body.writeInt32LE(remap[body.readInt32LE(o + fo)], o + fo); }
  for (let i = 0; i < h.expcnt; i++) { const o = h.expoff - oldEnd + i * 96; body.writeInt32LE(remap[body.readInt32LE(o + 16)], o + 16); }
  const used = hdr.length + nb.length + body.length;
  if (used > oldHdr) throw new Error('the new header does not fit');
  return Buffer.concat([hdr, nb, body, Buffer.alloc(oldHdr - used)]);
}

// ------------------------------------------------------------------ the cue files
const GAME = '/Game/Marvel/Characters/';
/** the name of the kept copy of the original cue: ..._BP -> ..._BQ (same length, so the header never grows) */
const toBq = n => /BP$/.test(n) ? n.replace(/BP$/, 'BQ') : n.slice(0, -1) + String.fromCharCode(n.charCodeAt(n.length - 1) + 1);
/**
 * the cue's key within its hero = its name without what differs from skin to skin: a 3-digit skin token (Cue_Weapon_Loop_101402_501_BP -> ..._101402_BP) and a hero+skin ID
 * (Cue_Weapon_Loop_1045101_BP and ..._1045800_BP are the same cue). Any file in Cues/WeaponCue counts, whatever the hero's cues are called.
 */
const keyOfCue = (stem, char) => stem.split('_').filter(t => !/^\d{3}$/.test(t)).map(t => /^\d{7}$/.test(t) && t.startsWith(char) ? 'HS' : t).join('_');
const cueDir = (root, char, skin) => path.join(root, 'Marvel', 'Content', 'Marvel', 'Characters', char, char + skin, 'Cues', 'WeaponCue');
function listCues(root, char, skin) {
  const d = cueDir(root, char, skin), out = [];
  let es = []; try { es = fs.readdirSync(d); } catch { return out; }
  for (const f of es.sort()) {
    if (!/\.uasset$/i.test(f)) continue; const stem = f.slice(0, -7);
    if (fs.existsSync(path.join(d, stem + '.uexp'))) out.push({ stem, key: keyOfCue(stem, char), file: path.join(d, f) });
  }
  return out;
}
/** whole-token replacement of one short name inside a longer one (X, X_C, Default__X_C, X_GEN_VARIABLE) */
const swapTok = (n, from, to) => { const i = n.indexOf(from); if (i < 0) return n; const e = i + from.length; const okL = i === 0 || !/[A-Za-z0-9]/.test(n[i - 1]), okR = e === n.length || !/[A-Za-z0-9]/.test(n[e]); return okL && okR ? n.slice(0, i) + to + n.slice(e) : n; };
const rd = f => fs.readFileSync(f);
function put(out, char, skin, stem, uasset, uexpSrc) {
  const d = cueDir(out, char, skin); fs.mkdirSync(d, { recursive: true });
  fs.writeFileSync(path.join(d, stem + '.uasset'), uasset); fs.copyFileSync(uexpSrc, path.join(d, stem + '.uexp'));
}

/**
 * vanilla: extraction folder holding the skins' Cues/WeaponCue files; out: the mod folder being built.
 * Skin S's weapon cues replace those of skin D (the skin being replaced; '001' = the default). Returns { n }.
 *
 * A skin's cue usually BUILDS ON the cue it replaces (its parent class is the default skin's cue), directly or through another skin's cue. When the default's cue
 * becomes the new skin's cue that parent must not be the cue itself (a class that is its own ancestor crashes the game), so the original default cue is kept:
 *   - under a BQ name, when every cue that builds on it has a different short name (the same trick as the Blueprints' BQ copies);
 *   - under the same short name in a sibling folder (Cues/WeaponCve), when one of them has the SAME short name as the cue it builds on - the package
 *     file stores one name for both, so only the package path can tell them apart. The path keeps its length, so the header does not change size.
 * Every other cue that builds on the default's is pointed at the kept original, so no other skin's weapon changes.
 */
const MOVED = 'WeaponCve';                                                      // same length as WeaponCue, sorts after it
const movedPkg = p => p.replace('/Cues/WeaponCue/', '/Cues/' + MOVED + '/');
/** the package path (or an object path below it) with `from` replaced by `to` */
const swapPath = (n, from, to) => n === from ? to : n.startsWith(from + '.') ? to + n.slice(from.length) : n;
function putAt(out, char, skin, dirName, stem, uasset, uexpSrc) {
  const d = path.join(out, 'Marvel', 'Content', 'Marvel', 'Characters', char, char + skin, 'Cues', dirName); fs.mkdirSync(d, { recursive: true });
  fs.writeFileSync(path.join(d, stem + '.uasset'), uasset); fs.copyFileSync(uexpSrc, path.join(d, stem + '.uexp'));
}

function swapWeaponCues({ vanilla, out, char, S, D, log = () => { } }) {
  const sc = listCues(vanilla, char, S), dc = listCues(vanilla, char, D);
  if (!dc.length) { log(`Weapon cues: skin ${D} has none of its own - nothing to change`, 'dim'); return { n: 0 }; }
  if (!sc.length) { log(`Weapon cues: skin ${S} has no weapon cue of its own - the weapon of skin ${D} stays as the game has it`, 'dim'); return { n: 0 }; }
  const pairs = [];
  for (const s of sc) { const d = dc.find(x => x.key === s.key) || (sc.length === 1 && dc.length === 1 ? dc[0] : null); if (d) pairs.push([s, d]); else log(`Weapon cues: ${s.stem} has no counterpart in skin ${D} - left out`, 'dim'); }
  const pkgOf = (skin, stem) => `${GAME}${char}/${char}${skin}/Cues/WeaponCue/${stem}`;

  // every cue of the other skins that builds directly on one of the replaced skin's cues
  const dPkgs = new Map(dc.map(d => [pkgOf(D, d.stem), d]));
  const refs = [];
  let skins = []; try { skins = fs.readdirSync(path.join(vanilla, 'Marvel', 'Content', 'Marvel', 'Characters', char)).filter(x => /^\d{7}$/.test(x)).map(x => x.slice(4)); } catch { }
  for (const t of skins) {
    if (t === D || t === S) continue;
    for (const c of listCues(vanilla, char, t)) {
      try { const nm = parse(rd(c.file)).names; for (const [pk, d] of dPkgs) if (nm.includes(pk)) { refs.push({ skin: t, cue: c, d }); break; } }
      catch (e) { log(`Weapon cues: skin ${t} ${c.stem} could not be read (${e.message})`, 'warn'); }
    }
  }

  let n = 0, kept = 0;
  for (const [s, d] of pairs) {
    try {
      const sb = rd(s.file), sp = parse(sb), sPkg = pkgOf(S, s.stem), dPkg = pkgOf(D, d.stem), mvPkg = movedPkg(dPkg);
      const inherits = sp.names.includes(dPkg);                              // the new skin's cue builds on the cue that is being replaced
      const kids = refs.filter(r => r.d === d);                              // other skins' cues that build on it
      const same = (inherits && s.stem === d.stem) || kids.some(r => r.cue.stem === d.stem);
      const keep = inherits || kids.length > 0;
      const dBq = toBq(d.stem);
      // the tag the game fires: the new skin's cue may carry another one than the replaced skin's cue answers to
      const dp = parse(rd(d.file)), tagsD = dp.names.filter(x => /^GameplayCue\./.test(x)), tagsS = sp.names.filter(x => /^GameplayCue\./.test(x));
      const tagMap = new Map(); const freeS = tagsS.filter(x => !tagsD.includes(x)), freeD = tagsD.filter(x => !tagsS.includes(x));
      if (freeS.length === 1 && freeD.length === 1) tagMap.set(freeS[0], freeD[0]);
      else if (freeS.length || freeD.length) log(`Weapon cues: ${s.stem}: tag names differ (${freeS.join(', ') || '-'} / ${freeD.join(', ') || '-'}) - kept as the new skin has them`, 'warn');
      // where the original replaced cue lives on, as the package path / short name the cues that build on it must use
      const origPkg = same ? mvPkg : pkgOf(D, dBq), origTok = same ? d.stem : dBq;
      const f = nm => {
        const sw = swapPath(nm, sPkg, dPkg); if (sw !== nm) return sw;
        if (keep && swapPath(nm, dPkg, origPkg) !== nm) return swapPath(nm, dPkg, origPkg);
        if (tagMap.has(nm)) return tagMap.get(nm);
        if (keep && !same && nm.includes(d.stem)) return swapTok(nm, d.stem, origTok);
        return nm.includes(s.stem) ? swapTok(nm, s.stem, d.stem) : nm;
      };
      const nb = rewriteAsset(sb, f, f); if (!nb) continue;
      if (keep) {                                                             // the original replaced cue stays, so what builds on it keeps its weapon
        const db = rd(d.file);
        const g = nm => swapPath(nm, dPkg, origPkg) !== nm ? swapPath(nm, dPkg, origPkg) : (same ? nm : swapTok(nm, d.stem, dBq));
        const dbq = rewriteAsset(db, g, g);
        if (dbq) { if (same) putAt(out, char, D, MOVED, d.stem, dbq, d.file.slice(0, -7) + '.uexp'); else put(out, char, D, dBq, dbq, d.file.slice(0, -7) + '.uexp'); }
        if (inherits) {                                                       // the new skin's own package builds on it too: it follows the original as well. Left alone it would build on the copy of itself that now sits in the replaced slot, and the game reads its properties wrongly (crash: Bad export index)
          try { const h = nm => swapPath(nm, dPkg, origPkg) !== nm ? swapPath(nm, dPkg, origPkg) : (same ? nm : swapTok(nm, d.stem, dBq)); const rb = rewriteAsset(sb, h, h); if (rb) put(out, char, S, s.stem, rb, s.file.slice(0, -7) + '.uexp'); }
          catch (e) { log(`Weapon cues: skin ${S} ${s.stem} could not be re-pointed (${e.message})`, 'warn'); }
        }
        for (const r of kids) {                                               // every other skin's cue that builds on it follows the original
          try {
            const cb = rd(r.cue.file);
            const h = nm => swapPath(nm, dPkg, origPkg) !== nm ? swapPath(nm, dPkg, origPkg) : (same ? nm : swapTok(nm, d.stem, dBq));
            const rb = rewriteAsset(cb, h, h); if (rb) { put(out, char, r.skin, r.cue.stem, rb, r.cue.file.slice(0, -7) + '.uexp'); kept++; }
          } catch (e) { log(`Weapon cues: skin ${r.skin} ${r.cue.stem} could not be re-pointed (${e.message})`, 'warn'); }
        }
      }
      put(out, char, D, d.stem, nb, s.file.slice(0, -7) + '.uexp'); n++;
      log(`Weapon cues: ${d.stem} <- skin ${S} (${s.stem})${keep ? ', original kept as ' + (same ? MOVED + '/' + d.stem : dBq) : ''}${tagMap.size ? ', tag ' + [...tagMap][0].join(' -> ') : ''}`, 'ok');
    } catch (e) { log(`Weapon cues: ${s.stem} could not be copied (${e.message}) - the weapon of skin ${D} stays as the game has it`, 'warn'); }
  }
  if (kept) log(`Weapon cues: ${kept} cue(s) of other skins now build on the original ${D === '001' ? 'default ' : ''}cue`, 'dim');
  return { n };
}

module.exports = { parse, rewriteAsset, swapWeaponCues, listCues, keyOfCue };
