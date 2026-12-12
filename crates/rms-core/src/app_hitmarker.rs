//! Hitmarker Tuner (features/hitmarker/ipc.js): file dialogs + save, "Load from game" (hm:scan) and "Install" through rivals-cli. Channels prefixed "hm:".
use crate::b64;
use crate::extract::{self as x, Container, Event, GameCache};
use crate::install;
use crate::ipc::App;
use crate::json::V;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const F: &str = "hitmarker";
const FILTERS: [&str; 4] = ["WBP_Reticle_FeedBackUI_V2", "WBP_Reticle_Reload", "img_reticle_reload_bar", "img_reticle_reload_progressbg"];

pub fn safe_name(n: &str) -> String { let s: String = n.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect(); let s = s.trim(); if s.is_empty() { "Hitmarker Custom".into() } else { s.to_string() } }
fn walk(d: &Path, o: &mut Vec<PathBuf>) { let Ok(rd) = fs::read_dir(d) else { return }; let mut es: Vec<_> = rd.flatten().collect(); es.sort_by_key(|e| e.file_name()); for e in es { let f = e.path(); if f.is_dir() { walk(&f, o) } else { o.push(f) } } }
/// /^pakchunk(UI|HQ)(-|_|$)/i
fn ui_hq(n: &str) -> bool { let l = n.to_ascii_lowercase(); ["pakchunkui", "pakchunkhq"].iter().any(|p| l.strip_prefix(p).map_or(false, |r| r.is_empty() || r.starts_with('-') || r.starts_with('_'))) }
/// /^(WBP_Reticle_FeedBackUI_V2|WBP_Reticle_Reload|img_reticle_reload_bar|img_reticle_reload_progressbg)\.(uasset|uexp)$/i
fn wanted(n: &str) -> bool { let l = n.to_ascii_lowercase(); FILTERS.iter().any(|f| { let f = f.to_ascii_lowercase(); l == format!("{f}.uasset") || l == format!("{f}.uexp") }) }
fn base(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }
fn file_v(name: &str, data: &[u8]) -> V { V::obj_of(vec![("name", V::s(name)), ("data", b64::to_v(data))]) }

