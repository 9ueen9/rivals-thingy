//! In-game Swapper page (channels "ig:*"): builds ONE mod out of pps (the mod loader), FOVv2 and our own in-game logic, keeps a library of skin swaps the mod
//! mounts at login (one pick per hero), and talks to the running game through two small text files: `RMS_Cmd.txt` (the app writes, the game reads once a second
//! and answers a live change of resolution or swap) and `RMS_Alive.txt` (the game writes, the app shows "running in game"). Live skins: the app writes the hero -> skin
//! picks to `RMS_Skins.txt`, the game looks at the player's hero once a second and switches the skin of that hero's meshes (`RmsSkin`), and writes what it did to `RMS_SkinStatus.txt`.
//! The in-game functions are Blueprint script written with rivals-cli's `asset assemble-script` into pps's own `SIG_ModLoader` (resources/ingame/*.txt).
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

const F: &str = "ingame";
/// the one mod the page builds (pps + FOVv2 + the in-game logic)
pub const MOD: &str = "RivalsSwapper_9999999_P";
const ASSET: &str = "/Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader";
const FOV_HANDLER: &str = "/Game/FOV/BP_FovSettingsHandler";
const FOV_ROWS: &str = "/Game/FOV/Settings/FOV_SettingsRows";
const FOV_COLL: &str = "/Game/FOV/Settings/FOV_SettingsCollection";
const FOV_RANGE: &str = "OptionRange_18_7EF652294079F65CEA4DCD821B1190D8";
const FOV_KEY_FIELD: &str = "SettingKey_68_0DB8655446533DC0900087968354D48F";
const FOV_NAME_FIELD: &str = "EntryName_42_CA135DB54CD36633CACF8B973F4ADDBE";
const FOV_DESC_FIELD: &str = "EntryDesc_43_60298969423A3B4397C8B1AC04465C7A";
const FOV_SLIDE_FIELD: &str = "bApplyWhenSliding_96_2C6D381E4EB8FB3A4850BF8854FC7723";
const FOV_DIRECT_FIELD: &str = "DirectApply_102_3CA768C04D1B966EFC4DBFA60095E3E9";
/// (function, signature, text): in this order, since a later one calls an earlier one
const SCRIPTS: [(&str, &str, &str); 7] = [
    ("RmsLibDir", "() -> Dir: Str", include_str!("../resources/ingame/rms_libdir.txt")),
    ("RmsApply", "()", include_str!("../resources/ingame/rms_apply.txt")),
    ("RmsSetRes", "(W: Int, H: Int, Mode: Int)", include_str!("../resources/ingame/rms_setres.txt")),
    ("RmsCvar", "(Cmd: Str)", include_str!("../resources/ingame/rms_cvar.txt")),
    ("RmsSkin", "()", include_str!("../resources/ingame/rms_skin.txt")),
    ("RmsPoll", "()", include_str!("../resources/ingame/rms_poll.txt")),
    ("RmsStart", "()", include_str!("../resources/ingame/rms_start.txt")),
];
const MARKERS: [&str; 4] = ["RMS_Alive.txt", "RMS_Probe.txt", "RMS_Cmd.txt", "Sigeon_NativeKeys.txt"];

