'use strict';
/**
 * Takes the files the swap engine needs straight out of the game with rivals-cli, so nobody has to extract a
 * "vanilla folder" by hand any more.
 *
 *   mods extract <game container .utoc> --out <cache> --filter <text> [--filter ...] --json
 *
 * turns the packages of one game container back into loose .uasset/.uexp files (the same thing the Rivals Toolkit
 * does when you extract a container). The engine (mrswap.py) then reads that cache exactly as it used to read the
 * vanilla folder.
 *
 *   base pass   every hero's Blueprints (<hero><skin>_ChildBP / _ShowBP / _LikeBP) and sound tables (_SoundTable,
 *               which also catches the Punisher's _GAS_SoundTable). Small, done once per game version.
 *   hero pass   one hero's default-skin Animations + Weapons (the sound notifies live there). Bigger, so it only runs
 *               when that hero is opened or built.
 *
 * The cache is thrown away when the game's container files change (game update), so the next scan reads the new files.
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { keyOf } = require('./paths');

const EXTRACT_VERSION = 2;                                   // bump to invalidate every existing cache
// some heroes name a Blueprint differently (Human Torch 1017001_ChildActor_BP; Deadpool 1057001_ChildBP_Vanguard, which '_ChildBP' also matches)
const BASE_FILTERS = ['_ChildBP', '_ShowBP', '_LikeBP', '_ChildActor_BP', '_ShowActor_BP', '_LikeActor_BP', '_SoundTable'];
const CHILD_BP = /^\d{7}_Child(?:BP|Actor_BP)$/i;
const heroFilters = c => [`/Characters/${c}/${c}001/Animations/`, `/Characters/${c}/${c}001/Weapons/`];

/** containers that never hold hero files (maps, UI, VFX, movies, shaders, audio banks, localisation...) */
const SKIP_CONTAINER = /^pakchunk(Common|Env|HQ|Locres|Map\d*|Movies|ShaderAsset|UI|VFX|Wwise)(-|_|$)/i;

const paksDir = gameRoot => path.join(gameRoot, 'MarvelGame', 'Marvel', 'Content', 'Paks');

/** natural ordering: pakchunk0-Windows < pakchunk0-Windows_1_P < pakchunk0-Windows_2_P < pakchunk10-Windows */
function naturalCompare(a, b) {
  const ta = a.toLowerCase().match(/\d+|\D+/g) || [], tb = b.toLowerCase().match(/\d+|\D+/g) || [];
  for (let i = 0; i < Math.min(ta.length, tb.length); i++) {
    if (ta[i] === tb[i]) continue;
    const na = /^\d/.test(ta[i]), nb = /^\d/.test(tb[i]);
    if (na && nb) return +ta[i] - +tb[i];
    return ta[i] < tb[i] ? -1 : 1;
  }
  return ta.length - tb.length;
}

/** The game's own IoStore containers (not ~mods), oldest first: when two hold the same package the later one wins. */
function listContainers(gameRoot, includeAll) {
  const dir = paksDir(gameRoot); let names = [];
  try { names = fs.readdirSync(dir); } catch { return []; }
  return names.filter(n => /\.utoc$/i.test(n) && !/^global\./i.test(n) && (includeAll || !SKIP_CONTAINER.test(n))).sort(naturalCompare).map(n => {
    const utoc = path.join(dir, n); let st = null; try { st = fs.statSync(utoc); } catch {}
    return { name: n.replace(/\.utoc$/i, ''), utoc, size: st ? st.size : 0, mtimeMs: st ? Math.round(st.mtimeMs) : 0 };
  });
}

const signature = containers => crypto.createHash('sha1').update(EXTRACT_VERSION + '|' + containers.map(c => `${c.name}:${c.size}`).join('|')).digest('hex');

