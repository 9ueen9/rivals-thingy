//! Bundle page: several IoStore mods merged into ONE mod in ~mods (rivals-cli `mods copy`), with the packages two of them both hold listed first,
//! and a check of the bundle against the game after a patch (`mods overrides`). Rust-only page, channels prefixed "bd:".
use crate::cli::Cli;
use crate::conflicts::base_name;
use crate::extract::Event;
use crate::install;
use crate::ipc::App;
use crate::json::V;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const F: &str = "bundle";
const DEFAULT_NAME: &str = "RivalsBundle";
const SUFFIX: &str = "_9999999_P";

fn sget(s: &V, k: &str) -> String { s.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
fn log(app: &App, line: &str, level: &str) { app.task_emit(F, App::event_v(&Event::Log { line: line.to_string(), level: level.to_string() })); }

/// the name the user typed -> a file-safe stem ("My Bundle!" -> "MyBundle"), the default when nothing is left
pub fn safe_stem(n: &str) -> String {
    let s: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    let s = s.trim_matches(|c| c == '_' || c == '-').to_string(); if s.is_empty() { DEFAULT_NAME.to_string() } else { s.chars().take(40).collect() }
}
/// the mod name in ~mods: `<stem>_9999999_P`
pub fn bundle_file(stem: &str) -> String { format!("{}{}", safe_stem(stem), SUFFIX) }

/// one mod of the bundle, as saved: `src` is "mods" (a name in ~mods) or "file" (a copy kept in MRSwapperData/bundle-sources, `ref` is its .utoc)
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub src: String, pub r: String, pub label: String }
impl Item {
    fn from_v(v: &V) -> Option<Item> { let r = sget(v, "ref"); if r.is_empty() { return None; } let src = if sget(v, "src") == "file" { "file" } else { "mods" }; let label = sget(v, "label"); Some(Item { src: src.into(), label: if label.is_empty() { base_name(&r) } else { label }, r }) }
    fn to_v(&self) -> V { V::obj_of(vec![("src", V::s(&self.src)), ("ref", V::s(&self.r)), ("label", V::s(&self.label))]) }
    fn id(&self) -> String { format!("{}:{}", self.src, self.r.to_ascii_lowercase()) }
}
fn items(app: &App) -> Vec<Item> { app.load_settings().get("bdMods").map(|a| a.arr().iter().filter_map(Item::from_v).collect()).unwrap_or_default() }
fn save_items(app: &App, list: &[Item]) { app.save_settings(&V::obj_of(vec![("bdMods", V::Arr(list.iter().map(Item::to_v).collect()))])); }
fn stem(app: &App) -> String { let n = sget(&app.load_settings(), "bdName"); safe_stem(&n) }
fn sources_dir(app: &App) -> PathBuf { app.user_dir().join("MRSwapperData").join("bundle-sources") }