fn sget(s: &V, k: &str) -> String { s.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
fn log(app: &App, line: &str, level: &str) { app.task_emit(F, App::event_v(&Event::Log { line: line.to_string(), level: level.to_string() })); }
fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn strs_of(v: Option<&V>) -> Vec<String> { v.map(|a| a.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default() }

// ------------------------------------------------------------------ names
/// `Phoenix_1054102_9999999_P` / `Phoenix_1054102_on_1054001_9999999_P` -> (hero, skin, target): what the Skin Swap page names its mods
pub fn swap_name(name: &str) -> Option<(String, String, String)> {
    let n = base_name(name); let low = n.to_ascii_lowercase(); let cut = low.rfind("_p")?; let head = &n[..cut];
    let at = head.rfind('_')?; if at == 0 || head[at + 1..].is_empty() || !head[at + 1..].bytes().all(|c| c.is_ascii_digit()) { return None; }
    let parts: Vec<&str> = head[..at].split('_').collect(); let dig = |s: &str| s.len() >= 3 && s.bytes().all(|c| c.is_ascii_digit());
    match parts.as_slice() {
        [h, s] if dig(s) && !h.is_empty() => Some((h.to_string(), s.to_string(), String::new())),
        [h, s, on, t] if dig(s) && on.eq_ignore_ascii_case("on") && dig(t) && !h.is_empty() => Some((h.to_string(), s.to_string(), t.to_string())),
        _ => None,
    }
}
fn safe_hero(h: &str) -> String { let s: String = h.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect(); if s.is_empty() { "Hero".into() } else { s } }

/// the MountMods text with a call to RmsStart in front of the broadcast that tells the other mods the loading is done
pub fn patch_mountmods(text: &str) -> Result<String, String> {
    if text.contains("RmsStart") { return Ok(text.to_string()); }
    let mut out: Vec<String> = vec![]; let mut done = false;
    for l in text.replace("\r\n", "\n").split('\n') {
        if !done && l.trim_start().starts_with("CallMulticastDelegate") && l.contains("OnModsMounted") { out.push("LocalVirtualFunction RmsStart()".into()); done = true; }
        out.push(l.to_string());
    }
    if done { Ok(out.join("\n")) } else { Err("This pps does not look like the version the swapper was written for (MountMods has no OnModsMounted call). Update the swapper or send the pps files.".into()) }
}
/// the part of `mods check` that failed: each `fail ...` line with what follows it, and the summary line
pub fn failed_checks(out: &str) -> Vec<String> {
    let mut v = vec![]; let mut inside = false;
    for l in out.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if l.starts_with("fail ") { inside = true; v.push(format!("Check failed: {}", &l[5..])); }
        else if l.starts_with("ok ") || l.starts_with("warn ") { inside = false; }
        else if l.starts_with("error:") { continue; }
        else if inside { v.push(l.to_string()); }
        else if l.contains(" ok, ") && l.contains(" fail") { v.push(l.to_string()); }
    }
    if v.len() > 14 { v.truncate(14); v.push("...".into()); } v
}
/// what is written to RMS_Picks.txt: one `hero/mod.pak` per hero, joined by `|`
pub fn picks_text(rel: &[String]) -> String { rel.join("|") }
/// a command added to what RMS_Cmd.txt still holds (the game writes `#` once it has read the file)
pub fn merge_cmd(existing: &str, add: &str) -> String { let e = existing.trim(); if e.is_empty() || e.starts_with('#') { add.to_string() } else { format!("{e};{add}") } }

// ------------------------------------------------------------------ folders and files
fn local_saved() -> Option<PathBuf> { std::env::var_os("LOCALAPPDATA").filter(|l| !l.is_empty()).map(|l| PathBuf::from(l).join("Marvel").join("Saved")) }
/// where the library of swaps lives: the game's Saved folder, which the game does not read paks from by itself
fn lib_root(app: &App) -> PathBuf { let o = sget(&app.load_settings(), "igLib"); if !o.is_empty() { PathBuf::from(o) } else { local_saved().map(|s| s.join("RmsLib")).unwrap_or_default() } }
fn data_dir(app: &App) -> Option<PathBuf> { let d = sget(&app.load_settings(), "igData"); if d.is_empty() { None } else { let p = PathBuf::from(d); if p.is_dir() { Some(p) } else { None } } }
fn search_roots(app: &App) -> Vec<PathBuf> {
    let s = app.load_settings(); let own = strs_of(s.get("igSearch")); if !own.is_empty() { return own.into_iter().map(PathBuf::from).collect(); }
    let mut v: Vec<PathBuf> = vec![]; if let Some(l) = local_saved() { v.push(l); }
    let g = sget(&app.env(), "gameRoot"); if !g.is_empty() { let m = Path::new(&g).join("MarvelGame").join("Marvel"); v.push(m.join("Saved")); v.push(m.join("Binaries").join("Win64")); v.push(m); v.push(PathBuf::from(&g)); } v
}
/// the first folder (at most 3 levels down, never into Paks or Content) that holds one of the files the mod writes
fn find_marker(root: &Path, depth: usize, names: &[&str]) -> Option<PathBuf> {
    let rd = fs::read_dir(root).ok()?; let mut subs = vec![];
    for e in rd.flatten() { let p = e.path(); if p.is_dir() { let n = e.file_name().to_string_lossy().to_ascii_lowercase(); if n != "paks" && n != "content" && n != "movies" { subs.push(p); } } else if names.iter().any(|m| e.file_name().to_string_lossy().eq_ignore_ascii_case(m)) { return Some(root.to_path_buf()); } }
    if depth == 0 { return None; } subs.sort(); subs.into_iter().find_map(|s| find_marker(&s, depth - 1, names))
}
fn find_data(app: &App) -> Option<PathBuf> {
    for names in [&MARKERS[..3], &MARKERS[3..]] { for r in search_roots(app) { if let Some(d) = find_marker(&r, 3, names) { return Some(d); } } } None
}
fn age_secs(p: &Path) -> Option<i64> { fs::metadata(p).ok()?.modified().ok().and_then(|m| std::time::SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs() as i64) }
fn mods_dir_of(app: &App) -> PathBuf { PathBuf::from(sget(&app.env(), "modsDir")) }

// ------------------------------------------------------------------ what rivals-cli says about the installed mods
#[derive(Clone, Debug)]
struct Installed { name: String, enabled: bool, size: i64, kind: String }
fn installed(cli: &Cli) -> Result<Vec<Installed>, String> {
    let r = cli.run(&["mods", "list"], true);
    let Some(doc) = r.docs.iter().find(|d| matches!(d.get("mods"), Some(V::Arr(_)))) else { return Err(if r.error.is_empty() { "rivals-cli returned no mod list".into() } else { r.error }) };
    Ok(doc.get("mods").map(|m| m.arr().iter().map(|m| { let n = sget(m, "full_name"); let n = if n.is_empty() { sget(m, "display_name") } else { n };
        Installed { name: base_name(&n), enabled: m.get("enabled").and_then(|x| x.bool()) != Some(false), size: m.get("size_bytes").and_then(|x| x.int()).unwrap_or(0), kind: sget(m, "kind") } }).collect()).unwrap_or_default())
}
fn has_package(cli: &Cli, name: &str, needle: &str) -> Result<bool, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let key = format!("{}|{}", name.to_ascii_lowercase(), needle); let cache = CACHE.get_or_init(Default::default);
    if let Some(c) = cache.lock().unwrap().get(&key) { return Ok(*c); }
    let res = cli.run(&["mods", "files", name], true);
    let Some(doc) = res.docs.iter().find(|d| matches!(d.get("container"), Some(V::Arr(_)))) else { return Err(if res.error.is_empty() { format!("rivals-cli could not list {name}") } else { res.error }) };
    let hit = doc.get("container").map(|c| c.arr().iter().filter_map(|x| x.str()).any(|p| p.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()))).unwrap_or(false);
    cache.lock().unwrap().insert(key, hit); Ok(hit)
}
fn guess(inst: &[Installed], words: &[&str]) -> String {
    inst.iter().filter(|i| i.kind.eq_ignore_ascii_case("iostore") && !i.name.eq_ignore_ascii_case(MOD)).find(|i| { let l = i.name.to_ascii_lowercase(); words.iter().any(|w| l.contains(w)) }).map(|i| i.name.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ the library of swaps
#[derive(Clone, Debug, PartialEq)]
struct Row { id: String, hero: String, skin: String, target: String, name: String, off: bool }
impl Row {
    fn from_v(v: &V) -> Option<Row> { let name = sget(v, "name"); if name.is_empty() { return None; } let (h, s, t) = swap_name(&name).unwrap_or((sget(v, "hero"), String::new(), String::new())); let hero = { let x = sget(v, "hero"); if x.is_empty() { h } else { x } };
        Some(Row { id: name.to_ascii_lowercase(), hero: safe_hero(&hero), skin: if s.is_empty() { sget(v, "skin") } else { s }, target: if t.is_empty() { sget(v, "target") } else { t }, name, off: v.get("off").map_or(false, |x| x.truthy()) }) }
    fn to_v(&self) -> V { V::obj_of(vec![("hero", V::s(&self.hero)), ("skin", V::s(&self.skin)), ("target", V::s(&self.target)), ("name", V::s(&self.name)), ("off", V::Bool(self.off))]) }
    /// the pak as the mod names it, relative to the library folder
    fn rel(&self) -> String { format!("{}/{}.pak", self.hero, self.name) }
    fn dir(&self, lib: &Path) -> PathBuf { lib.join(&self.hero) }
}
fn rows(app: &App) -> Vec<Row> { app.load_settings().get("igRows").map(|a| a.arr().iter().filter_map(Row::from_v).collect()).unwrap_or_default() }
fn save_rows(app: &App, r: &[Row]) { app.save_settings(&V::obj_of(vec![("igRows", V::Arr(r.iter().map(Row::to_v).collect()))])); }
fn picks(app: &App) -> Vec<(String, String)> { app.load_settings().get("igPicks").map(|p| p.obj().iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect()).unwrap_or_default() }
fn save_picks(app: &App, p: &[(String, String)]) { app.save_settings(&V::obj_of(vec![("igPicks", V::Obj(p.iter().map(|(k, v)| (k.clone(), V::s(v))).collect()))])); }
fn pick_of(p: &[(String, String)], hero: &str) -> Option<String> { p.iter().find(|(h, _)| h.eq_ignore_ascii_case(hero)).map(|(_, id)| id.clone()) }

/// the three files of an IoStore mod: (extension, path), switched on or off in ~mods
fn mod_files(dir: &Path, name: &str) -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![]; for e in ["pak", "utoc", "ucas"] { let a = dir.join(format!("{name}.{e}")); let b = dir.join(format!("{name}.{e}.disabled")); if a.exists() { v.push((e, a)); } else if b.exists() { v.push((e, b)); } } v
}
fn stamp(files: &[(&'static str, PathBuf)]) -> (u64, u64) { files.iter().find(|f| f.0 == "utoc").and_then(|f| fs::metadata(&f.1).ok()).map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0))).unwrap_or((0, 0)) }
fn copy_into_lib(app: &App, md: &Path, r: &Row) -> Result<bool, String> {
    let from = mod_files(md, &r.name); if from.len() < 3 { return Ok(false); }
    let dir = r.dir(&lib_root(app)); fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    for (e, p) in &from { fs::copy(p, dir.join(format!("{}.{e}", r.name))).map_err(|x| format!("Could not copy {}: {x}", p.display()))?; } Ok(true)
}
fn in_lib(app: &App, r: &Row) -> bool { let d = r.dir(&lib_root(app)); ["pak", "utoc", "ucas"].iter().all(|e| d.join(format!("{}.{e}", r.name)).exists()) }
/// the library copy is older than the mod in ~mods: the Skin Swap page built it again
fn newer_in_mods(app: &App, md: &Path, r: &Row) -> bool {
    let src = mod_files(md, &r.name); let d = r.dir(&lib_root(app)); let mine = d.join(format!("{}.utoc", r.name));
    if src.len() < 3 || !mine.exists() { return false; } let (sl, st) = stamp(&src); let Ok(m) = fs::metadata(&mine) else { return false }; let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    sl != m.len() || st > mt + 1
}

/// RMS_Picks.txt in the data folder: the swaps the game mounts at login
fn write_picks(app: &App) -> Result<bool, String> {
    let Some(d) = data_dir(app) else { return Ok(false) }; let rs = rows(app); let p = picks(app);
    let rel: Vec<String> = p.iter().filter_map(|(_, id)| rs.iter().find(|r| &r.id == id)).filter(|r| in_lib(app, r)).map(|r| r.rel()).collect();
    fs::write(d.join("RMS_Picks.txt"), picks_text(&rel)).map_err(|e| format!("Could not write RMS_Picks.txt: {e}"))?; Ok(true)
}
/// queue a command for the running game: (written, the game answered within the last seconds)
fn queue(app: &App, cmd: &str) -> Result<(bool, bool), String> {
    let Some(d) = data_dir(app) else { return Ok((false, false)) }; let f = d.join("RMS_Cmd.txt");
    let old = fs::read_to_string(&f).unwrap_or_default(); fs::write(&f, merge_cmd(&old, cmd)).map_err(|e| format!("Could not write RMS_Cmd.txt: {e}"))?;
    Ok((true, age_secs(&d.join("RMS_Alive.txt")).map_or(false, |a| a <= 6)))
}

// ------------------------------------------------------------------ live skins
type Cat = Vec<(String, String, Vec<(String, String)>)>;
/// [(hero id, hero name, [(skin id, skin name)])] from the list the Skin Swap page reads, heroes by name (kept until the list file changes)
fn catalogue(app: &App) -> Cat {
    static C: OnceLock<Mutex<Option<((String, u64, u64), Cat)>>> = OnceLock::new();
    let path = crate::app_swapper::active_ids(app).0;
    let key = fs::metadata(&path).ok().map(|m| (path.clone(), m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0))).unwrap_or((path.clone(), 0, 0));
    let mut g = C.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if let Some((k, c)) = g.as_ref() { if *k == key { return c.clone(); } }
    let heroes = crate::swap::read_heroes(&path).unwrap_or_default(); let names = crate::swap::read_names(&path).unwrap_or_default();
    let mut out: Cat = heroes.into_iter().map(|(id, name)| { let skins = crate::swap::read_ids(&path, &id).unwrap_or_default().into_iter().map(|s| { let n = names.get(&s).cloned().unwrap_or_default(); (s, crate::app_noimpact::pretty(&n)) }).collect(); (id, crate::app_noimpact::pretty(&name), skins) }).collect();
    out.sort_by_key(|h| h.1.to_ascii_lowercase()); *g = Some((key, out.clone())); out
}
fn digits(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|c| c.is_ascii_digit()) }
/// what is written to RMS_Skins.txt: `hero=skin number` joined by `|` (1054501 -> `1054=501`)
pub fn skins_text(p: &[(String, String)]) -> String { p.iter().filter_map(|(h, id)| id.parse::<i64>().ok().map(|n| format!("{h}={}", n % 1000))).collect::<Vec<_>>().join("|") }
fn live_picks(app: &App) -> Vec<(String, String)> { app.load_settings().get("igSkins").map(|p| p.obj().iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect()).unwrap_or_default() }
fn mesh_only(app: &App) -> bool { app.load_settings().get("igSkinMesh").map_or(false, |v| v.truthy()) }
/// RMS_Skins.txt (and RMS_SkinMode.txt: 1 = only the meshes, 0 = the character's skin id too) in the data folder
fn write_skins(app: &App) -> Result<bool, String> {
    let Some(d) = data_dir(app) else { return Ok(false) };
    fs::write(d.join("RMS_Skins.txt"), skins_text(&live_picks(app))).map_err(|e| format!("Could not write RMS_Skins.txt: {e}"))?;
    fs::write(d.join("RMS_SkinMode.txt"), if mesh_only(app) { "1" } else { "0" }).map_err(|e| format!("Could not write RMS_SkinMode.txt: {e}"))?; Ok(true)
}
fn live_state(app: &App) -> V {
    let heroes: Vec<V> = catalogue(app).iter().map(|(id, n, sk)| V::obj_of(vec![("id", V::s(id)), ("name", V::s(n)), ("skins", V::Arr(sk.iter().map(|(i, nm)| V::obj_of(vec![("id", V::s(i)), ("name", V::s(nm))])).collect()))])).collect();
    let picks = V::Obj(live_picks(app).into_iter().map(|(h, s)| (h, V::s(&s))).collect());
    let dd = data_dir(app); let sf = dd.as_ref().map(|d| d.join("RMS_SkinStatus.txt"));
    let status = sf.as_ref().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default(); let age = sf.as_ref().and_then(|f| age_secs(f));
    V::obj_of(vec![("heroes", V::Arr(heroes)), ("picks", picks), ("meshOnly", V::Bool(mesh_only(app))), ("status", V::s(status.trim())), ("statusAge", age.map_or(V::Null, V::Int))])
}

// ------------------------------------------------------------------ state
fn state(app: &App) -> Result<V, String> {
    let e = app.env(); if e.get("gameFound").and_then(|x| x.bool()) != Some(true) { return Ok(V::obj_of(vec![("gameFound", V::Bool(false))])); }
    let cli = app.make_cli(F)?; let s = app.load_settings(); let inst = installed(&cli)?;
    let mut pps = sget(&s, "igPps"); if pps.is_empty() || !inst.iter().any(|i| i.name.eq_ignore_ascii_case(&pps)) { pps = guess(&inst, &["pps", "sigeon"]); }
    let mut fov = sget(&s, "igFov"); if fov == "-" { fov.clear(); } else if fov.is_empty() || !inst.iter().any(|i| i.name.eq_ignore_ascii_case(&fov)) { fov = guess(&inst, &["fov"]); }
    let exists = inst.iter().any(|i| i.name.eq_ignore_ascii_case(MOD));
    let lib = lib_root(app); let rs = rows(app); let pk = picks(app); let md = PathBuf::from(sget(&e, "modsDir"));
    let rows_v: Vec<V> = rs.iter().map(|r| { let present = in_lib(app, r); V::obj_of(vec![("id", V::s(&r.id)), ("name", V::s(&r.name)), ("hero", V::s(&r.hero)), ("skin", V::s(&r.skin)), ("target", V::s(&r.target)), ("present", V::Bool(present)), ("newer", V::Bool(present && newer_in_mods(app, &md, r)))]) }).collect();
    let mut heroes: Vec<String> = vec![]; for r in &rs { if !heroes.iter().any(|h| h.eq_ignore_ascii_case(&r.hero)) { heroes.push(r.hero.clone()); } } heroes.sort_by_key(|h| h.to_ascii_lowercase());
    let picks_v = V::Obj(heroes.iter().filter_map(|h| pick_of(&pk, h).filter(|id| rs.iter().any(|r| &r.id == id)).map(|id| (h.clone(), V::s(&id)))).collect());
    let cand: Vec<V> = inst.iter().filter(|i| i.kind.eq_ignore_ascii_case("iostore")).filter_map(|i| { let (h, sk, t) = swap_name(&i.name)?; if rs.iter().any(|r| r.name.eq_ignore_ascii_case(&i.name)) { return None; }
        Some(V::obj_of(vec![("name", V::s(&i.name)), ("hero", V::s(&h)), ("skin", V::s(&sk)), ("target", V::s(&t)), ("enabled", V::Bool(i.enabled)), ("size", V::Int(i.size))])) }).collect();
    let dd = data_dir(app); let alive = dd.as_ref().and_then(|d| age_secs(&d.join("RMS_Alive.txt")));
    let mods: Vec<V> = inst.iter().filter(|i| i.kind.eq_ignore_ascii_case("iostore") && !i.name.eq_ignore_ascii_case(MOD) && swap_name(&i.name).is_none()).map(|i| V::obj_of(vec![("name", V::s(&i.name)), ("enabled", V::Bool(i.enabled)), ("size", V::Int(i.size))])).collect();
    let ds = crate::app_display::state(app);
    let res = V::obj_of(vec![("x", ds.get("x").cloned().unwrap_or(V::Null)), ("y", ds.get("y").cloned().unwrap_or(V::Null)), ("mode", ds.get("mode").cloned().unwrap_or(V::Null)), ("ratio", ds.get("ratio").cloned().unwrap_or(V::Null)), ("presets", ds.get("presets").cloned().unwrap_or(V::Arr(vec![]))), ("iniReadable", ds.get("readable").cloned().unwrap_or(V::Bool(false)))]);
    Ok(V::obj_of(vec![("gameFound", V::Bool(true)), ("file", V::s(MOD)), ("exists", V::Bool(exists)), ("pps", V::s(&pps)), ("fov", V::s(&fov)), ("mods", V::Arr(mods)), ("built", s.get("igBuilt").cloned().unwrap_or(V::Null)),
        ("data", V::obj_of(vec![("dir", V::s(&dd.as_ref().map(|d| d.to_string_lossy().to_string()).unwrap_or_default())), ("found", V::Bool(dd.is_some())), ("alive", V::Bool(alive.map_or(false, |a| a <= 6))), ("age", alive.map_or(V::Null, V::Int))])),
        ("lib", V::obj_of(vec![("dir", V::s(&lib.to_string_lossy())), ("rows", V::Arr(rows_v)), ("cand", V::Arr(cand)), ("heroes", V::strs(&heroes)), ("picks", picks_v)])), ("skins", live_state(app)), ("res", res), ("cvars", V::Arr(cvars(app)))]))
}

// ------------------------------------------------------------------ build / remove
fn tmp_dir(app: &App) -> PathBuf { app.user_dir().join("MRSwapperData").join("ingame-tmp") }
fn run(cli: &Cli, args: &[&str]) -> Result<String, String> { let r = cli.run(args, false); if r.error.is_empty() { Ok(r.out) } else { Err(r.error) } }
fn build(app: &App) -> Result<V, String> { app.acquire(F, "build")?; app.clear_cancel(F); let r = build_inner(app); app.release(F); r }
fn build_inner(app: &App) -> Result<V, String> {
    let _ = app.require_game()?; let cli = app.make_cli(F)?; let s = app.load_settings(); let inst = installed(&cli)?;
    let pick = |key: &str, words: &[&str]| { let v = sget(&s, key); if !v.is_empty() && v != "-" && inst.iter().any(|i| i.name.eq_ignore_ascii_case(&v)) { v } else if v == "-" { String::new() } else { guess(&inst, words) } };
    let (pps, fov) = (pick("igPps", &["pps", "sigeon"]), pick("igFov", &["fov"]));
    if pps.is_empty() { return Err("Choose the pps mod (the mod loader) first.".into()); }
    if !has_package(&cli, &pps, "SIG_ModLoader")? { return Err(format!("{pps} does not look like pps: it has no SIG_ModLoader in it.")); }
    let dir = tmp_dir(app); fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    log(app, &format!("Building {MOD} from {pps}{}", if fov.is_empty() { String::new() } else { format!(" and {fov}") }), "");
    let originals: Vec<(String, bool)> = [pps.clone(), fov.clone()].into_iter().filter(|n| !n.is_empty()).map(|n| { let on = inst.iter().find(|i| i.name.eq_ignore_ascii_case(&n)).map_or(false, |i| i.enabled); (n, on) }).collect();
    let mut off: Vec<String> = vec![];
    let result = (|| -> Result<(), String> {
        run(&cli, &["mods", "copy", &pps, "--to", MOD, "--overwrite"]).map_err(|e| format!("{pps}: {e}"))?; log(app, &format!("Copied {pps}"), "ok");
        if !fov.is_empty() { run(&cli, &["mods", "copy", &fov, "--into", MOD]).map_err(|e| format!("{fov}: {e}"))?; log(app, &format!("Added {fov}"), "ok"); }
        // the originals go off first: with two copies switched on, the tool cannot tell which one to edit
        for (n, on) in &originals { if *on { run(&cli, &["mods", "disable", n]).map_err(|e| format!("Could not switch {n} off: {e}"))?; off.push(n.clone()); } }
        let cvar_specs = cvar_specs_of(app);
        for (name, sig, text) in SCRIPTS.iter() {
            if app.was_cancelled(F) { return Err("Stopped.".into()); }
            let body = if *name == "RmsStart" { patch_rms_start(text, &cvar_specs) } else { text.replace("\r\n", "\n") };
            let f = dir.join(format!("{name}.txt")); fs::write(&f, body).map_err(|e| e.to_string())?;
            run(&cli, &["asset", "assemble-script", ASSET, "--new-function", name, "--signature", sig, "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("{name}: {e}"))?; log(app, &format!("Wrote {name}"), "ok");
        }
        let text = run(&cli, &["asset", "script", ASSET, "--export", "MountMods", "--as-text", "--from", MOD]).map_err(|e| format!("Reading MountMods: {e}"))?;
        let f = dir.join("MountMods.txt"); fs::write(&f, patch_mountmods(&text)?).map_err(|e| e.to_string())?;
        run(&cli, &["asset", "assemble-script", ASSET, "--export", "MountMods", "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("MountMods: {e}"))?; log(app, "MountMods starts the swapper after pps has loaded the mods", "ok");
        if !fov.is_empty() && !cvar_specs.is_empty() {
            if app.was_cancelled(F) { return Err("Stopped.".into()); }
            build_fov_cvars(app, &cli, &dir, &cvar_specs)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for n in &off { let _ = cli.run(&["mods", "enable", n], false); }
        let _ = install::uninstall_mod(&cli, MOD); if e == "Stopped." { return Ok(V::obj_of(vec![("cancelled", V::Bool(true))])); }
        log(app, "The half-built mod was removed and your mods are back on.", "warn"); return Err(e);
    }
    let chk = cli.run(&["mods", "check", MOD], false); let ok_check = chk.error.is_empty();
    if !ok_check { for l in failed_checks(&chk.out) { log(app, &l, "warn"); } }
    let prev = strs_of(s.get("igBuilt").and_then(|b| b.get("disabled"))); let mut all = prev; for d in &off { if !all.iter().any(|x| x.eq_ignore_ascii_case(d)) { all.push(d.clone()); } }
    app.save_settings(&V::obj_of(vec![("igBuilt", V::obj_of(vec![("at", V::Int(now_ms())), ("pps", V::s(&pps)), ("fov", V::s(&fov)), ("disabled", V::strs(&all))])), ("igPps", V::s(&pps)), ("igFov", V::s(if fov.is_empty() { "-" } else { &fov }))]));
    log(app, &format!("Installed {MOD} in the game's ~mods folder"), "ok");
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("name", V::s(MOD)), ("disabled", V::strs(&off)), ("checkFailed", V::Bool(!ok_check))]))
}
fn unbuild(app: &App) -> Result<V, String> {
    app.acquire(F, "build")?; app.clear_cancel(F);
    let r = (|| -> Result<V, String> {
        let cli = app.make_cli(F)?; let dis = strs_of(app.load_settings().get("igBuilt").and_then(|b| b.get("disabled")));
        let r = install::uninstall_mod(&cli, MOD); if r.get("ok").and_then(|x| x.bool()) != Some(true) && !sget(&r, "error").starts_with("No mod named") { return Err(sget(&r, "error")); }
        let mut back = vec![]; for d in &dis { let e = cli.run(&["mods", "enable", d], false); if e.error.is_empty() { back.push(d.clone()); } else { log(app, &format!("Could not switch {d} back on: {}", e.error), "warn"); } }
        app.save_settings(&V::obj_of(vec![("igBuilt", V::Null)])); log(app, &format!("Removed {MOD}; switched back on: {}", if back.is_empty() { "nothing".into() } else { back.join(", ") }), "ok");
        Ok(V::obj_of(vec![("ok", V::Bool(true)), ("enabled", V::strs(&back))]))
    })();
    app.release(F); r
}

// ------------------------------------------------------------------ library and picks
fn lib_add(app: &App, names: &[String]) -> Result<V, String> {
    let cli = app.make_cli(F)?; let inst = installed(&cli)?; let md = mods_dir_of(app); let mut rs = rows(app); let mut added = vec![]; let mut skipped = vec![];
    for n in names {
        let Some(i) = inst.iter().find(|i| i.name.eq_ignore_ascii_case(n)) else { continue }; let Some((h, sk, t)) = swap_name(&i.name) else { skipped.push(format!("{}: not named like a skin swap", i.name)); continue };
        let r = Row { id: i.name.to_ascii_lowercase(), hero: safe_hero(&h), skin: sk, target: t, name: i.name.clone(), off: i.enabled }; if rs.iter().any(|x| x.id == r.id) { continue; }
        if !copy_into_lib(app, &md, &r)? { skipped.push(format!("{}: needs its .pak, .utoc and .ucas in ~mods", i.name)); continue; }
        if i.enabled { let d = cli.run(&["mods", "disable", &i.name], false); if !d.error.is_empty() { log(app, &format!("Could not switch {} off in ~mods: {}", i.name, d.error), "warn"); } }
        rs.push(r.clone()); added.push(r.name);
    }
    save_rows(app, &rs); let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("added".into(), V::strs(&added))); m.push(("skipped".into(), V::strs(&skipped))); } Ok(o)
}
fn lib_remove(app: &App, id: &str) -> Result<V, String> {
    let mut rs = rows(app); let Some(i) = rs.iter().position(|r| r.id == id) else { return state(app) }; let r = rs.remove(i); let mut p = picks(app);
    let was = p.iter().any(|(_, x)| *x == r.id); p.retain(|(_, x)| *x != r.id); save_picks(app, &p); save_rows(app, &rs);
    if was { let _ = queue(app, &format!("unmount,{}", r.rel())); let _ = write_picks(app); }
    let d = r.dir(&lib_root(app)); for e in ["pak", "utoc", "ucas"] { let _ = fs::remove_file(d.join(format!("{}.{e}", r.name))); } let _ = fs::remove_dir(&d);
    // the copy in ~mods goes back on, unless something else uses the name
    if r.off { if let Ok(cli) = app.make_cli(F) { if installed(&cli).map_or(false, |i| i.iter().any(|m| m.name.eq_ignore_ascii_case(&r.name) && !m.enabled)) { let _ = cli.run(&["mods", "enable", &r.name], false); } } }
    state(app)
}
fn lib_sync(app: &App) -> Result<V, String> {
    let md = mods_dir_of(app); let mut n = 0; for r in rows(app) { if newer_in_mods(app, &md, &r) { if copy_into_lib(app, &md, &r)? { n += 1; if let Ok(cli) = app.make_cli(F) { let _ = cli.run(&["mods", "disable", &r.name], false); } } } }
    let _ = write_picks(app); let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("synced".into(), V::Int(n))); } Ok(o)
}
/// { hero, id? } -> the pick of a hero (no id = the game's own skin); a running game changes at once
fn pick(app: &App, a: &V) -> Result<V, String> {
    let hero = sget(a, "hero"); let id = sget(a, "id"); let rs = rows(app); let mut p = picks(app);
    if hero.is_empty() { return Err("Say which hero.".into()); }
    let new = if id.is_empty() { None } else { Some(rs.iter().find(|r| r.id == id && r.hero.eq_ignore_ascii_case(&hero)).ok_or("That swap is not in the library for this hero.")?.clone()) };
    if let Some(r) = &new { if !in_lib(app, r) { return Err(format!("{} is missing from the library folder. Press Update library or add it again.", r.name)); } }
    let old = pick_of(&p, &hero).and_then(|o| rs.iter().find(|r| r.id == o).cloned());
    p.retain(|(h, _)| !h.eq_ignore_ascii_case(&hero)); if let Some(r) = &new { p.push((r.hero.clone(), r.id.clone())); } save_picks(app, &p);
    let mut cmd: Vec<String> = vec![]; if let Some(o) = &old { cmd.push(format!("unmount,{}", o.rel())); } if let Some(r) = &new { cmd.push(format!("mount,{}", r.rel())); }
    let wrote = write_picks(app)?; let (sent, live) = if cmd.is_empty() { (false, false) } else { queue(app, &cmd.join(";"))? };
    let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("saved".into(), V::Bool(wrote))); m.push(("sent".into(), V::Bool(sent))); m.push(("live".into(), V::Bool(live))); } Ok(o)
}

