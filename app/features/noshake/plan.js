'use strict';
/* No Shake - pure functions (no Electron, no CLI), so they can be tested on their own.
 *
 * What the mod changes (everything else in a package is left exactly as the game ships it):
 *   CameraShake_*  Blueprints  (class LegacyCameraShake; each package also holds a LegacyCameraShakePattern export)
 *                  Amplitude = 0, AmplitudeEnhanced = 0, AnimScale = 0   -> every oscillator and the shake's animation are silent
 *   CameraInterp_* data assets (class /Script/Marvel.CameraInterp)
 *                  the five Enable* switches = false                      -> no spring-arm / socket / lag / FOV / curve camera motion
 * Both are done with `asset sweep` straight from the game's current files, so a game update can never leave stale bytes
 * behind: the next build simply reads the new files again. Nothing here depends on byte offsets or on a list of file names. */

const norm = p => String(p).replace(/\\/g, '/');
/** identity of a package: path from "Marvel/" without extension, lower case */
const keyOf = p => { const n = norm(p).replace(/\.(uasset|uexp|umap|ubulk)$/i, ''); const m = /(Marvel\/(?:Content|Plugins)\/.*)$/i.exec(n); return (m ? m[1] : n).toLowerCase(); };
const baseName = p => norm(p).split('/').pop().replace(/\.(uasset|uexp|umap)$/i, '');
const withExt = p => (/\.uasset$/i.test(p) ? norm(p) : norm(p) + '.uasset');

/** the whole roster: every hero in the app's hero list (each hero's montages are read from the game, nothing is stored per hero) */
const DEFAULT_HEROES = Object.keys(require('../noimpact/data/heroes.json')).sort();
/** heroes that are hidden and never built. Add an id here to take one out. */
const DISABLED_HEROES = [];
const activeHeroes = list => (list && list.length ? list : DEFAULT_HEROES).map(String).filter(h => !DISABLED_HEROES.includes(h));

const SHAKE = {
  kind: 'shake', label: 'CameraShake', cls: 'LegacyCameraShakePattern',
  sets: ['Amplitude=0', 'AmplitudeEnhanced=0', 'AnimScale=0'],
  props: ['Amplitude', 'AmplitudeEnhanced', 'AnimScale']
};
const INTERP = {
  kind: 'interp', label: 'CameraInterp', cls: 'CameraInterp',
  sets: ['EnableInterpSpringArmLength=false', 'EnableInterpSpringArmSocketOffset=false', 'EnableCameraLag=false', 'EnableFOVInterp=false', 'EnableCameraCurves=false'],
  props: ['EnableInterpSpringArmLength', 'EnableInterpSpringArmSocketOffset', 'EnableCameraLag', 'EnableFOVInterp', 'EnableCameraCurves']
};
const KINDS = { shake: SHAKE, interp: INTERP };
/** some CLI builds want a bool as 0/1: the build retries a failed bool sweep in that style */
const numericBools = sets => sets.map(s => s.replace(/=false$/i, '=0').replace(/=true$/i, '=1'));

const isShakeName = n => /^camera ?shake/i.test(n) || /^(?:bp_\d+_|\d+_)shak(?:e|ing)(?:_|\d|$)/i.test(n);   // CameraShake_x, plus the odd ones: 103531_Shake, BP_1021301306_Shake_01
const isInterpName = n => /^\d*camerainterp/i.test(n);
const isProtoShake = p => /\/Prototype\/Camera\/CameraShake\/(?:[^/]+\/)*[^/]+\.uasset$/i.test(norm(p));   // the game's default aim/hit shakes (Prototype_CS_WeakAim_Hit ...): not named CameraShake
/** assets that are not shake patterns but still shake the view, each swept on its own (by its own path) with its own class and properties:
 *  - a curve that scales a shake by the damage dealt (CameraShakeScaleToDamageCurve_103761): a CurveFloat
 *  - a weapon blueprint (Weapon_BladeShotgun): its WeaponCrosshairSpec holds the crosshair/aim kick of every shot */
