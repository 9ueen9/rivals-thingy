//! The app's own side of the UI <-> core wire (port of core.js + the shared handlers of main.js). The UI calls `window.api.x()`; the shim turns that into
//! `handle("<channel>", "<json array of arguments>")` and gets JSON text back, the same channels the Electron app used (see app/preload.js).
//! A handler that fails answers `{"error": "..."}` like the Electron one, so the pages show the message. Channels not ported yet answer "not ported yet: <channel>".
use crate::cli::{self, Cli};
use crate::conflicts as cf;
use crate::extract;
use crate::json::{self, V};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use std::collections::{HashMap, HashSet};

/// Where things live. Portable layout: `<exe folder>/{ui, tools, engine}`; `app_dir` is the UI folder (tools are looked up next to it, like Electron's app/../tools).
#[derive(Clone, Debug)]
pub struct Paths { pub data_dir: PathBuf, pub app_data: PathBuf, pub app_dir: PathBuf, pub exe_dir: PathBuf, pub resources: Option<PathBuf>, pub version: String }

pub const PAGES: [(&str, &str, bool); 10] = [("swapper", "Skin Swap", false), ("noimpact", "No Impact", false), ("noshake", "No Shake", false), ("hitmarker", "Hitmarker", false), ("display", "Display", false), ("ingame", "In-game", false), ("fmenu", "F8 menu", false), ("cvars", "CVars", false), ("conflicts", "Conflicts", false), ("settings", "Settings", true)];
const KNOWN_GAME_DIRS: [&str; 7] = ["C:\\Program Files (x86)\\Steam\\steamapps\\common\\MarvelRivals", "C:\\Program Files\\Steam\\steamapps\\common\\MarvelRivals", "D:\\SteamLibrary\\steamapps\\common\\MarvelRivals", "E:\\SteamLibrary\\steamapps\\common\\MarvelRivals", "D:\\Steam\\steamapps\\common\\MarvelRivals", "C:\\Program Files\\Epic Games\\MarvelRivals", "D:\\Epic Games\\MarvelRivals"];
const PINNED_BUILD: &str = "4042190";

pub fn defaults() -> V {
    let s = |x: &str| V::s(x); let o = |v: Vec<(&str, V)>| V::obj_of(v);
    V::obj_of(vec![
        ("accent", s("#ffffff")), ("theme", s("default")), ("zoom", V::Int(1)), ("logOpen", V::Bool(true)), ("logHeight", V::Int(188)), ("tab", s("swapper")),
        ("speed", s("balanced")), ("cfAfterBuild", V::Bool(false)), ("cliDir", s("")), ("gameRoot", s("")), ("usmap", s("")),
        ("keepBackup", V::Bool(true)), ("backupDir", s("")), ("verify", V::Bool(true)), ("obfuscate", V::Bool(true)), ("refraction", V::Bool(false)),
        ("ids", s("")), ("autoUpdateIds", V::Bool(true)), ("outDir", s("")), ("pythonPath", s("")), ("hero", s("")), ("skin", s("")), ("target", s("001")), ("sfx", s("same")), ("swOtherSkin", V::Bool(false)), ("testBuild", V::Bool(false)), ("swPrefix", s("")), ("usmapNewest", V::Bool(false)),
        ("source", s("game")), ("vanilla", s("")), ("install", V::Bool(true)), ("keepLoose", V::Bool(false)),
        ("modName", s("zNoImpact_9999999_P")), ("keywords", V::strs(&["Hit"])), ("nonAbility", V::strs(&["MVP", "Chronovium", "Lobby", "Emote", "Activity", "GameMode"])), ("navOpen", o(vec![("heroes", V::Bool(true)), ("unnamed", V::Bool(true)), ("other", V::Bool(true))])),
        ("nsModName", s("zzNoShake_9999999_P")), ("nsAutoRun", V::Bool(false)), ("nsAutoSfx", V::Bool(true)), ("nsSfxCheck", V::Bool(true)), ("heroW", V::Int(0)), ("rightW", V::Int(0)), ("niEnabled", V::Bool(false)), ("pagesOff", V::Null), ("pagesOrder", V::Null), ("swSeen", V::Null), ("nsSeen", V::Null), ("swAuto", V::Bool(false)), ("niAuto", V::Bool(false)), ("niOther", V::Bool(false)), ("hmAuto", V::Bool(false)), ("nsHeroes", V::strs(&["1059", "1041", "1057", "1031", "1055"])), ("nsOff", V::Arr(vec![])), ("nsHeroOff", V::Arr(vec![])), ("nsInterp", V::Bool(true)), ("nsKeepOpen", V::Bool(false)), ("nsInterpZero", V::Arr(vec![])), ("nsInterpHeroZero", V::Arr(vec![])),
        ("swMvpName", s("zMvpScenes_9999999_P")), ("hmInstall", V::Bool(true)),
    ])
}
fn set(o: &mut V, k: &str, v: V) { if let V::Obj(m) = o { if let Some(e) = m.iter_mut().find(|(a, _)| a == k) { e.1 = v } else { m.push((k.to_string(), v)) } } }
fn exists(p: &Path) -> bool { p.exists() }
/// path.join()'s tidy-up: "a/b/../c" -> "a/c" (no disk access)
pub fn lex(p: PathBuf) -> PathBuf {
    use std::path::Component::*; let mut o = PathBuf::new();
    for c in p.components() { match c { CurDir => {} ParentDir => { if !o.pop() { o.push(".."); } } c => o.push(c.as_os_str()) } } o
}
fn sstr(v: &V, k: &str) -> String { v.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }

// ---------------------------------------------------------------- .usmap file names (lib/usmap.js)
/// build number in a file name: 5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap -> 4042190 (0 when there is none); /(?:^|[^0-9])5\.3\.2-?(\d{6,8})/
pub fn build_of(name: &str) -> u64 {
    let b = name.as_bytes(); let pat = b"5.3.2";
    for i in 0..b.len() {
        if !b[i..].starts_with(pat) { continue; }
        if i > 0 && b[i - 1].is_ascii_digit() { continue; }
        let mut j = i + pat.len(); if b.get(j) == Some(&b'-') { j += 1; }
        let k = j; while j < b.len() && j - k < 8 && b[j].is_ascii_digit() { j += 1; }
        if j - k >= 6 { return name[k..j].parse().unwrap_or(0); }
        // `-?` is optional: when the dash was taken but too few digits follow, the engine retries without the dash (then a digit must follow directly, which "-" is not)
    }
    0
}
/// the newest of a list of file names: highest build, a plain one before a "+PY" copy of the same build, never a "PY_" file
pub fn newest(names: &[String], skip: &std::collections::HashSet<String>) -> String {
    let mut ok: Vec<&String> = names.iter().filter(|n| n.to_lowercase().ends_with(".usmap") && !n.to_lowercase().starts_with("py_") && build_of(n) != 0 && !skip.contains(*n)).collect();
    ok.sort_by(|a, b| build_of(b).cmp(&build_of(a)).then((a.to_lowercase().contains("+py") as u8).cmp(&(b.to_lowercase().contains("+py") as u8))).then(a.cmp(b)));
    ok.first().map(|s| s.to_string()).unwrap_or_default()
}
pub fn newest_name_in(dir: &Path, skip: &std::collections::HashSet<String>) -> String {
    let Ok(rd) = fs::read_dir(dir) else { return String::new() };
    let names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); newest(&names, skip)
}
fn newest_in(dir: &Path, skip: &std::collections::HashSet<String>) -> String {
    let Ok(rd) = fs::read_dir(dir) else { return String::new() };
    let names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); let n = newest(&names, skip);
    if n.is_empty() { String::new() } else { dir.join(n).to_string_lossy().to_string() }
}

/// JS-compatible number of CPUs
pub fn cpus() -> usize { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) }
pub fn job_limit(speed: &str) -> usize {
    let n = cpus().max(2); let by_cpu = match speed { "light" => 1, "fast" => 8.min(3.max(n / 2)), _ => 4.min(2.max(n / 4)) };
    match total_ram() { Some(b) => by_cpu.min(((b / (3u64 << 30)) as usize).max(1)), None => by_cpu }      // about one job per 3 GB of RAM, so a small PC is never pushed into swapping
}
#[cfg(windows)] fn total_ram() -> Option<u64> {
    #[repr(C)] struct Ms { len: u32, load: u32, total: u64, avail: u64, tp: u64, ap: u64, tv: u64, av: u64, ext: u64 }
    extern "system" { fn GlobalMemoryStatusEx(b: *mut Ms) -> i32; }
    let mut m = Ms { len: std::mem::size_of::<Ms>() as u32, load: 0, total: 0, avail: 0, tp: 0, ap: 0, tv: 0, av: 0, ext: 0 };
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { Some(m.total) } else { None }
}
#[cfg(not(windows))] fn total_ram() -> Option<u64> { let t = fs::read_to_string("/proc/meminfo").ok()?; let l = t.lines().find(|l| l.starts_with("MemTotal:"))?; Some(l.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024) }

pub struct App { pub paths: Paths, tools_dir_: PathBuf, engine_dir_: PathBuf, pub emit: Arc<dyn Fn(&str, &str) + Send + Sync>, tab: Mutex<String>, side: Mutex<i64>, cli_ver: Mutex<std::collections::HashMap<String, String>>, lock: Mutex<Lock>, clis: Mutex<HashMap<String, Arc<Cli>>>, cancelled: Mutex<HashSet<String>>, pub me: Mutex<Weak<App>>, serial_gate: Mutex<()>, dialogs: Mutex<Option<DialogFn>>, pub game: Mutex<crate::launcher::GameState> }

/// what the shell gives the core to ask the person for a file or folder: (kind: "open" | "folder" | "save", options) -> { canceled, paths }
pub type DialogFn = Arc<dyn Fn(&str, &V) -> V + Send + Sync>;

/// who holds the one-task-at-a-time lock (two tools must not write ~mods or read the game together)
#[derive(Default)]
struct Lock { by: String, kind: String, at: Option<std::time::Instant> }
fn label(f: &str) -> &str { match f { "swapper" => "Skin Swap", "noimpact" => "No Impact", "noshake" => "No Shake", "hitmarker" => "Hitmarker", "ingame" => "In-game", "fmenu" => "F8 menu", "cvars" => "CVars", "shell" | "conflicts" => "the conflict check", o => o } }
/// 1h 2m 3s / 2m 3s / 3s
pub fn fmt_dur(ms: u128) -> String { let t = (ms as f64 / 1000.0).round() as u64; let (h, m, s) = (t / 3600, t % 3600 / 60, t % 60); if h > 0 { format!("{h}h {m}m {s}s") } else if m > 0 { format!("{m}m {s}s") } else { format!("{s}s") } }

