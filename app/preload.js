'use strict';
// One preload for every view; the feature is passed on the command line (--feature=<id>). Each renderer keeps the flat window.api it was written for.
const { contextBridge, ipcRenderer } = require('electron');
const F = ((process.argv.find(a => a.startsWith('--feature=')) || '').split('=')[1]) || 'swapper';
const on = (ch, cb) => { const f = (_e, d) => cb(d); ipcRenderer.on(ch, f); return () => ipcRenderer.removeListener(ch, f); };
const inv = (ch, ...a) => ipcRenderer.invoke(ch, ...a);

const common = {
  getSettings: () => inv('settings:get', F), setSettings: p => inv('settings:set', p), env: () => inv('env:get'), usmapUpdate: () => inv('usmap:update'),
  pickFolder: (t, d) => inv('dialog:folder', t, d), pickFile: (t, f) => inv('dialog:file', t, f),
  openPath: p => inv('shell:open', p), copyText: t => inv('clipboard:write', t), onLayout: cb => on('layout', cb), layout: () => inv('layout:get'), viewBg: c => inv('view:bg', c), openMods: () => inv('mods:open'), exists: p => inv('fs:exists', p),
  roles: () => inv('roles:get'), portraits: () => inv('portraits:get'), abilityIcons: () => inv('abicons:get'), skinArt: h => inv('skin:art', h),
  win: a => inv('win:do', a), onTask: cb => on('task:event', cb), onWinState: cb => on('win:state', cb),
  // Refresh button: stops this page's running scan (never a build). -> { state: 'idle' | 'stopped' | 'build' | 'other', by? }
  refresh: () => inv('scan:refresh', F),
  // fires when another page (Settings) changed a setting; payload = the keys that changed
  onSettings: cb => on('settings:changed', cb)
};
const API = {
  swapper: {
    ...common,
    idsInfo: () => inv('swap:ids:info'), idsUpdate: () => inv('swap:ids:update'), startPython: () => inv('swap:python:start'),
    scan: (force, fresh) => inv('swap:scan', { force: !!force, fresh: !!fresh }), clearCache: () => inv('swap:cache:clear'),
    hero: a => inv('swap:hero', a), preflight: a => inv('swap:preflight', a),
    build: a => inv('swap:build:start', a), cancel: () => inv('swap:build:cancel'), uninstall: n => inv('swap:mod:uninstall', n), modsEnable: a => inv('swap:mods:enable', a), modsList: () => inv('swap:mods:list'), modsBroken: l => inv('swap:mods:broken', l), modsFix: l => inv('swap:mods:fix', l), modsDelete: l => inv('swap:mods:delete', l),
    mvpRecheck: () => inv('swap:mvp:recheck'), sfxState: p => inv('ns:sfx:state', p), sfxFix: p => inv('ns:sfx:fix', p)
  },
  noimpact: {
    ...common,
    scan: () => inv('ni:scan'), rebuildCandidates: (kw, na) => inv('ni:candidates:rebuild', { keywords: kw, nonAbility: na }),
    getProfile: () => inv('ni:profile:get'), saveProfile: p => inv('ni:profile:save', p),
    markReviewed: () => inv('ni:profile:review'), resetPreset: () => inv('ni:profile:reset'),
    importFolder: () => inv('ni:profile:importFolder'), importProfile: () => inv('ni:profile:importFile'), exportProfile: sel => inv('ni:profile:export', sel),
    build: sel => inv('ni:build:start', sel), cancel: () => inv('ni:build:cancel'), verify: () => inv('ni:verify:run'),
    editMods: () => inv('ni:edit:mods'), modsEnable: a => inv('swap:mods:enable', a), editLoad: p => inv('ni:edit:load', p), editApply: p => inv('ni:edit:apply', p), editNames: p => inv('ni:edit:names', p)
  },
  noshake: {
    ...common,
    state: () => inv('ns:state'), scan: () => inv('ns:scan'), toggle: p => inv('ns:toggle', p),
    build: () => inv('ns:build:start'), cancel: () => inv('ns:build:cancel'), uninstall: () => inv('ns:uninstall'), auto: () => inv('ns:auto'),
    editMods: () => inv('ns:edit:mods'), modsEnable: a => inv('swap:mods:enable', a), editLoad: p => inv('ns:edit:load', p), editApply: p => inv('ns:edit:apply', p), editCurves: p => inv('ns:edit:curves', p),
    sfxState: p => inv('ns:sfx:state', p), sfxFix: p => inv('ns:sfx:fix', p)
  },
  hitmarker: {
    openFiles: () => inv('hm:open-files'), saveZip: (name, data) => inv('hm:save-zip', name, data), saveFolder: (name, files) => inv('hm:save-folder', name, files),
    scan: force => inv('hm:scan', { force: !!force }), clearCache: () => inv('hm:cache:clear'), install: (name, files) => inv('hm:install', name, files), cancel: () => inv('hm:cancel'),
    env: () => inv('env:get'), openMods: () => inv('mods:open'), copyText: t => inv('clipboard:write', t), win: a => inv('win:do', a), getSettings: () => inv('settings:get', F), setSettings: p => inv('settings:set', p), onTask: cb => on('task:event', cb),
    refresh: () => inv('scan:refresh', F), onSettings: cb => on('settings:changed', cb)
  },
  display: {
    ...common,
    // GameUserSettings.ini (resolution + window mode); a Rust-only page (channels ds:*)
    state: () => inv('ds:state'), apply: p => inv('ds:apply', p), savePreset: p => inv('ds:preset:save', p), deletePreset: id => inv('ds:preset:delete', id), setInstant: on => inv('ds:instant', !!on), setReadOnly: on => inv('ds:readonly', !!on), setRatio: r => inv('ds:ratio', r), restore: () => inv('ds:restore'), gameMod: p => inv('ds:mod', p)
  },
  ingame: {
    ...common,
    // our in-game swapper mod (pps + an extra features mod + the swapper in one mod), its library of swaps and the live link to the running game (channels ig:*); a Rust-only page
    state: () => inv('ig:state'), setSources: p => inv('ig:src', p), build: () => inv('ig:build'), unbuild: () => inv('ig:unbuild'), cancel: () => inv('ig:cancel'),
    find: p => inv('ig:find', p || {}), gameLog: () => inv('ig:log'), libAdd: names => inv('ig:lib-add', names), libRemove: id => inv('ig:lib-remove', id), libSync: () => inv('ig:lib-sync'),
    pick: (hero, id) => inv('ig:pick', { hero, id: id || '' }), setRes: p => inv('ig:res', p), setRatio: r => inv('ds:ratio', r)
  },
  cvars: {
    ...common,
    // CVar slider builder; a Rust-only page (channels cv:*)
    state: () => inv('cv:state'), save: (list, build) => inv('cv:save', list, build)
  },
  fmenu: {
    ...common,
    // what the in-game F8 menu offers and what the mod keeps locked (channels fm:*); a Rust-only page
    state: () => inv('fm:state'), save: list => inv('fm:save', list), apply: p => inv('fm:apply', p), applyAll: () => inv('fm:apply-all')
  },
  settings: {
    ...common,
    idsInfo: () => inv('swap:ids:info'), idsUpdate: () => inv('swap:ids:update'), startPython: () => inv('swap:python:start'),
    mvpSync: () => inv('swap:mvp:sync'), mvpRecheck: () => inv('swap:mvp:recheck'), clearSwapCache: () => inv('swap:cache:clear'), clearHitmarkerCache: () => inv('hm:cache:clear'), speedInfo: () => inv('speed:info'),
    dataDir: () => inv('app:datadir'), presetExport: () => inv('preset:export'), presetImport: () => inv('preset:import')
  },
  conflicts: {
    ...common,
    check: () => inv('cf:check'), last: () => inv('cf:last')
  },
  shell: {
    setSettings: p => inv('settings:set', p), viewBg: c => inv('view:bg', c), setSide: w => inv('shell:side', w), getSettings: () => inv('settings:get', 'shell'), tab: () => inv('shell:tab:get'), gameState: () => inv('game:state'), launchGame: () => inv('game:launch'), onGame: cb => on('shell:game', cb), switchTab: id => inv('shell:tab:set', id), win: a => inv('win:do', a),
    onWinState: cb => on('win:state', cb), onTab: cb => on('shell:tab', cb), onBusy: cb => on('shell:busy', cb), onSettings: cb => on('settings:changed', cb)
  }
};
contextBridge.exposeInMainWorld('api', API[F] || API.swapper);