const SUBS = {
  curve: { cls: 'CurveFloat', sets: ['Value=0'] },
  weapon: { cls: 'WeaponCrosshairSpec', sets: ['ShakePitch=0', 'ShakePitchMax=0', 'ShakeBlendTime=0', 'ShakeResetPercent=0', 'ShakeResetBlendTime=0', 'ShakeAmplitudePerShotMin=0', 'ShakeAmplitudePerShotMax=0', 'ShakeFixedDuration=0', 'ShakeAmplitudeLimitAbs=0'] }
};
const assetSub = p => { const n = baseName(p); return /^CameraShakeScaleToDamageCurve/i.test(n) ? 'curve' : /^Weapon_/i.test(n) ? 'weapon' : undefined; };
const assetKind = p => { const n = baseName(p); return isShakeName(n) || isProtoShake(p) || assetSub(p) ? 'shake' : isInterpName(n) ? 'interp' : null; };

const MISC = 'misc';
/** a camera shake / CameraInterp file that is not one hero's (no hero or game-mode number in its path, not a test or QA file): landing, taking hits ... */
const isSharedCamera = p => { const s = norm(p); return /\.uasset$/i.test(s) && !!assetKind(s) && !locate(s) && !locateVfx(s) && !/\/\d{4}\//.test(s) && !/\/(?:GameMode|QA|Test|Debug)\//i.test(s) && /(?:^|\/)Marvel\/(?:Content|Plugins)\//i.test(s); };
/** what a shared file is for: CameraShake_Land_Heavy -> Landing, CameraShakeHitheavy -> Taking hits, anything else -> its own words */
const miscLabel = name => { const n = String(name).replace(/^(?:Camera ?shake|CameraInterp)_?/i, ''); if (/land/i.test(n)) return 'Landing'; if (/hit/i.test(n)) return 'Taking hits'; return human(n) || human(name); };

/** /Marvel/.../AbilitySystem/<hero>/<ability>/<file>  ->  { hero, dirId, dir, gas } */
function locate(p) {
  const s = norm(p); const m = /\/AbilitySystem\/(?:Activity\/\d+\/)?(\d{4})\/(?:CopiedAbility\/(\d{4})|([^/]+))\/[^/]+$/i.exec(s); if (!m) return null;
  const dir = s.slice(0, s.length - s.split('/').pop().length);
  return { hero: m[1], dirId: m[2] ? 'copied-' + m[2] : m[3], dir, gas: /\/Plugins\/MarvelGAS\//i.test(s) };
}

/** /Marvel/Content/Marvel/VFX/BluePrint/BP_<hero 4 digits><rest>_Shake*  ->  a hero's camera shake that lives with the effects; the sweep is aimed at that file alone, not at the whole VFX folder */
function locateVfx(p) {
  const s = norm(p), m = /\/VFX\/BluePrint\/BP_(\d{4})\d*_Shak[^/]*\.uasset$/i.exec(s); if (!m) return null;
  return { hero: m[1], dirId: 'vfx', dir: s.replace(/\.uasset$/i, '') };
}

/** /Characters/<hero>/<hero>001/Cues/<ability>/<file> or .../Weapons/<file>  ->  { hero, dirId, dir } (impact and weapon shakes kept with the character, outside AbilitySystem) */
function locateChar(p) {
  const s = norm(p), m = /\/Characters\/(\d{4})\/(?:\1)001\/(?:Cues\/([^/]+)|(Weapons)|(Animations\/Camera))\/[^/]+$/i.exec(s); if (!m) return null;
  return { hero: m[1], dirId: m[2] || (m[3] ? 'weapon' : 'camera'), dir: s.slice(0, s.length - s.split('/').pop().length) };
}

/** "UltimateHunting_Call" -> "Ultimate Hunting Call" */
const human = s => String(s).replace(/_+/g, ' ').replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/\s+/g, ' ').trim();
const NOISE = /^(MT|Montage|G|L|R|BP|C|Hit|Loop|Start|End|Cancel|Release|Active|Acitve|Recoil|Land|Pass|\d+|0\d)$/i;
/** the descriptive word(s) of an animation / shake name once the leading ability id is dropped: 105951_Trap_MT -> "Trap" */
function descriptor(name, abilityId) {
  let parts = String(name).replace(/^(?:Camera ?shake|CameraInterp|Curve)_?/i, '').split('_').filter(Boolean);
  parts = parts.filter(t => !(t === abilityId || /^\d{5,8}$/.test(t)));
  const keep = parts.filter(t => !NOISE.test(t));
  return keep.length ? human(keep.join('_')) : '';
}

/**
 * Plan from the game's own file lists.
 *   abilityEntries: packages under /AbilitySystem/<hero>/ (all heroes in scope together)
 *   animEntries   : packages under /Characters/<hero>/<hero>001/Animations/ (only used to name abilities)
 * -> { heroes:[{hero, abilities:[{key, hero, dirId, gas, dir, label, kind, assets:[{key,path,name,kind}], counts}]}], total }
 */
function buildPlan({ abilityEntries, animEntries, heroes, montages, sharedEntries }) {
  const scope = new Set(activeHeroes(heroes));
  const byAb = new Map();
  for (const e of abilityEntries || []) {
    if (typeof e !== 'string' || !/\.uasset$/i.test(e)) continue;
    const k = assetKind(e); if (!k) continue;
    const loc = locate(e); if (!loc || !scope.has(loc.hero)) continue;
    const key = `${loc.hero}/${loc.dirId}${loc.gas ? '/gas' : ''}`;
    const ab = byAb.get(key) || { key, hero: loc.hero, dirId: loc.dirId, gas: loc.gas, dir: loc.dir, assets: [] };
    ab.assets.push({ key: keyOf(e), path: norm(e), name: baseName(e), kind: k, dir: loc.dir, sub: assetSub(e) }); byAb.set(key, ab);
  }
  // shakes kept with the character (hit impacts in Cues/<ability>/, weapon fire in Weapons/): joined to the ability with that id, or an ability of their own
  for (const e of abilityEntries || []) {
    if (typeof e !== 'string' || !/\.uasset$/i.test(e)) continue;
    const k = assetKind(e); if (!k) continue;
    const loc = locateChar(e); if (!loc || !scope.has(loc.hero)) continue;
    const ab = byAb.get(`${loc.hero}/${loc.dirId}`) || byAb.get(`${loc.hero}/${loc.dirId}/gas`) || { key: `${loc.hero}/${loc.dirId}`, hero: loc.hero, dirId: loc.dirId, gas: false, dir: loc.dir, assets: [] };
    if (!byAb.has(ab.key)) byAb.set(ab.key, ab);
    if (!ab.assets.some(a => a.key === keyOf(e))) ab.assets.push({ key: keyOf(e), path: norm(e), name: baseName(e), kind: k, dir: loc.dir, sub: assetSub(e) });
  }
  for (const e of abilityEntries || []) {                                    // shakes kept with the effects (VFX/BluePrint/BP_<hero...>_Shake)
    if (typeof e !== 'string' || assetKind(e) !== 'shake') continue;
    const loc = locateVfx(e); if (!loc || !scope.has(loc.hero)) continue;
    const key = `${loc.hero}/vfx`, ab = byAb.get(key) || { key, hero: loc.hero, dirId: 'vfx', gas: false, dir: loc.dir, assets: [] };
    byAb.set(key, ab); if (!ab.assets.some(a => a.key === keyOf(e))) ab.assets.push({ key: keyOf(e), path: norm(e), name: baseName(e), kind: 'shake', dir: loc.dir, sub: assetSub(e) });
  }
  // camera files that belong to no single hero (landing, taking hits ...): one "Misc" card, grouped by what they are for
  const grp = new Map();
  for (const e of sharedEntries || []) {
    if (!isSharedCamera(e)) continue;
    const name = baseName(e), label = isProtoShake(e) ? 'Aim shakes' : miscLabel(name), dir = norm(e).slice(0, norm(e).length - norm(e).split('/').pop().length), gk = label + '|' + dir.toLowerCase();
    const g = grp.get(gk) || { label, dir, assets: [] }; if (!g.assets.some(a => a.key === keyOf(e))) g.assets.push({ key: keyOf(e), path: norm(e), name, kind: assetKind(e), sub: assetSub(e) }); grp.set(gk, g);
  }
  const used = new Set();
  for (const g of [...grp.values()].sort((a, b) => a.label.localeCompare(b.label) || a.dir.localeCompare(b.dir))) {
    const slug = g.label.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'misc';
    let key = `${MISC}/${slug}`, label = g.label; if (used.has(key)) { const f = g.dir.split('/').filter(Boolean).pop().toLowerCase(); key += '/' + f; label += ` (${g.dir.split('/').filter(Boolean).pop()})`; }
    used.add(key); byAb.set(key, { key, hero: MISC, dirId: slug, gas: false, dir: g.dir, assets: g.assets, misc: true, miscLabel: label });
  }
  // ability names from the hero's own animation files (105951_Trap_MT -> Trap), falling back to the shake names (Grab, Throw...)
  const anim = new Map();
  for (const e of animEntries || []) {
    if (typeof e !== 'string' || !/\.uasset$/i.test(e)) continue;
    const n = baseName(e); const id = /^(\d{5,8})_/.exec(n); if (!id) continue;
    const d = descriptor(n.slice(id[1].length + 1), id[1]); if (!d) continue;
    const bucket = anim.get(id[1]) || new Map(); bucket.set(d, (bucket.get(d) || 0) + 1); anim.set(id[1], bucket);
  }
  // animation montages (camera-offset curves): attached to the ability that owns them, or to an ability of their own
  for (const m of montages || []) {
    if (!scope.has(m.hero)) continue;
    const id = m.ability || 'other'; const gas = !!m.gas;
    let ab = byAb.get(`${m.hero}/${id}${gas ? '/gas' : ''}`) || (!gas && byAb.get(`${m.hero}/${id}/gas`)) || [...byAb.values()].find(a => a.hero === m.hero && a.dirId === id);
    if (!ab) { const key = `${m.hero}/${id}${gas ? '/gas' : ''}`; ab = { key, hero: m.hero, dirId: id, gas, dir: '', assets: [], montageOnly: true }; byAb.set(key, ab); }
    ab.assets.push({ key: m.path.toLowerCase(), path: m.path, name: m.name, kind: 'montage', hero: m.hero });
  }
  for (const ab of byAb.values()) {
    const ord = { shake: 0, interp: 1, montage: 2 };
    ab.assets.sort((a, b) => (a.kind === b.kind ? a.name.localeCompare(b.name) : ord[a.kind] - ord[b.kind]));
    ab.counts = { shake: ab.assets.filter(a => a.kind === 'shake').length, interp: ab.assets.filter(a => a.kind === 'interp').length, montage: ab.assets.filter(a => a.kind === 'montage').length };
    const names = anim.get(ab.dirId); let label = '';
    if (names) label = [...names.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))[0][0];
    if (!label) { const c = ab.assets.map(a => descriptor(a.name, ab.dirId)).filter(Boolean); label = c[0] || ''; }
    if (ab.dirId === 'other') label = 'Other animations';
    if (ab.dirId === 'weapon') label = 'Weapon';
    if (ab.dirId === 'camera') label = 'Camera animations';
    if (ab.dirId === 'vfx') label = 'Effect shakes';
    if (/^copied-/.test(ab.dirId)) label = 'Copied ability (' + ab.dirId.slice(7) + ')';
    if (ab.misc) label = ab.miscLabel;
    ab.label = label; ab.named = !!label;
    ab.slot = /^\d{4}(\d)(\d)/.test(ab.dirId) && /^\d{4}(\d)(\d)/.exec(ab.dirId) ? { slot: +RegExp.$1, variant: +RegExp.$2 } : null;
    ab.type = ab.misc ? 'Shared' : ab.gas ? 'Team-Up' : 'Ability';
  }
  const out = new Map();
  for (const ab of byAb.values()) (out.get(ab.hero) || out.set(ab.hero, []).get(ab.hero)).push(ab);
  const list = [...scope].filter(h => out.has(h)).sort().map(h => ({ hero: h, abilities: out.get(h).sort((a, b) => (a.gas ? 1 : 0) - (b.gas ? 1 : 0) || a.dirId.localeCompare(b.dirId, 'en', { numeric: true })) }));
  if (out.has(MISC)) list.push({ hero: MISC, abilities: out.get(MISC).sort((a, b) => a.label.localeCompare(b.label)) });   // always last
  return { heroes: list, total: list.reduce((n, h) => n + h.abilities.reduce((m, a) => m + a.assets.length, 0), 0) };
}

