'use strict';
/**
 * Turns the engine's loose output folder into an installed mod with rivals-cli, the same way MR No Impact builds its mod:
 * build under a temporary name, check it against the game, and only then replace the old mod (a backup copy is kept).
 *
 *   mods pack <folder> --to <Name>Build_9999999_P --overwrite     (loose files -> IoStore mod in ~mods)
 *   mods check <Name>Build_9999999_P                              (every package reads back, every import exists)
 *   mods overrides <Name>Build_9999999_P                          (packages that replace the game's still match its layout)
 *   mods copy / delete / rename                                   (backup, remove the old mod, give the new one its name)
 */
const fs = require('fs');
const path = require('path');

const SUFFIX = /_\d+_P$/;
const stagingName = final => final.replace(SUFFIX, m => 'Build' + m);   // Punisher_501_9999999_P -> Punisher_501Build_9999999_P
/** `mods check` text -> the steps with their detail lines: [{status:'ok'|'warn'|'fail', name, lines:[...]}] */
function checkSteps(out) {
  const steps = []; let cur = null;
  for (const raw of String(out || '').split(/\r?\n/)) {
    const m = /^\s{2,6}(ok|warn|fail)\s+(.+?)\s*$/i.exec(raw);
    if (m) { cur = { status: m[1].toLowerCase(), name: m[2], lines: [] }; steps.push(cur); continue; }
    if (/^\s*\d+ ok\b/i.test(raw)) { cur = null; continue; }
    if (cur && raw.trim()) cur.lines.push(raw.trim());
  }
  return steps;
}
/** checks about HOW a mod is packed - never waived. The others read the content of the packages: when every package has the game's own layout and only the zeroed values differ, a flag there is in the game's files, not in what we changed. */
const PACKING_CHECK = /pak|load order|combined|translation|obfusc|container|signature/i;
function waivable(out) { const bad = checkSteps(out).filter(x => x.status === 'fail'); return { bad, ok: bad.length > 0 && bad.every(x => !PACKING_CHECK.test(x.name)) }; }
/** the checks that did not pass, by name, with what they say (the plain output only keeps its last lines) */
function logCheckProblems(log, out) {
  const steps = checkSteps(out).filter(x => x.status !== 'ok');
  for (const x of steps) { log(`  ${x.status}  ${x.name}`, x.status === 'fail' ? 'err' : 'warn'); x.lines.slice(0, 6).forEach(l => log('      ' + (l.length > 300 ? l.slice(0, 300) + '...' : l), 'dim')); if (x.lines.length > 6) log(`      ... ${x.lines.length - 6} more line(s)`, 'dim'); }
  return steps;
}
const lastLines = (text, n) => String(text || '').split(/\r?\n/).map(l => l.trimEnd()).filter(Boolean).slice(-n);


/** the .uasset/.uexp pairs of the sound edits (default skin's Animations / Weapons folders) under a built mod folder */
function soundPairs(dir) {
  const out = [];
  const walk = d => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); if (e.isDirectory()) walk(f); else if (/\.uasset$/i.test(e.name) && /[\\/]\d{4}001[\\/](Animations|Weapons)[\\/]/i.test(f)) out.push(f.replace(/\.uasset$/i, '')); } };
  try { walk(dir); } catch { /* none */ }
  return out;
}

