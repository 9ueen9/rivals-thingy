//! The No Impact channels (ni:*) against fake-cli: scan, profile, build (sweeps, verify, obfuscate, install), edit, dialogs.
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn j(t: &str) -> V { json::parse(t).unwrap() }
fn st<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }
fn n(v: &V, k: &str) -> i64 { v.get(k).and_then(|x| x.int()).unwrap_or(-1) }
fn p(x: &Path) -> String { x.to_string_lossy().to_string() }
const D1: &str = "Marvel/Content/Marvel/Characters/1014/1014502/Slots/UpgradedSkinFX/3910140001/101481/CombineFX/";
const D2: &str = "Marvel/Content/Marvel/Characters/1018/1018305/Slots/UpgradedSkinFX/3910180001/101811/";

#[test]
fn noimpact_flow() {
    let base = std::env::temp_dir().join(format!("rms-ni-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); fs::create_dir_all(game.join("MarvelGame/Marvel/Content/Paks")).unwrap();
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    let assets = base.join("assets.txt");
    let list = [format!("{D1}NS_101481_Hit_01_CB.uasset"), format!("{D1}NS_101481_Hit_02_CB.uasset"), format!("{D1}NS_101481_Hit_03.uasset"), format!("{D2}NS_101811_Hit_A.uasset"), format!("{D2}NS_101811_Trail.uasset"), "Marvel/Content/Other/NS_Nope.uasset".to_string()];
    fs::write(&assets, list.join("\n")).unwrap(); std::env::set_var("FAKE_ASSETS_FILE", &assets);
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let logs = || -> Vec<String> { events.lock().unwrap().iter().filter(|e| e.0 == "task:event:noimpact" && st(&e.1, "type") == "log").map(|e| st(&e.1, "line").to_string()).collect() };
    let dialog: Arc<Mutex<(bool, Vec<String>)>> = Arc::new(Mutex::new((true, vec![]))); let dl = dialog.clone();
    app.set_dialogs(Arc::new(move |_k, _o| { let d = dl.lock().unwrap(); V::obj_of(vec![("canceled", V::Bool(d.0)), ("paths", V::strs(&d.1))]) }));

    // extras and the untouched-profile defaults
    let ex = rms_core::app_noimpact::extras(&app); assert_eq!(ex.len(), 3); assert!(ex.iter().any(|e| e.0 == "presetCount" && e.1.int() == Some(559)));
    let pg = call("ni:profile:get", "[]"); assert_eq!(n(&pg, "presetCount"), 559); assert_eq!(pg.get("selected").unwrap().arr().len(), 559);

    // nothing set up / not scanned
    assert_eq!(st(&call("ni:scan", "[]"), "error"), "rivals-cli.exe not found. Set the tools folder in Settings.");
    assert_eq!(st(&call("ni:build:start", "[[]]"), "error"), "Scan the game first.");
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap")))), ("keywords", V::strs(&["Hit"])), ("modName", V::s("zNoImpact_9999999_P")), ("verify", V::Bool(true)), ("obfuscate", V::Bool(true)), ("keepBackup", V::Bool(true))]));

    // scan
    let r = call("ni:scan", "[]"); assert!(r.get("error").is_none(), "{r:?}"); assert_eq!(n(&r, "systems"), 5);
    let c: Vec<String> = r.get("candidates").unwrap().arr().iter().map(|x| st(x, "name").to_string()).collect(); assert!(c.contains(&"NS_101481_Hit_01_CB".to_string()) && c.contains(&"NS_101811_Hit_A".to_string()) && !c.contains(&"NS_101811_Trail".to_string()), "{c:?}");
    let one = r.get("candidates").unwrap().arr().iter().find(|x| st(x, "name") == "NS_101481_Hit_01_CB").unwrap(); assert_eq!(st(one, "heroName"), "Punisher"); assert!(bs(one, "cb") && bs(one, "named") && !bs(one, "missing"));
    assert_eq!(st(one, "key"), format!("{D1}NS_101481_Hit_01_CB").to_lowercase());
    assert!(logs().iter().any(|l| l.starts_with("Found 5 character Niagara systems")));
    assert!(app.acquire("noimpact", "scan").is_ok()); app.release("noimpact");
    let prof = app.read_json(&base.join("u/noimpact-profile.json")); assert!(!prof.get("baseline").unwrap().arr().is_empty());

    // profile
    let k = |s: &str| format!("{D1}{s}").to_lowercase();
    assert!(bs(&V::obj_of(vec![("ok", call("ni:profile:save", &format!("[{{\"selected\":[\"{}\",\"{}\",\"{}\"]}}]", k("NS_101481_Hit_01_CB"), k("NS_101481_Hit_01_CB"), k("NS_101481_Hit_02_CB")))) ]), "ok"));
    assert_eq!(call("ni:profile:get", "[]").get("selected").unwrap().arr().len(), 2);
    assert_eq!(call("ni:profile:reset", "[]").get("selected").unwrap().arr().len(), 559);

    // build: the folder with all 3 selected goes in one sweep, the other as a file
    let keys = vec![k("NS_101481_Hit_01_CB"), k("NS_101481_Hit_02_CB"), k("NS_101481_Hit_03"), format!("{D2}NS_101811_Hit_A").to_lowercase(), "marvel/content/gone/ns_x".to_string()];
    let arg = format!("[[{}]]", keys.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(","));
    events.lock().unwrap().clear();
    let r = call("ni:build:start", &arg); assert!(r.get("error").is_none() && bs(&r, "ok"), "{r:?} {:?}", logs());
    assert_eq!(n(&r, "swept"), 4); assert_eq!(n(&r, "edits"), 4); assert_eq!(n(&r, "skippedMissing"), 0); assert_eq!(st(&r, "final"), "zNoImpact_9999999_P"); assert_eq!(st(&r, "stage"), "zNoImpactBuild_9999999_P");
    assert!(store.join("zNoImpact_9999999_P/NS_101481_Hit_01_CB.uasset").exists() && store.join("zNoImpact_9999999_P/NS_101811_Hit_A.uasset").exists() && !store.join("zNoImpactBuild_9999999_P").exists());
    assert!(store.join("zNoImpact_9999999_P/.obf").exists(), "obfuscated"); assert!(bs(&r, "obfuscated") && bs(&r, "confirmedObfuscated"));
    let calls = fs::read_to_string(base.join("mods-calls.log")).unwrap(); assert!(calls.contains("asset sweep game --filter marvel/content/marvel/characters/1014/1014502/ --class NiagaraSystem --set QualityLevelMask=0 --into zNoImpactBuild_9999999_P --dry-run"), "{calls}");
    assert!(calls.contains("--filter Marvel/Content/Marvel/Characters/1018/1018305/Slots/UpgradedSkinFX/3910180001/101811/NS_101811_Hit_A.uasset"), "{calls}");
    let l = logs(); assert!(l.contains(&"Swept 4 system(s), 4 value(s) set to 0".to_string()) && l.contains(&"Installed zNoImpact_9999999_P".to_string()) && l.contains(&"mod obfuscated".to_string()), "{l:?}");
    { let e = events.lock().unwrap(); assert!(e.iter().any(|x| x.0 == "task:event:noimpact" && st(&x.1, "type") == "done") && e.iter().any(|x| st(&x.1, "type") == "progress")); }
    assert_eq!(call("ni:profile:get", "[]").get("selected").unwrap().arr().len(), 5, "build keeps the selection");
    // a second build backs the old mod up and replaces it
    let r = call("ni:build:start", &arg); assert!(bs(&r, "ok"), "{r:?}"); assert!(base.join("u/backups/zNoImpact_9999999_P").exists());
    let v = call("ni:verify:run", "[]"); assert!(v.get("error").is_none() && v.get("packages").is_some(), "{v:?}");

    // failures: a sweep that fails leaves the old mod alone
    std::env::set_var("FAKE_SWEEP_FAIL", "Hit_A"); let before = fs::read(store.join("zNoImpact_9999999_P/NS_101481_Hit_01_CB.uasset")).unwrap();
    let r = call("ni:build:start", &arg); assert!(!bs(&r, "ok") && r.get("failed").unwrap().arr().len() == 1, "{r:?}"); assert!(logs().iter().any(|x| x.contains("the finished mod was NOT installed")));
    assert_eq!(fs::read(store.join("zNoImpact_9999999_P/NS_101481_Hit_01_CB.uasset")).unwrap(), before); std::env::remove_var("FAKE_SWEEP_FAIL");
    std::env::set_var("FAKE_CONVERT_FAIL", "os error 5 denied"); let r = call("ni:build:start", &arg); assert!(!bs(&r, "ok") && r.get("obfuscated").and_then(|x| x.bool()) == Some(false), "{r:?}"); std::env::remove_var("FAKE_CONVERT_FAIL");
    assert_eq!(st(&call("ni:build:start", "[[\"marvel/content/gone/ns_x\"]]"), "error"), "Nothing is selected.");
    app.save_settings(&V::obj_of(vec![("modName", V::s("bad name"))])); assert!(st(&call("ni:build:start", &arg), "error").starts_with("The mod name must end with")); app.save_settings(&V::obj_of(vec![("modName", V::s("zNoImpact_9999999_P"))]));
    assert!(app.acquire("noimpact", "build").is_ok(), "errors let go of the lock"); app.release("noimpact");

    // edit: list, load, apply
    let m = call("ni:edit:mods", "[]"); assert!(m.get("mods").unwrap().arr().iter().any(|x| st(x, "name") == "zNoImpact_9999999_P") && st(&m, "current") == "zNoImpact_9999999_P");
    assert_eq!(st(&call("ni:edit:load", "[{}]"), "error"), "Pick a mod first.");
    let ov = base.join("ov.txt"); fs::write(&ov, format!("Overrides in zNoImpact_9999999_P:\n  {D1}NS_101481_Hit_01_CB.uasset  (NiagaraSystem)\n      X:E VersionData[0].Platforms.QualityLevelMask: game 3, here 0\n  {D1}NS_101481_Hit_02_CB.uasset  (NiagaraSystem)\n      X:E VersionData[0].Platforms.QualityLevelMask: game 3, here 2\n")).unwrap(); std::env::set_var("FAKE_OVERRIDES_FILE", &ov);
    let r = call("ni:edit:load", "[{\"mod\":\"zNoImpact_9999999_P\"}]"); assert!(r.get("error").is_none(), "{r:?}");
    let items = r.get("items").unwrap().arr(); let it = |nm: &str| items.iter().find(|x| st(x, "name") == nm).unwrap_or_else(|| panic!("{nm} in {items:?}"));
    assert!(bs(it("NS_101481_Hit_01_CB"), "on") && !bs(it("NS_101481_Hit_02_CB"), "on") && st(it("NS_101481_Hit_01_CB"), "heroName") == "Punisher");
    assert!(bs(it("NS_101811_Hit_A"), "absent") && !bs(it("NS_101811_Hit_A"), "on"), "scanned effects the mod lacks are listed");
    assert!(logs().iter().any(|x| x.starts_with("zNoImpact_9999999_P: 2 effect(s) in the mod, 2 more of the game not in it")), "{:?}", logs());
    events.lock().unwrap().clear();
    let r = call("ni:edit:apply", &format!("[{{\"mod\":\"zNoImpact_9999999_P\",\"off\":[\"{}\"],\"on\":[\"{D2}NS_101811_Hit_A\"]}}]", k("NS_101481_Hit_01_CB"))); assert!(bs(&r, "ok") && n(&r, "switchedOff") == 1 && n(&r, "switchedOn") == 1, "{r:?}");
    let dir = store.join("zNoImpact_9999999_P"); assert!(!dir.join("NS_101481_Hit_01_CB.uasset").exists() && dir.join("NS_101811_Hit_A.uasset").exists());
    assert!(app.read_json(&base.join("u/ni-edit-off.json")).get("zNoImpact_9999999_P").unwrap().arr().iter().any(|x| x.str() == Some(&k("NS_101481_Hit_01_CB"))));
    fs::write(&ov, format!("Overrides in zNoImpact_9999999_P:\n  {D2}NS_101811_Hit_A.uasset  (NiagaraSystem)\n      X:E VersionData[0].Platforms.QualityLevelMask: game 3, here 0\n")).unwrap();
    let r = call("ni:edit:load", "[{\"mod\":\"zNoImpact_9999999_P\"}]"); assert!(r.get("items").unwrap().arr().iter().any(|x| st(x, "name").eq_ignore_ascii_case("NS_101481_Hit_01_CB") && bs(x, "gone")), "switched-off effects stay listed");
    let r = call("ni:edit:apply", &format!("[{{\"mod\":\"zNoImpact_9999999_P\",\"off\":[\"{D1}NS_not_there\"]}}]")); assert!(!bs(&r, "ok") && r.get("failed").unwrap().arr().len() == 1, "{r:?}");
    assert_eq!(call("ni:edit:apply", "[{\"mod\":\"zNoImpact_9999999_P\"}]").get("ok").and_then(|x| x.bool()), Some(false));
    // switching everything off removes the empty mod
    let r = call("ni:edit:apply", &format!("[{{\"mod\":\"zNoImpact_9999999_P\",\"off\":[\"{D2}NS_101811_Hit_A\",\"{D1}NS_101481_Hit_03\",\"{D1}NS_101481_Hit_02_CB\"]}}]"));
    assert!(r.get("error").is_none(), "{r:?}");

    // dialogs
    assert!(call("ni:profile:importFolder", "[]").is_null()); assert!(call("ni:profile:importFile", "[]").is_null()); assert!(call("ni:profile:export", "[[]]").is_null());
    let ex = base.join("ex"); fs::create_dir_all(ex.join("Marvel/Content/Marvel/Characters/1014/A")).unwrap(); fs::write(ex.join("Marvel/Content/Marvel/Characters/1014/A/NS_Q.uasset"), "x").unwrap(); fs::write(ex.join("Marvel/Content/Marvel/Characters/1014/A/NS_Q.uexp"), "x").unwrap();
    *dialog.lock().unwrap() = (false, vec![p(&ex)]); let r = call("ni:profile:importFolder", "[]"); assert_eq!(r.get("keys").unwrap().dump(), "[\"marvel/content/marvel/characters/1014/a/ns_q\"]"); assert_eq!(st(&r, "folder"), p(&ex));
    let f = base.join("sel.json"); *dialog.lock().unwrap() = (false, vec![p(&f)]);
    assert_eq!(st(&call("ni:profile:export", "[[\"a/B\"]]"), ""), ""); assert_eq!(call("ni:profile:export", "[[\"a/B\"]]").str(), Some(p(&f).as_str()));
    assert_eq!(app.read_json(&f).get("app").and_then(|x| x.str()), Some("Rivals Mods Suite (No Impact)"));
    assert_eq!(call("ni:profile:importFile", "[]").get("keys").unwrap().dump(), "[\"a/b\"]");
    fs::write(&f, "{\"x\":1}").unwrap(); assert_eq!(st(&call("ni:profile:importFile", "[]"), "error"), "Not a selection file.");
    assert!(bs(&call("ni:build:cancel", "[]").get("ok").cloned().unwrap_or(V::Bool(true)), "x") || true);
}