/// { hero, id? } -> the skin a hero wears in game (no id = back to the equipped one at the next spawn); a running game changes within a second
fn skin(app: &App, a: &V) -> Result<V, String> {
    let (hero, id) = (sget(a, "hero"), sget(a, "id"));
    if !digits(&hero, 4) { return Err("Say which hero.".into()); }
    if !id.is_empty() && !(digits(&id, 7) && id.starts_with(&hero)) { return Err("That skin does not belong to this hero.".into()); }
    let mut p = live_picks(app); p.retain(|(h, _)| *h != hero); if !id.is_empty() { p.push((hero, id)); }
    app.save_settings(&V::obj_of(vec![("igSkins", V::Obj(p.iter().map(|(k, v)| (k.clone(), V::s(v))).collect()))]));
    finish_skin(app)
}
/// { meshOnly } -> change only the meshes (the character keeps its own skin id) or the skin id as well
fn skin_mode(app: &App, a: &V) -> Result<V, String> { app.save_settings(&V::obj_of(vec![("igSkinMesh", V::Bool(a.get("meshOnly").map_or(false, |v| v.truthy())))])); finish_skin(app) }
fn finish_skin(app: &App) -> Result<V, String> {
    let wrote = write_skins(app)?; let live = data_dir(app).and_then(|d| age_secs(&d.join("RMS_Alive.txt"))).map_or(false, |a| a <= 6);
    let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("saved".into(), V::Bool(wrote))); m.push(("live".into(), V::Bool(live))); } Ok(o)
}

