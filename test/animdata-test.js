'use strict';
// extract.js: which extracted files of the animation data pass (the Rust twin, extract.rs anim_data_wanted, has the same cases)
const assert = require('assert'), X = require('../app/lib/extract.js');
const yes = ['Marvel/Content/Marvel/Characters/1016/1016502/AnimationDataAssets/1016502_HeroStateAnimData.uasset', 'Marvel/Content/Marvel/Characters/1016/1016502/AnimationDataAssets/1016502_HeroStateAnimData.uexp',
  'Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTable.uasset', 'Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016001/1016502_GAS_AbilityResTable.uexp', 'Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016502/1016502_GAS_AbilityResTable.uasset'];
const no = ['Marvel/Content/Marvel/Characters/1016/1016502/Animations/1016502_AS_Walk.uasset', 'Marvel/Content/Marvel/Characters/Common/AnimationDataAssets/x.uasset', 'Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTable.ubulk',
  'Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTableX.uasset', 'Marvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable.uasset', 'Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016502/1016502_GAS_SoundTable.uasset'];
for (const r of yes) assert.strictEqual(X.animDataWanted(r), true, r);
for (const r of no) assert.strictEqual(X.animDataWanted(r), false, r);
console.log('animdata test passed');
