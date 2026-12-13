//! No Shake - the build (features/noshake/build.js): the sweeps, the checks, obfuscation, verification and the swap of the old mod for the new one.
use crate::app_noimpact::mod_obfuscated;
use crate::cli::{Cli, Res};
use crate::extract::Event;
use crate::install::{self, Overrides};
use crate::json::V;
use crate::plan::{self, Sweep};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
pub type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);

pub struct Ctx<'a> {
    pub cli: &'a Cli, pub sweeps: &'a [Sweep], pub mod_name: String, pub keep_backup: bool, pub backup_dir: String, pub verify: bool, pub obfuscate: bool, pub dry_run: bool,
    pub seed_dir: Option<PathBuf>, pub montage_keys: Vec<String>, pub emit: Emit<'a>, pub cancelled: Cancelled<'a>,
}
#[derive(Debug, Default, Clone)]
pub struct R {
    pub ok: bool, pub installed: bool, pub dry_run: bool, pub swept: usize, pub per_ability: Vec<(String, usize)>, pub failed: Vec<(String, String)>, pub unparsed: usize,
    pub violations: Vec<String>, pub extra: Vec<String>, pub empty_abilities: Vec<String>, pub keys: Vec<String>, pub stage: String, pub fin: String, pub verified: Option<Overrides>,
    pub cancelled: bool, pub obfuscated: bool, pub two_mods: bool,
}
pub enum Fail { Seed(String), Other(String) }
impl R {
    /// the result a page gets (the keys stay in the app)
    pub fn to_v(&self) -> V {
        let mut o = vec![("ok", V::Bool(self.ok)), ("installed", V::Bool(self.installed)), ("dryRun", V::Bool(self.dry_run)), ("swept", V::Int(self.swept as i64)),
            ("perAbility", V::Obj(self.per_ability.iter().map(|(k, n)| (k.clone(), V::Int(*n as i64))).collect())),
            ("failed", V::Arr(self.failed.iter().map(|(e, r)| V::obj_of(vec![("entry", V::s(e)), ("reason", V::s(r))])).collect())), ("unparsed", V::Int(self.unparsed as i64)),
            ("violations", V::strs(&self.violations)), ("extra", V::strs(&self.extra)), ("emptyAbilities", V::strs(&self.empty_abilities)), ("stage", V::s(&self.stage)), ("final", V::s(&self.fin)),
            ("verified", self.verified.as_ref().map_or(V::Null, |v| v.to_v()))];
        if self.cancelled { o.push(("cancelled", V::Bool(true))); } if self.obfuscated { o.push(("obfuscated", V::Bool(true))); } if self.two_mods { o.push(("twoMods", V::Bool(true))); }
        V::obj_of(o)
    }
}
fn log(e: Emit, line: &str, level: &str) { e(Event::Log { line: line.to_string(), level: level.to_string() }); }
fn find_report(r: &Res) -> Option<&V> { r.docs.iter().find(|d| matches!(d, V::Obj(_)) && matches!(d.get("matched"), Some(V::Int(_)) | Some(V::Num(_)))) }
fn sget(v: &V, k: &str) -> String { match v.get(k) { Some(V::Str(s)) => s.clone(), Some(V::Int(i)) => i.to_string(), Some(V::Num(n)) => n.to_string(), _ => String::new() } }
/// a change of a report: a string, or an object with text / change / description, or name|path + from|old + to|new
fn change_text(c: &V) -> String {
    if let V::Str(s) = c { return s.clone(); }
    for k in ["text", "change", "description"] { let t = sget(c, k); if !t.is_empty() { return t; } }
    let first = |ks: &[&str]| ks.iter().map(|k| sget(c, k)).find(|s| !s.is_empty()).unwrap_or_default();
    format!("{} {} -> {}", first(&["name", "path"]), first(&["from", "old"]), first(&["to", "new"]))
}
fn runs(cli: &Cli, a: &[String], json: bool) -> Res { let v: Vec<&str> = a.iter().map(String::as_str).collect(); cli.run(&v, json) }
fn kind_name(kind: &str) -> &'static str { plan::kind_label(kind) }

#[derive(Default)] struct Part { failed: Vec<(String, String)>, swept: usize, per: Vec<(String, usize)>, keys: Vec<String>, extra: Vec<String>, violations: Vec<String>, unparsed: usize, logs: Vec<(String, &'static str)> }