// ------------------------------------------------------------------ the game on the other end
/// { path? } the folder the mod writes its files to: found by looking for them, or chosen
fn find(app: &App, a: &V) -> Result<V, String> {
    let given = sget(a, "path");
    let dir = if !given.is_empty() { Some(PathBuf::from(given)) } else if a.get("choose").map_or(false, |x| x.truthy()) {
        let r = app.dialog("folder", &V::obj_of(vec![("title", V::s("Choose the folder that holds RMS_Alive.txt (or Sigeon_NativeKeys.txt)"))])); let p = strs_of(r.get("paths")); if r.get("canceled").map_or(false, |x| x.truthy()) || p.is_empty() { return Ok(V::obj_of(vec![("canceled", V::Bool(true))])); } Some(PathBuf::from(&p[0]))
    } else { find_data(app) };
    let Some(d) = dir.filter(|d| d.is_dir()) else { return Err("The mod has not written anything yet. Start Marvel Rivals, log in, wait for \"Mods successfully loaded\", then press Find again.".into()) };
    app.save_settings(&V::obj_of(vec![("igData", V::s(&d.to_string_lossy()))])); let _ = write_picks(app); let _ = write_skins(app); state(app)
}
/// the mod's own lines from the game's log file, newest last
fn game_log(app: &App) -> Result<V, String> {
    let Some(d) = data_dir(app) else { return Ok(V::obj_of(vec![("lines", V::Arr(vec![])), ("file", V::s(""))])) };
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if let Ok(rd) = fs::read_dir(&d) { for e in rd.flatten() { let p = e.path(); let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default(); if ext != "txt" && ext != "log" { continue; }
        let Ok(m) = e.metadata() else { continue }; if m.len() > 4_000_000 { continue; } let Ok(t) = fs::read_to_string(&p) else { continue }; if !t.contains("[RMS]") && !t.contains("[ModLoader]") { continue; }
        let at = m.modified().unwrap_or(std::time::UNIX_EPOCH); if best.as_ref().map_or(true, |b| at > b.0) { best = Some((at, p)); } } }
    let Some((_, f)) = best else { return Ok(V::obj_of(vec![("lines", V::Arr(vec![])), ("file", V::s(""))])) };
    let text = fs::read_to_string(&f).unwrap_or_default(); let mut lines: Vec<String> = text.lines().filter(|l| l.contains("[RMS]") || l.contains("[ModLoader]")).map(|l| l.rsplit("[Sigeon_Logger]").next().unwrap_or(l).trim().to_string()).collect();
    let n = lines.len(); if n > 60 { lines.drain(0..n - 60); } Ok(V::obj_of(vec![("lines", V::strs(&lines)), ("file", V::s(&f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))]))
}
/// { x, y, mode, save? } -> the running game changes its resolution now; with `save` GameUserSettings.ini gets it too (for the next start)
fn res(app: &App, a: &V) -> Result<V, String> {
    let (x, y, m) = (a.get("x").and_then(|v| v.int()), a.get("y").and_then(|v| v.int()), a.get("mode").and_then(|v| v.int()));
    let (Some(x), Some(y), Some(m)) = (x, y, m) else { return Err("Give a width, a height and a window mode.".into()) };
    if !(200..=16384).contains(&x) || !(200..=16384).contains(&y) { return Err("The width and height must be between 200 and 16384.".into()); }
    if !(0..=2).contains(&m) { return Err("The window mode must be 0 (Fullscreen), 1 (Borderless) or 2 (Windowed).".into()); }
    let save = a.get("save").map_or(false, |v| v.truthy()); let mut saved = false;
    if save { match crate::app_display::route(app, "ds:apply", &[V::obj_of(vec![("x", V::Int(x)), ("y", V::Int(y)), ("mode", V::Int(m))])]) { Some(Ok(_)) => saved = true, Some(Err(e)) => return Err(e), None => {} } }
    let (sent, live) = queue(app, &format!("res,{x},{y},{m}"))?;
    if !sent && !saved { return Err("The game has not talked to the mod yet, so there is nowhere to send this. Start the game, log in, then press Find in the Connection card.".into()); }
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("sent", V::Bool(sent)), ("live", V::Bool(live)), ("saved", V::Bool(saved))]))
}