/// files: [{path, data}] -> written under root; a path with `..`, `.` or `:` in it is refused
pub fn write_files(root: &Path, files: &V) -> Result<(), String> {
    for f in files.arr() {
        let path = f.get("path").and_then(|x| x.str()).unwrap_or(""); let rel: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if rel.iter().any(|p| *p == ".." || *p == "." || p.contains(':')) { return Err("Unsafe path in export".into()); }
        let mut dest = root.to_path_buf(); for p in &rel { dest.push(p); }
        if let Some(d) = dest.parent() { fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        fs::write(&dest, b64::from_v(f.get("data").unwrap_or(&V::Null)).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn set1(app: &App, k: &str, v: &str) { app.save_settings(&V::obj_of(vec![(k, V::s(v))])); }
fn sget(s: &V, k: &str) -> String { s.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
fn dir_of(p: &str) -> String { Path::new(p).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default() }
fn cache_dir(app: &App) -> String { app.user_dir().join("MRSwapperData").join("hm-game-extract").to_string_lossy().to_string() }

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null); let a1 = a.get(1).cloned().unwrap_or(V::Null);
    Some(match ch {
        "hm:open-files" => Ok(open_files(app)),
        "hm:save-zip" => save_zip(app, a0.str().unwrap_or(""), &a1),
        "hm:save-folder" => save_folder(app, a0.str().unwrap_or(""), &a1),
        "hm:scan" => scan(app, a0.get("force").map_or(false, |x| x.truthy())),
        "hm:cache:clear" => { GameCache::new(&cache_dir(app)).clear(); Ok(V::Bool(true)) }
        "hm:install" => install_files(app, a0.str().unwrap_or(""), &a1),
        "hm:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        _ => return None,
    })
}
pub fn on_start(_app: &Arc<App>) {}

fn open_files(app: &App) -> V {
    let s = app.load_settings(); let last = sget(&s, "hmLastOpenDir");
    let mut o = vec![("title", V::s("Open the vanilla .uasset and .uexp files")), ("multi", V::Bool(true)), ("filters", V::Arr(vec![
        V::obj_of(vec![("name", V::s("Unreal assets")), ("extensions", V::strs(&["uasset", "uexp"]))]), V::obj_of(vec![("name", V::s("All files")), ("extensions", V::strs(&["*"]))])]))];
    if !last.is_empty() { o.push(("defaultPath", V::s(&last))); }
    let r = app.dialog("open", &V::obj_of(o)); let paths: Vec<String> = r.get("paths").map(|p| p.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default();
    if r.get("canceled").map_or(false, |x| x.truthy()) || paths.is_empty() { return V::Arr(vec![]); }
    set1(app, "hmLastOpenDir", &dir_of(&paths[0]));
    V::Arr(paths.iter().map(|p| file_v(&base(Path::new(p)), &fs::read(p).unwrap_or_default())).collect())
}
fn save_zip(app: &App, name: &str, data: &V) -> Result<V, String> {
    let s = app.load_settings(); let last = sget(&s, "hmLastSaveDir"); let dir = if last.is_empty() { app.documents_dir() } else { PathBuf::from(last) };
    let r = app.dialog("save", &V::obj_of(vec![("title", V::s("Save mod zip")), ("defaultPath", V::s(&dir.join(format!("{}.zip", safe_name(name))).to_string_lossy())), ("filters", V::Arr(vec![V::obj_of(vec![("name", V::s("Zip archive")), ("extensions", V::strs(&["zip"]))])]))]));
    let file = r.get("paths").and_then(|p| p.arr().first()).and_then(|x| x.str()).map(String::from);
    let Some(file) = file.filter(|_| !r.get("canceled").map_or(false, |x| x.truthy())) else { return Ok(V::obj_of(vec![("ok", V::Bool(false)), ("canceled", V::Bool(true))])) };
    fs::write(&file, b64::from_v(data).unwrap_or_default()).map_err(|e| e.to_string())?;
    set1(app, "hmLastSaveDir", &dir_of(&file));
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("path", V::s(&file))]))
}
fn save_folder(app: &App, name: &str, files: &V) -> Result<V, String> {
    let s = app.load_settings(); let last = sget(&s, "hmLastSaveDir"); let dir = if last.is_empty() { app.documents_dir().to_string_lossy().to_string() } else { last };
    let r = app.dialog("folder", &V::obj_of(vec![("title", V::s("Choose where to create the mod folder")), ("defaultPath", V::s(&dir)), ("createDirectory", V::Bool(true))]));
    let pick = r.get("paths").and_then(|p| p.arr().first()).and_then(|x| x.str()).map(String::from);
    let Some(pick) = pick.filter(|_| !r.get("canceled").map_or(false, |x| x.truthy())) else { return Ok(V::obj_of(vec![("ok", V::Bool(false)), ("canceled", V::Bool(true))])) };
    let root = Path::new(&pick).join(safe_name(name)); write_files(&root, files)?;
    set1(app, "hmLastSaveDir", &pick);
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("path", V::s(&root.to_string_lossy()))]))
}

