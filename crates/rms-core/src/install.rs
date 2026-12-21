//! Turns a loose output folder into an installed mod with rivals-cli (port of lib/install.js): build under a temporary name, check it against the game,
//! and only then replace the old mod (a backup copy is kept).
//!   mods pack <folder> --to <Name>Build_9999999_P --overwrite --obfuscate   mods check <stage>   mods overrides <stage>   mods copy / delete / rename
use crate::cli::Cli;
use crate::extract::Event;
use crate::json::V;
use std::fs;
use std::path::{Path, PathBuf};

pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
pub type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);

/// /_\d+_P$/ (case sensitive): -> index of the leading `_`
pub fn suffix_at(s: &str) -> Option<usize> {
    let b = s.as_bytes(); if b.len() < 4 || b[b.len() - 1] != b'P' || b[b.len() - 2] != b'_' { return None; }
    let end = b.len() - 2; let mut i = end; while i > 0 && b[i - 1].is_ascii_digit() { i -= 1; }
    if i == end || i == 0 || b[i - 1] != b'_' { return None; } Some(i - 1)
}
pub fn has_suffix(s: &str) -> bool { suffix_at(s).is_some() }
/// Punisher_501_9999999_P -> Punisher_501Build_9999999_P
pub fn staging_name(f: &str) -> String { match suffix_at(f) { Some(i) => format!("{}Build{}", &f[..i], &f[i..]), None => f.to_string() } }
/// the steps of a `mods check` text with their detail lines: (status, name, lines)
pub fn check_steps(out: &str) -> Vec<(String, String, Vec<String>)> {
    let mut steps: Vec<(String, String, Vec<String>)> = vec![]; let mut open = false;
    for raw in out.lines() {
        let t = raw.trim(); let ind = raw.len() - raw.trim_start().len();
        let mut w = t.splitn(2, char::is_whitespace); let first = w.next().unwrap_or("").to_lowercase(); let rest = w.next().unwrap_or("").trim();
        if (2..=6).contains(&ind) && ["ok", "warn", "fail"].contains(&first.as_str()) && !rest.is_empty() { steps.push((first, rest.to_string(), vec![])); open = true; continue; }
        if t.chars().next().map_or(false, |c| c.is_ascii_digit()) && t.split_whitespace().nth(1).map_or(false, |x| x.trim_end_matches(',') == "ok") { open = false; continue; }
        if open && !t.is_empty() { if let Some(s) = steps.last_mut() { s.2.push(t.to_string()); } }
    }
    steps
}
/// checks about HOW a mod is packed are never waived; the others read the package contents
pub fn waivable(out: &str) -> bool {
    let bad: Vec<_> = check_steps(out).into_iter().filter(|s| s.0 == "fail").collect();
    !bad.is_empty() && bad.iter().all(|s| { let n = s.1.to_lowercase(); !["pak", "load order", "combined", "translation", "obfusc", "container", "signature"].iter().any(|k| n.contains(k)) })
}
/// logs the checks that did not pass, by name, with what they say; false when there were none to show
pub fn log_check_problems(emit: Emit, out: &str) -> bool {
    let steps: Vec<_> = check_steps(out).into_iter().filter(|s| s.0 != "ok").collect();
    for (st, name, lines) in &steps { log(emit, &format!("  {st}  {name}"), if st == "fail" { "err" } else { "warn" });
        for l in lines.iter().take(6) { let l: String = if l.chars().count() > 300 { l.chars().take(300).collect::<String>() + "..." } else { l.clone() }; log(emit, &format!("      {l}"), "dim"); }
        if lines.len() > 6 { log(emit, &format!("      ... {} more line(s)", lines.len() - 6), "dim"); } }
    !steps.is_empty()
}
fn last_lines(t: &str, n: usize) -> Vec<String> { let v: Vec<String> = t.lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect(); let s = v.len().saturating_sub(n); v[s..].to_vec() }
fn log(emit: Emit, line: &str, level: &str) { emit(Event::Log { line: line.to_string(), level: level.to_string() }); }
fn crashed(e: &str) -> bool { let l = e.to_lowercase(); l.contains("panicked") || l.contains("out of bounds") }
fn walk(d: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut es: Vec<_> = fs::read_dir(d)?.flatten().collect(); es.sort_by_key(|e| e.file_name());
    for e in es { let f = e.path(); if f.is_dir() { walk(&f, out)?; } else { out.push(f); } } Ok(())
}
fn ext_is(f: &Path, e: &str) -> bool { f.extension().map_or(false, |x| x.to_string_lossy().eq_ignore_ascii_case(e)) }
fn strip_ext(f: &Path) -> PathBuf { f.with_extension("") }
/// /[\\/]\d{4}001[\\/](Animations|Weapons)[\\/]/i
fn in_default_skin_folder(p: &str) -> bool {
    let n = p.replace('\\', "/"); let b = n.as_bytes();
    for i in 0..b.len() { if b[i] != b'/' || i + 8 >= b.len() { continue; }
        let d = &b[i + 1..i + 8]; if !(d[..4].iter().all(|c| c.is_ascii_digit()) && &d[4..7] == b"001") || b.get(i + 8) != Some(&b'/') { continue; }
        let rest = n[i + 9..].to_ascii_lowercase(); if rest.starts_with("animations/") || rest.starts_with("weapons/") { return true; } }
    false
}
/// the .uasset/.uexp pairs of the sound edits (default skin's Animations / Weapons folders) under a built mod folder, without the extension
pub fn sound_pairs(dir: &Path) -> Vec<PathBuf> {
    let mut all = vec![]; let _ = walk(dir, &mut all);
    all.into_iter().filter(|f| ext_is(f, "uasset") && in_default_skin_folder(&f.to_string_lossy())).map(|f| strip_ext(&f)).collect()
}

