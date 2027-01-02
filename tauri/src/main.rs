//! Rivals Mods Suite, Tauri shell. The window shows the hub page (built into the exe); the interface itself is read from loose files in `ui/` next to the exe
//! through the `rms` protocol, so a patch is "replace some files". Everything the interface asks for goes through the `ipc` command to rms_core::ipc.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::http::{Request, Response};
use tauri::{Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;

struct State(Arc<App>);

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8", Some("js") => "text/javascript; charset=utf-8", Some("css") => "text/css; charset=utf-8", Some("json") => "application/json",
        Some("svg") => "image/svg+xml", Some("png") => "image/png", Some("jpg") | Some("jpeg") => "image/jpeg", Some("webp") => "image/webp", Some("woff2") => "font/woff2", Some("woff") => "font/woff", Some("txt") => "text/plain; charset=utf-8", _ => "application/octet-stream",
    }
}
/// serves ui/<path> (never anything outside it)
fn serve(ui: &Path, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = req.uri().path().trim_start_matches('/'); let rel: PathBuf = path.split('/').filter(|s| !s.is_empty()).map(|s| percent_decode(s)).collect();
    let bad = rel.components().any(|c| !matches!(c, std::path::Component::Normal(_)));
    let file = ui.join(&rel);
    match if bad { None } else { std::fs::read(&file).ok() } {
        Some(b) => Response::builder().header("Content-Type", mime(&file)).header("Cache-Control", "no-cache").body(b).unwrap(),
        None => Response::builder().status(404).header("Content-Type", "text/plain").body(format!("not found: {path}").into_bytes()).unwrap(),
    }
}
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut o = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() { if b[i] == b'%' && i + 2 < b.len() { if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { o.push(v); i += 3; continue; } } o.push(b[i]); i += 1; }
    String::from_utf8_lossy(&o).to_string()
}

fn open_path(p: &str) -> bool {
    #[cfg(windows)] let r = std::process::Command::new("explorer").arg(p).spawn();
    #[cfg(not(windows))] let r = std::process::Command::new("xdg-open").arg(p).spawn();
    r.is_ok()
}
fn jstr(s: &str) -> String { V::s(s).dump() }

/// the channels that need the window or a native dialog; None = not one of those, the core answers it
fn native(win: &WebviewWindow, app: &Arc<App>, ch: &str, a: &[V]) -> Option<String> {
    let s = |i: usize| a.get(i).and_then(|v| v.str()).unwrap_or("").to_string();
    Some(match ch {
        "win:do" => {
            match s(0).as_str() {
                // the pages ask for this when the title bar is pulled: they run in frames, where a CSS or data-tauri drag region does nothing
                "drag" => { let _ = win.start_dragging(); }
                "minimize" => { let _ = win.minimize(); }
                "maximize" => { if win.is_maximized().unwrap_or(false) { let _ = win.unmaximize(); } else { let _ = win.maximize(); } }
                "close" => { let _ = win.close(); }
                "quit" => { win.app_handle().exit(0); }
                "reload" => { let _ = win.eval("location.reload()"); }
                #[cfg(debug_assertions)] "devtools" => { win.open_devtools(); }
                z @ ("zoomIn" | "zoomOut" | "zoomReset") => {
                    let cur = match app.load_settings().get("zoom") { Some(V::Int(i)) => *i as f64, Some(V::Num(f)) => *f, _ => 1.0 };
                    let f = match z { "zoomIn" => (cur + 0.1).min(2.0), "zoomOut" => (cur - 0.1).max(0.6), _ => 1.0 }; let f = (f * 100.0).round() / 100.0;
                    let _ = win.set_zoom(f); app.save_settings(&V::obj_of(vec![("zoom", V::Num(f))]));
                }
                _ => {}
            }
            "null".into()
        }
        "dialog:folder" => {
            let mut b = win.app_handle().dialog().file().set_title(s(0)); if !s(1).is_empty() { b = b.set_directory(s(1)); }
            match b.blocking_pick_folder().and_then(|p| p.into_path().ok()) { Some(p) => jstr(&p.to_string_lossy()), None => "null".into() }
        }
        "dialog:file" => {
            let mut b = win.app_handle().dialog().file().set_title(s(0));
            for f in a.get(1).map(|v| v.arr()).unwrap_or(&[]) { let name = f.get("name").and_then(|x| x.str()).unwrap_or("Files").to_string(); let exts: Vec<String> = f.get("extensions").map(|e| e.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default(); let r: Vec<&str> = exts.iter().map(|x| x.as_str()).collect(); b = b.add_filter(name, &r); }
            match b.blocking_pick_file().and_then(|p| p.into_path().ok()) { Some(p) => jstr(&p.to_string_lossy()), None => "null".into() }
        }
        "shell:open" => { let p = s(0); if !p.is_empty() && Path::new(&p).exists() { open_path(&p).to_string() } else { "false".into() } }
        "mods:open" => { let e = app.env(); let m = e.get("modsDir").and_then(|v| v.str()).unwrap_or("").to_string(); if !m.is_empty() && Path::new(&m).exists() { open_path(&m).to_string() } else { "false".into() } }
        _ => return None,
    })
}

#[tauri::command]
async fn ipc(window: WebviewWindow, state: tauri::State<'_, State>, channel: String, args: String) -> Result<String, String> {
    let app = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let a = match json::parse(&args) { Ok(V::Arr(a)) => a, _ => vec![] };
        if let Some(r) = native(&window, &app, &channel, &a) { return r; }
        app.handle(&channel, &args)
    }).await.map_err(|e| e.to_string())
}

