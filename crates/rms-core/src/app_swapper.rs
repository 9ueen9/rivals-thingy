//! Skin Swap (features/swapper/ipc.js): the engine bridge (in-process: bridge.rs), game extraction, hero list, build / install and the installed-mods list.
//! Channels are prefixed "swap:". The engine (bridge.rs / swap.rs) runs inside the app, so "starting Python" only reports the built-in engine.
use crate::bridge::Bridge;
use crate::cli::Cli;
use crate::edit;
use crate::extract::{self as x, Event, GameCache};
use crate::install;
use crate::ipc::App;
use crate::json::V;
use crate::ns_util as u;
use crate::app_noimpact as nia;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const F: &str = "swapper";
const IDS_URL: &str = "https://raw.githubusercontent.com/donutman07/MarvelRivalsCharacterIDs/main/MarvelRivalsCharacterIDs.md";

static BR: Mutex<Option<Bridge>> = Mutex::new(None);

// ---------------------------------------------------------------------------------------------------- small helpers
fn sget(s: &V, k: &str) -> String { match s.get(k) { Some(V::Str(x)) => x.clone(), Some(V::Int(i)) => i.to_string(), _ => String::new() } }
fn flag(s: &V, k: &str) -> bool { s.get(k).map_or(false, |x| x.truthy()) }
fn log(app: &App, line: &str, level: &str) { app.task_emit(F, App::event_v(&Event::Log { line: line.to_string(), level: level.to_string() })); }
fn emit_ev(app: &App) -> impl Fn(Event) + Sync + '_ { move |e| app.task_emit(F, App::event_v(&e)) }
fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn data_dir(app: &App) -> PathBuf { app.user_dir().join("MRSwapperData") }
fn d3(s: &str) -> bool { s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()) }
fn or_def(s: String, d: &str) -> String { if s.is_empty() { d.to_string() } else { s } }
/// `a` with some keys set (engineArgs / the build's own fields)
fn with(a: &V, extra: Vec<(&str, V)>) -> V {
    let mut o: Vec<(String, V)> = match a { V::Obj(o) => o.clone(), _ => vec![] };
    for (k, v) in extra { if let Some(e) = o.iter_mut().find(|e| e.0 == k) { e.1 = v; } else { o.push((k.to_string(), v)); } }
    V::Obj(o)
}
fn unique_dir(parent: &Path, name: &str) -> PathBuf { let mut p = parent.join(name); let mut n = 2; while p.exists() { p = parent.join(format!("{name}_{n}")); n += 1; } p }
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() { let (s, d) = (e.path(), to.join(e.file_name())); if s.is_dir() { copy_tree(&s, &d)?; } else { fs::copy(&s, &d)?; } }
    Ok(())
}
fn backup_dir(app: &App, s: &V) -> String { let b = sget(s, "backupDir"); if b.is_empty() { app.user_dir().join("backups").to_string_lossy().to_string() } else { b } }

// ---------------------------------------------------------------------------------------------------- the engine
fn with_engine<T>(app: &App, f: impl FnOnce(&mut Bridge) -> Result<T, String>) -> Result<T, String> {
    let mut g = BR.lock().unwrap_or_else(|p| p.into_inner());
    if g.is_none() { *g = Some(Bridge::new(&app.engine_dir().to_string_lossy())); }
    f(g.as_mut().unwrap())
}
fn request(app: &App, cmd: &str, args: &V) -> Result<V, String> {
    with_engine(app, |b| { let mut emit = |l: &str| { if !crate::buildlog::quiet_line(l) { log(app, l, ""); } }; b.handle(cmd, args, &mut emit) })
}
fn cache(app: &App) -> GameCache { GameCache::new(&data_dir(app).join("game-extract").to_string_lossy()) }
/// NOT "cache": Chromium owns userData/Cache and Windows paths are case-insensitive (kept for the same folder as the Electron app)
fn vanilla_dir(app: &App) -> String { let s = app.load_settings(); if sget(&s, "source") == "game" { cache(app).dir.to_string_lossy().to_string() } else { sget(&s, "vanilla") } }

// ---------------------------------------------------------------------------------------------------- hero names / skin IDs (donutman07/MarvelRivalsCharacterIDs)
fn bundled_ids(app: &App) -> PathBuf { app.engine_dir().join("hero_id.txt") }
fn ids_file(app: &App) -> PathBuf { data_dir(app).join("MarvelRivalsCharacterIDs.md") }
fn ids_meta(app: &App) -> PathBuf { data_dir(app).join("ids-meta.json") }
/// (path, kind, at)
pub(crate) fn active_ids(app: &App) -> (String, &'static str, Option<i64>) {
    let s = app.load_settings(); let custom = sget(&s, "ids"); let b = bundled_ids(app);
    if !custom.is_empty() && Path::new(&custom) != b.as_path() && Path::new(&custom).exists() { return (custom, "custom", None); }
    if ids_file(app).exists() { return (ids_file(app).to_string_lossy().to_string(), "online", Some(app.read_json(&ids_meta(app)).get("at").and_then(|x| x.int()).unwrap_or(0))); }
    (b.to_string_lossy().to_string(), "bundled", None)
}
/// text of a URL (curl.exe ships with Windows 10+); RMS_IDS_FILE reads a local file instead (tests)
fn http_get(url: &str, secs: u32) -> Result<String, String> {
    if let Ok(f) = std::env::var("RMS_IDS_FILE") { return fs::read_to_string(&f).map_err(|e| e.to_string()); }
    let mut c = std::process::Command::new("curl"); c.args(["-sSL", "--fail", "--max-time", &secs.to_string(), url]).stdin(std::process::Stdio::null());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    let o = c.output().map_err(|e| format!("curl: {e}"))?;
    if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr).trim().to_string(); return Err(if e.is_empty() { format!("curl exit {}", o.status.code().unwrap_or(-1)) } else { e }); }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}
/// lines like `| 1045 |` (4 digits between pipes at the start of a line)
fn count_hero_rows(t: &str) -> usize {
    t.lines().filter(|l| { let b = l.as_bytes(); if b.first() != Some(&b'|') { return false; } let r = l[1..].trim_start(); let d = r.bytes().take_while(u8::is_ascii_digit).count(); d == 4 && r[4..].trim_start().starts_with('|') }).count()
}
/// `| 1045501 |` anywhere (matches do not overlap)
fn count_skin_cells(t: &str) -> usize {
    let b = t.as_bytes(); let (mut i, mut n) = (0, 0);
    while i < b.len() {
        if b[i] == b'|' {
            let mut j = i + 1; while j < b.len() && (b[j] as char).is_whitespace() { j += 1; }
            let s = j; while j < b.len() && b[j].is_ascii_digit() { j += 1; }
            if j - s == 7 { while j < b.len() && (b[j] as char).is_whitespace() { j += 1; } if j < b.len() && b[j] == b'|' { n += 1; i = j + 1; continue; } }
        }
        i += 1;
    }
    n
}
/// downloads the list when it is older than 12 h (or forced); keeps the old copy when offline or the format looks wrong
fn update_ids(app: &App, force: bool) -> V {
    let s = app.load_settings(); let meta = app.read_json(&ids_meta(app));
    let fresh = ids_file(app).exists() && now_ms() - meta.get("at").and_then(|x| x.int()).unwrap_or(0) < 12 * 3600 * 1000;
    if !force && (!flag(&s, "autoUpdateIds") || fresh) { return V::obj_of(vec![("skipped", V::Bool(true))]); }
    let r = (|| -> Result<V, String> {
        let text = http_get(IDS_URL, 8)?;
        let (heroes, skins) = (count_hero_rows(&text), count_skin_cells(&text));
        if heroes < 20 || skins < 100 { return Err("unexpected file format".into()); }
        let _ = fs::create_dir_all(data_dir(app)); fs::write(ids_file(app), &text).map_err(|e| e.to_string())?;
        fs::write(ids_meta(app), V::obj_of(vec![("at", V::Int(now_ms())), ("heroes", V::Int(heroes as i64)), ("skins", V::Int(skins as i64))]).dump()).map_err(|e| e.to_string())?;
        Ok(V::obj_of(vec![("ok", V::Bool(true)), ("heroes", V::Int(heroes as i64)), ("skins", V::Int(skins as i64))]))
    })();
    match r { Ok(v) => v, Err(e) => V::obj_of(vec![("error", V::s(&e))]) }
}
fn engine_args(app: &App, a: &V) -> V { with(a, vec![("vanilla", V::s(&vanilla_dir(app))), ("ids", V::s(&active_ids(app).0))]) }

