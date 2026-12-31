//! The In-game channels (ig:*) against fake-cli: sources, building the one mod, the library of swaps, the picks and the live link to the game (RMS_Cmd.txt).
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
fn put(store: &Path, m: &str, files: &[&str]) { for f in files { let d = store.join(m).join(f); fs::create_dir_all(d.parent().unwrap()).unwrap(); fs::write(d, m).unwrap(); } }
fn names(v: &V, k: &str) -> Vec<String> { v.get(k).map(|a| a.arr().iter().map(|m| st(m, "name").to_string()).collect()).unwrap_or_default() }
fn calls(base: &Path) -> Vec<String> { fs::read_to_string(base.join("mods-calls.log")).unwrap_or_default().lines().map(String::from).collect() }

#[test]
fn ingame_flow() {
    let base = std::env::temp_dir().join(format!("rms-ig-{}", std::process::id())); let _ = fs::remove_dir_all(&base);
    let tools = base.join("mytools"); fs::create_dir_all(&tools).unwrap(); fs::copy(FAKE, tools.join("rivals-cli.exe")).unwrap(); fs::write(tools.join("x.usmap"), "m").unwrap();
    let game = base.join("game"); let mods = game.join("MarvelGame").join("Marvel").join("Content").join("Paks").join("~mods"); fs::create_dir_all(&mods).unwrap();
    let store = base.join("store"); fs::create_dir_all(&store).unwrap(); std::env::set_var("FAKE_MODS", &store);
    let saved = base.join("saved"); fs::create_dir_all(&saved).unwrap(); let lib = base.join("lib");
    let events: Arc<Mutex<Vec<(String, V)>>> = Default::default(); let ev = events.clone();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(move |e, pl| ev.lock().unwrap().push((e.to_string(), json::parse(pl).unwrap_or(V::Null)))));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));

    // nothing set up
    assert_eq!(call("ig:state", "[]").get("gameFound").and_then(|x| x.bool()), Some(false)); assert_eq!(st(&call("ig:build", "[]"), "error"), "rivals-cli.exe not found. Set the tools folder in Settings.");
    let ini = base.join("GameUserSettings.ini"); fs::write(&ini, "[/Script/Marvel.MarvelGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nFullscreenMode=1\r\n").unwrap();
    app.save_settings(&V::obj_of(vec![("cliDir", V::s(&p(&tools))), ("gameRoot", V::s(&p(&game))), ("usmap", V::s(&p(&tools.join("x.usmap")))), ("igLib", V::s(&p(&lib))), ("igSearch", V::strs(&[p(&saved)])), ("dsIni", V::s(&p(&ini)))]));

    // the mods: pps, FOV, a mod that is neither, and two swaps (their files are real, in ~mods)
    put(&store, "pps_9999999_P", &["Marvel/ProjectSigeon/Blueprints/SIG_ModLoader.uasset", "Marvel/ProjectSigeon/UI/WBP_Sigeon.uasset", "Marvel/UI/Login/WBP_UIDPanel.uasset"]);
    put(&store, "FOVv2_9999999_P", &["FOV/BP_Fov.uasset", "FOV/WBP_FOVHeroSelectBootstrap.uasset"]); put(&store, "Other_9999999_P", &["O/o.uasset"]);
    for n in ["Phoenix_1054102_9999999_P", "Phoenix_1054500_on_1054001_9999999_P"] { put(&store, n, &["Marvel/Characters/1054/x.uasset"]); for e in ["pak", "utoc", "ucas"] { fs::write(mods.join(format!("{n}.{e}")), format!("{n}.{e}")).unwrap(); } }
    let s0 = call("ig:state", "[]"); assert!(bs(&s0, "gameFound") && !bs(&s0, "exists") && st(&s0, "file") == "RivalsSwapper_9999999_P", "{s0:?}");
    assert_eq!(st(&s0, "pps"), "pps_9999999_P"); assert_eq!(st(&s0, "fov"), "FOVv2_9999999_P", "both are found by their names");
    assert_eq!(names(&s0, "mods"), ["FOVv2_9999999_P", "Other_9999999_P", "pps_9999999_P"], "swaps are not offered as the loader or the FOV mod");
    assert_eq!(names(s0.get("lib").unwrap(), "cand"), ["Phoenix_1054102_9999999_P", "Phoenix_1054500_on_1054001_9999999_P"]);
    assert!(!bs(s0.get("data").unwrap(), "found"));

    // the sources can be changed; "" means none
    let r = call("ig:src", "[{\"fov\":\"\"}]"); assert_eq!(st(&r, "fov"), "", "no FOV mod chosen stays chosen"); let r = call("ig:src", "[{\"fov\":\"FOVv2_9999999_P\"}]"); assert_eq!(st(&r, "fov"), "FOVv2_9999999_P");

    // a build that fails half way puts everything back
    std::env::set_var("FAKE_ASSEMBLE_FAIL", "RmsPoll"); let r = call("ig:build", "[]"); assert_eq!(st(&r, "error"), "RmsPoll: error: RmsPoll could not be assembled"); std::env::remove_var("FAKE_ASSEMBLE_FAIL");
    assert!(!store.join("RivalsSwapper_9999999_P").exists(), "the half-built mod is removed"); assert!(!store.join("pps_9999999_P/.disabled").exists() && !store.join("FOVv2_9999999_P/.disabled").exists(), "pps and FOV are back on");
    assert!(app.acquire("ingame", "build").is_ok(), "a failed build lets go of the lock"); app.release("ingame");
    // a mod that is not pps
    let _ = call("ig:src", "[{\"pps\":\"Other_9999999_P\"}]"); assert_eq!(st(&call("ig:build", "[]"), "error"), "Other_9999999_P does not look like pps: it has no SIG_ModLoader in it."); let _ = call("ig:src", "[{\"pps\":\"pps_9999999_P\"}]");

    // the build
    let _ = fs::remove_file(base.join("mods-calls.log"));
    let r = call("ig:build", "[]"); assert!(bs(&r, "ok") && st(&r, "name") == "RivalsSwapper_9999999_P", "{r:?}");
    let b = store.join("RivalsSwapper_9999999_P"); assert!(b.join("Marvel/ProjectSigeon/Blueprints/SIG_ModLoader.uasset").exists() && b.join("FOV/BP_Fov.uasset").exists(), "pps and FOV are in the one mod");
    assert!(store.join("pps_9999999_P/.disabled").exists() && store.join("FOVv2_9999999_P/.disabled").exists() && !store.join("Other_9999999_P/.disabled").exists());
    let c = calls(&base); let at = |needle: &str| c.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no call with {needle}: {c:?}"));
    assert!(at("copy pps_9999999_P --to RivalsSwapper_9999999_P --overwrite") < at("copy FOVv2_9999999_P --into RivalsSwapper_9999999_P") && at("copy FOVv2_9999999_P") < at("disable pps_9999999_P") && at("disable FOVv2_9999999_P") < at("--new-function RmsLibDir"), "{c:?}");
    // the menu widget first: its variables, then its scripts (a script is written after the ones it calls), then the loader's
    let art = "/Game/Marvel/ProjectSigeon/UI/WBP_SigeonArt";
    let vars: Vec<usize> = ["RmsOpen", "RmsF8Down", "RmsBtns", "RmsActs"].iter().map(|v| at(&format!("asset add-variable {art} --name {v} --type "))).collect();
    assert!(vars.windows(2).all(|w| w[0] < w[1]) && at("--type Array<Object</Script/UMG.Button>>") > vars[0], "{c:?}");
    let brain: Vec<usize> = ["RmsLog", "RmsBeat", "RmsCvarLock", "RmsQueue", "RmsAdd", "RmsMkText", "RmsMkBtn", "RmsFmt", "RmsCvEdit", "RmsPick", "RmsHero", "RmsLive", "RmsMenuBuild", "RmsMenuClose", "RmsMenuOpen", "RmsMenuToggle", "RmsClick", "RmsMenuKeys", "RmsBrainStart"].iter().map(|f| at(&format!("assemble-script {art} --new-function {f} "))).collect();
    assert!(brain.windows(2).all(|w| w[0] < w[1]) && vars[3] < brain[0], "a menu function is written after the ones it calls");
    let order: Vec<usize> = ["RmsLibDir", "RmsApply", "RmsSetRes", "RmsCvar", "RmsPoll", "RmsStart"].iter().map(|f| at(&format!("--new-function {f} "))).collect(); assert!(order.windows(2).all(|w| w[0] < w[1]) && order[0] > brain[18], "a function is written after the ones it calls");
    assert!(!c.iter().any(|l| l.contains("--new-function RmsCvarLock") && l.contains("SIG_ModLoader")), "the lock lives in the widget only");
    assert!(at("asset script /Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader --export MountMods --as-text --from RivalsSwapper_9999999_P") > order[5] && at("--export MountMods --text-file") > at("--as-text"), "MountMods is read and rewritten after the loader's scripts");
    let hook = at("asset script /Game/FOV/WBP_FOVHeroSelectBootstrap --export Construct --as-text --from RivalsSwapper_9999999_P"); assert!(hook > at("--export MountMods --text-file") && at("assemble-script /Game/FOV/WBP_FOVHeroSelectBootstrap --export Construct --text-file") > hook, "the hero-select hook is read, then written, last");
    assert!(c.iter().filter(|l| l.contains("assemble-script")).all(|l| l.contains("--allow-unchecked") && l.contains("--into RivalsSwapper_9999999_P") && (l.contains("/Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader") || l.contains(art) || l.contains("/Game/FOV/WBP_FOVHeroSelectBootstrap"))));
    assert!(c.iter().any(|l| l.contains("--signature () -> Dir: Str")) && c.iter().any(|l| l.contains("--signature (W: Int, H: Int, Mode: Int)")));
    let mm = fs::read_to_string(b.join(".scripts/MountMods.txt")).unwrap(); let ls: Vec<&str> = mm.lines().collect(); let i = ls.iter().position(|l| *l == "LocalVirtualFunction RmsStart()").expect("the hook is in MountMods"); assert!(ls[i + 1].starts_with("CallMulticastDelegate"), "{ls:?}");
    assert!(!mm.contains('\r'), "no carriage returns in what the tool reads");
    assert!(fs::read_to_string(b.join(".scripts/RmsPoll.txt")).unwrap().contains("RMS_Cmd.txt"));
    assert!(fs::read_to_string(b.join(".scripts/RmsCvarLock.txt")).unwrap().contains("RMS_Cvars.txt") && fs::read_to_string(b.join(".scripts/RmsMenuKeys.txt")).unwrap().contains("F8"));
    let hk = fs::read_to_string(b.join(".scripts/Construct.txt")).unwrap(); assert!(hk.contains("RmsBrainStart") && hk.contains("ExecuteUbergraph_WBP_FOVHeroSelectBootstrap(137)") && !hk.contains('\r'), "{hk}");
    let s = call("ig:state", "[]"); assert!(bs(&s, "exists") && s.get("built").and_then(|x| x.get("disabled")).map(|d| d.arr().len()) == Some(2));
    assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:ingame" && st(&e.1, "line") == "Installed RivalsSwapper_9999999_P in the game's ~mods folder"));

    // the library: the swap is copied, its copy in ~mods goes off
    let r = call("ig:lib-add", "[[\"Phoenix_1054102_9999999_P\", \"nope\", \"Other_9999999_P\"]]"); assert_eq!(r.get("added").unwrap().dump(), "[\"Phoenix_1054102_9999999_P\"]", "{r:?}");
    for e in ["pak", "utoc", "ucas"] { assert_eq!(fs::read_to_string(lib.join(format!("Phoenix/Phoenix_1054102_9999999_P.{e}"))).unwrap(), format!("Phoenix_1054102_9999999_P.{e}")); }
    assert!(store.join("Phoenix_1054102_9999999_P/.disabled").exists());
    let lb = r.get("lib").unwrap(); assert_eq!(lb.get("heroes").unwrap().dump(), "[\"Phoenix\"]"); assert_eq!(lb.get("rows").unwrap().arr().len(), 1); assert!(bs(&lb.get("rows").unwrap().arr()[0], "present") && !bs(&lb.get("rows").unwrap().arr()[0], "newer"));
    assert_eq!(names(lb, "cand"), ["Phoenix_1054500_on_1054001_9999999_P"]);
    let r = call("ig:lib-add", "[[\"Phoenix_1054500_on_1054001_9999999_P\"]]"); assert_eq!(r.get("lib").unwrap().get("rows").unwrap().arr().len(), 2);

    // a pick without a connection is only remembered
    let id = "phoenix_1054102_9999999_p"; let r = call("ig:pick", &format!("[{{\"hero\":\"Phoenix\",\"id\":\"{id}\"}}]")); assert!(!bs(&r, "saved") && !bs(&r, "sent"), "{r:?}"); assert_eq!(st(r.get("lib").unwrap().get("picks").unwrap(), "Phoenix"), id);
    let r = call("ig:pick", "[{\"hero\":\"Phoenix\",\"id\":\"nothere\"}]"); assert!(st(&r, "error").starts_with("That swap is not in the library"));
    // looking for the game: nothing there yet
    assert!(st(&call("ig:find", "[]"), "error").starts_with("The mod has not written anything yet"));
    assert!(st(&call("ig:res", "[{\"x\":2560,\"y\":1440,\"mode\":0}]"), "error").starts_with("The game has not talked to the mod yet"), "nowhere to send a live change");
    // the game wrote its files: the folder is found two levels down
    let data = saved.join("SaveGames"); fs::create_dir_all(&data).unwrap(); fs::write(data.join("RMS_Alive.txt"), "12.5").unwrap(); fs::write(data.join("Sigeon_Log.txt"), "0.1|[Sigeon_Logger][RMS] library folder: x\r\n0.2|[Sigeon_Logger][ModLoader] Init\r\n0.3|[Sigeon_Logger]other\r\n").unwrap();
    let r = call("ig:find", "[]"); assert!(bs(r.get("data").unwrap(), "found") && bs(r.get("data").unwrap(), "alive") && st(r.get("data").unwrap(), "dir") == p(&data), "{r:?}");
    assert_eq!(fs::read_to_string(data.join("RMS_Picks.txt")).unwrap(), "Phoenix/Phoenix_1054102_9999999_P.pak", "the pick made before is written now");
    let g = call("ig:log", "[]"); assert_eq!(g.get("lines").unwrap().dump(), "[\"[RMS] library folder: x\",\"[ModLoader] Init\"]"); assert_eq!(st(&g, "file"), "Sigeon_Log.txt");

    // picks reach the running game: the old swap off, the new one on
    let id2 = "phoenix_1054500_on_1054001_9999999_p";
    let r = call("ig:pick", &format!("[{{\"hero\":\"Phoenix\",\"id\":\"{id2}\"}}]")); assert!(bs(&r, "saved") && bs(&r, "sent") && bs(&r, "live"), "{r:?}");
    assert_eq!(fs::read_to_string(data.join("RMS_Cmd.txt")).unwrap(), "unmount,Phoenix/Phoenix_1054102_9999999_P.pak;mount,Phoenix/Phoenix_1054500_on_1054001_9999999_P.pak");
    assert_eq!(fs::read_to_string(data.join("RMS_Picks.txt")).unwrap(), "Phoenix/Phoenix_1054500_on_1054001_9999999_P.pak");
    fs::write(data.join("RMS_Cmd.txt"), "#").unwrap();          // the game has read it
    let r = call("ig:pick", "[{\"hero\":\"Phoenix\"}]"); assert!(bs(&r, "sent")); assert_eq!(fs::read_to_string(data.join("RMS_Cmd.txt")).unwrap(), "unmount,Phoenix/Phoenix_1054500_on_1054001_9999999_P.pak"); assert_eq!(fs::read_to_string(data.join("RMS_Picks.txt")).unwrap(), "", "no pick: nothing to mount");

    // a menu list lost (or never written, as for a library made before the menu existed) comes back when the page loads
    fs::remove_file(data.join("RMS_Lib.txt")).unwrap(); fs::remove_file(data.join("RMS_Picks.txt")).unwrap();
    let s = call("ig:state", "[]"); assert_eq!(s.get("lib").unwrap().get("rows").unwrap().arr().len(), 2);
    let list = fs::read_to_string(data.join("RMS_Lib.txt")).expect("the page load writes RMS_Lib.txt"); assert!(list.contains("Phoenix|Phoenix/Phoenix_1054102_9999999_P.pak|1054102|") && list.contains("|1054500 on 1054001|"), "{list}");
    assert!(data.join("RMS_Picks.txt").exists(), "and an RMS_Picks.txt the game can read");

    // resolution: live, and saved for the next start
    fs::write(data.join("RMS_Cmd.txt"), "#").unwrap();
    assert!(st(&call("ig:res", "[{\"x\":100,\"y\":1440,\"mode\":0}]"), "error").contains("between 200 and 16384")); assert!(st(&call("ig:res", "[{\"x\":2560,\"y\":1440,\"mode\":3}]"), "error").contains("window mode"));
    let r = call("ig:res", "[{\"x\":2560,\"y\":1440,\"mode\":0}]"); assert!(bs(&r, "ok") && bs(&r, "sent") && bs(&r, "live") && !bs(&r, "saved"), "{r:?}"); assert_eq!(fs::read_to_string(data.join("RMS_Cmd.txt")).unwrap(), "res,2560,1440,0");
    assert!(fs::read_to_string(&ini).unwrap().contains("ResolutionSizeX=1920"), "the file is left alone without save");
    let r = call("ig:res", "[{\"x\":2560,\"y\":1440,\"mode\":0,\"save\":true}]"); assert!(bs(&r, "saved"), "{r:?}"); assert_eq!(fs::read_to_string(data.join("RMS_Cmd.txt")).unwrap(), "res,2560,1440,0;res,2560,1440,0", "an unread command waits for the next");
    let t = fs::read_to_string(&ini).unwrap(); assert!(t.contains("ResolutionSizeX=2560") && t.contains("ResolutionSizeY=1440") && t.contains("FullscreenMode=0"), "{t}");
    let s = call("ig:state", "[]"); assert_eq!(s.get("res").and_then(|r| r.get("x")).and_then(|x| x.int()), Some(2560));

    // a newer build of a swap in ~mods: the library is updated from it
    fs::write(mods.join("Phoenix_1054102_9999999_P.utoc"), "a longer, newer table of contents").unwrap();
    let s = call("ig:state", "[]"); let row = s.get("lib").unwrap().get("rows").unwrap().arr().iter().find(|r| st(r, "id") == id).cloned().unwrap(); assert!(bs(&row, "newer"));
    let r = call("ig:lib-sync", "[]"); assert_eq!(r.get("synced").and_then(|x| x.int()), Some(1)); assert_eq!(fs::read_to_string(lib.join("Phoenix/Phoenix_1054102_9999999_P.utoc")).unwrap(), "a longer, newer table of contents");
    assert!(!bs(&r.get("lib").unwrap().get("rows").unwrap().arr().iter().find(|r| st(r, "id") == id).cloned().unwrap(), "newer"));

    // taking a swap out of the library puts its copy in ~mods back on
    let r = call("ig:lib-remove", &format!("[\"{id}\"]")); assert_eq!(r.get("lib").unwrap().get("rows").unwrap().arr().len(), 1); assert!(!lib.join("Phoenix/Phoenix_1054102_9999999_P.pak").exists()); assert!(!store.join("Phoenix_1054102_9999999_P/.disabled").exists());

    // taking the mod out: pps and FOV come back
    let r = call("ig:unbuild", "[]"); assert!(bs(&r, "ok"), "{r:?}"); assert_eq!(r.get("enabled").unwrap().dump(), "[\"pps_9999999_P\",\"FOVv2_9999999_P\"]");
    assert!(!b.exists() && !store.join("pps_9999999_P/.disabled").exists() && !store.join("FOVv2_9999999_P/.disabled").exists()); assert!(call("ig:state", "[]").get("built").map_or(true, |x| x.is_null()));
    // busy
    app.acquire("swapper", "build").unwrap(); assert_eq!(st(&call("ig:build", "[]"), "error"), "Another task is running in Skin Swap. Wait for it to finish."); app.release("swapper");
    let _ = fs::remove_dir_all(&base);
}
