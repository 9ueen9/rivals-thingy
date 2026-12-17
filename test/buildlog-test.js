'use strict';
// buildlog.js: the build log is about the skin being built (the Rust twin, crates/rms-core/src/buildlog.rs, has the same cases)
const assert = require('assert'), BL = require('../app/lib/buildlog.js');
const hero = [['MVP skin 1036001 now plays the MVP scene of skin 1036002 (scene 1036002316, the shared MVP map)', '1036'], ['BG skin 1033001 now uses the Costumes-page background of skin 003 (skin_1033003, Lobby_2970001407)', '1033'],
  ['VOICE skin 1041001 already speaks with skin 1041301\'s voice - nothing to change', '1041'], ['VOICE skin 1043001 now has the voice of skin 301 (1043301_HeroVoice) and the hair/cloth collision', '1043'],
  ['PORTRAIT (names of img_skin_1036002 are not in the item table; renaming the default portrait entry)', '1036'], ['PORTRAIT hero 1036: the default skin\'s lobby portrait is now the picture of skin 002 (img_skin_1036002)', '1036'],
  ['PORTRAIT skin 1035300 has no picture of its own (img_skin_1035300) - lobby portrait left unchanged', '1035'], ['PORTRAIT hero 1045 lobby portrait is now the picture of skin 800 (img_skin_1045800)', '1045'],
  ['VOICE state animations (walk, jump...) of skin 1036001: 1036002_HeroStateAnimData', '1036'], ['PORTRAIT item table: 13486 names, 1646 of them img_skin pictures', null], ['Tables in the mod: MarvelHeroSkinTable', null], ['MVP: using the saved game tables (the game has not changed)', null], ['MVP scene mod zMvpScenes_9999999_P updated in place (53 hero(es), 0.4s)', null]];
for (const [l, h] of hero) assert.strictEqual(BL.tableLineHero(l), h, l);
assert(BL.quietLine('     skin 003 LikeBP does not reference the default - not needed') && BL.quietLine('     skin 500 ShowBP does not reference the default - not needed'));
assert(!BL.quietLine('BP  re-pointed 38 Blueprint files of 14 other skins') && !BL.quietLine('BQ  Cue_X: does not name the default - no copy needed') && !BL.quietLine('skin 003 LikeBP does not reference the default - not needed'));
console.log('buildlog test passed');