class GameCache {
  /** dir = cache folder; stampFile lives inside it. */
  constructor(dir) { this.dir = dir; this.stampFile = path.join(dir, '.mrswapper-stamp.json'); }
  readStamp() { try { return JSON.parse(fs.readFileSync(this.stampFile, 'utf8')); } catch { return null; } }
  writeStamp(st) { fs.mkdirSync(this.dir, { recursive: true }); fs.writeFileSync(this.stampFile, JSON.stringify(st)); }
  clear() { try { fs.rmSync(this.dir, { recursive: true, force: true }); } catch {} }
}

/**
 * Runs `mods extract` on every game container in order with the given filters.
 *   -> { containers, extracted, errors:[string], failedContainers:[{name, reason}], overwritten }
 */
async function extractPass({ cli, containers, out, filters, emit, cancelled, label, jobs = 1 }) {
  const log = (line, level = '') => emit({ type: 'log', line, level });
  const res = { containers: containers.length, extracted: 0, errors: [], failedContainers: [], overwritten: 0 };
  const seen = new Set(); const filterArgs = filters.flatMap(f => ['--filter', f]);
  fs.mkdirSync(out, { recursive: true });
  // what one container gave: folds its result into `res` (same bookkeeping serial and parallel)
  const take = (c, r) => {
    const doc = r.docs.find(d => d && !Array.isArray(d) && Array.isArray(d.extracted));
    if (!doc && /No matching packages/i.test(r.error || r.out || '')) return;    // nothing of ours in this container
    if (!doc) { res.failedContainers.push({ name: c.name, reason: r.error || 'no result' }); log(`${c.name}: ${r.error || 'no result'}`, 'dim'); return; }
    for (const p of doc.extracted) { const k = keyOf(p); if (seen.has(k)) res.overwritten++; else seen.add(k); }
    res.extracted += doc.extracted.length;
    for (const e of doc.errors || []) res.errors.push(`${c.name}: ${e}`);
    if (doc.extracted.length) log(`${c.name}: ${doc.extracted.filter(p => /\.uasset$/i.test(p)).length} package(s)`, 'dim');
  };
  if (jobs > 1 && containers.length > 1) return extractParallel({ cli, containers, out, filterArgs, emit, cancelled, label, jobs, res, take });
  for (let i = 0; i < containers.length; i++) {
    if (cancelled()) { res.cancelled = true; return res; }
    const c = containers[i];
    emit({ type: 'progress', done: i, total: containers.length, label: `${label}: ${c.name}` });
    take(c, await cli.run(['mods', 'extract', c.utoc, '--out', out, ...filterArgs], { json: true }));
  }
  emit({ type: 'progress', done: containers.length, total: containers.length, label });
  return res;
}

/** `jobs` workers run fn(i) for i in 0..count-1, in order of start; stops starting new ones once stop() is true */
async function pool(jobs, count, fn, stop) {
  let next = 0;
  const worker = async () => { while (next < count && !(stop && stop())) await fn(next++); };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(jobs, count)) }, worker));
}

/**
 * Same result as the serial pass, several containers at once: each container extracts into its own folder, then the folders are merged
 * into `out` in container order, so when two containers hold a package the later (newer) one still wins.
 */
async function extractParallel({ cli, containers, out, filterArgs, emit, cancelled, label, jobs, res, take }) {
  const partOf = i => path.join(out, '.part-' + i);
  const rmParts = () => { try { for (const n of fs.readdirSync(out)) if (/^\.part-\d+$/.test(n)) fs.rmSync(path.join(out, n), { recursive: true, force: true }); } catch {} };
  rmParts();
  const results = new Array(containers.length); let done = 0;
  emit({ type: 'progress', done: 0, total: containers.length, label: `${label}: ${jobs} containers at once` });
  await pool(jobs, containers.length, async i => {
    const c = containers[i];
    results[i] = await cli.run(['mods', 'extract', c.utoc, '--out', partOf(i), ...filterArgs], { json: true });
    emit({ type: 'progress', done: ++done, total: containers.length, label: `${label}: ${c.name}` });
  }, cancelled);
  if (cancelled()) { rmParts(); res.cancelled = true; return res; }
  for (let i = 0; i < containers.length; i++) {
    take(containers[i], results[i]);
    const part = partOf(i);
    for (const f of walkFiles(part)) {
      const dest = path.join(out, path.relative(part, f)); fs.mkdirSync(path.dirname(dest), { recursive: true });
      try { fs.renameSync(f, dest); } catch { fs.copyFileSync(f, dest); fs.rmSync(f, { force: true }); }
    }
    fs.rmSync(part, { recursive: true, force: true });
  }
  emit({ type: 'progress', done: containers.length, total: containers.length, label });
  return res;
}

