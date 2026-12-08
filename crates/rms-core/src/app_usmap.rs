//! The game's mappings file (.usmap): the Settings "Update now" button and the check at start. The newest file of github.com/SpaceDepot/rivals-depot/usmap is
//! downloaded, tried with rivals-cli, and kept only when rivals-cli can load it (one it cannot is remembered in meta.json and skipped). Same as lib/usmap.js + main.js.
use crate::cli::Cli;
use crate::ipc::{build_of, newest, App};
use crate::json::{self, V};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const API: &str = "https://api.github.com/repos/SpaceDepot/rivals-depot/contents/usmap";
fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn save_name(n: &str) -> String { n.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_+".contains(c) { c } else { '_' }).collect() }
fn looks_valid(b: &[u8]) -> bool { b.len() > 100_000 && b[0] == 0xC4 && b[1] == 0x30 }      // a usmap starts with the magic 0x30C4

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let mut c = std::process::Command::new("curl"); c.args(["-sSL", "--fail"]).args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    let o = c.output().map_err(|e| format!("curl: {e}"))?;
    if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr).trim().to_string(); return Err(if e.is_empty() { format!("curl exit {}", o.status.code().unwrap_or(-1)) } else { e }); }
    Ok(o.stdout)
}
/// does rivals-cli load this mappings file? It says so on stderr when it does not. -> "" when fine
fn probe(app: &App, file: &Path) -> String {
    let e = app.env(); if !e.get("exeFound").map_or(false, |x| x.truthy()) || !e.get("gameFound").map_or(false, |x| x.truthy()) { return String::new(); }
    let g = |k: &str| e.get(k).and_then(|x| x.str()).unwrap_or("").to_string();
    let cli = Cli::new(&g("exe"), &g("gameRoot"), &file.to_string_lossy());
    let r = cli.run(&["asset", "info", "/Game/Marvel/UI/Textures/Reticle/img_reticle_reload_bar"], false);
    let m = "warning: reading without mappings:"; r.err.find(m).map(|i| r.err[i + m.len()..].lines().next().unwrap_or("").trim().to_string()).unwrap_or_default()
}
/// download the newest file we do not have yet. -> (name, fresh) or an error text
fn fetch_newest(dir: &Path, skip: &HashSet<String>) -> Result<(String, bool), String> {
    let api = std::env::var("RMS_USMAP_API").unwrap_or_else(|_| API.to_string());
    let list = json::parse(&String::from_utf8_lossy(&curl(&["--max-time", "10", "-H", "Accept: application/vnd.github+json", &api])?)).map_err(|_| "the file list could not be read".to_string())?;
    let items: Vec<&V> = list.arr().iter().filter(|f| f.get("type").and_then(|t| t.str()) == Some("file")).collect();
    let names: Vec<String> = items.iter().filter_map(|f| f.get("name").and_then(|n| n.str()).map(String::from)).collect();
    let best = newest(&names, skip); if best.is_empty() { return Err(format!("no usable mappings file in the list ({} file(s): {})", names.len(), names.iter().take(4).cloned().collect::<Vec<_>>().join(", "))); }
    let dest = dir.join(save_name(&best));
    if fs::metadata(&dest).map_or(false, |m| m.len() > 100_000) { return Ok((best, false)); }
    let url = items.iter().find(|f| f.get("name").and_then(|n| n.str()) == Some(best.as_str())).and_then(|f| f.get("download_url")).and_then(|u| u.str()).ok_or("no download link")?.to_string();
    let buf = curl(&["--max-time", "60", &url]).map_err(|e| format!("download: {e}"))?;
    if !looks_valid(&buf) { return Err("the downloaded file is not a mappings file".into()); }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?; let part = dir.join(format!("{}.part", save_name(&best)));
    fs::write(&part, &buf).map_err(|e| e.to_string())?; fs::rename(&part, &dest).map_err(|e| e.to_string())?; Ok((best, true))
}