/// the dialogs the core asks for (rms_core::ipc::App::dialog): "open" | "folder" | "save" -> { canceled, paths }
fn core_dialog(app: &tauri::AppHandle, kind: &str, o: &V) -> V {
    let s = |k: &str| o.get(k).and_then(|x| x.str()).unwrap_or("").to_string();
    let (title, dp) = (s("title"), s("defaultPath")); let mut b = app.dialog().file(); if !title.is_empty() { b = b.set_title(title); }
    if kind == "save" { let p = Path::new(&dp); if let Some(par) = p.parent().filter(|x| !x.as_os_str().is_empty() && x.exists()) { b = b.set_directory(par); } if let Some(n) = p.file_name() { b = b.set_file_name(n.to_string_lossy().to_string()); } }
    else if !dp.is_empty() && Path::new(&dp).is_dir() { b = b.set_directory(&dp); }
    for f in o.get("filters").map(|v| v.arr()).unwrap_or(&[]) {
        let name = f.get("name").and_then(|x| x.str()).unwrap_or("Files").to_string(); let exts: Vec<String> = f.get("extensions").map(|e| e.arr().iter().filter_map(|x| x.str()).filter(|x| *x != "*").map(String::from).collect()).unwrap_or_default();
        if !exts.is_empty() { let r: Vec<&str> = exts.iter().map(|x| x.as_str()).collect(); b = b.add_filter(name, &r); }
    }
    let paths: Vec<String> = match kind {
        "folder" => b.blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default(),
        "save" => b.blocking_save_file().and_then(|p| p.into_path().ok()).map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default(),
        _ if o.get("multi").and_then(|x| x.bool()) == Some(true) => b.blocking_pick_files().map(|v| v.into_iter().filter_map(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()).collect()).unwrap_or_default(),
        _ => b.blocking_pick_file().and_then(|p| p.into_path().ok()).map(|p| vec![p.to_string_lossy().to_string()]).unwrap_or_default(),
    };
    V::obj_of(vec![("canceled", V::Bool(paths.is_empty())), ("paths", V::strs(&paths))])
}

fn appdata() -> PathBuf {
    if let Some(p) = std::env::var_os("APPDATA") { return PathBuf::from(p); }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")).unwrap_or_else(|| PathBuf::from("."))
}

static PAYLOAD: &[u8] = include_bytes!("../payload.bin");
/// the interface and engine files inside the exe -> <data>/runtime (again only when they changed); returns the folder that holds ui/ and engine/
fn unpack(data_dir: &Path) -> Option<PathBuf> {
    if PAYLOAD.is_empty() { return None; }
    let root = data_dir.join("runtime"); let mut h = 0xcbf29ce484222325u64; for &b in PAYLOAD { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    let stamp = format!("{h:016x}-{}", PAYLOAD.len()); let sf = root.join(".stamp");
    if std::fs::read_to_string(&sf).map(|x| x == stamp).unwrap_or(false) && root.join("ui").is_dir() { return Some(root); }
    let _ = std::fs::remove_dir_all(&root); let mut o = 0usize; let p = PAYLOAD;
    while o + 2 <= p.len() {
        let nl = u16::from_le_bytes([p[o], p[o + 1]]) as usize; o += 2; let name = String::from_utf8_lossy(&p[o..o + nl]).to_string(); o += nl;
        let n = u32::from_le_bytes([p[o], p[o + 1], p[o + 2], p[o + 3]]) as usize; o += 4; let dest = name.split('/').fold(root.clone(), |d, x| d.join(x));
        if let Some(d) = dest.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(&dest, &p[o..o + n]); o += n;
    }
    let _ = std::fs::write(&sf, stamp); Some(root)
}

fn main() {
    let exe = std::env::current_exe().unwrap_or_default(); let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let data_dir0 = appdata().join("Rivals Mods Suite");
    let ui = unpack(&data_dir0).map(|r| r.join("ui")).unwrap_or_else(|| exe_dir.join("ui")); let version = std::fs::read_to_string(ui.join("version.txt")).unwrap_or_default().trim().to_string();
    let app_data = appdata(); let data_dir = app_data.join("Rivals Mods Suite");     // the same folder the Electron app uses: settings, caches and backups carry over
    let ui_for_proto = ui.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("rms", move |_ctx, req| serve(&ui_for_proto, &req))
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(move |tauri_app| {
            let handle = tauri_app.handle().clone();
            let emit: Arc<dyn Fn(&str, &str) + Send + Sync> = Arc::new(move |ev, payload| { let _ = handle.emit(ev, payload.to_string()); });
            let core = App::new_arc(Paths { data_dir, app_data, app_dir: ui.clone(), exe_dir, resources: None, version }, emit);
            { let h = tauri_app.handle().clone(); core.set_dialogs(Arc::new(move |kind, o| core_dialog(&h, kind, o))); }
            tauri_app.manage(State(core.clone()));
            core.start();
            if let Some(w) = tauri_app.get_webview_window("main") {
                let w2 = w.clone(); let c2 = core.clone();
                w.on_window_event(move |e| { if let WindowEvent::Destroyed = e { c2.stop_all(); } if let WindowEvent::Resized(_) = e { let m = w2.is_maximized().unwrap_or(false); (c2.emit)("win:state", &V::obj_of(vec![("maximized", V::Bool(m))]).dump()); } });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Rivals Mods Suite");
}