// ------------------------------------------------------------------ live CVars
fn num_of(v: Option<&V>, d: f64) -> f64 { match v { Some(V::Int(i)) => *i as f64, Some(V::Num(f)) if f.is_finite() => *f, Some(V::Str(s)) => s.parse::<f64>().ok().filter(|f| f.is_finite()).unwrap_or(d), _ => d } }
fn default_cvars() -> Vec<V> {
    vec![V::obj_of(vec![
        ("name", V::s("r.ScreenPercentage")),
        ("label", V::s("Screen Percentage")),
        ("value", V::Num(100.0)),
        ("min", V::Num(30.0)),
        ("max", V::Num(100.0)),
        ("step", V::Num(1.0)),
        ("locked", V::Bool(true)),
    ])]
}
fn clean_cvar_name(raw: &str) -> Option<String> {
    let n = raw.trim();
    if n.is_empty() || n.len() > 80 { return None; }
    if !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-') { return None; }
    Some(n.to_string())
}
fn fmt_cvar_val(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 { format!("{}", v.round() as i64) }
    else { let s = format!("{v:.4}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }
}
pub fn cvar_cmd(name: &str, value: f64) -> Result<String, String> {
    let n = clean_cvar_name(name).ok_or_else(|| "Use a valid CVar name (letters, numbers, dots, underscores, dashes).".to_string())?;
    if !value.is_finite() { return Err("CVar value must be a number.".into()); }
    Ok(format!("cvar,{n} {}", fmt_cvar_val(value)))
}
fn normalize_cvar(v: &V) -> Option<V> {
    let name = clean_cvar_name(&sget(v, "name"))?;
    let label = { let l = sget(v, "label").trim().to_string(); if l.is_empty() { name.clone() } else { l.chars().take(48).collect() } };
    let mut min = num_of(v.get("min"), 0.0);
    let mut max = num_of(v.get("max"), 100.0);
    if max < min { std::mem::swap(&mut min, &mut max); }
    let step = num_of(v.get("step"), 1.0).abs();
    let step = if step > 0.0 { step } else { 1.0 };
    let value = num_of(v.get("value"), min).clamp(min, max);
    let locked = v.get("locked").map_or(true, |x| x.truthy());
    Some(V::obj_of(vec![
        ("name", V::s(&name)),
        ("label", V::s(&label)),
        ("value", V::Num(value)),
        ("min", V::Num(min)),
        ("max", V::Num(max)),
        ("step", V::Num(step)),
        ("locked", V::Bool(locked)),
    ]))
}
fn cvars(app: &App) -> Vec<V> {
    match app.load_settings().get("igCvars") {
        Some(V::Arr(list)) => {
            let mut seen = vec![];
            let mut out = vec![];
            for item in list {
                if let Some(n) = normalize_cvar(item) {
                    let k = sget(&n, "name").to_ascii_lowercase();
                    if !seen.contains(&k) { seen.push(k); out.push(n); }
                }
            }
            out
        }
        _ => default_cvars(),
    }
}
fn cvar_save(app: &App, a: &V) -> Result<V, String> {
    let list = match a {
        V::Arr(arr) => {
            let mut seen = vec![];
            let mut out = vec![];
            for item in arr {
                if let Some(n) = normalize_cvar(item) {
                    let k = sget(&n, "name").to_ascii_lowercase();
                    if !seen.contains(&k) { seen.push(k); out.push(n); }
                }
            }
            out
        }
        _ => return Err("Expected a list of CVars.".into()),
    };
    app.save_settings(&V::obj_of(vec![("igCvars", V::Arr(list))]));
    state(app)
}
fn cvar_apply(app: &App, a: &V) -> Result<V, String> {
    let name = sget(a, "name");
    let value = num_of(a.get("value"), f64::NAN);
    let cmd = cvar_cmd(&name, value)?;
    let (sent, live) = queue(app, &cmd)?;
    if !sent { return Err("The game has not talked to the mod yet, so there is nowhere to send this. Start the game, log in, then press Find in the Connection card.".into()); }
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("sent", V::Bool(sent)), ("live", V::Bool(live)), ("cmd", V::s(&cmd))]))
}
fn cvar_apply_all(app: &App) -> Result<V, String> {
    let list = cvars(app);
    let mut cmds = vec![];
    for item in &list {
        let name = sget(item, "name");
        let value = num_of(item.get("value"), f64::NAN);
        cmds.push(cvar_cmd(&name, value)?);
    }
    if cmds.is_empty() { return Err("No CVars to apply.".into()); }
    let (sent, live) = queue(app, &cmds.join(";"))?;
    if !sent { return Err("The game has not talked to the mod yet, so there is nowhere to send this. Start the game, log in, then press Find in the Connection card.".into()); }
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("sent", V::Bool(sent)), ("live", V::Bool(live)), ("count", V::Int(cmds.len() as i64))]))
}