pub struct Ctx<'a> { pub cli: &'a Cli, pub src_dir: PathBuf, pub mod_name: String, pub keep_backup: bool, pub backup_dir: String, pub verify: bool, pub usmap: String, pub emit: Emit<'a>, pub cancelled: Cancelled<'a>, pub waive_check: bool }

fn trim_slash(p: &Path) -> String { p.to_string_lossy().trim_end_matches(|c| c == '/' || c == '\\').to_string() }
/// packs every file of the mod alone and reports the ones the packer crashes on (a diagnostic: it changes nothing in the mod)
fn find_crashers(ctx: &Ctx, pack_args: &[String]) {
    let (cli, emit) = (ctx.cli, ctx.emit);
    let diag = format!("{}Diag", pack_args.iter().position(|a| a == "--to").map(|i| pack_args[i + 1].clone()).unwrap_or_default()); let tmp = PathBuf::from(format!("{}_one", trim_slash(&ctx.src_dir)));
    let res = (|| -> Result<(), String> {
        let mut files = vec![]; walk(&ctx.src_dir, &mut files).map_err(|e| e.to_string())?;
        let all: Vec<PathBuf> = files.into_iter().filter(|f| ext_is(f, "uasset")).map(|f| strip_ext(&f)).collect();
        if all.is_empty() || all.len() > 150 { return Ok(()); }
        log(emit, &format!("Packing each of the {} files alone to find the one the packer cannot read...", all.len()), "warn");
        let mut bad: Vec<String> = vec![];
        for b in &all {
            if (ctx.cancelled)() { break; }
            let _ = fs::remove_dir_all(&tmp); let rel = b.strip_prefix(&ctx.src_dir).unwrap_or(b).to_path_buf();
            for x in ["uasset", "uexp", "ubulk"] { let src = PathBuf::from(format!("{}.{x}", b.display())); if src.exists() { let dst = tmp.join(format!("{}.{x}", rel.display())); if let Some(d) = dst.parent() { let _ = fs::create_dir_all(d); } fs::copy(&src, &dst).map_err(|e| e.to_string())?; } }
            let r = cli.run(&["mods", "pack", &tmp.to_string_lossy(), "--to", &diag, "--overwrite"], false);
            if crashed(&r.error) { bad.push(rel.to_string_lossy().replace('\\', "/")); }
        }
        if !bad.is_empty() {
            log(emit, &format!("The packer crashes on these {} file(s) when packed alone:", bad.len()), "err"); for f in bad.iter().take(20) { log(emit, &format!("  {f}"), "err"); }
            log(emit, "Send me this list. A skin whose files the game has changed in a way the packer cannot convert yet may need a newer rivals-cli.", "warn");
        } else { log(emit, "No single file crashes alone; it is a combination of files. Send me this log.", "warn"); }
        Ok(())
    })();
    if let Err(e) = res { log(emit, &format!("Could not test the files one by one: {e}"), "warn"); }
    let _ = fs::remove_dir_all(&tmp); let _ = cli.run(&["mods", "delete", &diag], false);
}
/// the packer crashed: leave the sound-edited animation files out, then put them back one at a time and keep each one that still packs.
/// -> (the last pack, the names left out)
fn recover_pack(ctx: &Ctx, pack_args: &[String]) -> Option<(crate::cli::Res, Vec<String>)> {
    let (cli, emit) = (ctx.cli, ctx.emit); let cand = sound_pairs(&ctx.src_dir); if cand.is_empty() { return None; }
    log(emit, &format!("The packer crashed on one of the files. Looking for the file that does it ({} sound-edited animation file(s) are suspects)...", cand.len()), "warn");
    let side = PathBuf::from(format!("{}_skipped", trim_slash(&ctx.src_dir))); let exts = ["uasset", "uexp", "ubulk"];
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let away = |b: &PathBuf, moved: &mut Vec<(PathBuf, PathBuf)>| -> std::io::Result<()> {
        let dst = side.join(b.strip_prefix(&ctx.src_dir).unwrap_or(b)); if let Some(d) = dst.parent() { fs::create_dir_all(d)?; }
        for x in exts { let s = PathBuf::from(format!("{}.{x}", b.display())); if s.exists() { fs::rename(&s, format!("{}.{x}", dst.display()))?; } }
        moved.retain(|m| &m.0 != b); moved.push((b.clone(), dst)); Ok(())
    };
    let back = |b: &PathBuf, moved: &mut Vec<(PathBuf, PathBuf)>| -> std::io::Result<()> {
        if let Some(i) = moved.iter().position(|m| &m.0 == b) { let dst = moved[i].1.clone(); for x in exts { let s = PathBuf::from(format!("{}.{x}", dst.display())); if s.exists() { fs::rename(&s, format!("{}.{x}", b.display()))?; } } moved.remove(i); } Ok(())
    };
    let pa: Vec<&str> = pack_args.iter().map(|s| s.as_str()).collect();
    let all_back = |moved: &mut Vec<(PathBuf, PathBuf)>| { let keys: Vec<PathBuf> = moved.iter().map(|m| m.0.clone()).collect(); for k in keys { let _ = back(&k, moved); } };
    let r = (|| -> std::io::Result<Option<(crate::cli::Res, Vec<String>)>> {
        for b in &cand { away(b, &mut moved)?; }
        let mut last = cli.run(&pa, false);
        if !last.error.is_empty() { log(emit, "Still failing without the sound edits, so they are not the cause.", "err"); all_back(&mut moved); find_crashers(ctx, pack_args); return Ok(None); }
        for b in &cand {
            if (ctx.cancelled)() { break; }
            back(b, &mut moved)?; let t = cli.run(&pa, false);
            if !t.error.is_empty() { away(b, &mut moved)?; } else { last = t; }
        }
        let skipped: Vec<String> = moved.iter().map(|m| m.0.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
        if skipped.is_empty() { log(emit, "Packed with every file.", "ok"); } else { log(emit, &format!("Packed without the sound change in: {} (those animations keep the default skin's sounds).", skipped.join(", ")), "warn"); }
        last = cli.run(&pa, false);           // the last pack above may have been a failed try, so pack the final set once more
        Ok(Some((last, skipped)))
    })();
    match r { Ok(v) => v, Err(e) => { log(emit, &format!("Could not look for the file: {e}"), "warn"); all_back(&mut moved); None } }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Overrides { pub packages: i64, pub matching: i64, pub other: Vec<(String, String)>, pub changes: i64 }
impl Overrides { pub fn to_v(&self) -> V { V::obj_of(vec![("packages", V::Int(self.packages)), ("matching", V::Int(self.matching)), ("other", V::Arr(self.other.iter().map(|(p, v)| V::obj_of(vec![("pkg", V::s(p)), ("verdict", V::s(v))])).collect())), ("changes", V::Int(self.changes))]) } }
fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }
/// /^ {2}\S.*\(\w+/ and /\.(uasset|umap)\b/i
pub fn is_package_line(l: &str) -> bool {
    let c: Vec<char> = l.chars().collect(); if c.len() < 4 || c[0] != ' ' || c[1] != ' ' || c[2].is_whitespace() { return false; }
    if !(3..c.len() - 1).any(|i| c[i] == '(' && is_word(c[i + 1])) { return false; }
    let low = l.to_ascii_lowercase();
    for e in [".uasset", ".umap"] { let mut from = 0; while let Some(p) = low[from..].find(e) { let end = from + p + e.len(); if low[end..].chars().next().map_or(true, |x| !is_word(x)) { return true; } from = from + p + 1; } }
    false
}
/// /^\s+changes (\d+) value/
fn changes_in(l: &str) -> Option<i64> {
    let t = l.trim_start(); if t.len() == l.len() { return None; }
    let r = t.strip_prefix("changes ")?; let d: String = r.chars().take_while(|c| c.is_ascii_digit()).collect(); if d.is_empty() || !r[d.len()..].starts_with(" value") { return None; } d.parse().ok()
}
/// `mods overrides NAME` (text) -> packages / matching / other / changes
pub fn parse_overrides(text: &str) -> Overrides {
    let lines: Vec<&str> = text.lines().collect(); let mut res = Overrides::default();
    for (i, l) in lines.iter().enumerate() {
        if is_package_line(l) {
            res.packages += 1; let verdict = lines.get(i + 1).map(|x| x.trim()).unwrap_or("");
            if verdict.to_lowercase().contains("matches the game's current layout") { res.matching += 1; } else { res.other.push((l.trim().split("  (").next().unwrap_or("").to_string(), verdict.to_string())); }
        }
        if let Some(n) = changes_in(l) { res.changes += n; }
    }
    res
}

pub fn mod_exists(cli: &Cli, name: &str) -> bool {
    let r = cli.run(&["mods", "delete", name, "--dry-run"], true);
    r.docs.iter().find(|d| matches!(d.get("results"), Some(V::Arr(_)))).and_then(|d| d.get("results")).and_then(|a| a.arr().first()).and_then(|x| x.get("ok")).map_or(false, |x| x.truthy())
}

#[derive(Debug, Default, Clone)]
pub struct Installed { pub ok: bool, pub installed: bool, pub name: String, pub stage: String, pub verified: Option<Overrides>, pub skipped: Option<Vec<String>>, pub cancelled: bool, pub steps: String }
impl Installed {
    pub fn to_v(&self) -> V {
        let mut o = vec![("ok", V::Bool(self.ok)), ("installed", V::Bool(self.installed)), ("name", V::s(&self.name)), ("stage", V::s(&self.stage)), ("verified", self.verified.as_ref().map_or(V::Null, |v| v.to_v()))];
        if let Some(s) = &self.skipped { o.push(("skipped", V::strs(s))); } if self.cancelled { o.push(("cancelled", V::Bool(true))); } V::obj_of(o)
    }
}

/// -> Installed (ok=false: nothing was installed or replaced); Err for a bad name or a missing folder
pub fn install_mod(ctx: &Ctx) -> Result<Installed, String> {
    let (cli, emit) = (ctx.cli, ctx.emit); let fin = ctx.mod_name.clone(); let stage = staging_name(&fin);
    let mut result = Installed { name: fin.clone(), stage: stage.clone(), ..Default::default() };
    // an unfinished build must never stay in ~mods (the game would load it next to the old mod): every way out that does not install it removes it
    let drop_stage = || { if mod_exists(cli, &stage) { let d = cli.run(&["mods", "delete", &stage], false); if d.error.is_empty() { log(emit, &format!("The unfinished build {stage} was removed from ~mods."), "dim"); } else { log(emit, &format!("could not remove the unfinished build {stage}: {}", d.error), "warn"); } } };
    if !has_suffix(&fin) { return Err("The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.".into()); }
    if !ctx.src_dir.exists() { return Err(format!("The built mod folder is missing: {}", ctx.src_dir.display())); }

    if mod_exists(cli, &stage) {
        log(emit, &format!("removing leftover build {stage}"), "dim");
        let d = cli.run(&["mods", "delete", &stage], false); if !d.error.is_empty() { return Err(format!("Could not remove the old build mod: {}", d.error)); }
    }
    log(emit, &format!("Packing the mod with rivals-cli (mods pack, obfuscated) as {stage}..."), "");
    let t_pack = std::time::Instant::now(); let (mut s_check, mut s_cmp) = (0.0f64, 0.0f64);
    let pack_args: Vec<String> = ["mods", "pack", &ctx.src_dir.to_string_lossy(), "--to", &stage, "--overwrite", "--obfuscate"].iter().map(|s| s.to_string()).collect();
    let pa: Vec<&str> = pack_args.iter().map(|s| s.as_str()).collect();
    let mut pk = cli.run(&pa, false);
    if !pk.error.is_empty() && crashed(&pk.error) {
        // rivals-cli's converter crashed on one of the files. The sound edits in the animations are the only files that are changed byte by byte,
        // so those are the suspects: leave them out, then put them back one at a time and keep each one that still packs.
        if let Some((p, sk)) = recover_pack(ctx, &pack_args) { pk = p; result.skipped = Some(sk); }
    }
    if !pk.error.is_empty() {
        log(emit, &format!("mods pack failed: {}", pk.error), "err");
        let um = if ctx.usmap.is_empty() { cli.usmap.lock().unwrap().clone() } else { ctx.usmap.clone() };
        if crashed(&pk.error) && !um.is_empty() {
            let base = Path::new(&um).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(um.clone());
            log(emit, &format!("The packer reads the game with the mappings file {base}. After a game update an older one makes it crash like this: Settings > .usmap mappings > \"Update now\" fetches the newest, then build again."), "warn");
        }
        drop_stage(); return Ok(result);
    }
    let s_pack = t_pack.elapsed().as_secs_f64();
    for l in last_lines(&pk.out, 3) { log(emit, &l, "dim"); }
    if (ctx.cancelled)() { log(emit, "Cancelled.", "warn"); drop_stage(); result.cancelled = true; return Ok(result); }

    if ctx.verify {
        log(emit, "Checking the new mod (mods check)...", "");
        let t_c = std::time::Instant::now(); let c = cli.run(&["mods", "check", &stage], false); s_check = t_c.elapsed().as_secs_f64();
        let mut waived = false;
        if c.code != 0 {
            log(emit, &format!("check failed: {}", c.error), "err");
            if !log_check_problems(emit, &c.out) { for l in last_lines(&c.out, 12) { log(emit, &format!("  {l}"), "err"); } }
            if ctx.waive_check && waivable(&c.out) { waived = true; log(emit, "Only checks about the package contents flag it. Going on: the layout check below must show every package as the game has it, with only the zeroed values different.", "warn"); }
            else { log(emit, "The finished mod was NOT installed.", "err"); drop_stage(); return Ok(result); }
        } else { log(emit, "check: every package reads back and every import resolves", "ok"); }
        log(emit, "Comparing with the game's current layout (mods overrides)...", "");
        let t_o = std::time::Instant::now(); let o = cli.run(&["mods", "overrides", &stage], false); s_cmp = t_o.elapsed().as_secs_f64();
        if !o.error.is_empty() && o.out.is_empty() && waived { log(emit, &format!("verify: {} - the mod was NOT installed.", o.error), "err"); drop_stage(); return Ok(result); }
        if !o.error.is_empty() && o.out.is_empty() { log(emit, &format!("verify: {}", o.error), "warn"); }
        else {
            let v = parse_overrides(&o.out);
            if waived && !v.other.is_empty() { log(emit, &format!("verify: {} package(s) do not match the game's layout - the mod was NOT installed:", v.other.len()), "err"); for (p, vd) in v.other.iter().take(10) { log(emit, &format!("  {p}: {vd}"), "err"); } drop_stage(); return Ok(result); }
            if !v.other.is_empty() {
                // A swap replaces a skin's Blueprints with ANOTHER skin's, so a different layout from the game's copy is expected. Reported, but it does not stop the install:
                // `mods check` above is what proves the mod reads back and every import resolves.
                log(emit, &format!("note: {} replaced package(s) are laid out differently from the game's copy - expected when one skin's Blueprints replace another's", v.other.len()), "warn");
                for (p, verdict) in v.other.iter().take(10) { log(emit, &format!("  {p}: {verdict}"), "dim"); }
            } else { log(emit, &format!("verify: all {} overriding package(s) match the game's current layout", v.matching), "ok"); }
            result.verified = Some(v);
        }
    } else { log(emit, "Verification is switched off in Settings", "dim"); }

    // install: keep the old mod until the new one is complete, then swap
    let t_inst = std::time::Instant::now();
    if mod_exists(cli, &fin) {
        if ctx.keep_backup && !ctx.backup_dir.is_empty() {
            let _ = fs::create_dir_all(&ctx.backup_dir);
            let to = format!("{}{}", ctx.backup_dir, std::path::MAIN_SEPARATOR);
            let b = cli.run(&["mods", "copy", &fin, "--to", &to, "--overwrite"], false);   // an older backup of the same mod is replaced by this newer one
            if !b.error.is_empty() { log(emit, &format!("backup failed: {} - the old mod was left in place", b.error), "err"); drop_stage(); return Ok(result); }
            log(emit, &format!("old mod backed up to {}", ctx.backup_dir), "dim");
        }
        let d = cli.run(&["mods", "delete", &fin], false);
        if !d.error.is_empty() { log(emit, &format!("could not remove the old mod: {}", d.error), "err"); drop_stage(); return Ok(result); }
    }
    let rn = cli.run(&["mods", "rename", &stage, "--to", &fin], false);
    if !rn.error.is_empty() { log(emit, &format!("rename failed: {}. The new mod is installed as \"{stage}\".", rn.error), "warn"); result.name = stage; result.ok = true; result.installed = true; return Ok(result); }
    log(emit, &format!("Installed {fin} in the game's ~mods folder"), "ok");
    result.steps = format!("pack {s_pack:.1}s, check {s_check:.1}s, compare {s_cmp:.1}s, install {:.1}s", t_inst.elapsed().as_secs_f64());
    result.ok = true; result.installed = true; Ok(result)
}

/// Removes an installed mod by name (used by "Uninstall") -> {ok} | {ok:false, error}
pub fn uninstall_mod(cli: &Cli, name: &str) -> V {
    if !mod_exists(cli, name) { return V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s(&format!("No mod named {name} in ~mods")))]); }
    let d = cli.run(&["mods", "delete", name], false);
    if d.error.is_empty() { V::obj_of(vec![("ok", V::Bool(true))]) } else { V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s(&d.error))]) }
}

#[cfg(test)]
mod check_tests {
    use super::*;
    const OUT: &str = "error: 1 of 11 checks failed\n    fail  imports\n          a imports b, which neither has\n          second line\n    ok    unused members\n          no Blueprint holds a member\n    warn  static mesh collision\n          none\n  9 ok, 1 warn, 1 fail\n";
    #[test] fn parses_steps_and_waives_content_checks() {
        let s = check_steps(OUT); assert_eq!(s.len(), 3); assert_eq!(s[0].0, "fail"); assert_eq!(s[0].1, "imports"); assert_eq!(s[0].2.len(), 2); assert_eq!(s[1].0, "ok"); assert_eq!(s[2].1, "static mesh collision");
        assert!(waivable(OUT)); assert!(!waivable(&OUT.replace("fail  imports", "fail  load order"))); assert!(!waivable("error: boom"));
    }
}