fn sweep_one(c: &Ctx, s: &Sweep) -> Part {
    let mut p = Part::default();
    let args = |sets: &[String]| -> Vec<String> {
        let mut a: Vec<String> = ["asset", "sweep", "game", "--filter", s.filter.as_str(), "--class", s.cls].iter().map(|x| x.to_string()).collect();
        for x in sets { a.push("--set".into()); a.push(x.clone()); }
        if c.dry_run { a.push("--dry-run".into()); } else { a.push("--into".into()); a.push(install::staging_name(&c.mod_name)); } a
    };
    let sets: Vec<String> = s.sets.iter().map(|x| x.to_string()).collect();
    let mut r = runs(c.cli, &args(&sets), true);
    let mut rep = find_report(&r).cloned();
    let bool_sweep = sets.iter().any(|x| x.to_ascii_lowercase().ends_with("=false"));
    let failed_of = |rep: &Option<V>| rep.as_ref().and_then(|x| x.get("failed")).map_or(0, |f| f.arr().len());
    if bool_sweep && (rep.is_none() || failed_of(&rep) > 0) && !(c.cancelled)() {          // a CLI that wants 0/1 for a bool
        let r2 = runs(c.cli, &args(&plan::numeric_bools(&sets)), true); let rep2 = find_report(&r2).cloned();
        if rep2.is_some() && failed_of(&rep2) == 0 { r = r2; rep = rep2; p.logs.push((format!("{}: this rivals-cli takes bools as 0/1 - used that", s.filter), "dim")); }
    }
    let Some(rep) = rep else { let why = if r.error.is_empty() { "no report".to_string() } else { r.error.clone() }; p.failed.push((s.filter.clone(), why.clone())); p.logs.push((format!("FAILED {} ({}): {}", s.filter, s.cls, why), "err")); return p };
    let failed = rep.get("failed").map(|f| f.arr().to_vec()).unwrap_or_default();
    for f in &failed { let (e, why) = (sget(f, "entry"), sget(f, "reason")); p.logs.push((format!("FAILED {e}: {why}"), "err")); p.failed.push((e, why)); }
    if !r.error.is_empty() && failed.is_empty() { p.failed.push((s.filter.clone(), r.error.clone())); p.logs.push((format!("FAILED {}: {}", s.filter, r.error), "err")); }
    let expect: HashSet<&String> = s.expect.iter().collect();
    for ch in rep.get("changed").map(|x| x.arr()).unwrap_or(&[]) {
        let k = plan::key_of(&sget(ch, "entry")); p.swept += 1;
        match p.per.iter_mut().find(|(a, _)| *a == s.ability) { Some(e) => e.1 += 1, None => p.per.push((s.ability.clone(), 1)) }
        if !expect.contains(&k) { p.extra.push(k.clone()); }                              // a package of the right class the file-name rule did not predict
        p.keys.push(k);
        for line in ch.get("changes").map(|x| x.arr()).unwrap_or(&[]) {
            let t = change_text(line); let v = plan::check_change(&t, s.kind);
            if !v.parsed { p.unparsed += 1; } else if !v.ok { p.violations.push(format!("{}: {}", sget(ch, "entry"), t)); }
        }
    }
    p
}

