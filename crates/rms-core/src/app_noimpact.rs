//! No Impact (features/noimpact/ipc.js + build.js + edit.js): scan Niagara systems, keep a selection profile, build the mod with `asset sweep`. Channels prefixed "ni:".
use crate::cli::{Cli, Res};
use crate::extract::Event;
use crate::install;
use crate::ipc::App;
use crate::json::{self, V};
use crate::ni;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const F: &str = "noimpact";
const HEROES_JSON: &str = include_str!("../../../app/features/noimpact/data/heroes.json");
const PRESET_JSON: &str = include_str!("../../../app/features/noimpact/data/preset.json");

struct State { index: Vec<(String, String)>, all: Vec<String>, scanned: bool }
static S: Mutex<State> = Mutex::new(State { index: vec![], all: vec![], scanned: false });
fn st() -> std::sync::MutexGuard<'static, State> { S.lock().unwrap_or_else(|p| p.into_inner()) }

struct Preset { name: String, count: V, keys: Vec<String> }
fn preset() -> &'static Preset {
    static P: OnceLock<Preset> = OnceLock::new();
    P.get_or_init(|| { let v = json::parse(PRESET_JSON).unwrap_or_default();
        Preset { name: v.get("name").and_then(|x| x.str()).unwrap_or("").to_string(), count: v.get("count").cloned().unwrap_or(V::Null),
            keys: v.get("paths").map(|p| p.arr().iter().filter_map(|x| x.str()).map(ni::key_of).collect()).unwrap_or_default() } })
}
fn hero_base() -> &'static Vec<(String, String)> {
    static H: OnceLock<Vec<(String, String)>> = OnceLock::new();
    H.get_or_init(|| json::parse(HEROES_JSON).unwrap_or_default().obj().iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect())
}
/// lib/heroes.js pretty: an ALL-CAPS name becomes Title Case
pub fn pretty(n: &str) -> String {
    let n = n.trim(); if n.is_empty() || n != n.to_uppercase() { return n.to_string(); }
    let mut o = String::new(); let mut up = true;
    for c in n.to_lowercase().chars() { if up && c.is_ascii_lowercase() { o.extend(c.to_uppercase()); } else { o.push(c); } up = c.is_whitespace() || c == '-' || c == '(' || c == ':'; }
    o
}
/// text of an ids list (markdown table or tab list) -> [(id, name)]
pub fn parse_heroes(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for line in text.lines() {
        let cells: Vec<String> = if line.contains('|') { line.trim().trim_start_matches('|').trim_end_matches('|').split('|').map(|c| c.trim().to_string()).collect() } else { line.split('\t').map(|c| c.trim().to_string()).collect() };
        let dg = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
        if cells.len() >= 3 && dg(&cells[0], 4) && dg(&cells[2], 7) && !cells[1].is_empty() && !out.iter().any(|(k, _)| *k == cells[0]) { out.push((cells[0].clone(), pretty(&cells[1]))); }
    }
    out
}
/// the bundled names plus every hero the ids lists name (a list never renames a hero the bundled list names)
pub fn heroes(app: &App) -> HashMap<String, String> {
    let mut m: HashMap<String, String> = hero_base().iter().cloned().collect();
    let s = app.load_settings(); let mut files: Vec<PathBuf> = vec![];
    if let Some(i) = s.get("ids").and_then(|x| x.str()).filter(|x| !x.is_empty()) { files.push(PathBuf::from(i)); }
    files.push(app.user_dir().join("MRSwapperData").join("MarvelRivalsCharacterIDs.md")); files.push(app.engine_dir().join("hero_id.txt"));
    for f in files { if let Ok(t) = fs::read_to_string(f) { for (k, v) in parse_heroes(&t) { m.entry(k).or_insert(v); } } }
    m
}

