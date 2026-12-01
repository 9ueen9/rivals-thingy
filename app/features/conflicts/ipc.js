'use strict';
/** Conflicts page: one `rivals-cli mods conflicts --assets --json` call, classified (merged by design vs real). Channels "cf:". */
const path = require('path');
const C = require('../../core');
const K = require('../../lib/conflicts');

const F = 'conflicts';
const emit = evt => C.emit(F, evt);
const lastFile = () => path.join(C.U(), 'conflicts-last.json');
let cancelled = false;

const names = () => ({ noShake: K.noShakeNames(C.loadSettings().nsModName), swap: K.readSwapNames(C.U()) });
const present = (report, at) => { const n = names(); return { at, result: K.classify(report, { noShakeNames: n.noShake, swapNames: n.swap }), names: n }; };

/** -> { ok, at, result } | { error } | { cancelled } | { error, busy } */
async function runCheck() {
  const e = C.env();
  if (!e.exeFound) return { error: 'rivals-cli.exe was not found. Set it in Settings.' };
  if (!e.gameFound) return { error: 'The Marvel Rivals folder was not found. Set it in Settings.' };
  let cli; try { cli = C.makeCli(F); C.acquire(F, 'scan'); } catch (err) { return { error: String(err && err.message || err), busy: true }; }
  cancelled = false; C.onScanCancel(F, () => { cancelled = true; });
  try {
    const report = await K.checkConflicts(cli);
    if (cancelled) return { cancelled: true };
    const at = Date.now(); C.writeJson(lastFile(), { at, report });
    return { ok: true, ...present(report, at) };
  } catch (err) {
    if (cancelled) return { cancelled: true };
    C.crashLog('conflicts ' + (err && err.stack || err)); return { error: String(err && err.message || err) };
  } finally { C.release(F); }
}

/** For main / the other tools: re-check quietly after a build (Settings > Conflicts) and update the Conflicts page. Never throws. */
async function checkAfterBuild() {
  try { if (!C.loadSettings().cfAfterBuild) return null; const r = await runCheck(); if (r && r.ok) emit({ type: 'report', ...r }); return r; } catch { return null; }
}

function register(h) {
  h('cf:check', () => runCheck());
  h('cf:last', () => {                    // the saved report, classified again with today's mod names
    const d = C.readJson(lastFile(), null);
    try { return d && d.report ? { ok: true, ...present(K.parseReport(d.report), d.at) } : { none: true }; } catch { return { none: true }; }
  });
}

module.exports = { id: F, register, checkAfterBuild, stop: () => { cancelled = true; C.cancelCli(F); } };