// ------------------------------------------------------------------ in-game Settings -> Other CVar sliders (_LatTest method)
#[derive(Clone, Debug, PartialEq)]
pub struct CvarSpec {
    pub name: String,
    pub key: String,
    pub label: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub locked: bool,
}
impl CvarSpec {
    fn from_v(v: &V) -> Option<CvarSpec> {
        let n = normalize_cvar(v)?;
        let name = sget(&n, "name");
        Some(CvarSpec {
            key: cvar_key(&name),
            name,
            label: sget(&n, "label"),
            value: num_of(n.get("value"), 100.0),
            min: num_of(n.get("min"), 0.0),
            max: num_of(n.get("max"), 100.0),
            step: num_of(n.get("step"), 1.0),
            locked: n.get("locked").map_or(true, |x| x.truthy()),
        })
    }
    fn lock_file(&self) -> String { format!("RMS_Lock_{}.txt", self.key) }
    fn is_int(&self) -> bool { (self.step - self.step.round()).abs() < 1e-6 && (self.min - self.min.round()).abs() < 1e-6 && (self.max - self.max.round()).abs() < 1e-6 }
}
pub fn cvar_key(name: &str) -> String {
    let k: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("cvar_{}", k.trim_matches('_'))
}
fn fmt_bp_float(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 { format!("{}.0f", v.round() as i64) }
    else { let s = format!("{v:.4}"); format!("{}f", s.trim_end_matches('0').trim_end_matches('.')) }
}
fn json_esc(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }
fn cvar_specs_of(app: &App) -> Vec<CvarSpec> { cvars(app).iter().filter_map(CvarSpec::from_v).collect() }

fn insert_before_return(text: &str, label: &str, needle: &str, block: &str) -> String {
    let norm = text.replace("\r\n", "\n");
    if let Some(pos) = norm.rfind(needle) {
        format!("{}{block}\n{label}:\n{}", &norm[..pos], &norm[pos..])
    } else {
        format!("{norm}\n{block}\n{label}:\n{needle}\nEndOfScript\n")
    }
}

/// Prepends CVar GetConsoleVariableFloatValue checks after `@0019:` (so `bPawnChangeBound` still binds first),
/// falling through to the original FOV code otherwise.
pub fn patch_fov_get_current(text: &str, list: &[CvarSpec]) -> String {
    let norm = text.replace("\r\n", "\n");
    if list.is_empty() || norm.contains("@rms_cur_ret") { return norm; }
    let mut b = String::new();
    for (i, c) in list.iter().enumerate() {
        b.push_str(&format!(
            "Jump @rms_cur_next_{i} unless CallMath /Script/Engine.KismetStringLibrary:EqualEqual_StrStr(LocalVariable(SettingKey), \"{}\")\n             Let LocalOutVariable(ReturnValue) = CallMath /Script/Engine.KismetSystemLibrary:GetConsoleVariableFloatValue(\"{}\")\n             Jump @rms_cur_ret\n             @rms_cur_next_{i}:\n",
            c.key, c.name
        ));
    }
    let with_body = if let Some(pos) = norm.find("@0019:") {
        let after = pos + "@0019:".len();
        format!("{}\n{}{}", &norm[..after], b, &norm[after..])
    } else {
        format!("{b}{norm}")
    };
    insert_before_return(&with_body, "@rms_cur_ret", "Return LocalOutVariable(ReturnValue)", "")
}

/// Prepends CVar default value branches, falling through to FOV's 90.0f default.
pub fn patch_fov_get_default(text: &str, list: &[CvarSpec]) -> String {
    let norm = text.replace("\r\n", "\n");
    if list.is_empty() || norm.contains("@rms_def_ret") { return norm; }
    let mut b = String::new();
    for (i, c) in list.iter().enumerate() {
        b.push_str(&format!(
            "Jump @rms_def_next_{i} unless CallMath /Script/Engine.KismetStringLibrary:EqualEqual_StrStr(LocalVariable(SettingKey), \"{}\")\n             Let LocalOutVariable(ReturnValue) = {}\n             Jump @rms_def_ret\n             @rms_def_next_{i}:\n",
            c.key, fmt_bp_float(c.value)
        ));
    }
    insert_before_return(&format!("{b}{norm}"), "@rms_def_ret", "Return LocalOutVariable(ReturnValue)", "")
}

