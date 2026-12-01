'use strict';
/**
 * No Shake wins over Skin Swap. The swapper's loose output is checked against the packages the installed No Shake mod
 * changes (noshake-manifest.json, written by every successful No Shake build); a package both would ship is removed from
 * the swap output, so the game cannot load the swap's copy over the no-shake one. Only the swap's copy goes - the
 * game's own files and the No Shake mod are never touched.
 */
const fs = require('fs');
const path = require('path');

const norm = p => String(p).replace(/\\/g, '/');
const keyOfFile = f => { const n = norm(f).replace(/\.(uasset|uexp|umap|ubulk|uptnl)$/i, ''); const m = /(Marvel\/(?:Content|Plugins)\/.*)$/i.exec(n); return m ? m[1].toLowerCase() : null; };
const walk = (d, o = []) => { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; };
function removeEmptyDirs(d, root) { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return; } for (const e of es) if (e.isDirectory()) removeEmptyDirs(path.join(d, e.name), root); try { if (d !== root && !fs.readdirSync(d).length) fs.rmdirSync(d); } catch {} }

/** -> { removed:[package keys], files } ; keys = Set/array of lower-case package keys (no extension) */
function pruneOverlap(outDir, keys) {
  const set = keys instanceof Set ? keys : new Set(keys || []); const res = { removed: [], files: 0 };
  if (!set.size) return res;
  const hit = new Set();
  for (const f of walk(outDir)) { const k = keyOfFile(f); if (k && set.has(k)) { try { fs.rmSync(f); res.files++; hit.add(k); } catch {} } }
  res.removed = [...hit].sort(); removeEmptyDirs(outDir, outDir);
  return res;
}
function readManifest(file) { try { const j = JSON.parse(fs.readFileSync(file, 'utf8')); return Array.isArray(j.keys) ? j.keys : []; } catch { return []; } }


/** Skin Swap's sound choice per hero, read by No Shake so a montage it replaces keeps the swapped sounds.
 *  entry = { char, sfx, target, name } to set (one entry per hero; the newest build wins), or { char, clear:true } / { removeName } to drop. */
function recordSwapSfx(file, entry) {
  let j = { entries: [] }; try { const r = JSON.parse(fs.readFileSync(file, 'utf8')); if (Array.isArray(r.entries)) j = r; } catch {}
  if (entry.removeName) j.entries = j.entries.filter(e => e.name !== entry.removeName);
  else { j.entries = j.entries.filter(e => e.char !== entry.char); if (!entry.clear) j.entries.push({ char: entry.char, sfx: entry.sfx, target: entry.target, name: entry.name, at: new Date().toISOString() }); }
  try { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(j, null, 1)); } catch {}
}

module.exports = { pruneOverlap, readManifest, keyOfFile, recordSwapSfx };
