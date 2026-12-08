
'use strict';
/* The game's mappings file (.usmap). It changes with every game build, and rivals-cli cannot read the game's packages without the right one
   (after an update the Niagara effects, for one, stop parsing). The newest one is taken from github.com/SpaceDepot/rivals-depot/usmap, like the hero list. */
const fs = require('fs');
const path = require('path');
const API = 'https://api.github.com/repos/SpaceDepot/rivals-depot/contents/usmap';

/** build number in a file name: 5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap -> 4042190 (0 when there is none) */
const buildOf = n => { const m = /(?:^|[^0-9])5\.3\.2-?(\d{6,8})/.exec(String(n)); return m ? +m[1] : 0; };
/** the newest of a list of file names: highest build, a plain one before a "+PY" copy of the same build, never a "PY_" file */
function newest(names, skip) {
  const ok = names.filter(n => /\.usmap$/i.test(n) && !/^PY_/i.test(n) && buildOf(n) && !(skip && skip.has(n)));
  ok.sort((a, b) => buildOf(b) - buildOf(a) || (/\+PY/i.test(a) ? 1 : 0) - (/\+PY/i.test(b) ? 1 : 0) || a.localeCompare(b));
  return ok[0] || '';
}
/** the newest usmap file (full path) in a folder, '' if none */
function newestIn(dir, skip) { try { const n = newest(fs.readdirSync(dir), skip); return n ? path.join(dir, n) : ''; } catch { return ''; } }
/** the name a downloaded file is saved under */
const saveName = n => String(n).replace(/[^A-Za-z0-9._+\-]/g, '_');
/** a usmap starts with the magic 0x30C4 (bytes C4 30) */
const looksValid = buf => buf && buf.length > 100000 && buf[0] === 0xC4 && buf[1] === 0x30;

/** fetch is net.fetch (or any fetch). -> { ok, name, build, fresh } | { error } */
async function update(dir, fetch, skip) {
  try {
    const res = await fetch(API, { signal: AbortSignal.timeout(10000), headers: { Accept: 'application/vnd.github+json' } });
    if (!res.ok) throw new Error('GitHub answered HTTP ' + res.status + (res.status === 403 ? ' (too many requests from this connection - try again in an hour)' : ''));
    const list = await res.json(); const names = list.filter(f => f.type === 'file').map(f => f.name), best = newest(names, skip);
    if (!best) throw new Error(`no usable mappings file in the list (${names.length} file(s): ${names.slice(0, 4).join(', ')})`);
    const dest = path.join(dir, saveName(best));
    if (fs.existsSync(dest) && fs.statSync(dest).size > 100000) return { ok: true, name: best, build: buildOf(best), fresh: false, listed: names.length };
    const f = list.find(x => x.name === best);
    const dl = await fetch(f.download_url, { signal: AbortSignal.timeout(60000) });
    if (!dl.ok) throw new Error('download HTTP ' + dl.status);
    const buf = Buffer.from(await dl.arrayBuffer());
    if (!looksValid(buf)) throw new Error('the downloaded file is not a mappings file');
    const fixed = clean(buf); const out = fixed || buf;
    fs.mkdirSync(dir, { recursive: true }); fs.writeFileSync(dest + '.part', out); fs.renameSync(dest + '.part', dest);
    return { ok: true, name: best, build: buildOf(best), fresh: true, listed: names.length };
  } catch (e) { return { error: String(e && e.message || e) }; }
}
const zlib = require('zlib');
const KNOWN_EXT = ['CEXT', 'PPTH', 'EATR', 'ENVP'];
/** Newer dumps end with an extra block ("GPKG") that rivals-cli 0.16 does not know and refuses the whole file for
    ("parse usmap: ext [47, 50, 4B, 47]"). Nothing it needs is in that block, so it is cut off: the body is unpacked, cut after the last
    known extension and packed again. -> a Buffer to use instead, or null when the file needs no change / cannot be handled here. */
function clean(buf) {
  try {
    if (typeof zlib.zstdDecompressSync !== 'function' || !looksValid(buf) || buf.length < 100000) return null;
    let p = 3; if (buf.readInt32LE(p)) return null; p += 4;      // only the plain header (no embedded version block) is handled
    const comp = buf[p]; if (comp !== 3) return null;
    const csz = buf.readUInt32LE(p + 1), dsz = buf.readUInt32LE(p + 5), head = buf.subarray(0, p), body = zlib.zstdDecompressSync(buf.subarray(p + 9, p + 9 + csz));
    if (body.length !== dsz) return null;
    const i = body.lastIndexOf('CEXT'); if (i < 0 || i + 9 >= body.length) return null;
    const tag = body.subarray(i + 9, i + 13).toString('latin1');
    if (KNOWN_EXT.includes(tag)) return null;                      // nothing unknown after it
    const cut = Buffer.from(body.subarray(0, i + 9)); cut.writeUInt32LE(0, i + 5);      // the extension count says 0: the block that was cut off is not announced any more
    const packed = zlib.zstdCompressSync(cut), hdr = Buffer.alloc(9);
    hdr[0] = 3; hdr.writeUInt32LE(packed.length, 1); hdr.writeUInt32LE(cut.length, 5);
    return Buffer.concat([head, hdr, packed]);
  } catch { return null; }
}
module.exports = { clean, buildOf, newest, newestIn, looksValid, update, saveName };