// ------------------------------------------------------------------ what rivals-cli says about the installed mods
#[derive(Clone, Debug)]
struct Installed { name: String, enabled: bool, size: i64, kind: String }
fn installed(cli: &Cli) -> Result<Vec<Installed>, String> {
    let r = cli.run(&["mods", "list"], true);
    let Some(doc) = r.docs.iter().find(|d| matches!(d.get("mods"), Some(V::Arr(_)))) else { return Err(if r.error.is_empty() { "rivals-cli returned no mod list".into() } else { r.error }) };
    Ok(doc.get("mods").map(|m| m.arr().iter().map(|m| { let n = sget(m, "full_name"); let n = if n.is_empty() { sget(m, "display_name") } else { n };
        Installed { name: base_name(&n), enabled: m.get("enabled").and_then(|x| x.bool()) != Some(false), size: m.get("size_bytes").and_then(|x| x.int()).unwrap_or(0), kind: sget(m, "kind") } }).collect()).unwrap_or_default())
}
/// (packages as `/Game/...` paths without extension, loose files the pak carries)
fn files_of(cli: &Cli, r: &str, size: i64) -> Result<(Vec<String>, usize), String> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Vec<String>, usize)>>> = OnceLock::new();
    let key = format!("{}|{}", r.to_ascii_lowercase(), if size > 0 { size } else { fs::metadata(r).map(|m| m.len() as i64).unwrap_or(0) });
    let cache = CACHE.get_or_init(Default::default);
    if let Some(c) = cache.lock().unwrap().get(&key) { return Ok(c.clone()); }
    let res = cli.run(&["mods", "files", r], true);
    let Some(doc) = res.docs.iter().find(|d| matches!(d.get("container"), Some(V::Arr(_)))) else { return Err(if res.error.is_empty() { format!("rivals-cli could not list {r}") } else { res.error }) };
    let pk: Vec<String> = doc.get("container").map(|c| c.arr().iter().filter_map(|x| x.str()).map(pkg_of).collect()).unwrap_or_default();
    let loose = doc.get("pak").map(|p| p.arr().len()).unwrap_or(0);
    cache.lock().unwrap().insert(key, (pk.clone(), loose)); Ok((pk, loose))
}
/// `Marvel/Content/Marvel/UI/WBP_X.uasset` -> `Marvel/Content/Marvel/UI/WBP_X`
fn pkg_of(p: &str) -> String { let p = p.replace('\\', "/"); match p.rfind('.') { Some(i) if p[i..].eq_ignore_ascii_case(".uasset") || p[i..].eq_ignore_ascii_case(".umap") => p[..i].to_string(), _ => p } }
fn short(p: &str) -> String { p.rsplit('/').next().unwrap_or(p).to_string() }

/// packages held by more than one mod -> [{asset, short, mods: [labels, first listed first], winner}]; the last mod in the list wins (it goes into the bundle last)
pub fn overlaps(lists: &[(String, Vec<String>)]) -> Vec<V> {
    let mut by: Vec<(String, Vec<usize>)> = vec![]; let mut idx: HashMap<String, usize> = HashMap::new();
    for (i, (_, pk)) in lists.iter().enumerate() { for p in pk { let k = p.to_ascii_lowercase(); match idx.get(&k) { Some(&j) => { if !by[j].1.contains(&i) { by[j].1.push(i); } } None => { idx.insert(k, by.len()); by.push((p.clone(), vec![i])); } } } }
    let mut out: Vec<V> = by.into_iter().filter(|(_, v)| v.len() > 1).map(|(p, v)| {
        let mods: Vec<String> = v.iter().map(|&i| lists[i].0.clone()).collect(); let win = mods.last().cloned().unwrap_or_default();
        let note = if short(&p).eq_ignore_ascii_case("WBP_UIDPanel") { "The login panel: every mod that adds something to it needs it, and only one copy of it loads. Only the last mod's addition will run." } else { "" };
        V::obj_of(vec![("asset", V::s(&p)), ("short", V::s(&short(&p))), ("mods", V::strs(&mods)), ("winner", V::s(&win)), ("note", V::s(note))])
    }).collect();
    out.sort_by(|a, b| sget(a, "asset").to_ascii_lowercase().cmp(&sget(b, "asset").to_ascii_lowercase())); out
}

