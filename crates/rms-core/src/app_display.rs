//! Display page: the resolution and window mode in the game's GameUserSettings.ini (channels prefixed "ds:").
//! `%LOCALAPPDATA%\Marvel\Saved\Config\Windows\GameUserSettings.ini` keeps the resolution under several keys (the one in use, the last one the player
//! confirmed, the desired screen size...); they are all written together, or the game picks another one. The window mode is Unreal's:
//! 0 = Fullscreen, 1 = Borderless (windowed fullscreen), 2 = Windowed. Only the lines of these keys are touched - everything else in the file stays as it is.
use crate::ipc::App;
use crate::json::V;
use std::fs;
use std::path::{Path, PathBuf};

/// (key, written even when the file has no line for it yet)
const X_KEYS: [(&str, bool); 4] = [("ResolutionSizeX", true), ("LastUserConfirmedResolutionSizeX", true), ("DesiredScreenWidth", false), ("LastUserConfirmedDesiredScreenWidth", false)];
const Y_KEYS: [(&str, bool); 4] = [("ResolutionSizeY", true), ("LastUserConfirmedResolutionSizeY", true), ("DesiredScreenHeight", false), ("LastUserConfirmedDesiredScreenHeight", false)];
const MODE_KEYS: [(&str, bool); 3] = [("FullscreenMode", true), ("LastConfirmedFullscreenMode", true), ("PreferredFullscreenMode", false)];
const MARVEL_SECTION: &str = "/Script/Marvel.MarvelGameUserSettings";
pub const MIN_SIDE: i64 = 320;
pub const MAX_SIDE: i64 = 16384;

fn sec_is_settings(s: &str) -> bool { s.to_ascii_lowercase().ends_with("gameusersettings") }
fn sec_is_marvel(s: &str) -> bool { s.to_ascii_lowercase().ends_with("marvelgameusersettings") }
/// `[section]` -> section
fn header(t: &str) -> Option<&str> { let t = t.trim_start_matches('\u{feff}').trim(); if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 { Some(&t[1..t.len() - 1]) } else { None } }

/// what the file says now: (width, height, window mode). The key in use first; a file that lacks it falls back to the next key that holds the same thing
pub fn read_values(text: &str) -> (Option<i64>, Option<i64>, Option<i64>) {
    let mut found: Vec<(String, i64)> = vec![]; let mut section = String::new();
    for line in text.split('\n') {
        let t = line.trim_end_matches('\r').trim();
        if let Some(h) = header(t) { section = h.to_string(); continue; }
        if !sec_is_settings(&section) || t.is_empty() || t.starts_with(';') || t.starts_with('#') { continue; }
        let Some(eq) = t.find('=') else { continue }; let (k, v) = (t[..eq].trim(), t[eq + 1..].trim());
        if let Ok(n) = v.parse::<i64>() { found.push((k.to_ascii_lowercase(), n)); } else if let Ok(f) = v.parse::<f64>() { found.push((k.to_ascii_lowercase(), f.round() as i64)); }
    }
    let first = |keys: &[(&str, bool)]| keys.iter().find_map(|(k, _)| found.iter().find(|(n, _)| n.as_str() == k.to_ascii_lowercase()).map(|(_, v)| *v));
    (first(&X_KEYS), first(&Y_KEYS), first(&MODE_KEYS))
}

