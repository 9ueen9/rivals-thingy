//! In-game Swapper page (channels "ig:*"): builds ONE mod out of pps (the mod loader), an extra features mod and our own in-game logic, keeps a library of skin swaps the mod
//! mounts at login (one pick per hero), and talks to the running game through two small text files: `RMS_Cmd.txt` (the app writes, the game reads once a second
//! and answers a live change of resolution or swap) and `RMS_Alive.txt` (the game writes, the app shows "running in game"). The held CVars of the F8 menu page (app_menu.rs) use
//! `RMS_Cvars.txt` / `RMS_CvarState.txt` the same way, read by the `RmsCvarLock` script every half second.
//! The in-game functions are Blueprint script written with rivals-cli's `asset assemble-script` (resources/ingame/*.txt): the loader's into pps's own `SIG_ModLoader`,
//! the F8 menu's into a widget of our own that sits in the game's UID panel.
use crate::cli::Cli;
use crate::conflicts::base_name;
use crate::extract::Event;
use crate::ingame_skins as skins;
use crate::install;
use crate::ipc::App;
use crate::json::V;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const F: &str = "ingame";
/// the one mod the page builds (pps + the extra mod + the in-game logic)
pub const MOD: &str = "RivalsSwapper_9999999_P";
const ASSET: &str = "/Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader";
/// The F8 menu, the CVar lock and the heartbeat live in a widget of our own: a copy of pps's art widget (an empty ScaleBox with an image, no logic), saved under our name.
/// It sits in the game's UID panel, which is on screen in the lobby and stays into a match, so the menu is there in both.
const ART_ASSET: &str = "/Game/Marvel/ProjectSigeon/UI/WBP_SigeonArt";
const MENU_ASSET: &str = "/Game/Marvel/RivalsMods/WBP_RmsMenu";
const MENU_CLASS: &str = "/Game/Marvel/RivalsMods/WBP_RmsMenu.WBP_RmsMenu_C";
/// what F8 shows on screen: a second copy of the art widget, made and removed by the hidden menu widget
const VIEW_ASSET: &str = "/Game/Marvel/RivalsMods/WBP_RmsView";
/// (name, type) of the variables the menu widget's scripts keep their state in
const MENU_VARS: [(&str, &str); 10] = [("RmsView", "Object</Script/UMG.UserWidget>"), ("RmsF8Down", "Bool"), ("RmsBtns", "Array<Object</Script/UMG.Button>>"), ("RmsActs", "Array<Str>"), ("RmsOn", "Bool"),
    ("RmsOrigPawn", "Object</Script/Engine.Actor>"), ("RmsOrigSkin", "Int"), ("RmsList", "Object</Script/UMG.ScrollBox>"), ("RmsScroll", "Float"), ("RmsTried", "Str")];