/// the reticle widgets live in the game's UI / HQ containers: extracted once into a cache, read from there on every later start (the cache is dropped when those containers change)
fn scan(app: &App, force: bool) -> Result<V, String> {
    app.acquire(F, "scan")?; app.clear_cancel(F);
    let cache = GameCache::new(&cache_dir(app)); let r = scan_inner(app, force, &cache);
    let out = match r {
        Err(e) => { if app.was_cancelled(F) { cache.clear(); app.task_emit(F, V::obj_of(vec![("type", V::s("log")), ("line", V::s("Scan stopped")), ("level", V::s("dim"))])); Ok(V::obj_of(vec![("cancelled", V::Bool(true))])) } else { Err(e) } }
        ok => ok,
    };
    app.release(F); out
}
fn scan_inner(app: &App, force: bool, cache: &GameCache) -> Result<V, String> {
    let e = app.env(); let game_found = e.get("gameFound").and_then(|x| x.bool()) == Some(true); let game_root = e.get("gameRoot").and_then(|x| x.str()).unwrap_or("").to_string();
    let all: Vec<Container> = if game_found { x::list_containers(&game_root, true) } else { vec![] };
    let prim: Vec<Container> = all.iter().filter(|c| ui_hq(&c.name)).cloned().collect();
    let sig = x::signature(if prim.is_empty() { &all } else { &prim });
    let st = cache.read_stamp();
    let read_cache = || -> Vec<V> { let mut fl = vec![]; walk(&cache.dir, &mut fl); fl.iter().filter(|f| wanted(&base(f))).map(|f| file_v(&base(f), &fs::read(f).unwrap_or_default())).collect() };
    let have = || { let n: Vec<String> = { let mut fl = vec![]; walk(&cache.dir, &mut fl); fl.iter().filter(|f| wanted(&base(f))).map(|f| base(f).to_lowercase()).collect() };
        ["wbp_reticle_feedbackui_v2.uasset", "wbp_reticle_feedbackui_v2.uexp", "wbp_reticle_reload.uasset", "wbp_reticle_reload.uexp"].iter().all(|w| n.iter().any(|x| x == w)) };
    let st_at = st.as_ref().and_then(|s| s.get("at").cloned()); let st_cont = st.as_ref().and_then(|s| s.get("containers").filter(|c| c.truthy()).cloned()).unwrap_or(V::Arr(vec![]));
    if !force && st.as_ref().and_then(|s| s.get("sig")).and_then(|x| x.str()) == Some(sig.as_str()) && have() {
        return Ok(V::obj_of(vec![("files", V::Arr(read_cache())), ("cached", V::Bool(true)), ("at", st_at.unwrap_or(V::Null)), ("containers", st_cont)]));
    }
    if !game_found && !force && have() {
        let mut o = vec![("files", V::Arr(read_cache())), ("cached", V::Bool(true)), ("stale", V::Bool(true))]; o.push(("at", st_at.unwrap_or(V::Null))); o.push(("containers", st_cont)); o.push(("note", V::s("Game folder not found; using the saved copy.")));
        return Ok(V::obj_of(o));
    }
    app.require_game()?; let cli = app.make_cli(F)?;
    cache.clear(); fs::create_dir_all(&cache.dir).map_err(|e| e.to_string())?;
    let lines: Mutex<Vec<String>> = Mutex::new(vec![]);
    let emit = |ev: Event| { if let Event::Log { line, .. } = &ev { if !line.is_empty() { lines.lock().unwrap().push(line.clone()); } } app.task_emit(F, App::event_v(&ev)); };
    let cancelled = || app.was_cancelled(F); let jobs = app.jobs();
    let run = |list: &[Container]| app.serial(|| { emit(Event::Log { line: format!("Reading {} game container(s) for the reticle files ({} at a time): {}", list.len(), jobs, list.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", ")), level: "dim".into() }); x::extract_pass(&cli, list, &cache.dir, &FILTERS, &emit, &cancelled, "Hitmarker", jobs) });
    let mut used: Vec<Container> = prim.clone();
    let mut r = run(if prim.is_empty() { &all } else { &prim });
    if r.cancelled { return Err("Cancelled.".into()); }
    if !have() && !prim.is_empty() && prim.len() < all.len() {      // not in UI / HQ on this build: look through the other containers too
        emit(Event::Log { line: "Not found in the UI / HQ containers, searching the other containers...".into(), level: "dim".into() });
        used = all.clone(); let rest: Vec<Container> = all.iter().filter(|c| !ui_hq(&c.name)).cloned().collect(); r = run(&rest);
        if r.cancelled { return Err("Cancelled.".into()); }
    }
    if !r.failed.is_empty() && r.failed.len() == (if used.is_empty() { 1 } else { used.len() }) && !have() { return Err(format!("rivals-cli could not read the game: {}", r.failed[0].1)); }
    // a short report of what was found, in case it was not
    { let mut fl = vec![]; walk(&cache.dir, &mut fl); let mut got: Vec<String> = fl.iter().map(|f| f.strip_prefix(&cache.dir).unwrap_or(f).to_string_lossy().replace('\\', "/")).collect(); got.sort();
      let have1 = |n: &str| got.iter().any(|g| g.rsplit('/').next().unwrap_or("").to_lowercase().starts_with(&format!("{}.", n.to_lowercase())));
      let mut rep = vec![format!("Searched: {}", used.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", "))];
      for n in FILTERS { rep.push(format!("{}{n}", if have1(n) { "found   " } else { "MISSING " })); }
      rep.push(String::new()); rep.push(format!("Everything matching \"Reticle\" / \"Reload\" that was extracted ({}):", got.len())); rep.extend(got.iter().cloned());
      let f = app.user_dir().join("MRSwapperData").join("hm-scan-report.txt"); let _ = fs::create_dir_all(f.parent().unwrap()); let _ = fs::write(f, rep.join("\r\n")); }
    if !have() {
        let mut fl = vec![]; walk(&cache.dir, &mut fl);
        let missing: Vec<&str> = ["WBP_Reticle_FeedBackUI_V2", "WBP_Reticle_Reload"].into_iter().filter(|n| !fl.iter().any(|f| base(f).to_lowercase().starts_with(&format!("{}.", n.to_lowercase())))).collect();
        cache.clear(); let l = lines.lock().unwrap(); let tail = if l.is_empty() { String::new() } else { format!(" {}", l[l.len().saturating_sub(2)..].join(" ")) };
        return Err(format!("Not found in the game files: {}. The game may have renamed or moved them; MRSwapperData\\hm-scan-report.txt lists what was found.The reticle widgets were not found in the game files.{tail}", missing.join(", ")));
    }
    let names: Vec<String> = used.iter().map(|c| c.name.clone()).collect(); let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    cache.write_stamp(&V::obj_of(vec![("sig", V::s(&sig)), ("at", V::Int(at)), ("containers", V::strs(&names))]));
    Ok(V::obj_of(vec![("files", V::Arr(read_cache())), ("cached", V::Bool(false)), ("at", V::Int(at)), ("containers", V::strs(&names))]))
}