/**
 * Makes sure the cache holds every hero's Blueprints and sound tables for the game's current files.
 * ctx = { cli, gameRoot, cache:GameCache, emit, cancelled, force }  ->  { containers, fresh, ... }
 */
async function ensureBase(ctx) {
  const { cli, gameRoot, cache, emit, cancelled } = ctx; const log = (line, level = '') => emit({ type: 'log', line, level });
  const containers = listContainers(gameRoot);
  if (!containers.length) throw new Error(`No game containers (*.utoc) found in ${paksDir(gameRoot)}. Check the game folder in Settings.`);
  const sig = signature(containers); const st = cache.readStamp();
  if (!st) log(`No saved extraction found in ${cache.dir} - reading the game`, 'dim');
  else if (!st.base) log('The saved extraction was incomplete - reading the game', 'dim');
  if (!ctx.force && st && st.sig === sig && st.base && !st.pruned) { const p = pruneAnimationFolders(cache.dir); st.pruned = 1; cache.writeStamp(st); if (p.freed) log(`Cache clean-up: removed ${p.removed} animation files without sounds, freed ${(p.freed / 1048576).toFixed(0)} MB`, 'ok'); }
  if (!ctx.force && st && st.sig === sig && st.base) { log(`Game files unchanged since the last scan - using the cached extraction (${containers.length} containers)`, 'dim'); return { containers, fresh: false }; }
  if (st && st.sig !== sig) log('The game files changed (update?) - extracting again', 'warn');
  cache.clear();
  log(`Reading hero Blueprints and sound tables from ${containers.length} game container(s) with rivals-cli...`);
  const t0 = Date.now();
  const r = await extractPass({ cli, containers, out: cache.dir, filters: BASE_FILTERS, emit, cancelled, label: 'Extracting', jobs: ctx.jobs });
  if (r.cancelled) { cache.clear(); throw new Error('Cancelled.'); }
  if (r.failedContainers.length === containers.length) {
    cache.clear(); throw new Error('rivals-cli could not read any game container: ' + r.failedContainers[0].reason);
  }
  if (r.failedContainers.length) log(`${r.failedContainers.length} container(s) could not be read (${r.failedContainers.map(f => f.name).join(', ')})`, 'warn');
  if (r.errors.length) { log(`${r.errors.length} package(s) failed to convert, for example: ${r.errors[0]}`, 'warn'); }
  if (!r.extracted) { cache.clear(); throw new Error('rivals-cli read the game containers but found no hero Blueprints. Check the .usmap and game folder in Settings.'); }
  if (r.overwritten) log(`${r.overwritten} package(s) exist in several containers - the newest container's copy was kept`, 'dim');
  log(`Extracted ${r.extracted} file(s) in ${((Date.now() - t0) / 1000).toFixed(1)}s`, 'ok');
  cache.writeStamp({ sig, base: true, pruned: 1, heroes: {}, at: new Date().toISOString() });
  return { containers, fresh: true, result: r };
}

const SOUND_MARK = Buffer.from('AN_Ak');                    // name of the Wwise sound notify classes (AN_AkEvent...)
const walkFiles = (d, o = []) => { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walkFiles(f, o) : o.push(f); } return o; };

/**
 * The engine only reads animation/weapon assets that hold sound notifies. Everything else is deleted, with its .uexp/.ubulk,
 * so the cache stays small (a hero's animations are hundreds of MB, the sound assets a few MB).
 * Returns { kept, removed, freed }.
 */
