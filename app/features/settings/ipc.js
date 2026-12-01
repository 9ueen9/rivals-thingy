'use strict';
/** Settings page: the merged settings of every tool. The values themselves go through the shared settings:get / settings:set handlers in main.js. */
const path = require('path');
const os = require('os');
const C = require('../../core');

const F = 'settings';

function register(h) {
  C.extras[F] = () => ({ cacheDir: path.join(C.U(), 'MRSwapperData', 'game-extract'), hmCacheDir: path.join(C.U(), 'MRSwapperData', 'hm-game-extract') });
  h('speed:info', () => ({ speed: C.loadSettings().speed || 'balanced', limits: { light: C.jobLimit('light'), balanced: C.jobLimit('balanced'), fast: C.jobLimit('fast') }, cpus: (os.cpus() || []).length }));
  h('app:datadir', () => C.U());
}

module.exports = { id: F, register, stop() {} };