/// packs the patched files (obfuscated), checks them and installs them into ~mods like the other tools do
fn install_files(app: &App, name: &str, files: &V) -> Result<V, String> {
    app.acquire(F, "build")?; app.clear_cancel(F);
    let mut work = PathBuf::new();
    let r = (|| -> Result<V, String> {
        let s = app.load_settings(); let e = app.require_game()?;
        let mut fin: String = safe_name(name).split_whitespace().collect(); if !install::has_suffix(&fin) { fin.push_str("_9999999_P"); }
        work = app.user_dir().join("work").join(format!("hm-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)));
        write_files(&work, files)?;
        let lines: Mutex<Vec<V>> = Mutex::new(vec![]);
        let emit = |ev: Event| { if let Event::Log { line, level } = ev { if !line.is_empty() { lines.lock().unwrap().push(V::obj_of(vec![("line", V::s(&line)), ("level", V::s(&level))])); } } };
        let cli = app.make_cli(F)?; let cancelled = || app.was_cancelled(F);
        let bd = sget(&s, "backupDir");
        let inst = install::install_mod(&install::Ctx { cli: &cli, src_dir: work.clone(), mod_name: fin.clone(), keep_backup: s.get("keepBackup").map_or(false, |x| x.truthy()), backup_dir: if bd.is_empty() { app.user_dir().join("backups").to_string_lossy().to_string() } else { bd },
            verify: s.get("verify").map_or(false, |x| x.truthy()), usmap: String::new(), emit: &emit, cancelled: &cancelled, waive_check: false })?;
        Ok(V::obj_of(vec![("ok", V::Bool(inst.ok)), ("installed", V::Bool(inst.installed)), ("name", V::s(if inst.name.is_empty() { &fin } else { &inst.name })), ("modsDir", e.get("modsDir").cloned().unwrap_or(V::Null)), ("lines", V::Arr(lines.into_inner().unwrap()))]))
    })();
    app.release(F); if !work.as_os_str().is_empty() { let _ = fs::remove_dir_all(&work); }
    r
}