function keepOnlySoundAssets(dir) {
  const res = { kept: 0, removed: 0, freed: 0 };
  const groups = new Map();
  for (const f of walkFiles(dir)) { const k = f.replace(/\.(uasset|uexp|ubulk|uptnl)$/i, ''); if (k === f) continue; (groups.get(k) || groups.set(k, []).get(k)).push(f); }
  for (const files of groups.values()) {
    const ua = files.find(f => /\.uasset$/i.test(f)); let keep = false;
    try { keep = !!ua && fs.readFileSync(ua).includes(SOUND_MARK); } catch {}
    if (keep) { res.kept++; for (const f of files.filter(f => /\.(ubulk|uptnl)$/i.test(f))) { try { res.freed += fs.statSync(f).size; fs.rmSync(f); } catch {} } continue; }
    for (const f of files) { try { res.freed += fs.statSync(f).size; fs.rmSync(f); res.removed += /\.uasset$/i.test(f) ? 1 : 0; } catch {} }
  }
  return res;
}
/** one-off clean-up of animation/weapon folders extracted by an older version */
function pruneAnimationFolders(cacheDir) {
  const root = path.join(cacheDir, 'Marvel', 'Content', 'Marvel', 'Characters'); const tot = { kept: 0, removed: 0, freed: 0 };
  let heroes = []; try { heroes = fs.readdirSync(root); } catch { return tot; }
  for (const h of heroes) for (const sub of ['Animations', 'Weapons']) {
    const d = path.join(root, h, h + '001', sub); if (!fs.existsSync(d)) continue;
    const r = keepOnlySoundAssets(d); tot.kept += r.kept; tot.removed += r.removed; tot.freed += r.freed;
  }
  return tot;
}

/** True when the cache was made from the game's current container files (no game update since). */
function isFresh(gameRoot, cache) {
  const st = cache.readStamp(); const c = listContainers(gameRoot);
  return !!(st && st.base && c.length && st.sig === signature(c));
}

