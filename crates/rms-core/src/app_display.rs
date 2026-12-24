//! Display page: the resolution and window mode in the game's GameUserSettings.ini (channels prefixed "ds:").
//! `%LOCALAPPDATA%\Marvel\Saved\Config\Windows\GameUserSettings.ini` keeps the resolution under several keys (the one in use, the last one the player
//! confirmed, the desired screen size...); they are all written together, or the game picks another one. The window mode is Unreal's:
//! 0 = Fullscreen, 1 = Borderless (windowed fullscreen), 2 = Windowed. Only the lines of these keys are touched - everything else in the file stays as it is.
//! The frame caps, latency / frame generation / upscaling / HDR switches and the quality levels (OPTS) are edited the same way, but only where the file already has the line.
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

// ------------------------------------------------------------------ the other game settings (frame rate, latency, upscaling, HDR, quality)
const SCAL_SECTION: &str = "ScalabilityGroups";
/// A setting that already has a line in the file. `scal`: the line is in [ScalabilityGroups] (otherwise in the game's own section). Settings without a line are not shown and not written.
pub struct Opt { pub id: &'static str, pub group: &'static str, pub label: &'static str, pub help: &'static str, pub key: &'static str, pub scal: bool, pub toggle: bool, pub min: f64, pub max: f64, pub step: f64 }
const fn on_off(id: &'static str, group: &'static str, label: &'static str, help: &'static str, key: &'static str) -> Opt { Opt { id, group, label, help, key, scal: false, toggle: true, min: 0.0, max: 1.0, step: 1.0 } }
const fn number(id: &'static str, group: &'static str, label: &'static str, help: &'static str, key: &'static str, min: f64, max: f64, step: f64) -> Opt { Opt { id, group, label, help, key, scal: false, toggle: false, min, max, step } }
const fn level(id: &'static str, label: &'static str, key: &'static str) -> Opt { Opt { id, group: "Quality", label, help: "", key, scal: true, toggle: false, min: 0.0, max: 3.0, step: 1.0 } }
pub const OPTS: [Opt; 26] = [
    number("fps", "Frame rate", "Frame rate limit", "The cap while you play. 0 = no cap.", "FrameRateLimit", 0.0, 480.0, 5.0),
    number("fpsLobby", "Frame rate", "Menu frame rate limit", "The cap while you are in the lobby and menus.", "FrameRateLimitLobby", 30.0, 480.0, 5.0),
    number("fpsBack", "Frame rate", "Background frame rate limit", "The cap while the game window is not in focus.", "FrameRateLimitBackground", 10.0, 480.0, 5.0),
    on_off("vsync", "Latency", "VSync", "Stops screen tearing, at the cost of input delay.", "bUseVSync"),
    on_off("dynres", "Latency", "Dynamic resolution", "Lowers the render resolution when the frame rate drops.", "bUseDynamicResolution"),
    on_off("reflex", "Latency", "NVIDIA Reflex", "Low-latency mode for NVIDIA graphics cards.", "bNvidiaReflex"),
    on_off("antilag", "Latency", "AMD Anti-Lag 2", "Low-latency mode for AMD graphics cards.", "bAMDAntiLag2"),
    on_off("xell", "Latency", "Intel XeLL", "Low-latency mode for Intel Arc graphics cards.", "bXeLowLatency"),
    on_off("dlssfg", "Frame generation", "DLSS frame generation", "NVIDIA. Roughly doubles the frame rate and adds input delay.", "bDlssFrameGeneration"),
    on_off("fsrfg", "Frame generation", "FSR frame generation", "AMD. Roughly doubles the frame rate and adds input delay.", "bFSRFrameGeneration"),
    on_off("xefg", "Frame generation", "XeSS frame generation", "Intel. Roughly doubles the frame rate and adds input delay.", "bXeFrameGeneration"),
    number("sampling", "Upscaling", "Super sampling quality", "The quality preset of the upscaler (DLSS, FSR or XeSS).", "SuperSamplingQuality", 0.0, 6.0, 1.0),
    number("cas", "Upscaling", "Sharpness (CAS)", "How strongly the picture is sharpened after upscaling.", "CASSharpness", 0.0, 1.0, 0.05),
    number("screenpct", "Upscaling", "Screen percentage", "The size the game renders at, as a percentage of the resolution.", "ScreenPercentage", 25.0, 200.0, 5.0),
    on_off("hdr", "HDR", "HDR output", "Sends an HDR picture to an HDR screen.", "bUseHDRDisplayOutput"),
    number("hdrNits", "HDR", "HDR peak brightness (nits)", "The brightness your screen can reach.", "HDRDisplayOutputNits", 400.0, 2000.0, 100.0),
    on_off("c120", "HDR", "120 FPS mode flag", "Mainly meant for consoles.", "bEnableConsole120Fps"),
    level("sgView", "View distance", "sg.ViewDistanceQuality"),
    level("sgShadow", "Shadows", "sg.ShadowQuality"),
    level("sgPost", "Post-processing", "sg.PostProcessQuality"),
    level("sgTexture", "Textures", "sg.TextureQuality"),
    level("sgEffects", "Effects", "sg.EffectsQuality"),
    level("sgFoliage", "Foliage", "sg.FoliageQuality"),
    level("sgShading", "Shading", "sg.ShadingQuality"),
    level("sgReflect", "Reflections", "sg.ReflectionQuality"),
    level("sgGI", "Global illumination", "sg.GlobalIlluminationQuality"),
];
fn in_section(o: &Opt, sec: &str) -> bool { if o.scal { sec.eq_ignore_ascii_case(SCAL_SECTION) } else { sec_is_marvel(sec) } }

/// the text after the equals sign of each setting's first line, `None` where the file has none
pub fn read_opts(text: &str) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = vec![None; OPTS.len()]; let mut section = String::new();
    for line in text.split('\n') {
        let t = line.trim_end_matches('\r').trim();
        if let Some(h) = header(t) { section = h.to_string(); continue; }
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') { continue; }
        let Some(eq) = t.find('=') else { continue }; let (k, v) = (t[..eq].trim(), t[eq + 1..].trim());
        for (i, o) in OPTS.iter().enumerate() { if out[i].is_none() && in_section(o, &section) && k.eq_ignore_ascii_case(o.key) { out[i] = Some(v.to_string()); } }
    }
    out
}
fn opt_value(o: &Opt, raw: &str) -> Option<V> {
    if o.toggle { return match raw.to_ascii_lowercase().as_str() { "true" | "1" => Some(V::Bool(true)), "false" | "0" => Some(V::Bool(false)), _ => None }; }
    let f = raw.parse::<f64>().ok().filter(|f| f.is_finite())?; Some(if f.fract() == 0.0 && f.abs() < 1e15 { V::Int(f as i64) } else { V::Num(f) })
}
fn as_f64(v: &V) -> Option<f64> { match v { V::Int(i) => Some(*i as f64), V::Num(f) if f.is_finite() => Some(*f), _ => None } }
/// the text to write: the way the line was written before (True / False or 1 / 0, and the number of decimals)
fn opt_text(o: &Opt, v: &V, orig: &str) -> String {
    if o.toggle { let on = v.truthy(); return if orig == "0" || orig == "1" { if on { "1".into() } else { "0".into() } } else if on { "True".into() } else { "False".into() }; }
    let f = as_f64(v).unwrap_or(0.0);
    let dec = match orig.find('.') { Some(p) => (orig.len() - p - 1).min(8), None => if f.fract() != 0.0 || o.step.fract() != 0.0 { 6 } else { 0 } };
    format!("{f:.dec$}")
}
/// the file with these settings (index into OPTS, new value) written to their existing lines - nothing else is touched, and no line is added
pub fn edit_opts(text: &str, set: &[(usize, V)]) -> String {
    if set.is_empty() { return text.to_string(); }
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect(); let mut done = vec![false; set.len()]; let mut section = String::new();
    for i in 0..lines.len() {
        let cr = lines[i].ends_with('\r'); let raw = lines[i].trim_end_matches('\r').to_string(); let t = raw.trim_start_matches('\u{feff}').trim().to_string();
        if let Some(h) = header(&t) { section = h.to_string(); continue; }
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') { continue; }
        let Some(eq) = t.find('=') else { continue }; let (key, orig) = (t[..eq].trim().to_string(), t[eq + 1..].trim().to_string());
        for (j, (idx, v)) in set.iter().enumerate() {
            let o = &OPTS[*idx];
            if !done[j] && in_section(o, &section) && key.eq_ignore_ascii_case(o.key) {
                done[j] = true; let lead: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
                lines[i] = format!("{lead}{key}={}{}", opt_text(o, v, &orig), if cr { "\r" } else { "" });
            }
        }
    }
    lines.join("\n")
}
/// the settings the file has a line for, as the page needs them
fn opts_state(text: Option<&str>) -> V {
    let raw = text.map(read_opts).unwrap_or_else(|| vec![None; OPTS.len()]); let mut out = vec![];
    for (o, r) in OPTS.iter().zip(raw) {
        let Some(v) = r.and_then(|r| opt_value(o, &r)) else { continue };
        out.push(V::obj_of(vec![("id", V::s(o.id)), ("group", V::s(o.group)), ("label", V::s(o.label)), ("toggle", V::Bool(o.toggle)),
            ("min", V::Num(o.min)), ("max", V::Num(o.max)), ("step", V::Num(o.step)), ("v", v)]));
    }
    V::Arr(out)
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
        ("x", opt(x)), ("y", opt(y)), ("mode", opt(m)), ("opts", opts_state(text.as_deref())), ("hasBackup", V::Bool(backup_path(app).exists())),
        ("instant", V::Bool(app.load_settings().get("dsInstant").map_or(false, |v| v.truthy()))), ("ratio", app.load_settings().get("dsRatio").cloned().unwrap_or(V::Null)), ("presets", V::Arr(presets(app)))])
}

/// { x?, y?, mode? } -> the page state (with `changed`)
fn apply(app: &App, a: &V) -> Result<V, String> {
    let (x, y, m) = (num(a, "x"), num(a, "y"), num(a, "mode"));
    for (n, v) in [("width", x), ("height", y)] { if let Some(v) = v { if !(MIN_SIDE..=MAX_SIDE).contains(&v) { return Err(format!("The {n} must be between {MIN_SIDE} and {MAX_SIDE}.")); } } }
    if let Some(m) = m { if !(0..=2).contains(&m) { return Err("The window mode must be 0 (Fullscreen), 1 (Borderless) or 2 (Windowed).".into()); } }
    let p = ini_path(app); let old = read_ini(&p)?;
    let mut set: Vec<(usize, V)> = vec![]; let have = read_opts(&old);
    for (id, v) in a.get("o").map(|o| o.obj()).unwrap_or(&[]) {
        let Some(idx) = OPTS.iter().position(|o| o.id == id) else { return Err(format!("Unknown setting: {id}")) }; let o = &OPTS[idx];
        if have[idx].is_none() { return Err(format!("{} is not in GameUserSettings.ini.", o.label)); }
        if o.toggle { if v.bool().is_none() { return Err(format!("{} is either on or off.", o.label)); } }
        else { match as_f64(v) { Some(f) if f >= o.min && f <= o.max => {} _ => return Err(format!("{} must be between {} and {}.", o.label, o.min, o.max)) } }
        set.push((idx, v.clone()));
    }
    let new = edit_opts(&edit(&old, x, y, m), &set);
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
/// lock (read-only) or unlock the file. Saving from this page still works while it is locked: the file is unlocked for the write and locked again
fn lock(app: &App, on: bool) -> Result<V, String> {
    let p = ini_path(app); if p.as_os_str().is_empty() || !p.exists() { return Err("GameUserSettings.ini was not found. Start Marvel Rivals once so it is created, then open this page again.".into()); }
    set_readonly(&p, on).map_err(|e| format!("Could not {} {}: {e}", if on { "lock" } else { "unlock" }, p.display()))?; Ok(state(app))
}
/// { on, w, h, fill } - the aspect ratio lock of the resolution: w:h is the ratio, `fill` ("x" or "y") the side that is calculated from the other
fn ratio_save(app: &App, a: &V) -> Result<V, String> {
    let (w, h) = (num(a, "w"), num(a, "h")); let fill = a.get("fill").and_then(|f| f.str()).unwrap_or("");
    let (Some(w), Some(h)) = (w, h) else { return Err("The aspect ratio needs two whole numbers, like 16 and 9.".into()) };
    if !(1..=999).contains(&w) || !(1..=999).contains(&h) { return Err("The aspect ratio numbers must be between 1 and 999.".into()); }
    if fill != "x" && fill != "y" { return Err("Choose which side is calculated: the width (x) or the height (y).".into()); }
    app.save_settings(&V::obj_of(vec![("dsRatio", V::obj_of(vec![("on", V::Bool(a.get("on").map_or(false, |v| v.truthy()))), ("w", V::Int(w)), ("h", V::Int(h)), ("fill", V::s(fill))]))])); Ok(state(app))
}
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
        "ds:readonly" => lock(app, a0.truthy()),
        "ds:ratio" => ratio_save(app, &a0),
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
    const FULL: &str = "[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\n\r\n[/Script/Marvel.MarvelGameUserSettings]\r\nbUseVSync=False\r\nFrameRateLimit=0.000000\r\nFrameRateLimitLobby=120.000000\r\nCASSharpness=0.800000\r\nSuperSamplingQuality=2\r\nbNvidiaReflex=false\r\nbAMDAntiLag2=0\r\n  ScreenPercentage = 100.000000\r\n\r\n[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\nsg.ResolutionQuality=100.000000\r\n";
    fn idx(id: &str) -> usize { OPTS.iter().position(|o| o.id == id).unwrap() }
    #[test]
    fn the_settings_are_read_from_their_own_sections() {
        let r = read_opts(FULL);
        assert_eq!(r[idx("vsync")].as_deref(), Some("False"), "the game's section, not the engine's");
        assert_eq!(r[idx("fpsLobby")].as_deref(), Some("120.000000")); assert_eq!(r[idx("sgShadow")].as_deref(), Some("3")); assert_eq!(r[idx("screenpct")].as_deref(), Some("100.000000"));
        assert_eq!(r[idx("sgTexture")], None); assert_eq!(r[idx("hdr")], None);
        let o = opts_state(Some(FULL)); let get = |id: &str| o.arr().iter().find(|e| e.get("id").and_then(|i| i.str()) == Some(id)).cloned();
        assert_eq!(get("fps").unwrap().get("v").unwrap().int(), Some(0)); assert!(get("cas").unwrap().get("v").map_or(false, |v| matches!(v, V::Num(f) if (*f - 0.8).abs() < 1e-9)));
        assert_eq!(get("reflex").unwrap().get("v").unwrap().bool(), Some(false)); assert_eq!(get("antilag").unwrap().get("v").unwrap().bool(), Some(false));
        assert!(get("hdr").is_none() && get("sgTexture").is_none()); assert_eq!(opts_state(None).arr().len(), 0);
    }
    #[test]
    fn a_setting_is_written_the_way_the_line_was_written() {
        let out = edit_opts(FULL, &[(idx("fps"), V::Int(144)), (idx("cas"), V::Num(0.55)), (idx("sampling"), V::Int(4)), (idx("vsync"), V::Bool(true)), (idx("reflex"), V::Bool(true)), (idx("antilag"), V::Bool(true)), (idx("sgShadow"), V::Int(1)), (idx("screenpct"), V::Int(75))]);
        for l in ["FrameRateLimit=144.000000\r\n", "CASSharpness=0.550000\r\n", "SuperSamplingQuality=4\r\n", "bUseVSync=True\r\n", "bNvidiaReflex=True\r\n", "bAMDAntiLag2=1\r\n", "sg.ShadowQuality=1\r\n", "  ScreenPercentage=75.000000\r\n"] { assert!(out.contains(l), "{l:?} in {out:?}"); }
        assert!(out.starts_with("[/Script/Engine.GameUserSettings]\r\nbUseVSync=True\r\n\r\n[/Script/Marvel"), "the engine's own line is left alone");
        assert_eq!(out.lines().count(), FULL.lines().count()); assert!(!out.contains("\r\r"));
        let back = edit_opts(&out, &[(idx("fps"), V::Int(0)), (idx("cas"), V::Num(0.8)), (idx("sampling"), V::Int(2)), (idx("vsync"), V::Bool(false)), (idx("reflex"), V::Bool(false)), (idx("antilag"), V::Bool(false)), (idx("sgShadow"), V::Int(3)), (idx("screenpct"), V::Int(100))]);
        assert_eq!(back, FULL.replace("  ScreenPercentage = 100.000000", "  ScreenPercentage=100.000000").replace("bNvidiaReflex=false", "bNvidiaReflex=False"));   // only the spelling of a switch we wrote is normalised
    }
    #[test]
    fn a_setting_without_a_line_is_not_added() {
        assert_eq!(edit_opts(FULL, &[(idx("hdr"), V::Bool(true)), (idx("sgTexture"), V::Int(1))]), FULL);
        assert_eq!(edit_opts(FULL, &[]), FULL);
    }
    #[test]
    fn nothing_to_write_returns_the_file_unchanged() { assert_eq!(edit(INI, None, None, None), INI); }
}
