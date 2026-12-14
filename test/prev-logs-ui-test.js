// Skin Swap page: the "previous builds" log dropdown and "Copy all logs" (needs Playwright; run locally)
const { chromium } = require('playwright');
const path = require('path');
const assert = require('assert');
(async () => {
  const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1300, height: 900 } }); const errs = [];
  p.on('pageerror', e => errs.push(e.message));
  await p.addInitScript(() => {
    const cfg = { accent: '#c6f135', logHeight: 170 }; window.__copied = null;
    window.api = new Proxy({ getSettings: async () => ({ ...cfg }), setSettings: async x => Object.assign(cfg, x), env: async () => ({ exeFound: true, gameFound: true, usmapFound: true }),
      copyText: async t => { window.__copied = t; return true; }, onTask() { }, onSettings() { }, onWinState() { }, onLog() { } }, { get: (t, k) => k in t ? t[k] : (async () => ({})) });
  });
  await p.goto('file://' + path.join(__dirname, '..', 'app', 'features', 'swapper', 'renderer', 'index.html')); await p.waitForTimeout(500);
  const hidden = () => p.evaluate(() => ({ sel: document.querySelector('#prev-logs').hidden, all: document.querySelector('#btn-copyall').hidden }));
  assert.deepStrictEqual(await hidden(), { sel: true, all: true }, 'hidden before the second build');
  await p.evaluate(() => { pushLog('Building 1033: default <- skin 004 (sounds: 003) -> !X'); pushLog('line two'); clearLog(true); });
  assert.deepStrictEqual(await hidden(), { sel: false, all: false }, 'shown once there is an earlier build');
  await p.evaluate(() => { pushLog('Building 1041: default <- skin 301 (sounds: 301) -> !Y'); clearLog(true); pushLog('now'); });
  const opts = await p.evaluate(() => [...document.querySelector('#prev-logs').options].map(o => o.textContent));
  assert.strictEqual(opts.length, 3); assert.strictEqual(opts[0], 'This build');
  assert.ok(/1041: default <- skin 301$/.test(opts[1]) && /1033: default <- skin 004$/.test(opts[2]), opts.join('|'));
  // view an old build, then a new line brings the live log back
  const old = await p.evaluate(() => { viewLog(1); return document.querySelector('#log').innerText.replace(/\s+/g, ' '); });
  assert.ok(old.includes('1033: default') && old.includes('line two'), old);
  assert.ok(await p.evaluate(() => viewedLines().includes('line two') && !viewedLines().includes('now')), 'viewing the old build');
  await p.click('#btn-copy'); await p.waitForTimeout(100);
  const one = await p.evaluate(() => window.__copied); assert.ok(one.includes('line two') && !one.includes('now'), 'Copy log copies the viewed build');
  await p.evaluate(() => pushLog('live'));
  assert.strictEqual(await p.evaluate(() => S.view), -1);
  // Copy all logs: oldest first, every build under its own heading, the live one last
  await p.click('#btn-copyall'); await p.waitForTimeout(100);
  const all = await p.evaluate(() => window.__copied);
  const h = all.split('\n').filter(l => l.startsWith('====='));
  assert.strictEqual(h.length, 3, all);
  assert.ok(/1033: default <- skin 004 =====$/.test(h[0]) && /1041: default <- skin 301 =====$/.test(h[1]) && h[2] === '===== This build =====', h.join('|'));
  assert.ok(all.indexOf('line two') < all.indexOf('now') && all.indexOf('now') < all.indexOf('live'), 'order');
  // Clear throws the live log away without archiving it
  await p.evaluate(() => clearLog());
  assert.strictEqual(await p.evaluate(() => S.prev.length), 2);
  assert.deepStrictEqual(errs, []);
  console.log('prev logs ui test passed'); await b.close();
})().catch(e => { console.error('FAIL', e.message); process.exit(1); });
