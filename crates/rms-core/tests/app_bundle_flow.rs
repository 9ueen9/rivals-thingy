//! The Bundle channels (bd:*) against fake-cli: list, add / remove / reorder, overlaps, build, switching the originals off, unbundle, check.
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn j(t: &str) -> V { json::parse(t).unwrap() }
fn st<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }
fn p(x: &Path) -> String { x.to_string_lossy().to_string() }
fn labels(v: &V, k: &str) -> Vec<String> { v.get(k).map(|a| a.arr().iter().map(|m| st(m, "label").to_string()).collect()).unwrap_or_default() }
fn put(store: &Path, m: &str, files: &[&str]) { for f in files { let d = store.join(m).join(f); fs::create_dir_all(d.parent().unwrap()).unwrap(); fs::write(d, m).unwrap(); } }

#[test]
fn bundle_flow() {
    let base = std::env::temp_dir().join(format!("rms-bd-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); fs::create_dir_all(game.join("MarvelGame").join("Marvel").join("Content").join("Paks")).unwrap();
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let dialog: Arc<Mutex<(bool, Vec<String>)>> = Arc::new(Mutex::new((true, vec![]))); let dl = dialog.clone();
    app.set_dialogs(Arc::new(move |_k, _o| { let d = dl.lock().unwrap(); V::obj_of(vec![("canceled", V::Bool(d.0)), ("paths", V::strs(&d.1))]) }));

    // nothing set up
    assert_eq!(call("bd:state", "[]").get("gameFound").and_then(|x| x.bool()), Some(false)); assert_eq!(st(&call("bd:build", "[]"), "error"), "rivals-cli.exe not found. Set the tools folder in Settings.");
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap"))))]));
    assert_eq!(call("bd:state", "[]").get("exists").and_then(|x| x.bool()), Some(false));

    // three mods in ~mods: the login panel is in two of them
    put(&store, "pps_9999999_P", &["Marvel/ProjectSigeon/WBP_Sigeon.uasset", "Marvel/ProjectSigeon/WBP_Sigeon.uexp", "Marvel/UI/Login/WBP_UIDPanel.uasset"]);
    put(&store, "FOVv2_9999999_P", &["FOV/BP_Fov.uasset", "Marvel/UI/Corona/WBP_HeroCorona.uasset"]);
    put(&store, "Menu_9999999_P", &["Menu/WBP_Menu.uasset", "Marvel/UI/Login/WBP_UIDPanel.uasset"]);
    put(&store, "Ini_9999999_P", &["Ini/a.uasset", "Config/Engine.ini"]);
    let r = call("bd:state", "[]"); assert!(bs(&r, "gameFound") && st(&r, "file") == "RivalsBundle_9999999_P" && bs(&r, "off"), "{r:?}");
    assert_eq!(r.get("installed").unwrap().arr().len(), 4); assert!(r.get("mods").unwrap().arr().is_empty());

    // add, in order; adding twice or a name that is not there changes nothing
    let r = call("bd:add", "[[\"pps_9999999_P\", \"FOVv2_9999999_P\", \"nope\", \"pps_9999999_p\"]]");
    assert_eq!(labels(&r, "mods"), ["pps_9999999_P", "FOVv2_9999999_P"]); assert!(r.get("overlaps").unwrap().arr().is_empty(), "no shared package yet");
    assert_eq!(r.get("mods").unwrap().arr()[0].get("files").and_then(|x| x.int()), Some(2));
    assert!(r.get("installed").unwrap().arr().iter().any(|m| st(m, "name") == "pps_9999999_P" && bs(m, "inBundle")));
    let r = call("bd:add", "[[\"Menu_9999999_P\"]]"); let ov = r.get("overlaps").unwrap().arr().to_vec(); assert_eq!(ov.len(), 1, "{r:?}");
    assert_eq!(st(&ov[0], "short"), "WBP_UIDPanel"); assert_eq!(ov[0].get("mods").unwrap().dump(), "[\"pps_9999999_P\",\"Menu_9999999_P\"]"); assert_eq!(st(&ov[0], "winner"), "Menu_9999999_P"); assert!(st(&ov[0], "note").contains("login panel"));
    // order decides the winner
    let id = st(&r.get("mods").unwrap().arr()[2], "id").to_string(); assert_eq!(id, "mods:menu_9999999_p");
    let r = call("bd:move", &format!("[{{\"id\":\"{id}\",\"dir\":-1}}]")); assert_eq!(labels(&r, "mods"), ["pps_9999999_P", "Menu_9999999_P", "FOVv2_9999999_P"]); assert_eq!(st(&r.get("overlaps").unwrap().arr()[0], "winner"), "Menu_9999999_P");
    let r = call("bd:move", &format!("[{{\"id\":\"{id}\",\"dir\":-1}}]")); assert_eq!(labels(&r, "mods"), ["Menu_9999999_P", "pps_9999999_P", "FOVv2_9999999_P"]); assert_eq!(st(&r.get("overlaps").unwrap().arr()[0], "winner"), "pps_9999999_P");
    let r = call("bd:move", &format!("[{{\"id\":\"{id}\",\"dir\":-1}}]")); assert_eq!(labels(&r, "mods")[0], "Menu_9999999_P", "cannot move past the top");
    let r = call("bd:remove", &format!("[\"{id}\"]")); assert_eq!(labels(&r, "mods"), ["pps_9999999_P", "FOVv2_9999999_P"]);

    // a mod downloaded as files: both the .utoc and the .ucas must be there
    let dl_dir = base.join("dl"); fs::create_dir_all(&dl_dir).unwrap(); fs::write(dl_dir.join("Extra_9999999_P.utoc"), "Marvel/Content/Extra/E1.uasset\nMarvel/UI/Login/WBP_UIDPanel.uasset\n").unwrap(); fs::write(dl_dir.join("Lone_9999999_P.utoc"), "x.uasset\n").unwrap();
    assert!(bs(&call("bd:add-files", "[]"), "canceled"));
    fs::write(dl_dir.join("Extra_9999999_P.ucas"), [1u8, 2, 3]).unwrap(); fs::write(dl_dir.join("Extra_9999999_P.pak"), [0u8]).unwrap();
    *dialog.lock().unwrap() = (false, vec![p(&dl_dir.join("Extra_9999999_P.pak")), p(&dl_dir.join("Lone_9999999_P.utoc"))]);
    let r = call("bd:add-files", "[]"); assert_eq!(labels(&r, "mods"), ["pps_9999999_P", "FOVv2_9999999_P", "Extra_9999999_P"], "{r:?}");
    assert_eq!(r.get("skipped").unwrap().arr().len(), 1); assert!(r.get("skipped").unwrap().arr()[0].str().unwrap().starts_with("Lone_9999999_P: needs"));
    assert!(base.join("u/MRSwapperData/bundle-sources/Extra_9999999_P/Extra_9999999_P.ucas").exists(), "copied into the app's folder");
    assert_eq!(r.get("overlaps").unwrap().arr().len(), 1, "the downloaded mod also adds to the login panel");
    let _ = call("bd:remove", &V::Arr(vec![V::s(st(&r.get("mods").unwrap().arr()[2], "id"))]).dump());   // the id of a file holds a path: escape it

    // build: not enough mods / a mod that vanished
    let one = call("bd:state", "[]"); assert_eq!(one.get("mods").unwrap().arr().len(), 2);
    let r = call("bd:name", "[\"My Bundle!\"]"); assert_eq!(st(&r, "name"), "MyBundle"); assert_eq!(st(&r, "file"), "MyBundle_9999999_P"); let _ = call("bd:name", "[\"\"]");
    // with a loose-file mod
    let r = call("bd:add", "[[\"Ini_9999999_P\"]]"); assert_eq!(r.get("mods").unwrap().arr()[2].get("loose").and_then(|x| x.int()), Some(1));
    let r = call("bd:build", "[]");
    assert!(bs(&r, "ok") && st(&r, "name") == "RivalsBundle_9999999_P", "{r:?}"); assert_eq!(r.get("files").and_then(|x| x.int()), Some(2 + 2 + 1));
    let b = store.join("RivalsBundle_9999999_P"); assert!(b.join("Marvel/ProjectSigeon/WBP_Sigeon.uasset").exists() && b.join("FOV/BP_Fov.uasset").exists() && b.join("Ini/a.uasset").exists());
    assert_eq!(r.get("disabled").unwrap().dump(), "[\"pps_9999999_P\",\"FOVv2_9999999_P\"]", "originals go off");
    assert_eq!(r.get("keptOn").unwrap().dump(), "[\"Ini_9999999_P\"]", "a mod with loose files stays on");
    assert!(store.join("pps_9999999_P/.disabled").exists() && store.join("FOVv2_9999999_P/.disabled").exists() && !store.join("Ini_9999999_P/.disabled").exists());
    let s = call("bd:state", "[]"); assert!(bs(&s, "exists")); assert_eq!(s.get("built").and_then(|b| b.get("mods")).map(|m| m.arr().len()), Some(3));
    assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:bundle" && st(&e.1, "line") == "Installed RivalsBundle_9999999_P in the game's ~mods folder"));
    assert!(app.acquire("bundle", "build").is_ok()); app.release("bundle");

    // the same mod twice later wins: Menu over pps in the login panel
    let _ = call("bd:remove", &format!("[\"{}\"]", "mods:ini_9999999_p")); let _ = call("bd:add", "[[\"Menu_9999999_P\"]]");
    let r = call("bd:build", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert_eq!(r.get("replaced").unwrap().dump(), "[\"WBP_UIDPanel\"]"); assert_eq!(fs::read_to_string(b.join("Marvel/UI/Login/WBP_UIDPanel.uasset")).unwrap(), "Menu_9999999_P", "the last mod wins");
    // a copy that fails stops the build with the mod's name
    std::env::set_var("FAKE_COPY_FAIL", "FOVv2"); let r = call("bd:build", "[]"); assert_eq!(st(&r, "error"), "FOVv2_9999999_P: error: could not copy FOVv2_9999999_P"); std::env::remove_var("FAKE_COPY_FAIL");
    assert!(app.acquire("bundle", "build").is_ok(), "a failed build lets go of the lock"); app.release("bundle");
    // fewer than two
    for id in ["mods:menu_9999999_p", "mods:fovv2_9999999_p"] { let _ = call("bd:remove", &format!("[\"{id}\"]")); } assert!(st(&call("bd:build", "[]"), "error").starts_with("Add at least two mods"));

    // check against the game
    let ov = base.join("ov.txt"); fs::write(&ov, "Overrides in RivalsBundle_9999999_P:\n  Game/Content/a.uasset  (Blueprint)\n    matches the game's current layout\n  Game/Content/b.uasset  (WidgetBlueprint)\n    the game's copy has a function this one lacks\n").unwrap(); std::env::set_var("FAKE_OVERRIDES_FILE", &ov);
    let r = call("bd:check", "[]"); assert!(bs(&r, "ok") && r.get("packages").and_then(|x| x.int()) == Some(2) && r.get("matching").and_then(|x| x.int()) == Some(1), "{r:?}");
    assert_eq!(r.get("stale").unwrap().arr().len(), 1); assert_eq!(st(&r.get("stale").unwrap().arr()[0], "short"), "b");

    // unbundle: the bundle goes, the originals come back
    let r = call("bd:unbundle", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert_eq!(r.get("enabled").unwrap().dump(), "[\"pps_9999999_P\",\"FOVv2_9999999_P\",\"Menu_9999999_P\"]", "every mod the bundle switched off comes back, also from the earlier build");
    assert!(!b.exists() && !store.join("pps_9999999_P/.disabled").exists() && !store.join("FOVv2_9999999_P/.disabled").exists() && !store.join("Menu_9999999_P/.disabled").exists());
    assert!(call("bd:state", "[]").get("built").map_or(true, |x| x.is_null()));
    // busy
    app.acquire("swapper", "build").unwrap(); assert_eq!(st(&call("bd:build", "[]"), "error"), "Another task is running in Skin Swap. Wait for it to finish."); app.release("swapper");
    let _ = fs::remove_dir_all(&base);
}
