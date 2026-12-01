// UI smoke tests for the No Impact and Hitmarker screens (mocked window.api, no Electron).
const { chromium } = require('playwright'); const path = require('path');
const P = require('../app/features/noimpact/plan');
(async () => {
  const b = await chromium.launch(); const errs = []; const assert = (c, m) => { if (!c) errs.push('ASSERT ' + m); };
  // ---------------- No Impact
  const list = ['1011/1011001/Cues/NS_1011_Hit_01', '1011/1011001/Cues/NS_1011_Hit_02', '1014/1014001/Cues/NS_1014_Hit_01', '1014/1014001/Lobby/NS_1014_Lobby_Hit_01'].map(p => `Marvel/Content/Marvel/Characters/${p}.uasset`);
  const index = P.buildIndex(list);
  const cands = P.buildCandidates({ index, keywords: ['Hit'], nonAbility: P.DEFAULT_NON_ABILITY, selected: new Set(), preset: [], baseline: new Set([...index.keys()]) }).map(c => ({ ...c, named: c.hero === '1011', heroName: c.hero === '1011' ? 'Hulk' : 'Hero ' + c.hero }));
  let p = await b.newPage({ viewport: { width: 1240, height: 880 } });
  p.on('pageerror', e => errs.push('NI ' + e.message)); p.on('console', m => m.type() === 'error' && errs.push('NI ' + m.text()));
  await p.addInitScript(([cands]) => {
    const cfg = { accent: '#c6f135', modName: 'zNoImpact_9999999_P', keywords: ['Hit'], nonAbility: ['MVP', 'Lobby'], logOpen: true, logHeight: 188, navOpen: { heroes: true, unnamed: true, other: true }, presetCount: 559, keepBackup: true, verify: true, obfuscate: true };
    window.__builds = [];
    window.api = { getSettings: async () => ({ ...cfg }), setSettings: async x => Object.assign(cfg, x), onTask() {}, onWinState() {}, win: async () => 1,
      env: async () => ({ exe: 'x', exeFound: true, gameFound: true, usmapFound: true, gameRoot: 'D:\\G', modsDir: 'm', fromToolkit: {} }),
      getProfile: async () => ({ selected: cands.map(c => c.key), presetCount: 4 }), scan: async () => ({ candidates: cands, systems: 4 }), saveProfile: async () => true,
      rebuildCandidates: async () => ({ candidates: cands }), build: async k => { window.__builds.push(k); return { ok: true, swept: k.length, edits: 3, failed: [] }; }, cancel: async () => 1,
      pickFolder: async () => null, pickFile: async () => null, openPath: async () => true, openMods: async () => true, markReviewed: async () => true, resetPreset: async () => ({ selected: [] }),
      importFolder: async () => null, importProfile: async () => null, exportProfile: async () => null, verify: async () => ({}) };
  }, [cands]);
  await p.goto('file://' + path.resolve(__dirname, '../app/features/noimpact/renderer/index.html')); await p.waitForTimeout(500);
  assert(await p.isHidden('#titlebar .winctl'), 'NI: window buttons hidden (shell owns them)');
  assert((await p.textContent('#tree')).includes('Hulk'), 'NI: hero list shows Hulk');
  assert(await p.isEnabled('#btn-build'), 'NI: build enabled'); await p.click('#btn-build'); await p.waitForSelector('#modal .box'); await p.click('#modal [data-i="1"]'); await p.waitForTimeout(300);
  const bd = await p.evaluate(() => window.__builds[0]); assert(bd && bd.length >= 1, 'NI: build called with keys ' + JSON.stringify(bd)); await p.close();
  // ---------------- Hitmarker
  p = await b.newPage({ viewport: { width: 1280, height: 860 } });
  p.on('pageerror', e => errs.push('HM ' + e.message)); p.on('console', m => m.type() === 'error' && errs.push('HM ' + m.text()));
  await p.addInitScript(() => { window.__calls = []; window.api = { openFiles: async () => [], saveZip: async () => ({ ok: false }), saveFolder: async () => ({ ok: false }),
    loadGame: async () => { window.__calls.push('loadGame'); return { error: 'The reticle widgets were not found in the game files.' }; }, install: async () => ({ ok: true, installed: true, name: 'X_9999999_P' }), cancel: async () => 1 }; });
  await p.goto('file://' + path.resolve(__dirname, '../app/features/hitmarker/renderer/index.html')); await p.waitForTimeout(300);
  assert(await p.isDisabled('#install'), 'HM: install disabled without files');
  await p.click('#load-game'); await p.waitForTimeout(200);
  assert((await p.textContent('#status')).includes('not found'), 'HM: load error shown: ' + await p.textContent('#status'));
  assert((await p.evaluate(() => window.__calls)).join() === 'loadGame', 'HM: loadGame called');
  await b.close();
  // ---------------- shell
  const b2 = await chromium.launch(); p = await b2.newPage({ viewport: { width: 1280, height: 60 } });
  p.on('pageerror', e => errs.push('SH ' + e.message));
  await p.addInitScript(() => { window.__sw = []; window.api = { getSettings: async () => ({ accent: '#22d3ee', tabs: [{ id: 'swapper', label: 'Skin Swap' }, { id: 'qol', label: 'QoL Modding', subs: [{ id: 'noimpact', label: 'No Impact' }, { id: 'noshake', label: 'No Shake' }] }, { id: 'hitmarker', label: 'Hitmarker' }] }), tab: async () => 'swapper',
    switchTab: async id => { window.__sw.push(id); return id; }, win: async () => 1, onWinState() {}, onTab() {} }; });
  await p.goto('file://' + path.resolve(__dirname, '../app/shell/index.html')); await p.waitForSelector('.tab');
  assert((await p.$$('.tab')).length === 3, 'shell: 3 tabs'); assert(await p.getAttribute('.tab[data-tab="swapper"]', 'aria-selected') === 'true', 'shell: swapper selected');
  await p.click('.tab[data-tab="qol"]'); assert((await p.evaluate(() => window.__sw)).join() === 'qol', 'shell: switch'); await b2.close();
  if (errs.length) { console.log(errs.join('\n')); process.exit(1); } console.log('tool ui tests passed');
})().catch(e => { console.error(e); process.exit(1); });