/// the file with the given width / height / window mode written to every key that holds them (the line endings and every other line are kept)
pub fn edit(text: &str, x: Option<i64>, y: Option<i64>, mode: Option<i64>) -> String {
    let mut want: Vec<(&str, String, bool)> = vec![];
    for i in 0..X_KEYS.len() {          // width and height of each pair next to each other, as the game writes them
        if let Some(x) = x { want.push((X_KEYS[i].0, x.to_string(), X_KEYS[i].1)); }
        if let Some(y) = y { want.push((Y_KEYS[i].0, y.to_string(), Y_KEYS[i].1)); }
    }
    if let Some(m) = mode { for (k, c) in MODE_KEYS { want.push((k, m.to_string(), c)); } }
    if want.is_empty() { return text.to_string(); }
    let crlf = text.contains("\r\n");
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    let mut found = vec![false; want.len()]; let mut section = String::new(); let mut marvel_end: Option<usize> = None;
    for i in 0..lines.len() {
        let cr = lines[i].ends_with('\r'); let raw = lines[i].trim_end_matches('\r').to_string(); let t = raw.trim_start_matches('\u{feff}').trim().to_string();
        if let Some(h) = header(&t) { section = h.to_string(); if sec_is_marvel(&section) { marvel_end = Some(i + 1); } continue; }
        if !sec_is_settings(&section) || t.is_empty() || t.starts_with(';') || t.starts_with('#') { continue; }
        if sec_is_marvel(&section) { marvel_end = Some(i + 1); }
        let Some(eq) = t.find('=') else { continue }; let key = t[..eq].trim().to_string();
        for (j, (k, v, _)) in want.iter().enumerate() {
            if key.eq_ignore_ascii_case(k) { found[j] = true; let lead: String = raw.chars().take_while(|c| c.is_whitespace()).collect(); lines[i] = format!("{lead}{key}={v}{}", if cr { "\r" } else { "" }); }
        }
    }
    let missing: Vec<String> = want.iter().enumerate().filter(|(j, w)| !found[*j] && w.2).map(|(_, w)| format!("{}={}", w.0, w.1)).collect();
    if !missing.is_empty() {
        let eol = if crlf { "\r" } else { "" };
        match marvel_end {
            Some(at) => { for (n, m) in missing.iter().enumerate() { lines.insert(at + n, format!("{m}{eol}")); } }
            None => {
                if lines.last().map_or(false, |l| l.is_empty()) { lines.pop(); }          // the file ended with a line break: the new section goes after it
                lines.push(format!("{eol}")); lines.push(format!("[{MARVEL_SECTION}]{eol}")); for m in &missing { lines.push(format!("{m}{eol}")); } lines.push(String::new());
            }
        }
    }
    lines.join("\n")
}

// ------------------------------------------------------------------ the channels
fn ini_path(app: &App) -> PathBuf {
    let own = app.load_settings().get("dsIni").and_then(|x| x.str()).unwrap_or("").to_string();
    if !own.is_empty() { return PathBuf::from(own); }
    match std::env::var_os("LOCALAPPDATA") { Some(l) if !l.is_empty() => PathBuf::from(l).join("Marvel").join("Saved").join("Config").join("Windows").join("GameUserSettings.ini"), _ => PathBuf::new() }
}
fn backup_path(app: &App) -> PathBuf { app.user_dir().join("display").join("GameUserSettings.original.ini") }
fn is_readonly(p: &Path) -> bool { fs::metadata(p).map(|m| m.permissions().readonly()).unwrap_or(false) }
fn set_readonly(p: &Path, ro: bool) -> std::io::Result<()> { let mut perm = fs::metadata(p)?.permissions(); perm.set_readonly(ro); fs::set_permissions(p, perm) }
/// a file the player made read-only (to keep the game from changing it) is written anyway and locked again afterwards
fn write_ini(p: &Path, text: &str) -> Result<(), String> {
    let ro = is_readonly(p); if ro { set_readonly(p, false).map_err(|e| format!("Could not unlock {}: {e}", p.display()))?; }
    let r = fs::write(p, text.as_bytes()); if ro { let _ = set_readonly(p, true); }
    r.map_err(|e| format!("Could not save {}: {e}", p.display()))
}
fn read_ini(p: &Path) -> Result<String, String> {
    if p.as_os_str().is_empty() || !p.exists() { return Err("GameUserSettings.ini was not found. Start Marvel Rivals once so it is created, then open this page again.".into()); }
    let b = fs::read(p).map_err(|e| format!("Could not read {}: {e}", p.display()))?;
    String::from_utf8(b).map_err(|_| "GameUserSettings.ini is not plain UTF-8 text, so it was left alone.".to_string())
}
fn presets(app: &App) -> Vec<V> { app.load_settings().get("dsPresets").map(|p| p.arr().to_vec()).unwrap_or_default() }
fn save_presets(app: &App, p: Vec<V>) { app.save_settings(&V::obj_of(vec![("dsPresets", V::Arr(p))])); }
fn num(v: &V, k: &str) -> Option<i64> { v.get(k).and_then(|x| x.int()) }

pub fn state(app: &App) -> V {
    let p = ini_path(app); let exists = !p.as_os_str().is_empty() && p.exists();
    let text = if exists { fs::read(&p).ok().and_then(|b| String::from_utf8(b).ok()) } else { None };
    let (x, y, m) = text.as_deref().map(read_values).unwrap_or((None, None, None));
    let opt = |v: Option<i64>| v.map_or(V::Null, V::Int);
    let running = crate::launcher::state(app).get("running").map_or(false, |r| r.truthy());
    V::obj_of(vec![("path", V::s(&p.to_string_lossy())), ("exists", V::Bool(exists)), ("readable", V::Bool(exists && text.is_some())), ("readOnly", V::Bool(exists && is_readonly(&p))), ("running", V::Bool(running)),
        ("x", opt(x)), ("y", opt(y)), ("mode", opt(m)), ("hasBackup", V::Bool(backup_path(app).exists())),
        ("instant", V::Bool(app.load_settings().get("dsInstant").map_or(false, |v| v.truthy()))), ("presets", V::Arr(presets(app)))])
}

