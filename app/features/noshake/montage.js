'use strict';
/**
 * No Shake - animation montages.
 * Much of a hero's camera movement lives in the camera-offset curves inside the animation montages
 * (CameraLocationOffset X/Y/Z, CameraRotationOffset X/Y/Z). Nothing is stored: the montages of every hero are found in the game's own
 * file list, read out of the game on every build, and their camera curves are zeroed in place (lib/montage-edit.js). After a game update the
 * build simply reads the new files. A montage whose layout is not recognised is left as the game ships it and reported, never half-written.
 * The prepared files go into the SAME mod as the shake/interp sweeps (one mod).
 *
 * Skin Swap sounds: Skin Swap changes the skin tag of the sound notifies in a hero's animation files (primary fire, abilities). Because
 * No Shake's copy of a montage replaces Skin Swap's, the same tag change is applied here to the zeroed copy, from the sound
 * notifies read out of the montage itself (position + tag), following the swapper's own rule (retag_asset).
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const X = require('../../lib/extract');
const { installMod } = require('../../lib/install');

const DATA = path.join(__dirname, 'data');
const norm = p => String(p).replace(/\\/g, '/');
const sha = f => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const keyOfPath = p => { const n = norm(p).replace(/\.(uasset|uexp|umap|ubulk)$/i, ''); const m = /(Marvel\/(?:Content|Plugins)\/.*)$/i.exec(n); return (m ? m[1] : n).toLowerCase(); };
const walk = (d, o = []) => { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; };

/** Skin Swap's sound choice per hero (written by every Skin Swap build): [{char, sfx, target, name}] */
function readSwapSfx(file) {
  try { const j = JSON.parse(fs.readFileSync(file, 'utf8')); return (Array.isArray(j.entries) ? j.entries : []).filter(e => e && /^\d{4}$/.test(e.char) && /^\d{3}$/.test(String(e.sfx)) && /^\d{3}$/.test(String(e.target))); } catch { return []; }
}
/** same rule as the swapper's retag_asset: per sound class, the target skin's notifies are parked (999) and the sound skin's become the target's */
function retagBytes(buf, sounds, sfxTag, tgtTag) {
  let parked = 0, promoted = 0;
  for (const cls of new Set(sounds.map(s => s.cls))) {
    const g = sounds.filter(s => s.cls === cls), D = g.filter(s => s.tag === tgtTag); let T = g.filter(s => s.tag === sfxTag);
    if (!T.length || D.length > T.length) continue;
    for (const r of D) { buf.writeUInt16LE(999, r.pos); parked++; }
    for (const r of T) { buf.writeUInt16LE(tgtTag, r.pos); promoted++; }
  }
  return { parked, promoted };
}
const sigOf = entries => crypto.createHash('sha1').update(JSON.stringify([...entries].sort((a, b) => a.char.localeCompare(b.char)).map(e => [e.char, e.sfx, e.target]))).digest('hex');

