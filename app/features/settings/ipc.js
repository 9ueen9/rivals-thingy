'use strict';
/** Settings page: the merged settings of every tool. The values themselves go through the shared settings:get / settings:set handlers in main.js. */
const path = require('path');
const os = require('os');
const { dialog } = require('electron');
const C = require('../../core');

const NS_KEYS = ['nsOff', 'nsHeroOff', 'nsInterp', 'nsInterpHeroZero', 'nsInterpZero'];
const niFile = () => path.join(C.U(), 'noimpact-profile.json');
const FILTER = [{ name: 'Preset', extensions: ['json'] }];

const F = 'settings';

function register(h) {
  C.extras[F] = () => ({ cacheDir: path.join(C.U(), 'MRSwapperData', 'game-extract'), hmCacheDir: path.join(C.U(), 'MRSwapperData', 'hm-game-extract') });
  h('speed:info', () => ({ speed: C.loadSettings().speed || 'balanced', limits: { light: C.jobLimit('light'), balanced: C.jobLimit('balanced'), fast: C.jobLimit('fast') }, cpus: (os.cpus() || []).length }));
  h('app:datadir', () => C.U());
  // one file with the No Shake ability choices and the No Impact selection, to bring back for a new build
  h('preset:export', async () => {
    const r = await dialog.showSaveDialog(C.ctx.win, { title: 'Export preset', defaultPath: 'rivals-mods-preset.json', filters: FILTER });
    if (r.canceled) return null;
    const s = C.loadSettings(), ns = {}; for (const k of NS_KEYS) ns[k] = s[k];
    const ni = C.readJson(niFile(), null);
    C.writeJson(r.filePath, { app: 'Rivals Mods Suite preset', version: 1, noshake: ns, noimpact: { selected: ni && Array.isArray(ni.selected) ? ni.selected : null } });
    return r.filePath;
  });
  h('preset:import', async () => {
    const r = await dialog.showOpenDialog(C.ctx.win, { title: 'Import preset', filters: FILTER, properties: ['openFile'] });
    if (r.canceled) return null;
    const j = C.readJson(r.filePaths[0], null);
    if (!j || j.app !== 'Rivals Mods Suite preset') throw new Error('Not a preset file.');
    const ns = {}, src = j.noshake || {};
    for (const k of NS_KEYS) if (k in src) ns[k] = src[k];
    let impact = 0;
    if (j.noimpact && Array.isArray(j.noimpact.selected)) { const cur = C.readJson(niFile(), null) || { baseline: [] }; C.writeJson(niFile(), { ...cur, selected: [...new Set(j.noimpact.selected)] }); impact = j.noimpact.selected.length; }
    return { noshake: ns, impact };
  });
}

module.exports = { id: F, register, stop() {} };