/** packs every file of the mod alone and reports the ones the packer crashes on (a diagnostic: it changes nothing in the mod) */
async function findCrashers(ctx, packArgs, log) {
  const { cli, srcDir } = ctx, all = [];
  const walk = d => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); if (e.isDirectory()) walk(f); else if (/\.uasset$/i.test(e.name)) all.push(f.replace(/\.uasset$/i, '')); } };
  const diag = packArgs[packArgs.indexOf('--to') + 1] + 'Diag', tmp = srcDir.replace(/[\\/]+$/, '') + '_one';
  try {
    walk(srcDir); if (!all.length || all.length > 150) return;
    log(`Packing each of the ${all.length} files alone to find the one the packer cannot read...`, 'warn');
    const bad = [];
    for (const b of all) {
      if (ctx.cancelled && ctx.cancelled()) break;
      fs.rmSync(tmp, { recursive: true, force: true });
      const rel = path.relative(srcDir, b);
      for (const x of ['.uasset', '.uexp', '.ubulk']) if (fs.existsSync(b + x)) { const dst = path.join(tmp, rel + x); fs.mkdirSync(path.dirname(dst), { recursive: true }); fs.copyFileSync(b + x, dst); }
      const r = await cli.run(['mods', 'pack', tmp, '--to', diag, '--overwrite']);
      if (r.error && /panicked|out of bounds/i.test(String(r.error))) bad.push(rel.replace(/\\/g, '/'));
    }
    if (bad.length) { log(`The packer crashes on these ${bad.length} file(s) when packed alone:`, 'err'); bad.slice(0, 20).forEach(f => log('  ' + f, 'err')); log('Send me this list. A skin whose files the game has changed in a way the packer cannot convert yet may need a newer rivals-cli.', 'warn'); }
    else log('No single file crashes alone; it is a combination of files. Send me this log.', 'warn');
  } catch (e) { log('Could not test the files one by one: ' + e.message, 'warn'); }
  finally { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch {} try { await cli.run(['mods', 'delete', diag]); } catch {} }
}
async function recoverPack(ctx, packArgs, log) {
  const { cli, srcDir } = ctx, cand = soundPairs(srcDir);
  if (!cand.length) return null;
  log(`The packer crashed on one of the files. Looking for the file that does it (${cand.length} sound-edited animation file(s) are suspects)...`, 'warn');
  const side = srcDir.replace(/[\\/]+$/, '') + '_skipped';
  const exts = ['.uasset', '.uexp', '.ubulk'], moved = new Map();
  const away = b => { const dst = path.join(side, path.relative(srcDir, b)); fs.mkdirSync(path.dirname(dst), { recursive: true }); for (const x of exts) if (fs.existsSync(b + x)) fs.renameSync(b + x, dst + x); moved.set(b, dst); };
  const back = b => { const dst = moved.get(b); for (const x of exts) if (fs.existsSync(dst + x)) fs.renameSync(dst + x, b + x); moved.delete(b); };
  try {
    cand.forEach(away);
    let last = await cli.run(packArgs);
    if (last.error) { log('Still failing without the sound edits, so they are not the cause.', 'err'); [...moved.keys()].forEach(back); await findCrashers(ctx, packArgs, log); return null; }
    for (const b of cand) {
      if (ctx.cancelled && ctx.cancelled()) break;
      back(b); const t = await cli.run(packArgs);
      if (t.error) away(b); else last = t;
    }
    const skipped = [...moved.keys()].map(b => path.basename(b));
    log(skipped.length ? `Packed without the sound change in: ${skipped.join(', ')} (those animations keep the default skin's sounds).` : 'Packed with every file.', skipped.length ? 'warn' : 'ok');
    last = await cli.run(packArgs);           // the last pack above may have been a failed try, so pack the final set once more
    return { pk: last, skipped };
  } catch (e) { log('Could not look for the file: ' + e.message, 'warn'); [...moved.keys()].forEach(b => { try { back(b); } catch {} }); return null; }
}