// ------------------------------------------------------------------ state
fn state(app: &App) -> Result<V, String> {
    let e = app.env(); if e.get("gameFound").and_then(|x| x.bool()) != Some(true) { return Ok(V::obj_of(vec![("gameFound", V::Bool(false))])); }
    let cli = app.make_cli(F)?; let s = app.load_settings(); let list = items(app); let inst = installed(&cli)?; let file = bundle_file(&stem(app));
    let here = |n: &str| inst.iter().find(|i| i.name.eq_ignore_ascii_case(n));
    let mut rows = vec![]; let mut lists: Vec<(String, Vec<String>)> = vec![];
    for it in &list {
        let present = if it.src == "file" { Path::new(&it.r).exists() } else { here(&it.r).is_some() };
        let (mut files, mut loose, mut why) = (0usize, 0usize, String::new());
        if present { match files_of(&cli, &it.r, here(&it.r).map_or(0, |i| i.size)) { Ok((pk, l)) => { files = pk.len(); loose = l; lists.push((it.label.clone(), pk)); } Err(m) => { why = m; } } }
        let enabled = if it.src == "file" { true } else { here(&it.r).map_or(false, |i| i.enabled) };
        rows.push(V::obj_of(vec![("id", V::s(&it.id())), ("label", V::s(&it.label)), ("src", V::s(&it.src)), ("missing", V::Bool(!present)), ("files", V::Int(files as i64)), ("loose", V::Int(loose as i64)), ("enabled", V::Bool(enabled)), ("error", V::s(&why))]));
    }
    let in_bundle: Vec<String> = list.iter().filter(|i| i.src == "mods").map(|i| i.r.to_ascii_lowercase()).collect();
    let cand: Vec<V> = inst.iter().filter(|i| i.kind.eq_ignore_ascii_case("iostore") && !i.name.eq_ignore_ascii_case(&file)).map(|i| V::obj_of(vec![("name", V::s(&i.name)), ("enabled", V::Bool(i.enabled)), ("size", V::Int(i.size)), ("inBundle", V::Bool(in_bundle.contains(&i.name.to_ascii_lowercase())))])).collect();
    Ok(V::obj_of(vec![("gameFound", V::Bool(true)), ("name", V::s(&stem(app))), ("file", V::s(&file)), ("off", V::Bool(s.get("bdOff").map_or(true, |x| x.truthy()))),
        ("mods", V::Arr(rows)), ("installed", V::Arr(cand)), ("overlaps", V::Arr(overlaps(&lists))), ("exists", V::Bool(here(&file).is_some())), ("built", s.get("bdBuilt").cloned().unwrap_or(V::Null))]))
}

// ------------------------------------------------------------------ edits of the list
fn add(app: &App, names: &[String]) -> Result<V, String> {
    let cli = app.make_cli(F)?; let inst = installed(&cli)?; let mut list = items(app);
    for n in names { let Some(i) = inst.iter().find(|i| i.name.eq_ignore_ascii_case(n)) else { continue }; let it = Item { src: "mods".into(), r: i.name.clone(), label: i.name.clone() }; if !list.iter().any(|x| x.id() == it.id()) { list.push(it); } }
    save_items(app, &list); state(app)
}
fn remove(app: &App, id: &str) -> Result<V, String> { let mut list = items(app); list.retain(|i| i.id() != id); save_items(app, &list); state(app) }
fn move_item(app: &App, id: &str, dir: i64) -> Result<V, String> {
    let mut list = items(app); if let Some(i) = list.iter().position(|x| x.id() == id) { let j = i as i64 + dir; if j >= 0 && (j as usize) < list.len() { list.swap(i, j as usize); } } save_items(app, &list); state(app)
}
/// the file dialog: .utoc / .pak (the .ucas beside it is needed too); each mod is copied into MRSwapperData/bundle-sources so the bundle does not depend on where the download sits
fn add_files(app: &App) -> Result<V, String> {
    let r = app.dialog("open", &V::obj_of(vec![("title", V::s("Choose the mods to add (.utoc or .pak)")), ("multi", V::Bool(true)), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("IoStore mods")), ("extensions", V::strs(&["utoc", "pak", "ucas"]))])]))]));
    let paths: Vec<String> = r.get("paths").map(|p| p.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default();
    if r.get("canceled").map_or(false, |x| x.truthy()) || paths.is_empty() { return Ok(V::obj_of(vec![("canceled", V::Bool(true))])); }
    let mut list = items(app); let mut skipped: Vec<String> = vec![];
    for p in &paths {
        let src = Path::new(p); let (Some(dir), Some(st)) = (src.parent(), src.file_stem().map(|s| s.to_string_lossy().to_string())) else { continue };
        let st = st.trim_end_matches(".disabled").to_string();
        let have = |e: &str| { let f = dir.join(format!("{st}.{e}")); if f.exists() { Some(f) } else { let d = dir.join(format!("{st}.{e}.disabled")); if d.exists() { Some(d) } else { None } } };
        let (Some(utoc), Some(ucas)) = (have("utoc"), have("ucas")) else { skipped.push(format!("{st}: needs its .utoc and .ucas next to it")); continue };
        let dest = sources_dir(app).join(&st); fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        fs::copy(&utoc, dest.join(format!("{st}.utoc"))).map_err(|e| e.to_string())?; fs::copy(&ucas, dest.join(format!("{st}.ucas"))).map_err(|e| e.to_string())?;
        if let Some(pk) = have("pak") { fs::copy(&pk, dest.join(format!("{st}.pak"))).map_err(|e| e.to_string())?; }
        let it = Item { src: "file".into(), r: dest.join(format!("{st}.utoc")).to_string_lossy().to_string(), label: st.clone() };
        if !list.iter().any(|x| x.id() == it.id()) { list.push(it); }
    }
    save_items(app, &list); let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("skipped".into(), V::strs(&skipped))); } Ok(o)
}

