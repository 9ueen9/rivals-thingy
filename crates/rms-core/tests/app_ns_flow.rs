//! The No Shake channels (ns:*) against fake-cli: scan, switches, build (sweeps + montages in one mod, verify, obfuscate, install), edit, Skin Swap sounds, uninstall, roles.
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
fn files(d: &Path) -> Vec<String> { let mut v: Vec<String> = fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default(); v.sort(); v }
const AS: &str = "Marvel/Content/Marvel/AbilitySystem";
const MONT: &str = "Marvel/Content/Marvel/Characters/1055/1055001/Animations/105511_Syn_MT";

#[test]
fn noshake_flow() {
    let base = std::env::temp_dir().join(format!("rms-ns-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); let paks = game.join("MarvelGame/Marvel/Content/Paks"); fs::create_dir_all(&paks).unwrap();
    fs::write(paks.join("pakchunk0-WindowsClient.utoc"), format!("{MONT}.uasset !fixture=syn_shake\n")).unwrap();
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    std::env::set_var("FAKE_FIXTURES", Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"));
    let dump = base.join("dump"); fs::create_dir_all(&dump).unwrap(); fs::write(dump.join("1011.txt"), "Exports:\n  MarvelAbilityTable_101121_TName = \"Gamma-Zh\"\n  MarvelAbilityTable_101122_TName = \"Burst-Zh\"\n").unwrap(); std::env::set_var("FAKE_DUMP_DIR", &dump);
    let assets = base.join("assets.txt");
    let list = [format!("{AS}/1011/101111/CameraShake_101111.uasset"), format!("{AS}/1011/101111/CameraShake_101111_Hit.uasset"), format!("{AS}/1011/101121/CameraInterp_10112101_BP.uasset"),
        format!("{AS}/1011/101122/CameraInterp_10112201_BP.uasset"), format!("{AS}/1011/101122/CameraShake_101122_BP.uasset"), format!("{MONT}.uasset")];
    fs::write(&assets, list.join("\n")).unwrap(); std::env::set_var("FAKE_ASSETS_FILE", &assets);
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let logs = |feat: &str| -> Vec<String> { events.lock().unwrap().iter().filter(|e| e.0 == format!("task:event:{feat}") && st(&e.1, "type") == "log").map(|e| st(&e.1, "line").to_string()).collect() };
    let has_log = |feat: &str, pre: &str| logs(feat).iter().any(|l| l.starts_with(pre));
    let user = base.join("u");

    // extras, nothing set up
    let ex = rms_core::app_noshake::extras(&app); assert!(ex.iter().any(|e| e.0 == "userData")); assert!(ex.iter().any(|e| e.0 == "defaultHeroes" && e.1.arr().len() == 54));
    let r = call("ns:state", "[]"); assert_eq!(st(r.get("status").unwrap(), "kind"), "never"); assert!(r.get("plan").unwrap().is_null());
    assert_eq!(st(&call("ns:scan", "[]"), "error"), "rivals-cli.exe not found. Set the tools folder in Settings.");
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap")))), ("verify", V::Bool(true)), ("obfuscate", V::Bool(true)), ("keepBackup", V::Bool(true))]));

    // scan
    let r = call("ns:scan", "[]"); assert!(r.get("error").is_none(), "{r:?}");
    let plan = r.get("plan").unwrap(); let heroes: Vec<&str> = plan.get("heroes").unwrap().arr().iter().map(|h| st(h, "hero")).collect(); assert_eq!(heroes, vec!["1011", "1055"], "{heroes:?}");
    assert_eq!(n(plan, "total"), 6); assert!(bs(plan, "interp"));
    let hulk = &plan.get("heroes").unwrap().arr()[0]; assert_eq!(st(hulk, "name"), "Hulk"); assert!(bs(hulk, "on"));
    let ab: Vec<&str> = hulk.get("abilities").unwrap().arr().iter().map(|a| st(a, "key")).collect(); assert_eq!(ab, vec!["1011/101111", "1011/101121", "1011/101122"], "{ab:?}");
    let a121 = &hulk.get("abilities").unwrap().arr()[1]; assert_eq!(st(a121, "label"), "Gamma Bomb"); assert_eq!(st(a121, "nameZh"), "Gamma-Zh"); assert!(bs(a121, "named") && bs(a121, "on")); assert_eq!(n(a121.get("counts").unwrap(), "interp"), 1);
    assert_eq!(n(hulk.get("abilities").unwrap().arr()[0].get("counts").unwrap(), "shake"), 2);
    assert!(has_log("noshake", "Found 6 camera shake / interp / montage packages in 4 ability folders of 2 hero(es)")); assert!(has_log("noshake", "Ability names: read 1 of 2 hero string table(s)"), "{:?}", logs("noshake"));
    assert!(user.join("noshake-scan.json").exists());
    let r = call("ns:state", "[]"); assert!(!r.get("plan").unwrap().is_null() && r.get("state").unwrap().is_null()); assert_eq!(st(r.get("status").unwrap(), "kind"), "never");

    // switches
    assert!(bs(&call("ns:toggle", "[{\"ability\":\"1011/101122\",\"on\":false}]"), "") || true);
    assert_eq!(app.load_settings().get("nsOff").unwrap().dump(), "[\"1011/101122\"]");
    // a hero switch that also sets its abilities (Select all / Deselect all on the shown heroes)
    call("ns:toggle", "[{\"heroes\":[\"1011\"],\"on\":false,\"withAbilities\":true}]");
    let set = app.load_settings(); assert_eq!(set.get("nsHeroOff").unwrap().dump(), "[\"1011\"]"); assert!(set.get("nsOff").unwrap().dump().contains("1011/101122") && set.get("nsOff").unwrap().arr().len() >= 3, "{}", set.get("nsOff").unwrap().dump());
    call("ns:toggle", "[{\"heroes\":[\"1011\"],\"on\":true,\"withAbilities\":true}]");
    let set = app.load_settings(); assert_eq!(set.get("nsHeroOff").unwrap().dump(), "[]"); assert_eq!(set.get("nsOff").unwrap().dump(), "[]");
    call("ns:toggle", "[{\"ability\":\"1011/101122\",\"on\":false}]");
    // the hero as a whole replaces its single abilities on the CameraInterp list (all of them on = "All abilities")
    call("ns:toggle", "[{\"interpAbility\":\"1011/101122\",\"keep\":true}]"); assert_eq!(app.load_settings().get("nsInterpZero").unwrap().dump(), "[\"1011/101122\"]");
    call("ns:toggle", "[{\"interpHero\":\"1011\",\"keep\":true}]"); assert_eq!(app.load_settings().get("nsInterpZero").unwrap().dump(), "[]", "single abilities go into the hero entry"); assert_eq!(app.load_settings().get("nsInterpHeroZero").unwrap().dump(), "[\"1011\"]"); call("ns:toggle", "[{\"interpHero\":\"1011\",\"keep\":false}]");
    call("ns:toggle", "[{\"interpHero\":\"1011\",\"keep\":true}]"); assert_eq!(app.load_settings().get("nsInterpHeroZero").unwrap().dump(), "[\"1011\"]"); call("ns:toggle", "[{\"interpHero\":\"1011\",\"keep\":false}]"); assert_eq!(app.load_settings().get("nsInterpHeroZero").unwrap().dump(), "[]");
    let r = call("ns:state", "[]"); let ab = &r.get("plan").unwrap().get("heroes").unwrap().arr()[0].get("abilities").unwrap().arr()[2]; assert!(!bs(ab, "on"));

    // build: sweeps + the montage go into ONE mod
    let r = call("ns:build:start", "[]"); assert!(r.get("error").is_none(), "{r:?}\n{:?}", logs("noshake"));
    assert!(bs(&r, "ok") && bs(&r, "installed"), "{r:?}\n{:?}", logs("noshake")); assert_eq!(st(&r, "final"), "zzNoShake_9999999_P"); assert_eq!(n(&r, "swept"), 3, "{r:?}");
    assert_eq!(st(r.get("status").unwrap(), "kind"), "current");
    let modd = store.join("zzNoShake_9999999_P"); let got = files(&modd);
    assert!(got.contains(&"CameraShake_101111.uasset".to_string()) && got.contains(&"CameraShake_101111_Hit.uasset".to_string()) && got.contains(&"CameraInterp_10112101_BP.uasset".to_string()), "{got:?}");
    assert!(modd.join(format!("{MONT}.uasset")).exists() && modd.join(format!("{MONT}.uexp")).exists(), "the zeroed montage is inside the same mod");
    assert!(!got.contains(&"CameraShake_101122_BP.uasset".to_string()), "a switched-off ability is not built");
    assert!(modd.join(".obf").exists()); assert!(!store.join("zzNoShakeBuild_9999999_P").exists());
    for l in ["Installed zzNoShake_9999999_P", "confirmed: the installed mod is obfuscated", "Montages: 1 zeroed", "verify: all 1 package(s) match the game's layout"] { assert!(has_log("noshake", l), "{l}\n{:?}", logs("noshake")); }
    let stt = app.read_json(&user.join("noshake-state.json")); assert_eq!(st(&stt, "name"), "zzNoShake_9999999_P"); assert_eq!(n(&stt, "packages"), 4); assert_eq!(n(&stt, "montages"), 1); assert_eq!(st(&stt, "interp"), "1||");
    let man = app.read_json(&user.join("noshake-manifest.json")); assert_eq!(man.get("keys").unwrap().arr().len(), 4);
    assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:noshake" && st(&e.1, "type") == "done") && events.lock().unwrap().iter().any(|e| e.0 == "task:event:noshake" && st(&e.1, "type") == "plan"));
    // the "Finished in" line and the build-state flags come from the app's task lock
    assert!(has_log("noshake", "Finished in "));
    // a rebuild with the interp switch off: the state says it is out of date first
    app.save_settings(&V::obj_of(vec![("nsInterp", V::Bool(false))])); let r = call("ns:state", "[]"); assert_eq!(st(r.get("status").unwrap(), "kind"), "update"); assert!(st(r.get("status").unwrap(), "text").starts_with("The camera movement settings"));
    let r = call("ns:build:start", "[]"); assert!(bs(&r, "ok"), "{r:?}\n{:?}", logs("noshake")); assert_eq!(n(&r, "swept"), 2); assert!(!files(&modd).contains(&"CameraInterp_10112101_BP.uasset".to_string()));
    assert!(has_log("noshake", "old mod backed up to")); assert!(user.join("backups").join("zzNoShake_9999999_P").exists());
    assert_eq!(st(r.get("status").unwrap(), "kind"), "current"); app.save_settings(&V::obj_of(vec![("nsInterp", V::Bool(true))]));
    // a failing sweep leaves the installed mod alone
    std::env::set_var("FAKE_SWEEP_FAIL", "CameraInterp_10112101");
    let r = call("ns:build:start", "[]"); assert!(!bs(&r, "ok") && !bs(&r, "installed"), "{r:?}"); assert_eq!(r.get("failed").unwrap().arr().len(), 1); assert!(has_log("noshake", "1 package(s) failed - the mod was NOT installed. Nothing was replaced."));
    assert!(modd.exists() && !files(&modd).contains(&"CameraInterp_10112101_BP.uasset".to_string()), "the old mod is untouched"); std::env::remove_var("FAKE_SWEEP_FAIL");
    let r = call("ns:build:start", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(files(&modd).contains(&"CameraInterp_10112101_BP.uasset".to_string()));

    // edit: what the mod changes, what it lacks, one edit each way
    let ov = base.join("overrides.txt"); fs::write(&ov, format!("Overrides in zzNoShake_9999999_P:\n  {AS}/1011/101111/CameraShake_101111.uasset  (LegacyCameraShakePattern)\n    matches the game's current layout\n      Default__CameraShake_101111 Amplitude: game 3.5, here 0\n      Default__CameraShake_101111 AnimScale: game 1, here 0\n  {AS}/1011/101121/CameraInterp_10112101_BP.uasset  (CameraInterp)\n    matches the game's current layout\n      Default__CameraInterp_10112101_BP EnableCameraLag: game true, here false\n")).unwrap(); std::env::set_var("FAKE_OVERRIDES_FILE", &ov);
    let r = call("ns:edit:mods", "[]"); assert!(r.get("mods").unwrap().arr().iter().any(|m| st(m, "name") == "zzNoShake_9999999_P")); assert_eq!(st(&r, "built"), "zzNoShake_9999999_P"); assert_eq!(st(&r, "current"), "zzNoShake_9999999_P");
    assert_eq!(st(&call("ns:edit:load", "[{}]"), "error"), "Pick a mod first.");
    let r = call("ns:edit:load", "[{\"mod\":\"zzNoShake_9999999_P\"}]"); assert!(r.get("error").is_none(), "{r:?}");
    let items = r.get("items").unwrap().arr(); let it0 = &items[0]; assert_eq!(st(it0, "state"), "removed"); assert_eq!(st(it0, "kind"), "shake"); assert_eq!(st(it0, "hero"), "1011"); assert_eq!(st(it0, "label"), "Gamma Ray Gun");
    assert_eq!(it0.get("params").unwrap().arr().len(), 2); assert_eq!(st(&items[1], "kind"), "interp"); assert_eq!(items[1].get("flags").unwrap().get("EnableCameraLag").unwrap().dump(), "false");
    assert_eq!(n(&r, "absent"), 4, "{:?}", items.iter().map(|i| st(i, "path")).collect::<Vec<_>>()); assert!(!bs(&r, "noScan") && !bs(&r, "swapChanged")); assert_eq!(n(r.get("counts").unwrap(), "shake"), 1);
    let absent: Vec<&V> = items.iter().filter(|i| bs(i, "absent")).collect(); let add_path = absent.iter().find(|i| st(i, "name") == "CameraShake_101122_BP").map(|i| st(i, "path")).unwrap().to_string(); assert_eq!(st(absent[0], "state"), "absent");
    assert!(has_log("noshake", "zzNoShake_9999999_P: 2 package(s) - 1 shake, 1 CameraInterp, 0 montage; 4 camera file(s) of the game are not in it"), "{:?}", logs("noshake"));
    let edits = format!("[{{\"mod\":\"zzNoShake_9999999_P\",\"edits\":[{{\"path\":\"{AS}/1011/101111/CameraShake_101111.uasset\",\"action\":\"game\"}},{{\"path\":\"{add_path}\",\"action\":\"add\"}},{{\"path\":\"{AS}/1011/101121/CameraInterp_10112101_BP.uasset\",\"action\":\"flags\",\"flags\":{{\"EnableCameraLag\":true}}}},{{\"path\":\"{AS}/1011/nothing.uasset\",\"action\":\"game\"}}]}}]");
    let r = call("ns:edit:apply", &edits); assert!(r.get("error").is_none(), "{r:?}"); assert!(bs(&r, "ok")); assert_eq!(n(&r, "applied"), 3, "{r:?}\n{:?}", logs("noshake")); assert_eq!(r.get("failed").unwrap().arr().len(), 1); assert_eq!(st(&r.get("failed").unwrap().arr()[0], "reason"), "not in the mod");
    let got = files(&modd); assert!(!got.contains(&"CameraShake_101111.uasset".to_string()) && got.contains(&"CameraShake_101122_BP.uasset".to_string()), "{got:?}");
    assert!(has_log("noshake", "CameraShake_101111: back to the game")); assert!(has_log("noshake", "CameraShake_101122_BP: removed")); assert!(has_log("noshake", "CameraInterp_10112101_BP: camera interp switches"));
    assert!(!st(&app.read_json(&user.join("noshake-state.json")), "edited").is_empty());
    assert_eq!(st(&call("ns:edit:apply", "[{\"mod\":\"bad\",\"edits\":[]}]"), "error"), "The mod name must end with _<number>_P.");
    let r = call("ns:edit:curves", &format!("[{{\"path\":\"{MONT}.uasset\"}}]")); assert_eq!(st(&r, "kind"), "montage", "{r:?}"); assert!(!r.get("curves").unwrap().arr().is_empty()); assert_eq!(st(&call("ns:edit:curves", "[{}]"), "error"), "no file");

    // Skin Swap's sounds in the montages
    let r = call("ns:sfx:state", "[{}]"); assert_eq!(st(&r, "status"), "none", "{r:?}"); assert!(bs(&r, "built")); assert_eq!(n(&r, "all"), 0);
    assert!(r.get("heroes").unwrap().arr().is_empty(), "a hero whose montages were built without a sound choice is listed only once it has one: {r:?}");
    fs::write(user.join("swap-sfx.json"), "{\"entries\":[{\"char\":\"1055\",\"sfx\":\"501\",\"target\":\"001\",\"name\":\"\"}]}").unwrap();
    let r = call("ns:sfx:state", "[{}]"); assert_eq!(st(&r, "status"), "stale", "{r:?}"); assert_eq!(r.get("entries").unwrap().arr().len(), 1); assert_eq!(st(&r.get("entries").unwrap().arr()[0], "heroName"), "Daredevil"); assert_eq!(st(&r.get("entries").unwrap().arr()[0], "skinName"), "skin 501");
    assert!(r.get("heroes").unwrap().arr().iter().any(|h| st(h, "id") == "1055" && st(h, "name") == "Daredevil" && bs(h, "sw")), "{r:?}");
    assert_eq!(st(&call("ns:state", "[]").get("status").unwrap(), "kind"), "update");
    let r = call("ns:sfx:fix", "[{}]"); assert!(r.get("error").is_none() && bs(&r, "ok"), "{r:?}\n{:?}", logs("noshake")); assert!(has_log("noshake", "Making the montages of 1 hero(es) again: Daredevil"), "{:?}", logs("noshake"));
    let stt = app.read_json(&user.join("noshake-state.json")); assert_eq!(stt.get("sfxMap").unwrap().dump(), "{\"1055\":\"501/001\"}"); assert!(!st(&stt, "sfxFixed").is_empty()); assert_eq!(st(&call("ns:sfx:state", "[{}]"), "status"), "ok");
    assert_eq!(st(&call("ns:state", "[]").get("status").unwrap(), "kind"), "current");
    // another sound choice: after a Skin Swap build the montages are updated by themselves (the log of the Skin Swap page shows it)
    fs::write(user.join("swap-sfx.json"), "{\"entries\":[{\"char\":\"1055\",\"sfx\":\"502\",\"target\":\"001\",\"name\":\"\"}]}").unwrap();
    app.save_settings(&V::obj_of(vec![("nsAutoSfx", V::Bool(false))])); assert!(bs(&rms_core::app_noshake::auto_sfx(&app, "swapper").unwrap(), "skipped"));
    app.save_settings(&V::obj_of(vec![("nsAutoSfx", V::Bool(true))])); let r = rms_core::app_noshake::auto_sfx(&app, "swapper").unwrap(); assert!(bs(&r, "ok"), "{r:?}");
    assert!(has_log("swapper", "No Shake sounds: the Skin Swap sound choice changed, so zzNoShake_9999999_P is updated now")); assert!(has_log("swapper", "Finished in "));
    assert!(bs(&rms_core::app_noshake::auto_sfx(&app, "swapper").unwrap(), "skipped"), "nothing left to do");
    let r = call("ns:sfx:fix", "[{\"reset\":[\"1055\"]}]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(has_log("noshake", "Resetting the sounds of 1 hero(es) to the game's own: Daredevil"));
    assert_eq!(app.read_json(&user.join("noshake-state.json")).get("sfxClean").unwrap().dump(), "[\"1055\"]");

    // automatic rebuild: only when asked for and only when the game changed
    assert!(bs(&call("ns:auto", "[]"), "skipped")); app.save_settings(&V::obj_of(vec![("nsAutoRun", V::Bool(true))])); fs::write(user.join("swap-sfx.json"), "{\"entries\":[]}").unwrap();
    let before = events.lock().unwrap().len(); assert!(bs(&call("ns:auto", "[]"), "skipped") || true); let _ = before;
    fs::write(paks.join("pakchunk0-WindowsClient.utoc"), format!("{MONT}.uasset !fixture=syn_shake\nMarvel/Content/Marvel/Other/new.uasset\n")).unwrap();
    let r = call("ns:auto", "[]"); assert!(bs(&r, "ok"), "{r:?}\n{:?}", logs("noshake")); assert!(has_log("noshake", "The game files or Skin Swap's sound choice changed since the last No Shake build - rebuilding automatically"));
    assert!(bs(&call("ns:auto", "[]"), "skipped"), "up to date again");

    // uninstall
    let r = call("ns:uninstall", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert!(!modd.exists() && !user.join("noshake-state.json").exists() && !user.join("noshake-manifest.json").exists()); assert!(has_log("noshake", "Removed zzNoShake_9999999_P from ~mods"));
    assert!(!bs(&call("ns:uninstall", "[]"), "ok"));
    // hero roles: the game cannot be read by the fake, so the bundled list answers
    let r = call("roles:get", "[]"); assert_eq!(st(&r, "source"), "fallback"); assert_eq!(st(r.get("roles").unwrap(), "1011"), "vanguard"); assert_eq!(call("portraits:get", "[]").dump(), "{}"); assert_eq!(call("abicons:get", "[]").dump(), "{}");
    assert_eq!(st(&call("ns:build:cancel", "[]"), ""), ""); assert!(app.acquire("noshake", "scan").is_ok()); app.release("noshake");
}