// ---------------------------------------------------------------------------------------------------- mods in ~mods, the Skin Swap record, the MVP records
fn swap_mods_file(app: &App) -> PathBuf { app.user_dir().join("swap-mods.json") }
fn swap_mods(app: &App) -> Vec<String> { app.read_json(&swap_mods_file(app)).get("names").map(|n| n.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default() }
fn no_pak(n: &str) -> String { if n.to_ascii_lowercase().ends_with(".pak") { n[..n.len() - 4].to_string() } else { n.to_string() } }
/// the Conflicts page labels these as Skin Swap mods
fn remember_mod(app: &App, name: &str, add: bool) {
    let mut set = swap_mods(app); let n = no_pak(name); if n.is_empty() { return; }
    if add { if !set.contains(&n) { set.push(n); } } else { set.retain(|x| *x != n); }
    app.write_json(&swap_mods_file(app), &V::obj_of(vec![("names", V::strs(&set))]));
}
/// name (lowercase, no extension) -> [(file, size)] for the pak / utoc / ucas files in ~mods (two folder levels)
fn mod_files(app: &App) -> HashMap<String, Vec<(PathBuf, u64)>> {
    let mut out: HashMap<String, Vec<(PathBuf, u64)>> = HashMap::new(); let root = sget(&app.env(), "modsDir"); if root.is_empty() { return out; }
    fn walk(dir: &Path, depth: u32, out: &mut HashMap<String, Vec<(PathBuf, u64)>>) {
        let Ok(rd) = fs::read_dir(dir) else { return }; let mut es: Vec<_> = rd.flatten().collect(); es.sort_by_key(|e| e.file_name());
        for e in es { let f = e.path();
            if f.is_dir() { if depth < 2 { walk(&f, depth + 1, out); } continue; }
            let n = e.file_name().to_string_lossy().to_string(); let l = n.to_ascii_lowercase(); let l2 = l.strip_suffix(".disabled").unwrap_or(&l).to_string();
            let Some(ext) = [".pak", ".utoc", ".ucas"].iter().find(|x| l2.ends_with(**x)) else { continue };
            let size = fs::metadata(&f).map(|m| m.len()).unwrap_or(0); out.entry(l2[..l2.len() - ext.len()].to_string()).or_default().push((f, size));
        }
    }
    walk(Path::new(&root), 0, &mut out); out
}

/// the one shared mod that holds the changed MVP table for every hero (each swap mod carrying its own copy would let only one of them win)
fn mvp_mod_name(app: &App) -> String {
    let n = sget(&app.load_settings(), "swMvpName"); let n = n.trim();
    let ok = n.strip_suffix("_P").and_then(|r| r.rfind('_').map(|i| &r[i + 1..])).map_or(false, |d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    if ok { n.to_string() } else { "zMvpScenes_9999999_P".to_string() }
}
fn mvp_file(app: &App) -> PathBuf { app.user_dir().join("swap-mvp.json") }
fn mvp_json(app: &App) -> V { let j = app.read_json(&mvp_file(app)); if matches!(j, V::Obj(_)) { j } else { V::Obj(vec![]) } }
fn mvp_records(app: &App) -> Vec<V> { match mvp_json(app).get("entries") { Some(V::Arr(a)) => a.clone(), _ => vec![] } }
fn mvp_set(app: &App, extra: Vec<(&str, V)>) { app.write_json(&mvp_file(app), &with(&mvp_json(app), extra)); }
/// Set: one record per hero and base skin. Clear: drops that record and notes the swap as "no MVP scene wanted" (the recheck leaves it alone). RemoveName: a deleted swap.
enum MvpRec { Set(V), Clear { ch: String, target: String, name: String }, RemoveName(String) }
fn set_mvp_record(app: &App, r: MvpRec) {
    let j = mvp_json(app); let mut list = mvp_records(app);
    let mut skip: Vec<String> = j.get("skipped").map(|a| a.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default();
    let tg = |x: &V| or_def(sget(x, "target"), "001");
    let (drop_name, add_skip) = match &r { MvpRec::RemoveName(n) => (n.clone(), None), MvpRec::Clear { name, .. } => (name.clone(), Some(name.clone())), MvpRec::Set(e) => (sget(e, "name"), None) };
    skip.retain(|n| *n != drop_name);
    match r {
        MvpRec::RemoveName(n) => list.retain(|x| sget(x, "name") != n),
        MvpRec::Clear { ch, target, .. } => { list.retain(|x| !(sget(x, "char") == ch && tg(x) == or_def(target.clone(), "001"))); if let Some(n) = add_skip { if !n.is_empty() { skip.push(n); } } }
        MvpRec::Set(e) => { list.retain(|x| !(sget(x, "char") == sget(&e, "char") && tg(x) == tg(&e))); list.push(e); }
    }
    mvp_set(app, vec![("entries", V::Arr(list)), ("skipped", V::strs(&skip))]);
}

/// the game's MVP table (UIHeroMVPTable) and the lobby tables as files + a JSON dump of their rows
fn extract_mvp(app: &App, cli: &Cli, dir: &Path) -> Result<usize, String> {
    let e = app.require_game()?; let containers = x::list_containers(&sget(&e, "gameRoot"), true); if containers.is_empty() { return Ok(0); }
    let emit = emit_ev(app); let jobs = app.jobs();
    let r = x::extract_pass(cli, &containers, dir, &["UIHeroMVPTable", "UISkinTable", "UIHeroTable", "Data/DataTable/MarvelItemTable", "Data/DataTable/MarvelHeroSkinTable"], &emit, &|| false, "MVP / skin tables", jobs);
    if r.extracted == 0 { return Ok(0); }
    let mut ok = 0;                                    // the MVP table (scene) and the lobby table (Costumes-page background), each with a JSON dump of its rows
    for (name, rel) in [("UIHeroMVPTable", "UI/HeroSkin/UIHeroMVPTable"), ("UISkinTable", "HeroGallery/UISkinTable"), ("MarvelHeroSkinTable", "MarvelHeroSkinTable")] {
        let p = format!("Marvel/Content/Marvel/Data/DataTable/{rel}.uasset");
        let d = cli.run(&["asset", "dump", &p, "--from", "game"], true);
        match d.docs.iter().find(|x| matches!(x.get("exports"), Some(v) if v.truthy())) {
            None => { let why = if !d.error.is_empty() { d.error.clone() } else if !d.err.is_empty() { d.err.clone() } else { "no error text".into() }; log(app, &format!("{name}: the dump gave no data ({}; {} bytes, {} document(s))", why.chars().take(220).collect::<String>(), d.out.len(), d.docs.len()), "warn"); }
            Some(doc) => { if fs::write(dir.join(format!("{name}.json")), doc.dump()).is_ok() { ok += 1; } }
        }
    }
    Ok(ok)
}
fn uasset_names(dir: &Path) -> Vec<String> {
    let mut n: Vec<String> = u::walk_files(dir).iter().filter_map(|f| { let b = f.file_name()?.to_string_lossy().to_string(); if b.to_ascii_lowercase().ends_with(".uasset") { Some(b[..b.len() - 7].to_string()) } else { None } }).collect(); n.sort(); n
}
/// rebuild the shared MVP table mod from the records of the swap mods that are still installed (none left: remove it)
/// what a sync did: the shared mod was written, how many heroes it edits, and the table lines saying a skin has no scene in the game
#[derive(Default)]
struct SyncInfo { ok: bool, edits: i64, warns: Vec<String> }
/// `fresh`: read the game's tables again instead of using the saved copy
/// hero: the build log shows only this hero's table lines (the table mod holds every swapped hero)
fn sync_mvp_table(app: &App, cli: &Cli, cancelled: &(dyn Fn() -> bool + Sync), fresh: bool, hero: Option<&str>) -> Result<SyncInfo, String> {
    let mut info = SyncInfo::default();
    let have = mod_files(app); let s = app.load_settings(); let mvp_mod = mvp_mod_name(app); let old = sget(&mvp_json(app), "mod");
    let has = |n: &str| have.contains_key(&n.to_ascii_lowercase());
    if !old.is_empty() && old != mvp_mod && has(&old) { let r = install::uninstall_mod(cli, &old); if flag(&r, "ok") { log(app, &format!("MVP: removed the MVP scene mod under its old name {old}"), "dim"); } }
    let all = mvp_records(app); let keep: Vec<V> = all.iter().filter(|r| has(&sget(r, "name"))).cloned().collect();
    if keep.len() != all.len() { mvp_set(app, vec![("entries", V::Arr(keep.clone()))]); }
    if keep.is_empty() { if has(&mvp_mod) { let r = install::uninstall_mod(cli, &mvp_mod); if flag(&r, "ok") { log(app, &format!("MVP: no MVP scene swap is left - removed {mvp_mod} from ~mods"), "dim"); } } return Ok(info); }
    let dir = app.user_dir().join("work").join(format!("mvp{}", now_ms())); let (tdir, out) = (dir.join("t"), dir.join("out")); let _ = fs::create_dir_all(&tdir);
    let r = (|| -> Result<(), String> {
        let t0 = std::time::Instant::now(); let cdir = app.user_dir().join("mvp-cache");
        let sig = app.require_game().ok().map(|e| x::signature(&x::list_containers(&sget(&e, "gameRoot"), true))).unwrap_or_default();
        let cst = app.read_json(&cdir.join("stamp.json"));
        if !fresh && !sig.is_empty() && sget(&cst, "sig") == sig && cdir.join("t").join("UIHeroMVPTable.json").exists() && cdir.join("t").join("MarvelHeroSkinTable.json").exists() {
            copy_tree(&cdir.join("t"), &tdir).map_err(|e| e.to_string())?; log(app, "MVP: using the saved game tables (the game has not changed)", "dim");
        } else {
            log(app, "Reading the game's MVP table...", "dim");
            if app.serial(|| extract_mvp(app, cli, &tdir))? == 0 { log(app, "MVP: the game's MVP table was not found - the MVP scene is not swapped", "warn"); return Ok(()); }
            if !sig.is_empty() { let _ = fs::remove_dir_all(&cdir); if copy_tree(&tdir, &cdir.join("t")).is_ok() { app.write_json(&cdir.join("stamp.json"), &V::obj_of(vec![("sig", V::s(&sig))])); } }   // the cache is only a speed-up
        }
        let recs: Vec<V> = keep.iter().map(|r| V::obj_of(vec![("char", V::s(&sget(r, "char"))), ("skin", V::s(&sget(r, "skin"))), ("target", V::s(&sget(r, "target"))), ("sources", r.get("chain").cloned().unwrap_or(V::Null)),
            ("mvp", V::Bool(!matches!(r.get("mvp"), Some(V::Bool(false))))), ("bg", V::Bool(flag(r, "bg"))), ("portrait", V::Bool(flag(r, "pt"))), ("voice", V::s(&sget(r, "voice"))), ("look", V::Bool(flag(r, "look"))), ("lookState", V::Bool(!matches!(r.get("lookState"), Some(V::Bool(false))))), ("lookRes", V::Bool(!matches!(r.get("lookRes"), Some(V::Bool(false))))), ("lookFiles", V::Bool(flag(r, "lookFiles"))), ("have", r.get("have").cloned().unwrap_or(V::Arr(vec![])))])).collect();
        let mut vanilla = String::new();                  // the game files the animation data switch reads (read once, only when a swap uses it)
        if keep.iter().any(|r| flag(r, "look") && flag(r, "lookFiles")) {
            let c = cache(app);
            match app.require_game().and_then(|e| app.serial(|| x::ensure_anim_data(&x::Ctx { cli, game_root: sget(&e, "gameRoot"), cache: &c, emit: &emit_ev(app), cancelled, force: false, jobs: app.jobs() }))) {
                Ok(_) => vanilla = c.dir.to_string_lossy().to_string(),
                Err(e) if e.contains("Cancelled") => return Err(e),
                Err(e) => log(app, &format!("Animation data files: could not be read from the game ({e})"), "warn"),
            }
        }
        let res = request(app, "mvptable", &V::obj_of(vec![("out", V::s(&out.to_string_lossy())), ("mvpDir", V::s(&tdir.to_string_lossy())), ("vanilla", V::s(&vanilla)), ("records", V::Arr(recs))]))?;
        let mut others: std::collections::BTreeSet<String> = Default::default();
        for l in res.get("log").map(|l| l.arr().to_vec()).unwrap_or_default() {
            let l = l.str().unwrap_or("").to_string(); let lv = if l.contains("left unchanged") { "warn" } else { "dim" };
            match hero.and_then(|_| crate::buildlog::table_line_hero(&l)) { Some(h) if Some(h.as_str()) != hero => { others.insert(h); } _ => log(app, &l, lv) }
            if lv == "warn" { info.warns.push(l); }
        }
        if !others.is_empty() { log(app, &format!("MVP scene / Costumes background / voice / portrait of the {} other hero(es) in the table mod: kept as they were", others.len()), "dim"); }
        info.edits = res.get("edits").and_then(|x| x.int()).unwrap_or(0);
        if !flag(&res, "ok") { if has(&mvp_mod) { let _ = install::uninstall_mod(cli, &mvp_mod); } return Ok(()); }
        let names = uasset_names(&out); log(app, &format!("Tables in the mod: {}", names.join(", ")), "dim");
        let tab_key = names.join("|"); let prev = mvp_json(app); let edits = res.get("edits").and_then(|x| x.int()).unwrap_or(0);
        if has(&mvp_mod) && sget(&prev, "mod") == mvp_mod && sget(&prev, "tables") == tab_key {      // same tables as before: put the new ones straight into the installed mod (the pack step reads it back before replacing)
            let pk = cli.run(&["mods", "pack", &out.to_string_lossy(), "--into", &mvp_mod], false);
            if pk.error.is_empty() { mvp_set(app, vec![("mod", V::s(&mvp_mod)), ("tables", V::s(&tab_key)), ("gameSig", V::s(&sig))]); log(app, &format!("MVP scene mod {mvp_mod} updated in place ({edits} hero(es), {:.1}s)", t0.elapsed().as_secs_f64()), "ok"); info.ok = true; return Ok(()); }
            log(app, &format!("MVP: could not update the mod in place ({}) - rebuilding it", pk.error), "warn");
        }
        let emit = emit_ev(app); let usmap = cli.usmap.lock().unwrap().clone();      // (a guard inside the struct literal would stay locked while the install runs the CLI)
        let inst = install::install_mod(&install::Ctx { cli, src_dir: out.clone(), mod_name: mvp_mod.clone(), keep_backup: false, backup_dir: backup_dir(app, &s), verify: flag(&s, "verify"), usmap, emit: &emit, cancelled, waive_check: false })?;
        info.ok = inst.installed;
        if inst.installed { mvp_set(app, vec![("mod", V::s(&mvp_mod)), ("tables", V::s(&tab_key)), ("gameSig", V::s(&sig))]); }
        if inst.installed { log(app, &format!("MVP scene mod {mvp_mod} installed ({edits} hero(es), {:.1}s)", t0.elapsed().as_secs_f64()), "ok"); } else { log(app, "MVP: the MVP table mod could not be installed", "warn"); }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir); r.map(|_| info)
}

// ---------------------------------------------------------------------------------------------------- game extraction
fn prepare_hero(app: &App, ch: &str, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<(), String> {
    if sget(&app.load_settings(), "source") != "game" { return Ok(()); }
    let e = app.require_game()?; let cli = app.make_cli(F)?; let c = cache(app); let emit = emit_ev(app);
    app.serial(|| x::ensure_hero(&x::Ctx { cli: &cli, game_root: sget(&e, "gameRoot"), cache: &c, emit: &emit, cancelled, force: false, jobs: app.jobs() }, ch)).map(|_| ())
}

/// the skin whose sounds the swap uses can have animations of its own (its number, and the 5xx number the costumes' sounds are filed under): read them too, the engine retags their sound notifies
/// heroes whose costume skin has its own animation set (Lady Loki's 502 has a toggle for it in game): only for them the animation folder of the costume a chosen skin speaks with is read and retagged too - that is ~150 more files per build
pub fn has_animation_toggle(ch: &str) -> bool { ch == "1016" }
fn voice_costume_of(app: &App, ch: &str, skin: &str) -> Option<String> {
    if !has_animation_toggle(ch) { return None; }
    crate::tables::voice_costume(&app.user_dir().join("mvp-cache").join("t").to_string_lossy(), ch, skin).filter(|v| d3(v) && v != skin && v.as_str() != "001")
}
fn prepare_skin_anims(app: &App, ch: &str, skin: &str, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<(), String> {
    if sget(&app.load_settings(), "source") != "game" { return Ok(()); }
    let n: i32 = match skin.parse() { Ok(n) => n, Err(_) => return Ok(()) };
    let mut skins = vec![format!("{n:03}")]; if n > 0 && n < 100 { skins.push(format!("{:03}", n + 500)); }
    let e = app.require_game()?; let cli = app.make_cli(F)?; let c = cache(app); let emit = emit_ev(app);
    for sk in skins { app.serial(|| x::ensure_skin_anims(&x::Ctx { cli: &cli, game_root: sget(&e, "gameRoot"), cache: &c, emit: &emit, cancelled, force: false, jobs: app.jobs() }, ch, &sk))?; }
    Ok(())
}

fn scan(app: &App, force: bool, fresh: bool) -> Result<V, String> {
    app.acquire(F, "scan")?; app.clear_cancel(F);
    let r = scan_inner(app, force, fresh); if r.is_ok() { backfill_stamps(app); }
    let out = match r { Err(_) if app.was_cancelled(F) => { log(app, "Scan stopped", "dim"); Ok(V::obj_of(vec![("cancelled", V::Bool(true))])) } o => o };
    app.release(F); out
}
fn scan_file(app: &App) -> PathBuf { app.user_dir().join("swap-scan.json") }
fn light_file(app: &App) -> PathBuf { app.user_dir().join("swap-hero-light.json") }
static LIGHT: Mutex<Option<(String, Vec<(String, V)>)>> = Mutex::new(None);
/// the skin list of a hero (light) only depends on the game's Blueprints: keep every answer on disk next to the saved scan, so expanding the list after a restart is instant
fn hero_light(app: &App, a: &V) -> Result<V, String> {
    let ch = sget(a, "char"); let key = scan_key(app, sget(&app.load_settings(), "source") == "game");
    if !key.is_empty() {
        let mut g = LIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().map_or(true, |(k, _)| *k != key) { let j = app.read_json(&light_file(app)); let list = if j.get("key").and_then(|k| k.str()) == Some(key.as_str()) { j.get("heroes").map(|h| h.obj().to_vec()).unwrap_or_default() } else { vec![] }; *g = Some((key.clone(), list)); }
        if let Some((_, l)) = g.as_ref() { if let Some((_, v)) = l.iter().find(|(k, _)| *k == ch) { return Ok(v.clone()); } }
    }
    let r = request(app, "hero", &engine_args(app, a))?;
    if !key.is_empty() && r.get("error").is_none() && r.get("skins").is_some() {
        let mut g = LIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, l)) = g.as_mut() { if *k == key { l.retain(|(c, _)| *c != ch); l.push((ch, r.clone())); app.write_json(&light_file(app), &V::obj_of(vec![("key", V::s(&key)), ("heroes", V::Obj(l.clone()))])); } }
    }
    Ok(r)
}
/// what the scan answer depends on (game mode only): the game files, the hero-name list, this app
fn scan_key(app: &App, game: bool) -> String {
    if !game { return String::new(); }
    let Some(st) = cache(app).read_stamp() else { return String::new() }; if !st.get("base").map_or(false, |b| b.truthy()) { return String::new(); }
    let Ok(m) = fs::metadata(active_ids(app).0) else { return String::new() };
    let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    // the same text as scanKey() in features/swapper/ipc.js: the saved lists of one app are valid for the other
    format!("[1,{},{},{},{}]", V::s(st.get("sig").and_then(|x| x.str()).unwrap_or("")).dump(), V::s(st.get("at").and_then(|x| x.str()).unwrap_or("")).dump(), m.len(), mt)
}
fn scan_inner(app: &App, force: bool, fresh: bool) -> Result<V, String> {
    let s = app.load_settings(); let mut expected = 0usize;
    let u = update_ids(app, false);
    if flag(&u, "ok") { log(app, &format!("Hero names updated from GitHub ({} heroes, {} skins)", sget(&u, "heroes"), sget(&u, "skins")), "dim"); }
    else if let Some(e) = u.get("error").and_then(|x| x.str()) { log(app, &format!("Hero list not updated ({e}) - using the saved list"), "dim"); }
    let game = sget(&s, "source") == "game";
    if game {
        let e = app.require_game()?; let cli = app.make_cli(F)?; let c = cache(app); let emit = emit_ev(app); let cancelled = || app.was_cancelled(F);
        let r: Result<(), String> = app.serial(|| {
            let ctx = x::Ctx { cli: &cli, game_root: sget(&e, "gameRoot"), cache: &c, emit: &emit, cancelled: &cancelled, force, jobs: app.jobs() };
            if !force && x::is_fresh(&ctx.game_root, &c) { log(app, "Game files unchanged - using the saved extraction (no game scan needed)", "dim"); return Ok(()); }
            // quick smoke test + expected count: rivals-cli lists every Blueprint the game ships (only when the game changed)
            log(app, "Listing hero Blueprints in the game files (rivals-cli asset list)...", "");
            let t0 = std::time::Instant::now(); let l = cli.run(&["asset", "list", "game", "--filter", "_Child"], true);
            let Some(list) = l.docs.iter().find(|d| matches!(d, V::Arr(_))) else { return Err(format!("rivals-cli could not list the game files: {}\nCheck the .usmap and the game folder in Settings.", or_def(l.error.clone(), "no list"))) };
            expected = x::expected_skins(list.arr());
            log(app, &format!("The game ships {expected} hero skin(s) with Blueprints ({:.1}s)", t0.elapsed().as_secs_f64()), "dim");
            x::ensure_base(&ctx).map(|_| ())
        });
        r?;
    } else {
        let v = sget(&s, "vanilla"); if v.is_empty() || !Path::new(&v).exists() { return Err("Choose the vanilla folder in Settings, or switch the source to \"Game (rivals-cli)\".".into()); }
    }
    if app.was_cancelled(F) { log(app, "Scan stopped", "dim"); return Ok(V::obj_of(vec![("cancelled", V::Bool(true))])); }
    // the skin list only changes when the game files, the hero-name list or this app change: keep the answer and hand it back at once
    let key = scan_key(app, game); let t1 = std::time::Instant::now();
    let saved = if !force && !fresh && !key.is_empty() { let j = app.read_json(&scan_file(app)); if j.get("key").and_then(|k| k.str()) == Some(key.as_str()) { j.get("result").cloned() } else { None } } else { None };
    let r = if let Some(r) = saved { log(app, &format!("Skin list loaded from the saved scan ({:.1}s) - the Scan button reads it again", t1.elapsed().as_secs_f64()), "dim");
        let args = V::obj_of(vec![("vanilla", V::s(&vanilla_dir(app))), ("ids", V::s(&active_ids(app).0))]);   // the engine reads the folder in the background, so picking a skin does not wait for it
        if let Some(a2) = app.me.lock().unwrap().upgrade() { std::thread::spawn(move || { let _ = request(&a2, "scan", &args); }); } r }
    else { let r = request(app, "scan", &V::obj_of(vec![("vanilla", V::s(&vanilla_dir(app))), ("ids", V::s(&active_ids(app).0))]))?;
        log(app, &format!("Skin list read in {:.1}s", t1.elapsed().as_secs_f64()), "dim");
        if !key.is_empty() && r.get("error").is_none() && r.get("heroes").map_or(false, |h| !h.arr().is_empty()) { app.write_json(&scan_file(app), &V::obj_of(vec![("key", V::s(&key)), ("result", r.clone())])); }
        r };
    let child = r.get("childBps").and_then(|x| x.int()).unwrap_or(0);
    if game && expected > 0 && (child as usize) < expected { log(app, &format!("{} of the game's {expected} hero skin(s) were not extracted - they are shown as incomplete or missing", expected - child as usize), "warn"); }
    Ok(with(&r, vec![("source", V::s(&sget(&s, "source"))), ("expected", V::Int(expected as i64))]))
}

// ---------------------------------------------------------------------------------------------------- build
fn clean_name(n: &str) -> String {
    let mut o = String::new(); let mut run = false;
    for c in n.trim().chars() { if "\\/:*?\"<>|".contains(c) { if !run { o.push('_'); run = true; } } else { o.push(c); run = false; } }
    o
}
fn build_start(app: &App, a: &V) -> Result<V, String> {
    app.acquire(F, "build")?; app.clear_cancel(F);
    let mut work = PathBuf::new();
    let r = build_inner(app, a, &mut work);
    app.release(F); if !work.as_os_str().is_empty() { let _ = fs::remove_dir_all(&work); }
    r
}
fn build_inner(app: &App, a: &V, work: &mut PathBuf) -> Result<V, String> {
    let s = app.load_settings(); let e = app.env(); let cancelled = || app.was_cancelled(F);
    let name = clean_name(&sget(a, "name")); if name.is_empty() { return Err("Give the mod a name.".into()); }
    let (want_install, outdir) = (flag(&s, "install"), sget(&s, "outDir")); let want_loose = flag(&s, "keepLoose") || !want_install;
    if want_install && !install::has_suffix(&name) { return Err("The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.".into()); }
    if want_install && !flag(&e, "exeFound") { return Err("Installing needs rivals-cli.exe. Set the Rivals Toolkit folder in Settings, or switch off \"Install into the game\".".into()); }
    if want_install && !flag(&e, "gameFound") { return Err("Marvel Rivals folder not found. Set it in Settings.".into()); }
    if want_loose && outdir.is_empty() { return Err("Choose an output folder first (Settings > Output).".into()); }
    let (ch, new_skin, target) = (sget(a, "char"), sget(a, "newSkin"), or_def(sget(a, "target"), "001"));
    let t0 = std::time::Instant::now();
    prepare_hero(app, &ch, &cancelled)?;

    *work = app.user_dir().join("work").join(now_ms().to_string()); fs::create_dir_all(&*work).map_err(|e| e.to_string())?;
    log(app, &format!("Building in a temporary folder, then {}... (Rivals Mods Suite {})", if want_install { "installing with rivals-cli" } else { "saving the loose folder" }, app.paths.version), "dim");
    let parts = a.get("parts").cloned().unwrap_or(V::Null); let off = |k: &str| matches!(parts.get(k), Some(V::Bool(false)));
    if flag(&parts, "test") { log(app, "TEST BUILD: Blueprints only - no sounds, skin-table changes, MVP, intro or portrait. Turn \"Test build\" off and build again for a normal swap.", "warn"); }
    let game = sget(&s, "source") == "game"; let sfx = or_def(sget(a, "sfx"), "same");
    // the skin whose spoken lines (hero voice, breathing) the swap takes
    let want_voice = if game && sfx != "default" && !off("anim") { if sfx == "same" { new_skin.clone() } else { sfx.clone() } } else { String::new() };
    let mut voice_skin = String::new();     // the costume the chosen skin's voice belongs to (Seaside Siren 504 speaks with Lady Loki's 502): her breathing notifies carry that costume's tag
    if game && sfx != "default" && !off("anim") {
        let sk = if sfx == "same" { new_skin.clone() } else { sfx.clone() };
        if d3(&sk) {
            if let Some(v) = voice_costume_of(app, &ch, &sk) { voice_skin = v; }
            let mut want = vec![sk.clone()];
            if !voice_skin.is_empty() { let n: i32 = voice_skin.parse().unwrap_or(0); want.push(voice_skin.clone()); if (502..=599).contains(&n) { want.push(format!("{:03}", n - 500)); } }
            for w in want { if let Err(e) = prepare_skin_anims(app, &ch, &w, &cancelled) { if e.contains("Cancelled") { return Err(e); } log(app, &format!("Skin {ch}{w}'s own animations: could not be read from the game ({e})"), "warn"); } }
        }
    }
    let want_look = game && !off("child") && !flag(&parts, "test");   // the skin's hair/cloth collision shapes + accessory sockets (game skin table) follow its model
    let (want_mvp, want_bg, want_pt) = (flag(&parts, "mvp"), flag(&parts, "bg"), flag(&parts, "pt") && target == "001");
    let mut mvp_chain: Option<Vec<String>> = None;   // the MVP scene / Costumes background swap is written later, into the one shared table mod (sync_mvp_table)
    if (want_mvp || want_bg || want_pt || want_look || d3(&want_voice)) && game {
        let mut chain = vec![new_skin.clone()];
        if let Ok(c) = request(app, "mvpchain", &V::obj_of(vec![("vanilla", V::s(&vanilla_dir(app))), ("char", V::s(&ch)), ("skin", V::s(&new_skin))])) {   // no parent info: only the skin itself
            let v: Vec<String> = c.get("chain").map(|x| x.arr().iter().filter_map(|y| y.str().map(String::from)).collect()).unwrap_or_default(); if !v.is_empty() { chain = v; } }
        mvp_chain = Some(chain);
    }
    let cli = if want_install { Some(app.make_cli(F)?) } else { None };
    // "keep both skins' sounds" (test option): the sound choices of this hero's other swaps that are still installed - the animation files they share with this one carry every skin's tagged sounds
    let both = flag(&parts, "both");
    let mut also: Vec<u::SwapSfx> = vec![];
    if both && !want_install { log(app, "Keep both skins' sounds: needs \"Install into the game\" (it reads the installed mods) - not used for this build.", "warn"); }
    if both && want_install {
        let live: HashSet<String> = nia::list_mods(cli.as_ref().unwrap()).unwrap_or_default().iter().map(|m| { let n = sget(m, "name").to_ascii_lowercase(); n.strip_suffix(".pak").map(String::from).unwrap_or(n) }).collect();
        also = u::read_swap_sfx(&app.user_dir().join("swap-sfx.json")).into_iter().filter(|e| e.ch == ch && e.target != target && e.sfx != u::NO_SFX && !e.name.is_empty() && e.name != name && live.contains(&e.name.to_ascii_lowercase())).collect();
        for e in &also { log(app, &format!("Keep both skins' sounds: your swap {} ({} <- skin {}) keeps its sounds in this build too{}", e.name, if e.target == "001" { "default".to_string() } else { format!("skin {}", e.target) }, e.sfx, if e.both { "" } else { " - it was built without this option, so rebuild it too (with the option on) or the mod that loads last decides which skin keeps its sounds" }), if e.both { "dim" } else { "warn" }); }
        if also.is_empty() { log(app, "Keep both skins' sounds: no other swap of this hero is installed and recorded - nothing to keep yet (build the other swap with this option on as well).", "dim"); }
    }
    let also_v = V::Arr(also.iter().map(|e| V::obj_of(vec![("sfx", V::s(&e.sfx)), ("target", V::s(&e.target)), ("voice", V::s(&voice_costume_of(app, &ch, &e.sfx).unwrap_or_default()))])).collect());
    let t_prep = t0.elapsed().as_secs_f64(); let t_eng = std::time::Instant::now();
    let r = request(app, "build", &with(&engine_args(app, a), vec![("outDir", V::s(&work.to_string_lossy())), ("name", V::s(&name)), ("voiceSkin", V::s(&voice_skin)), ("also", also_v)]))?;
    let (s_eng, mut s_steps, mut s_tables) = (t_eng.elapsed().as_secs_f64(), String::new(), 0.0f64);
    let r_ok = flag(&r, "ok"); let r_out = sget(&r, "out");
    let mut res_ok = r_ok; let mut res_name = name.clone(); let mut installed = false; let mut verified = V::Null; let mut was_cancelled = false;
    if !r_ok { log(app, "The engine reported problems (see above) - nothing was installed.", "err"); }
    if r_ok {                                  // the weapon in a match comes from per-skin cue Blueprints, which the engine does not touch
        let blueprints = game && !off("child") && !flag(&parts, "test");
        if !blueprints { log(app, &format!("Weapon cues: not copied ({})", if !game { "the Blueprint source is a folder, not the game" } else { "the Blueprints option is off or this is a test build" }), "dim"); }
        else {
            let mut lg = |l: &str, lv: &str| log(app, l, lv); crate::cuecopy::swap_weapon_cues(Path::new(&vanilla_dir(app)), Path::new(&r_out), &ch, &new_skin, &target, &mut lg);
            // once per game version: a per-hero list of the weapon files (MRSwapperData/weapon-sweep.txt), for checking
            match app.make_cli(F) { Ok(c) => { if let Err(e) = crate::weaponsweep::ensure(&c, &cache(app), &app.paths.version, &mut lg) { log(app, &format!("Weapon sweep: not written ({e})"), "dim"); } } Err(e) => log(app, &format!("Weapon sweep: not written ({e})"), "dim") }
        }
    }
    if r_ok {                                  // No Shake has priority: drop any package it also changes from the swap
        let keys: HashSet<String> = u::read_manifest(&app.user_dir().join("noshake-manifest.json")).into_iter().collect();
        let (removed, _) = u::prune_overlap(Path::new(&r_out), &keys);
        if !removed.is_empty() { log(app, &format!("No Shake takes priority: {} package(s) also used by the No Shake mod were left out of this swap ({}{})", removed.len(), removed.iter().take(3).map(|k| k.rsplit('/').next().unwrap_or("").to_string()).collect::<Vec<_>>().join(", "), if removed.len() > 3 { "..." } else { "" }), "warn"); }
    }
    if r_ok && want_install {
        let cli = cli.as_ref().unwrap(); let emit = emit_ev(app); let usmap = cli.usmap.lock().unwrap().clone();
        let inst = install::install_mod(&install::Ctx { cli, src_dir: PathBuf::from(&r_out), mod_name: name.clone(), keep_backup: flag(&s, "keepBackup"), backup_dir: backup_dir(app, &s), verify: flag(&s, "verify"), usmap, emit: &emit, cancelled: &cancelled, waive_check: false })?;
        s_steps = inst.steps.clone();
        installed = inst.installed; res_name = inst.name.clone(); res_ok = inst.ok; verified = inst.to_v().get("verified").cloned().unwrap_or(V::Null); was_cancelled = inst.cancelled;
        if inst.installed && inst.ok { remember_mod(app, &inst.name, true); stamp_swap(app, &inst.name, &ch); }
    }
    if r_ok && want_install && installed && res_ok {   // this hero's MVP scene choice goes into the one shared MVP table mod
        let had = mvp_records(app).iter().any(|x| sget(x, "char") == ch && or_def(sget(x, "target"), "001") == target);
        set_mvp_record(app, match &mvp_chain {
            Some(chain) => MvpRec::Set(V::obj_of(vec![("char", V::s(&ch)), ("skin", V::s(&new_skin)), ("target", V::s(&target)), ("chain", V::strs(chain)), ("name", V::s(&res_name)), ("mvp", V::Bool(want_mvp)), ("bg", V::Bool(want_bg)), ("pt", V::Bool(want_pt)), ("look", V::Bool(want_look)), ("lookState", V::Bool(!off("lookState"))), ("lookRes", V::Bool(!off("lookRes"))), ("lookFiles", V::Bool(!off("lookFiles"))),
                ("voice", V::s(if d3(&want_voice) && want_voice != target { &want_voice } else { "" })), ("have", V::Arr(vec![]))])),
            None => MvpRec::Clear { ch: ch.clone(), target: target.clone(), name: res_name.clone() },
        });
        if mvp_chain.is_some() || had { let t_t = std::time::Instant::now(); if let Err(e) = sync_mvp_table(app, cli.as_ref().unwrap(), &cancelled, false, Some(&ch)) { log(app, &format!("MVP: could not update the MVP table mod ({e})"), "warn"); } s_tables = t_t.elapsed().as_secs_f64(); }
    }
    if r_ok && want_install { log(app, &format!("Where the time went: reading the game's files {t_prep:.1}s, building the swap {s_eng:.1}s{}{}, total {:.1}s", if s_steps.is_empty() { String::new() } else { format!(", then {s_steps}") }, if s_tables > 0.0 { format!(", shared tables mod {s_tables:.1}s") } else { String::new() }, t0.elapsed().as_secs_f64()), "dim"); }
    if r_ok && (installed || !want_install) {   // remember the sound choice: No Shake's montages must carry it too
        let mut eff = if sfx == "same" { new_skin.clone() } else { sfx.clone() };
        { let at = sget(&r, "animTag"); if at.len() == 3 && at.bytes().all(|c| c.is_ascii_digit()) { eff = at; } }      // the tag the sounds carry inside the animations (002 -> 502 for a skin with its own SoundTable)
        let anim_on = !off("anim") && sfx != "default" && d3(&eff);
        let f = app.user_dir().join("swap-sfx.json");
        // every installed swap keeps its own record (a swap built with the default sounds is recorded as "no sound change"): the newest decides what No Shake's montages carry, and deleting it brings the one before it back
        if want_install { let rec = u::SwapSfx { ch: ch.clone(), sfx: if anim_on { eff } else { u::NO_SFX.to_string() }, target: target.clone(), name: res_name.clone(), detected: false, both }; u::record_swap_sfx(&f, u::Rec::SetKeep(&rec)); }
    }
    // a loose folder is kept when asked for, when not installing, and for inspection when something went wrong
    let mut loose = String::new();
    if !outdir.is_empty() && (want_loose || !res_ok) {
        fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
        let base = Path::new(&r_out).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let dest = unique_dir(Path::new(&outdir), &base); copy_tree(Path::new(&r_out), &dest).map_err(|e| e.to_string())?; loose = dest.to_string_lossy().to_string();
        log(app, &format!("Loose mod folder saved: {loose}"), "dim");
        if !want_install && r_ok { log(app, &format!("Next: repack the folder \"{base}\" into your pak as usual."), "dim"); }
    }
    let mut res = vec![("ok", V::Bool(res_ok)), ("name", V::s(&res_name)), ("engineOk", V::Bool(r_ok)), ("installed", V::Bool(installed)), ("loose", V::s(&loose)), ("modsDir", e.get("modsDir").cloned().unwrap_or(V::Null))];
    if want_install && r_ok { res.push(("verified", verified)); res.push(("cancelled", V::Bool(was_cancelled))); }
    let res = V::obj_of(res);
    app.task_emit(F, V::obj_of(vec![("type", V::s("done")), ("result", res.clone())]));
    Ok(res)
}

// ---------------------------------------------------------------------------------------------------- what a mod was built from (Find broken)
// `mods check` only proves a mod reads back and its imports resolve - it cannot see that the game was updated after the mod was built (a new skin, a changed Blueprint) and the mod now
// replaces files with an older layout, which is what crashes the game. So every build records the game files it was built from; Find broken compares them with the game now.
fn stamps_file(app: &App) -> PathBuf { app.user_dir().join("swap-stamps.json") }
fn game_sig(app: &App) -> String { app.require_game().ok().map(|e| x::signature(&x::list_containers(&sget(&e, "gameRoot"), true))).unwrap_or_default() }
/// the hero's files in the saved game extraction: every path and size, and the whole header (names, imports, exports) of every .uasset - a new skin adds files, an update changes headers
fn hero_digest(app: &App, ch: &str) -> String {
    let c = cache(app); let mut files: Vec<PathBuf> = vec![];
    for root in [vec!["Marvel", "Content", "Marvel", "Characters"], crate::swap::GAS_ROOT_PARTS.to_vec()] {
        let mut d = c.dir.clone(); for x in root { d = d.join(x); } x::walk_files(&d.join(ch), &mut files);
    }
    if files.is_empty() { return String::new(); }
    files.sort(); let mut h = String::new();
    for f in files { let rel = f.strip_prefix(&c.dir).unwrap_or(&f).to_string_lossy().replace('\\', "/"); let size = fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
        let part = if rel.ends_with(".uasset") { crate::sha1::sha1_hex(&fs::read(&f).unwrap_or_default()) } else { String::new() }; h.push_str(&format!("{rel}|{size}|{part}\n")); }
    crate::sha1::sha1_hex(h.as_bytes())
}
/// the saved extraction is the game as the app last read it: only then does its digest say anything about the game now.
/// (the extraction signs the game's containers without the patch-only ones, `game_sig` with all of them - the two are not comparable, so the extraction answers for itself)
fn cache_is_current(app: &App) -> bool { app.require_game().ok().map_or(false, |e| x::is_fresh(&sget(&e, "gameRoot"), &cache(app))) }
fn stamp_swap(app: &App, name: &str, ch: &str) {
    let mut j = app.read_json(&stamps_file(app)); if !matches!(j, V::Obj(_)) { j = V::Obj(vec![]); }
    let mut mods = j.get("mods").cloned().unwrap_or(V::Obj(vec![]));
    let digest = if cache_is_current(app) { hero_digest(app, ch) } else { String::new() };
    set_key(&mut mods, &name.to_lowercase(), V::obj_of(vec![("sig", V::s(&game_sig(app))), ("digest", V::s(&digest)), ("hero", V::s(ch)), ("at", V::Int(now_ms()))]));
    set_key(&mut j, "mods", mods); app.write_json(&stamps_file(app), &j);
}
fn unstamp_swap(app: &App, name: &str) {
    let mut j = app.read_json(&stamps_file(app)); let Some(V::Obj(m)) = j.get("mods").cloned() else { return };
    let kept: Vec<(String, V)> = m.into_iter().filter(|(k, _)| *k != name.to_lowercase()).collect(); set_key(&mut j, "mods", V::Obj(kept)); app.write_json(&stamps_file(app), &j);
}
/// a mod recorded without its hero's files (built while the saved extraction was older) but made from the game as it is now: the files are the same now as then, so record them
fn backfill_stamps(app: &App) {
    if !cache_is_current(app) { return; } let now_sig = game_sig(app); if now_sig.is_empty() { return; }
    let mut j = app.read_json(&stamps_file(app)); let Some(V::Obj(m)) = j.get("mods").cloned() else { return };
    let mut changed = false; let mut out = m.clone();
    for (name, rec) in m.iter() {
        if sget(rec, "sig") != now_sig || !sget(rec, "digest").is_empty() || sget(rec, "hero").is_empty() { continue; }
        let d = hero_digest(app, &sget(rec, "hero")); if d.is_empty() { continue; }
        let mut r2 = rec.clone(); set_key(&mut r2, "digest", V::s(&d)); if let Some(e) = out.iter_mut().find(|e| e.0 == *name) { e.1 = r2; changed = true; }
    }
    if changed { set_key(&mut j, "mods", V::Obj(out)); app.write_json(&stamps_file(app), &j); }
}
fn set_key(v: &mut V, k: &str, val: V) { if let V::Obj(m) = v { if let Some(e) = m.iter_mut().find(|e| e.0 == k) { e.1 = val; } else { m.push((k.to_string(), val)); } } }
/// the newest modification time among the mod's files, and among the game's own containers (a patch adds or replaces them)
fn mtime_ms(p: &Path) -> i64 { fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64) }
fn game_newest_ms(app: &App) -> i64 { app.require_game().ok().map_or(0, |e| x::list_containers(&sget(&e, "gameRoot"), true).iter().map(|c| mtime_ms(Path::new(&c.utoc))).max().unwrap_or(0)) }
/// Why a mod made earlier no longer fits the game, None when it does (or when nothing can be told).
/// `stamp`: (game signature, hero digest) it was built with; `now_sig`/`now_digest`: the game now (digest only when the saved extraction is current); mod_ms / game_ms: file times, used when there is no stamp
fn stale_reason(stamp: Option<(&str, &str)>, now_sig: &str, now_digest: Option<&str>, mod_ms: i64, game_ms: i64, what: &str) -> Option<String> {
    if now_sig.is_empty() { return None; }
    match stamp {
        Some((sig, digest)) => {
            if !digest.is_empty() { if let Some(d) = now_digest { return if d != digest { Some(format!("the game's files of this hero changed after it was built (game update) - {what}")) } else { None }; } }
            if sig != now_sig { Some(format!("the game was updated after it was built - {what}")) } else { None }
        }
        None => if mod_ms > 0 && game_ms > mod_ms { Some(format!("built before the game's last update (this mod has no record of the files it was built from) - {what}")) } else { None },
    }
}
fn mod_newest_ms(app: &App, name: &str) -> i64 { mod_files(app).get(&name.to_ascii_lowercase()).map_or(0, |l| l.iter().map(|f| mtime_ms(&f.0)).max().unwrap_or(0)) }
fn swap_stale(app: &App, name: &str, hero: &str, now_sig: &str, current: bool, game_ms: i64) -> Option<String> {
    let st = app.read_json(&stamps_file(app)).get("mods").and_then(|m| m.get(&name.to_lowercase()).cloned());
    let hero = if hero.is_empty() { st.as_ref().map(|s| sget(s, "hero")).unwrap_or_default() } else { hero.to_string() };   // a renamed mod still knows its hero from the record
    let now_digest = if current && !hero.is_empty() { Some(hero_digest(app, &hero)) } else { None }; let now_digest = now_digest.filter(|d| !d.is_empty());
    stale_reason(st.as_ref().map(|s| (sget(s, "sig"), sget(s, "digest"))).as_ref().map(|(a, b)| (a.as_str(), b.as_str())), now_sig, now_digest.as_deref(), mod_newest_ms(app, name), game_ms, "rebuild it")
}
/// the shared table mod (skin / MVP / portrait tables) is a copy of the game's tables: an update that adds a skin leaves it without that skin's rows
fn table_stale(app: &App, mod_name: &str, now_sig: &str, game_ms: i64) -> Option<String> {
    let rec = sget(&mvp_json(app), "gameSig");
    stale_reason(if rec.is_empty() { None } else { Some((rec.as_str(), "")) }, now_sig, None, mod_newest_ms(app, mod_name), game_ms, "it is built again from the saved records")
}

// ---------------------------------------------------------------------------------------------------- installed Skin Swap mods
fn alnum(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase() }
fn size_of(have: &HashMap<String, Vec<(PathBuf, u64)>>, name: &str) -> i64 { have.get(&name.to_ascii_lowercase()).map_or(0, |l| l.iter().map(|f| f.1 as i64).sum()) }
/// the installed mods that look like Skin Swap mods (by name, or recorded by the app): [{name, enabled, hero, heroName, skin, target, remembered, size}]
fn installed_swaps(app: &App, cli: &Cli) -> Result<V, String> {
    let names = nia::heroes(app); let by_name: HashMap<String, String> = names.iter().map(|(id, n)| (alnum(n), id.clone())).collect(); let mine = swap_mods(app);
    let all = nia::list_mods(cli)?; let files = mod_files(app); let mut out = vec![];
    let mvp_name = { let n = sget(&mvp_json(app), "mod"); (if n.is_empty() { mvp_mod_name(app) } else { n }).to_lowercase() };
    for m in all {
        let name = sget(&m, "name"); if name.to_lowercase() == mvp_name { continue; }               // the shared MVP scene mod has its own card
        let x = u::swap_name(&name); let hero = x.as_ref().map(|t| u::hero_of(&by_name, &t.0)).unwrap_or_default();
        if !hero.is_empty() || mine.contains(&name) {
            out.push(V::obj_of(vec![("name", V::s(&name)), ("enabled", m.get("enabled").cloned().unwrap_or(V::Bool(true))), ("hero", V::s(&hero)), ("heroName", V::s(names.get(&hero).map(|s| s.as_str()).unwrap_or(""))),
                ("skin", V::s(x.as_ref().map(|t| t.1.as_str()).unwrap_or(""))), ("target", V::s(x.as_ref().map(|t| t.2.as_str()).unwrap_or(""))), ("remembered", V::Bool(mine.contains(&name))), ("size", V::Int(size_of(&files, &name)))]));
        }
    }
    Ok(V::Arr(out))
}
/// the shared MVP scene / hero intro mod, if it is installed
fn mvp_info(app: &App, cli: &Cli) -> Result<V, String> {
    let name = { let n = sget(&mvp_json(app), "mod"); if n.is_empty() { mvp_mod_name(app) } else { n } };
    let Some(m) = nia::list_mods(cli)?.into_iter().find(|m| sget(m, "name").to_lowercase() == name.to_lowercase()) else { return Ok(V::Null) };
    let heroes: HashSet<String> = mvp_records(app).iter().map(|r| sget(r, "char")).collect();
    Ok(V::obj_of(vec![("name", V::s(&sget(&m, "name"))), ("enabled", V::Bool(!matches!(m.get("enabled"), Some(V::Bool(false))))), ("heroes", V::Int(heroes.len() as i64)), ("size", V::Int(size_of(&mod_files(app), &sget(&m, "name"))))]))
}
/// switch a mod on / off the way the mod managers do: its files get / lose a .disabled ending
fn mods_enable(app: &App, name: &str, on: bool) -> V {
    let files = mod_files(app); let Some(list) = files.get(&name.to_ascii_lowercase()).filter(|l| !l.is_empty()) else { return V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s("files not found in ~mods"))]) };
    for (f, _) in list {
        let p = f.to_string_lossy().to_string(); let dis = p.to_ascii_lowercase().ends_with(".disabled");
        let r = if on && dis { fs::rename(f, &p[..p.len() - 9]) } else if !on && !dis { fs::rename(f, format!("{p}.disabled")) } else { Ok(()) };
        if let Err(e) = r { return V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s(&e.to_string()))]); }
    }
    V::obj_of(vec![("ok", V::Bool(true))])
}
/// which of these mods do not pass `mods check`
fn progress(app: &App, done: usize, total: usize, label: &str) { app.task_emit(F, App::event_v(&Event::Progress { done, total, label: label.to_string() })); }
/// the first failing step of `mods check` for one mod, None when it passes
fn check_fail(cli: &Cli, name: &str) -> Option<String> {
    let r = cli.run(&["mods", "check", name, "--skip-audit"], false); let steps = edit::parse_check(&r.out);
    if r.code != 0 || steps.iter().any(|x| x.status == "fail") { Some(steps.iter().find(|x| x.status == "fail").map(|x| x.name.clone()).unwrap_or_else(|| "check failed".into())) } else { None }
}
/// which of these mods do not pass `mods check` (several at once, like the extraction; progress goes to the log)
fn mods_broken(app: &App, cli: &Cli, list: &[String]) -> V {
    let names: Vec<&String> = list.iter().take(200).collect(); let n = names.len(); let jobs = app.jobs();
    let why: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(vec![None; n]); let done = std::sync::atomic::AtomicUsize::new(0);
    let hero_of: HashMap<String, String> = installed_swaps(app, cli).map(|a| a.arr().iter().map(|m| (sget(m, "name"), sget(m, "hero"))).collect()).unwrap_or_default();
    backfill_stamps(app); let now_sig = game_sig(app); let current = cache_is_current(app); let game_ms = game_newest_ms(app);
    log(app, &format!("Checking {n} swap mod(s) with rivals-cli (mods check{}) and against the game's current files...", if jobs > 1 && n > 1 { format!(", {} at a time", jobs.min(n)) } else { String::new() }), "dim");
    if !now_sig.is_empty() && !current { log(app, "The saved game extraction is older than the game - mods are compared by the game's file sizes only. Open the Skin Swap page again (it scans the game) for the exact check.", "warn"); }
    x::pool(jobs, n, &|i| {
        let w = check_fail(cli, names[i]).or_else(|| swap_stale(app, names[i], hero_of.get(names[i].as_str()).map(|s| s.as_str()).unwrap_or(""), &now_sig, current, game_ms));
        let k = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1; progress(app, k, n, "Checking");
        log(app, &match &w { Some(why) => format!("{k}/{n}: {} - BROKEN ({why})", names[i]), None => format!("{k}/{n}: {} - ok", names[i]) }, if w.is_some() { "warn" } else { "dim" }); why.lock().unwrap()[i] = w;
    }, &|| false);
    let why = why.into_inner().unwrap(); let mut bad: Vec<V> = names.iter().zip(why).filter_map(|(name, w)| w.map(|w| V::obj_of(vec![("name", V::s(name)), ("why", V::s(&w))]))).collect();
    let mut total = n;
    let tm = { let t = sget(&mvp_json(app), "mod"); if t.is_empty() { mvp_mod_name(app) } else { t } };
    if mod_files(app).contains_key(&tm.to_ascii_lowercase()) {                                // the shared table mod has its own card, but it breaks the game the same way
        total += 1;
        match check_fail(cli, &tm).or_else(|| table_stale(app, &tm, &now_sig, game_ms)) {
            Some(w) => { log(app, &format!("table mod {tm} - BROKEN ({w})"), "warn"); bad.push(V::obj_of(vec![("name", V::s(&tm)), ("why", V::s(&w))])); }
            None => log(app, &format!("table mod {tm} - ok"), "dim"),
        }
    }
    progress(app, 0, 0, "");
    if bad.is_empty() { log(app, &format!("Check done: all {total} swap mod(s) are fine."), "ok"); } else { log(app, &format!("Check done: {} of {total} broken. Press \"Fix {} broken\" to build them again.", bad.len(), bad.len()), "warn"); }
    V::obj_of(vec![("bad", V::Arr(bad))])
}
/// each broken swap is built again from its name (hero, skin, base skin) with the current settings, then checked
fn mods_fix(app: &App, cli: &Cli, list: &[String]) -> Result<V, String> {
    let names: Vec<&String> = list.iter().take(200).collect(); let n = names.len(); let gm = sget(&app.load_settings(), "source") == "game";
    let all = installed_swaps(app, cli)?; let by: HashMap<String, V> = all.arr().iter().map(|m| (sget(m, "name"), m.clone())).collect();
    let (mut fixed, mut still) = (vec![], vec![]); let bad = |name: &str, why: &str| V::obj_of(vec![("name", V::s(name)), ("why", V::s(why))]);
    log(app, &format!("Fixing {n} broken swap mod(s): each is built again from its name with your current Skin Swap settings and checked."), "dim");
    let tm = { let t = sget(&mvp_json(app), "mod"); if t.is_empty() { mvp_mod_name(app) } else { t } };
    for (i, name) in names.iter().enumerate() {
        if name.eq_ignore_ascii_case(&tm) { continue; }                                          // the shared table mod is rebuilt after the swaps
        progress(app, i, n, &format!("Fixing {name}")); let k = i + 1;
        let m = by.get(name.as_str()).filter(|m| !sget(m, "hero").is_empty() && !sget(m, "skin").is_empty());
        let Some(m) = m else { still.push(bad(name, "its name does not show the hero and skin it was built from")); log(app, &format!("{k}/{n}: {name} - cannot be rebuilt (the name does not show the hero and skin)"), "warn"); continue; };
        let (hero, skin, target) = (sget(m, "hero"), sget(m, "skin"), { let t = sget(m, "target"); if t.is_empty() { "001".to_string() } else { t } });
        let hn = { let h = sget(m, "heroName"); if h.is_empty() { hero.clone() } else { h } };
        log(app, &format!("{k}/{n}: {name} - building {hn} skin {skin}{} again...", if target != "001" { format!(" on {target}") } else { String::new() }), "dim");
        let parts = V::obj_of(["child", "show", "like", "soundTable", "gas", "anim"].iter().map(|k| (*k, V::Bool(true))).chain([("mvp", V::Bool(gm)), ("bg", V::Bool(gm)), ("pt", V::Bool(gm))]).collect());
        let args = V::obj_of(vec![("char", V::s(&hero)), ("newSkin", V::s(&skin)), ("target", V::s(&target)), ("sfx", V::s("same")), ("name", V::s(name)), ("parts", parts)]);
        match build_start(app, &args) {
            Err(e) => { log(app, &format!("{k}/{n}: {name} - could not be fixed ({e})"), "err"); still.push(bad(name, &e)); }
            Ok(r) if !flag(&r, "ok") || !flag(&r, "installed") => { let why = if flag(&r, "cancelled") { "cancelled" } else { "the build did not finish (see the log above)" }; log(app, &format!("{k}/{n}: {name} - could not be fixed ({why})"), "err"); still.push(bad(name, why)); }
            Ok(_) => match check_fail(cli, name) {
                Some(why) => { log(app, &format!("{k}/{n}: {name} - rebuilt, but the check still fails ({why})"), "warn"); still.push(bad(name, &why)); }
                None => { log(app, &format!("{k}/{n}: {name} - fixed"), "ok"); fixed.push(V::s(name)); }
            },
        }
    }
    if let Some(i) = names.iter().position(|nm| nm.eq_ignore_ascii_case(&tm)) {                  // the shared table mod: built again from the saved records and the game's tables as they are now
        progress(app, i, n, &format!("Fixing {tm}")); log(app, &format!("{}/{n}: {tm} - building the table mod again from the game's current tables...", i + 1), "dim");
        match sync_mvp_table(app, cli, &|| false, true, None) {
            Ok(si) if si.ok => { log(app, &format!("{}/{n}: {tm} - fixed", i + 1), "ok"); fixed.push(V::s(&tm)); }
            Ok(_) => { log(app, &format!("{}/{n}: {tm} - could not be rebuilt (see the log above)", i + 1), "warn"); still.push(bad(&tm, "the table mod could not be rebuilt")); }
            Err(e) => { log(app, &format!("{}/{n}: {tm} - could not be rebuilt ({e})", i + 1), "err"); still.push(bad(&tm, &e)); }
        }
    }
    progress(app, 0, 0, "");
    log(app, &format!("Fix done: {} fixed{}.", fixed.len(), if still.is_empty() { String::new() } else { format!(", {} still broken", still.len()) }), if still.is_empty() { "ok" } else { "warn" });
    Ok(V::obj_of(vec![("fixed", V::Arr(fixed)), ("still", V::Arr(still))]))
}
fn forget_mod(app: &App, name: &str) { u::record_swap_sfx(&app.user_dir().join("swap-sfx.json"), u::Rec::RemoveName(name)); set_mvp_record(app, MvpRec::RemoveName(name.to_string())); remember_mod(app, name, false); unstamp_swap(app, name); }
/// after mods were removed: the MVP table mod follows the records that are left
fn after_removal(app: &App, cli: &Cli, n_rec: usize, what: &str) {
    let cancelled = || false;
    if mvp_records(app).len() != n_rec { if let Err(e) = sync_mvp_table(app, cli, &cancelled, false, None) { log(app, &format!("MVP: could not update the MVP table mod ({e})"), "warn"); } }
    else { log(app, &format!("No MVP scene, background or portrait in {what} - the MVP table was left alone"), "dim"); }
}
fn mods_delete(app: &App, list: &[String]) -> Result<V, String> {
    let cli = app.make_cli(F)?; let (mut done, mut failed) = (vec![], vec![]); let n_rec = mvp_records(app).len();
    for name in list {
        let r = install::uninstall_mod(&cli, name);
        if flag(&r, "ok") { forget_mod(app, name); done.push(name.clone()); } else { failed.push(V::obj_of(vec![("name", V::s(name)), ("why", V::s(&or_def(sget(&r, "error"), "not removed")))])); }
    }
    if !done.is_empty() { log(app, &format!("Removed {} Skin Swap mod(s) from ~mods", done.len()), "ok"); after_removal(app, &cli, n_rec, "these swaps"); app.run_after_build(F); }
    Ok(V::obj_of(vec![("done", V::strs(&done)), ("failed", V::Arr(failed))]))
}
fn mod_uninstall(app: &App, name: &str) -> Result<V, String> {
    let cli = app.make_cli(F)?; let n_rec = mvp_records(app).len(); let r = install::uninstall_mod(&cli, name);
    if flag(&r, "ok") { forget_mod(app, name); log(app, &format!("Removed {name} from ~mods"), "ok"); after_removal(app, &cli, n_rec, "this swap"); app.run_after_build(F); }
    Ok(r)
}
/// Settings: the MVP scene mod name changed - rename the installed mod now (removes the old name, installs the new one)
fn mvp_sync(app: &App) -> Result<V, String> {
    if mvp_records(app).is_empty() { return Ok(V::obj_of(vec![("ok", V::Bool(true)), ("none", V::Bool(true))])); }
    let cli = app.make_cli(F)?; let have = mod_files(app); let nw = mvp_mod_name(app); let old = sget(&mvp_json(app), "mod");
    if !old.is_empty() && old != nw && have.contains_key(&old.to_ascii_lowercase()) && !have.contains_key(&nw.to_ascii_lowercase()) {      // just rename the installed files (pak/utoc/ucas): nothing needs rebuilding
        let rn = cli.run(&["mods", "rename", &old, "--to", &nw], false);
        if rn.error.is_empty() { mvp_set(app, vec![("mod", V::s(&nw))]); remember_mod(app, &old, false); remember_mod(app, &nw, true); log(app, &format!("MVP scene mod renamed {old} -> {nw}"), "ok"); return Ok(V::obj_of(vec![("ok", V::Bool(true))])); }
        log(app, &format!("MVP: could not rename {old} ({}) - rebuilding it under the new name", rn.error), "warn");
    }
    sync_mvp_table(app, &cli, &|| false, false, None)?; Ok(V::obj_of(vec![("ok", V::Bool(true))]))
}