/** Per-skin assets kept outside the skin's own folder (Characters/Common/<kind>/<hero>/Skins/<skin>/, e.g. Hela's limb / fracture cues) - everything but textures. Idempotent. */
async function ensureCommon(ctx, char) {
  const { cli, gameRoot, cache, emit, cancelled } = ctx; const st = cache.readStamp(); if (!st || !st.base) return;
  if (st.common && st.common[char]) return;
  const containers = listContainers(gameRoot); if (signature(containers) !== st.sig) return;
  const stage = path.join(path.dirname(cache.dir), 'stagec-' + char); fs.rmSync(stage, { recursive: true, force: true });
  const r = await extractPass({ cli, containers, out: stage, filters: [`/Common/`, `/${char}/Skins/`].slice(1), emit, cancelled, label: `Hero ${char} shared`, jobs: ctx.jobs });
  if (r.cancelled) { fs.rmSync(stage, { recursive: true, force: true }); throw new Error('Cancelled.'); }
  for (const f of walkFiles(stage)) {
    const rel = path.relative(stage, f).replace(/\\/g, '/');
    if (!new RegExp(`/Common/[^/]+/${char}/Skins/`, 'i').test('/' + rel) || /\/MergeTexture\//i.test(rel) || /(^|\/)T_[^/]*$/.test(rel) || !/\.(uasset|uexp)$/i.test(rel)) continue;
    const dest = path.join(cache.dir, rel); fs.mkdirSync(path.dirname(dest), { recursive: true }); fs.renameSync(f, dest);
  }
  fs.rmSync(stage, { recursive: true, force: true });
  const st2 = cache.readStamp() || st; st2.common = { ...(st2.common || {}), [char]: true }; cache.writeStamp(st2);
}

/** Animations + Weapons of one hero's default skin (sound notifies). Idempotent. */
async function ensureHero(ctx, char) {
  const r0 = await ensureHeroAnims(ctx, char); try { await ensureCommon(ctx, char); } catch (e) { if (/Cancelled/.test(e.message)) throw e; }
  try { await ensureCues(ctx); } catch (e) { if (/Cancelled/.test(e.message)) throw e; ctx.emit({ type: 'log', line: 'Weapon cues: could not be read from the game (' + (e && e.message || e) + ')', level: 'warn' }); }
  return r0;
}
/** the weapon cue Blueprints of every skin of every hero (a few hundred small files, read once): in a match they show the skin's weapon. 2 = every file of Cues/WeaponCue, not only Cue_Weapon_Loop_* */
const CUES_VERSION = 2;
async function ensureCues(ctx) {
  const { cli, gameRoot, cache, emit, cancelled } = ctx; const st = cache.readStamp(); if (!st || !st.base) return;
  const log = (line, level = '') => emit({ type: 'log', line, level });
  if (st.cues === CUES_VERSION) return;
  const containers = listContainers(gameRoot); if (signature(containers) !== st.sig) { log('Weapon cues: not read - the game files changed since the last scan (press Rescan in Skin Swap)', 'warn'); return; }
  const stage = path.join(path.dirname(cache.dir), 'stagew'); fs.rmSync(stage, { recursive: true, force: true });
  const r = await extractPass({ cli, containers, out: stage, filters: ['/Cues/WeaponCue/'], emit, cancelled, label: 'Weapon cues', jobs: ctx.jobs });
  if (r.cancelled) { fs.rmSync(stage, { recursive: true, force: true }); throw new Error('Cancelled.'); }
  let n = 0;
  for (const f of walkFiles(stage)) {
    const rel = path.relative(stage, f).replace(/\\/g, '/');
    if (!/^Marvel\/Content\/Marvel\/Characters\/\d{4}\/\d{7}\/Cues\/WeaponCue\/[^/]+\.(uasset|uexp)$/i.test(rel)) continue;
    const dest = path.join(cache.dir, rel); fs.mkdirSync(path.dirname(dest), { recursive: true }); fs.renameSync(f, dest); n++;
  }
  fs.rmSync(stage, { recursive: true, force: true });
  log(`Weapon cues read: ${n} file(s)`, 'dim');
  const st2 = cache.readStamp() || st; st2.cues = CUES_VERSION; cache.writeStamp(st2);
}
/**
 * The data files the game finds by a skin's id - <skin>/AnimationDataAssets/*, <skin>_AbilityResTable and the MarvelGAS plugin's <skin>_GAS_AbilityResTable - of every skin of every hero
 * (a few thousand small files, read once). Only read when Skin Swap's "Animation data files" switch is used.
 */
const ANIMDATA_VERSION = 1;
const animDataWanted = rel => /^Marvel\/Content\/Marvel\/Characters\/\d{4}\/\d{7}\/AnimationDataAssets\/.+\.(uasset|uexp)$/i.test(rel)
  || /^Marvel\/(?:Content|Plugins\/[^/]+\/Content)\/Marvel\/Characters\/\d{4}\/(?:[^/]+\/)*\d{7}_(?:GAS_)?AbilityResTable\.(uasset|uexp)$/i.test(rel);
async function ensureAnimData(ctx) {
  const { cli, gameRoot, cache, emit, cancelled } = ctx; const st = cache.readStamp(); if (!st || !st.base) return 0;
  const log = (line, level = '') => emit({ type: 'log', line, level });
  if (st.animdata === ANIMDATA_VERSION) return 0;
  const containers = listContainers(gameRoot); if (signature(containers) !== st.sig) { log('Animation data files: not read - the game files changed since the last scan (press Rescan in Skin Swap)', 'warn'); return 0; }
  log('Reading the animation data files of every skin (walk / hit / aim sets, ability animation tables) from the game...');
  const stage = path.join(path.dirname(cache.dir), 'stagea'); fs.rmSync(stage, { recursive: true, force: true });
  const r = await extractPass({ cli, containers, out: stage, filters: ['/AnimationDataAssets/', '_AbilityResTable'], emit, cancelled, label: 'Animation data', jobs: ctx.jobs });
  if (r.cancelled) { fs.rmSync(stage, { recursive: true, force: true }); throw new Error('Cancelled.'); }
  let n = 0;
  for (const f of walkFiles(stage)) {
    const rel = path.relative(stage, f).replace(/\\/g, '/');
    if (!animDataWanted(rel)) continue;
    const dest = path.join(cache.dir, rel); fs.mkdirSync(path.dirname(dest), { recursive: true }); fs.renameSync(f, dest); if (/\.uasset$/i.test(rel)) n++;
  }
  fs.rmSync(stage, { recursive: true, force: true });
  log(`Animation data files read: ${n} asset(s)`, 'dim');
  const st2 = cache.readStamp() || st; st2.animdata = ANIMDATA_VERSION; cache.writeStamp(st2);
  return n;
}
async function ensureHeroAnims(ctx, char) {
  const { cli, gameRoot, cache, emit, cancelled } = ctx; const log = (line, level = '') => emit({ type: 'log', line, level });
  const st = cache.readStamp(); if (!st || !st.base) throw new Error('Scan the game first.');
  if (st.heroes && st.heroes[char]) return { fresh: false };
  const containers = listContainers(gameRoot);
  if (signature(containers) !== st.sig) throw new Error('The game files changed since the last scan. Press Rescan.');
  log(`Reading hero ${char}'s animations and weapons (sound data) from the game...`);
  const t0 = Date.now();
  const stage = path.join(path.dirname(cache.dir), 'stage-' + char); fs.rmSync(stage, { recursive: true, force: true });
  const r = await extractPass({ cli, containers, out: stage, filters: heroFilters(char), emit, cancelled, label: `Hero ${char}`, jobs: ctx.jobs });
  if (r.cancelled) { fs.rmSync(stage, { recursive: true, force: true }); throw new Error('Cancelled.'); }
  if (r.failedContainers.length === containers.length) throw new Error('rivals-cli could not read any game container: ' + r.failedContainers[0].reason);
  if (r.errors.length) log(`${r.errors.length} animation package(s) failed to convert, for example: ${r.errors[0]}`, 'warn');
  const k = keepOnlySoundAssets(stage);
  for (const f of walkFiles(stage)) { const dest = path.join(cache.dir, path.relative(stage, f)); fs.mkdirSync(path.dirname(dest), { recursive: true }); fs.renameSync(f, dest); }
  fs.rmSync(stage, { recursive: true, force: true });
  log(`Hero ${char}: ${r.extracted} animation/weapon file(s) read in ${((Date.now() - t0) / 1000).toFixed(1)}s - kept the ${k.kept} with sounds (${(k.freed / 1048576).toFixed(0)} MB not stored)`, r.extracted ? 'ok' : 'warn');
  st.heroes = { ...(st.heroes || {}), [char]: true }; cache.writeStamp(st);
  return { fresh: true, result: r };
}

/** Cross-check: how many hero skins (one _ChildBP each) does the game list vs. how many ended up in the cache? */
function expectedSkins(listEntries) {
  const keys = new Set();
  for (const e of listEntries || []) {
    if (typeof e !== 'string' || !/\.uasset$/i.test(e)) continue;
    const base = e.replace(/\\/g, '/').split('/').pop().replace(/\.uasset$/i, '');
    if (CHILD_BP.test(base)) keys.add(keyOf(e));
  }
  return keys.size;
}

module.exports = { EXTRACT_VERSION, BASE_FILTERS, heroFilters, paksDir, naturalCompare, listContainers, signature, GameCache, extractPass, pool, ensureBase, ensureHero, ensureCues, ensureAnimData, animDataWanted, expectedSkins, isFresh, keepOnlySoundAssets, pruneAnimationFolders };
