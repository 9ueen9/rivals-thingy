'use strict';
/** No Impact: scan Niagara systems, keep a selection profile, build the mod with `asset sweep` (channels are prefixed "ni:"). */
const { dialog, app } = require('electron');
const path = require('path');
const fs = require('fs');
const C = require('../../core');
const P = require('./plan');
const { build, parseOverrides } = require('./build');
const EDIT = require('./edit');
const AN = require('../noshake/abilitynames');

const F = 'noimpact';
const { U, readJson, writeJson, loadSettings, saveSettings, env } = C;
const emit = evt => C.emit(F, evt);
const DATA = path.join(__dirname, 'data');
const PRESET = JSON.parse(fs.readFileSync(path.join(DATA, 'preset.json'), 'utf8'));
const PRESET_KEYS = PRESET.paths.map(P.keyOf);
const HERO_BASE = JSON.parse(fs.readFileSync(path.join(DATA, 'heroes.json'), 'utf8'));
const HEROES = { ...HERO_BASE };
const refreshHeroes = () => require('../../lib/heroes').refresh(HEROES, HERO_BASE, C.heroFiles());
let cancelled = false;
const S = { index: new Map(), all: [], scanned: false };

// the selection profile lives next to settings.json; the standalone MR No Impact's profile is picked up once
const profileFile = () => path.join(U(), 'noimpact-profile.json');
function legacyProfile() {
  for (const n of ['MR No Impact', 'mr-no-impact']) {
    const p = readJson(path.join(app.getPath('appData'), n, 'profile.json'), null);
    if (p && Array.isArray(p.selected)) return p;
  }
  return null;
}
const profile = () => { const p = readJson(profileFile(), null) || legacyProfile(); return p && Array.isArray(p.selected) ? p : { selected: [...PRESET_KEYS], baseline: [] }; };
const saveProfile = p => writeJson(profileFile(), p);

function candidates(keywords) {
  const p = profile(), st = loadSettings();
  const cands = P.buildCandidates({ index: S.index, keywords, nonAbility: st.nonAbility, selected: new Set(p.selected), preset: PRESET_KEYS, baseline: new Set(p.baseline) });
  const all = cands.map(c => ({ ...c, named: !!HEROES[c.hero], heroName: HEROES[c.hero] || ('Hero ' + c.hero) }));
  // non-ability assets and unnamed heroes are only scanned when the setting is on
  return st.niOther ? all : all.filter(c => c.group === 'ability' && c.named);
}
function collectUassets(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const f = path.join(dir, e.name);
    if (e.isDirectory()) collectUassets(f, out); else if (/\.uasset$/i.test(e.name)) out.push(f);
  }
  return out;
}
const keyFromFile = f => { const n = f.replace(/\\/g, '/'); const m = /(Marvel\/(?:Content|Plugins)\/.*)\.uasset$/i.exec(n); return m ? m[1].toLowerCase() : null; };

