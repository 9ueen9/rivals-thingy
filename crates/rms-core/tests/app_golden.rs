//! Runs tests/app/scenario.txt (settings file, environment detection, page list, tab) with the Rust port and compares with what core.js + main.js produced (gen-golden-app.js).
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn t() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("app") }
fn s(p: &Path) -> String { p.to_string_lossy().to_string() }

#[test]
fn settings_and_environment_match_core_js() {
    let base = std::env::temp_dir().join(format!("rms-app-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let r = base.join("r").join("x"); fs::create_dir_all(&r).unwrap(); let rs = s(&r).replace('\\', "/");
    let events: Arc<Mutex<Vec<(String, String)>>> = Default::default(); let ev = events.clone();
    let app = App::new(Paths { data_dir: r.join("userData"), app_data: r.join("appData"), app_dir: r.join("app"), exe_dir: r.join("exe"), resources: Some(r.join("resources")), version: "9.9.9".into() }, Arc::new(move |e, p| ev.lock().unwrap().push((e.to_string(), p.to_string()))));
    // the Node side is run on the same layout, with the root in "$R"; paths come back with this machine's separators, so compare with "\" turned into "/"
    let sub = |x: &str| x.replace("$R", &rs);
    // paths the Rust side builds with join() use "\\" on Windows and the JSON text doubles it ("\\\\"): turn those into "/" (single backslashes are JSON escapes like \\n and stay)
    let norm = |x: &str| { let y = if cfg!(windows) { x.replace("\\\\", "/") } else { x.to_string() }; y.replace(&rs, "$R") };
    let mut out: Vec<String> = vec![];
    let line = |out: &mut Vec<String>, k: &str, v: &str| out.push(format!("{k} {}", norm(v)));
    for raw in fs::read_to_string(t().join("scenario.txt")).unwrap().lines().filter(|l| !l.is_empty()) {
        if raw.starts_with("##") { out.push(raw.to_string()); continue; }
        let (op, rest) = raw.split_once(' ').unwrap_or((raw, ""));
        match op {
            "mk" => { let (f, c) = rest.split_once(' ').unwrap(); let p = r.join(f); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(&p, sub(c)).unwrap(); out.push(format!("mk {f}")); }
            "mkdir" => { fs::create_dir_all(r.join(rest)).unwrap(); out.push(raw.to_string()); }
            "rmr" => { let _ = fs::remove_dir_all(r.join(rest)); out.push(raw.to_string()); }
            "settings-file" => { fs::create_dir_all(r.join("userData")).unwrap(); fs::write(r.join("userData/settings.json"), sub(rest)).unwrap(); out.push("settings-file".into()); }
            "save" => { let v = app.save_settings(&json::parse(&sub(rest)).unwrap()); line(&mut out, "save", &v.dump()); }
            "set" => {
                let patch = json::parse(&sub(rest)).unwrap(); events.lock().unwrap().clear(); let sv = app.settings_set(&patch);
                let changed: Vec<V> = events.lock().unwrap().iter().filter(|e| e.0 == "settings:changed").flat_map(|e| json::parse(&e.1).unwrap().arr().to_vec()).collect();
                line(&mut out, "set", &V::obj_of(vec![("changed", V::Arr(changed)), ("s", sv)]).dump());
            }
            "load" => line(&mut out, "load", &app.load_settings().dump()),
            "file" => { let f = r.join("userData/settings.json"); out.push(format!("file {}", norm(&if f.exists() { V::s(&fs::read_to_string(&f).unwrap()).dump() } else { "none".to_string() }))); }
            "env" => line(&mut out, "env", &app.env().dump()),
            "get" => line(&mut out, &format!("get {rest}"), &app.settings_get(rest).dump()),
            "tab-set" => { let res = json::parse(&app.handle("shell:tab:set", &V::Arr(vec![V::s(rest)]).dump())).unwrap(); line(&mut out, "tab-set", res.str().unwrap()); }
            "tab-get" => line(&mut out, "tab-get", &sstr(&app.load_settings(), "tab")),
            _ => panic!("op {op}"),
        }
    }
    let _ = fs::remove_dir_all(&base);
    let want: Vec<String> = fs::read_to_string(t().join("golden.txt")).unwrap().lines().map(String::from).collect();
    if let Some(i) = out.iter().zip(&want).position(|(a, b)| a != b) { panic!("line {}:\n  rust: {}\n  js:   {}", i + 1, out[i], want[i]); }
    assert_eq!(out.len(), want.len());
}
fn sstr(v: &V, k: &str) -> String { v.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }

#[test]
fn channels_answer_like_the_electron_handlers() {
    let base = std::env::temp_dir().join(format!("rms-app2-{}", std::process::id())); let _ = fs::remove_dir_all(&base); fs::create_dir_all(&base).unwrap();
    let app = App::new(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.2.3".into() }, Arc::new(|_, _| {}));
    assert_eq!(app.handle("nope:nothing", "[]"), "{\"error\":\"not ported yet: nope:nothing\"}");
    assert!(app.handle("settings:get", "[\"swapper\"]").contains("\"version\":\"1.2.3\""));
    assert_eq!(app.handle("scan:refresh", "[\"swapper\"]"), "{\"state\":\"idle\"}");
    assert_eq!(app.handle("fs:exists", &V::Arr(vec![V::s(&s(&base))]).dump()), "true");
    assert_eq!(app.handle("fs:exists", "[\"\"]"), "false");
    assert_eq!(app.handle("shell:side", "[10]"), "null"); assert_eq!(app.handle("layout:get", "[]"), "{\"side\":56}");
    assert_eq!(app.handle("shell:side", "[999]"), "null"); assert_eq!(app.handle("layout:get", "[]"), "{\"side\":208}");
    assert!(app.handle("settings:get", "{bad").contains("bad arguments"));
    // Launch Game / Copy log channels
    assert_eq!(app.handle("game:state", "[]"), "{\"running\":false,\"ready\":false}");
    assert_eq!(app.handle("game:launch", "[]"), "{\"ok\":false,\"error\":\"Set the game folder in Settings first.\"}");
    let g = base.join("game"); fs::create_dir_all(g.join("MarvelGame/Marvel/Content/Paks")).unwrap();
    app.handle("settings:set", &V::Arr(vec![V::obj_of(vec![("gameRoot", V::s(&s(&g)))])]).dump());
    assert_eq!(app.handle("game:state", "[]"), "{\"running\":false,\"ready\":true}");
    assert_eq!(app.handle("game:launch", "[]"), "{\"ok\":false,\"error\":\"Could not tell if the game is from Steam, Epic or Loading Bay.\"}");
    assert_eq!(fs::read_to_string(g.join("launch_record")).unwrap(), "0", "the launcher is skipped before the store is asked");
    #[cfg(not(windows))] assert_eq!(app.handle("clipboard:write", "[\"text\"]"), "false");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn usmap_names_match_lib_usmap_js() {
    use rms_core::ipc::{build_of, newest};
    for (n, b) in [("5.3.2-123456.usmap", 123456), ("5.3.2-12345.usmap", 0), ("x5.3.2-1234567.usmap", 1234567), ("15.3.2-1234567.usmap", 0), ("5.3.2-123456789.usmap", 12345678), ("5.3.2123456.usmap", 123456), ("5.3.2--1234567", 0), ("abc", 0),
        ("5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap", 4042190), ("a_5.3.2-4042190", 4042190)] { assert_eq!(build_of(n), b, "{n}"); }
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>(); let none = Default::default();
    assert_eq!(newest(&v(&["5.3.2-4100000+PY.usmap", "5.3.2-4100000.usmap", "5.3.2-4099999.usmap"]), &none), "5.3.2-4100000.usmap");
    assert_eq!(newest(&v(&["b5.3.2-4100000.usmap", "a5.3.2-4100000.usmap"]), &none), "a5.3.2-4100000.usmap");
    assert_eq!(newest(&v(&["PY_5.3.2-4100000.usmap", "py_5.3.2-4100000.usmap", "5.3.2-1111111.USMAP", "5.3.2-1111111.txt"]), &none), "5.3.2-1111111.USMAP");
    let skip: std::collections::HashSet<String> = ["5.3.2-4100000.usmap".to_string()].into();
    assert_eq!(newest(&v(&["5.3.2-4100000.usmap", "5.3.2-4000000.usmap"]), &skip), "5.3.2-4000000.usmap");
}
