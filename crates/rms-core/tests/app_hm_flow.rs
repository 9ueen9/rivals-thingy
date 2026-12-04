//! The Hitmarker channels (hm:*) against fake-cli: file dialogs, Load from game (cache, fallback, report), Install.
use rms_core::b64;
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn j(t: &str) -> V { json::parse(t).unwrap() }
fn st<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }
fn p(x: &Path) -> String { x.to_string_lossy().to_string() }
fn names(v: &V) -> Vec<String> { v.get("files").map(|f| f.arr().iter().map(|x| st(x, "name").to_string()).collect()).unwrap_or_default() }

#[test]
fn hitmarker_flow() {
    let base = std::env::temp_dir().join(format!("rms-hm-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); let paks = game.join("MarvelGame").join("Marvel").join("Content").join("Paks"); fs::create_dir_all(&paks).unwrap();
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let dialog: Arc<Mutex<(bool, Vec<String>)>> = Arc::new(Mutex::new((true, vec![]))); let dl = dialog.clone(); let seen: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let sn = seen.clone();
    app.set_dialogs(Arc::new(move |k, o| { sn.lock().unwrap().push((k.to_string(), o.clone())); let d = dl.lock().unwrap(); V::obj_of(vec![("canceled", V::Bool(d.0)), ("paths", V::strs(&d.1))]) }));

    // --- dialogs
    let f1 = base.join("pick").join("a.uasset"); let f2 = base.join("pick").join("a.uexp"); fs::create_dir_all(f1.parent().unwrap()).unwrap(); fs::write(&f1, [1u8, 2, 3]).unwrap(); fs::write(&f2, [9u8, 255]).unwrap();
    assert_eq!(call("hm:open-files", "[]").dump(), "[]");
    *dialog.lock().unwrap() = (false, vec![p(&f1), p(&f2)]);
    let r = call("hm:open-files", "[]"); assert_eq!(r.arr().len(), 2); assert_eq!(st(&r.arr()[0], "name"), "a.uasset"); assert_eq!(b64::from_v(r.arr()[0].get("data").unwrap()).unwrap(), vec![1, 2, 3]); assert_eq!(b64::from_v(r.arr()[1].get("data").unwrap()).unwrap(), vec![9, 255]);
    assert_eq!(st(&app.load_settings(), "hmLastOpenDir"), p(f1.parent().unwrap()));
    let _ = call("hm:open-files", "[]"); { let s = seen.lock().unwrap(); let (k, o) = s.last().unwrap(); assert_eq!(k, "open"); assert_eq!(st(o, "defaultPath"), p(f1.parent().unwrap())); assert_eq!(st(o, "title"), "Open the vanilla .uasset and .uexp files"); assert!(bs(o, "multi")); }

    *dialog.lock().unwrap() = (true, vec![]);
    assert_eq!(call("hm:save-zip", "[\"x\", {\"__u8\":\"AQID\"}]").dump(), "{\"ok\":false,\"canceled\":true}");
    let z = base.join("out").join("My Mod.zip"); fs::create_dir_all(z.parent().unwrap()).unwrap(); *dialog.lock().unwrap() = (false, vec![p(&z)]);
    let r = call("hm:save-zip", "[\"My: Mod?\", {\"__u8\":\"AQID\"}]"); assert!(bs(&r, "ok") && st(&r, "path") == p(&z)); assert_eq!(fs::read(&z).unwrap(), vec![1, 2, 3]); assert_eq!(st(&app.load_settings(), "hmLastSaveDir"), p(z.parent().unwrap()));
    { let s = seen.lock().unwrap(); let (k, o) = s.last().unwrap(); assert_eq!(k, "save"); assert!(st(o, "defaultPath").ends_with("My Mod.zip")); }
    assert_eq!(call("hm:save-zip", "[\"\", []]").get("ok").and_then(|x| x.bool()), Some(true)); { let s = seen.lock().unwrap(); assert!(st(&s.last().unwrap().1, "defaultPath").ends_with("Hitmarker Custom.zip")); }

    let dir = base.join("folder"); fs::create_dir_all(&dir).unwrap(); *dialog.lock().unwrap() = (false, vec![p(&dir)]);
    let r = call("hm:save-folder", "[\"Cool*Pack\", [{\"path\":\"Marvel/Content/UI/a.uasset\",\"data\":{\"__u8\":\"AQID\"}},{\"path\":\"b.txt\",\"data\":[104,105]}]]");
    assert!(bs(&r, "ok")); assert_eq!(st(&r, "path"), p(&dir.join("CoolPack"))); assert_eq!(fs::read(dir.join("CoolPack/Marvel/Content/UI/a.uasset")).unwrap(), vec![1, 2, 3]); assert_eq!(fs::read(dir.join("CoolPack/b.txt")).unwrap(), b"hi");
    let r = call("hm:save-folder", "[\"Bad\", [{\"path\":\"../evil.txt\",\"data\":[1]}]]"); assert_eq!(st(&r, "error"), "Unsafe path in export"); assert!(!dir.join("evil.txt").exists());
    assert_eq!(st(&call("hm:save-folder", "[\"Bad\", [{\"path\":\"C:/evil.txt\",\"data\":[1]}]]"), "error"), "Unsafe path in export");

    // --- scan: nothing set up
    assert_eq!(st(&call("hm:scan", "[]"), "error"), "rivals-cli.exe not found. Set the tools folder in Settings.");
    assert!(app.acquire("hitmarker", "scan").is_ok(), "the failed scan let go of the lock"); app.release("hitmarker");
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap"))))]));
    let ui = "Marvel/Content/UI/Reticle/WBP_Reticle_FeedBackUI_V2.uasset\nMarvel/Content/UI/Reticle/WBP_Reticle_Reload.uasset\nMarvel/Content/UI/Reticle/img_reticle_reload_bar.uasset\nMarvel/Content/UI/Other.uasset\n";
    fs::write(paks.join("pakchunkUI-WindowsClient.utoc"), ui).unwrap(); fs::write(paks.join("pakchunkOther-WindowsClient.utoc"), "Marvel/Content/Characters/x.uasset\n").unwrap();
    events.lock().unwrap().clear();
    let r = call("hm:scan", "[]"); assert!(!bs(&r, "cached") && r.get("error").is_none(), "{r:?}");
    let mut n = names(&r); n.sort(); assert_eq!(n, ["WBP_Reticle_FeedBackUI_V2.uasset", "WBP_Reticle_FeedBackUI_V2.uexp", "WBP_Reticle_Reload.uasset", "WBP_Reticle_Reload.uexp", "img_reticle_reload_bar.uasset", "img_reticle_reload_bar.uexp"]);
    assert_eq!(r.get("containers").map(|c| c.dump()), Some("[\"pakchunkUI-WindowsClient\"]".to_string())); assert!(r.get("at").and_then(|x| x.int()).unwrap() > 1_600_000_000_000);
    assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:hitmarker" && st(&e.1, "type") == "progress"), "progress reaches the page");
    assert!(base.join("u/MRSwapperData/hm-scan-report.txt").exists());
    let rep = fs::read_to_string(base.join("u/MRSwapperData/hm-scan-report.txt")).unwrap(); assert!(rep.starts_with("Searched: pakchunkUI-WindowsClient\r\nfound   WBP_Reticle_FeedBackUI_V2\r\nfound   WBP_Reticle_Reload\r\nfound   img_reticle_reload_bar\r\nMISSING img_reticle_reload_progressbg\r\n\r\nEverything matching"), "{rep}");
    let r2 = call("hm:scan", "[]"); assert!(bs(&r2, "cached") && !bs(&r2, "stale")); assert_eq!(r2.get("at").map(|x| x.dump()), r.get("at").map(|x| x.dump())); assert_eq!(names(&r2).len(), 6);
    let r3 = call("hm:scan", "[{\"force\":true}]"); assert!(!bs(&r3, "cached"));
    // the game folder is gone: the saved copy is used
    app.save_settings(&V::obj_of(vec![("gameRoot", V::s(&p(&base.join("nogame"))))]));
    let r4 = call("hm:scan", "[]"); assert!(bs(&r4, "cached") && bs(&r4, "stale") && st(&r4, "note") == "Game folder not found; using the saved copy.", "{r4:?}");
    assert!(call("hm:cache:clear", "[]").bool().unwrap()); assert!(!base.join("u/MRSwapperData/hm-game-extract").exists());
    assert_eq!(st(&call("hm:scan", "[]"), "error"), "Marvel Rivals folder not found. Set it in Settings (the folder that contains MarvelGame).");
    app.save_settings(&V::obj_of(vec![("gameRoot", V::s(&p(&game)))]));
    // the widgets moved out of the UI container: the other containers are searched
    fs::write(paks.join("pakchunkUI-WindowsClient.utoc"), "Marvel/Content/UI/Nothing.uasset\n").unwrap(); fs::write(paks.join("pakchunkOther-WindowsClient.utoc"), ui).unwrap(); events.lock().unwrap().clear();
    let r = call("hm:scan", "[]"); assert!(r.get("error").is_none(), "{r:?}"); assert_eq!(r.get("containers").map(|c| c.dump()), Some("[\"pakchunkOther-WindowsClient\",\"pakchunkUI-WindowsClient\"]".to_string()));
    assert!(events.lock().unwrap().iter().any(|e| st(&e.1, "line") == "Not found in the UI / HQ containers, searching the other containers..."));
    // not anywhere
    fs::write(paks.join("pakchunkOther-WindowsClient.utoc"), "Marvel/Content/UI/Reticle/WBP_Reticle_FeedBackUI_V2.uasset\n").unwrap();
    let r = call("hm:scan", "[{\"force\":true}]"); let e = st(&r, "error").to_string(); assert!(e.starts_with("Not found in the game files: WBP_Reticle_Reload. The game may have renamed or moved them; MRSwapperData\\hm-scan-report.txt lists what was found.The reticle widgets were not found in the game files."), "{e}");
    assert!(!base.join("u/MRSwapperData/hm-game-extract").exists(), "a failed scan leaves no half cache");
    // busy
    app.acquire("swapper", "build").unwrap(); assert_eq!(st(&call("hm:scan", "[]"), "error"), "Another task is running in Skin Swap. Wait for it to finish."); assert_eq!(st(&call("hm:install", "[\"x\", []]"), "error"), "Another task is running in Skin Swap. Wait for it to finish."); app.release("swapper");
    assert!(call("hm:cancel", "[]").bool().unwrap());

    // --- install
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    let r = call("hm:install", "[\"My Hit Marker\", [{\"path\":\"Marvel/Content/UI/WBP.uasset\",\"data\":{\"__u8\":\"AQID\"}},{\"path\":\"Marvel/Content/UI/WBP.uexp\",\"data\":[1]}]]");
    assert!(bs(&r, "ok") && bs(&r, "installed") && st(&r, "name") == "MyHitMarker_9999999_P", "{r:?}"); assert!(st(&r, "modsDir").ends_with("~mods"));
    assert_eq!(fs::read(store.join("MyHitMarker_9999999_P/Marvel/Content/UI/WBP.uasset")).unwrap(), vec![1, 2, 3]);
    assert!(r.get("lines").unwrap().arr().iter().any(|l| st(l, "line") == "Installed MyHitMarker_9999999_P in the game's ~mods folder" && st(l, "level") == "ok"));
    assert!(!base.join("u/work").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false), "the work folder is removed");
    let r = call("hm:install", "[\"Named_5_P\", [{\"path\":\"a.uasset\",\"data\":[1]}]]"); assert_eq!(st(&r, "name"), "Named_5_P");
    let r = call("hm:install", "[\"Bad\", [{\"path\":\"../x\",\"data\":[1]}]]"); assert_eq!(st(&r, "error"), "Unsafe path in export"); assert!(app.acquire("hitmarker", "build").is_ok()); app.release("hitmarker");
    let _ = fs::remove_dir_all(&base); let _: Option<PathBuf> = None;
}
