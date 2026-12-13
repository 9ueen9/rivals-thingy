//! Launch Marvel Rivals without its launcher window (the left panel's "Launch Game" button). Same as lib/launcher.js + the game:state / game:launch part of main.js.
//! The game's own `launch_record` file ("0" = go straight into the game) is set, then the store the game came from (Steam, Epic or Loading Bay) is asked to start it.
use crate::ipc::App;
use crate::json::{self, V};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

pub const GAME_EXE: &str = "Marvel-Win64-Shipping.exe";

/// what the poll thread and the buttons share: is the game running, and "just launched" (the button stays grey for 90 s while it starts)
#[derive(Default)]
pub struct GameState { running: bool, launching_until: Option<Instant>, last_sent: String }

/// path as compared everywhere: backslashes, no trailing ones, lower case
pub fn norm(p: &str) -> String { p.replace('/', "\\").trim_end_matches('\\').to_lowercase() }

fn no_window(c: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    c
}

/// is the game running? (the shipping exe, as the Toolkit checks - the launcher exe does not count)
pub fn is_running() -> bool {
    let mut c = std::process::Command::new("tasklist"); c.args(["/FI", &format!("IMAGENAME eq {GAME_EXE}"), "/NH", "/FO", "CSV"]).stdin(std::process::Stdio::null());
    match no_window(&mut c).output() { Ok(o) => o.status.success() && String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&GAME_EXE.to_lowercase()), Err(_) => false }
}

/// the Epic address for one manifest (.item file), when it is Marvel Rivals' own
pub fn epic_url_of(j: &V, root: &str) -> Option<String> {
    let g = |k: &str| j.get(k).and_then(|x| x.str()).unwrap_or("").to_string();
    let (app, disp) = (g("AppName"), g("DisplayName"));
    let mine = app.eq_ignore_ascii_case("MarvelRivals") || disp.eq_ignore_ascii_case("Marvel Rivals") || norm(&g("InstallLocation")) == norm(root);
    let (ns, id) = (g("CatalogNamespace"), g("CatalogItemId"));
    if !mine || ns.is_empty() || id.is_empty() || app.is_empty() { return None; }
    Some(format!("com.epicgames.launcher://apps/{ns}%3A{id}%3A{app}?action=launch&silent=true"))
}
fn epic_url(root: &str) -> Option<String> {
    let pd = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".to_string());
    let base = Path::new(&pd).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests");
    let mut names: Vec<_> = fs::read_dir(&base).ok()?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect(); names.sort();
    for f in names {
        if !f.to_lowercase().ends_with(".item") { continue; }
        let Some(j) = fs::read_to_string(base.join(&f)).ok().and_then(|t| json::parse(t.trim_start_matches('\u{feff}')).ok()) else { continue };
        if let Some(u) = epic_url_of(&j, root) { return Some(u); }
    }
    None
}
fn loading_bay_has(root: &str) -> bool {
    let mut c = std::process::Command::new("reg"); c.args(["query", "HKCU\\Software\\LoadingBay\\LoadingBayInstaller\\game\\31"]).stdin(std::process::Stdio::null());
    match no_window(&mut c).output() { Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&norm(root)), _ => false }
}
/// the address that starts the game in its store, or None when the store cannot be told
pub fn launch_url(root: &str) -> Option<String> {
    if norm(root).contains("\\steamapps\\") { return Some("steam://rungameid/2767030".to_string()); }
    if let Some(e) = epic_url(root) { return Some(e); }
    if loading_bay_has(root) { return Some("loadingbay://mygame/?gameId=31".to_string()); }
    None
}

/// make the game skip its launcher: "0" in <game>/launch_record (already skipping = left as it is)
pub fn skip_launcher(root: &str) -> Result<(), String> {
    let f = Path::new(root).join("launch_record");
    if let Ok(t) = fs::read_to_string(&f) { let t = t.trim(); if t == "0" || t == "-1" { return Ok(()); } }
    if f.exists() && fs::metadata(&f).map(|m| m.permissions().readonly()).unwrap_or(false) { return Err("launch_record is read-only. Remove the read-only attribute and try again.".to_string()); }
    fs::write(&f, "0").map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { "launch_record is read-only. Remove the read-only attribute and try again.".to_string() } else { format!("Could not write launch_record: {e}") })
}

/// hand an address to Windows, which gives it to the store's app (explorer takes it as one argument, so the "&" in Epic's address is safe)
fn open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)] let r = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(not(windows))] let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ()).map_err(|e| format!("Could not open {url}: {e}"))
}

