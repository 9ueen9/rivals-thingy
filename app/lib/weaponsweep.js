'use strict';
/**
 * Weapon sweep: what the game has, per hero, around the weapon in hand. rivals-cli lists every cue / weapon package of the game (asset list game --filter /Cues/ and /Weapons/),
 * the weapon cue files read into the cache add who builds on whom. The text is written once per game version to MRSwapperData/weapon-sweep.txt so it can be looked at (or sent)
 * without testing hero by hero: which heroes have Cues/WeaponCue at all, which have other cue folders only, and where cues share a short name with the cue they build on or loop.
 */
const fs = require('fs'), path = require('path');
const { parse, keyOfCue, listCues } = require('./cuecopy');

const SWEEP_VERSION = 2;
const RX = /\/Characters\/(\d{4})\/(\d{4})(\d{3})\/(.+)$/;
const GAME = '/Game/Marvel/Characters/';

/** the packages of a list that sit in a hero's skin folder: { hero, skin, rest } (rest = what follows the skin folder, without the extension) */
function entries(list) {
  const seen = new Set(), out = [];
  for (let p of list || []) {
    if (typeof p !== 'string') continue; p = p.replace(/\\/g, '/').replace(/\.(uasset|uexp|ubulk|umap)$/i, '');
    const m = RX.exec(p); if (!m || m[1] !== m[2]) continue;
    const k = m[1] + '/' + m[3] + '/' + m[4]; if (seen.has(k)) continue; seen.add(k); out.push({ hero: m[1], skin: m[3], rest: m[4] });
  }
  return out;
}
const num = (a, b) => a < b ? -1 : a > b ? 1 : 0;
const inc = (m, k, n = 1) => m.set(k, (m.get(k) || 0) + n);

/** who builds on whom among the weapon cue files of one hero (read from the extracted files): [{ skin, stem, parent: {skin, stem} | null, same, loop }] */
function chains(vanilla, hero) {
  const root = path.join(vanilla, 'Marvel', 'Content', 'Marvel', 'Characters', hero);
  let skins = []; try { skins = fs.readdirSync(root).filter(x => /^\d{7}$/.test(x) && x.startsWith(hero)).map(x => x.slice(4)).sort(num); } catch { return []; }
  const all = []; for (const s of skins) for (const c of listCues(vanilla, hero, s)) all.push({ skin: s, stem: c.stem, file: c.file });
  const byPkg = new Map(all.map(c => [`${GAME}${hero}/${hero}${c.skin}/Cues/WeaponCue/${c.stem}`, c]));
  for (const c of all) {
    c.parent = null; let names = []; try { names = parse(fs.readFileSync(c.file)).names; } catch (e) { c.error = e.message; continue; }
    const me = `${GAME}${hero}/${hero}${c.skin}/Cues/WeaponCue/${c.stem}`;
    for (const n of names) { if (n !== me && byPkg.has(n)) { c.parent = byPkg.get(n); break; } }
    c.same = !!c.parent && c.parent.stem === c.stem;
  }
  for (const c of all) { const seen = new Set([c]); let p = c.parent; c.loop = false; while (p) { if (seen.has(p)) { c.loop = true; break; } seen.add(p); p = p.parent; } }
  return all;
}

