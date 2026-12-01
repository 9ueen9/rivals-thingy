'use strict';
// Opens every page in headless Chromium with a stub window.api and reports script errors on load and on pressing Refresh.
// Needs the `playwright` package (dev only). Not part of the shipped app.
const path = require('path');
const { chromium } = require('playwright');
const APP = path.join(__dirname, '..', 'app');
const PAGES = ['swapper', 'noimpact', 'noshake', 'hitmarker', 'conflicts', 'settings'];
const SETTINGS = { accent: '#c6f135', zoom: 1, logHeight: 170, source: 'game', install: true, obfuscate: true, verify: true, keepBackup: true, speed: 'balanced', target: '001', sfx: 'same', nsHeroes: ['1059', '1041', '1057', '1031'], nsOff: [], nsHeroOff: [], nsInterp: true, version: '4.0.0', keywords: ['Hit'], nonAbility: [], navOpen: {}, pages: [] };
const ENV = { exe: 'C:/x/rivals-cli.exe', exeFound: true, gameRoot: 'C:/g', gameFound: true, usmap: 'C:/u.usmap', usmapFound: true, usmapFrom: 'bundled', modsDir: 'C:/g/~mods', modsFound: true, oodle: true, fromToolkit: {} };
const stub = `(() => {
  const S = ${JSON.stringify(SETTINGS)}, E = ${JSON.stringify(ENV)}, calls = [];
  const dflt = {
    getSettings: S, env: E, refresh: { state: 'idle' }, state: { status: { kind: 'never', text: 'No mod built yet.' }, plan: null }, last: null, speedInfo: { speed: 'balanced', limits: { light: 1, balanced: 4, fast: 8 }, cpus: 16 },
    idsInfo: { kind: 'bundled', path: 'x', meta: {} }, dataDir: 'C:/data', scan: { heroes: [], childBps: 0, plan: null, candidates: [] }, getProfile: { selected: [] }, check: { ok: true, report: { groups: [], asset_conflicts: [], mods_scanned: 0 } }
  };
  window.__calls = calls;
  window.api = new Proxy({}, { get: (_, k) => {
    if (k === 'then') return undefined;
    if (/^on[A-Z]/.test(String(k))) return () => () => {};
    return (...a) => { calls.push(String(k)); const v = dflt[k]; return Promise.resolve(v === undefined ? {} : JSON.parse(JSON.stringify(v))); };
  } });
})();`;
(async () => {
  const b = await chromium.launch(); let bad = 0;
  for (const id of PAGES) {
    const pg = await b.newPage({ viewport: { width: 1100, height: 760 } }); const errs = [];
    pg.on('pageerror', e => errs.push('pageerror: ' + e.message)); pg.on('console', m => { if (m.type() === 'error') errs.push('console: ' + m.text()); });
    await pg.addInitScript(stub);
    await pg.goto('file://' + path.join(APP, 'features', id, 'renderer', 'index.html')); await pg.waitForTimeout(500);
    const hasRefresh = await pg.$('#btn-refresh');
    if (hasRefresh) { await hasRefresh.click().catch(e => errs.push('click: ' + e.message)); await pg.waitForTimeout(400); }
    const stopHidden = id === 'settings' || id === 'conflicts' || await pg.evaluate(() => { const b = document.getElementById('btn-stop'); return !!b && getComputedStyle(b).display === 'none'; });
    const hasBar = !!(await pg.$('.pagebar'));
    const noTitlebar = !(await pg.$('#titlebar, #menubar'));
    const css = await pg.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const ok = !errs.length && (id === 'settings' || id === 'conflicts' || hasRefresh) && hasBar && noTitlebar && stopHidden;
    console.log((ok ? 'ok  ' : 'FAIL') + ' ' + id + (hasRefresh ? ' [refresh]' : '') + (hasBar ? ' [pagebar]' : ' [NO pagebar]') + (noTitlebar ? '' : ' [old titlebar!]') + (stopHidden ? '' : ' [Cancel build visible while idle!]') + ' bg=' + css);
    for (const e of errs) console.log('      ' + e);
    if (!ok) bad++; await pg.close();
  }
  await b.close(); process.exit(bad ? 1 : 0);
})();