/** the montages of one hero, found in the game's own file list (no stored list): { hero, ability, gas, path, name } */
/** weapon fire / reload / switch montages: their camera kick is recoil, never an ability's camera move */
const WEAPON_MT = /(?:fire|reload|switch|shoot|primary|attack|combo|pistol|rifle|shotgun|gatling)/i;
const MONTAGE_NAME = /(?:_mt|montage)(?:_?\d+)?$|_mt_/i;
/** animations of an ability that carry camera curves but are not named _MT (found by comparing with a hand-made mod): 103419_Combo_1, 104321_Ejection_Fwd (Starfall Shift's leap: CameraLocation/RotationOffset curves sit in the animation, not the montage), 102373_Throwing, 105331_BuildShield ... */
const ABILITY_ANIM = /\/Characters\/\d{4}\/\d{7}\/Animations\/(?:[^/]+\/)?(?:[A-Za-z]{1,3}_)?\d{5,8}_(?:Combo_\d|Ejection_(?:Fwd|Bwd|LF|LB|RF|RB|L|R)|Throwing|BuildShield|SoulControl|Fight_Out\d*|JumpAgain|Start_Jump\d*|Bulletproof_End\w*)$/i;
/** things that are not abilities: MVP / emote / lobby / Chronovium / showcase style folders and names */
const NON_ABILITY = /(?:^|[\/_])(?:mvp|emotes?|chronovium|lobby|victory|showcase|spray|sprays|social|cinematic|cutscene|intro|selectscreen|heroselect|taunt|dance|pose)(?:[\/_.\d]|$)/i;
/** a montage of an ability is named after ability ids (104141_Attack_MT, 2212_104141_Attack_MT, WP_105421_Reload_MT); a form's abilities can carry another hero number */
const isOwnName = name => /^(?:[A-Za-z]{1,3}_)?\d{4,}/.test(name);
function discoverEntries(list, hero) {
  const out = [], seen = new Set();
  for (const e of list || []) {
    if (typeof e !== 'string' || !/\.uasset$/i.test(e)) continue;
    const n = norm(e); const m = /(Marvel\/(?:Content|Plugins)\/.*?)\.uasset$/i.exec(n); if (!m) continue;
    const p = m[1]; const name = p.split('/').pop();
    if (!(MONTAGE_NAME.test(name) || ABILITY_ANIM.test(p)) || !/\/(?:Characters|AbilitySystem)\//i.test(p)) continue;
    if (NON_ABILITY.test(p) || !isOwnName(name)) continue;                       // MVP, emotes, Chronovium, lobby ... and anything not named after this hero's own ids
    if (!new RegExp('/' + hero + '/').test(p)) continue;                              // this hero's folders only
    if (/\/Characters\//i.test(p) && /\/\d{4}\d{3}\//.test(p) && !new RegExp('/' + hero + '001/').test(p)) continue;   // another skin's animations
    const k = p.toLowerCase(); if (seen.has(k)) continue; seen.add(k);
    const id = /(?:^|_)(\d{6})/.exec(name);
    out.push({ hero, ability: id ? id[1] : 'other', gas: /\/Plugins\/MarvelGAS\//i.test(p), path: p, name });
  }
  return out;
}

/** the text a `mods extract --filter` needs to find one package: from /Characters/ or /AbilitySystem/ on */
const filterOf = p => { const n = norm(p); const m = /\/(Characters\/.*|AbilitySystem\/.*)$/.exec(n); return '/' + (m ? m[1] : n); };

/**
 * Makes the zeroed montages from the game's CURRENT files - nothing is taken from a stored copy:
 * reads each wanted montage out of the game, zeroes its camera-offset curves in place (lib/montage-edit), applies Skin Swap's sound tags,
 * checks its own output, and writes the result into ctx.workDir/src (laid out for `mods pack`).
 *   ctx: { cli, gameRoot, wanted:[{key,path,name,hero}], workDir, swapSfx:[entries], emit, cancelled, jobs }
 * -> { ok, used, none, skipped:[{name, why}], keys:[], src, byHero:{hero:n}, sfx:{packages, entries}, sfxSig, cancelled, cleanup() }
 */
const ME = require('../../lib/montage-edit');
/** a wanted montage that lies in another skin's folder than the default's: a copy made for Skin Swap (the montages its abilities play come from that skin) */
const isSkinCopy = p => { const m = new RegExp('/Characters/' + p.hero + '/' + p.hero + '(\\d{3})/').exec(norm(p.path)); return !!m && m[1] !== '001'; };
/**
 * The skins whose montages the swapped abilities play: for each Skin Swap record that replaces the default with the skin's "look" (ability animations or animation data files on),
 * the skin itself, the skins its Blueprints derive from (chain) and the skin its sounds come from. records = swap-mvp.json entries, swapSfx = swap-sfx.json entries.
 * -> Map hero -> Set of 3-digit skins (never the default's 001)
 */
function skinsByHero(records, swapSfx) {
  const out = new Map(), add = (h, sk) => { sk = String(sk || ''); if (!/^\d{3}$/.test(sk) || sk === '001') return; if (!out.has(h)) out.set(h, new Set()); out.get(h).add(sk); };
  for (const r of records || []) {
    if (!r || String(r.target || '001') !== '001' || !r.look || (r.lookRes === false && !r.lookFiles)) continue;
    const h = String(r.char); for (const sk of [r.skin, ...(Array.isArray(r.chain) ? r.chain : [])]) add(h, sk);
    for (const e of swapSfx || []) if (String(e.char) === h && String(e.target || '001') === '001') add(h, e.sfx);
  }
  return out;
}
/**
 * The montages of the default skin that are wanted, plus the same montages in the folder of each skin Skin Swap's abilities now come from (skinsByHero: Map hero -> Set of 3-digit skins).
 * They are found by the same name filters, so nothing more is extracted; a skin without such a montage is skipped without a note.
 */
function withSkinCopies(wanted, skinsByHero) {
  const out = wanted.slice(), seen = new Set(wanted.map(w => w.path.toLowerCase()));
  for (const w of wanted) for (const sk of (skinsByHero && skinsByHero.get(w.hero)) || []) {
    const re = new RegExp('/' + w.hero + '001/'); if (!re.test(norm(w.path))) continue;
    const path_ = norm(w.path).replace(re, '/' + w.hero + sk + '/'), k = path_.toLowerCase(); if (seen.has(k)) continue; seen.add(k);
    out.push({ ...w, key: k, path: path_ });
  }
  return out;
}
async function prepareMontages(ctx) {
  const { cli, emit, cancelled } = ctx; const log = (line, level = '') => emit({ type: 'log', line, level });
  const R = { ok: false, used: 0, none: 0, skipped: [], keys: [], byHero: {}, src: path.join(ctx.workDir, 'src'), sfx: { packages: 0, entries: [] }, sfxSig: sigOf([]), empty: false, cleanup: () => fs.rmSync(ctx.workDir, { recursive: true, force: true }) };
  const pkgs = ctx.wanted;
  if (!pkgs.length) { log('Montages: nothing switched on', 'dim'); R.ok = true; R.empty = true; return R; }
  const containers = X.listContainers(ctx.gameRoot);
  if (!containers.length) throw new Error('No game containers (*.utoc) found - check the game folder in Settings.');
  const game = path.join(ctx.workDir, 'game');
  fs.rmSync(ctx.workDir, { recursive: true, force: true }); fs.mkdirSync(game, { recursive: true }); fs.mkdirSync(R.src, { recursive: true });
  const lab = e => (ctx.labelOf ? ctx.labelOf(e) : `${e.char} <- skin ${e.sfx}`);
  const swap = new Map((ctx.swapSfx || []).map(e => [e.char, e]));
  log(`Montages: reading ${pkgs.length} animation montage(s) from the game and zeroing their camera curves...`);
  // short name filters in batches (a command line only holds so much)
  const names = [...new Set(pkgs.map(p => '/' + p.name))];
  const BATCH = 250; let failed = 0, nPass = 0;
  for (let i = 0; i < names.length; i += BATCH) {
    const ex = await X.extractPass({ cli, containers, out: game, filters: names.slice(i, i + BATCH), emit, cancelled, label: 'Montages', jobs: ctx.jobs }); nPass++;
    if (ex.cancelled) { R.cancelled = true; return R; }
    if (ex.failedContainers.length === containers.length) throw new Error('rivals-cli could not read any game container: ' + ex.failedContainers[0].reason);
    failed += ex.failedContainers.length;
  }
  const found = new Map(); for (const f of walk(game)) found.set(norm(f).toLowerCase().replace(/^.*?(marvel\/(?:content|plugins)\/)/, '$1'), f);
  const at = (p, e) => found.get(norm(p).toLowerCase() + '.' + e);
  const used = new Set();
  for (const p of pkgs) {
    const ua = at(p.path, 'uasset'), ue = at(p.path, 'uexp');
    const copy = isSkinCopy(p);                                              // another skin's montage (see withSkinCopies): no swapped sound in it, and silent when it does not exist
    if (!ua || !ue) { if (!copy) R.skipped.push({ name: p.name, why: 'not found in the game (moved or removed)' }); continue; }
    let z;
    try { z = ME.zeroCameraCurves(fs.readFileSync(ua), fs.readFileSync(ue), { keepMoves: !!ctx.keepMoves && !(ctx.keepMovesOff || []).includes(p.hero) && !WEAPON_MT.test(p.name) }); }
    catch (e) { R.skipped.push({ name: p.name, why: 'layout not recognised: ' + (e && e.message || e) }); continue; }
    if (z.skipped.length && !z.curves.length && !ctx.soundOnly) {              // an animation sequence: compressed curves, cannot be zeroed in place - its camera-offset curves are renamed instead (see lib/montage-edit renameCameraCurves)
      try {
        const rn = ME.renameCameraCurves(fs.readFileSync(ua));
        if (rn.renamed.length) {
          fs.mkdirSync(path.join(R.src, path.dirname(p.path)), { recursive: true });
          fs.writeFileSync(path.join(R.src, p.path + '.uasset'), rn.buf); fs.writeFileSync(path.join(R.src, p.path + '.uexp'), fs.readFileSync(ue));
          R.used++; R.renamed = (R.renamed || 0) + 1; R.keys.push(p.path.toLowerCase()); R.byHero[p.hero] = (R.byHero[p.hero] || 0) + 1; continue;
        }
      } catch (e) { R.skipped.push({ name: p.name, why: 'camera curves not renamed: ' + (e && e.message || e) }); continue; }
    }
    if (z.skipped.length) { R.skipped.push({ name: p.name, why: 'camera curve layout not recognised (' + z.skipped.length + ' curve(s))' }); continue; }
    const uaBuf = fs.readFileSync(ua), ueBuf = fs.readFileSync(ue);
    if (ctx.soundOnly && copy) continue;                                    // a sound fix leaves another skin's montage as it is
    if (ctx.soundOnly) {                                                   // sound fix / reset: only a montage that has tagged sounds can carry (or still carry) a swapped one - the rest is left in the mod untouched
      let tagged = 0; try { tagged = ME.soundRecords(uaBuf, ueBuf).filter(r => r.tag !== null).length; } catch { tagged = 1; }       // unreadable: make it again rather than leave a swapped sound in it
      if (!tagged) { R.noSound = (R.noSound || 0) + 1; continue; }
    } else {
      if (!z.curves.length) { R.none++; continue; }                        // a montage without camera curves: nothing to do
      if (!z.changed) { R.none++; continue; }                              // already zero in the game
    }
    const buf = z.buf; const sw = copy ? null : swap.get(p.hero);
    if (sw) {
      try {
        const sounds = ME.soundRecords(uaBuf, ueBuf).filter(r => r.tag !== null).map(r => ({ cls: r.cls, tag: r.tag, pos: r.pos }));
        if (sounds.length) { const r = retagBytes(buf, sounds, +sw.sfx, sw.target === '001' ? 1 : +sw.target); if (r.promoted) { R.sfx.packages++; used.add(sw.char); } }
      } catch (e) { R.skipped.push({ name: p.name, why: 'sound notifies not readable: ' + (e && e.message || e) }); continue; }
    }
    if (!ME.allZero(buf, z)) { R.skipped.push({ name: p.name, why: 'self-check failed' }); continue; }       // every float we zeroed must now be zero (re-reading the curves is not reliable once their bytes are zero)
    fs.mkdirSync(path.join(R.src, path.dirname(p.path)), { recursive: true });
    fs.writeFileSync(path.join(R.src, p.path + '.uasset'), uaBuf); fs.writeFileSync(path.join(R.src, p.path + '.uexp'), buf);
    R.used++; R.keys.push(p.path.toLowerCase()); R.byHero[p.hero] = (R.byHero[p.hero] || 0) + 1;
  }
  R.sfx.entries = [...swap.values()].filter(e => used.has(e.char)); R.sfxSig = sigOf(ctx.swapSfx || []);
  for (const [h, n] of Object.entries(R.byHero)) log(`Montages: hero ${h}: ${n} montage(s) zeroed`, 'ok');
  log(ctx.soundOnly ? `Montages: ${R.used} with sounds made again, ${R.noSound || 0} without sounds left in the mod as they are${R.skipped.length ? ', ' + R.skipped.length + ' left as the game ships them' : ''}` : `Montages: ${R.used} zeroed${R.renamed ? ' (' + R.renamed + ' by renaming the camera curves)' : ''}, ${R.none} had no camera curves to change${R.skipped.length ? ', ' + R.skipped.length + ' left as the game ships them' : ''}`, R.skipped.length ? 'warn' : 'ok');
  if (ctx.soundOnly && !(ctx.swapSfx || []).length) { /* a reset: no swapped sound is wanted */ }
  else if (!(ctx.swapSfx || []).length) log("Montages: no Skin Swap sound choice is recorded. If you use swapped sounds, rebuild your Skin Swap mod once (with 'Animations' sounds on) and then this mod - until then the montages keep the game's own sounds.", 'dim');
  else if (!R.sfx.packages) log(`Montages: Skin Swap's sound choice (${(ctx.swapSfx || []).map(lab).join(', ')}) is recorded, but none of these montages holds sounds of that skin - nothing to change`, 'warn');
  if (R.sfx.packages) log(`Montages: Skin Swap's sound choice (${R.sfx.entries.map(lab).join(', ')}) was applied to ${R.sfx.packages} montage(s), so the swapped sounds stay`, 'ok');
  if (R.skipped.length) log(`Left as the game ships them: ${R.skipped.slice(0, 5).map(s => s.name + ' (' + s.why + ')').join(', ')}${R.skipped.length > 5 ? ', ...' : ''}. If a game update changed the montage layout, send me one of these.`, 'warn');
  R.ok = R.used > 0;
  if (!R.ok && ctx.soundOnly) log('None of these montages holds a sound that Skin Swap could have changed - the mod is already right.', 'ok');
  else if (!R.ok) log('No montage needed changing or could be changed - only the camera shake/interp part is built.', 'warn');
  return R;
}

/** fallback only: the montages as a mod of their own (used when the single-mod build fails) */
async function installSeparate(ctx, prep) {
  const r = await installMod({ cli: ctx.cli, srcDir: prep.src, modName: ctx.modName, keepBackup: ctx.keepBackup, backupDir: ctx.backupDir, verify: ctx.verify, emit: ctx.emit, cancelled: ctx.cancelled, waiveCheck: true });
  return r;
}


/** Edit page: what camera curves does this game file hold? (one package, read from the game, nothing written to a mod) */
async function inspectGame(ctx) {
  const containers = X.listContainers(ctx.gameRoot); if (!containers.length) throw new Error('No game containers (*.utoc) found - check the game folder in Settings.');
  const base = norm(ctx.path).replace(/\.(uasset|uexp)$/i, ''), name = base.split('/').pop(), game = path.join(ctx.workDir, 'game');
  fs.rmSync(ctx.workDir, { recursive: true, force: true }); fs.mkdirSync(game, { recursive: true });
  try {
    const ex = await X.extractPass({ cli: ctx.cli, containers, out: game, filters: ['/' + name], emit: () => {}, cancelled: () => false, label: 'Curves', jobs: ctx.jobs });
    if (ex.failedContainers.length === containers.length) throw new Error('rivals-cli could not read any game container: ' + ex.failedContainers[0].reason);
    const want = base.toLowerCase().replace(/^.*?(marvel\/(?:content|plugins)\/)/, '$1'); let ua = null, ue = null;
    for (const f of walk(game)) { const k = norm(f).toLowerCase().replace(/^.*?(marvel\/(?:content|plugins)\/)/, '$1'); if (k === want + '.uasset') ua = f; else if (k === want + '.uexp') ue = f; }
    if (!ua || !ue) throw new Error('the file was not found in the game');
    return ME.inspectCameraCurves(fs.readFileSync(ua), fs.readFileSync(ue));
  } finally { fs.rmSync(ctx.workDir, { recursive: true, force: true }); }
}
const isCameraAnim = p => (MONTAGE_NAME.test(String(p).split("/").pop().replace(/\.uasset$/i, "")) || ABILITY_ANIM.test(String(p).replace(/\.uasset$/i, ""))) && /\/(?:Characters|AbilitySystem)\//i.test(p);
module.exports = { isCameraAnim, inspectGame, discoverEntries, withSkinCopies, skinsByHero, isSkinCopy, prepareMontages, installSeparate, readSwapSfx, retagBytes, sigOf, filterOf, keyOfPath };
