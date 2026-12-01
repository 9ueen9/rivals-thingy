'use strict';
// Loads the vanilla Hitmarker / Reload widget files (game build S11.0, whose .uasset is larger than the one the tables were made from) into the page.
const path = require('path'), fs = require('fs');
const { chromium } = require('playwright');
const APP = path.join(__dirname, '..', 'app'), FX = path.join(__dirname, 'fixtures-hm');
(async () => {
  const b = await chromium.launch(), pg = await b.newPage(), errs = [];
  pg.on('pageerror', e => errs.push(e.message));
  await pg.addInitScript(`window.api = new Proxy({}, { get: (_, k) => k === 'then' ? undefined : /^on[A-Z]/.test(String(k)) ? () => () => {} : () => Promise.resolve(k === 'getSettings' ? { accent: '#c6f135', zoom: 1 } : {}) });`);
  await pg.goto('file://' + path.join(APP, 'features', 'hitmarker', 'renderer', 'index.html')); await pg.waitForTimeout(400);
  const files = [['WBP_Reticle_FeedBackUI_V2.uasset', 'Hit.uasset'], ['WBP_Reticle_FeedBackUI_V2.uexp', 'Hit.uexp'], ['WBP_Reticle_Reload.uasset', 'Reload.uasset'], ['WBP_Reticle_Reload.uexp', 'Reload.uexp']]
    .map(([n, f]) => ({ name: n, data: [...fs.readFileSync(path.join(FX, f))] }));
  const res = await pg.evaluate(fl => { loadFiles(fl.map(f => ({ name: f.name, data: new Uint8Array(f.data) }))); return { hit: [F.hit.ok, F.hit.err], rel: [F.rel.ok, F.rel.err] }; }, files);
  console.log(JSON.stringify(res), errs.join('|'));
  await b.close();
  if (!res.hit[0] || !res.rel[0] || errs.length) { console.log('FAIL'); process.exit(1); } console.log('hitmarker files ok');
})();