/// the refresh icon on the MVP mod card: every installed swap is looked at again; the ones with no MVP scene recorded get one, the game's tables are read again and the shared mod is rebuilt
fn mvp_recheck(app: &App) -> Result<V, String> {
    if sget(&app.load_settings(), "source") != "game" { return Err("MVP scenes are read from the game files - set the source to \"Game (rivals-cli)\" in Settings first.".into()); }
    app.acquire(F, "scan")?;
    let r = mvp_recheck_inner(app); app.release(F); r
}
fn mvp_recheck_inner(app: &App) -> Result<V, String> {
    let cli = app.make_cli(F)?;
    let skipped: HashSet<String> = mvp_json(app).get("skipped").map(|a| strs_of(a).into_iter().collect()).unwrap_or_default();
    let listed = installed_swaps(app, &cli)?;      // the skin list: hero + skin + base skin, read from each swap's name
    let mut swaps: Vec<V> = listed.arr().iter().filter(|m| !sget(m, "hero").is_empty() && !sget(m, "skin").is_empty()).cloned().collect();
    swaps.sort_by_key(|m| matches!(m.get("enabled"), Some(V::Bool(false))));
    let sfx_rec = app.read_json(&app.user_dir().join("swap-sfx.json")).get("entries").map(|a| a.arr().to_vec()).unwrap_or_default();
    let (mut added, mut clash, mut failed): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    log(app, &format!("MVP: checking {} installed swap(s) against the game's skin list...", swaps.len()), "dim");
    for m in &swaps {
        let (name, hero, skin, target) = (sget(m, "name"), sget(m, "hero"), sget(m, "skin"), or_def(sget(m, "target"), "001")); let recs = mvp_records(app);
        if recs.iter().any(|r| sget(r, "name") == name) || skipped.contains(&name) { continue; }                                   // already in the MVP mod, or built without an MVP scene on purpose
        if recs.iter().any(|r| sget(r, "char") == hero && or_def(sget(r, "target"), "001") == target) { clash.push(name); continue; }   // another swap already owns this base skin's scene (only one of them loads)
        let hn = or_def(sget(m, "heroName"), &hero);
        if let Err(e) = prepare_hero(app, &hero, &|| false) { log(app, &format!("MVP: {name} skipped - the game files of {hn} could not be read ({e})"), "warn"); failed.push(name); continue; }
        let mut chain = vec![skin.clone()];
        if let Ok(c) = request(app, "mvpchain", &V::obj_of(vec![("vanilla", V::s(&vanilla_dir(app))), ("char", V::s(&hero)), ("skin", V::s(&skin))])) { let v = c.get("chain").map(strs_of).unwrap_or_default(); if !v.is_empty() { chain = v; } }   // no parent info: only the skin itself
        let voice = sfx_rec.iter().find(|e| sget(e, "name") == name).map(|e| sget(e, "sfx")).filter(|x| d3(x) && *x != target && *x != u::NO_SFX).unwrap_or_default();
        set_mvp_record(app, MvpRec::Set(V::obj_of(vec![("char", V::s(&hero)), ("skin", V::s(&skin)), ("target", V::s(&target)), ("chain", V::strs(&chain)), ("name", V::s(&name)), ("mvp", V::Bool(true)), ("bg", V::Bool(true)), ("pt", V::Bool(false)), ("look", V::Bool(true)), ("voice", V::s(&voice)), ("have", V::Arr(vec![]))])));
        log(app, &format!("MVP: {hn} skin {skin} ({name}) had no MVP scene recorded - added"), "dim"); added.push(name);
    }
    if !clash.is_empty() { log(app, &format!("MVP: {} swap(s) share a base skin with another swap and were left out ({}{})", clash.len(), clash.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if clash.len() > 3 { "..." } else { "" }), "dim"); }
    let info = sync_mvp_table(app, &cli, &|| false, true, None)?; let total = mvp_records(app).len();
    if info.ok { log(app, &format!("MVP recheck done: {}{total} swap(s) in the MVP mod{}", if added.is_empty() { "nothing was missing, ".to_string() } else { format!("{} scene(s) added, ", added.len()) }, if info.warns.is_empty() { String::new() } else { format!(", {} without a scene in the game", info.warns.len()) }), "ok"); }
    else { log(app, "MVP recheck: the MVP scene mod was not changed (see above)", "warn"); }
    Ok(V::obj_of(vec![("ok", V::Bool(info.ok || total == 0)), ("checked", V::Int(swaps.len() as i64)), ("added", V::strs(&added)), ("clash", V::strs(&clash)), ("failed", V::strs(&failed)), ("total", V::Int(total as i64)), ("noScene", V::Int(info.warns.len() as i64))]))
}

