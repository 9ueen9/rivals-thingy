const { chromium } = require('playwright'); const path = require('path');
(async () => {
  const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1240, height: 880 } });
  const errs = []; p.on('pageerror', e => errs.push(e.message)); p.on('console', m => m.type() === 'error' && errs.push(m.text()));
  await p.addInitScript(() => {
    const skins = [['301', 'Classic', 1], ['302', 'Noir', 1], ['303', 'Gold', 0]].map(([id, name, s]) => ({ id, name, complete: true, sounds: !!s, soundTable: !!s, animSounds: s ? 2 : 0, gas: false, missingKinds: [] }));
    let cfg = { accent: '#c6f135', source: 'game', install: true, keepLoose: false, outDir: '', logHeight: 188, logOpen: true, ids: 'x', target: '001', sfx: 'same', engineDir: 'E', cacheDir: 'C', version: '2.0.0' };
    window.__builds = [];
    const listeners = [];
    window.api = {
      getSettings: async () => ({ ...cfg }), setSettings: async p => { Object.assign(cfg, p); return cfg; },
      idsInfo: async () => ({ kind: 'online', path: 'p', at: 1, meta: { heroes: 40, skins: 700 } }), idsUpdate: async () => ({ ok: true, heroes: 40, skins: 700 }),
      env: async () => ({ exe: 'C:\\t\\rivals-cli.exe', exeFound: true, gameRoot: 'D:\\MarvelRivals', gameFound: true, usmap: 'x.usmap', usmapFound: true, modsFound: true, oodle: true, modsDir: 'm' }),
      startPython: async () => ({ ok: true, version: '3.12.0', python: 'py' }),
      scan: async () => { listeners.forEach(f => f({ type: 'log', line: 'Extracting', level: 'dim' })); return { heroes: [{ id: '9999', name: 'Testman', skinCount: 3, defaultOk: true, missing: [] }, { id: '1234', name: '', skinCount: 1, defaultOk: true, missing: [] }], bpFiles: 12 }; },
      hero: async a => ({ light: !!a.light, id: '9999', name: 'Testman', defaultOk: true, skins, animAssets: 1, hasGasRows: false, gasRows: [], gasDefault: false, soundSkins: ['301', '302'] }),
      preflight: async a => { window.__pre = a; return [{ level: 'info', text: 'ok' }]; },
      build: async a => { window.__builds.push(a); return { ok: true, installed: true, name: a.name }; },
      cancel: async () => 1, clearCache: async () => 1, pickFolder: async () => null, pickFile: async () => null, openPath: async () => true, openMods: async () => true, win: async () => 1,
      onTask: cb => listeners.push(cb), onWinState: () => {}
    };
  });
  await p.goto('file://' + path.resolve(__dirname, '../app/features/swapper/renderer/index.html'));
  await p.waitForSelector('.hero');
  const assert = (c, m) => { if (!c) { errs.push('ASSERT ' + m); } };
  assert(await p.$('#btn-settings') === null, 'sidebar settings removed');
  const order = await p.$$eval('#menubar button', bs => bs.map(b => b.textContent)); assert(order.join() === 'File,View,Settings,Help', 'nav order ' + order);
  await p.click('#btn-expand'); await p.waitForSelector('.skin'); assert((await p.$$('.hero.open')).length === 1, 'expand all opens named heroes only (unnamed excluded)');
  assert((await p.$$('.skin')).length === 3, 'skins listed after expand all'); await p.click('.skin[data-skin="304"], .skin[data-skin="303"]');
  assert((await p.textContent('#plan-title')).includes('Default'), 'default title');
  assert((await p.isVisible('#target-select')) === false, 'skin-to-replace selector is hidden');
  assert((await p.inputValue('#out-name')) === 'Testman_303_9999999_P', 'name ' + await p.inputValue('#out-name'));
  await p.waitForTimeout(200); assert(await p.evaluate(() => window.__pre.target) === '001', 'preflight target');
  await p.screenshot({ path: '/tmp/ui-plan.png' });
  await p.click('#btn-build'); await p.waitForTimeout(200);
  const bd = await p.evaluate(() => window.__builds[0]); assert(bd && bd.target === '001' && bd.newSkin === '303', 'build args ' + JSON.stringify(bd));
  // resizable log
  const h0 = await p.evaluate(() => document.querySelector('#bottom').getBoundingClientRect().height);
  const hb = await p.$eval('#log-resize', e => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + 4]; });
  await p.mouse.move(hb[0], hb[1]); await p.mouse.down(); await p.mouse.move(hb[0], hb[1] - 150, { steps: 5 }); await p.mouse.up();
  const h1 = await p.evaluate(() => document.querySelector('#bottom').getBoundingClientRect().height); assert(h1 > h0 + 120, `log resized ${h0}->${h1}`);
  await p.dblclick('#log-resize'); const h2 = await p.evaluate(() => document.querySelector('#bottom').getBoundingClientRect().height); assert(Math.abs(h2 - 188) < 2, 'log reset ' + h2);
  await p.click('#nav-settings'); await p.waitForSelector('#settings-view h1'); assert(await p.$eval('#nav-settings', e => e.classList.contains('on')), 'nav on');
  await p.screenshot({ path: '/tmp/ui-settings.png' });
  await p.click('#nav-settings'); assert(await p.$eval('#plan-view', e => !e.hidden), 'back to plan');
  console.log(errs.length ? 'FAIL\n' + errs.join('\n') : 'ui tests passed'); await b.close(); process.exit(errs.length ? 1 : 0);
})();