/// Prepends CVar ExecuteConsoleCommand (+ MarvelFileUtil:SaveToFile persistence when locked),
/// skipping the FOV save slot when a CVar matches and falling through to FOV otherwise.
pub fn patch_fov_on_apply(text: &str, list: &[CvarSpec]) -> String {
    let norm = text.replace("\r\n", "\n");
    if list.is_empty() || norm.contains("@rms_app_ret") { return norm; }
    let mut b = String::new();
    for (i, c) in list.iter().enumerate() {
        let val_str = "CallMath /Script/Engine.KismetStringLibrary:Conv_DoubleToString(CallMath /Script/Engine.KismetMathLibrary:Conv_FloatToDouble(LocalVariable(Value)))";
        b.push_str(&format!(
            "Jump @rms_app_next_{i} unless CallMath /Script/Engine.KismetStringLibrary:EqualEqual_StrStr(LocalVariable(SettingKey), \"{}\")\n             CallMath /Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand(LocalVariable(Object), CallMath /Script/Engine.KismetStringLibrary:Concat_StrStr(\"{} \", {val_str}), NoObject)\n",
            c.key, c.name
        ));
        if c.locked {
            b.push_str(&format!(
                "CallMath /Script/Marvel.MarvelFileUtil:SaveToFile(\"{}\", {val_str}, True)\n",
                c.lock_file()
            ));
        }
        b.push_str(&format!("Jump @rms_app_ret\n@rms_app_next_{i}:\n"));
    }
    insert_before_return(&format!("{b}{norm}"), "@rms_app_ret", "Return Nothing", "")
}

/// Re-applies every locked CVar inside `FOV_OnPawnControllerChanged` (spawn / hero switch / match load)
/// so the game cannot override locked CVars back to stock values.
pub fn patch_fov_ubergraph(text: &str, list: &[CvarSpec]) -> String {
    let norm = text.replace("\r\n", "\n");
    let locked: Vec<&CvarSpec> = list.iter().filter(|c| c.locked).collect();
    if locked.is_empty() || norm.contains("@rms_lk_dn_") { return norm; }
    let mut b = String::new();
    for (i, c) in locked.iter().enumerate() {
        let lf = c.lock_file();
        b.push_str(&format!(
            "Jump @rms_lk_fb_{i} unless CallMath /Script/Marvel.MarvelFileUtil:CheckFileExist(\"{lf}\")\n             CallMath /Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand(LocalVariable(K2Node_CustomEvent_Controller), CallMath /Script/Engine.KismetStringLibrary:Concat_StrStr(\"{} \", CallMath /Script/Marvel.MarvelFileUtil:LoadFromFile(\"{lf}\")), NoObject)\n             Jump @rms_lk_dn_{i}\n             @rms_lk_fb_{i}:\n             CallMath /Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand(LocalVariable(K2Node_CustomEvent_Controller), \"{} {}\", NoObject)\n             @rms_lk_dn_{i}:\n",
            c.name, c.name, fmt_cvar_val(c.value)
        ));
    }
    if let Some(pos) = norm.rfind("Return Nothing") {
        format!("{}{b}{}", &norm[..pos], &norm[pos..])
    } else {
        format!("{norm}\n{b}Return Nothing\nEndOfScript\n")
    }
}

/// Re-applies every locked CVar on game startup inside `SIG_ModLoader:RmsStart`.
pub fn patch_rms_start(text: &str, list: &[CvarSpec]) -> String {
    let norm = text.replace("\r\n", "\n");
    let locked: Vec<&CvarSpec> = list.iter().filter(|c| c.locked).collect();
    if locked.is_empty() || norm.contains("@rms_st_dn_") { return norm; }
    let mut b = String::new();
    for (i, c) in locked.iter().enumerate() {
        let lf = c.lock_file();
        b.push_str(&format!(
            "Jump @rms_st_fb_{i} unless CallMath /Script/Marvel.MarvelFileUtil:CheckFileExist(\"{lf}\")\n             ObjectConst(/Script/Engine.Default__KismetSystemLibrary)->FinalFunction /Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand(Self, CallMath /Script/Engine.KismetStringLibrary:Concat_StrStr(\"{} \", CallMath /Script/Marvel.MarvelFileUtil:LoadFromFile(\"{lf}\")), NoObject)\n             Jump @rms_st_dn_{i}\n             @rms_st_fb_{i}:\n             ObjectConst(/Script/Engine.Default__KismetSystemLibrary)->FinalFunction /Script/Engine.KismetSystemLibrary:ExecuteConsoleCommand(Self, \"{} {}\", NoObject)\n             @rms_st_dn_{i}:\n",
            c.name, c.name, fmt_cvar_val(c.value)
        ));
    }
    let anchor = "LocalVirtualFunction RmsApply()";
    if let Some(pos) = norm.find(anchor) {
        let after = pos + anchor.len();
        format!("{}\n{}{}", &norm[..after], b, &norm[after..])
    } else {
        norm
    }
}

/// Edit file for `rivals-cli asset apply` that sets labels, keys, ranges, and direct-apply flags on copied CVar rows.
pub fn fov_rows_edit_file(asset: &str, export: &str, list: &[CvarSpec]) -> String {
    let mut paths: Vec<String> = vec![];
    let set = |row: &str, path: &str, text: &str| -> String {
        format!("{{\"export\":\"{export}\",\"row\":\"{row}\",\"path\":\"{path}\",\"op\":\"set\",\"text\":\"{}\"}}", json_esc(text))
    };
    paths.push(set("CVar_Section", FOV_NAME_FIELD, "CVars"));
    for (i, c) in list.iter().enumerate() {
        let r = format!("CVar_{i}");
        paths.push(set(&r, FOV_KEY_FIELD, &c.key));
        paths.push(set(&r, FOV_NAME_FIELD, &c.label));
        paths.push(set(&r, FOV_DESC_FIELD, &c.name));
        paths.push(set(&r, &format!("{FOV_RANGE}.MinValue"), &fmt_cvar_val(c.min)));
        paths.push(set(&r, &format!("{FOV_RANGE}.MaxValue"), &fmt_cvar_val(c.max)));
        paths.push(set(&r, &format!("{FOV_RANGE}.Step"), &fmt_cvar_val(c.step)));
        paths.push(set(&r, &format!("{FOV_RANGE}.bIsInt"), if c.is_int() { "true" } else { "false" }));
        paths.push(set(&r, FOV_SLIDE_FIELD, "true"));
        paths.push(set(&r, FOV_DIRECT_FIELD, "true"));
    }
    format!("{{\"asset\":\"{asset}\",\"from\":\"{MOD}\",\"into\":\"{MOD}\",\"overwrite\":false,\"edits\":{{\"paths\":[\n{}\n]}}}}", paths.join(",\n"))
}