impl App {
    pub fn new(paths: Paths, emit: Arc<dyn Fn(&str, &str) + Send + Sync>) -> App { let mut a = App { tools_dir_: PathBuf::new(), engine_dir_: PathBuf::new(), paths, emit, tab: Mutex::new(String::new()), side: Mutex::new(208), cli_ver: Mutex::new(Default::default()), lock: Mutex::new(Lock::default()), clis: Mutex::new(HashMap::new()), cancelled: Mutex::new(HashSet::new()), me: Mutex::new(Weak::new()), serial_gate: Mutex::new(()), dialogs: Mutex::new(None), game: Mutex::new(Default::default()) }; a.tools_dir_ = a.find_tools_dir(); a.engine_dir_ = a.find_engine_dir(); a.apply_speed(); a }
    /// the app as a shared handle (what the Tauri shell holds): lets a finished build start the follow-up check by itself
    pub fn new_arc(paths: Paths, emit: Arc<dyn Fn(&str, &str) + Send + Sync>) -> Arc<App> { let a = Arc::new(App::new(paths, emit)); *a.me.lock().unwrap() = Arc::downgrade(&a); a }
    pub fn user_dir(&self) -> &Path { &self.paths.data_dir }
    fn settings_file(&self) -> PathBuf { self.paths.data_dir.join("settings.json") }
    pub fn crash_log(&self, msg: &str) { let _ = fs::create_dir_all(&self.paths.data_dir); if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.paths.data_dir.join("crash.log")) { use std::io::Write; let _ = writeln!(f, "{} {}", extract::iso_now(), msg); } }
    pub fn read_json(&self, f: &Path) -> V { fs::read_to_string(f).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(V::Null) }
    pub fn write_json(&self, f: &Path, v: &V) { if let Some(d) = f.parent() { let _ = fs::create_dir_all(d); } if let Err(e) = fs::write(f, v.pretty()) { self.crash_log(&format!("write {} {e}", f.display())); } }

    pub fn load_settings(&self) -> V {
        let mut s = defaults(); if let V::Obj(m) = self.read_json(&self.settings_file()) { for (k, v) in m { set(&mut s, &k, v); } } s
    }
    pub fn save_settings(&self, patch: &V) -> V {
        let mut s = self.load_settings(); for (k, v) in patch.obj() { set(&mut s, k, v.clone()); }
        self.write_json(&self.settings_file(), &s); if patch.get("speed").is_some() { self.apply_speed_of(&s); } s
    }
    fn apply_speed_of(&self, s: &V) { let sp = sstr(s, "speed"); cli::set_limits(Some(job_limit(&sp)), Some(sp != "fast")); }
    pub fn apply_speed(&self) { let s = self.load_settings(); self.apply_speed_of(&s); }

    // ------------------------------------------------------------ rivals-cli environment
    /// like TOOLS_DIR in core.js: looked up once, when the app starts
    fn tools_dir(&self) -> PathBuf { self.tools_dir_.clone() }
    fn find_tools_dir(&self) -> PathBuf {
        let mut c: Vec<PathBuf> = vec![]; if let Some(r) = &self.paths.resources { c.push(r.join("tools")); } else { c.push(PathBuf::from("tools")); }
        c.push(lex(self.paths.app_dir.join("..").join("tools"))); c.push(lex(self.paths.app_dir.join("..").join("..").join("tools")));
        if let Some(p) = c.iter().find(|p| exists(&p.join("rivals-cli.exe"))) { return p.clone(); }
        let mut d: Vec<PathBuf> = vec![]; if let Some(r) = &self.paths.resources { d.push(r.join("tools")); } else { d.push(PathBuf::from("tools")); } d.push(lex(self.paths.app_dir.join("..").join("tools")));
        d.into_iter().find(|p| exists(p)).unwrap_or_default()
    }
    fn find_cli_exe(&self, s: &V) -> String {
        let ed = &self.paths.exe_dir; let mut dirs: Vec<PathBuf> = vec![]; let cd = sstr(s, "cliDir");
        if !cd.is_empty() { dirs.push(PathBuf::from(cd)); } let t = self.tools_dir(); if !t.as_os_str().is_empty() { dirs.push(t); }
        dirs.push(ed.join("resources").join("tools")); dirs.push(ed.join("tools")); dirs.push(lex(self.paths.app_dir.join("..").join("tools")));
        for d in dirs { let ds = d.to_string_lossy().to_lowercase(); if ds.ends_with(".exe") && exists(&d) { return d.to_string_lossy().to_string(); } let e = d.join("rivals-cli.exe"); if exists(&e) { return e.to_string_lossy().to_string(); } }
        String::new()
    }
    pub fn usmap_dir(&self) -> PathBuf { self.paths.data_dir.join("MRSwapperData").join("usmap") }
    fn usmap_bad(&self) -> std::collections::HashSet<String> { self.read_json(&self.usmap_dir().join("meta.json")).get("bad").map(|b| b.obj().iter().map(|(k, _)| k.clone()).collect()).unwrap_or_default() }
    fn bundled_usmap(&self, s: &V) -> String {
        let mut dirs: Vec<PathBuf> = vec![]; let mut cand = vec![self.tools_dir(), lex(self.paths.app_dir.join("..").join("tools"))]; if let Some(r) = &self.paths.resources { cand.push(r.join("tools")); } else { cand.push(PathBuf::from("tools")); }
        for d in cand { if d.as_os_str().is_empty() || !exists(&d) { continue; } if !dirs.contains(&d) { dirs.push(d); } }
        let mut all: Vec<(String, String)> = vec![];
        for d in &dirs { if let Ok(rd) = fs::read_dir(d) { for e in rd.flatten() { let n = e.file_name().to_string_lossy().to_string(); if n.to_lowercase().ends_with(".usmap") { all.push((n.clone(), d.join(&n).to_string_lossy().to_string())); } } } }
        if let Some(p) = all.iter().find(|x| x.0.contains(PINNED_BUILD)) { return p.1.clone(); }
        let names: Vec<String> = all.iter().map(|x| x.0.clone()).collect(); let best = newest(&names, &Default::default());
        if let Some(h) = all.iter().find(|x| x.0 == best) { return h.1.clone(); }
        all.sort_by(|a, b| a.0.cmp(&b.0)); all.pop().map(|x| x.1).unwrap_or_default()
    }
    fn pick_usmap(&self, s: &V) -> (String, &'static str) {
        let b = self.bundled_usmap(s); let d = { newest_in(&self.usmap_dir(), &self.usmap_bad()) };
        if !d.is_empty() && (b.is_empty() || build_of(&d) > build_of(&b)) { return (d, "downloaded"); }
        if b.is_empty() { (String::new(), "") } else { (b, "bundled") }
    }
    /// the version rivals-cli reports (--version), remembered per file; "" when it cannot be read
    fn cli_version(&self, exe: &str) -> String {
        if exe.is_empty() { return String::new(); }
        let Ok(m) = fs::metadata(exe) else { return String::new() };
        let key = format!("{exe}|{}|{:?}", m.len(), m.modified().ok()); if let Some(v) = self.cli_ver.lock().unwrap().get(&key) { return v.clone(); }
        static ONE: Mutex<()> = Mutex::new(());                       // several pages ask at once at start: one asks the exe, the others wait and use its answer
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner()); if let Some(v) = self.cli_ver.lock().unwrap().get(&key) { return v.clone(); }
        let mut v = String::new();
        let mut cmd = std::process::Command::new(exe); cmd.arg("--version").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; cmd.creation_flags(0x08000000); }          // no console window
        if let Ok(mut ch) = cmd.spawn() {
            use std::io::Read; let mut so = ch.stdout.take().unwrap(); let t = std::thread::spawn(move || { let mut b = vec![]; let _ = so.read_to_end(&mut b); b });
            let t0 = std::time::Instant::now(); loop { match ch.try_wait() { Ok(Some(_)) => break, Ok(None) if t0.elapsed().as_millis() < 4000 => std::thread::sleep(std::time::Duration::from_millis(10)), _ => { let _ = ch.kill(); let _ = ch.wait(); break; } } }
            let out = String::from_utf8_lossy(&t.join().unwrap_or_default()).to_string();
            let b = out.as_bytes(); 'f: for i in 0..b.len() { if !b[i].is_ascii_digit() { continue; } let mut j = i; let mut parts = 0; loop { let k = j; while j < b.len() && b[j].is_ascii_digit() { j += 1; } if j == k { break; } parts += 1; if parts == 3 { v = out[i..j].to_string(); break 'f; } if b.get(j) == Some(&b'.') { j += 1; } else { break; } } }
        }
        self.cli_ver.lock().unwrap().insert(key, v.clone()); v
    }
    pub fn env(&self) -> V {
        let s = self.load_settings(); let tk = self.read_json(&self.paths.app_data.join("rivals-toolkit").join("settings.json")); let exe = self.find_cli_exe(&s);
        let is_game = |r: &str| !r.is_empty() && exists(&extract::paks_dir(r));
        let sg = sstr(&s, "gameRoot"); let tg = sstr(&tk, "game_path");
        let mut game_root = if !sg.is_empty() { sg.clone() } else { tg.clone() }; let mut game_from = if !sg.is_empty() { "settings" } else if !tg.is_empty() { "toolkit" } else { "" };
        if !is_game(&game_root) { if let Some(g) = KNOWN_GAME_DIRS.iter().find(|d| is_game(d)) { if sg.is_empty() { game_root = g.to_string(); game_from = "auto"; } } }
        let su = sstr(&s, "usmap"); let mut usmap = su.clone(); let mut usmap_from = if su.is_empty() { "" } else { "settings" };
        if usmap.is_empty() || !exists(Path::new(&usmap)) {
            let (f, from) = self.pick_usmap(&s); usmap = f; usmap_from = from;
            if usmap.is_empty() { let tu = sstr(&tk, "usmap_path"); if !tu.is_empty() && exists(Path::new(&tu)) { usmap = tu; usmap_from = "toolkit"; } }
        }
        let mods_dir = if game_root.is_empty() { String::new() } else { Path::new(&game_root).join("MarvelGame").join("Marvel").join("Content").join("Paks").join("~mods").to_string_lossy().to_string() };
        let bad: Vec<V> = self.read_json(&self.usmap_dir().join("meta.json")).get("bad").map(|b| b.obj().iter().map(|(n, why)| V::obj_of(vec![("name", V::s(n)), ("why", why.clone())])).collect()).unwrap_or_default();
        V::obj_of(vec![("exe", V::s(&exe)), ("exeFound", V::Bool(!exe.is_empty())), ("cliVersion", V::s(&self.cli_version(&exe))), ("gameRoot", V::s(&game_root)), ("gameFrom", V::s(game_from)), ("gameFound", V::Bool(is_game(&game_root))),
            ("usmap", V::s(&usmap)), ("usmapFrom", V::s(usmap_from)), ("usmapFound", V::Bool(!usmap.is_empty() && exists(Path::new(&usmap)))), ("modsDir", V::s(&mods_dir)),
            ("usmapBad", V::Arr(bad)), ("modsFound", V::Bool(!mods_dir.is_empty() && exists(Path::new(&mods_dir)))),
            ("oodle", V::Bool(!exe.is_empty() && exists(&Path::new(&exe).parent().unwrap_or(Path::new("")).join("oo2core_9_win64.dll")))),
            ("fromToolkit", V::obj_of(vec![("gameRoot", V::Bool(game_from == "toolkit")), ("usmap", V::Bool(usmap_from == "toolkit"))]))])
    }

    // ------------------------------------------------------------ pages
    fn page_off(&self, s: &V, id: &str) -> bool { match s.get("pagesOff") { Some(V::Arr(a)) => a.iter().any(|x| x.str() == Some(id)), _ => id == "noimpact" && s.get("niEnabled").and_then(|x| x.bool()) != Some(true) } }
    fn ordered(&self, s: &V) -> Vec<(&'static str, &'static str, bool)> {
        let order: Vec<String> = match s.get("pagesOrder") { Some(V::Arr(a)) => a.iter().map(|x| x.str().unwrap_or("").to_string()).collect(), _ => vec![] };
        let rank = |id: &str| order.iter().position(|x| x == id).map(|i| i as i64).unwrap_or(999);
        let mut v: Vec<(usize, (&'static str, &'static str, bool))> = PAGES.iter().cloned().enumerate().collect(); v.sort_by_key(|(i, p)| (rank(p.0), *i)); v.into_iter().map(|x| x.1).collect()
    }
    fn page_v(p: &(&str, &str, bool)) -> V { let mut o = vec![("id", V::s(p.0)), ("label", V::s(p.1))]; if p.2 { o.push(("bottom", V::Bool(true))); } V::obj_of(o) }
    fn extras(&self, feature: &str) -> Vec<(&'static str, V)> {
        let u = self.paths.data_dir.join("MRSwapperData"); let ps = |p: PathBuf| V::s(&p.to_string_lossy());
        match feature {
            "swapper" => vec![("engineDir", ps(self.engine_dir())), ("toolsDir", ps(self.tools_dir())), ("cacheDir", ps(u.join("game-extract")))],
            "settings" => vec![("cacheDir", ps(u.join("game-extract"))), ("hmCacheDir", ps(u.join("hm-game-extract")))],
            "noimpact" => crate::app_noimpact::extras(self), "noshake" => crate::app_noshake::extras(self),
            _ => vec![],
        }
    }
    pub fn engine_dir(&self) -> PathBuf { self.engine_dir_.clone() }
    fn find_engine_dir(&self) -> PathBuf {
        let mut c: Vec<PathBuf> = vec![]; if let Some(r) = &self.paths.resources { c.push(r.join("engine")); } else { c.push(PathBuf::from("engine")); }
        c.push(lex(self.paths.app_dir.join("..").join("engine"))); c.push(lex(self.paths.app_dir.join("..").join("..").join("engine")));
        c.iter().find(|p| exists(&p.join("bridge.py")) || exists(&p.join("rms-bridge.exe")) || exists(&p.join("rms-bridge"))).cloned().unwrap_or_else(|| lex(self.paths.app_dir.join("..").join("engine")))
    }
    pub fn settings_get(&self, feature: &str) -> V {
        let base = self.load_settings(); let ord = self.ordered(&base); let mut s = base.clone();
        set(&mut s, "version", V::s(&self.paths.version));
        set(&mut s, "pages", V::Arr(ord.iter().filter(|p| p.2 || !self.page_off(&base, p.0)).map(App::page_v).collect()));
        set(&mut s, "allPages", V::Arr(ord.iter().filter(|p| p.0 != "settings").map(|p| V::obj_of(vec![("id", V::s(p.0)), ("label", V::s(p.1)), ("on", V::Bool(!self.page_off(&base, p.0)))])).collect()));
        for (k, v) in self.extras(feature) { set(&mut s, k, v); }
        s
    }
    pub fn settings_set(&self, patch: &V) -> V {
        let before = self.load_settings(); let s = self.save_settings(patch);
        let changed: Vec<V> = patch.obj().iter().filter(|(k, _)| before.get(k).map(|x| x.dump()) != s.get(k).map(|x| x.dump())).map(|(k, _)| V::s(k)).collect();
        if !changed.is_empty() { (self.emit)("settings:changed", &V::Arr(changed).dump()); }
        s
    }

    // ------------------------------------------------------------ one task at a time, one Cli per feature (core.js)
    /// events for one feature's page (the shell delivers them as task:event:<feature>)
    pub fn task_emit(&self, feature: &str, evt: V) { (self.emit)(&format!("task:event:{feature}"), &evt.dump()); }
    /// kind: "build" or "scan" (only a scan can be stopped by Refresh)
    pub fn acquire(&self, feature: &str, kind: &str) -> Result<(), String> {
        { let mut l = self.lock.lock().unwrap();
          if !l.by.is_empty() { return Err(if l.by == feature { "Another task is running.".to_string() } else { format!("Another task is running in {}. Wait for it to finish.", label(&l.by)) }); }
          l.by = feature.to_string(); l.kind = kind.to_string(); l.at = Some(std::time::Instant::now()); }
        if kind == "build" { self.task_emit(feature, V::obj_of(vec![("type", V::s("build-state")), ("on", V::Bool(true))])); }
        Ok(())
    }
    pub fn release(&self, feature: &str) {
        let (who, was_build, took) = { let mut l = self.lock.lock().unwrap();
            if !feature.is_empty() && l.by != feature { return; }
            let was = !l.by.is_empty() && l.kind == "build" && l.by != "conflicts" && l.by != "shell";
            let r = (l.by.clone(), was, l.at.map(|t| t.elapsed().as_millis()).unwrap_or(0)); l.by.clear(); l.kind.clear(); l.at = None; r };
        if was_build { self.task_emit(&who, V::obj_of(vec![("type", V::s("log")), ("line", V::s(&format!("Finished in {}", fmt_dur(took)))), ("level", V::s("ok"))])); }
        if was_build || (!who.is_empty() && who != "conflicts") { self.task_emit(&who, V::obj_of(vec![("type", V::s("build-state")), ("on", V::Bool(false))])); }
        if was_build { if let Some(me) = self.me.lock().unwrap().upgrade() { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(500)); me.after_build(&who); }); } }
    }
    /// runs the after-build step for `who` shortly (not on the calling thread): used after mods were removed (core.js runAfterBuild)
    pub fn run_after_build(&self, who: &str) { if let Some(me) = self.me.lock().unwrap().upgrade() { let who = who.to_string(); std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(500)); me.after_build(&who); }); } }
    /// runs once a build has finished (main.js setAfterBuild): the conflict check when Settings asks for it. (After a Skin Swap build the No Shake sounds are updated first.)
    pub fn after_build(&self, who: &str) {
        if who == "swapper" { if let Err(e) = crate::app_noshake::auto_sfx(self, "swapper") { self.task_emit("swapper", V::obj_of(vec![("type", V::s("log")), ("line", V::s(&format!("No Shake sounds were not updated: {e}"))), ("level", V::s("warn"))])); } }
        if self.load_settings().get("cfAfterBuild").map_or(false, |x| x.truthy()) { self.cf_check_after_build(); }
    }
    pub fn make_cli(&self, feature: &str) -> Result<Arc<Cli>, String> {
        let e = self.env(); if e.get("exeFound").and_then(|x| x.bool()) != Some(true) { return Err("rivals-cli.exe not found. Set the tools folder in Settings.".into()); }
        let usmap = if e.get("usmapFound").and_then(|x| x.bool()) == Some(true) { sstr(&e, "usmap") } else { String::new() };
        let c = Arc::new(Cli::new(&sstr(&e, "exe"), &sstr(&e, "gameRoot"), &usmap)); if !feature.is_empty() { self.clis.lock().unwrap().insert(feature.to_string(), c.clone()); } Ok(c)
    }
    pub fn cancel_cli(&self, feature: &str) { let c = self.clis.lock().unwrap().get(feature).cloned(); if let Some(c) = c { c.cancel(); } }
    pub fn was_cancelled(&self, feature: &str) -> bool { self.cancelled.lock().unwrap().contains(feature) }
    /// a feature starts a task: forget an earlier Cancel
    pub fn clear_cancel(&self, feature: &str) { self.cancelled.lock().unwrap().remove(feature); }
    /// Cancel on a page: the running task of that feature stops at its next check, and its rivals-cli processes are killed
    pub fn request_cancel(&self, feature: &str) { self.cancelled.lock().unwrap().insert(feature.to_string()); self.cancel_cli(feature); }
    /// the environment check shared by everything that reads the game (core.js requireGame)
    pub fn require_game(&self) -> Result<V, String> {
        let e = self.env();
        if e.get("exeFound").and_then(|x| x.bool()) != Some(true) { return Err("rivals-cli.exe not found. Set the tools folder in Settings.".into()); }
        if e.get("gameFound").and_then(|x| x.bool()) != Some(true) { return Err("Marvel Rivals folder not found. Set it in Settings (the folder that contains MarvelGame).".into()); }
        if e.get("usmapFound").and_then(|x| x.bool()) != Some(true) { return Err("No .usmap mappings file found. Set it in Settings (rivals-cli needs it to read the game).".into()); }
        Ok(e)
    }
    /// all rivals-cli extractions run one after another (core.js serial)
    pub fn serial<T>(&self, f: impl FnOnce() -> T) -> T { let _g = self.serial_gate.lock().unwrap_or_else(|p| p.into_inner()); f() }
    /// how many rivals-cli processes Settings > Speed allows
    pub fn jobs(&self) -> usize { job_limit(&sstr(&self.load_settings(), "speed")) }
    /// an extraction event -> what the pages receive
    pub fn event_v(ev: &crate::extract::Event) -> V {
        match ev { crate::extract::Event::Log { line, level } => V::obj_of(vec![("type", V::s("log")), ("line", V::s(line)), ("level", V::s(level))]),
            crate::extract::Event::Progress { done, total, label } => V::obj_of(vec![("type", V::s("progress")), ("done", V::Int(*done as i64)), ("total", V::Int(*total as i64)), ("label", V::s(label))]) }
    }
    pub fn set_dialogs(&self, f: DialogFn) { *self.dialogs.lock().unwrap() = Some(f); }
    /// kind: "open" (opts: title, defaultPath, multi, filters [{name, extensions}]) | "folder" (title, defaultPath, createDirectory) | "save" (title, defaultPath, filters) -> { canceled, paths }
    pub fn dialog(&self, kind: &str, opts: &V) -> V {
        let f = self.dialogs.lock().unwrap().clone();
        match f { Some(f) => f(kind, opts), None => V::obj_of(vec![("canceled", V::Bool(true)), ("paths", V::Arr(vec![]))]) }
    }
    /// app.getPath('documents')
    pub fn documents_dir(&self) -> PathBuf {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default(); home.join("Documents")
    }
    /// the window closes: every running task is stopped
    pub fn stop_all(&self) { let names: Vec<String> = self.clis.lock().unwrap().keys().cloned().collect(); for n in names { self.request_cancel(&n); } }
    /// a few seconds after the window opened (main.js did-finish-load + 4s): the pages that check for a game update by themselves
    pub fn start(self: &Arc<App>) { crate::launcher::start_poll(self); let um = self.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(3000)); let _ = crate::app_usmap::update(&um, false); }); let me = self.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(4000)); crate::app_noshake::on_start(&me); }); }
    /// Refresh on a page: stops its running scan (never a build). -> { state: idle | stopped | build | other, by? }
    pub fn refresh_scan(&self, feature: &str) -> V {
        let (by, kind) = { let l = self.lock.lock().unwrap(); (l.by.clone(), l.kind.clone()) };
        if by.is_empty() { return V::obj_of(vec![("state", V::s("idle"))]); }
        if by != feature { return V::obj_of(vec![("state", V::s("other")), ("by", V::s(label(&by)))]); }
        if kind != "scan" { return V::obj_of(vec![("state", V::s("build"))]); }
        self.request_cancel(feature);
        for _ in 0..100 { if self.lock.lock().unwrap().by != feature { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
        V::obj_of(vec![("state", V::s(if self.lock.lock().unwrap().by == feature { "build" } else { "stopped" }))])
    }

    // ------------------------------------------------------------ Conflicts page (features/conflicts/ipc.js)
    fn cf_last_file(&self) -> PathBuf { self.paths.data_dir.join("conflicts-last.json") }
    fn cf_names(&self) -> (Vec<String>, Vec<String>) { (cf::no_shake_names(&sstr(&self.load_settings(), "nsModName")), cf::read_swap_names(&self.paths.data_dir)) }
    fn cf_present(&self, report: &V, at: V) -> Vec<(&'static str, V)> {
        let (ns, sw) = self.cf_names(); vec![("at", at), ("result", cf::classify(report, &ns, &sw)), ("names", V::obj_of(vec![("noShake", V::strs(&ns)), ("swap", V::strs(&sw))]))]
    }
    fn err_v(m: &str) -> V { V::obj_of(vec![("error", V::s(m))]) }
    /// one `rivals-cli mods conflicts --assets --json` call, classified -> { ok, at, result, names } | { error } | { cancelled } | { error, busy }
    pub fn cf_check(&self) -> V {
        let e = self.env();
        if e.get("exeFound").and_then(|x| x.bool()) != Some(true) { return App::err_v("rivals-cli.exe was not found. Set it in Settings."); }
        if e.get("gameFound").and_then(|x| x.bool()) != Some(true) { return App::err_v("The Marvel Rivals folder was not found. Set it in Settings."); }
        let cli = match self.make_cli("conflicts").and_then(|c| self.acquire("conflicts", "scan").map(|_| c)) { Ok(c) => c, Err(m) => return V::obj_of(vec![("error", V::s(&m)), ("busy", V::Bool(true))]) };
        self.clear_cancel("conflicts");
        let r = cli.run(&["mods", "conflicts", "--assets"], true);
        let out = (|| -> V {
            let rep = match cf::find_doc(&r.docs) { Some(d) => cf::parse_report(d), None => Err(if r.error.is_empty() { "rivals-cli returned no conflict report".to_string() } else { format!("rivals-cli: {}", r.error) }) };
            if self.was_cancelled("conflicts") { return V::obj_of(vec![("cancelled", V::Bool(true))]); }
            match rep {
                Err(m) => { self.crash_log(&format!("conflicts {m}")); App::err_v(&m) }
                Ok(report) => {
                    let at = V::Int(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0));
                    self.write_json(&self.cf_last_file(), &V::obj_of(vec![("at", at.clone()), ("report", report.clone())]));
                    let mut o = vec![("ok", V::Bool(true))]; o.extend(self.cf_present(&report, at)); V::obj_of(o)
                }
            }
        })();
        self.release("conflicts"); out
    }
    /// the saved report, classified again with today's mod names
    pub fn cf_last(&self) -> V {
        let d = self.read_json(&self.cf_last_file());
        match d.get("report").filter(|r| r.truthy()).map(|r| cf::parse_report(r)) { Some(Ok(rep)) => { let mut o = vec![("ok", V::Bool(true))]; o.extend(self.cf_present(&rep, d.get("at").cloned().unwrap_or(V::Null))); V::obj_of(o) } _ => V::obj_of(vec![("none", V::Bool(true))]) }
    }
    /// quiet re-check after a build (Settings > Conflicts) that also refreshes the Conflicts page
    pub fn cf_check_after_build(&self) { let r = self.cf_check(); if r.get("ok").and_then(|x| x.bool()) == Some(true) { let mut o = vec![("type", V::s("report"))]; for (k, v) in r.obj() { o.push((k.as_str(), v.clone())); } self.task_emit("conflicts", V::obj_of(o)); } }

    // ------------------------------------------------------------ the wire
    /// channel + a JSON array of arguments -> JSON text (an object with "error" when the handler fails)
    pub fn handle(&self, channel: &str, args: &str) -> String {
        let a = match json::parse(args) { Ok(V::Arr(a)) => a, Ok(V::Null) => vec![], Ok(v) => vec![v], Err(e) => return V::obj_of(vec![("error", V::s(&format!("bad arguments for {channel}: {e}")))]).dump() };
        match self.route(channel, &a) { Ok(v) => v.dump(), Err(e) => { self.crash_log(&format!("{channel} {e}")); V::obj_of(vec![("error", V::s(&e))]).dump() } }
    }
    fn arg<'a>(a: &'a [V], i: usize) -> &'a V { static NULL: V = V::Null; a.get(i).unwrap_or(&NULL) }
    fn route(&self, ch: &str, a: &[V]) -> Result<V, String> {
        let a0 = App::arg(a, 0);
        Ok(match ch {
            "settings:get" => self.settings_get(a0.str().unwrap_or("")),
            "settings:set" => self.settings_set(a0),
            "env:get" => self.env(),
            "usmap:update" => crate::app_usmap::update(self, true)?,
            "view:bg" => V::Bool(true),
            "game:state" => crate::launcher::state(self),
            "game:launch" => crate::launcher::launch(self),
            "clipboard:write" => V::Bool(crate::clipboard::write_text(a0.str().unwrap_or(""))),
            "scan:refresh" => self.refresh_scan(a0.str().unwrap_or("")),
            "cf:check" => self.cf_check(),
            "cf:last" => self.cf_last(),
            "layout:get" => V::obj_of(vec![("side", V::Int(*self.side.lock().unwrap()))]),
            "shell:side" => { let w = (a0.int().unwrap_or(208)).clamp(56, 208); *self.side.lock().unwrap() = w; (self.emit)("layout", &V::obj_of(vec![("side", V::Int(w))]).dump()); V::Null }
            "shell:tab:get" => { let t = self.tab.lock().unwrap().clone(); if t.is_empty() { V::s(&sstr(&self.load_settings(), "tab")) } else { V::s(&t) } }
            "shell:tab:set" => { let s = self.load_settings(); let want = a0.str().unwrap_or(""); let ord = self.ordered(&s); let ok = |id: &str| ord.iter().any(|p| p.0 == id) && (id == "settings" || !self.page_off(&s, id));
                let id = if ok(want) { want.to_string() } else { ord.iter().find(|p| ok(p.0)).map(|p| p.0).unwrap_or("swapper").to_string() };
                *self.tab.lock().unwrap() = id.clone(); self.save_settings(&V::obj_of(vec![("tab", V::s(&id))])); (self.emit)("shell:tab", &V::obj_of(vec![("tab", V::s(&id))]).dump()); V::s(&id) }
            "fs:exists" => V::Bool(!a0.str().unwrap_or("").is_empty() && exists(Path::new(a0.str().unwrap_or("")))),
            "app:datadir" => V::s(&self.paths.data_dir.to_string_lossy()),
            "speed:info" => { let sp = { let s = sstr(&self.load_settings(), "speed"); if s.is_empty() { "balanced".to_string() } else { s } };
                V::obj_of(vec![("speed", V::s(&sp)), ("limits", V::obj_of(vec![("light", V::Int(job_limit("light") as i64)), ("balanced", V::Int(job_limit("balanced") as i64)), ("fast", V::Int(job_limit("fast") as i64))])), ("cpus", V::Int(cpus() as i64))]) }
            _ => { if let Some(r) = crate::app_cvars::route(self, ch, a).or_else(|| crate::app_display::route(self, ch, a)).or_else(|| crate::app_ingame::route(self, ch, a)).or_else(|| crate::app_menu::route(self, ch, a)).or_else(|| crate::app_hitmarker::route(self, ch, a)).or_else(|| crate::app_noimpact::route(self, ch, a)).or_else(|| crate::app_noshake::route(self, ch, a)).or_else(|| crate::app_swapper::route(self, ch, a)) { return r; } return Err(format!("not ported yet: {ch}")) }
        })
    }
}