// ------------------------------------------------------------------ build / unbundle / check
fn build(app: &App) -> Result<V, String> {
    app.acquire(F, "build")?; app.clear_cancel(F);
    let r = build_inner(app); app.release(F); r
}
fn build_inner(app: &App) -> Result<V, String> {
    let e = app.require_game()?; let _ = e; let cli = app.make_cli(F)?; let list = items(app); let file = bundle_file(&stem(app));
    if list.len() < 2 { return Err("Add at least two mods to make a bundle.".into()); }
    let inst = installed(&cli)?;
    let mut refs: Vec<(Item, bool, usize)> = vec![];       // (item, enabled in ~mods, loose files)
    for it in &list {
        let h = inst.iter().find(|i| i.name.eq_ignore_ascii_case(&it.r));
        if it.src == "file" { if !Path::new(&it.r).exists() { return Err(format!("{} is no longer in the app's folder. Remove it from the list and add it again.", it.label)); } }
        else if h.is_none() { return Err(format!("{} is not in ~mods any more. Remove it from the list or install it again.", it.label)); }
        let loose = files_of(&cli, &it.r, h.map_or(0, |i| i.size)).map(|x| x.1).unwrap_or(0);
        refs.push((it.clone(), h.map_or(true, |i| i.enabled), loose));
    }
    let mut replaced_all: Vec<String> = vec![]; let mut warnings: Vec<String> = vec![]; let mut copied = 0usize;
    log(app, &format!("Building {file} from {} mods", refs.len()), "");
    for (n, (it, _, _)) in refs.iter().enumerate() {
        if app.was_cancelled(F) { return Ok(V::obj_of(vec![("cancelled", V::Bool(true))])); }
        let args: Vec<&str> = if n == 0 { vec!["mods", "copy", &it.r, "--to", &file, "--overwrite"] } else { vec!["mods", "copy", &it.r, "--into", &file] };
        let r = cli.run(&args, true);
        if !r.error.is_empty() { return Err(format!("{}: {}", it.label, r.error)); }
        let doc = r.docs.iter().find(|d| d.get("kept").is_some() || d.get("copied").is_some()).cloned().unwrap_or(V::Null);
        let got = doc.get("kept").or_else(|| doc.get("copied")).map(|a| a.arr().len()).unwrap_or(0); copied += got;
        let rep: Vec<String> = doc.get("replaced").map(|a| a.arr().iter().filter_map(|x| x.str().map(short)).collect()).unwrap_or_default();
        for w in doc.get("warnings").map(|a| a.arr()).unwrap_or(&[]) { if let Some(w) = w.str() { if !w.contains("is still switched on") { warnings.push(format!("{}: {w}", it.label)); } } }
        for w in doc.get("needed").map(|a| a.arr()).unwrap_or(&[]) { if let Some(w) = w.str() { warnings.push(format!("{}: needs {} which is not in the bundle", it.label, short(w))); } }
        log(app, &format!("{}: {got} package(s){}", it.label, if rep.is_empty() { String::new() } else { format!(", replaced {} the earlier mods had", rep.join(", ")) }), "ok");
        replaced_all.extend(rep);
    }
    // the bundle has to read back the way the game will load it
    let chk = cli.run(&["mods", "check", &file], false);
    let ok_check = chk.error.is_empty(); if !ok_check { for (st, name, body) in install::check_steps(&chk.out).into_iter().filter(|s| s.0 == "fail") { let _ = st; log(app, &format!("Check failed: {name} {}", body.first().cloned().unwrap_or_default()), "warn"); } if install::check_steps(&chk.out).is_empty() { log(app, &format!("Check: {}", chk.error), "warn"); } }
    // the originals go off so the game does not load every package twice
    let off = app.load_settings().get("bdOff").map_or(true, |x| x.truthy()); let mut disabled: Vec<String> = vec![]; let mut kept_on: Vec<String> = vec![];
    if off {
        for (it, enabled, loose) in &refs {
            if it.src != "mods" || !*enabled { continue; }
            if *loose > 0 { kept_on.push(it.label.clone()); continue; }
            let d = cli.run(&["mods", "disable", &it.r], false);
            if d.error.is_empty() { disabled.push(it.r.clone()); } else { log(app, &format!("Could not switch {} off: {}", it.label, d.error), "warn"); }
        }
        if !disabled.is_empty() { log(app, &format!("Switched off: {}", disabled.join(", ")), "dim"); }
        if !kept_on.is_empty() { log(app, &format!("{} carry loose files (INI and the like) the bundle cannot hold, so they stay on", kept_on.join(", ")), "warn"); }
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let prev = app.load_settings().get("bdBuilt").map(|b| b.get("disabled").map(|d| d.arr().iter().filter_map(|x| x.str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default()).unwrap_or_default();
    let mut all_dis = prev; for d in &disabled { if !all_dis.iter().any(|x| x.eq_ignore_ascii_case(d)) { all_dis.push(d.clone()); } }
    let built = V::obj_of(vec![("at", V::Int(at)), ("name", V::s(&file)), ("mods", V::strs(&refs.iter().map(|r| r.0.label.clone()).collect::<Vec<_>>())), ("disabled", V::strs(&all_dis))]);
    app.save_settings(&V::obj_of(vec![("bdBuilt", built)]));
    log(app, &format!("Installed {file} in the game's ~mods folder"), "ok");
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("name", V::s(&file)), ("files", V::Int(copied as i64)), ("replaced", V::strs(&replaced_all)), ("warnings", V::strs(&warnings)), ("checkFailed", V::Bool(!ok_check)), ("disabled", V::strs(&disabled)), ("keptOn", V::strs(&kept_on))]))
}
/// takes the bundle out of ~mods and switches the originals it replaced back on
fn unbundle(app: &App) -> Result<V, String> {
    app.acquire(F, "build")?; app.clear_cancel(F);
    let r = (|| -> Result<V, String> {
        let cli = app.make_cli(F)?; let file = bundle_file(&stem(app)); let s = app.load_settings();
        let dis: Vec<String> = s.get("bdBuilt").and_then(|b| b.get("disabled")).map(|d| d.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default();
        let r = install::uninstall_mod(&cli, &file); if r.get("ok").and_then(|x| x.bool()) != Some(true) && !sget(&r, "error").starts_with("No mod named") { return Err(sget(&r, "error")); }
        let mut back = vec![]; for d in &dis { let e = cli.run(&["mods", "enable", d], false); if e.error.is_empty() { back.push(d.clone()); } else { log(app, &format!("Could not switch {d} back on: {}", e.error), "warn"); } }
        app.save_settings(&V::obj_of(vec![("bdBuilt", V::Null)])); log(app, &format!("Removed {file}; switched back on: {}", if back.is_empty() { "nothing".into() } else { back.join(", ") }), "ok");
        Ok(V::obj_of(vec![("ok", V::Bool(true)), ("enabled", V::strs(&back))]))
    })();
    app.release(F); r
}
/// `mods overrides`: which of the bundle's packages no longer match the game's current copy (a patch changed the game's file)
fn check(app: &App) -> Result<V, String> {
    let cli = app.make_cli(F)?; let file = bundle_file(&stem(app)); let r = cli.run(&["mods", "overrides", &file], false);
    if !r.error.is_empty() { return Ok(V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s(&r.error))])); }
    let o = install::parse_overrides(&r.out);
    let stale: Vec<V> = o.other.iter().map(|(p, v)| V::obj_of(vec![("pkg", V::s(p)), ("short", V::s(&short(&pkg_of(p)))), ("verdict", V::s(v))])).collect();
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("packages", V::Int(o.packages)), ("matching", V::Int(o.matching)), ("stale", V::Arr(stale))]))
}

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "bd:state" => state(app),
        "bd:add" => add(app, &a0.arr().iter().filter_map(|x| x.str().map(String::from)).collect::<Vec<_>>()),
        "bd:add-files" => add_files(app),
        "bd:remove" => remove(app, a0.str().unwrap_or("")),
        "bd:move" => move_item(app, &sget(&a0, "id"), a0.get("dir").and_then(|x| x.int()).unwrap_or(0)),
        "bd:name" => { app.save_settings(&V::obj_of(vec![("bdName", V::s(&safe_stem(a0.str().unwrap_or(""))))])); state(app) }
        "bd:off" => { app.save_settings(&V::obj_of(vec![("bdOff", V::Bool(a0.truthy()))])); state(app) }
        "bd:build" => build(app),
        "bd:unbundle" => unbundle(app),
        "bd:check" => check(app),
        "bd:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        _ => return None,
    })
}
pub fn on_start(_app: &Arc<App>) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn names_are_file_safe() { assert_eq!(safe_stem("My Bundle!"), "MyBundle"); assert_eq!(safe_stem("  "), DEFAULT_NAME); assert_eq!(bundle_file("a_b"), "a_b_9999999_P"); assert_eq!(safe_stem(&"x".repeat(60)).len(), 40); }
    #[test] fn overlap_lists_the_packages_two_mods_hold() {
        let l = vec![("pps".to_string(), vec!["Marvel/Content/UI/WBP_UIDPanel".into(), "Marvel/Content/A/b".into()]), ("fov".to_string(), vec!["marvel/content/ui/wbp_uidpanel".into(), "Marvel/Content/F/c".into()]), ("menu".to_string(), vec!["Marvel/Content/UI/WBP_UIDPanel".into()])];
        let o = overlaps(&l); assert_eq!(o.len(), 1); assert_eq!(sget(&o[0], "short"), "WBP_UIDPanel"); assert_eq!(o[0].get("mods").unwrap().arr().len(), 3); assert_eq!(sget(&o[0], "winner"), "menu"); assert!(!sget(&o[0], "note").is_empty());
        assert!(overlaps(&l[..1]).is_empty());
    }
    #[test] fn packages_lose_their_extension() { assert_eq!(pkg_of("Marvel/Content/X/Y.uasset"), "Marvel/Content/X/Y"); assert_eq!(pkg_of("a\\b.UMAP"), "a/b"); assert_eq!(pkg_of("Config/x.ini"), "Config/x.ini"); }
}