/// pps's copy of the UID panel (the menu widget goes on its root canvas) and the widget pps already has there: its Construct also starts the menu (rms_uidhook.txt)
const UID_ASSET: &str = "/Game/Marvel/UI/Blueprints/Login/WBP_UIDPanel";
const UID_TREE: &str = "/Game/Marvel/UI/Blueprints/Login/WBP_UIDPanel.WBP_UIDPanel_C:WidgetTree";
const SIGEON_ASSET: &str = "/Game/Marvel/ProjectSigeon/UI/WBP_Sigeon";
const HOOK: &str = include_str!("../resources/ingame/rms_uidhook.txt");
/// where the extra mod's own packages move to, under names that do not say what they do
const EXTRA_DIR: &str = "/Game/Marvel/RivalsMods/Extra";
/// (function, signature, text) written into the menu widget: in this order, since a later one calls an earlier one. `RmsHeroSkins` (the skin list, made at build) goes in before `RmsPicked`.
const BRAIN: [(&str, &str, &str); 19] = [
    ("RmsLog", "(Msg: Str)", include_str!("../resources/ingame/rms_log.txt")),
    ("RmsBeat", "()", include_str!("../resources/ingame/rms_beat.txt")),
    ("RmsCvarLock", "()", include_str!("../resources/ingame/rms_cvarlock.txt")),
    ("RmsAdd", "(Parent: Object</Script/UMG.PanelWidget>, Child: Object</Script/UMG.Widget>)", include_str!("../resources/ingame/rms_add.txt")),
    ("RmsMkText", "(Host: Object</Script/UMG.UserWidget>, Parent: Object</Script/UMG.PanelWidget>, Text: Str)", include_str!("../resources/ingame/rms_mktext.txt")),
    ("RmsMkBtn", "(Host: Object</Script/UMG.UserWidget>, Parent: Object</Script/UMG.PanelWidget>, Label: Str, Act: Str, On: Bool)", include_str!("../resources/ingame/rms_mkbtn.txt")),
    ("RmsFmt", "(V: Double) -> Out: Str", include_str!("../resources/ingame/rms_fmt.txt")),
    ("RmsCvEdit", "(Pos: Int, Mode: Str)", include_str!("../resources/ingame/rms_cvedit.txt")),
    ("RmsPicked", "(HeroID: Int) -> SkinId: Str", include_str!("../resources/ingame/rms_picked.txt")),
    ("RmsPickSave", "(HeroID: Int, Skin: Str)", include_str!("../resources/ingame/rms_picksave.txt")),
    ("RmsLive", "(Skin: Str)", include_str!("../resources/ingame/rms_live.txt")),
    ("RmsHold", "()", include_str!("../resources/ingame/rms_hold.txt")),
    ("RmsMenuBuild", "()", include_str!("../resources/ingame/rms_menubuild.txt")),
    ("RmsMenuClose", "()", include_str!("../resources/ingame/rms_menuclose.txt")),
    ("RmsMenuOpen", "()", include_str!("../resources/ingame/rms_menuopen.txt")),
    ("RmsMenuToggle", "()", include_str!("../resources/ingame/rms_menutoggle.txt")),
    ("RmsClick", "()", include_str!("../resources/ingame/rms_click.txt")),
    ("RmsMenuKeys", "()", include_str!("../resources/ingame/rms_menukeys.txt")),
    ("RmsBrainStart", "()", include_str!("../resources/ingame/rms_brainstart.txt")),
];
/// (function, signature, text) written into the loader: in this order, since a later one calls an earlier one
const SCRIPTS: [(&str, &str, &str); 6] = [
    ("RmsLibDir", "() -> Dir: Str", include_str!("../resources/ingame/rms_libdir.txt")),
    ("RmsApply", "()", include_str!("../resources/ingame/rms_apply.txt")),
    ("RmsSetRes", "(W: Int, H: Int, Mode: Int)", include_str!("../resources/ingame/rms_setres.txt")),
    ("RmsCvar", "(Cmd: Str)", include_str!("../resources/ingame/rms_cvar.txt")),
    ("RmsPoll", "()", include_str!("../resources/ingame/rms_poll.txt")),
    ("RmsStart", "()", include_str!("../resources/ingame/rms_start.txt")),
];
const MARKERS: [&str; 4] = ["RMS_Alive.txt", "RMS_Probe.txt", "RMS_Cmd.txt", "Sigeon_NativeKeys.txt"];

pub(crate) fn sget(s: &V, k: &str) -> String { s.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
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
/// the Construct text of pps's UID panel widget with our hook in front: the hook's `local` lines join the existing ones, its statements run before the rest.
/// Running it twice leaves the text as it is.
pub fn hook_construct(old: &str, hook: &str) -> Result<String, String> {
    let old = old.replace("\r\n", "\n"); if old.contains("RmsBrainStart") { return Ok(old); }
    let (mut locals, mut body) = (vec![], vec![]);
    for l in old.lines() { if l.starts_with("local ") { locals.push(l.to_string()); } else { body.push(l.to_string()); } }
    if !body.iter().any(|l| l.trim() == "EndOfScript") { return Err("pps's UID panel widget did not read as a script. Update the swapper or send the pps files.".into()); }
    let (mut hl, mut hb) = (vec![], vec![]);
    for l in hook.replace("\r\n", "\n").lines() { if l.starts_with("local ") { hl.push(l.to_string()); } else if !l.trim().is_empty() { hb.push(l.to_string()); } }
    let mut out = locals; out.extend(hl); out.extend(hb); out.extend(body); Ok(out.join("\n") + "\n")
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
pub(crate) fn data_dir(app: &App) -> Option<PathBuf> { let d = sget(&app.load_settings(), "igData"); if d.is_empty() { None } else { let p = PathBuf::from(d); if p.is_dir() { Some(p) } else { None } } }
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
pub(crate) fn age_secs(p: &Path) -> Option<i64> { fs::metadata(p).ok()?.modified().ok().and_then(|m| std::time::SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs() as i64) }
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
    let ours = name.eq_ignore_ascii_case(MOD); // the mod this page builds changes with every build
    if !ours { if let Some(c) = cache.lock().unwrap().get(&key) { return Ok(*c); } }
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

/// the swaps the game mounts at login, as `hero/mod.pak` paths (only those whose files are in the library)
fn pick_rels(app: &App, rs: &[Row], p: &[(String, String)]) -> Vec<String> { p.iter().filter_map(|(_, id)| rs.iter().find(|r| &r.id == id)).filter(|r| in_lib(app, r)).map(|r| r.rel()).collect() }
/// RMS_Picks.txt in the data folder: the library swaps the game mounts at login
fn write_picks(app: &App) -> Result<bool, String> {
    let Some(d) = data_dir(app) else { return Ok(false) };
    fs::write(d.join("RMS_Picks.txt"), picks_text(&pick_rels(app, &rows(app), &picks(app)))).map_err(|e| format!("Could not write RMS_Picks.txt: {e}"))?; Ok(true)
}
/// queue a command for the running game: (written, the game answered within the last seconds)
pub(crate) fn queue(app: &App, cmd: &str) -> Result<(bool, bool), String> {
    let Some(d) = data_dir(app) else { return Ok((false, false)) }; let f = d.join("RMS_Cmd.txt");
    let old = fs::read_to_string(&f).unwrap_or_default(); fs::write(&f, merge_cmd(&old, cmd)).map_err(|e| format!("Could not write RMS_Cmd.txt: {e}"))?;
    Ok((true, age_secs(&d.join("RMS_Alive.txt")).map_or(false, |a| a <= 6)))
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
        ("lib", V::obj_of(vec![("dir", V::s(&lib.to_string_lossy())), ("rows", V::Arr(rows_v)), ("cand", V::Arr(cand)), ("heroes", V::strs(&heroes)), ("picks", picks_v)])), ("res", res)]))
}