/** `mods overrides NAME` (text) -> {packages, matching, other:[{pkg, verdict}], changes} */
function parseOverrides(text) {
  const lines = String(text || '').split(/\r?\n/); const res = { packages: 0, matching: 0, other: [], changes: 0 };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    if (/^ {2}\S.*\(\w+/.test(l) && /\.(uasset|umap)\b/i.test(l)) {
      res.packages++;
      const verdict = (lines[i + 1] || '').trim();
      if (/matches the game's current layout/i.test(verdict)) res.matching++; else res.other.push({ pkg: l.trim().split('  (')[0], verdict });
    }
    const m = /^\s+changes (\d+) value/.exec(l); if (m) res.changes += +m[1];
  }
  return res;
}

async function modExists(cli, name) {
  const r = await cli.run(['mods', 'delete', name, '--dry-run'], { json: true });
  const doc = r.docs.find(d => d && Array.isArray(d.results));
  return !!(doc && doc.results[0] && doc.results[0].ok);
}

/**
 * ctx = { cli, srcDir, modName, keepBackup, backupDir, verify, emit(evt), cancelled() }
 * -> { ok, installed, name, stage, verified }   (ok=false: nothing was installed or replaced)
 */
async function installMod(ctx) {
  const { cli, emit, cancelled } = ctx; const log = (line, level = '') => emit({ type: 'log', line, level });
  const final = ctx.modName, stage = stagingName(final);
  const result = { ok: false, installed: false, name: final, stage, verified: null };
  // an unfinished build must never stay in ~mods (the game would load it next to the old mod): every way out that does not install it removes it
  const dropStage = async () => { try { if (await modExists(cli, stage)) { const d = await cli.run(['mods', 'delete', stage]); log(d.error ? `could not remove the unfinished build ${stage}: ${d.error}` : `The unfinished build ${stage} was removed from ~mods.`, d.error ? 'warn' : 'dim'); } } catch (_) { /* nothing more to do */ } };
  if (!SUFFIX.test(final)) throw new Error('The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.');
  if (!fs.existsSync(ctx.srcDir)) throw new Error('The built mod folder is missing: ' + ctx.srcDir);

  if (await modExists(cli, stage)) {
    log(`removing leftover build ${stage}`, 'dim');
    const d = await cli.run(['mods', 'delete', stage]); if (d.error) throw new Error('Could not remove the old build mod: ' + d.error);
  }
  log(`Packing the mod with rivals-cli (mods pack, obfuscated) as ${stage}...`);
  const packArgs = ['mods', 'pack', ctx.srcDir, '--to', stage, '--overwrite', '--obfuscate'];
  let pk = await cli.run(packArgs);
  if (pk.error && /panicked|out of bounds/i.test(String(pk.error))) {
    // rivals-cli's converter crashed on one of the files. The sound edits in the animations are the only files that are changed byte by byte,
    // so those are the suspects: leave them out, then put them back one at a time and keep each one that still packs.
    const fixed = await recoverPack(ctx, packArgs, log);
    if (fixed) { pk = fixed.pk; result.skipped = fixed.skipped; }
  }
  if (pk.error) {
    log('mods pack failed: ' + pk.error, 'err');
    if (/panicked|out of bounds/i.test(String(pk.error)) && (ctx.usmap || cli.usmap)) log(`The packer reads the game with the mappings file ${path.basename(ctx.usmap || cli.usmap)}. After a game update an older one makes it crash like this: Settings > .usmap mappings > "Update now" fetches the newest, then build again.`, 'warn');
    await dropStage(); return result;
  }
  lastLines(pk.out, 3).forEach(l => log(l, 'dim'));
  if (cancelled()) { log('Cancelled.', 'warn'); await dropStage(); result.cancelled = true; return result; }

  if (ctx.verify) {
    log('Checking the new mod (mods check)...');
    const c = await cli.run(['mods', 'check', stage]);
    let waived = false;
    if (c.code !== 0) {
      log('check failed: ' + c.error, 'err');
      const shown = logCheckProblems(log, c.out); if (!shown.length) lastLines(c.out, 12).forEach(l => log('  ' + l, 'err'));
      if (ctx.waiveCheck && waivable(c.out).ok) { waived = true; log('Only checks about the package contents flag it. Going on: the layout check below must show every package as the game has it, with only the zeroed values different.', 'warn'); }
      else { log('The finished mod was NOT installed.', 'err'); await dropStage(); return result; }
    } else
    log('check: every package reads back and every import resolves', 'ok');
    log('Comparing with the game\'s current layout (mods overrides)...');
    const o = await cli.run(['mods', 'overrides', stage]);
    if (o.error && !o.out && waived) { log('verify: ' + o.error + ' - the mod was NOT installed.', 'err'); await dropStage(); return result; }
    if (o.error && !o.out) log('verify: ' + o.error, 'warn');
    else {
      const v = parseOverrides(o.out); result.verified = v;
      if (waived && v.other.length) { log(`verify: ${v.other.length} package(s) do not match the game's layout - the mod was NOT installed:`, 'err'); v.other.slice(0, 10).forEach(x => log(`  ${x.pkg}: ${x.verdict}`, 'err')); await dropStage(); return result; }
      if (v.other.length) {
        // A swap replaces a skin's Blueprints with ANOTHER skin's, so a different layout from the game's copy is expected
        // (imports / properties differ between skins). This is reported, but it does not stop the install: `mods check` above
        // is what proves the mod reads back and every import resolves.
        log(`note: ${v.other.length} replaced package(s) are laid out differently from the game's copy - expected when one skin's Blueprints replace another's`, 'warn');
        v.other.slice(0, 10).forEach(x => log(`  ${x.pkg}: ${x.verdict}`, 'dim'));
      } else
      log(`verify: all ${v.matching} overriding package(s) match the game's current layout`, 'ok');
    }
  } else log('Verification is switched off in Settings', 'dim');

  // install: keep the old mod until the new one is complete, then swap
  if (await modExists(cli, final)) {
    if (ctx.keepBackup && ctx.backupDir) {
      fs.mkdirSync(ctx.backupDir, { recursive: true });
      const b = await cli.run(['mods', 'copy', final, '--to', ctx.backupDir + path.sep, '--overwrite']);   // an older backup of the same mod is replaced by this newer one
      if (b.error) { log('backup failed: ' + b.error + ' - the old mod was left in place', 'err'); await dropStage(); return result; }
      log('old mod backed up to ' + ctx.backupDir, 'dim');
    }
    const d = await cli.run(['mods', 'delete', final]);
    if (d.error) { log('could not remove the old mod: ' + d.error, 'err'); await dropStage(); return result; }
  }
  const rn = await cli.run(['mods', 'rename', stage, '--to', final]);
  if (rn.error) { log(`rename failed: ${rn.error}. The new mod is installed as "${stage}".`, 'warn'); result.name = stage; result.ok = true; result.installed = true; return result; }
  log(`Installed ${final} in the game's ~mods folder`, 'ok');
  result.ok = true; result.installed = true;
  return result;
}

/** Removes an installed mod by name (used by "Uninstall"). */
async function uninstallMod(cli, name) {
  if (!(await modExists(cli, name))) return { ok: false, error: `No mod named ${name} in ~mods` };
  const d = await cli.run(['mods', 'delete', name]);
  return d.error ? { ok: false, error: d.error } : { ok: true };
}

module.exports = { checkSteps, waivable, logCheckProblems, _recover: recoverPack, _crashers: findCrashers, SUFFIX, stagingName, parseOverrides, modExists, installMod, uninstallMod };
