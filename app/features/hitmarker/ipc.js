'use strict';
/** Hitmarker Tuner: file dialogs + save (as in the standalone tool), plus "Load from game" and "Install" through rivals-cli (channels prefixed "hm:"). */
const { app, dialog } = require('electron');
const path = require('path');
const fs = require('fs');
const C = require('../../core');
const X = require('../../lib/extract');
const { installMod, SUFFIX } = require('../../lib/install');

const F = 'hitmarker';
const { U, loadSettings, saveSettings, env } = C;
let cancelled = false;
const safeName = n => String(n || 'Hitmarker Custom').replace(/[\\/:*?"<>|]/g, '').trim() || 'Hitmarker Custom';
const walk = (d, o = []) => { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; };
const UI_HQ = /^pakchunk(UI|HQ)(-|_|$)/i;
const FILTERS = ['WBP_Reticle_FeedBackUI_V2', 'WBP_Reticle_Reload', 'img_reticle_reload_bar', 'img_reticle_reload_progressbg'];
const WANT = /^(WBP_Reticle_FeedBackUI_V2|WBP_Reticle_Reload|img_reticle_reload_bar|img_reticle_reload_progressbg)\.(uasset|uexp)$/i;

function writeFiles(root, files) {
  for (const f of files) {
    const rel = String(f.path).split('/').filter(Boolean);
    if (rel.some(p => p === '..' || p === '.' || p.includes(':'))) throw new Error('Unsafe path in export');
    const dest = path.join(root, ...rel);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.writeFileSync(dest, Buffer.from(f.data));
  }
}

function register(h) {
  h('hm:open-files', async () => {
    const s = loadSettings();
    const r = await dialog.showOpenDialog(C.ctx.win, {
      title: 'Open the vanilla .uasset and .uexp files', defaultPath: s.hmLastOpenDir || undefined, properties: ['openFile', 'multiSelections'],
      filters: [{ name: 'Unreal assets', extensions: ['uasset', 'uexp'] }, { name: 'All files', extensions: ['*'] }]
    });
    if (r.canceled || !r.filePaths.length) return [];
    saveSettings({ hmLastOpenDir: path.dirname(r.filePaths[0]) });
    return r.filePaths.map(p => ({ name: path.basename(p), data: new Uint8Array(fs.readFileSync(p)) }));
  });

  h('hm:save-zip', async (name, data) => {
    const s = loadSettings();
    const r = await dialog.showSaveDialog(C.ctx.win, { title: 'Save mod zip', defaultPath: path.join(s.hmLastSaveDir || app.getPath('documents'), safeName(name) + '.zip'), filters: [{ name: 'Zip archive', extensions: ['zip'] }] });
    if (r.canceled || !r.filePath) return { ok: false, canceled: true };
    fs.writeFileSync(r.filePath, Buffer.from(data));
    saveSettings({ hmLastSaveDir: path.dirname(r.filePath) });
    return { ok: true, path: r.filePath };
  });

  h('hm:save-folder', async (name, files) => {
    const s = loadSettings();
    const r = await dialog.showOpenDialog(C.ctx.win, { title: 'Choose where to create the mod folder', defaultPath: s.hmLastSaveDir || app.getPath('documents'), properties: ['openDirectory', 'createDirectory'] });
    if (r.canceled || !r.filePaths.length) return { ok: false, canceled: true };
    const root = path.join(r.filePaths[0], safeName(name));
    writeFiles(root, files);
    saveSettings({ hmLastSaveDir: r.filePaths[0] });
    return { ok: true, path: root };
  });

  // Scan: the reticle widgets live in the game's UI / HQ containers. They are extracted once into a cache and read from there
  // on every later start (the cache is dropped when those containers change, i.e. after a game update).
  h('hm:scan', async (opts) => {
    const force = !!(opts && opts.force);
    C.acquire(F, 'scan'); cancelled = false; C.onScanCancel(F, () => { cancelled = true; C.cancelCli(F); });
    const cache = new X.GameCache(path.join(U(), 'MRSwapperData', 'hm-game-extract'));
    try {
      const e = C.env();
      const all = e.gameFound ? X.listContainers(e.gameRoot, true) : [];
      const prim = all.filter(c => UI_HQ.test(c.name));
      const sig = X.signature(prim.length ? prim : all);
      const st = cache.readStamp();
      const readCache = () => walk(cache.dir).filter(f => WANT.test(path.basename(f))).map(f => ({ name: path.basename(f), data: new Uint8Array(fs.readFileSync(f)) }));
      const have = () => { const n = new Set(readCache().map(f => f.name.toLowerCase())); return n.has('wbp_reticle_feedbackui_v2.uasset') && n.has('wbp_reticle_feedbackui_v2.uexp') && n.has('wbp_reticle_reload.uasset') && n.has('wbp_reticle_reload.uexp'); };
      if (!force && st && st.sig === sig && have()) return { files: readCache(), cached: true, at: st.at, containers: st.containers || [] };
      if (!e.gameFound && !force && have()) return { files: readCache(), cached: true, stale: true, at: st && st.at, containers: (st && st.containers) || [], note: 'Game folder not found; using the saved copy.' };
      C.requireGame(); const cli = C.makeCli(F);
      cache.clear(); fs.mkdirSync(cache.dir, { recursive: true });
      const lines = []; const emit = evt => { if (evt.line) lines.push(evt.line); C.emit(F, evt); };
      const run = list => C.serial(() => X.extractPass({ cli, containers: list, out: cache.dir, filters: FILTERS, emit, cancelled: () => cancelled, label: 'Hitmarker', jobs: C.jobLimit(loadSettings().speed) }));
      let used = prim, r = await run(prim.length ? prim : all);
      if (r.cancelled) throw new Error('Cancelled.');
      if (!have() && prim.length && prim.length < all.length) {            // not in UI / HQ on this build: look through the other containers too
        emit({ type: 'log', line: 'Not found in the UI / HQ containers, searching the other containers...', level: 'dim' });
        used = all; r = await run(all.filter(c => !UI_HQ.test(c.name)));
        if (r.cancelled) throw new Error('Cancelled.');
      }
      if (r.failedContainers && r.failedContainers.length && r.failedContainers.length === (used.length || 1) && !have()) throw new Error('rivals-cli could not read the game: ' + r.failedContainers[0].reason);
      try {
        const got = walk(cache.dir).map(f => path.relative(cache.dir, f).replace(/\\/g, '/')).sort();
        const want = ['WBP_Reticle_FeedBackUI_V2', 'WBP_Reticle_Reload', 'img_reticle_reload_bar', 'img_reticle_reload_progressbg'];
        const have1 = n => got.some(g => path.basename(g).toLowerCase().startsWith(n.toLowerCase() + '.'));
        fs.writeFileSync(path.join(U(), 'MRSwapperData', 'hm-scan-report.txt'), ['Searched: ' + used.map(c => c.name).join(', '), ...want.map(n => (have1(n) ? 'found   ' : 'MISSING ') + n), '', 'Everything matching "Reticle" / "Reload" that was extracted (' + got.length + '):', ...got].join('\r\n'));
      } catch { /* the report is only a help */ }
      if (!have()) { const missing = ['WBP_Reticle_FeedBackUI_V2', 'WBP_Reticle_Reload'].filter(n => !walk(cache.dir).some(f => path.basename(f).toLowerCase().startsWith(n.toLowerCase() + '.'))); cache.clear(); throw new Error('Not found in the game files: ' + missing.join(', ') + '. The game may have renamed or moved them; MRSwapperData\\hm-scan-report.txt lists what was found.' + 'The reticle widgets were not found in the game files.' + (lines.length ? ' ' + lines.slice(-2).join(' ') : '')); }
      const names = used.map(c => c.name), at = Date.now();
      cache.writeStamp({ sig, at, containers: names });
      return { files: readCache(), cached: false, at, containers: names };
    } catch (e) { if (cancelled) { cache.clear(); C.emit(F, { type: 'log', line: 'Scan stopped', level: 'dim' }); return { cancelled: true }; } throw e; }
    finally { C.release(F); }
  });
  h('hm:cache:clear', () => { new X.GameCache(path.join(U(), 'MRSwapperData', 'hm-game-extract')).clear(); return true; });

  // Packs the patched files (obfuscated), checks them and installs them into ~mods like the other tools do.
  h('hm:install', async (name, files) => {
    C.acquire(F); cancelled = false; let work = '';
    try {
      const s = loadSettings(), e = C.requireGame();
      let final = safeName(name).replace(/\s+/g, '');
      if (!SUFFIX.test(final)) final += '_9999999_P';
      work = path.join(U(), 'work', 'hm-' + Date.now()); writeFiles(work, files);
      const lines = []; const emit = evt => { if (evt.line) lines.push({ line: evt.line, level: evt.level || '' }); };
      const inst = await installMod({ cli: C.makeCli(F), srcDir: work, modName: final, keepBackup: s.keepBackup, backupDir: s.backupDir || path.join(U(), 'backups'), verify: s.verify, obfuscate: true, emit, cancelled: () => cancelled });
      return { ok: !!inst.ok, installed: !!inst.installed, name: inst.name || final, modsDir: e.modsDir, lines };
    } finally { C.release(F); if (work) try { fs.rmSync(work, { recursive: true, force: true }); } catch {} }
  });
  h('hm:cancel', () => { cancelled = true; C.cancelCli(F); return true; });
}

module.exports = { id: F, register, stop: () => C.cancelCli(F) };