/** the report text. cues / weapons: the package lists from rivals-cli; vanilla: the cache folder with the weapon cue files (may be missing) */
function build({ cues, weapons, vanilla, version }) {
  const heroes = new Map();                                              // hero -> { folders: Map(folder -> count), skins: Map(skin -> Map(folder -> stems[])), weapons: Map(skin -> n) }
  const H = h => { if (!heroes.has(h)) heroes.set(h, { folders: new Map(), skins: new Map(), weapons: new Map() }); return heroes.get(h); };
  for (const e of entries(cues)) {
    const m = /^Cues\/(.+)\/([^/]+)$/.exec(e.rest); if (!m) continue; const h = H(e.hero);
    inc(h.folders, m[1]); if (!h.skins.has(e.skin)) h.skins.set(e.skin, new Map()); const f = h.skins.get(e.skin); if (!f.has(m[1])) f.set(m[1], []); f.get(m[1]).push(m[2]);
  }
  for (const e of entries(weapons)) { if (/^Weapons\//i.test(e.rest)) inc(H(e.hero).weapons, e.skin); }
  const ids = [...heroes.keys()].sort(num);
  const withW = ids.filter(h => heroes.get(h).folders.has('WeaponCue')), without = ids.filter(h => !heroes.get(h).folders.has('WeaponCue'));
  const L = [];
  L.push(`Rivals Mods Suite weapon sweep${version ? ' (' + version + ')' : ''}`);
  L.push(`Heroes with cue packages in the game: ${ids.length}; with Cues/WeaponCue: ${withW.length}`);
  L.push(`Heroes without Cues/WeaponCue (the weapon cue step has nothing to copy for them): ${without.length ? without.map(h => `${h} (${[...heroes.get(h).folders].sort((a, b) => num(a[0], b[0])).map(([f, n]) => f + ' ' + n).join(', ') || 'no cues'})`).join(', ') : 'none'}`);
  let flagged = 0;
  for (const h of ids) {
    const d = heroes.get(h), L2 = [];
    L2.push(`Cue folders: ${[...d.folders].sort((a, b) => num(a[0], b[0])).map(([f, n]) => f + ' ' + n).join(', ')}`);
    const wp = [...d.weapons].sort((a, b) => num(a[0], b[0])); if (wp.length) L2.push(`Weapons folder: ${wp.reduce((s, x) => s + x[1], 0)} package(s) in skin(s) ${wp.map(x => x[0]).join(', ')}`);
    const skins = [...d.skins.keys()].sort(num);
    const wc = skins.filter(s => d.skins.get(s).has('WeaponCue'));
    if (wc.length) {
      L2.push('WeaponCue per skin:');
      for (const s of wc) L2.push(`  ${s}: ${d.skins.get(s).get('WeaponCue').slice().sort(num).join(', ')}`);
      const keys = s => new Set(((d.skins.get(s) || new Map()).get('WeaponCue') || []).map(x => keyOfCue(x, h)));
      const base = keys('001'); if (!base.size) L2.push('  ! skin 001 has no weapon cue of its own: a swap onto the default skin changes nothing here');
      for (const s of wc) { if (s === '001' || !base.size) continue; const miss = [...keys(s)].filter(k => !base.has(k)); if (miss.length) L2.push(`  ! skin ${s}: no counterpart in skin 001 for ${miss.join(', ')}`); }
      if (vanilla) {
        const ch = chains(vanilla, h);
        if (ch.length) {
          L2.push('Builds on (read from the game files):');
          for (const c of ch) L2.push(`  ${c.skin} ${c.stem} ${c.error ? '! could not be read: ' + c.error : c.parent ? '-> ' + c.parent.skin + ' ' + c.parent.stem + (c.same ? '  ! same short name as the cue it builds on' : '') + (c.loop ? '  ! builds on itself' : '') : '(no parent cue)'}`);
          const lost = wc.filter(s => !ch.some(c => c.skin === s)); if (lost.length) L2.push(`  (not read: skin(s) ${lost.join(', ')})`);
        } else L2.push('Builds on: weapon cue files not read yet');
      }
    }
    const other = [];                                                      // cue folders named like a weapon that the weapon cue step does not touch (e.g. Weapon, Weapons, 1011/WeaponCue)
    for (const s of skins) for (const [f, stems] of [...d.skins.get(s)].sort((a, b) => num(a[0], b[0]))) if (f !== 'WeaponCue' && /weapon/i.test(f)) other.push(`  ${f} (skin ${s}): ${stems.slice().sort(num).join(', ')}`);
    if (other.length) { L2.push('Other cue folders with "weapon" in the name (not copied by the weapon cue step):'); L2.push(...other); }
    if (L2.some(x => x.includes('!'))) flagged++;
    L.push(''); L.push(`== Hero ${h} ==`); L.push(...L2);
  }
  L.push(''); L.push(`Flagged heroes (a line with "!"): ${flagged}`);
  return L.join('\n') + '\n';
}

/** ask rivals-cli for the packages and write the report. -> the file, or '' when the game listed nothing */
async function write({ cli, vanilla, file, version }) {
  const list = async f => { const r = await cli.run(['asset', 'list', 'game', '--filter', f], { json: true }); const l = r.docs.find(Array.isArray); if (!l) throw new Error('rivals-cli returned no list for ' + f + ': ' + (r.error || 'no result')); return l; };
  const cues = await list('/Cues/'); if (!cues.length) return '';
  const weapons = await list('/Weapons/');
  fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, build({ cues, weapons, vanilla, version }));
  return file;
}

/** once per game version (the cache stamp remembers it): write MRSwapperData/weapon-sweep.txt next to the cache. -> the file when it was written now, else '' */
async function ensure({ cli, cache, version, log = () => { } }) {
  const st = cache.readStamp(); if (!st || !st.cues) return '';                // the weapon cue files are read first
  const file = path.join(path.dirname(cache.dir), 'weapon-sweep.txt');
  if (st.sweep === SWEEP_VERSION && fs.existsSync(file)) return '';
  const f = await write({ cli, vanilla: cache.dir, file, version }); if (!f) return '';
  const st2 = cache.readStamp() || st; st2.sweep = SWEEP_VERSION; cache.writeStamp(st2);
  log(`Weapon sweep: the game's cue and weapon files are listed in ${f}`, 'dim');
  return f;
}

module.exports = { SWEEP_VERSION, entries, chains, build, write, ensure };
