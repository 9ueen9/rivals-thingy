'use strict';
/* Skin pictures for Skin Swap: per hero, read once from the game and kept in a small json next to the hero portraits.
   item_skin_<skinId>  = the square head icon (list thumbnails),  img_skin_<skinId> = the half body picture (the preview).
   Skins that have no picture (the default skins) simply have no entry. A report file says why a picture could not be made. */
const fs = require('fs');
const os = require('os');
const path = require('path');
const X = require('./extract');
const P = require('./portraits');

const VERSION = 's1', HEAD = { w: 64, h: 64 }, SHOW = { w: 360, h: 480 };
let running = new Map();

function walk(d, o = []) { let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { return o; } for (const e of es) { const f = path.join(d, e.name); e.isDirectory() ? walk(f, o) : o.push(f); } return o; }

/** the pictures in a folder tree -> { heads:{skinId:png}, shows:{skinId:png}, report:[lines] } */
function collect(dir) {
  const heads = {}, shows = {}, report = [];
  for (const f of walk(dir)) {
    const m = /^(item|img)_skin_(\d{7})\.uexp$/i.exec(path.basename(f)); if (!m) continue;
    const head = m[1].toLowerCase() === 'item', id = m[2];
    let r; try { const bf = f.replace(/\.uexp$/i, '.ubulk'); r = P.decodeTexture(fs.readFileSync(f), fs.existsSync(bf) ? fs.readFileSync(bf) : null, head ? HEAD : SHOW); } catch (e) { r = { why: 'error ' + e.message }; }
    if (r.png) (head ? heads : shows)[id] = r.png; else report.push(`${id} ${head ? 'head' : 'show'}: ${r.why}`);
  }
  return { heads, shows, report };
}

/** { heads:{skinId:dataUrl}, shows:{skinId:dataUrl} } for one hero (4 digit id). cacheDir: folder for the per hero json files */
function ensure({ cli, gameRoot, cacheDir, tmpDir, hero, jobs = 1, log = () => {} }) {
  if (!/^\d{4}$/.test(hero || '')) return Promise.resolve({ heads: {}, shows: {} });
  if (running.has(hero)) return running.get(hero);
  const job = (async () => {
    const containers = X.listContainers(gameRoot, true); if (!containers.length) return { heads: {}, shows: {} };
    const sig = X.signature(containers) + VERSION, file = path.join(cacheDir, `skinart-${hero}.json`);
    try { const c = JSON.parse(fs.readFileSync(file, 'utf8')); if (c && c.sig === sig) return { heads: c.heads || {}, shows: c.shows || {} }; } catch { /* read the game */ }
    const tmp = fs.mkdtempSync(path.join(tmpDir || os.tmpdir(), 'mr-skinart-'));
    try {
      const res = await X.extractPass({ cli, containers, out: tmp, filters: [`item_skin_${hero}`, `img_skin_${hero}`], emit: e => { if (e && e.type === 'log') log(e.line); }, cancelled: () => false, label: 'Skin pictures', jobs });
      const got = collect(tmp), url = b => 'data:image/png;base64,' + b.toString('base64'), out = { heads: {}, shows: {} };
      for (const [k, b] of Object.entries(got.heads)) out.heads[k] = url(b);
      for (const [k, b] of Object.entries(got.shows)) out.shows[k] = url(b);
      fs.mkdirSync(cacheDir, { recursive: true });
      fs.writeFileSync(path.join(cacheDir, 'skinart-report.txt'), `hero ${hero}: extracted ${res.extracted} file(s), ${Object.keys(out.heads).length} head(s), ${Object.keys(out.shows).length} preview(s)\n` + got.report.join('\n') + '\n');
      if (Object.keys(out.heads).length || Object.keys(out.shows).length) fs.writeFileSync(file, JSON.stringify({ sig, at: new Date().toISOString(), ...out }));
      return out;
    } finally { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch { /* temp folder */ } }
  })().finally(() => running.delete(hero));
  running.set(hero, job); return job;
}
module.exports = { ensure, collect };