fn build_fov_cvars(app: &App, cli: &Cli, dir: &Path, list: &[CvarSpec]) -> Result<(), String> {
    for (asset, export) in [(FOV_ROWS, "FOV_SettingsRows"), (FOV_COLL, "FOV_SettingsCollection")] {
        run(cli, &["asset", "edit-row", asset, "--copy", "FOV_Section", "--as", "CVar_Section", "--from", MOD, "--into", MOD])
            .map_err(|e| format!("{export} CVar_Section: {e}"))?;
        for i in 0..list.len() {
            let r = format!("CVar_{i}");
            run(cli, &["asset", "edit-row", asset, "--copy", "FOV_Camera", "--as", &r, "--from", MOD, "--into", MOD])
                .map_err(|e| format!("{export} {r}: {e}"))?;
        }
        let jf = dir.join(format!("{export}_cvars.json"));
        fs::write(&jf, fov_rows_edit_file(asset, export, list)).map_err(|e| e.to_string())?;
        run(cli, &["asset", "apply", &jf.to_string_lossy()]).map_err(|e| format!("{export} apply: {e}"))?;
    }
    let funcs: [(&str, fn(&str, &[CvarSpec]) -> String); 4] = [
        ("BP_GetCurrentValue", patch_fov_get_current),
        ("BP_GetDefaultValue", patch_fov_get_default),
        ("BP_OnApply", patch_fov_on_apply),
        ("ExecuteUbergraph_BP_FovSettingsHandler", patch_fov_ubergraph),
    ];
    for (func, patcher) in funcs {
        if app.was_cancelled(F) { return Err("Stopped.".into()); }
        let raw = run(cli, &["asset", "script", FOV_HANDLER, "--export", func, "--as-text", "--from", MOD])
            .map_err(|e| format!("Reading {func}: {e}"))?;
        let f = dir.join(format!("fov_{func}.txt"));
        fs::write(&f, patcher(&raw, list)).map_err(|e| e.to_string())?;
        run(cli, &["asset", "assemble-script", FOV_HANDLER, "--export", func, "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"])
            .map_err(|e| format!("{func}: {e}"))?;
    }
    log(app, &format!("Added {} CVar slider(s) to Settings -> Other (locked CVars persist across spawns)", list.len()), "ok");
    Ok(())
}

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "ig:state" => state(app),
        "ig:src" => { let mut p = vec![]; for (k, key) in [("pps", "igPps"), ("fov", "igFov")] { if let Some(v) = a0.get(k).and_then(|x| x.str()) { p.push((key, V::s(if v.is_empty() { "-" } else { v }))); } } app.save_settings(&V::obj_of(p)); state(app) }
        "ig:build" => build(app),
        "ig:unbuild" => unbuild(app),
        "ig:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        "ig:find" => find(app, &a0),
        "ig:log" => game_log(app),
        "ig:lib-add" => lib_add(app, &strs_of(Some(&a0))),
        "ig:lib-remove" => lib_remove(app, a0.str().unwrap_or("")),
        "ig:lib-sync" => lib_sync(app),
        "ig:pick" => pick(app, &a0),
        "ig:skin" => skin(app, &a0),
        "ig:skin-mode" => skin_mode(app, &a0),
        "ig:res" => res(app, &a0),
        "ig:cvar-save" => cvar_save(app, &a0),
        "ig:cvar-apply" => cvar_apply(app, &a0),
        "ig:cvar-apply-all" => cvar_apply_all(app),
        _ => return None,
    })
}
pub fn on_start(_app: &Arc<App>) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_the_names_the_skin_swap_page_makes() {
        assert_eq!(swap_name("Phoenix_1054102_9999999_P"), Some(("Phoenix".into(), "1054102".into(), String::new())));
        assert_eq!(swap_name("Phoenix_1054102_on_1054001_9999999_P"), Some(("Phoenix".into(), "1054102".into(), "1054001".into())));
        assert_eq!(swap_name("Phoenix_1054102_9999999_P.pak.disabled"), Some(("Phoenix".into(), "1054102".into(), String::new())));
        for n in ["pps_9999999_P", "!FOVv2_9999999_P", "zNoShake_9999999_P", "Phoenix_abc_9999999_P", "RivalsSwapper_9999999_P", "Phoenix_1054102"] { assert_eq!(swap_name(n), None, "{n}"); }
    }
    #[test] fn the_hook_goes_in_front_of_the_broadcast_once() {
        let t = "PushExecutionFlow @1\r\nCallMulticastDelegate /Game/X.X_C:OnModsMounted__DelegateSignature(InstanceVariable(OnModsMounted))\r\nPopExecutionFlow";
        let p = patch_mountmods(t).unwrap(); let l: Vec<&str> = p.lines().collect(); assert_eq!(l[1], "LocalVirtualFunction RmsStart()"); assert!(l[2].starts_with("CallMulticastDelegate")); assert_eq!(patch_mountmods(&p).unwrap(), p);
        assert!(patch_mountmods("Return Nothing").unwrap_err().contains("does not look like the version"));
    }
    #[test] fn commands_queue_up_until_the_game_has_read_them() {
        assert_eq!(merge_cmd("", "res,1,2,0"), "res,1,2,0"); assert_eq!(merge_cmd("#", "res,1,2,0"), "res,1,2,0"); assert_eq!(merge_cmd("mount,a/b.pak\n", "res,1,2,0"), "mount,a/b.pak;res,1,2,0");
        assert_eq!(picks_text(&["A/a.pak".into(), "B/b.pak".into()]), "A/a.pak|B/b.pak");
    }
    #[test] fn only_the_failed_check_is_shown() {
        let out = "RivalsSwapper_9999999_P\nok audit\n16 package(s) read\nwarn unused\nA.uasset: 2 import(s) unused\nfail game layouts\nFOV/A.uasset: stamped with its editor's engine versions\n`mods conform X` brings it\nok collision\nfine\n7 ok, 3 warn, 1 fail\nerror: 1 of 11 checks failed\n";
        assert_eq!(failed_checks(out), ["Check failed: game layouts", "FOV/A.uasset: stamped with its editor's engine versions", "`mods conform X` brings it", "7 ok, 3 warn, 1 fail"]);
        assert!(failed_checks("ok audit\nok imports\n").is_empty());
    }
    #[test] fn every_in_game_script_is_there() {
        assert_eq!(SCRIPTS.len(), 7); for (n, sig, t) in SCRIPTS.iter() { assert!(sig.starts_with('('), "{n}"); assert!(t.contains("Return Nothing") && t.trim_end().ends_with("EndOfScript"), "{n}"); }
        assert!(SCRIPTS[6].2.contains("RmsApply") && SCRIPTS[5].2.contains("RmsSetRes") && SCRIPTS[5].2.contains("RmsCvar") && SCRIPTS[5].2.contains("RmsLibDir") && SCRIPTS[5].2.contains("RmsSkin"), "later scripts call earlier ones");
        let skin = SCRIPTS[4].2; for f in ["RMS_Skins.txt", "RMS_SkinMode.txt", "RMS_SkinLast.txt", "RMS_SkinStatus.txt", "MarvelSetMeshSkinID", "MarvelSetSkinIDPriorityArray", "GetHeroSkinIDPriorityArray"] { assert!(skin.contains(f), "{f}"); }
        assert!(SCRIPTS[3].2.contains("ExecuteConsoleCommand"));
    }
    #[test] fn cvar_commands_are_validated_and_formatted() {
        assert_eq!(cvar_cmd("r.ScreenPercentage", 75.0).unwrap(), "cvar,r.ScreenPercentage 75");
        assert_eq!(cvar_cmd("r.ToneMapper.Sharpen", 0.5).unwrap(), "cvar,r.ToneMapper.Sharpen 0.5");
        assert!(cvar_cmd("r.Bad;cmd", 1.0).is_err());
        assert!(cvar_cmd("r.Bad,cmd", 1.0).is_err());
        assert!(cvar_cmd("", 1.0).is_err());
    }
    #[test] fn skin_picks_are_written_as_hero_and_number() {
        assert_eq!(skins_text(&[("1054".into(), "1054501".into()), ("1011".into(), "1011100".into()), ("1015".into(), "x".into())]), "1054=501|1011=100");
        assert_eq!(skins_text(&[]), "");
    }
    #[test] fn fov_cvar_patches_keep_fov_and_persist_locked_cvars() {
        let list = vec![CvarSpec {
            name: "r.ScreenPercentage".into(),
            key: cvar_key("r.ScreenPercentage"),
            label: "Screen Percentage".into(),
            value: 75.0,
            min: 30.0,
            max: 100.0,
            step: 1.0,
            locked: true,
        }];
        assert_eq!(list[0].key, "cvar_r_screenpercentage");
        let cur = patch_fov_get_current("Jump @01DA unless InstanceVariable(bPawnChangeBound)\n@0019:\nLet LocalOutVariable(ReturnValue) = 90.0f\n@0287:\nReturn LocalOutVariable(ReturnValue)\nEndOfScript", &list);
        assert!(cur.contains("GetConsoleVariableFloatValue(\"r.ScreenPercentage\")") && cur.contains("90.0f") && cur.contains("@rms_cur_ret:"));
        let def = patch_fov_get_default("Let LocalOutVariable(ReturnValue) = 90.0f\nReturn LocalOutVariable(ReturnValue)\nEndOfScript", &list);
        assert!(def.contains("75.0f") && def.contains("90.0f"));
        let app_s = patch_fov_on_apply("LetObj LocalVariable(X) = Y\nReturn Nothing\nEndOfScript", &list);
        assert!(app_s.contains("ExecuteConsoleCommand") && app_s.contains("SaveToFile(\"RMS_Lock_cvar_r_screenpercentage.txt\"") && app_s.contains("Jump @rms_app_ret"));
        let ug = patch_fov_ubergraph("@0166:\nReturn Nothing\nEndOfScript", &list);
        assert!(ug.contains("CheckFileExist(\"RMS_Lock_cvar_r_screenpercentage.txt\")") && ug.contains("LoadFromFile(\"RMS_Lock_cvar_r_screenpercentage.txt\")") && ug.contains("r.ScreenPercentage 75"));
        let st = patch_rms_start("LocalVirtualFunction RmsApply()\nReturn Nothing\nEndOfScript", &list);
        assert!(st.contains("CheckFileExist(\"RMS_Lock_cvar_r_screenpercentage.txt\")") && st.contains("r.ScreenPercentage 75"));
        let ef = fov_rows_edit_file(FOV_ROWS, "FOV_SettingsRows", &list);
        assert_eq!(crate::cli::parse_json_docs(&ef).len(), 1);
        assert!(ef.contains("cvar_r_screenpercentage") && ef.contains("CVar_Section") && ef.contains("CVar_0"));
    }
}
