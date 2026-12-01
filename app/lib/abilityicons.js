'use strict';
/* Small ability icons for No Impact / No Shake: UI/Textures/Ability/<hero>/icon_<abilityId>.uasset, read from the game once (one pass for all heroes),
   decoded to small PNGs and kept in one json in the data folder. A report file says why an icon could not be made. */
const fs = require('fs');
const os = require('os');
const path = require('path');
const X = require('./extract');
const P = require('./portraits');

const VERSION = 'a3', BOX = { w: 96, h: 96 }, BIG = { w: 192, h: 192 };
let running = null;

function walk(d, o = []) { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; }

/** icons in a folder tree -> { map:{abilityId:png, 'big:'+abilityId:png}, report:[lines] }.
 *  small: UI/Textures/Ability first, then the team-up icons (MarvelGAS ... /AbilityIcon); icon_<id> before icon_<id>_1.. before *_weapon.
 *  big (hover preview): MarvelGAS ... /Big_AbilityIcon */
function collect(dir) {
  const cands = {}, bigs = {};
  for (const f of walk(dir)) {
    const m = /^icon_(\d{6})(?:_(\w+))?\.uexp$/i.exec(path.basename(f)); if (!m) continue;
    const big = /[\\/]Big_AbilityIcon[\\/]/i.test(f), gas = /MarvelGAS/i.test(f);
    const rank = (!m[2] ? 0 : /weapon/i.test(m[2]) ? 9 : 1) + (gas && !big ? 20 : 0);
    ((big ? bigs : cands)[m[1]] = (big ? bigs : cands)[m[1]] || []).push({ rank, name: m[2] || '', file: f });
  }
  const map = {}, report = [];
  const pick = (group, box, key, label) => {
    for (const id of Object.keys(group).sort()) {
      const why = [];
      for (const c of group[id].sort((a, b) => a.rank - b.rank || (a.name < b.name ? -1 : 1))) {
        let r; try { const bf = c.file.replace(/\.uexp$/i, '.ubulk'); r = P.decodeTexture(fs.readFileSync(c.file), fs.existsSync(bf) ? fs.readFileSync(bf) : null, box); } catch (e) { r = { why: 'error ' + e.message }; }
        if (r.png) { map[key + id] = r.png; break; }
        why.push(`${path.basename(c.file)}: ${r.why}`);
      }
      if (!map[key + id]) report.push(`${label}${id}: FAILED ${why.join(' | ')}`);
    }
  };
  pick(cands, BOX, '', ''); pick(bigs, BIG, 'big:', 'big ');
  return { map, report };
}

/** { abilityId: 'data:image/png;base64,...' }; {} when the game is not found */
function ensure({ cli, gameRoot, cacheFile, tmpDir, jobs = 1, log = () => {} }) {
  if (running) return running;
  running = (async () => {
    const containers = X.listContainers(gameRoot, true); if (!containers.length) return {};
    const sig = X.signature(containers) + VERSION;
    try { const c = JSON.parse(fs.readFileSync(cacheFile, 'utf8')); if (c && c.sig === sig && c.map && Object.keys(c.map).length) return c.map; } catch { /* read the game */ }
    const tmp = fs.mkdtempSync(path.join(tmpDir || os.tmpdir(), 'mr-abicons-'));
    try {
      const res = await X.extractPass({ cli, containers, out: tmp, filters: ['UI/Textures/Ability/', 'Common/Textures/AbilityIcon/', 'Common/Textures/Big_AbilityIcon/'], emit: e => { if (e && e.type === 'log') log(e.line); }, cancelled: () => false, label: 'Ability icons', jobs });
      const got = collect(tmp), map = {};
      for (const [id, b] of Object.entries(got.map)) map[id] = 'data:image/png;base64,' + b.toString('base64');
      try { fs.mkdirSync(path.dirname(cacheFile), { recursive: true }); fs.writeFileSync(path.join(path.dirname(cacheFile), 'abilityicons-report.txt'), `extracted ${res.extracted} file(s), ${Object.keys(map).filter(k => !k.startsWith('big:')).length} icon(s), ${Object.keys(map).filter(k => k.startsWith('big:')).length} big\n` + got.report.join('\n') + '\n'); } catch { /* report is optional */ }
      if (Object.keys(map).length) fs.writeFileSync(cacheFile, JSON.stringify({ sig, at: new Date().toISOString(), map }));
      return map;
    } finally { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch { /* temp folder */ } }
  })().finally(() => { running = null; });
  return running;
}
module.exports = { ensure, collect };
