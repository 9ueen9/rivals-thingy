'use strict';
/* No Shake - extra ability values that are not shake files but can still move the view. Each one is a stored value of a game file:
 * the edit page lists it under the hero's ability with the game's value beside it; a change is written into the mod with `asset set`
 * (the package is read from the game), "Back to the game" takes the package out of the mod again (`asset revert`). Nothing here is applied by a build. */
const P = require('./plan');

const TWEAKS = [
  { hero: '1043', label: 'Starfall Shift: gravity during the ability', name: 'Ability_104321_Gravity_BP', path: 'Marvel/Content/Marvel/AbilitySystem/1043/104321/Ability_104321_Gravity_BP.uasset',
    params: [{ obj: 'Default__Ability_104321_Gravity_BP_C', prop: 'PendingGravityScale', game: '1.7' }] },
  { hero: '1043', label: 'Starfall Shift: camera shake switches + HUD shake', name: '104321', path: 'Marvel/Content/Marvel/AbilitySystem/1043/104321/104321.uasset',
    params: [{ obj: '104321', prop: 'EnableCameraShake', game: 'true' }, { obj: '104321', prop: 'AcivateAbilityShake', game: 'true' }, 
    { obj: '104321', prop: 'AutoShakeHUD', game: 'Missile' }, { obj: '104321', prop: 'ShakeHUDType', game: 'Sprint' }] }
];
// Star-Lord's other abilities: the same switches (and the HUD shake where the ability has one). [id, folder, [prop, game value]...]
const SL = [['104311'], ['104331'], ['104332'], ['104351', ['AutoShakeHUD', 'Missile'], ['ShakeHUDType', 'Melee']], ['104396'], ['104305', 0, 1]];
const HAS_ACT = new Set(['104311', '104396', '104305']);
for (const [id, ...hud] of SL) {
  const dir = (id === '104305' ? 'Marvel/Plugins/MarvelGAS/Content/' : 'Marvel/Content/') + 'Marvel/AbilitySystem/1043/' + id + '/' + id + '.uasset';
  const params = [{ obj: id, prop: 'EnableCameraShake', game: 'true' }];
  if (HAS_ACT.has(id)) params.push({ obj: id, prop: 'AcivateAbilityShake', game: 'true' });
  for (const h of hud) if (Array.isArray(h)) params.push({ obj: id, prop: h[0], game: h[1] });
  TWEAKS.push({ hero: '1043', label: 'Ability ' + id + ': camera shake switches' + (hud.some(Array.isArray) ? ' + HUD shake' : ''), name: id, path: dir, params });
}
const key = p => P.norm(p).toLowerCase().replace(/\.uasset$/i, '');

/** items (read from the mod) -> { items: items with the tweak rows added / replaced } */
const SHOW = false;   // the extra-value rows (gravity, camera-shake switches, HUD shake) are hidden; set true to bring them back
function withTweaks(items, heroName) {
  if (!SHOW) return items;
  const mine = new Set(TWEAKS.map(t => key(t.path)));
  const rest = items.filter(it => !mine.has(key(it.path)));
  const rows = TWEAKS.map(t => {
    const held = items.find(it => key(it.path) === key(t.path));
    const params = t.params.map(p => { const c = held && (held.params || []).find(x => x.obj === p.obj && x.prop === p.prop); return { obj: p.obj, prop: p.prop, game: p.game, here: c ? c.here : p.game }; });
    return { path: t.path, name: t.name, kind: 'tweak', tweak: true, inMod: !!held, cls: '', hero: t.hero, heroName: heroName(t.hero), label: t.label, state: params.some(x => String(x.here).trim() !== String(x.game).trim()) ? 'changed' : 'game', options: ['values', 'game'], flags: null, changes: params.length, sub: '', params };
  });
  return [...rest, ...rows];
}
module.exports = { TWEAKS, withTweaks };