/// usmap:update (force: the button) and the check at start (throttled to 12 hours, never when a file was picked by hand)
pub fn update(app: &App, force: bool) -> Result<V, String> {
    let s = app.load_settings(); if !force && s.get("usmap").and_then(|x| x.str()).map_or(false, |x| !x.is_empty()) { return Ok(V::obj_of(vec![("skipped", V::Bool(true))])); }
    let dir = app.usmap_dir(); let mf = dir.join("meta.json"); let meta = app.read_json(&mf);
    let ver = env!("CARGO_PKG_VERSION"); let fresh_ver = meta.get("v").and_then(|x| x.str()) != Some(ver);
    let mut bad: Vec<(String, V)> = if force || fresh_ver { vec![] } else { meta.get("bad").map(|b| b.obj().to_vec()).unwrap_or_default() };
    if !force && !fresh_ver && !crate::ipc::newest_name_in(&dir, &bad.iter().map(|b| b.0.clone()).collect()).is_empty() && now_ms() - meta.get("at").and_then(|x| x.int()).unwrap_or(0) < 12 * 3_600_000 { return Ok(V::obj_of(vec![("skipped", V::Bool(true))])); }
    let (mut name, mut ok, mut loads, mut fresh, mut err) = (String::new(), false, false, false, String::from("no usable mappings file")); let mut rejected: Vec<V> = vec![];
    for _ in 0..4 {                                       // newest first; one rivals-cli cannot load is skipped and remembered
        let skip: HashSet<String> = bad.iter().map(|b| b.0.clone()).collect();
        match fetch_newest(&dir, &skip) { Ok((n, f)) => { name = n; ok = true; fresh = fresh || f; } Err(e) => { ok = false; err = e; break; } }
        let file = dir.join(save_name(&name)); let why = probe(app, &file);
        if why.is_empty() { loads = true; break; }
        bad.push((save_name(&name), V::s(&why))); rejected.push(V::obj_of(vec![("name", V::s(&name)), ("why", V::s(&why))])); let _ = fs::remove_file(&file);
    }
    let _ = fs::create_dir_all(&dir);
    let mut m = vec![("v", V::s(ver)), ("bad", V::Obj(bad)), ("at", V::Int(now_ms())), ("name", V::s(&name))]; if name.is_empty() { m.pop(); }
    let _ = fs::write(&mf, V::obj_of(m).dump());
    if ok && fresh { app.crash_log(&format!("usmap updated: {name}")); }
    if !ok { return Ok(V::obj_of(vec![("error", V::s(&err))])); }
    let mut s = s; let mut replaced = String::new();      // a file picked earlier is older than the one just downloaded: let the newest be used
    if loads { let mine = s.get("usmap").and_then(|x| x.str()).unwrap_or("").to_string();
        if !mine.is_empty() && build_of(&name) > build_of(&mine) { replaced = Path::new(&mine).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(); app.save_settings(&V::obj_of(vec![("usmap", V::s(""))])); s = app.load_settings(); } }
    let used = if loads { let cur = app.env(); let u = cur.get("usmap").and_then(|x| x.str()).unwrap_or("").to_string(); let hand = s.get("usmap").and_then(|x| x.str()).map_or(false, |x| !x.is_empty());
        Some(!hand && Path::new(&u).file_name().map_or(false, |f| f.to_string_lossy().starts_with(save_name(&name).trim_end_matches(".usmap")))) } else { None };
    let mut r = vec![("ok", V::Bool(true)), ("name", V::s(&name)), ("build", V::Int(build_of(&name) as i64)), ("fresh", V::Bool(fresh)), ("loads", V::Bool(loads))];
    if !replaced.is_empty() { r.push(("replaced", V::s(&replaced))); } if !rejected.is_empty() { r.push(("rejected", V::Arr(rejected))); } if let Some(u) = used { r.push(("used", V::Bool(u))); }
    Ok(V::obj_of(r))
}
