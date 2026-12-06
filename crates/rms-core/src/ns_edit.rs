//! No Shake - Edit (features/noshake/edit.js): change an INSTALLED No Shake mod without a full rebuild. Edits go straight into the installed mod:
//! rivals-cli rewrites it in one step per edit and reads every chunk back before it replaces the mod. A failed edit leaves the mod as it was after the edits before it.
use crate::cli::Cli;
use crate::edit::{self, Edit, Item};
use crate::extract::Event;
use crate::install;
use crate::json::V;
use crate::plan;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
pub type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);
pub use crate::ns_util::dur;

fn log(e: Emit, line: &str, level: &str) { e(Event::Log { line: line.to_string(), level: level.to_string() }); }

/// every package a mod holds, from its container index only (`asset list MOD`): quick, nothing is read or compared
pub fn list_packages(cli: &Cli, m: &str) -> Result<Vec<String>, String> {
    let r = cli.run(&["asset", "list", m], true);
    let Some(l) = r.docs.iter().find(|d| matches!(d, V::Arr(_))) else { return Err(format!("rivals-cli could not list {m}: {}", if r.error.is_empty() { "no result" } else { &r.error })) };
    Ok(l.arr().iter().filter_map(|x| x.str().map(String::from)).collect())
}
pub struct Loaded { pub items: Vec<Item>, pub counts: [usize; 4] }
/// reads what the mod changes. counts = shake, interp, montage, other
pub fn load_mod(cli: &Cli, m: &str) -> Result<Loaded, String> {
    let r = cli.run(&["mods", "overrides", m, "--values"], false);
    if !r.error.is_empty() && r.out.is_empty() { return Err(format!("rivals-cli: {}", r.error)); }
    let items = edit::parse_mod_overrides(&r.out); let mut counts = [0usize; 4];
    for it in &items { counts[match it.kind.as_str() { "shake" => 0, "interp" => 1, "montage" => 2, _ => 3 }] += 1; }
    Ok(Loaded { items, counts })
}

/// a flag the CLI wants as 1 / 0
fn numeric(a: &str) -> String { let l = a.to_ascii_lowercase(); if l.ends_with("=true") { format!("{}=1", &a[..a.len() - 5]) } else if l.ends_with("=false") { format!("{}=0", &a[..a.len() - 6]) } else { a.to_string() } }
fn is_bool_set(a: &str) -> bool { let l = a.to_ascii_lowercase(); l.ends_with("=true") || l.ends_with("=false") }

pub struct EditReq { pub path: String, pub edit: Edit }
pub struct Ctx<'a> {
    pub cli: &'a Cli, pub mod_name: String, pub edits: Vec<EditReq>, pub items: &'a [Item], pub swap_heroes: HashSet<String>,
    /// montages the mod lacks are made by the caller (they are read from the game): -> (used, failed (path, reason))
    pub add_montages: &'a dyn Fn(&[&Item]) -> Result<(usize, Vec<(String, String)>), String>, pub emit: Emit<'a>, pub cancelled: Cancelled<'a>,
}
#[derive(Debug, Default)]
pub struct Res { pub ok: bool, pub applied: usize, pub failed: Vec<(String, String)>, pub warnings: Vec<String>, pub emptied: bool, pub name: String, pub cancelled: bool, pub ms: Option<u128> }
impl Res {
    pub fn to_v(&self) -> V {
        let mut o = vec![("ok", V::Bool(self.ok)), ("applied", V::Int(self.applied as i64)), ("failed", V::Arr(self.failed.iter().map(|(p, r)| V::obj_of(vec![("path", V::s(p)), ("reason", V::s(r))])).collect())),
            ("warnings", V::strs(&self.warnings)), ("emptied", V::Bool(self.emptied)), ("name", V::s(&self.name))];
        if self.cancelled { o.push(("cancelled", V::Bool(true))); } if let Some(ms) = self.ms { o.push(("ms", V::Int(ms as i64))); } V::obj_of(o)
    }
}

