// No Shake page: the "Zero CameraInterp for" list says "All abilities" when the hero switch is on AND when every ability with a CameraInterp is on by itself (mocked window.api, no Electron).
const { chromium } = require('playwright'); const path = require('path');
(async () => {
  const b = await chromium.launch(); const errs = []; const assert = (c, m) => { if (!c) errs.push('ASSERT ' + m); };
  const mk = (hero, i, interp) => ({ key: `${hero}/${hero}${i}`, dirId: `${hero}${i}`, label: 'Ability ' + i, nameZh: '', named: true, type: 'skill', gas: false, slot: '', counts: { shake: 1, interp, montage: 0 }, on: true, zeroOwn: false, zeroInterp: false, assets: [] });
  const heroes = [{ hero: '1011', name: 'Hulk', on: true, zeroInterp: false, abilities: [mk('1011', 101, 1), mk('1011', 102, 1), mk('1011', 103, 0), mk('1011', 104, 1)] }];
  const p = await b.newPage({ viewport: { width: 1320, height: 900 } });
  p.on('pageerror', e => errs.push('NS ' + e.message)); p.on('console', m => m.type() === 'error' && errs.push('NS ' + m.text()));
  await p.addInitScript(([heroes]) => {
    const cfg = { accent: '#c6f135', nsModName: 'zNoShake_9999999_P', nsInterp: false, nsKeepOpen: true, logHeight: 170 }; window.__toggles = [];
    window.api = { getSettings: async () => ({ ...cfg }), setSettings: async x => Object.assign(cfg, x), env: async () => ({ exe: 'x', exeFound: true, gameFound: true, usmapFound: true, gameRoot: 'D:\\G', modsDir: 'm' }),
      state: async () => ({ plan: { heroes: JSON.parse(JSON.stringify(heroes)) }, status: { state: 'new' } }), toggle: async x => { window.__toggles.push(x); return true; }, onTask() {}, onSettings() {}, onWinState() {}, win: async () => 1, cancel: async () => 1, openMods: async () => true };
  }, [heroes]);
  await p.goto('file://' + path.resolve(__dirname, '../app/features/noshake/renderer/index.html')); await p.waitForTimeout(600);
  const list = async () => (await p.textContent('#keep-list')).replace(/\s+/g, ' ').trim();
  assert((await list()).includes('Nothing on the list'), 'empty list first: ' + await list());
  // hero switch on -> All abilities
  await p.click('[data-keephero="1011"]'); await p.waitForTimeout(100); assert((await list()).includes('Hulk') && (await list()).includes('All abilities'), 'hero switch: ' + await list());
  // one ability off -> the others are listed one by one
  await p.click('[data-keep="1011/1011101"]'); await p.waitForTimeout(100);
  let t = await list(); assert(!t.includes('All abilities') && t.includes('Ability 102') && t.includes('Ability 104') && !t.includes('Ability 101'), 'one off: ' + t);
  // it back on -> every ability with a CameraInterp is on: All abilities again, and the hero switch is on
  await p.click('[data-keep="1011/1011101"]'); await p.waitForTimeout(100);
  t = await list(); assert(t.includes('Hulk') && t.includes('All abilities') && !t.includes('Ability 102'), 'all on again: ' + t);
  assert((await p.getAttribute('[data-keephero="1011"]', 'class')).includes('on'), 'hero switch is on');
  const last = await p.evaluate(() => window.__toggles.slice(-2)); assert(JSON.stringify(last) === JSON.stringify([{ interpAbility: '1011/1011101', keep: true }, { interpHero: '1011', keep: true }]), 'toggles sent: ' + JSON.stringify(last));
  // off again from the list, then the three abilities by hand (the one without a CameraInterp does not count)
  await p.click('[data-unkeep-hero="1011"]'); await p.waitForTimeout(100); assert((await list()).includes('Nothing on the list'), 'cleared: ' + await list());
  await p.click('[data-keep="1011/1011101"]'); await p.click('[data-keep="1011/1011102"]'); await p.waitForTimeout(100); t = await list(); assert(!t.includes('All abilities') && t.includes('Ability 101') && t.includes('Ability 102'), 'two of three: ' + t);
  await p.click('[data-keep="1011/1011104"]'); await p.waitForTimeout(100); t = await list(); assert(t.includes('All abilities') && !t.includes('Ability 101'), 'three of three: ' + t);
  // adding the last one from the dropdown does the same
  await p.click('[data-unkeep-hero="1011"]'); await p.click('[data-keep="1011/1011101"]'); await p.click('[data-keep="1011/1011102"]'); await p.waitForTimeout(100);
  await p.selectOption('#keep-ab', '1011/1011104'); await p.click('#keep-add'); await p.waitForTimeout(100); t = await list(); assert(t.includes('All abilities'), 'dropdown: ' + t);
  await b.close();
  if (errs.length) { console.error(errs.join('\n')); process.exit(1); } console.log('no shake keep-list ui test passed');
})().catch(e => { console.error(e); process.exit(1); });