function register(h0) {
  const h = (name, fn) => h0(name, (...a) => { refreshHeroes(); return fn(...a); });
  C.extras[F] = () => ({ presetName: PRESET.name, presetCount: PRESET.count, userData: U() });
  h('ni:profile:get', () => { const p = profile(); return { selected: p.selected, presetCount: PRESET_KEYS.length }; });
  h('ni:profile:save', p => { const cur = profile(); saveProfile({ ...cur, selected: [...new Set(p.selected)] }); return true; });
  h('ni:profile:review', () => { const p = profile(); p.baseline = candidates(loadSettings().keywords).filter(c => !c.missing).map(c => c.key); saveProfile(p); return true; });
  h('ni:profile:reset', () => { const p = profile(); saveProfile({ ...p, selected: [...PRESET_KEYS] }); return { selected: [...PRESET_KEYS] }; });
  h('ni:candidates:rebuild', o => { const patch = Array.isArray(o) ? { keywords: o } : { keywords: o.keywords, nonAbility: o.nonAbility }; saveSettings(patch); return { candidates: candidates(loadSettings().keywords) }; });

  h('ni:scan', async () => {
    const cli = C.makeCli(F); C.acquire(F, 'scan'); cancelled = false; C.onScanCancel(F, () => { cancelled = true; C.cancelCli(F); });        // (cli first: a failure to create it must not leave the lock taken)
    try {
      emit({ type: 'log', line: 'Listing Niagara systems in the game files (rivals-cli asset list)...' });
      const t0 = Date.now(); const r = await cli.run(['asset', 'list', 'game', '--filter', '/NS_'], { json: true });
      const list = r.docs.find(Array.isArray);
      if (cancelled) { emit({ type: 'log', line: 'Scan stopped', level: 'dim' }); return { cancelled: true }; }
      if (!list) throw new Error(r.error || 'rivals-cli returned no list');
      S.index = P.buildIndex(list); S.all = [...S.index.values()]; S.scanned = true;
      const prof = profile(); if (!prof.baseline.length) { // first scan: everything currently present counts as already reviewed
        prof.baseline = candidates(loadSettings().keywords).filter(c => !c.missing).map(c => c.key); saveProfile(prof); }
      const cands = candidates(loadSettings().keywords);
      emit({ type: 'log', line: `Found ${S.all.length} character Niagara systems (${((Date.now() - t0) / 1000).toFixed(1)}s), ${cands.length} listed`, level: 'ok' });
      return { candidates: cands, systems: S.all.length };
    } catch (e) { if (cancelled) { emit({ type: 'log', line: 'Scan stopped', level: 'dim' }); return { cancelled: true }; } throw e; }
    finally { C.release(F); }
  });

  h('ni:build:start', async keys => {
    if (!S.scanned) throw new Error('Scan the game first.');
    const cli = C.makeCli(F); C.acquire(F); cancelled = false; const s = loadSettings();
    try {
      const allKeys = keys;
      if (!s.niOther) { const ok = new Set(candidates(s.keywords).map(c => c.key)); keys = keys.filter(k => ok.has(k)); }
      const missing = keys.filter(k => !S.index.has(k));
      if (missing.length) emit({ type: 'log', line: `${missing.length} selected effect(s) no longer exist in the game and are skipped`, level: 'warn' });
      const selectedPaths = keys.filter(k => S.index.has(k)).map(k => S.index.get(k));
      saveProfile({ ...profile(), selected: [...new Set(allKeys)] });
      const res = await build({ cli, jobs: C.jobLimit(s.speed), selectedPaths, allSystems: S.all, modName: s.modName, keepBackup: s.keepBackup, backupDir: s.backupDir || path.join(U(), 'backups'),
        verify: s.verify, obfuscate: s.obfuscate, emit, cancelled: () => cancelled, pathOf: k => S.index.get(k) });
      res.skippedMissing = missing.length; emit({ type: 'done', result: res }); return res;
    } finally { C.release(F); }
  });
  h('ni:build:cancel', () => { cancelled = true; C.cancelCli(F); return true; });
  h('ni:verify:run', async () => {
    const s = loadSettings(); const c = C.makeCli(F); const r = await c.run(['mods', 'overrides', s.modName]);
    if (r.error && !r.out) throw new Error(r.error);
    return parseOverrides(r.out);
  });

  // ---- Edit: switch effects of the installed mod on or off in place (no rebuild, no check)
  h('ni:edit:mods', async () => { const s = loadSettings(); const mods = await require('../noshake/edit').listMods(C.makeCli(F)); return { mods, current: s.modName }; });
  h('ni:edit:load', async p => {
    const mod = String(p && p.mod || ''); if (!mod) throw new Error('Pick a mod first.');
    const cli = C.makeCli(F); C.acquire(F, 'edit');
    try {
      emit({ type: 'log', line: `Reading what ${mod} changes (mods overrides)...` });
      const names = readJson(path.join(U(), 'ni-ability-names.json'), {});
      const t0 = Date.now();
      const items = (await EDIT.loadMod(cli, mod, U())).map(it => ({ ...it, heroName: HEROES[it.hero] || '', label: names[it.ability] || '' }));
      // the effects of the last scan that the mod does not hold (left out when it was built): listed so they can be switched on without a rebuild
      let absent = 0, noScan = false;
      if (S.scanned) {
        const have = new Set(items.map(i => P.keyOf(i.path)));
        for (const c of candidates(loadSettings().keywords)) {
          if (c.missing || have.has(P.keyOf(c.path))) continue; have.add(P.keyOf(c.path)); absent++;
          items.push({ path: P.withExt(c.path), name: c.name, hero: c.hero, ability: (/\/(\d{6})\//.exec(c.path) || /\/NS_(\d{6})_/i.exec(c.path) || [])[1] || '', area: c.area, cb: c.cb, on: false, gone: false, absent: true, masks: [], heroName: HEROES[c.hero] || '', label: '' });
        }
        for (const it of items) if (it.absent) it.label = names[it.ability] || '';
      } else noScan = true;
      emit({ type: 'log', line: `${mod}: ${items.filter(i => !i.gone && !i.absent).length} effect(s) in the mod${items.some(i => i.gone) ? `, ${items.filter(i => i.gone).length} switched off earlier` : ''}${absent ? `, ${absent} more of the game not in it` : ''}${noScan ? ' (scan the game on the Main tab to list the effects it does not hold)' : ''} (${((Date.now() - t0) / 1000).toFixed(1)}s)`, level: 'ok' });
      return { mod, items, heroes: [...new Set(items.map(i => i.hero).filter(Boolean))] };
    } finally { C.release(F); }
  });
  h('ni:edit:apply', async p => {
    const s = loadSettings(); const cli = C.makeCli(F); C.acquire(F, 'edit'); cancelled = false;
    try {
      const res = await EDIT.applyEdits({ cli, dir: U(), mod: String(p.mod || ''), on: p.on || [], off: p.off || [], keepBackup: s.keepBackup, backupDir: s.backupDir || path.join(U(), 'backups'), emit, cancelled: () => cancelled });
      return res;
    } finally { C.release(F); }
  });
  // ability names (the game's string tables), read in the background and kept in a small file
  h('ni:edit:names', async p => {
    const heroes = (p && p.heroes || []).filter(x => /^\d{4}$/.test(x)); const file = path.join(U(), 'ni-ability-names.json'), have = readJson(file, {}), done = readJson(file + '.heroes', []);
    const todo = heroes.filter(x => !done.includes(x)); if (!todo.length) return { names: have, read: 0 };
    const cli = C.makeCli(F); const r = await AN.load({ cli, heroes: todo, jobs: C.jobLimit(loadSettings().speed) });
    const en = AN.english(); const names = { ...have, ...r.names, ...en }; writeJson(file, names); writeJson(file + '.heroes', [...new Set([...done, ...todo.filter(x => !r.missing.includes(x))])]);
    return { names, read: r.read, missing: r.missing };
  });
  h('ni:profile:importFolder', async () => {
    const r = await dialog.showOpenDialog(C.ctx.win, { title: 'Folder of an extracted mod (contains Marvel/Content/...)', properties: ['openDirectory'] });
    if (r.canceled) return null;
    const keys = [...new Set(collectUassets(r.filePaths[0]).map(keyFromFile).filter(Boolean))];
    return { keys, folder: r.filePaths[0] };
  });
  h('ni:profile:importFile', async () => {
    const r = await dialog.showOpenDialog(C.ctx.win, { title: 'Import selection', filters: [{ name: 'Selection', extensions: ['json'] }], properties: ['openFile'] });
    if (r.canceled) return null; const j = readJson(r.filePaths[0], null);
    if (!j || !Array.isArray(j.selected)) throw new Error('Not a selection file.'); return { keys: j.selected.map(P.keyOf) };
  });
  h('ni:profile:export', async sel => {
    const r = await dialog.showSaveDialog(C.ctx.win, { title: 'Export selection', defaultPath: 'no-impact-selection.json', filters: [{ name: 'Selection', extensions: ['json'] }] });
    if (r.canceled) return null; writeJson(r.filePath, { app: 'Rivals Mods Suite (No Impact)', selected: sel }); return r.filePath;
  });
}

module.exports = { id: F, register, stop: () => C.cancelCli(F) };