/** stable fingerprint of what the plan contains: changes when the game adds, removes or renames a camera asset */
function planHash(plan, crypto) {
  const lines = []; for (const h of plan.heroes) for (const a of h.abilities) for (const s of a.assets) lines.push(s.key);
  return crypto.createHash('sha1').update(lines.sort().join('\n')).digest('hex');
}

/**
 * Sweeps for the switched-on abilities: one per (ability folder, kind). A folder sweep reads every package whose path
 * contains the folder and keeps those holding an export of the kind's class, so it needs no file names at all.
 *   off = Set of ability keys switched off, heroOff = Set of heroes switched off
 */
function planSweeps(plan, { off, heroOff, interp, interpZero, interpHeroZero } = {}) {
  const sweeps = []; off = off || new Set(); heroOff = heroOff || new Set(); interpZero = interpZero || new Set(); interpHeroZero = interpHeroZero || new Set();   // interp !== false: every CameraInterp is zeroed. interp === false (keep the game's): only interpZero / interpHeroZero abilities / heroes are
  for (const h of plan.heroes) {
    const must = h.hero === MISC;                                  // the shared camera files (Misc) are hidden in the list and always built: no switch turns them off
    if (heroOff.has(h.hero) && !must) continue;
    for (const a of h.abilities) {
      if (off.has(a.key) && !must) continue;
      for (const kind of (interp === false && !interpZero.has(a.key) && !interpHeroZero.has(a.hero) ? ['shake'] : ['shake', 'interp'])) {
        const byDir = new Map();                                   // an ability's files can sit in more than one folder (AbilitySystem and the character's Cues)
        for (const x of a.assets) {
          if (x.kind !== kind) continue;
          if (x.sub) { sweeps.push({ ability: a.key, hero: a.hero, kind, filter: norm(x.path).replace(/\.uasset$/i, ''), cls: SUBS[x.sub].cls, sets: SUBS[x.sub].sets, expect: [x.key] }); continue; }
          const d = x.dir || a.dir; (byDir.get(d) || byDir.set(d, []).get(d)).push(x.key);
        }
        for (const [dir, expect] of byDir) sweeps.push({ ability: a.key, hero: a.hero, kind, filter: dir, cls: KINDS[kind].cls, sets: KINDS[kind].sets, expect });
      }
    }
  }
  return sweeps;
}

