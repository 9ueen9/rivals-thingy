const assert = require('assert'); const SD = require('../../app/features/noshake/swapdetect');
const H = { '1045': 'Namor', '1028': 'Ultron', '1033': 'Black Widow', '1025': 'Cloak & Dagger' };
let ok = 0; const t = (n, f) => { try { f(); ok++; console.log('  ok  ' + n); } catch (e) { console.log('FAIL  ' + n + '\n  ' + e.stack); process.exitCode = 1; } };
t('finds Skin Swap mods by their default names', () => {
  const r = SD.detectSwapMods(['Namor_501_9999999_P', '!Ultron_302_on_001_9999999_P', 'BlackWidow_500_9999999_P', 'ASK_Momiji_SnowVeil_P', '!ararf_9999999_P', 'Namor_503_9999999_P'], H);
  assert.deepStrictEqual(r.map(e => [e.char, e.sfx, e.target]), [['1045', '501', '001'], ['1028', '302', '001'], ['1033', '500', '001']]);
});
t('a skin put on another slot is kept', () => { const r = SD.detectSwapMods(['Namor_501_on_503_9999999_P'], H); assert.deepStrictEqual([r[0].sfx, r[0].target], ['501', '503']); });
t('heroes with punctuation in the name match', () => { assert.strictEqual(SD.detectSwapMods(['CloakDagger_503_9999999_P'], H)[0].char, '1025'); });
t('a recorded entry is never replaced by a detected one', () => { const m = SD.mergeSwapSfx([{ char: '1045', sfx: '500', target: '001' }], [{ char: '1045', sfx: '501', target: '001', detected: true }, { char: '1028', sfx: '302', target: '001', detected: true }]); assert.deepStrictEqual(m.map(e => e.char + e.sfx), ['1045500', '1028302']); });
const { knownFails } = require('../../app/features/noshake/edit'); t('known failing check steps are remembered per mod', () => { assert.ok(knownFails instanceof Map); });
console.log(ok + ' passed');
t('a prefix before the hero name is allowed', () => { const r = SD.detectSwapMods(['zz_Namor_503_9999999_P', '!!Ultron_001_on_002_9999999_P'], H); assert.deepStrictEqual(r.map(x => x.char).sort(), ['1028', '1045']); });
