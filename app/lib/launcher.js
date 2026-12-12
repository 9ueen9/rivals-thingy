'use strict';
/**
 * Launch Marvel Rivals without its launcher window (the Rivals Toolkit's "Skip Launcher": the game's own `launch_record` file, "0" = go straight into the game),
 * through the store the game came from: Steam, Epic or Loading Bay.
 */
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const GAME_EXE = 'Marvel-Win64-Shipping.exe';
const SKIP = new Set(['0', '-1']);
const norm = p => String(p || '').replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();

/** is the game running? (the shipping exe, as the Toolkit checks - the launcher exe does not count) */
function isRunning() {
  return new Promise(res => {
    try { cp.execFile('tasklist', ['/FI', 'IMAGENAME eq ' + GAME_EXE, '/NH', '/FO', 'CSV'], { windowsHide: true, timeout: 8000 }, (e, out) => res(!e && String(out).toLowerCase().includes(GAME_EXE.toLowerCase()))); }
    catch { res(false); }
  });
}

function epicUrl(root) {
  const base = path.join(process.env.ProgramData || 'C:\\ProgramData', 'Epic', 'EpicGamesLauncher', 'Data', 'Manifests');
  let es = []; try { es = fs.readdirSync(base); } catch { return null; }
  for (const f of es) {
    if (!/\.item$/i.test(f)) continue;
    let j; try { j = JSON.parse(fs.readFileSync(path.join(base, f), 'utf8')); } catch { continue; }
    const mine = /^MarvelRivals$/i.test(j.AppName || '') || /^Marvel Rivals$/i.test(j.DisplayName || '') || norm(j.InstallLocation) === norm(root);
    if (!mine || !j.CatalogNamespace || !j.CatalogItemId || !j.AppName) continue;
    return `com.epicgames.launcher://apps/${j.CatalogNamespace}%3A${j.CatalogItemId}%3A${j.AppName}?action=launch&silent=true`;
  }
  return null;
}
function loadingBayHas(root) {
  try {
    const out = cp.execFileSync('reg', ['query', 'HKCU\\Software\\LoadingBay\\LoadingBayInstaller\\game\\31'], { windowsHide: true, timeout: 5000, encoding: 'utf8' });
    return out.toLowerCase().includes(norm(root));
  } catch { return false; }
}
/** the address that starts the game in its store, or null when the store cannot be told */
function launchUrl(root) {
  const p = norm(root);
  if (/\\steamapps\\/.test(p)) return 'steam://rungameid/2767030';
  const e = epicUrl(root); if (e) return e;
  if (loadingBayHas(root)) return 'loadingbay://mygame/?gameId=31';
  return null;
}

/** make the game skip its launcher: "0" in <game>/launch_record (already skipping = left as it is) */
function skipLauncher(root) {
  const f = path.join(root, 'launch_record');
  let cur = null; try { cur = fs.readFileSync(f, 'utf8').trim(); } catch { }
  if (cur !== null && SKIP.has(cur)) return;
  try { if (fs.existsSync(f) && (fs.statSync(f).mode & 0o200) === 0) throw new Error('read-only'); fs.writeFileSync(f, '0'); }
  catch (e) { throw new Error(/read-only|EPERM|EACCES/i.test(e.message) ? 'launch_record is read-only. Remove the read-only attribute and try again.' : 'Could not write launch_record: ' + e.message); }
}

module.exports = { isRunning, launchUrl, skipLauncher, GAME_EXE };