pub fn apply_edits(c: &Ctx) -> Result<Res, String> {
    let (cli, emit) = (c.cli, c.emit); let t0 = Instant::now();
    let mut r = Res { name: c.mod_name.clone(), ..Default::default() };
    if !install::has_suffix(&c.mod_name) { return Err("The mod name must end with _<number>_P.".into()); }
    let by_path: HashMap<String, &Item> = c.items.iter().map(|i| (plan::norm(&i.path).to_lowercase(), i)).collect();
    let mut jobs: Vec<(&Item, &Edit)> = vec![]; let mut mont: Vec<&Item> = vec![];
    for e in &c.edits {
        let Some(it) = by_path.get(&plan::norm(&e.path).to_lowercase()).copied() else { r.failed.push((e.path.clone(), "not in the mod".into())); continue };
        if e.edit.action == "add" && it.kind == "montage" { mont.push(it); continue; }
        if edit::ops_for(it, &e.edit, "").is_empty() { r.failed.push((e.path.clone(), "this value cannot be edited here".into())); continue; }
        jobs.push((it, &e.edit));
    }
    if jobs.is_empty() && mont.is_empty() { log(emit, "Nothing to change.", "warn"); return Ok(r); }
    for (it, e) in &jobs { let h = edit::mod_hero(&it.path); if it.kind == "montage" && e.action == "game" && c.swap_heroes.contains(&h) { r.warnings.push(format!("{}: hero {h} has a Skin Swap sound choice - giving this montage back to the game also gives back the original skin's sounds. \"Fix sound effects\" puts them back.", it.name)); } }
    let stage = c.mod_name.clone(); let total = jobs.len(); let mut n = 0;
    for (it, e) in &jobs {
        if (c.cancelled)() { log(emit, &format!("Cancelled after {} edit(s) - those are in the mod.", r.applied), "warn"); r.cancelled = true; r.ok = r.applied > 0; return Ok(r); }
        for op in edit::ops_for(it, e, &stage) {
            let t1 = Instant::now(); let run = |a: &[String]| { let v: Vec<&str> = a.iter().map(String::as_str).collect(); cli.run(&v, true) };
            let mut res = run(&op.args);
            if !res.error.is_empty() && op.sets.iter().any(|s| is_bool_set(s)) { res = run(&op.args.iter().map(|a| if is_bool_set(a) { numeric(a) } else { a.clone() }).collect::<Vec<_>>()); }
            if !res.error.is_empty() && op.args.get(1).map(String::as_str) == Some("set") && matches!(op.args.last().map(|s| s.to_ascii_lowercase()).as_deref(), Some("true") | Some("false")) {
                let mut a = op.args.clone(); let l = a.len() - 1; a[l] = if a[l].eq_ignore_ascii_case("true") { "1".into() } else { "0".into() }; res = run(&a);
            }
            if !res.error.is_empty() { r.failed.push((it.path.clone(), res.error.clone())); log(emit, &format!("FAILED {}: {}", it.name, res.error), "err"); continue; }
            if op.args.get(1).map(String::as_str) == Some("sweep") {                       // a sweep that matched or wrote nothing is not an edit
                let rep = res.docs.iter().find(|d| matches!(d, V::Obj(_)) && matches!(d.get("matched"), Some(V::Int(_)) | Some(V::Num(_))));
                if let Some(rep) = rep {
                    let matched = rep.get("matched").and_then(|x| x.int()).unwrap_or(0); let changed = rep.get("changed").map_or(0, |x| x.arr().len());
                    if matched == 0 || (e.action == "add" && changed == 0) {
                        let why = if matched == 0 { "rivals-cli found no package for this name in the game" } else { "nothing to change: this file states no shake or recoil values of its own (it uses the game's defaults), and rivals-cli cannot write values a file does not state" };
                        r.failed.push((it.path.clone(), why.to_string())); log(emit, &format!("FAILED {}: {} [{}]", it.name, why, op.args.get(3..5).map(|s| s.join(" ")).unwrap_or_default()), "err"); continue;
                    }
                }
            }
            r.applied += 1; log(emit, &format!("{}: {} ({})", it.name, op.what, dur(t1.elapsed().as_millis())), "dim");
        }
        n += 1; if total > 1 { emit(Event::Progress { done: n, total, label: it.name.clone() }); }
    }
    if !mont.is_empty() {
        match (c.add_montages)(&mont) { Ok((used, failed)) => { r.applied += used; r.failed.extend(failed); }
            Err(e) => { for it in &mont { r.failed.push((it.path.clone(), e.clone())); } log(emit, &format!("Montages were not added: {e}"), "err"); } }
    }
    if !r.failed.is_empty() { log(emit, &format!("{} edit(s) failed - {} other edit(s) are in the mod.", r.failed.len(), r.applied), "warn"); }
    if !install::mod_exists(cli, &c.mod_name) { r.emptied = true; log(emit, "Every package was given back to the game, so the mod is empty. It was removed.", "warn"); }
    r.ok = r.applied > 0 || r.emptied;
    let ms = t0.elapsed().as_millis(); r.ms = Some(ms); log(emit, &format!("Finished in {}", dur(ms)), if r.ok { "ok" } else { "warn" });
    Ok(r)
}