/** montage packages (from the plan) of every switched-on ability, as plan assets */
function planMontages(plan, { off, heroOff } = {}) {
  off = off || new Set(); heroOff = heroOff || new Set(); const out = [];
  for (const h of plan.heroes) { if (heroOff.has(h.hero)) continue; for (const a of h.abilities) { if (off.has(a.key)) continue; for (const x of a.assets) if (x.kind === 'montage') out.push(x); } }
  return out;
}

/** property names the weapon / damage-curve sweeps are allowed to zero */
const SUB_PROPS = [...new Set(Object.values(SUBS).flatMap(x => x.sets.map(t => t.split('=')[0].split('.').pop())))];

/**
 * Checks one change line of a sweep report ("Amplitude = 3.5 -> 0", "Roll.Amplitude = 2 -> 0"). Only the kind's own
 * properties may change, and only to zero/false. Returns {ok, parsed, prop, to}.
 */
function checkChange(line, kind) {
  const m = /^\s*(.+?)\s*[=:]\s*(.+?)\s*(?:->|→|=>)\s*(.+?)\s*$/.exec(String(line));
  if (!m) return { ok: false, parsed: false };
  const prop = m[1].replace(/\[\d+\]/g, '').split(/[./:]/).pop().trim(); const to = m[3].trim();
  const allowed = (KINDS[kind].props.includes(prop) || SUB_PROPS.includes(prop)) && /^(0+(\.0+)?|false|off)$/i.test(to);
  return { ok: allowed, parsed: true, prop, to };
}

/** `mods overrides NAME --values`-style lines ("X Path.Prop: game 3, here 0"): same rule */
function checkValueLine(line) {
  const m = /^\s*\S*\s*([\w.\[\]{}]+):\s*game\s+(.+?),\s*here\s+(.+?)\s*$/.exec(String(line)); if (!m) return null;
  const prop = m[1].replace(/\[\d+\]/g, '').split('.').pop();
  const known = [...SHAKE.props, ...INTERP.props, ...SUB_PROPS].includes(prop);
  return { prop, to: m[3], ok: known && /^(0+(\.0+)?|false|off)$/i.test(m[3]) };
}

module.exports = { SUBS, assetSub, MISC, isSharedCamera, miscLabel, DEFAULT_HEROES, DISABLED_HEROES, activeHeroes, planMontages, SHAKE, INTERP, KINDS, norm, keyOf, baseName, withExt, locate, locateChar, locateVfx, descriptor, assetKind, buildPlan, planHash, planSweeps, checkChange, checkValueLine, numericBools };