/// { x?, y?, mode? } -> the page state (with `changed`)
fn apply(app: &App, a: &V) -> Result<V, String> {
    let (x, y, m) = (num(a, "x"), num(a, "y"), num(a, "mode"));
    for (n, v) in [("width", x), ("height", y)] { if let Some(v) = v { if !(MIN_SIDE..=MAX_SIDE).contains(&v) { return Err(format!("The {n} must be between {MIN_SIDE} and {MAX_SIDE}.")); } } }
    if let Some(m) = m { if !(0..=2).contains(&m) { return Err("The window mode must be 0 (Fullscreen), 1 (Borderless) or 2 (Windowed).".into()); } }
    let p = ini_path(app); let old = read_ini(&p)?; let new = edit(&old, x, y, m);
    let changed = new != old;
    if changed {
        let b = backup_path(app);
        if !b.exists() { if let Some(d) = b.parent() { let _ = fs::create_dir_all(d); } let _ = fs::write(&b, old.as_bytes()); }      // the file as it was before this app first changed it
        write_ini(&p, &new)?;
    }
    let mut s = state(app); if let V::Obj(o) = &mut s { o.push(("changed".into(), V::Bool(changed))); } Ok(s)
}

/// { name?, x, y } -> the page state. The same size again only renames the preset.
fn preset_save(app: &App, a: &V) -> Result<V, String> {
    let (Some(x), Some(y)) = (num(a, "x"), num(a, "y")) else { return Err("Give a width and a height.".into()) };
    if !(MIN_SIDE..=MAX_SIDE).contains(&x) || !(MIN_SIDE..=MAX_SIDE).contains(&y) { return Err(format!("The width and height must be between {MIN_SIDE} and {MAX_SIDE}.")); }
    let name: String = a.get("name").and_then(|n| n.str()).unwrap_or("").chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect();
    let name = if name.is_empty() { format!("{x} \u{d7} {y}") } else { name };
    let mut list = presets(app);
    if let Some(e) = list.iter_mut().find(|e| num(e, "x") == Some(x) && num(e, "y") == Some(y)) { if let V::Obj(o) = e { for kv in o.iter_mut() { if kv.0 == "name" { kv.1 = V::s(&name); } } } }
    else { let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0); list.push(V::obj_of(vec![("id", V::s(&format!("p{id}"))), ("name", V::s(&name)), ("x", V::Int(x)), ("y", V::Int(y))])); }
    save_presets(app, list); Ok(state(app))
}
fn preset_delete(app: &App, id: &str) -> Result<V, String> {
    let list: Vec<V> = presets(app).into_iter().filter(|e| e.get("id").and_then(|x| x.str()) != Some(id)).collect(); save_presets(app, list); Ok(state(app))
}
/// put the file back the way it was before this app first changed it
fn restore(app: &App) -> Result<V, String> {
    let b = backup_path(app); let p = ini_path(app);
    let text = fs::read(&b).map_err(|_| "There is no saved copy of the original file.".to_string())?;
    if p.as_os_str().is_empty() { return Err("GameUserSettings.ini was not found.".into()); }
    write_ini(&p, &String::from_utf8_lossy(&text))?; Ok(state(app))
}

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "ds:state" => Ok(state(app)),
        "ds:apply" => apply(app, &a0),
        "ds:preset:save" => preset_save(app, &a0),
        "ds:preset:delete" => preset_delete(app, a0.str().unwrap_or("")),
        "ds:instant" => { app.save_settings(&V::obj_of(vec![("dsInstant", V::Bool(a0.truthy()))])); Ok(state(app)) }
        "ds:restore" => restore(app),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const INI: &str = "[/Script/Engine.GameUserSettings]\r\nbUseDesktopResolutionForFullscreen=False\r\n\r\n[/Script/Marvel.MarvelGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nLastUserConfirmedResolutionSizeX=1920\r\nLastUserConfirmedResolutionSizeY=1080\r\nDesiredScreenWidth=1920\r\nDesiredScreenHeight=1080\r\nLastUserConfirmedDesiredScreenWidth=1920\r\nLastUserConfirmedDesiredScreenHeight=1080\r\nFullscreenMode=1\r\nLastConfirmedFullscreenMode=1\r\nPreferredFullscreenMode=1\r\nVersion=5\r\n\r\n[ScalabilityGroups]\r\nsg.ResolutionQuality=100.000000\r\n";
    #[test]
    fn a_file_without_the_main_key_falls_back_to_the_next_one() {
        assert_eq!(read_values("[/Script/Marvel.MarvelGameUserSettings]\nLastUserConfirmedResolutionSizeX=1600\nDesiredScreenHeight=900\nPreferredFullscreenMode=2\n"), (Some(1600), Some(900), Some(2)));
        assert_eq!(read_values("[/Script/Marvel.MarvelGameUserSettings]\nResolutionSizeX=2560\nDesiredScreenWidth=1920\nResolutionSizeY=1440.000000\n"), (Some(2560), Some(1440), None));
    }
    #[test]
    fn reads_what_the_file_holds() { assert_eq!(read_values(INI), (Some(1920), Some(1080), Some(1))); assert_eq!(read_values("[Other]\nResolutionSizeX=5\n"), (None, None, None)); }
    #[test]
    fn writes_every_resolution_key_and_keeps_the_rest() {
        let out = edit(INI, Some(2560), Some(1440), None);
        for k in ["ResolutionSizeX", "LastUserConfirmedResolutionSizeX", "DesiredScreenWidth", "LastUserConfirmedDesiredScreenWidth"] { assert!(out.contains(&format!("{k}=2560\r\n")), "{k}"); }
        for k in ["ResolutionSizeY", "LastUserConfirmedResolutionSizeY", "DesiredScreenHeight", "LastUserConfirmedDesiredScreenHeight"] { assert!(out.contains(&format!("{k}=1440\r\n")), "{k}"); }
        assert!(out.contains("FullscreenMode=1\r\n") && out.contains("sg.ResolutionQuality=100.000000\r\n") && out.contains("Version=5\r\n"));
        assert_eq!(out.lines().count(), INI.lines().count()); assert!(!out.contains("\r\r"));
        assert_eq!(edit(&out, Some(1920), Some(1080), None), INI);          // and back: byte for byte
    }
    #[test]
    fn writes_the_window_mode_to_its_three_keys() {
        let out = edit(INI, None, None, Some(2)); for k in ["FullscreenMode", "LastConfirmedFullscreenMode", "PreferredFullscreenMode"] { assert!(out.contains(&format!("{k}=2\r\n")), "{k}"); }
        assert_eq!(read_values(&out), (Some(1920), Some(1080), Some(2)));
    }
    #[test]
    fn a_missing_key_is_added_to_the_games_section_and_an_unknown_one_is_not() {
        let ini = "[/Script/Marvel.MarvelGameUserSettings]\nResolutionSizeX=1280\nVersion=5\n\n[Other]\nA=1\n";
        let out = edit(ini, Some(1920), Some(1080), Some(0));
        assert_eq!(out, "[/Script/Marvel.MarvelGameUserSettings]\nResolutionSizeX=1920\nVersion=5\nResolutionSizeY=1080\nLastUserConfirmedResolutionSizeX=1920\nLastUserConfirmedResolutionSizeY=1080\nFullscreenMode=0\nLastConfirmedFullscreenMode=0\n\n[Other]\nA=1\n");
        assert!(!out.contains("DesiredScreenWidth"));
    }
    #[test]
    fn a_file_without_the_games_section_gets_it_at_the_end() {
        let out = edit("[Other]\nA=1\n", Some(1280), Some(720), None);
        assert_eq!(out, "[Other]\nA=1\n\n[/Script/Marvel.MarvelGameUserSettings]\nResolutionSizeX=1280\nResolutionSizeY=720\nLastUserConfirmedResolutionSizeX=1280\nLastUserConfirmedResolutionSizeY=720\n");
        assert_eq!(read_values(&out), (Some(1280), Some(720), None));
    }
    #[test]
    fn a_byte_order_mark_and_spaces_around_the_equals_sign_are_fine() {
        let ini = "\u{feff}[/Script/Marvel.MarvelGameUserSettings]\nResolutionSizeX = 800\nResolutionSizeY=600\n";
        assert_eq!(read_values(ini), (Some(800), Some(600), None));
        let out = edit(ini, Some(1024), None, None); assert!(out.starts_with("\u{feff}[/Script") && out.contains("ResolutionSizeX=1024\n") && out.contains("ResolutionSizeY=600\n"));
    }
    #[test]
    fn nothing_to_write_returns_the_file_unchanged() { assert_eq!(edit(INI, None, None, None), INI); }
}