fn sget(s: &V, k: &str) -> String { s.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
fn flag(s: &V, k: &str) -> bool { s.get(k).map_or(false, |x| x.truthy()) }
fn strs_of(v: Option<&V>) -> Vec<String> { v.map(|a| a.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default() }
fn log(app: &App, line: &str, level: &str) { app.task_emit(F, App::event_v(&Event::Log { line: line.to_string(), level: level.to_string() })); }
fn run(cli: &Cli, a: &[&str], json: bool) -> Res { cli.run(a, json) }
fn runs(cli: &Cli, a: &[String], json: bool) -> Res { let v: Vec<&str> = a.iter().map(String::as_str).collect(); cli.run(&v, json) }
fn find_doc<'a>(r: &'a Res, f: impl Fn(&V) -> bool) -> Option<&'a V> { r.docs.iter().find(|d| f(d)) }
fn report(r: &Res) -> Option<&V> { find_doc(r, |d| matches!(d, V::Obj(_)) && matches!(d.get("matched"), Some(V::Int(_)) | Some(V::Num(_)))) }
fn num(v: Option<&V>) -> i64 { v.and_then(|x| x.int()).unwrap_or(0) }
fn backup_dir(app: &App, s: &V) -> String { let b = sget(s, "backupDir"); if b.is_empty() { app.user_dir().join("backups").to_string_lossy().to_string() } else { b } }
fn sep_dir(d: &str) -> String { format!("{}{}", d, std::path::MAIN_SEPARATOR) }
fn ok_obj(v: Vec<(&str, V)>) -> Result<V, String> { Ok(V::obj_of(v)) }
fn sleep_ms(ms: u64) { std::thread::sleep(std::time::Duration::from_millis(ms)); }

// ---- the selection profile (next to settings.json; the standalone MR No Impact's profile is picked up once)
struct Profile { selected: Vec<String>, baseline: Vec<String> }
fn profile_file(app: &App) -> PathBuf { app.user_dir().join("noimpact-profile.json") }
fn profile(app: &App) -> Profile {
    let mut p = app.read_json(&profile_file(app));
    if !matches!(p.get("selected"), Some(V::Arr(_))) {
        p = V::Null;
        for n in ["MR No Impact", "mr-no-impact"] { let q = app.read_json(&app.paths.app_data.join(n).join("profile.json")); if matches!(q.get("selected"), Some(V::Arr(_))) { p = q; break; } }
    }
    if matches!(p.get("selected"), Some(V::Arr(_))) { Profile { selected: strs_of(p.get("selected")), baseline: strs_of(p.get("baseline")) } } else { Profile { selected: preset().keys.clone(), baseline: vec![] } }
}
fn save_profile(app: &App, p: &Profile) { app.write_json(&profile_file(app), &V::obj_of(vec![("selected", V::strs(&p.selected)), ("baseline", V::strs(&p.baseline))])); }
fn uniq(v: Vec<String>) -> Vec<String> { let mut seen = HashSet::new(); v.into_iter().filter(|x| seen.insert(x.clone())).collect() }

fn candidates(app: &App, keywords: &[String]) -> Vec<(ni::Cand, V)> {
    let p = profile(app); let s = app.load_settings(); let hs = heroes(app);
    let na: Option<Vec<String>> = if matches!(s.get("nonAbility"), Some(V::Arr(_))) { Some(strs_of(s.get("nonAbility"))) } else { None };
    let cands = ni::build_candidates(&st().index, keywords, &p.selected, &preset().keys, &p.baseline, na.as_deref());
    let other = flag(&s, "niOther");
    cands.into_iter().filter_map(|c| {
        let named = c.hero.as_ref().map_or(false, |h| hs.contains_key(h));
        if !other && !(c.group == "ability" && named) { return None; }
        let hero_name = c.hero.as_ref().and_then(|h| hs.get(h).cloned()).unwrap_or_else(|| format!("Hero {}", c.hero.clone().unwrap_or_else(|| "null".into())));
        let v = V::obj_of(vec![("key", V::s(&c.key)), ("path", V::s(&c.path)), ("name", V::s(&c.name)), ("hero", c.hero.as_ref().map_or(V::Null, |h| V::s(h))), ("area", V::s(c.area)), ("cb", V::Bool(c.cb)),
            ("group", V::s(c.group)), ("cat", V::s(&c.cat)), ("preset", V::Bool(c.preset)), ("isNew", V::Bool(c.is_new)), ("missing", V::Bool(c.missing)), ("named", V::Bool(named)), ("heroName", V::s(&hero_name))]);
        Some((c, v))
    }).collect()
}
fn cand_vs(app: &App, kw: &[String]) -> V { V::Arr(candidates(app, kw).into_iter().map(|x| x.1).collect()) }

fn collect_uassets(d: &Path, o: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(d) else { return }; let mut es: Vec<_> = rd.flatten().collect(); es.sort_by_key(|e| e.file_name());
    for e in es { let f = e.path(); if f.is_dir() { collect_uassets(&f, o) } else if f.extension().map_or(false, |x| x.eq_ignore_ascii_case("uasset")) { o.push(f) } }
}
/// /(Marvel\/(?:Content|Plugins)\/.*)\.uasset$/i -> lower case
pub fn key_from_file(f: &str) -> Option<String> {
    let n = f.replace('\\', "/"); let l = n.to_lowercase();
    let at = ["marvel/content/", "marvel/plugins/"].iter().filter_map(|p| l.find(p)).min()?;
    let t = &l[at..]; t.strip_suffix(".uasset").map(String::from)
}

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    if !ch.starts_with("ni:") { return None; }
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "ni:profile:get" => { let p = profile(app); ok_obj(vec![("selected", V::strs(&p.selected)), ("presetCount", V::Int(preset().keys.len() as i64))]) }
        "ni:profile:save" => { let mut p = profile(app); p.selected = uniq(strs_of(a0.get("selected"))); save_profile(app, &p); Ok(V::Bool(true)) }
        "ni:profile:review" => { let mut p = profile(app); let kw = strs_of(app.load_settings().get("keywords")); p.baseline = candidates(app, &kw).into_iter().filter(|c| !c.0.missing).map(|c| c.0.key).collect(); save_profile(app, &p); Ok(V::Bool(true)) }
        "ni:profile:reset" => { let mut p = profile(app); p.selected = preset().keys.clone(); save_profile(app, &p); ok_obj(vec![("selected", V::strs(&p.selected))]) }
        "ni:candidates:rebuild" => {
            let patch = if matches!(a0, V::Arr(_)) { V::obj_of(vec![("keywords", a0.clone())]) } else { let mut o = vec![]; if let Some(k) = a0.get("keywords") { o.push(("keywords", k.clone())); } if let Some(k) = a0.get("nonAbility") { o.push(("nonAbility", k.clone())); } V::obj_of(o) };
            app.save_settings(&patch); let kw = strs_of(app.load_settings().get("keywords")); ok_obj(vec![("candidates", cand_vs(app, &kw))])
        }
        "ni:scan" => scan(app),
        "ni:build:start" => build_start(app, strs_of(Some(&a0))),
        "ni:build:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        "ni:verify:run" => { let s = app.load_settings(); app.make_cli(F).and_then(|c| { let r = run(&c, &["mods", "overrides", &sget(&s, "modName")], false); if !r.error.is_empty() && r.out.is_empty() { Err(r.error) } else { Ok(install::parse_overrides(&r.out).to_v()) } }) }
        "ni:edit:mods" => app.make_cli(F).and_then(|c| { let mods = list_mods(&c)?; ok_obj(vec![("mods", V::Arr(mods)), ("current", V::s(&sget(&app.load_settings(), "modName")))]) }),
        "ni:edit:load" => edit_load(app, &a0),
        "ni:edit:apply" => edit_apply(app, &a0),
        "ni:edit:names" => crate::app_noshake::ability_names_for(app, F, &strs_of(a0.get("heroes")).into_iter().filter(|x| x.len() == 4 && x.bytes().all(|b| b.is_ascii_digit())).collect::<Vec<_>>()),
        "ni:profile:importFolder" => {
            let r = app.dialog("folder", &V::obj_of(vec![("title", V::s("Folder of an extracted mod (contains Marvel/Content/...)"))]));
            match first_path(&r) { None => Ok(V::Null), Some(p) => { let mut fl = vec![]; collect_uassets(Path::new(&p), &mut fl);
                let keys = uniq(fl.iter().filter_map(|f| key_from_file(&f.to_string_lossy())).collect()); ok_obj(vec![("keys", V::strs(&keys)), ("folder", V::s(&p))]) } }
        }
        "ni:profile:importFile" => {
            let r = app.dialog("open", &V::obj_of(vec![("title", V::s("Import selection")), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("Selection")), ("extensions", V::strs(&["json"]))])]))]));
            match first_path(&r) { None => Ok(V::Null), Some(p) => { let j = app.read_json(Path::new(&p));
                if !matches!(j.get("selected"), Some(V::Arr(_))) { Err("Not a selection file.".into()) } else { ok_obj(vec![("keys", V::Arr(j.get("selected").unwrap().arr().iter().map(|x| V::s(&x.str().map(ni::key_of).unwrap_or_default())).collect()))]) } } }
        }
        "ni:profile:export" => {
            let r = app.dialog("save", &V::obj_of(vec![("title", V::s("Export selection")), ("defaultPath", V::s("no-impact-selection.json")), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("Selection")), ("extensions", V::strs(&["json"]))])]))]));
            match first_path(&r) { None => Ok(V::Null), Some(p) => { app.write_json(Path::new(&p), &V::obj_of(vec![("app", V::s("Rivals Mods Suite (No Impact)")), ("selected", a0.clone())])); Ok(V::s(&p)) } }
        }
        "preset:export" => {
            let r = app.dialog("save", &V::obj_of(vec![("title", V::s("Export preset")), ("defaultPath", V::s("rivals-mods-preset.json")), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("Preset")), ("extensions", V::strs(&["json"]))])]))]));
            match first_path(&r) { None => Ok(V::Null), Some(p) => { let s = app.load_settings();
                let ns = V::obj_of(PRESET_NS.iter().map(|k| (*k, s.get(k).cloned().unwrap_or(V::Null))).collect());
                app.write_json(Path::new(&p), &V::obj_of(vec![("app", V::s("Rivals Mods Suite preset")), ("version", V::Int(1)), ("noshake", ns), ("noimpact", V::obj_of(vec![("selected", V::strs(&profile(app).selected))]))])); Ok(V::s(&p)) } }
        }
        "preset:import" => {
            let r = app.dialog("open", &V::obj_of(vec![("title", V::s("Import preset")), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("Preset")), ("extensions", V::strs(&["json"]))])]))]));
            match first_path(&r) { None => Ok(V::Null), Some(p) => { let j = app.read_json(Path::new(&p));
                if j.get("app").and_then(|x| x.str()) != Some("Rivals Mods Suite preset") { return Some(Err("Not a preset file.".into())); }
                let src = j.get("noshake").cloned().unwrap_or(V::Null);
                let ns = V::obj_of(PRESET_NS.iter().filter_map(|k| src.get(k).map(|v| (*k, v.clone()))).collect());
                let mut impact = 0i64;
                if let Some(V::Arr(sel)) = j.get("noimpact").and_then(|n| n.get("selected")) { let keys = uniq(sel.iter().filter_map(|x| x.str().map(String::from)).collect()); impact = keys.len() as i64; let mut pr = profile(app); pr.selected = keys; save_profile(app, &pr); }
                ok_obj(vec![("noshake", ns), ("impact", V::Int(impact))]) } }
        }
        _ => return None,
    })
}
const PRESET_NS: [&str; 5] = ["nsOff", "nsHeroOff", "nsInterp", "nsInterpHeroZero", "nsInterpZero"];
fn first_path(r: &V) -> Option<String> { if flag(r, "canceled") { return None; } r.get("paths").and_then(|p| p.arr().first()).and_then(|x| x.str()).map(String::from) }
pub fn on_start(_app: &Arc<App>) {}
pub fn extras(app: &App) -> Vec<(&'static str, V)> { vec![("presetName", V::s(&preset().name)), ("presetCount", preset().count.clone()), ("userData", V::s(&app.user_dir().to_string_lossy()))] }

/// installed mods, for the pickers: [{name, kind, enabled}]
pub fn list_mods(cli: &Cli) -> Result<Vec<V>, String> {
    let r = run(cli, &["mods", "list"], true);
    let Some(doc) = find_doc(&r, |d| matches!(d.get("mods"), Some(V::Arr(_)))) else { return Err(if r.error.is_empty() { "rivals-cli returned no mod list".into() } else { format!("rivals-cli: {}", r.error) }) };
    Ok(doc.get("mods").unwrap().arr().iter().filter_map(|m| {
        let n = m.get("display_name").and_then(|x| x.str()).filter(|x| !x.is_empty()).or_else(|| m.get("name").and_then(|x| x.str())).unwrap_or("").to_string();
        let n = if n.to_lowercase().ends_with(".pak") { n[..n.len() - 4].to_string() } else { n };
        if n.is_empty() { None } else { Some(V::obj_of(vec![("name", V::s(&n)), ("kind", V::s(&sget(m, "kind"))), ("enabled", V::Bool(m.get("enabled").and_then(|x| x.bool()) != Some(false)))])) }
    }).collect())
}
/// is this mod obfuscated (from `mods list`)?
pub fn mod_obfuscated(cli: &Cli, name: &str) -> Option<bool> {
    let r = run(cli, &["mods", "list"], true);
    let doc = find_doc(&r, |d| matches!(d.get("mods"), Some(V::Arr(_))))?;
    doc.get("mods").unwrap().arr().iter().find(|m| { let n = sget(m, "display_name"); let n = n.strip_suffix(".pak").unwrap_or(&n).to_string(); n == name }).map(|m| flag(m, "obfuscated"))
}

// ---------------------------------------------------------------------------------------------------- scan
fn scan(app: &App) -> Result<V, String> {
    let cli = app.make_cli(F)?; app.acquire(F, "scan")?; app.clear_cancel(F);
    let r = scan_inner(app, &cli);
    let out = match r { Err(_) if app.was_cancelled(F) => { log(app, "Scan stopped", "dim"); ok_obj(vec![("cancelled", V::Bool(true))]) } o => o };
    app.release(F); out
}
fn scan_inner(app: &App, cli: &Cli) -> Result<V, String> {
    log(app, "Listing Niagara systems in the game files (rivals-cli asset list)...", "");
    let t0 = std::time::Instant::now(); let r = run(cli, &["asset", "list", "game", "--filter", "/NS_"], true);
    let list = find_doc(&r, |d| matches!(d, V::Arr(_))).cloned();
    if app.was_cancelled(F) { log(app, "Scan stopped", "dim"); return ok_obj(vec![("cancelled", V::Bool(true))]); }
    let Some(list) = list else { return Err(if r.error.is_empty() { "rivals-cli returned no list".into() } else { r.error }) };
    let entries: Vec<String> = list.arr().iter().filter_map(|x| x.str().map(String::from)).collect();
    { let ix = ni::build_index(&entries); let mut g = st(); g.all = ix.iter().map(|x| x.1.clone()).collect(); g.index = ix; g.scanned = true; }
    let mut prof = profile(app); let kw = strs_of(app.load_settings().get("keywords"));
    if prof.baseline.is_empty() { prof.baseline = candidates(app, &kw).into_iter().filter(|c| !c.0.missing).map(|c| c.0.key).collect(); save_profile(app, &prof); }
    let cands = cand_vs(app, &kw); let n = st().all.len();
    log(app, &format!("Found {} character Niagara systems ({:.1}s), {} listed", n, t0.elapsed().as_secs_f64(), cands.arr().len()), "ok");
    ok_obj(vec![("candidates", cands), ("systems", V::Int(n as i64))])
}

// ---------------------------------------------------------------------------------------------------- build
fn build_start(app: &App, keys: Vec<String>) -> Result<V, String> {
    if !st().scanned { return Err("Scan the game first.".into()); }
    let cli = app.make_cli(F)?; app.acquire(F, "build")?; app.clear_cancel(F);
    let r = (|| -> Result<V, String> {
        let s = app.load_settings(); let all_keys = keys.clone(); let mut keys = keys;
        if !flag(&s, "niOther") { let kw = strs_of(s.get("keywords")); let ok: HashSet<String> = candidates(app, &kw).into_iter().map(|c| c.0.key).collect(); keys.retain(|k| ok.contains(k)); }
        let index: HashMap<String, String> = st().index.iter().cloned().collect();
        let missing: Vec<&String> = keys.iter().filter(|k| !index.contains_key(*k)).collect();
        if !missing.is_empty() { log(app, &format!("{} selected effect(s) no longer exist in the game and are skipped", missing.len()), "warn"); }
        let selected: Vec<String> = keys.iter().filter_map(|k| index.get(k).cloned()).collect();
        let mut p = profile(app); p.selected = uniq(all_keys); save_profile(app, &p);
        let all = st().all.clone(); let bd = backup_dir(app, &s);
        let mut res = build(app, &cli, &selected, &all, &sget(&s, "modName"), flag(&s, "keepBackup"), &bd, flag(&s, "verify"), flag(&s, "obfuscate"), &|k| index.get(k).cloned().unwrap_or_default())?;
        if let V::Obj(o) = &mut res { o.retain(|(k, _)| k != "skippedMissing"); o.push(("skippedMissing".into(), V::Int(missing.len() as i64))); }
        app.task_emit(F, V::obj_of(vec![("type", V::s("done")), ("result", res.clone())]));
        Ok(res)
    })();
    app.release(F); r
}

#[derive(Default)] struct Part { swept: i64, untouched: i64, edits: i64, failed: Vec<(String, String)>, logs: Vec<(String, String)>, warned: bool, nochange: Vec<String> }
fn sweep_args(filter: &str, stage: &str, extra: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = ["asset", "sweep", "game", "--filter", filter, "--class", "NiagaraSystem", "--set", "QualityLevelMask=0", "--into", stage].iter().map(|s| s.to_string()).collect(); v.extend(extra.iter().map(|s| s.to_string())); v
}
fn run_sweep(app: &App, cli: &Cli, g: &ni::Group, p: &mut Part, expected_all: &HashSet<String>, stage: &str, path_of: &dyn Fn(&str) -> String) {
    let mut plog = |p: &mut Part, l: String, lv: &str| p.logs.push((l, lv.to_string()));
    if g.kind == "dir" && g.expect.len() > 1 {
        let dry = runs(cli, &sweep_args(&g.filter, stage, &["--dry-run"]), true); let rep = report(&dry);
        let unexpected: Option<Vec<String>> = rep.map(|r| r.get("changed").map(|c| c.arr().iter().map(|x| ni::key_of(&sget(x, "entry"))).filter(|k| !expected_all.contains(k)).collect()).unwrap_or_default());
        if rep.is_none() || unexpected.as_ref().map_or(false, |u| !u.is_empty()) {
            let why = match &unexpected { Some(u) => format!("{} unselected system(s) would change", u.len()), None => format!("dry run failed ({})", dry.error) };
            plog(p, format!("{}: {} - sweeping its {} files one by one", g.filter, why, g.expect.len()), "warn");
            for k in &g.expect { if app.was_cancelled(F) { return; } run_sweep(app, cli, &ni::Group { kind: "file", filter: path_of(k), expect: vec![k.clone()] }, p, expected_all, stage, path_of); }
            return;
        }
    }
    let r = runs(cli, &sweep_args(&g.filter, stage, &[]), true); let rep = report(&r);
    if let Some(w) = r.err.find("warning: reading without mappings: ") { if !p.warned { p.warned = true; let rest = &r.err[w + "warning: reading without mappings: ".len()..]; let rest = rest.split(|c| c == '\r' || c == '\n').next().unwrap_or(""); plog(p, format!("rivals-cli could not load the .usmap: {rest} (Settings > .usmap mappings shows which file is used)"), "err"); } }
    let Some(rep) = rep else { let why = if r.error.is_empty() { "no report".to_string() } else { r.error.clone() }; p.failed.push((g.filter.clone(), why.clone())); plog(p, format!("FAILED {}: {}", g.filter, why), "err"); return };
    let changed = rep.get("changed").map(|c| c.arr().to_vec()).unwrap_or_default();
    p.swept += changed.len() as i64; p.untouched += num(rep.get("untouched"));
    p.edits += changed.iter().map(|c| c.get("changes").map_or(0, |x| x.arr().len() as i64)).sum::<i64>();
    let failed = rep.get("failed").map(|c| c.arr().to_vec()).unwrap_or_default();
    for f in &failed { let (e, why) = (sget(f, "entry"), sget(f, "reason")); p.failed.push((e.clone(), why.clone())); plog(p, format!("FAILED {e}: {why}"), "err"); }
    if !r.error.is_empty() && failed.is_empty() { p.failed.push((g.filter.clone(), r.error.clone())); plog(p, format!("FAILED {}: {}", g.filter, r.error), "err"); }
    if g.kind == "file" && changed.is_empty() && failed.is_empty() { p.nochange.push(g.filter.rsplit('/').next().unwrap_or("").to_string()); }
}

#[allow(clippy::too_many_arguments)]
pub fn build(app: &App, cli: &Cli, selected: &[String], all: &[String], final_name: &str, keep_backup: bool, bdir: &str, verify: bool, obfuscate: bool, path_of: &dyn Fn(&str) -> String) -> Result<V, String> {
    let stage = install::staging_name(final_name);
    // an unfinished build must never stay in ~mods: a failed install removes it
    let drop_stage = |app: &App, cli: &Cli| { if install::mod_exists(cli, &stage) { let d = run(cli, &["mods", "delete", &stage], false); if d.error.is_empty() { log(app, &format!("The unfinished build {stage} was removed from ~mods."), "dim"); } else { log(app, &format!("could not remove the unfinished build {stage}: {}", d.error), "warn"); } } };
    let (mut swept, mut edits, mut untouched) = (0i64, 0i64, 0i64); let mut failed: Vec<(String, String)> = vec![]; let mut nochange: Vec<String> = vec![];
    let mut verified: V = V::Null; let mut extra: Vec<(&str, V)> = vec![]; let mut ok = false; let mut fin = final_name.to_string();
    let result = |ok: bool, swept: i64, edits: i64, failed: &Vec<(String, String)>, untouched: i64, fin: &str, verified: &V, nochange: &Vec<String>, extra: &Vec<(&str, V)>| {
        let mut o = vec![("ok", V::Bool(ok)), ("swept", V::Int(swept)), ("edits", V::Int(edits)), ("failed", V::Arr(failed.iter().map(|(e, r)| V::obj_of(vec![("entry", V::s(e)), ("reason", V::s(r))])).collect())),
            ("untouched", V::Int(untouched)), ("stage", V::s(&stage)), ("final", V::s(fin)), ("verified", verified.clone()), ("steps", V::Int(0))];
        if !nochange.is_empty() || true { o.push(("nochange", V::strs(nochange))); } for (k, v) in extra { o.push((k, v.clone())); } V::obj_of(o) };
    if !install::has_suffix(final_name) { return Err("The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.".into()); }
    if selected.is_empty() { return Err("Nothing is selected.".into()); }
    let groups = ni::plan_groups(selected, all); let total = groups.len(); let mut done = 0usize;
    log(app, &format!("Building {final_name}: {} effects in {total} sweep(s) from the game's current files", selected.len()), "");
    { let u = cli.usmap.lock().unwrap().clone(); let bn = Path::new(&u).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
      log(app, &format!("Mappings: {}{}", if u.is_empty() { "none set".to_string() } else { bn }, if !u.is_empty() && !Path::new(&u).exists() { "  (FILE NOT FOUND)" } else { "" }), ""); }
    if install::mod_exists(cli, &stage) { log(app, &format!("removing leftover build folder {stage}"), "dim"); let d = run(cli, &["mods", "delete", &stage], false); if !d.error.is_empty() { return Err(format!("Could not remove the old build mod: {}", d.error)); } }
    let expected_all: HashSet<String> = selected.iter().map(|p| ni::key_of(p)).collect();
    let cancel_note = |app: &App, stage: &str| { log(app, &format!("Cancelled. The partly built mod \"{stage}\" is left in ~mods; the next build removes it."), "warn"); };
    for g in &groups {
        if app.was_cancelled(F) { cancel_note(app, &stage); extra.push(("cancelled", V::Bool(true))); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
        let mut p = Part::default(); run_sweep(app, cli, g, &mut p, &expected_all, &stage, path_of);
        for (l, lv) in &p.logs { log(app, l, lv); } swept += p.swept; untouched += p.untouched; edits += p.edits; failed.extend(p.failed); nochange.extend(p.nochange);
        done += 1; let label = if g.kind == "dir" { let segs: Vec<&str> = g.filter.split('/').collect(); let n = segs.len(); segs[n.saturating_sub(3)..n.saturating_sub(1)].join("/") } else { g.filter.rsplit('/').next().unwrap_or("").to_string() };
        app.task_emit(F, App::event_v(&Event::Progress { done, total, label }));
        if failed.len() > 5 && swept == 0 { return Err(format!("The first sweeps all failed: {}", failed[0].1)); }
    }
    if !nochange.is_empty() { log(app, &format!("{} effect file(s) hold no QualityLevelMask to change (nothing to do for them): {}{}", nochange.len(), nochange.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if nochange.len() > 4 { ", ..." } else { "" }), "dim"); }
    log(app, &format!("Swept {swept} system(s), {edits} value(s) set to 0"), if failed.is_empty() { "ok" } else { "warn" });
    if !failed.is_empty() { log(app, &format!("{} package(s) failed - the finished mod was NOT installed. Fix the errors above or deselect those effects.", failed.len()), "err"); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
    if edits == 0 { log(app, "Nothing was changed, so no mod was made. Either these effects already have no quality mask to remove, or the game files could not be read the way they used to (check the Mappings line above: it should be the newest .usmap).", "warn"); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }

    if obfuscate {
        log(app, "Obfuscating the mod...", "");
        let mut tries = 0; let (mut good, mut why, mut applied) = (false, String::new(), false);
        loop {
            let c = run(cli, &["mods", "convert", &stage, "--format", "iostore", "--obfuscate"], true);
            let doc = find_doc(&c, |d| matches!(d.get("results"), Some(V::Arr(_)))); let one = doc.and_then(|d| d.get("results")).and_then(|r| r.at(0));
            let w = one.and_then(|o| o.get("error")).and_then(|x| x.str()).filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| c.error.clone());
            good = one.map_or(false, |o| flag(o, "ok")); applied = one.and_then(|o| o.get("report")).map_or(false, |r| flag(r, "obfuscated")); why = if w.is_empty() && one.is_none() { "no result".into() } else { w };
            let busy = { let l = why.to_lowercase(); l.contains("os error 32") || l.contains("being used by another process") || l.contains("sharing violation") };
            tries += 1; if good || !busy || tries > 6 || app.was_cancelled(F) { break; }
            log(app, &format!("The mod file is in use by another program - trying again ({}/6)...", tries - 1 + 1), "warn"); sleep_ms(1500 * (tries as u64 - 1 + 1));
        }
        if !good {
            log(app, &format!("obfuscation failed: {why} - the finished mod was NOT installed."), "err");
            let l = why.to_lowercase(); if l.contains("os error 32") || l.contains("another process") { log(app, "Close Marvel Rivals (and the launcher) and let any antivirus scan finish, or exclude the game's ~mods folder from it, then build again.", "warn"); }
            extra.push(("obfuscated", V::Bool(false))); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra));
        }
        extra.push(("obfuscated", V::Bool(applied)));
        if !applied { log(app, "obfuscation did not apply - the finished mod was NOT installed.", "err"); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
        log(app, "mod obfuscated", "ok");
    }

    if verify {
        log(app, "Checking the new mod against the game...", "");
        let o = run(cli, &["mods", "overrides", &stage], false);
        if !o.error.is_empty() && o.out.is_empty() { log(app, &format!("verify: {}", o.error), "warn"); }
        else {
            let v = install::parse_overrides(&o.out); verified = v.to_v();
            if !v.other.is_empty() { log(app, &format!("verify: {} package(s) do not match the game's layout", v.other.len()), "err"); for (p, vd) in v.other.iter().take(10) { log(app, &format!("  {p}: {vd}"), "err"); } }
            else { log(app, &format!("verify: all {} package(s) match the game's current layout", v.matching), "ok"); }
            if v.packages != 0 && v.packages != swept { log(app, &format!("note: the mod holds {} package(s) but {} were swept", v.packages, swept), "warn"); }
            if !v.other.is_empty() { log(app, "The finished mod was NOT installed because of the layout mismatches above.", "err"); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
        }
    }

    if install::mod_exists(cli, final_name) {
        if keep_backup && !bdir.is_empty() {
            let _ = fs::create_dir_all(bdir);
            let b = run(cli, &["mods", "copy", final_name, "--to", &sep_dir(bdir), "--overwrite"], false);   // an older backup of the same mod is replaced by this newer one
            if !b.error.is_empty() { log(app, &format!("backup failed: {} - the old mod was left in place", b.error), "err"); drop_stage(app, cli); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
            log(app, &format!("old mod backed up to {bdir}"), "dim");
        }
        let d = run(cli, &["mods", "delete", final_name], false);
        if !d.error.is_empty() { log(app, &format!("could not remove the old mod: {}", d.error), "err"); drop_stage(app, cli); return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
    }
    let rn = run(cli, &["mods", "rename", &stage, "--to", final_name], false);
    if !rn.error.is_empty() { log(app, &format!("rename failed: {}. The new mod is installed as \"{stage}\".", rn.error), "err"); fin = stage.clone(); ok = true; return Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra)); }
    log(app, &format!("Installed {final_name}"), "ok"); ok = true;
    if obfuscate {
        match mod_obfuscated(cli, final_name) {
            Some(o) => { extra.push(("confirmedObfuscated", V::Bool(o))); log(app, if o { "confirmed: the installed mod is obfuscated" } else { "warning: the installed mod is NOT obfuscated" }, if o { "ok" } else { "warn" }); }
            None => log(app, "note: could not confirm obfuscation from the mod list", "warn"),
        }
    }
    Ok(result(ok, swept, edits, &failed, untouched, &fin, &verified, &nochange, &extra))
}

// ---------------------------------------------------------------------------------------------------- edit
fn off_file(app: &App) -> PathBuf { app.user_dir().join("ni-edit-off.json") }
fn read_off(app: &App) -> V { let v = app.read_json(&off_file(app)); if matches!(v, V::Obj(_)) { v } else { V::Obj(vec![]) } }
fn write_off(app: &App, o: &V) { let _ = fs::create_dir_all(app.user_dir()); let _ = fs::write(off_file(app), o.dump()); }
fn off_of(app: &App, m: &str) -> Vec<String> { strs_of(read_off(app).get(m)) }

fn edit_load(app: &App, p: &V) -> Result<V, String> {
    let m = p.get("mod").and_then(|x| x.str()).unwrap_or("").to_string(); if m.is_empty() { return Err("Pick a mod first.".into()); }
    let cli = app.make_cli(F)?; app.acquire(F, "edit")?;
    let r = (|| -> Result<V, String> {
        log(app, &format!("Reading what {m} changes (mods overrides)..."), "");
        let names = app.read_json(&app.user_dir().join("ni-ability-names.json")); let hs = heroes(app); let t0 = std::time::Instant::now();
        let o = run(&cli, &["mods", "overrides", &m, "--values"], false);
        if !o.error.is_empty() && o.out.is_empty() { return Err(format!("rivals-cli: {}", o.error)); }
        let name_of = |ab: &str| names.get(ab).and_then(|x| x.str()).unwrap_or("").to_string();
        let mut items: Vec<V> = vec![]; let mut have: HashSet<String> = HashSet::new();
        let row_v = |path: &str, name: &str, hero: &str, ability: &str, area: &str, cb: bool, on: bool, gone: bool, absent: bool, masks: Vec<String>, partial: Option<bool>| {
            let mut v = vec![("path", V::s(path)), ("name", V::s(name)), ("hero", V::s(hero)), ("ability", V::s(ability)), ("area", V::s(area)), ("cb", V::Bool(cb)), ("on", V::Bool(on))];
            if let Some(pt) = partial { v.push(("partial", V::Bool(pt))); } v.push(("masks", V::strs(&masks)));
            if gone { v.push(("gone", V::Bool(true))); } if absent { v.insert(v.len() - 1, ("gone", V::Bool(false))); v.push(("absent", V::Bool(true))); }
            v.push(("heroName", V::s(hs.get(hero).map(|s| s.as_str()).unwrap_or("")))); v.push(("label", V::s(&name_of(ability)))); V::obj_of(v) };
        for it in ni::parse_rows(&o.out) { have.insert(ni::key_of(&it.path)); items.push(row_v(&it.path, &it.name, &it.hero, &it.ability, it.area, it.cb, it.on, false, false, it.masks.clone(), Some(it.partial))); }
        for pth in off_of(app, &m) { if have.contains(&ni::key_of(&pth)) { continue; } have.insert(ni::key_of(&pth));
            let hero = ni::hero_of(&pth).unwrap_or_default(); items.push(row_v(&ni::with_ext(&pth), &ni::base_name(&pth), &hero, &ni::ability_of(&pth), ni::area_of(&pth), pth.to_lowercase().ends_with("_cb"), false, true, false, vec![], None)); }
        let (mut absent, mut no_scan) = (0, false);
        if st().scanned { let kw = strs_of(app.load_settings().get("keywords"));
            for (c, _) in candidates(app, &kw) { if c.missing || have.contains(&ni::key_of(&c.path)) { continue; } have.insert(ni::key_of(&c.path)); absent += 1;
                let hero = c.hero.clone().unwrap_or_default(); items.push(row_v(&ni::with_ext(&c.path), &c.name, &hero, &ni::ability_of(&c.path), c.area, c.cb, false, false, true, vec![], None)); }
        } else { no_scan = true; }
        let flagged = |v: &V, k: &str| flag(v, k);
        let n_in = items.iter().filter(|i| !flagged(i, "gone") && !flagged(i, "absent")).count(); let n_gone = items.iter().filter(|i| flagged(i, "gone")).count();
        log(app, &format!("{m}: {n_in} effect(s) in the mod{}{}{} ({:.1}s)", if n_gone > 0 { format!(", {n_gone} switched off earlier") } else { String::new() }, if absent > 0 { format!(", {absent} more of the game not in it") } else { String::new() },
            if no_scan { " (scan the game on the Main tab to list the effects it does not hold)" } else { "" }, t0.elapsed().as_secs_f64()), "ok");
        let heroes_l = uniq(items.iter().filter_map(|i| i.get("hero").and_then(|x| x.str()).filter(|x| !x.is_empty()).map(String::from)).collect());
        ok_obj(vec![("mod", V::s(&m)), ("items", V::Arr(items)), ("heroes", V::strs(&heroes_l))])
    })();
    app.release(F); r
}

fn obfuscate_again(app: &App, cli: &Cli, name: &str) -> Result<(), String> {
    for t in 0..=5u64 {
        let c = run(cli, &["mods", "convert", name, "--format", "iostore", "--obfuscate"], true);
        let one = find_doc(&c, |d| matches!(d.get("results"), Some(V::Arr(_)))).and_then(|d| d.get("results")).and_then(|r| r.at(0)).cloned();
        if one.as_ref().map_or(false, |o| flag(o, "ok")) { return Ok(()); }
        let why = one.as_ref().and_then(|o| o.get("error")).and_then(|x| x.str()).filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| c.error.clone()); let l = why.to_lowercase();
        if !(l.contains("os error 32") || l.contains("another process") || l.contains("sharing violation")) || t == 5 { return Err(why); }
        let _ = app; sleep_ms(1200 * (t + 1));
    }
    Ok(())
}
fn edit_apply(app: &App, p: &V) -> Result<V, String> {
    let s = app.load_settings(); let cli = app.make_cli(F)?; app.acquire(F, "edit")?; app.clear_cancel(F);
    let r = apply_edits(app, &cli, p.get("mod").and_then(|x| x.str()).unwrap_or(""), uniq(strs_of(p.get("on"))), uniq(strs_of(p.get("off"))));
    let _ = s; app.release(F); r
}
fn apply_edits(app: &App, cli: &Cli, m: &str, on: Vec<String>, off: Vec<String>) -> Result<V, String> {
    let t0 = std::time::Instant::now(); let (mut sw_on, mut sw_off) = (0i64, 0i64); let mut failed: Vec<(String, String)> = vec![]; let mut cancelled = false; let mut emptied = false; let mut ok = false;
    if !install::has_suffix(m) { return Err("The mod name must end with _<number>_P.".into()); }
    let out = |ok: bool, so: i64, sn: i64, f: &Vec<(String, String)>, c: bool, e: bool, ms: Option<u128>| { let mut o = vec![("ok", V::Bool(ok)), ("switchedOn", V::Int(sn)), ("switchedOff", V::Int(so)), ("failed", V::Arr(f.iter().map(|(p, r)| V::obj_of(vec![("path", V::s(p)), ("reason", V::s(r))])).collect())), ("name", V::s(m))];
        if c { o.push(("cancelled", V::Bool(true))); } if e { o.push(("emptied", V::Bool(true))); } if let Some(ms) = ms { o.push(("ms", V::Int(ms as i64))); } Ok(V::obj_of(o)) };
    if on.is_empty() && off.is_empty() { log(app, "Nothing to change.", "warn"); return out(false, 0, 0, &failed, false, false, None); }
    let was_obf = mod_obfuscated(cli, m).unwrap_or(false); let (mut done_off, mut done_on): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let total = on.len() + off.len(); let mut n = 0usize;
    let step = |n: &mut usize, p: &str, what: &str| { *n += 1; if total > 1 { app.task_emit(F, App::event_v(&Event::Progress { done: *n, total, label: ni::base_name(p) })); } log(app, &format!("{}: {what}", ni::base_name(p)), "dim"); };
    for p in &off {
        if app.was_cancelled(F) { log(app, &format!("Cancelled after {n} change(s) - those are in the mod."), "warn"); cancelled = true; break; }
        let r = run(cli, &["asset", "revert", &ni::with_ext(p), "--from", m], false);
        if !r.error.is_empty() { failed.push((p.clone(), r.error.clone())); log(app, &format!("FAILED {}: {}", ni::base_name(p), r.error), "err"); } else { sw_off += 1; done_off.push(p.clone()); step(&mut n, p, "switched off"); }
    }
    for p in &on {
        if cancelled { break; }
        if app.was_cancelled(F) { log(app, &format!("Cancelled after {n} change(s) - those are in the mod."), "warn"); cancelled = true; break; }
        let r = run(cli, &["asset", "sweep", "game", "--filter", &ni::with_ext(p), "--class", "NiagaraSystem", "--set", "QualityLevelMask=0", "--into", m], true); let rep = report(&r);
        let bad = rep.map_or(true, |x| x.get("failed").map_or(false, |f| !f.arr().is_empty()) || x.get("changed").map_or(true, |c| c.arr().is_empty()));
        if bad { let why = rep.and_then(|x| x.get("failed")).and_then(|f| f.at(0)).and_then(|f| f.get("reason")).and_then(|x| x.str()).filter(|x| !x.is_empty()).map(String::from).or_else(|| if r.error.is_empty() { None } else { Some(r.error.clone()) }).unwrap_or_else(|| "nothing changed".into());
            failed.push((p.clone(), why.clone())); log(app, &format!("FAILED {}: {}", ni::base_name(p), why), "err"); }
        else { sw_on += 1; done_on.push(p.clone()); step(&mut n, p, "switched on"); }
    }
    let remember = |app: &App| { let mut o = read_off(app); let mut cur: Vec<String> = off_of(app, m).iter().map(|p| ni::key_of(p)).collect();
        for p in &done_off { let k = ni::key_of(p); if !cur.contains(&k) { cur.push(k); } } for p in &done_on { let k = ni::key_of(p); cur.retain(|x| *x != k); }
        if let V::Obj(es) = &mut o { es.retain(|(k, _)| k != m); es.push((m.to_string(), V::strs(&cur))); } write_off(app, &o); };
    if !install::mod_exists(cli, m) { log(app, "Every effect was switched off, so the mod is empty. It was removed.", "warn"); emptied = true; remember(app); return out(true, sw_off, sw_on, &failed, cancelled, emptied, Some(t0.elapsed().as_millis())); }
    if was_obf && (!done_off.is_empty() || !done_on.is_empty()) && mod_obfuscated(cli, m) == Some(false) {
        log(app, "Obfuscating the mod...", "");
        if let Err(why) = obfuscate_again(app, cli, m) { log(app, &format!("obfuscation failed: {why} - the mod is edited but not obfuscated."), "err"); failed.push((String::new(), "obfuscation failed".into())); }
    }
    remember(app);
    ok = ok || !done_off.is_empty() || !done_on.is_empty(); let ms = t0.elapsed().as_millis();
    if !failed.is_empty() { log(app, &format!("{} change(s) failed - {} other change(s) are in the mod.", failed.len(), done_off.len() + done_on.len()), "warn"); }
    log(app, &format!("Updated {m}: {sw_off} switched off, {sw_on} switched on"), "ok");
    log(app, &format!("Finished in {:.1}s", ms as f64 / 1000.0), if ok { "ok" } else { "warn" });
    out(ok, sw_off, sw_on, &failed, cancelled, emptied, Some(ms))
}