fn state_of(app: &App, gs: &GameState) -> V {
    let ready = app.env().get("gameFound").map_or(false, |x| x.truthy());
    V::obj_of(vec![("running", V::Bool(gs.running || gs.launching_until.map_or(false, |t| Instant::now() < t))), ("ready", V::Bool(ready))])
}
/// game:state
pub fn state(app: &App) -> V { let gs = app.game.lock().unwrap(); state_of(app, &gs) }
/// look at the game now; tell the left panel (shell:game) when the answer changed
pub fn poll(app: &App) {
    let running = is_running();
    let (s, send) = { let mut gs = app.game.lock().unwrap(); gs.running = running; if running { gs.launching_until = None; } let s = state_of(app, &gs).dump(); let send = s != gs.last_sent; if send { gs.last_sent = s.clone(); } (s, send) };
    if send { (app.emit)("shell:game", &s); }
}
/// the poll thread: every 3 s
pub fn start_poll(app: &std::sync::Arc<App>) { let a = app.clone(); std::thread::spawn(move || loop { poll(&a); std::thread::sleep(Duration::from_secs(3)); }); }

/// game:launch
pub fn launch(app: &App) -> V {
    let fail = |m: &str| V::obj_of(vec![("ok", V::Bool(false)), ("error", V::s(m))]);
    let e = app.env();
    if !e.get("gameFound").map_or(false, |x| x.truthy()) { return fail("Set the game folder in Settings first."); }
    if is_running() { return fail("Marvel Rivals is already running."); }
    let root = e.get("gameRoot").and_then(|x| x.str()).unwrap_or("").to_string();
    if let Err(m) = skip_launcher(&root) { return fail(&m); }
    let Some(url) = launch_url(&root) else { return fail("Could not tell if the game is from Steam, Epic or Loading Bay.") };
    if let Err(m) = open_url(&url) { return fail(&m); }
    app.game.lock().unwrap().launching_until = Some(Instant::now() + Duration::from_secs(90));
    poll(app);
    V::obj_of(vec![("ok", V::Bool(true))])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stores_and_launch_record() {
        assert_eq!(norm("C:/Games/Steam/steamapps/common/MarvelRivals/"), "c:\\games\\steam\\steamapps\\common\\marvelrivals");
        assert_eq!(launch_url("D:\\SteamLibrary\\steamapps\\common\\MarvelRivals").as_deref(), Some("steam://rungameid/2767030"));
        let j = json::parse(r#"{"AppName":"MarvelRivals","DisplayName":"Marvel Rivals","CatalogNamespace":"ns1","CatalogItemId":"it2","InstallLocation":"E:\\Games\\MR"}"#).unwrap();
        assert_eq!(epic_url_of(&j, "X:\\other").as_deref(), Some("com.epicgames.launcher://apps/ns1%3Ait2%3AMarvelRivals?action=launch&silent=true"));
        let other = json::parse(r#"{"AppName":"Fortnite","DisplayName":"Fortnite","CatalogNamespace":"a","CatalogItemId":"b","InstallLocation":"E:\\Games\\FN"}"#).unwrap();
        assert!(epic_url_of(&other, "E:\\Games\\MR").is_none() && epic_url_of(&other, "e:/games/fn/").is_some());
        let none = json::parse(r#"{"AppName":"MarvelRivals"}"#).unwrap(); assert!(epic_url_of(&none, "x").is_none());

        let d = std::env::temp_dir().join(format!("rms-launch-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); let root = d.to_string_lossy().to_string();
        skip_launcher(&root).unwrap(); assert_eq!(fs::read_to_string(d.join("launch_record")).unwrap(), "0");
        fs::write(d.join("launch_record"), "-1\n").unwrap(); skip_launcher(&root).unwrap(); assert_eq!(fs::read_to_string(d.join("launch_record")).unwrap(), "-1\n", "already skipping: left as it is");
        fs::write(d.join("launch_record"), "5").unwrap(); skip_launcher(&root).unwrap(); assert_eq!(fs::read_to_string(d.join("launch_record")).unwrap(), "0");
        fs::write(d.join("launch_record"), "5").unwrap(); let mut p = fs::metadata(d.join("launch_record")).unwrap().permissions(); p.set_readonly(true); fs::set_permissions(d.join("launch_record"), p).unwrap();
        assert_eq!(skip_launcher(&root).unwrap_err(), "launch_record is read-only. Remove the read-only attribute and try again.");
        let mut p = fs::metadata(d.join("launch_record")).unwrap().permissions(); #[allow(clippy::permissions_set_readonly_false)] p.set_readonly(false); fs::set_permissions(d.join("launch_record"), p).unwrap();
        let _ = fs::remove_dir_all(&d);
    }
}
