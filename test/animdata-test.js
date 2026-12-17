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

// No Shake also zeroes the montages of the skins Skin Swap's abilities come from (montage.js withSkinCopies / skinsByHero; Rust twin in ns_montage.rs)
const M = require('../app/features/noshake/montage.js');
const recs = [{ char: '1016', skin: '004', target: '001', chain: ['004', '002'], look: true, lookRes: true }, { char: '1020', skin: '301', target: '001', chain: ['301'], look: true, lookRes: false, lookFiles: false }, { char: '1030', skin: '302', target: '301', chain: ['302'], look: true }, { char: '1040', skin: '303', target: '001', chain: ['303'], look: false }];
const sk = M.skinsByHero(recs, [{ char: '1016', sfx: '502', target: '001' }, { char: '1020', sfx: '301', target: '001' }]);
assert.deepStrictEqual([...sk.keys()], ['1016'], 'only a skin-table record that takes the look (abilities or files on), of the default');
assert.deepStrictEqual([...sk.get('1016')].sort(), ['002', '004', '502']);
const w = [{ key: 'a', path: 'Marvel/Content/Marvel/Characters/1016/1016001/Animations/101621_powerbomb_mt', name: '101621_powerbomb_mt', hero: '1016' },
  { key: 'b', path: 'Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016001/x/102_MT', name: '102_MT', hero: '1016' }, { key: 'c', path: 'Marvel/Content/Marvel/AbilitySystem/Skills/1016/z_mt', name: 'z_mt', hero: '1016' }];
const all = M.withSkinCopies(w, sk);
assert.strictEqual(all.length, 3 + 3 * 2, 'two montages of the default skin, each copied for 3 skins; the AbilitySystem one is not skin-bound');
assert.deepStrictEqual(all.filter(x => M.isSkinCopy(x)).map(x => x.path.split('/Characters/')[1]).sort(), ['1016/1016002/Animations/101621_powerbomb_mt', '1016/1016002/x/102_MT', '1016/1016004/Animations/101621_powerbomb_mt', '1016/1016004/x/102_MT', '1016/1016502/Animations/101621_powerbomb_mt', '1016/1016502/x/102_MT']);
assert.strictEqual(M.withSkinCopies(w, new Map()).length, 3); assert.strictEqual(M.withSkinCopies(w, null).length, 3);
console.log('no shake skin copies test passed');