// ---------------------------------------------------------------------------------------------------- channels
fn strs_of(v: &V) -> Vec<String> { v.arr().iter().filter_map(|x| x.str().map(String::from)).collect() }
pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "swap:ids:info" => { let (p, k, at) = active_ids(app); let mut o = vec![("path", V::s(&p)), ("kind", V::s(k))]; if let Some(t) = at { o.push(("at", V::Int(t))); }
            o.push(("meta", { let m = app.read_json(&ids_meta(app)); if matches!(m, V::Obj(_)) { m } else { V::Obj(vec![]) } })); o.push(("url", V::s(IDS_URL))); Ok(V::obj_of(o)) }
        "swap:ids:update" => { let r = update_ids(app, true); if flag(&r, "ok") { log(app, &format!("Hero names updated from GitHub ({} heroes, {} skins)", sget(&r, "heroes"), sget(&r, "skins")), "ok"); } Ok(r) }
        "swap:python:start" => { let d = app.engine_dir(); let exe = d.join(if cfg!(windows) { "rms-bridge.exe" } else { "rms-bridge" });
            let _ = with_engine(app, |_| Ok(())); Ok(V::obj_of(vec![("ok", V::Bool(true)), ("python", V::s(&exe.to_string_lossy())), ("version", V::s("built-in")), ("builtin", V::Bool(true))])) }
        "swap:scan" => scan(app, flag(&a0, "force"), flag(&a0, "fresh")),
        "swap:cache:clear" => { cache(app).clear(); let _ = fs::remove_file(scan_file(app)); let _ = fs::remove_file(light_file(app)); *LIGHT.lock().unwrap_or_else(|e| e.into_inner()) = None; Ok(V::Bool(true)) }
        "swap:mvp:sync" => mvp_sync(app),
        "swap:mvp:recheck" => mvp_recheck(app),
        "swap:hero" => (|| { if flag(&a0, "light") { return hero_light(app, &a0); } prepare_hero(app, &sget(&a0, "char"), &|| false)?; request(app, "hero", &engine_args(app, &a0)) })(),
        "swap:preflight" => request(app, "preflight", &engine_args(app, &a0)),
        "swap:build:start" => build_start(app, &a0),
        "swap:build:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        "swap:mods:list" => (|| { let cli = app.make_cli(F)?; Ok(V::obj_of(vec![("mods", installed_swaps(app, &cli)?), ("mvp", mvp_info(app, &cli)?)])) })(),
        "swap:mods:enable" => Ok(mods_enable(app, &sget(&a0, "name"), flag(&a0, "on"))),
        "swap:mods:broken" => app.make_cli(F).map(|cli| mods_broken(app, &cli, &strs_of(&a0))),
        "swap:mods:fix" => app.make_cli(F).and_then(|cli| mods_fix(app, &cli, &strs_of(&a0))),
        "swap:mods:delete" => mods_delete(app, &strs_of(&a0)),
        "swap:mod:uninstall" => mod_uninstall(app, a0.str().unwrap_or("")),
        _ => return None,
    })
}
/// nothing runs on start for this page
pub fn on_start(_app: &Arc<App>) {}

