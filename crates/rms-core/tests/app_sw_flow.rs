//! The Skin Swap channels (swap:*) against fake-cli and the real Rust engine: ids list, scan, hero, preflight, build + install, the installed-mods list,
//! enable / check / delete, and the shared MVP table mod (sync, rename).
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
mod support;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn j(t: &str) -> V { json::parse(t).unwrap() }
fn st<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }
fn p(x: &Path) -> String { x.to_string_lossy().to_string() }
fn files(d: &Path) -> Vec<String> { let mut v: Vec<String> = fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default(); v.sort(); v }
fn copy_into(from: &Path, to: &Path) { fs::create_dir_all(to).unwrap(); for e in fs::read_dir(from).unwrap().flatten() { let t = to.join(e.file_name()); if e.path().is_dir() { copy_into(&e.path(), &t) } else { fs::copy(e.path(), t).unwrap(); } } }

#[test]
fn swap_flow() {
    let tests = support::root();
    let base = std::env::temp_dir().join(format!("rms-sw-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); let paks = game.join("MarvelGame/Marvel/Content/Paks"); fs::create_dir_all(&paks).unwrap();
    let mods = paks.join("~mods"); fs::create_dir_all(&mods).unwrap();
    // the game's MVP / skin tables (real table files from the fixtures) as one container
    let fx = base.join("fx"); for d in ["mvp", "skin", "voice"] { copy_into(&tests.join("tables").join(d), &fx); }
    fs::write(paks.join("pakchunk0-WindowsClient.utoc"), "Marvel/Content/Marvel/Data/DataTable/UI/HeroSkin/UIHeroMVPTable.uasset !fixture=UIHeroMVPTable\nMarvel/Content/Marvel/Data/DataTable/HeroGallery/UISkinTable.uasset !fixture=UISkinTable\nMarvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable.uasset !fixture=MarvelHeroSkinTable\nMarvel/Content/Marvel/Characters/1011/1011305/BP_1011305_ChildBP.uasset\nMarvel/Content/Marvel/Characters/1011/1011305/Animations/AS_Idle.uasset\n").unwrap();
    std::env::set_var("FAKE_FIXTURES", &fx); std::env::set_var("FAKE_TABLES_DIR", &fx);
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    let idsrc = base.join("ids-online.md"); let mut t = String::new();
    for i in 0..25 { t.push_str(&format!("| {} | Name{} | {} |\n", 1001 + i, i, 1001001 + i * 1000)); }
    for i in 0..150 { t.push_str(&format!("| {} | Skin{} |\n", 1001000 + 100 + i, i)); }
    fs::write(&idsrc, &t).unwrap(); std::env::set_var("RMS_IDS_FILE", &idsrc);
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let logs = || -> Vec<String> { events.lock().unwrap().iter().filter(|e| e.0 == "task:event:swapper" && st(&e.1, "type") == "log").map(|e| st(&e.1, "line").to_string()).collect() };
    let has_log = |pre: &str| logs().iter().any(|l| l.starts_with(pre));
    let user = base.join("u");
    let v1 = tests.join("swap/v1"); let v1ids = tests.join("swap/v1-ids.md");
    app.save_settings(&V::obj_of(vec![("source", V::s("vanilla")), ("vanilla", V::s(&p(&v1))), ("ids", V::s(&p(&v1ids))), ("autoUpdateIds", V::Bool(false)), ("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap")))), ("verify", V::Bool(false))]));

    // the engine is built in
    let r = call("swap:python:start", "[]"); assert!(bs(&r, "ok") && bs(&r, "builtin") && st(&r, "version") == "built-in", "{r:?}");

    // ids list: custom file first; the online copy once the custom one is cleared
    let r = call("swap:ids:info", "[]"); assert_eq!(st(&r, "kind"), "custom"); assert_eq!(st(&r, "path"), p(&v1ids));
    let r = call("swap:ids:update", "[]"); assert!(bs(&r, "ok") && r.get("heroes").unwrap().int() == Some(25) && r.get("skins").unwrap().int().unwrap() >= 100, "{r:?}");
    assert!(has_log("Hero names updated from GitHub (25 heroes"), "{:?}", logs());
    assert!(user.join("MRSwapperData/MarvelRivalsCharacterIDs.md").exists());
    fs::write(&idsrc, "not a list").unwrap(); let r = call("swap:ids:update", "[]"); assert_eq!(st(&r, "error"), "unexpected file format"); assert!(user.join("MRSwapperData/MarvelRivalsCharacterIDs.md").exists(), "the old copy is kept");
    app.save_settings(&V::obj_of(vec![("ids", V::s(""))])); let r = call("swap:ids:info", "[]"); assert_eq!(st(&r, "kind"), "online"); assert!(r.get("at").is_some() && r.get("meta").unwrap().get("heroes").is_some());
    app.save_settings(&V::obj_of(vec![("ids", V::s(&p(&v1ids)))]));
    let r = call("swap:ids:update", "[]"); assert_eq!(st(&r, "error"), "unexpected file format"); let r = call("swap:ids:info", "[]"); assert_eq!(st(&r, "kind"), "custom");

    // scan (vanilla folder): the engine describes the files
    let r = call("swap:scan", "[{}]"); assert!(r.get("error").is_none(), "{r:?}"); assert_eq!(st(&r, "source"), "vanilla"); assert_eq!(r.get("expected").unwrap().int(), Some(0));
    let hs = r.get("heroes").unwrap().arr(); assert_eq!(hs.len(), 1); assert_eq!(st(&hs[0], "id"), "9999"); assert_eq!(r.get("childBps").unwrap().int(), Some(4));
    app.save_settings(&V::obj_of(vec![("vanilla", V::s(&p(&base.join("nope"))))])); assert!(st(&call("swap:scan", "[{}]"), "error").starts_with("Choose the vanilla folder in Settings")); app.save_settings(&V::obj_of(vec![("vanilla", V::s(&p(&v1)))]));
    let r = call("swap:hero", "[{\"char\":\"9999\"}]"); assert!(r.get("error").is_none(), "{r:?}"); assert_eq!(st(&r, "id"), "9999"); assert!(!r.get("skins").unwrap().arr().is_empty());
    let r = call("swap:hero", "[{\"char\":\"9999\",\"light\":true}]"); assert!(bs(&r, "light"));
    let r = call("swap:preflight", "[{\"char\":\"9999\",\"newSkin\":\"302\"}]"); assert!(matches!(r, V::Arr(_)), "{r:?}");

    // build + install
    let r = call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"302\",\"name\":\"Test_302_9999999_P\"}]"); assert!(r.get("error").is_none(), "{r:?}\n{:?}", logs());
    assert!(bs(&r, "ok") && bs(&r, "installed") && bs(&r, "engineOk"), "{r:?}\n{:?}", logs()); assert_eq!(st(&r, "name"), "Test_302_9999999_P"); assert!(store.join("Test_302_9999999_P").exists(), "{:?}", files(&store));
    assert!(has_log("Building in a temporary folder, then installing with rivals-cli")); assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:swapper" && st(&e.1, "type") == "done"));
    assert!(user.join("swap-mods.json").exists() && fs::read_to_string(user.join("swap-mods.json")).unwrap().contains("Test_302_9999999_P"));
    assert!(fs::read_to_string(user.join("swap-sfx.json")).unwrap().contains("\"sfx\": \"302\""), "the sound choice is recorded for No Shake");
    let mj = j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()); assert!(mj.get("skipped").unwrap().arr().iter().any(|x| x.str() == Some("Test_302_9999999_P")), "a swap built without an MVP scene is noted: {mj:?}");
    assert!(!user.join("work").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false), "the temporary folder is gone");
    // bad names / missing settings
    assert_eq!(st(&call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"302\",\"name\":\"  \"}]"), "error"), "Give the mod a name.");
    assert!(st(&call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"302\",\"name\":\"NoSuffix\"}]"), "error").starts_with("The mod name must end with _9999999_P"));
    // the engine's own failure installs nothing
    let r = call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"999\",\"name\":\"Bad_999_9999999_P\"}]"); assert!(!store.join("Bad_999_9999999_P").exists(), "{r:?}");
    assert!(call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"302\",\"name\":\"Test_302_9999999_P\"}]").get("error").is_none());   // a rebuild of the same mod is fine

    // the mods list: the recorded mod is listed even though hero 9999 is not in the hero list
    for e in ["pak", "utoc", "ucas"] { fs::write(mods.join(format!("Test_302_9999999_P.{e}")), "xxxx").unwrap(); }
    fs::create_dir_all(store.join("Hulk_304_9999999_P")).unwrap(); for e in ["pak", "utoc"] { fs::write(mods.join(format!("Hulk_304_9999999_P.{e}")), "yy").unwrap(); }
    let r = call("swap:mods:list", "[]"); assert!(r.get("error").is_none(), "{r:?}"); let ms = r.get("mods").unwrap().arr();
    let t = ms.iter().find(|m| st(m, "name") == "Test_302_9999999_P").unwrap(); assert!(bs(t, "remembered")); assert_eq!(t.get("size").unwrap().int(), Some(12), "{t:?}");
    let h = ms.iter().find(|m| st(m, "name") == "Hulk_304_9999999_P").unwrap(); assert_eq!(st(h, "hero"), "1011"); assert_eq!(st(h, "heroName"), "Hulk"); assert_eq!(st(h, "skin"), "304"); assert_eq!(st(h, "target"), ""); assert!(!bs(h, "remembered"), "{h:?}");
    assert!(r.get("mvp").unwrap().is_null());
    // enable / disable
    let r = call("swap:mods:enable", "[{\"name\":\"Hulk_304_9999999_P\",\"on\":false}]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(mods.join("Hulk_304_9999999_P.pak.disabled").exists() && !mods.join("Hulk_304_9999999_P.pak").exists());
    let r = call("swap:mods:enable", "[{\"name\":\"hulk_304_9999999_p\",\"on\":true}]"); assert!(bs(&r, "ok") && mods.join("Hulk_304_9999999_P.pak").exists(), "{r:?}");
    assert_eq!(st(&call("swap:mods:enable", "[{\"name\":\"Nothing\",\"on\":true}]"), "error"), "files not found in ~mods");
    // check
    let r = call("swap:mods:broken", "[[\"Hulk_304_9999999_P\"]]"); assert_eq!(r.get("bad").unwrap().arr().len(), 0, "{r:?}");
    std::env::set_var("FAKE_CHECK_FAIL", "1"); let r = call("swap:mods:broken", "[[\"Hulk_304_9999999_P\"]]"); std::env::remove_var("FAKE_CHECK_FAIL"); assert_eq!(r.get("bad").unwrap().arr().len(), 1, "{r:?}");
    assert!(has_log("Checking 1 swap mod(s) with rivals-cli") && has_log("1/1: Hulk_304_9999999_P - BROKEN (") && has_log("Check done: 1 of 1 broken."), "{:?}", logs());
    // a build records the game files it was built from; when they change afterwards, Find broken says so (mods check alone cannot)
    let stamps = || j(&fs::read_to_string(user.join("swap-stamps.json")).unwrap_or_else(|_| "{}".into()));
    assert!(stamps().get("mods").and_then(|m| m.get("test_302_9999999_p")).is_some(), "the build recorded what it was built from: {:?}", stamps());
    let good = fs::read_to_string(user.join("swap-stamps.json")).unwrap();
    let old = good.replace(&format!("\"sig\": \"{}\"", st(stamps().get("mods").unwrap().get("test_302_9999999_p").unwrap(), "sig")), "\"sig\": \"old\"");
    assert!(old != good, "the test needs a game folder: {good}");
    if old != good {
        fs::write(user.join("swap-stamps.json"), &old).unwrap(); let r = call("swap:mods:broken", "[[\"Test_302_9999999_P\"]]");
        assert!(r.get("bad").unwrap().arr().iter().any(|b| st(b, "name") == "Test_302_9999999_P" && st(b, "why").contains("updated after it was built")), "{r:?}\n{:?}", logs());
        fs::write(user.join("swap-stamps.json"), &good).unwrap();
    }
    // with a saved extraction that is the game as it is now, a build records the hero's files and Find broken does not call the extraction older
    let cache_dir = user.join("MRSwapperData/game-extract"); let gp = p(&game);
    let sig = rms_core::extract::signature(&rms_core::extract::list_containers(&gp, false));
    fs::create_dir_all(cache_dir.join("Marvel/Content/Marvel/Characters/9999/9999001")).unwrap(); fs::write(cache_dir.join("Marvel/Content/Marvel/Characters/9999/9999001/9999001_ChildBP.uasset"), "header v1").unwrap();
    fs::write(cache_dir.join(".mrswapper-stamp.json"), format!("{{\"sig\": \"{sig}\", \"base\": true, \"heroes\": {{}}}}")).unwrap();
    let r = call("swap:build:start", "[{\"char\":\"9999\",\"newSkin\":\"302\",\"name\":\"Test_302_9999999_P\"}]"); assert!(bs(&r, "ok"), "{r:?}\n{:?}", logs());
    let rec_of = stamps().get("mods").unwrap().get("test_302_9999999_p").unwrap().clone(); assert!(!st(&rec_of, "digest").is_empty(), "the stamp holds the hero's files: {rec_of:?}");
    let n0 = logs().len(); let r = call("swap:mods:broken", "[[\"Test_302_9999999_P\"]]");
    assert!(r.get("bad").unwrap().arr().is_empty(), "built from the game as it is: {r:?}\n{:?}", logs()); assert!(!logs()[n0..].iter().any(|l| l.starts_with("The saved game extraction is older")), "{:?}", &logs()[n0..]);
    // a mod recorded without the hero's files (built while the extraction was older) but made from this very game gets them filled in on the next look
    let good2 = fs::read_to_string(user.join("swap-stamps.json")).unwrap(); let blank = good2.replace(&format!("\"digest\": \"{}\"", st(&rec_of, "digest")), "\"digest\": \"\""); assert!(blank != good2);
    fs::write(user.join("swap-stamps.json"), &blank).unwrap(); let _ = call("swap:mods:broken", "[[\"Test_302_9999999_P\"]]");
    assert_eq!(st(stamps().get("mods").unwrap().get("test_302_9999999_p").unwrap(), "digest"), st(&rec_of, "digest"), "the hero's files were filled in");
    // a hotfix changes the hero's file without changing the container sizes: the files tell, the container sizes do not
    fs::write(cache_dir.join("Marvel/Content/Marvel/Characters/9999/9999001/9999001_ChildBP.uasset"), "header v2").unwrap();
    let r = call("swap:mods:broken", "[[\"Test_302_9999999_P\"]]");
    assert!(r.get("bad").unwrap().arr().iter().any(|b| st(b, "name") == "Test_302_9999999_P" && st(b, "why").contains("files of this hero changed")), "{r:?}\n{:?}", logs());
    fs::write(cache_dir.join("Marvel/Content/Marvel/Characters/9999/9999001/9999001_ChildBP.uasset"), "header v1").unwrap();
    // when the game itself moved on (the extraction is older) the container sizes decide, and Find broken says the extraction is older
    fs::write(cache_dir.join(".mrswapper-stamp.json"), "{\"sig\": \"older\", \"base\": true, \"heroes\": {}}").unwrap(); let n0 = logs().len(); let _ = call("swap:mods:broken", "[[\"Test_302_9999999_P\"]]");
    assert!(logs()[n0..].iter().any(|l| l.starts_with("The saved game extraction is older")), "{:?}", &logs()[n0..]); fs::remove_file(cache_dir.join(".mrswapper-stamp.json")).unwrap();
    // fix: a name that does not show hero and skin cannot be rebuilt; the others are built again and checked; the progress goes to the log
    let r = call("swap:mods:fix", "[[\"Test_302_9999999_P\",\"Hulk_304_9999999_P\"]]"); assert!(r.get("error").is_none(), "{r:?}\n{:?}", logs());
    assert_eq!(r.get("fixed").unwrap().arr().len() + r.get("still").unwrap().arr().len(), 2, "{r:?}");
    assert!(has_log("Fixing 2 broken swap mod(s)") && has_log("1/2: Test_302_9999999_P - cannot be rebuilt") && has_log("2/2: Hulk_304_9999999_P - building Hulk skin 304 again...") && has_log("Fix done:"), "{:?}", logs());

    // the shared MVP table mod: records of installed swaps -> one mod
    let rec = |name: &str| V::obj_of(vec![("char", V::s("1011")), ("skin", V::s("304")), ("target", V::s("001")), ("chain", V::strs(&["304"])), ("name", V::s(name)), ("mvp", V::Bool(true)), ("bg", V::Bool(false)), ("pt", V::Bool(false)), ("look", V::Bool(false)), ("voice", V::s("")), ("have", V::Arr(vec![]))]);
    app.write_json(&user.join("swap-mvp.json"), &V::obj_of(vec![("entries", V::Arr(vec![rec("Hulk_304_9999999_P"), rec("Gone_304_9999999_P")]))]));
    let r = call("swap:mvp:sync", "[]"); assert!(bs(&r, "ok"), "{r:?}\n{:?}", logs());
    assert!(store.join("zMvpScenes_9999999_P").exists(), "{:?}\n{:?}", files(&store), logs()); assert!(has_log("MVP scene mod zMvpScenes_9999999_P installed"), "{:?}", logs());
    let mj = j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()); assert_eq!(mj.get("entries").unwrap().arr().len(), 1, "the swap that is not installed is dropped"); assert_eq!(st(&mj, "mod"), "zMvpScenes_9999999_P"); assert!(st(&mj, "tables").contains("UIHeroMVPTable"), "{mj:?}");
    assert!(user.join("mvp-cache/stamp.json").exists());
    for e in ["pak", "utoc", "ucas"] { fs::write(mods.join(format!("zMvpScenes_9999999_P.{e}")), "m").unwrap(); }
    let r = call("swap:mods:list", "[]"); assert!(!ms_has(&r, "zMvpScenes_9999999_P"), "the MVP mod has its own card"); let mv = r.get("mvp").unwrap(); assert_eq!(st(mv, "name"), "zMvpScenes_9999999_P"); assert_eq!(mv.get("heroes").unwrap().int(), Some(1));
    // a second sync uses the saved tables and updates the mod in place
    let r = call("swap:mvp:sync", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(has_log("MVP: using the saved game tables"), "{:?}", logs()); assert!(has_log("MVP scene mod zMvpScenes_9999999_P updated in place"), "{:?}", logs());
    // Find broken also looks at the shared table mod: built from tables of an older game, it leaves a new skin without its rows
    let mj = j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()); assert!(!st(&mj, "gameSig").is_empty(), "the table mod recorded the game it was built from: {mj:?}");
    let r = call("swap:mods:broken", "[[\"Hulk_304_9999999_P\"]]"); assert!(!r.get("bad").unwrap().arr().iter().any(|b| st(b, "name") == "zMvpScenes_9999999_P"), "{r:?}\n{:?}", logs());
    let txt = fs::read_to_string(user.join("swap-mvp.json")).unwrap(); fs::write(user.join("swap-mvp.json"), txt.replace(&format!("\"gameSig\": \"{}\"", st(&mj, "gameSig")), "\"gameSig\": \"old\"")).unwrap();
    let r = call("swap:mods:broken", "[[\"Hulk_304_9999999_P\"]]"); assert!(r.get("bad").unwrap().arr().iter().any(|b| st(b, "name") == "zMvpScenes_9999999_P" && st(b, "why").contains("built again from the saved records")), "{r:?}\n{:?}", logs());
    fs::write(user.join("swap-mvp.json"), txt).unwrap();
    // recheck (the refresh icon): swaps with no record get one; a swap built without MVP and a second swap on a recorded base skin stay out
    app.save_settings(&V::obj_of(vec![("source", V::s("game"))])); let sc = call("swap:scan", "[{}]"); assert!(sc.get("error").is_none(), "{sc:?}\n{:?}", logs());
    for n in ["Hulk_305_on_002_9999999_P", "Hulk_306_9999999_P", "Thor_101_9999999_P"] { fs::create_dir_all(store.join(n)).unwrap(); for e in ["pak", "utoc", "ucas"] { fs::write(mods.join(format!("{n}.{e}")), "x").unwrap(); } }
    let mut o = match j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()) { V::Obj(o) => o, _ => vec![] }; o.push(("skipped".to_string(), V::strs(&["Thor_101_9999999_P"]))); app.write_json(&user.join("swap-mvp.json"), &V::Obj(o));
    let names = |v: Option<&V>| -> Vec<String> { v.map(|a| a.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default() };
    let r = call("swap:mvp:recheck", "[]"); assert!(r.get("error").is_none() && bs(&r, "ok"), "{r:?}\n{:?}", logs());
    assert_eq!(names(r.get("added")), vec!["Hulk_305_on_002_9999999_P"], "{r:?}"); assert_eq!(names(r.get("clash")), vec!["Hulk_306_9999999_P"]); assert!(names(r.get("failed")).is_empty(), "{r:?}"); assert_eq!(r.get("total").unwrap().int(), Some(2), "{r:?}");
    assert!(has_log("MVP: Hulk skin 305 (Hulk_305_on_002_9999999_P) had no MVP scene recorded - added") && has_log("MVP recheck done: 1 scene(s) added, 2 swap(s) in the MVP mod"), "{:?}", logs());
    let mj = j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()); let es = mj.get("entries").unwrap().arr(); assert_eq!(es.len(), 2, "{mj:?}");
    let e2 = es.iter().find(|e| st(e, "name") == "Hulk_305_on_002_9999999_P").unwrap(); assert_eq!(st(e2, "target"), "002"); assert_eq!(st(e2, "char"), "1011"); assert!(bs(e2, "mvp") && bs(e2, "bg") && bs(e2, "look") && !bs(e2, "pt"), "{e2:?}"); assert_eq!(names(e2.get("chain")).first().map(|s| s.as_str()), Some("305"));
    assert!(names(mj.get("skipped")).contains(&"Thor_101_9999999_P".to_string()));
    let r = call("swap:mvp:recheck", "[]"); assert!(names(r.get("added")).is_empty() && r.get("total").unwrap().int() == Some(2), "{r:?}"); assert!(has_log("MVP recheck done: nothing was missing"), "{:?}", logs());
    app.save_settings(&V::obj_of(vec![("source", V::s("vanilla"))])); assert!(st(&call("swap:mvp:recheck", "[]"), "error").starts_with("MVP scenes are read from the game files"));
    // a new name renames the installed mod (files and record)
    app.save_settings(&V::obj_of(vec![("swMvpName", V::s("zzScenes_9999999_P"))])); let r = call("swap:mvp:sync", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(has_log("MVP scene mod renamed zMvpScenes_9999999_P -> zzScenes_9999999_P"), "{:?}", logs());
    assert_eq!(st(&j(&fs::read_to_string(user.join("swap-mvp.json")).unwrap()), "mod"), "zzScenes_9999999_P"); assert!(store.join("zzScenes_9999999_P").exists() && !store.join("zMvpScenes_9999999_P").exists(), "{:?}", files(&store));
    app.save_settings(&V::obj_of(vec![("swMvpName", V::s(""))]));

    // delete: the swap goes, its records go, the MVP mod follows when no record is left
    let r = call("swap:mods:delete", "[[\"Hulk_304_9999999_P\"]]"); assert_eq!(r.get("done").unwrap().arr().len(), 1, "{r:?}"); assert!(!store.join("Hulk_304_9999999_P").exists());
    assert!(has_log("Removed 1 Skin Swap mod(s) from ~mods"));
    for e in ["pak", "utoc", "ucas"] { let _ = fs::remove_file(mods.join(format!("Hulk_304_9999999_P.{e}"))); }
    let r = call("swap:mods:delete", "[[\"Nope_1_9999999_P\"]]"); assert_eq!(r.get("failed").unwrap().arr().len(), 1, "{r:?}"); assert!(st(&r.get("failed").unwrap().arr()[0], "why").contains("No mod named"));
    let r = call("swap:mod:uninstall", "[\"Test_302_9999999_P\"]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(!store.join("Test_302_9999999_P").exists());
    assert!(!fs::read_to_string(user.join("swap-mods.json")).unwrap().contains("Test_302"), "forgotten"); assert!(!fs::read_to_string(user.join("swap-sfx.json")).unwrap().contains("Test_302"), "the sound record is dropped");
    let r = call("swap:mod:uninstall", "[\"Nope_1_9999999_P\"]"); assert!(!bs(&r, "ok") && st(&r, "error").contains("No mod named"), "{r:?}");

    // clear the cache
    let c = user.join("MRSwapperData/game-extract"); fs::create_dir_all(&c).unwrap(); fs::write(c.join("x"), "1").unwrap(); assert!(call("swap:cache:clear", "[]").bool().unwrap_or(false)); assert!(!c.exists());
    // unknown channel stays unrouted
    assert!(call("swap:nothing", "[]").get("error").is_some());
    let _ = fs::remove_dir_all(&base);
}
fn ms_has(r: &V, name: &str) -> bool { r.get("mods").unwrap().arr().iter().any(|m| st(m, "name") == name) }
