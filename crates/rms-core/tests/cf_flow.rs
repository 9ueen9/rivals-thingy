//! The Conflicts channels (cf:check, cf:last), the one-task-at-a-time lock, Refresh and the after-build check, against fake-cli.
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn j(t: &str) -> V { json::parse(t).unwrap() }
fn bs(v: &V, k: &str) -> bool { v.get(k).and_then(|x| x.bool()).unwrap_or(false) }
fn st<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
fn len(v: &V, a: &str, b: &str) -> usize { v.get(a).and_then(|x| x.get(b)).map_or(0, |x| x.arr().len()) }

#[test]
fn conflicts_flow() {
    let base = std::env::temp_dir().join(format!("rms-cf-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap();
    let game = base.join("game"); fs::create_dir_all(game.join("MarvelGame").join("Marvel").join("Content").join("Paks")).unwrap();
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, p| ev.lock().unwrap().push((e.to_string(), json::parse(p).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let rep = base.join("report.json");
    let doc = |mods_scanned: i64, c: &str| format!("{{\n  \"mods_scanned\": {mods_scanned},\n  \"asset_conflicts\": [{c}],\n  \"groups\": []\n}}\n");
    let one = |asset: &str, mods: &[&str]| format!("{{\"asset\":\"{asset}\",\"mods\":{},\"overrides_game\":false}}", V::strs(mods).dump());

    // nothing set up yet
    assert_eq!(st(&call("cf:check", "[]"), "error"), "rivals-cli.exe was not found. Set it in Settings.");
    assert!(bs(&call("cf:last", "[]"), "none"));
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&tools.to_string_lossy()))]));
    assert_eq!(st(&call("cf:check", "[]"), "error"), "The Marvel Rivals folder was not found. Set it in Settings.");
    app.save_settings(&V::obj_of(vec![("gameRoot", V::s(&game.to_string_lossy()))]));
    std::env::set_var("FAKE_CONFLICTS_FILE", &rep);

    // a report: one real conflict, one merged (No Shake + a Skin Swap mod)
    fs::write(&rep, doc(4, &format!("{},{}", one("a.uasset", &["zzNoShake_9999999_P", "zSwap_9999999_P"]), one("b.uasset", &["Other_100_P", "zzNoShake_9999999_P"])))).unwrap();
    fs::create_dir_all(base.join("u")).unwrap(); fs::write(base.join("u").join("swap-mods.json"), "{\"names\":[\"zSwap_9999999_P\"]}").unwrap();
    let r = call("cf:check", "[]");
    assert!(bs(&r, "ok"), "{r:?}"); assert_eq!(len(&r, "result", "merged"), 1); assert_eq!(len(&r, "result", "real"), 1);
    assert_eq!(r.get("result").and_then(|x| x.get("scanned")).and_then(|x| x.int()), Some(4));
    assert_eq!(r.get("names").and_then(|n| n.get("swap")).map(|x| x.dump()), Some("[\"zSwap_9999999_P\"]".to_string()));
    let at = r.get("at").and_then(|x| x.int()).unwrap(); assert!(at > 1_600_000_000_000);
    let last = call("cf:last", "[]"); assert!(bs(&last, "ok")); assert_eq!(last.get("at").and_then(|x| x.int()), Some(at)); assert_eq!(last.get("result").map(|x| x.dump()), r.get("result").map(|x| x.dump()));
    let saved = fs::read_to_string(base.join("u").join("conflicts-last.json")).unwrap(); assert!(saved.starts_with("{\n \"at\": ") && saved.contains("\"report\""), "{saved}");
    // the lock is free again and a scan raised no build-state events
    assert!(app.acquire("swapper", "build").is_ok()); app.release("swapper");

    // the CLI fails / prints something else
    std::env::set_var("FAKE_CONFLICTS_FAIL", "boom");
    let r = call("cf:check", "[]"); assert_eq!(st(&r, "error"), "rivals-cli: boom"); assert!(r.get("busy").is_none());
    std::env::remove_var("FAKE_CONFLICTS_FAIL");
    fs::write(&rep, "{\"nothing\": 1}").unwrap(); assert_eq!(st(&call("cf:check", "[]"), "error"), "rivals-cli returned no conflict report");
    fs::write(&rep, doc(1, "")).unwrap(); let r = call("cf:check", "[]"); assert_eq!(st(r.get("result").unwrap(), "summary"), "1 switched-on mod in ~mods: at least two are needed for a conflict.");

    // another tool holds the lock
    events.lock().unwrap().clear();
    app.acquire("swapper", "build").unwrap();
    let r = call("cf:check", "[]"); assert_eq!(st(&r, "error"), "Another task is running in Skin Swap. Wait for it to finish."); assert!(bs(&r, "busy"));
    assert_eq!(call("scan:refresh", "[\"conflicts\"]").dump(), "{\"state\":\"other\",\"by\":\"Skin Swap\"}");
    assert_eq!(call("scan:refresh", "[\"swapper\"]").dump(), "{\"state\":\"build\"}");
    assert!(app.acquire("swapper", "build").unwrap_err().contains("Another task is running.") && app.acquire("noshake", "build").unwrap_err().contains("running in Skin Swap"));
    app.release("swapper");
    { let e = events.lock().unwrap(); let mine: Vec<String> = e.iter().filter(|x| x.0 == "task:event:swapper").map(|x| format!("{}:{}", st(&x.1, "type"), st(&x.1, "line"))).collect();
      assert_eq!(mine.len(), 3, "{mine:?}"); assert_eq!(mine[0], "build-state:"); assert!(mine[1].starts_with("log:Finished in ")); assert_eq!(mine[2], "build-state:"); }
    assert_eq!(call("scan:refresh", "[\"swapper\"]").dump(), "{\"state\":\"idle\"}");

    // Refresh stops a running check
    std::env::set_var("FAKE_CONFLICTS_SLEEP", "4000");
    let a2 = app.clone(); let t0 = Instant::now(); let h = std::thread::spawn(move || j(&a2.handle("cf:check", "[]")));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(call("scan:refresh", "[\"conflicts\"]").dump(), "{\"state\":\"stopped\"}");
    let r = h.join().unwrap(); assert!(bs(&r, "cancelled"), "{r:?}"); assert!(t0.elapsed() < Duration::from_millis(3500), "the CLI was not stopped");
    std::env::remove_var("FAKE_CONFLICTS_SLEEP");
    let r = call("cf:check", "[]"); assert!(bs(&r, "ok"), "a new check works after a cancel: {r:?}");

    // after a build: the check runs by itself when Settings asks for it, and tells the page
    fs::write(&rep, doc(3, &one("c.uasset", &["A_1_P", "B_1_P"]))).unwrap();
    app.save_settings(&V::obj_of(vec![("cfAfterBuild", V::Bool(false))])); events.lock().unwrap().clear();
    app.acquire("swapper", "build").unwrap(); app.release("swapper"); std::thread::sleep(Duration::from_millis(1500));
    assert!(!events.lock().unwrap().iter().any(|e| e.0 == "task:event:conflicts"), "off: no check");
    app.save_settings(&V::obj_of(vec![("cfAfterBuild", V::Bool(true))]));
    app.acquire("swapper", "build").unwrap(); app.release("swapper");
    let t0 = Instant::now(); let got = loop { if let Some(e) = events.lock().unwrap().iter().find(|e| e.0 == "task:event:conflicts") { break Some(e.1.clone()); } if t0.elapsed() > Duration::from_secs(8) { break None; } std::thread::sleep(Duration::from_millis(50)); };
    let e = got.expect("the page got a report after the build"); assert_eq!(st(&e, "type"), "report"); assert!(bs(&e, "ok")); assert_eq!(len(&e, "result", "real"), 1);
    let _ = fs::remove_dir_all(&base);
}