#[cfg(test)]
mod stale_tests {
    use super::stale_reason;
    #[test] fn a_mod_older_than_the_game_update_is_told_apart() {
        let r = |stamp: Option<(&str, &str)>, now: &str, dg: Option<&str>, m: i64, g: i64| stale_reason(stamp, now, dg, m, g, "rebuild it");
        assert!(r(Some(("a", "d1")), "b", Some("d1"), 5, 9).is_none(), "the game changed elsewhere, this hero's files are the same");
        assert!(r(Some(("a", "d1")), "b", Some("d2"), 5, 9).unwrap().contains("files of this hero changed"));
        assert!(r(Some(("a", "")), "b", None, 5, 9).unwrap().contains("game was updated after it was built"), "no digest: the game's signature decides");
        assert!(r(Some(("a", "")), "a", None, 5, 9).is_none());
        assert!(r(Some(("a", "d1")), "b", None, 5, 9).unwrap().contains("game was updated"), "the saved extraction is not current: the signature decides");
        assert!(r(Some(("a", "d1")), "a", None, 5, 9).is_none());
        assert!(r(None, "b", None, 5, 9).unwrap().contains("no record of the files it was built from"), "no stamp: file times");
        assert!(r(None, "b", None, 9, 5).is_none() && r(None, "b", None, 0, 5).is_none());
        assert!(r(Some(("a", "d1")), "", Some("d2"), 5, 9).is_none() && r(None, "", None, 5, 9).is_none(), "no game folder: nothing can be told");
    }
}