// ------------------------------------------------------------------ what goes into the mod besides the two copies
/// the extra mod's own packages (the ones under FOV/ in its container) as (old, new) package names with nothing in them saying what they do
pub fn generic_moves(files: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for f in files {
        let n = f.replace('\\', "/"); let low = n.to_ascii_lowercase(); if !(low.ends_with(".uasset") || low.ends_with(".umap")) { continue; }
        let inner = if let Some(i) = n.find("Content/FOV/") { &n[i + 12..] } else if let Some(r) = n.strip_prefix("FOV/") { r } else { continue };
        let inner = &inner[..inner.rfind('.').unwrap_or(inner.len())];
        let mut new = inner.replace("FOV_", "Extra_").replace("FOV", "").replace("Fov", "");
        if new.split('/').any(|p| p.is_empty()) || out.iter().any(|(_, t)| t.eq_ignore_ascii_case(&format!("{EXTRA_DIR}/{new}"))) { new = inner.to_string(); }
        out.push((format!("/Game/FOV/{inner}"), format!("{EXTRA_DIR}/{new}")));
    }
    out
}
/// gives the extra mod's files generic names, one `mods move` each: a file the Toolkit cannot repoint the users of keeps its
/// name without holding the others back (each move is written all at once or not at all)
fn rename_extra(app: &App, cli: &Cli) {
    let res = cli.run(&["mods", "files", MOD], true);
    let files: Vec<String> = res.docs.iter().find_map(|d| d.get("container")).map(|c| c.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default();
    let moves = generic_moves(&files); if moves.is_empty() { return; }
    let mut kept: Vec<(&str, String)> = vec![];
    for (old, new) in &moves {
        let spec = format!("{old}={new}");
        if let Err(e) = run(cli, &["mods", "move", MOD, "--package", &spec, "--allow-unchecked"]) { kept.push((old.rsplit('/').next().unwrap_or(old), e)); }
    }
    let done = moves.len() - kept.len();
    if kept.is_empty() { log(app, &format!("Gave the extra mod's {done} files generic names"), "ok"); return; }
    log(app, &format!("Gave {done} of the extra mod's {} files generic names", moves.len()), if done > 0 { "ok" } else { "warn" });
    for (name, e) in &kept {
        // the known refusal: a game screen holds an object of this file's class, which the tool cannot re-read under the new name
        let why = if e.contains("following it failed") { "a game screen that uses it could not be repointed safely, so it works as before".to_string() } else { e.clone() };
        log(app, &format!("The file that would be {} keeps its original name: {why}", generic_name(name)), "warn");
    }
}
/// a file of the extra mod, named in the log without its old prefix
fn generic_name(file: &str) -> String { file.replace("FOV_", "Extra_").replace("FOV", "").replace("Fov", "") }
/// the names the Skin Swap page knows, as (hero id -> name, skin id -> name): the newest list on top of the bundled one
fn id_names(app: &App) -> (HashMap<String, String>, HashMap<String, String>) {
    let (mut heroes, mut names) = (HashMap::new(), HashMap::new());
    for f in [app.engine_dir().join("hero_id.txt").to_string_lossy().to_string(), crate::app_swapper::active_ids(app).0] {
        if let Ok(h) = crate::swap::read_heroes(&f) { heroes.extend(h); }
        if let Ok(n) = crate::swap::read_names(&f) { names.extend(n); }
    }
    (heroes, names)
}
/// the F8 menu's skins: the ones the game has a body file for (its skin table, then the name list, when the files cannot be listed), their names from the name list
fn hero_skins(app: &App, cli: &Cli) -> Result<Vec<(String, String)>, String> {
    let (heroes, names) = id_names(app);
    let r = cli.run(&["asset", "list", "game", "--filter", "_ChildBP"], true);
    let mut ids = BTreeSet::new(); for d in &r.docs { if let V::Arr(a) = d { skins::body_ids(a.iter().filter_map(|x| x.str()), &mut ids); } }
    if ids.len() >= skins::TABLE_MIN {
        log(app, &format!("The game has a skin file for {} skins", ids.len()), "ok");
        ids.extend(names.keys().filter(|k| k.starts_with("1011")).cloned());      // the Hulk changes by his meshes, not by a skin file
    } else {
        let listed = if r.error.is_empty() { format!("it showed only {}", ids.len()) } else { r.error.clone() };
        log(app, &format!("The game's skin files could not be listed ({listed}): some skins in the menu may not work"), "warn");
        let r = cli.run(&["asset", "table", skins::TABLE, "--from", "game"], true);
        ids = BTreeSet::new(); for d in &r.docs { skins::skin_ids_in(d, &mut ids); }
        if ids.len() >= skins::TABLE_MIN { log(app, &format!("Read the game's skin table: {} skins", ids.len()), "ok"); }
        else {
            let why = if r.error.is_empty() { format!("it named only {} skins", ids.len()) } else { r.error.clone() };
            log(app, &format!("The game's skin table was not used ({why}): the menu lists the skins the app's name list has", ), "warn");
            ids = names.keys().cloned().collect();
        }
    }
    let lists = skins::lists(&ids, &heroes, &names);
    if lists.is_empty() { return Err("No skins to list: neither the game's skin table nor the app's name list gave any.".into()); }
    Ok(lists)
}
/// how many slots the UID panel's root canvas holds, from `asset dump`
pub fn root_slot_count(dump: &str) -> Option<usize> {
    let mut lines = dump.lines(); lines.find(|l| l.contains(" CanvasPanel_0 (CanvasPanel)"))?;
    lines.take_while(|l| !l.trim().is_empty()).find_map(|l| l.trim().strip_prefix("Slots: [")?.trim_end_matches(']').parse().ok())
}
/// Puts the menu widget into pps's copy of the UID panel, so it is alive wherever that panel is (lobby and match). It is never seen: F8 opens a window of its own.
fn inject_menu(app: &App, cli: &Cli, dir: &Path) -> Result<(), String> {
    const OTHER: &str = "This pps's UID panel is not the one the menu was written for. Update the swapper or send the pps files.";
    let info = cli.run(&["asset", "info", UID_ASSET, "--from", MOD], true);
    let Some(exports) = info.docs.iter().find_map(|d| d.get("exports")) else { return Err(if info.error.is_empty() { OTHER.into() } else { format!("Reading the UID panel: {}", info.error) }) };
    let index = |name: &str| exports.arr().iter().find(|x| sget(x, "object_name") == name).and_then(|x| x.get("index")).and_then(|x| x.int());
    let (Some(tree), Some(template)) = (index("WidgetTree"), index("CanvasPanelSlot_0")) else { return Err(OTHER.into()) };
    let dump = run(cli, &["asset", "dump", UID_ASSET, "--from", MOD]).map_err(|e| format!("Reading the UID panel: {e}"))?;
    if root_slot_count(&dump) != Some(2) { return Err(OTHER.into()); }
    let apply = |file: &str, edits: V| -> Result<(), String> {
        let f = dir.join(file); fs::write(&f, V::obj_of(vec![("asset", V::s(UID_ASSET)), ("from", V::s(MOD)), ("into", V::s(MOD)), ("edits", edits)]).dump()).map_err(|e| e.to_string())?;
        run(cli, &["asset", "apply", &f.to_string_lossy(), "--allow-unchecked"]).map(|_| ())
    };
    let panel = format!("{UID_TREE}:CanvasPanel_0"); let slot = format!("{panel}:CanvasPanelSlot_Rms"); let widget = format!("{UID_TREE}:RmsMenu");
    let set = |export: &str, path: &str, text: &str| V::obj_of(vec![("export", V::s(export)), ("path", V::s(path)), ("op", V::s("set")), ("text", V::s(text))]);
    let one = |k: &str, v: V| V::obj_of(vec![(k, V::Arr(vec![v]))]);
    apply("uid-slot.json", one("duplicate_exports", V::obj_of(vec![("export", V::Int(template)), ("name", V::s("CanvasPanelSlot_Rms"))]))).map_err(|e| format!("Adding the menu's slot to the UID panel: {e}"))?;
    apply("uid-widget.json", one("add_exports", V::obj_of(vec![("class", V::s(MENU_CLASS)), ("outer", V::Int(tree)), ("name", V::s("RmsMenu"))]))).map_err(|e| format!("Adding the menu to the UID panel: {e}"))?;
    let mut paths = vec![set(&slot, "Content", &widget)];
    for (k, v) in [("Offsets.Left", "0"), ("Offsets.Top", "0"), ("Offsets.Right", "0"), ("Offsets.Bottom", "0"), ("Anchors.Minimum.X", "0"), ("Anchors.Minimum.Y", "0"), ("Anchors.Maximum.X", "1"),
                   ("Anchors.Maximum.Y", "1"), ("Alignment.X", "0"), ("Alignment.Y", "0")] { paths.push(set(&slot, &format!("LayoutData.{k}"), v)); }
    paths.push(set(&slot, "bAutoSize", "false"));
    paths.push(V::obj_of(vec![("export", V::s(&panel)), ("path", V::s("Slots")), ("op", V::s("insert"))]));
    paths.push(set(&panel, "Slots[2]", &slot));
    apply("uid-layout.json", V::obj_of(vec![("paths", V::Arr(paths))])).map_err(|e| format!("Placing the menu in the UID panel: {e}"))?;
    log(app, "Put the F8 menu into the UID panel", "ok");
    // pps's own widget in that panel starts the menu when the panel is made
    let old = run(cli, &["asset", "script", SIGEON_ASSET, "--export", "Construct", "--as-text", "--from", MOD]).map_err(|e| format!("Reading pps's UID panel widget: {e}"))?;
    let f = dir.join("UidHook.txt"); fs::write(&f, hook_construct(&old, HOOK)?).map_err(|e| e.to_string())?;
    run(cli, &["asset", "assemble-script", SIGEON_ASSET, "--export", "Construct", "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("Starting the menu from the UID panel: {e}"))?;
    log(app, "The menu and the CVar lock start with the UID panel, in the lobby and in a match", "ok");
    Ok(())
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
    log(app, &format!("Building {MOD} from {pps}{}", if fov.is_empty() { "" } else { " and your extra features mod" }), "");
    let mut listed = (0usize, 0usize);
    let originals: Vec<(String, bool)> = [pps.clone(), fov.clone()].into_iter().filter(|n| !n.is_empty()).map(|n| { let on = inst.iter().find(|i| i.name.eq_ignore_ascii_case(&n)).map_or(false, |i| i.enabled); (n, on) }).collect();
    let mut off: Vec<String> = vec![];
    let result = (|| -> Result<(), String> {
        run(&cli, &["mods", "copy", &pps, "--to", MOD, "--overwrite"]).map_err(|e| format!("{pps}: {e}"))?; log(app, &format!("Copied {pps}"), "ok");
        if !fov.is_empty() { run(&cli, &["mods", "copy", &fov, "--into", MOD]).map_err(|e| format!("{fov}: {e}"))?; log(app, "Added your extra features mod", "ok"); }
        // the originals go off first: with two copies switched on, the tool cannot tell which one to edit
        for (n, on) in &originals { if *on { run(&cli, &["mods", "disable", n]).map_err(|e| format!("Could not switch {n} off: {e}"))?; off.push(n.clone()); } }
        if !fov.is_empty() { rename_extra(app, &cli); }
        run(&cli, &["asset", "save-as", ART_ASSET, "--to", MENU_ASSET, "--from", MOD, "--into", MOD]).map_err(|e| format!("Making the menu widget: {e}"))?;
        for (n, t) in MENU_VARS.iter() {
            run(&cli, &["asset", "add-variable", MENU_ASSET, "--name", n, "--type", t, "--into", MOD]).map_err(|e| format!("Adding {n} to the menu widget: {e}"))?;
        }
        run(&cli, &["asset", "save-as", ART_ASSET, "--to", VIEW_ASSET, "--from", MOD, "--into", MOD]).map_err(|e| format!("Making the menu window: {e}"))?;
        log(app, "Made the menu widget and its window", "ok");
        let lists = hero_skins(app, &cli)?; listed = (lists.iter().map(|(_, l)| l.matches('|').count()).sum(), lists.len());
        let made = skins::script(&lists);
        let mut brain: Vec<(&str, &str, &str)> = BRAIN.to_vec();
        let at = brain.iter().position(|b| b.0 == "RmsPicked").unwrap_or(0); brain.insert(at, ("RmsHeroSkins", "(HeroID: Int) -> List: Str", &made));
        for (name, sig, text) in brain {
            if app.was_cancelled(F) { return Err("Stopped.".into()); }
            let f = dir.join(format!("{name}.txt")); fs::write(&f, text.replace("\r\n", "\n")).map_err(|e| e.to_string())?;
            run(&cli, &["asset", "assemble-script", MENU_ASSET, "--new-function", name, "--signature", sig, "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("{name}: {e}"))?; log(app, &format!("Wrote {name} (menu widget)"), "ok");
        }
        for (name, sig, text) in SCRIPTS.iter() {
            if app.was_cancelled(F) { return Err("Stopped.".into()); }
            let f = dir.join(format!("{name}.txt")); fs::write(&f, text.replace("\r\n", "\n")).map_err(|e| e.to_string())?;
            run(&cli, &["asset", "assemble-script", ASSET, "--new-function", name, "--signature", sig, "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("{name}: {e}"))?; log(app, &format!("Wrote {name}"), "ok");
        }
        let text = run(&cli, &["asset", "script", ASSET, "--export", "MountMods", "--as-text", "--from", MOD]).map_err(|e| format!("Reading MountMods: {e}"))?;
        let f = dir.join("MountMods.txt"); fs::write(&f, patch_mountmods(&text)?).map_err(|e| e.to_string())?;
        run(&cli, &["asset", "assemble-script", ASSET, "--export", "MountMods", "--text-file", &f.to_string_lossy(), "--into", MOD, "--allow-unchecked"]).map_err(|e| format!("MountMods: {e}"))?; log(app, "MountMods starts the swapper after pps has loaded the mods", "ok");
        inject_menu(app, &cli, &dir)?;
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
    let _ = write_picks(app); log(app, &format!("The F8 menu lists {} skins of {} heroes", listed.0, listed.1), "dim");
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
    save_rows(app, &rs); let _ = write_picks(app); let mut o = state(app)?; if let V::Obj(m) = &mut o { m.push(("added".into(), V::strs(&added))); m.push(("skipped".into(), V::strs(&skipped))); } Ok(o)
}
fn lib_remove(app: &App, id: &str) -> Result<V, String> {
    let mut rs = rows(app); let Some(i) = rs.iter().position(|r| r.id == id) else { return state(app) }; let r = rs.remove(i); let mut p = picks(app);
    let was = p.iter().any(|(_, x)| *x == r.id); p.retain(|(_, x)| *x != r.id); save_picks(app, &p); save_rows(app, &rs);
    if was { let _ = queue(app, &format!("unmount,{}", r.rel())); }
    let d = r.dir(&lib_root(app)); for e in ["pak", "utoc", "ucas"] { let _ = fs::remove_file(d.join(format!("{}.{e}", r.name))); } let _ = fs::remove_dir(&d); let _ = write_picks(app);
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

// ------------------------------------------------------------------ the game on the other end
/// { path? } the folder the mod writes its files to: found by looking for them, or chosen
fn find(app: &App, a: &V) -> Result<V, String> {
    let given = sget(a, "path");
    let dir = if !given.is_empty() { Some(PathBuf::from(given)) } else if a.get("choose").map_or(false, |x| x.truthy()) {
        let r = app.dialog("folder", &V::obj_of(vec![("title", V::s("Choose the folder that holds RMS_Alive.txt (or Sigeon_NativeKeys.txt)"))])); let p = strs_of(r.get("paths")); if r.get("canceled").map_or(false, |x| x.truthy()) || p.is_empty() { return Ok(V::obj_of(vec![("canceled", V::Bool(true))])); } Some(PathBuf::from(&p[0]))
    } else { find_data(app) };
    let Some(d) = dir.filter(|d| d.is_dir()) else { return Err("The mod has not written anything yet. Start Marvel Rivals, log in, wait for \"Mods successfully loaded\", then press Find again.".into()) };
    app.save_settings(&V::obj_of(vec![("igData", V::s(&d.to_string_lossy()))])); let _ = write_picks(app); crate::app_menu::sync_file(app); state(app)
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
        "ig:res" => res(app, &a0),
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
    #[test] fn the_hook_goes_in_front_of_the_uid_panel_widgets_script() {
        let old = "LocalFinalFunction /Game/Marvel/ProjectSigeon/UI/WBP_Sigeon.WBP_Sigeon_C:ExecuteUbergraph_WBP_Sigeon(799)\nReturn Nothing\nEndOfScript\n";
        let t = hook_construct(old, HOOK).unwrap(); let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].starts_with("local Rms") && lines.iter().filter(|l| l.starts_with("local ")).count() == 8, "its locals come first");
        let at = |k: &str| lines.iter().position(|l| l.contains(k)).unwrap();
        assert!(at("RmsBrainStart") < at("ExecuteUbergraph_WBP_Sigeon(799)") && at("GetAllWidgetsOfClass") < at("RmsBrainStart"));
        assert!(t.contains(MENU_CLASS), "it looks for the menu widget's class");
        assert!(t.trim_end().ends_with("EndOfScript") && t.contains("@RmsHookDone:"));
        assert_eq!(hook_construct(&t, HOOK).unwrap().trim_end(), t.trim_end(), "twice is the same as once");
        let with_locals = "local X: Int\nLetBool LocalVariable(X) = True\nReturn Nothing\nEndOfScript\n"; let t2 = hook_construct(with_locals, HOOK).unwrap();
        assert!(t2.lines().take(9).all(|l| l.starts_with("local ")), "the old locals stay with the new ones above all statements");
        assert!(hook_construct("nothing here", HOOK).is_err());
    }
    #[test] fn the_extra_mods_files_get_names_that_say_nothing() {
        let files: Vec<String> = ["Marvel/Content/FOV/WBP_FOVHeroSelectBootstrap.uasset", "Marvel/Content/FOV/WBP_FOVHeroSelectBootstrap.uexp", "FOV/Settings/FOV_SettingsRows.uasset", "Marvel/Content/FOV/BP_FovSaveData.uasset", "Marvel/Content/Marvel/UI/x.uasset"].iter().map(|s| s.to_string()).collect();
        assert_eq!(generic_moves(&files), vec![
            ("/Game/FOV/WBP_FOVHeroSelectBootstrap".to_string(), "/Game/Marvel/RivalsMods/Extra/WBP_HeroSelectBootstrap".to_string()),
            ("/Game/FOV/Settings/FOV_SettingsRows".to_string(), "/Game/Marvel/RivalsMods/Extra/Settings/Extra_SettingsRows".to_string()),
            ("/Game/FOV/BP_FovSaveData".to_string(), "/Game/Marvel/RivalsMods/Extra/BP_SaveData".to_string())]);
    }
    #[test] fn the_uid_panels_slots_are_counted() {
        assert_eq!(root_slot_count("[0] CanvasPanel_0 (CanvasPanel)  ok\n    Slots: [2]\n      [0] /Game/a\n      [1] /Game/b\n    RenderOpacity: 0.7\n\n[1] CanvasPanel_529 (CanvasPanel)  ok\n    Slots: [1]\n"), Some(2));
        assert_eq!(root_slot_count("[1] CanvasPanel_529 (CanvasPanel)  ok\n    Slots: [1]\n"), None);
    }
    #[test] fn the_menu_widget_has_every_script_its_calls_need() {
        let mut names: Vec<&str> = BRAIN.iter().map(|b| b.0).collect(); names.insert(names.iter().position(|n| *n == "RmsPicked").unwrap(), "RmsHeroSkins");      // made at build
        for (n, sig, t) in BRAIN.iter() {
            let i = names.iter().position(|x| x == n).unwrap();
            assert!(sig.starts_with('(') && t.contains("Return Nothing") && t.trim_end().ends_with("EndOfScript"), "{n}");
            for l in t.lines() { for w in l.split("LocalVirtualFunction ").skip(1) { let f = w.split('(').next().unwrap_or("");
                assert!(names.iter().position(|x| *x == f).map_or(false, |at| at < i || f == *n), "{n} calls {f}, which is not written before it"); } }
            for w in t.split("InstanceVariable(").skip(1) { let v = w.split(|c: char| c == ')' || c == ' ').next().unwrap_or(""); if v.starts_with("Rms") { assert!(MENU_VARS.iter().any(|x| x.0 == v), "{n} uses {v}"); } }
            assert!(!t.contains("LoggerRef"), "{n}: the widget has no logger, it writes RMS_MenuLog.txt");
        }
        assert_eq!(BRAIN.last().unwrap().0, "RmsBrainStart"); let b = |n: &str| BRAIN.iter().find(|x| x.0 == n).unwrap().2;
        assert!(["RmsMenuKeys", "RmsCvarLock", "RmsBeat", "RmsHold"].iter().all(|f| b("RmsBrainStart").contains(&format!("\"{f}\""))), "four timers");
        assert!(b("RmsBeat").contains("RMS_Alive.txt"));
        assert!(b("RmsCvarLock").contains("RMS_Cvars.txt") && b("RmsCvarLock").contains("RMS_CvarState.txt") && b("RmsCvarLock").contains("GetConsoleVariableFloatValue") && b("RmsCvarLock").contains("ExecuteConsoleCommand"));
        assert!(b("RmsMenuKeys").contains("IsInputKeyDown") && b("RmsMenuKeys").contains("'F8'"));
        let view = format!("{VIEW_ASSET}.WBP_RmsView_C");
        assert!(b("RmsMenuOpen").contains(&view) && b("RmsMenuOpen").contains("WidgetBlueprintLibrary:Create(") && b("RmsMenuOpen").contains("AddToViewport("), "F8 puts a window on screen");
        assert!(b("RmsMenuClose").contains(&view) && b("RmsMenuClose").contains("RemoveFromParent()") && b("RmsMenuToggle").contains(&view) && b("RmsMenuToggle").contains("RMS_F8.txt"), "one press is handled once, and open means the window is on screen");
        assert!(b("RmsMenuBuild").contains("LocalVariable(View)->InstanceVariable(WidgetTree"), "drawn into the window");
        assert!(b("RmsMenuBuild").contains("RmsHeroSkins(") && b("RmsMenuBuild").contains("RmsPicked(") && b("RmsMenuBuild").contains("RMS_Cvars.txt") && b("RmsCvEdit").contains("RMS_Cvars.txt"));
        assert!(b("RmsPicked").contains("RMS_Skins.txt") && b("RmsPickSave").contains("RMS_Skins.txt"), "the pick is remembered in the data folder");
        for f in ["K2_GetPawn", "InstanceVariable(SkinID in /Script/Marvel.MarvelBaseCharacter)", "GetHeroSkinIDPriorityArray", "MarvelSetMeshSkinID", "MarvelSetSkinIDPriorityArray", "GetAttachedActors",
                  "LoadAsset_Blocking", "GetSkeleton()", "SetSkeletalMeshAsset", "SetMaterial(0"] { assert!(b("RmsLive").contains(f), "a pick changes the character: {f}"); }
        for f in ["LoadClassAsset_Blocking", "UpdateChildActor(", "GetAttachedActors", "K2_AttachToComponent", "RmsTried"] { assert!(b("RmsLive").contains(f), "the skin file goes on, and what was held is hung back: {f}"); }
        assert!(b("RmsHold").contains("RmsPicked(") && b("RmsHold").contains("RmsLive(") && b("RmsClick").contains("RmsPickSave(") && b("RmsClick").contains("RmsHold()"), "a click and a new spawn go the same way");
        assert!(!SCRIPTS.iter().any(|s| s.2.contains("RmsBrainStart") || s.0 == "RmsCvarLock"), "the menu is started by the UID panel, not by the lobby's loader");
    }
    #[test] fn every_in_game_script_is_there() {
        assert_eq!(SCRIPTS.len(), 6); for (n, sig, t) in SCRIPTS.iter() { assert!(sig.starts_with('('), "{n}"); assert!(t.contains("Return Nothing") && t.trim_end().ends_with("EndOfScript"), "{n}"); }
        assert!(SCRIPTS[5].2.contains("RmsApply") && SCRIPTS[4].2.contains("RmsSetRes") && SCRIPTS[4].2.contains("RmsCvar") && SCRIPTS[4].2.contains("RmsLibDir"), "later scripts call earlier ones");
        assert!(SCRIPTS[3].2.contains("ExecuteConsoleCommand"));
        assert!(SCRIPTS[5].2.contains("\"RmsPoll\""), "RmsStart starts the poll timer");
    }
}