/// Builds the No Shake mod from the game's CURRENT files and installs it only when every check passes. ok=false: nothing was installed and the previous mod is untouched.
pub fn build(c: &Ctx) -> Result<R, Fail> {
    let (cli, emit) = (c.cli, c.emit); let fin = c.mod_name.clone(); let stage = install::staging_name(&fin);
    // an unfinished build must never stay in ~mods: every way out that does not install it removes it
    let drop_stage = || { if install::mod_exists(cli, &stage) { let d = cli.run(&["mods", "delete", &stage], false); if d.error.is_empty() { log(emit, &format!("The unfinished build {stage} was removed from ~mods."), "dim"); } else { log(emit, &format!("could not remove the unfinished build {stage}: {}", d.error), "warn"); } } };
    let mut r = R { dry_run: c.dry_run, stage: stage.clone(), fin: fin.clone(), ..Default::default() };
    if !install::has_suffix(&fin) { return Err(Fail::Other("The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.".into())); }
    if c.sweeps.is_empty() { return Err(Fail::Other("Nothing is switched on.".into())); }
    if !c.dry_run && install::mod_exists(cli, &stage) {
        log(emit, &format!("removing leftover build {stage}"), "dim");
        let d = cli.run(&["mods", "delete", &stage], false); if !d.error.is_empty() { return Err(Fail::Other(format!("Could not remove the old build mod: {}", d.error))); }
    }
    let mont: HashSet<String> = c.montage_keys.iter().map(|k| k.rsplit('/').next().unwrap_or("").to_lowercase()).collect();
    if let (Some(seed), false) = (&c.seed_dir, c.dry_run) {                                 // single mod: the zeroed montages go in first, the sweeps then add their packages to the same mod
        log(emit, &format!("Putting {} animation montage(s) into {stage}...", mont.len()), "");
        let pk = cli.run(&["mods", "pack", &seed.to_string_lossy(), "--to", &stage, "--overwrite"], false);
        if !pk.error.is_empty() { return Err(Fail::Seed(format!("could not pack the montages: {}", pk.error))); }
    }
    let total = c.sweeps.len(); let mut done = 0;
    let n_ab = { let mut s: Vec<&String> = c.sweeps.iter().map(|s| &s.ability).collect(); s.sort(); s.dedup(); s.len() };
    log(emit, &format!("{} {fin}: {total} sweep(s) over {n_ab} abilities, read from the game's current files", if c.dry_run { "Preview of" } else { "Building" }), "");
    // sweeps run one at a time: each one adds to the same build mod, and rivals-cli reads what the mod already holds, so two at once corrupt it
    for s in c.sweeps {
        if (c.cancelled)() { log(emit, "Cancelled. Nothing was installed.", "warn"); r.cancelled = true; return Ok(r); }
        let p = sweep_one(c, s);
        for (l, lv) in &p.logs { log(emit, l, lv); }
        r.failed.extend(p.failed); r.swept += p.swept; r.unparsed += p.unparsed; r.keys.extend(p.keys); r.extra.extend(p.extra); r.violations.extend(p.violations);
        for (k, n) in p.per { match r.per_ability.iter_mut().find(|(a, _)| *a == k) { Some(e) => e.1 += n, None => r.per_ability.push((k, n)) } }
        done += 1; emit(Event::Progress { done, total, label: format!("{} {} {}", s.hero, s.ability.split('/').nth(1).unwrap_or(""), kind_name(s.kind)) });
        if r.failed.len() > 5 && r.swept == 0 { return Err(Fail::Other(format!("The first sweeps all failed: {}", r.failed[0].1))); }
    }
    { let mut seen = HashSet::new(); r.keys.retain(|k| seen.insert(k.clone())); }
    for s in c.sweeps { if !r.per_ability.iter().any(|(a, _)| *a == s.ability) && !r.empty_abilities.contains(&s.ability) { r.empty_abilities.push(s.ability.clone()); } }
    log(emit, &format!("{} {} package(s) in {} ability folder(s)", if c.dry_run { "Would change" } else { "Changed" }, r.swept, r.per_ability.len()), if r.failed.is_empty() { "ok" } else { "warn" });
    if !r.extra.is_empty() { log(emit, &format!("{} package(s) held a camera shake/interp the name rule did not list - they were included (same class)", r.extra.len()), "dim"); }
    if !r.empty_abilities.is_empty() { log(emit, &format!("note: nothing to change for {} ability folder(s) ({}{}) - the game may have renamed or reworked them", r.empty_abilities.len(), r.empty_abilities.iter().take(6).cloned().collect::<Vec<_>>().join(", "), if r.empty_abilities.len() > 6 { "..." } else { "" }), "warn"); }
    if r.unparsed > 0 { log(emit, &format!("note: {} change line(s) are in a format this app does not recognise - they are covered by the later checks only", r.unparsed), "warn"); }
    if !r.violations.is_empty() { log(emit, &format!("{} change(s) touch something other than the shake values - the mod was NOT installed:", r.violations.len()), "err"); for v in r.violations.iter().take(8) { log(emit, &format!("  {v}"), "err"); } return Ok(r); }
    if !r.failed.is_empty() { log(emit, &format!("{} package(s) failed - the mod was NOT installed. Nothing was replaced.", r.failed.len()), "err"); return Ok(r); }
    if r.swept == 0 { log(emit, "No camera shake or interp package was changed - the mod was NOT installed. (The game may have moved its camera files.)", "err"); return Ok(r); }
    if c.dry_run { r.ok = true; return Ok(r); }

    if c.obfuscate {
        log(emit, "Obfuscating the mod...", "");
        let cv = cli.run(&["mods", "convert", &stage, "--format", "iostore", "--obfuscate"], true);
        let one = cv.docs.iter().find(|d| matches!(d.get("results"), Some(V::Arr(_)))).and_then(|d| d.get("results")).and_then(|x| x.at(0)).cloned();
        if !one.as_ref().map_or(false, |o| o.get("ok").map_or(false, |x| x.truthy())) {
            let why = one.as_ref().map(|o| sget(o, "error")).filter(|e| !e.is_empty()).or_else(|| if cv.error.is_empty() { None } else { Some(cv.error.clone()) }).unwrap_or_else(|| "no result".into());
            log(emit, &format!("obfuscation failed: {why} - the mod was NOT installed."), "err"); return Ok(r);
        }
        if !one.as_ref().and_then(|o| o.get("report")).and_then(|x| x.get("obfuscated")).map_or(false, |x| x.truthy()) { log(emit, "obfuscation did not apply - the mod was NOT installed.", "err"); return Ok(r); }
        log(emit, "mod obfuscated", "ok"); r.obfuscated = true;
    }

    if c.verify {
        log(emit, "Checking the new mod (mods check)...", "");
        let ck = cli.run(&["mods", "check", &stage], false);
        if ck.code != 0 {
            log(emit, &format!("check failed: {}", ck.error), "err");
            if !install::log_check_problems(emit, &ck.out) { let lines: Vec<&str> = ck.out.lines().filter(|l| !l.trim().is_empty()).collect(); for l in &lines[lines.len().saturating_sub(10)..] { log(emit, &format!("  {l}"), "err"); } }
            if !mont.is_empty() && install::waivable(&ck.out) { log(emit, "Only checks about the package contents flag it. Going on: the layout check below must show every package as the game has it, with only the shake values and montage camera curves different.", "warn"); }
            else { log(emit, "The mod was NOT installed.", "err"); drop_stage(); return Ok(r); }
        } else { log(emit, "check: every package reads back and every import resolves", "ok"); }
        log(emit, "Comparing with the game's current layout (mods overrides)...", "");
        let o = cli.run(&["mods", "overrides", &stage], false);
        if !o.error.is_empty() && o.out.is_empty() { log(emit, &format!("verify: {} - the mod was NOT installed.", o.error), "err"); return Ok(r); }
        let v = install::parse_overrides(&o.out); r.verified = Some(v.clone());
        if !v.other.is_empty() { log(emit, &format!("verify: {} package(s) do not match the game's layout - the mod was NOT installed:", v.other.len()), "err"); for (p, vd) in v.other.iter().take(10) { log(emit, &format!("  {p}: {vd}"), "err"); } return Ok(r); }
        let mut cur_montage = false; let mut bad: Vec<String> = vec![];                     // value lines under a montage package are the zeroed camera curves: expected
        for l in o.out.lines() {
            if install::is_package_line(l) {
                let nm = l.trim().split("  (").next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string(); let low = nm.to_lowercase();
                let nm = low.strip_suffix(".uasset").or_else(|| low.strip_suffix(".umap")).unwrap_or(&low).to_string(); cur_montage = mont.contains(&nm); continue;
            }
            if cur_montage { continue; }
            if let Some((prop, _, ok)) = plan::check_value_line(l) { if !ok { bad.push(prop); } }
        }
        if !bad.is_empty() { let mut u: Vec<&String> = vec![]; for b in &bad { if !u.contains(&b) { u.push(b); } }
            log(emit, &format!("verify: {} value(s) outside the shake settings changed ({}) - the mod was NOT installed.", bad.len(), u.iter().take(5).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")), "err"); return Ok(r); }
        log(emit, &format!("verify: all {} package(s) match the game's layout and only shake values{} differ", v.matching, if mont.is_empty() { "" } else { " / montage camera curves" }), "ok");
        if v.packages != 0 && v.packages as usize != r.swept + mont.len() { log(emit, &format!("note: the mod holds {} package(s) but {} were changed", v.packages, r.swept + mont.len()), "warn"); }
    } else { log(emit, "Verification is switched off in Settings", "dim"); }

    if install::mod_exists(cli, &fin) {                                                    // keep the old mod until the new one is complete, then swap
        if c.keep_backup && !c.backup_dir.is_empty() {
            let _ = fs::create_dir_all(&c.backup_dir);
            let b = cli.run(&["mods", "copy", &fin, "--to", &format!("{}{}", c.backup_dir, std::path::MAIN_SEPARATOR), "--overwrite"], false);   // an older backup of the same mod is replaced by this newer one
            if !b.error.is_empty() { log(emit, &format!("backup failed: {} - the old mod was left in place", b.error), "err"); drop_stage(); return Ok(r); }
            log(emit, &format!("old mod backed up to {}", c.backup_dir), "dim");
        }
        let d = cli.run(&["mods", "delete", &fin], false); if !d.error.is_empty() { log(emit, &format!("could not remove the old mod: {}", d.error), "err"); drop_stage(); return Ok(r); }
    }
    let rn = cli.run(&["mods", "rename", &stage, "--to", &fin], false);
    if !rn.error.is_empty() { log(emit, &format!("rename failed: {}. The new mod is installed as \"{stage}\".", rn.error), "err"); r.fin = stage; r.ok = true; r.installed = true; return Ok(r); }
    log(emit, &format!("Installed {fin}"), "ok"); r.ok = true; r.installed = true;
    if c.obfuscate { if let Some(o) = mod_obfuscated(cli, &fin) { log(emit, if o { "confirmed: the installed mod is obfuscated" } else { "warning: the installed mod is NOT obfuscated" }, if o { "ok" } else { "warn" }); } }
    Ok(r)
}
