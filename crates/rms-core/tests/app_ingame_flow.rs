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

    // the game's skin table: two heroes with enough rows to count as read
    let tables = base.join("tables"); fs::create_dir_all(&tables).unwrap(); std::env::set_var("FAKE_TABLES_DIR", &tables);
    let rows: Vec<String> = (100..160).flat_map(|n| [format!("{{\"__row\":\"1011{n}\"}}"), format!("{{\"__row\":\"1054{n}\"}}")]).collect();
    fs::write(tables.join("UISkinTable.json"), format!("{{\"rows\":[{}]}}", rows.join(","))).unwrap();
    // and the game's files: the skins of two heroes that have a body file (what the menu lists), next to files that are not one
    let mut files: Vec<String> = (100..160).flat_map(|n| [format!("Marvel/Content/Marvel/Characters/1014/1014{n}/1014{n}_ChildBP.uasset"), format!("Marvel/Content/Marvel/Characters/1054/1054{n}/1054{n}_ChildBP.uasset")]).collect();
    files.push("Marvel/Content/Marvel/Characters/1054/1054999/1054999_ShowBP.uasset".into());
    let assets = base.join("assets.txt"); fs::write(&assets, files.join("\n")).unwrap(); std::env::set_var("FAKE_ASSETS_FILE", &assets);
    // the mods: pps, an extra features mod, a mod that is neither, and two swaps (their files are real, in ~mods)
    put(&store, "pps_9999999_P", &["Marvel/Content/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader.uasset", "Marvel/Content/Marvel/ProjectSigeon/UI/WBP_Sigeon.uasset", "Marvel/Content/Marvel/UI/Blueprints/Login/WBP_UIDPanel.uasset"]);
    put(&store, "FOVv2_9999999_P", &["Marvel/Content/FOV/BP_FovSaveData.uasset", "Marvel/Content/FOV/WBP_FOVHeroSelectBootstrap.uasset", "Marvel/Content/FOV/Settings/FOV_SettingsRows.uasset"]); put(&store, "Other_9999999_P", &["O/o.uasset"]);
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
    // a UID panel step that is refused, and a panel that is not the expected one: the same clean way back
    std::env::set_var("FAKE_APPLY_FAIL", "uid-widget.json"); assert_eq!(st(&call("ig:build", "[]"), "error"), "Adding the menu to the UID panel: error: uid-widget.json was refused"); std::env::remove_var("FAKE_APPLY_FAIL");
    std::env::set_var("FAKE_UID_SLOTS", "3"); assert!(st(&call("ig:build", "[]"), "error").starts_with("This pps's UID panel is not the one the menu was written for")); std::env::remove_var("FAKE_UID_SLOTS");
    assert!(!store.join("RivalsSwapper_9999999_P").exists() && !store.join("pps_9999999_P/.disabled").exists() && !store.join("FOVv2_9999999_P/.disabled").exists());
    // a mod that is not pps
    let _ = call("ig:src", "[{\"pps\":\"Other_9999999_P\"}]"); assert_eq!(st(&call("ig:build", "[]"), "error"), "Other_9999999_P does not look like pps: it has no SIG_ModLoader in it."); let _ = call("ig:src", "[{\"pps\":\"pps_9999999_P\"}]");

    // the build
    let _ = fs::remove_file(base.join("mods-calls.log"));
    let r = call("ig:build", "[]"); assert!(bs(&r, "ok") && st(&r, "name") == "RivalsSwapper_9999999_P", "{r:?}");
    let b = store.join("RivalsSwapper_9999999_P"); let extra = "Marvel/Content/Marvel/RivalsMods/Extra";
    assert!(b.join("Marvel/Content/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader.uasset").exists(), "pps is in the one mod");
    for f in ["BP_SaveData", "WBP_HeroSelectBootstrap", "Settings/Extra_SettingsRows"] { assert!(b.join(format!("{extra}/{f}.uasset")).exists(), "the extra mod is in it under generic names: {f}"); }
    assert!(!b.join("Marvel/Content/FOV/BP_FovSaveData.uasset").exists() && store.join("FOVv2_9999999_P/Marvel/Content/FOV/BP_FovSaveData.uasset").exists(), "the original keeps its own");
    assert!(store.join("pps_9999999_P/.disabled").exists() && store.join("FOVv2_9999999_P/.disabled").exists() && !store.join("Other_9999999_P/.disabled").exists());
    let c = calls(&base); let at = |needle: &str| c.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no call with {needle}: {c:?}"));
    assert!(at("copy pps_9999999_P --to RivalsSwapper_9999999_P --overwrite") < at("copy FOVv2_9999999_P --into RivalsSwapper_9999999_P") && at("copy FOVv2_9999999_P") < at("disable pps_9999999_P") && at("disable FOVv2_9999999_P") < at("move RivalsSwapper_9999999_P --package "), "{c:?}");
    // the menu widget: a copy of pps's art widget under our name, then its variables, then its scripts (a script is written after the ones it calls), then the loader's
    let menu = "/Game/Marvel/RivalsMods/WBP_RmsMenu";
    let made = at(&format!("asset save-as /Game/Marvel/ProjectSigeon/UI/WBP_SigeonArt --to {menu} --from RivalsSwapper_9999999_P --into RivalsSwapper_9999999_P"));
    assert!(at("move RivalsSwapper_9999999_P --package ") < made);
    let vars: Vec<usize> = ["RmsView", "RmsF8Down", "RmsBtns", "RmsActs", "RmsOn", "RmsOrigPawn", "RmsOrigSkin", "RmsList", "RmsScroll", "RmsTried"].iter().map(|v| at(&format!("asset add-variable {menu} --name {v} --type "))).collect();
    assert!(made < vars[0] && vars.windows(2).all(|w| w[0] < w[1]), "{c:?}");
    let window = at("asset save-as /Game/Marvel/ProjectSigeon/UI/WBP_SigeonArt --to /Game/Marvel/RivalsMods/WBP_RmsView --from RivalsSwapper_9999999_P --into RivalsSwapper_9999999_P");
    assert!(window > made && window < at(&format!("assemble-script {menu} --new-function RmsLog ")), "the window exists before the scripts that name it");
    let table = at("asset list game --filter _ChildBP"); assert!(!c.iter().any(|l| l.contains("asset table ")), "the files say which skins there are");
    let brain: Vec<usize> = ["RmsLog", "RmsBeat", "RmsCvarLock", "RmsAdd", "RmsMkText", "RmsMkBtn", "RmsFmt", "RmsCvEdit", "RmsHeroSkins", "RmsPicked", "RmsPickSave", "RmsLive", "RmsHold", "RmsMenuBuild", "RmsMenuClose", "RmsMenuOpen", "RmsMenuToggle", "RmsClick", "RmsMenuKeys", "RmsBrainStart"].iter().map(|f| at(&format!("assemble-script {menu} --new-function {f} "))).collect();
    assert!(vars[9] < table && table < brain[0] && brain.windows(2).all(|w| w[0] < w[1]), "a menu function is written after the ones it calls");
    let order: Vec<usize> = ["RmsLibDir", "RmsApply", "RmsSetRes", "RmsCvar", "RmsPoll", "RmsStart"].iter().map(|f| at(&format!("--new-function {f} "))).collect(); assert!(order.windows(2).all(|w| w[0] < w[1]) && order[0] > brain[19], "a function is written after the ones it calls");
    assert!(!c.iter().any(|l| l.contains("--new-function RmsCvarLock") && l.contains("SIG_ModLoader")), "the lock lives in the widget only");
    assert!(at("asset script /Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader --export MountMods --as-text --from RivalsSwapper_9999999_P") > order[5] && at("--export MountMods --text-file") > at("--as-text"), "MountMods is read and rewritten after the loader's scripts");
    // the menu goes into the UID panel: a slot, the widget, its place, then pps's widget there starts it
    let uid = "/Game/Marvel/UI/Blueprints/Login/WBP_UIDPanel";
    assert!(at(&format!("asset info {uid} --from RivalsSwapper_9999999_P")) > at("--export MountMods --text-file") && at(&format!("asset dump {uid} --from RivalsSwapper_9999999_P")) < at("uid-slot.json"));
    let steps: Vec<usize> = ["uid-slot.json", "uid-widget.json", "uid-layout.json"].iter().map(|f| at(f)).collect(); assert!(steps.windows(2).all(|w| w[0] < w[1]), "{c:?}");
    let applied = |f: &str| fs::read_to_string(b.join(".applied").join(f)).unwrap();
    assert!(applied("uid-slot.json").contains("duplicate_exports") && applied("uid-slot.json").contains("CanvasPanelSlot_Rms"), "{}", applied("uid-slot.json"));
    let w = j(&applied("uid-widget.json")); let add = w.get("edits").and_then(|e| e.get("add_exports")).map(|a| a.arr()[0].clone()).unwrap();
    assert!(st(&add, "class") == "/Game/Marvel/RivalsMods/WBP_RmsMenu.WBP_RmsMenu_C" && add.get("outer").and_then(|x| x.int()) == Some(15), "inside the panel's widget tree: {add:?}");
    assert!(applied("uid-layout.json").contains("Slots[2]") && applied("uid-layout.json").contains("LayoutData.Anchors.Maximum.X"));
    let hook = at("asset script /Game/Marvel/ProjectSigeon/UI/WBP_Sigeon --export Construct --as-text --from RivalsSwapper_9999999_P"); assert!(!c.iter().any(|l| l.contains("uid-fade.json") || l.contains("uid-back.json")), "the panel's own look is left alone");
    assert!(hook > steps[2] && at("assemble-script /Game/Marvel/ProjectSigeon/UI/WBP_Sigeon --export Construct --text-file") > hook, "the panel widget's script is read, then written, last");
    assert!(c.iter().filter(|l| l.contains("assemble-script")).all(|l| l.contains("--allow-unchecked") && l.contains("--into RivalsSwapper_9999999_P") && (l.contains("/Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader") || l.contains(menu) || l.contains("/Game/Marvel/ProjectSigeon/UI/WBP_Sigeon "))));
    assert!(c.iter().any(|l| l.contains("--signature () -> Dir: Str")) && c.iter().any(|l| l.contains("--signature (W: Int, H: Int, Mode: Int)")));
    let mm = fs::read_to_string(b.join(".scripts/MountMods.txt")).unwrap(); let ls: Vec<&str> = mm.lines().collect(); let i = ls.iter().position(|l| *l == "LocalVirtualFunction RmsStart()").expect("the hook is in MountMods"); assert!(ls[i + 1].starts_with("CallMulticastDelegate"), "{ls:?}");
    assert!(!mm.contains('\r'), "no carriage returns in what the tool reads");
    assert!(fs::read_to_string(b.join(".scripts/RmsPoll.txt")).unwrap().contains("RMS_Cmd.txt"));
    assert!(fs::read_to_string(b.join(".scripts/RmsCvarLock.txt")).unwrap().contains("RMS_Cvars.txt") && fs::read_to_string(b.join(".scripts/RmsMenuKeys.txt")).unwrap().contains("F8"));
    let sk = fs::read_to_string(b.join(".scripts/RmsHeroSkins.txt")).unwrap(); assert!(sk.contains("EqualEqual_IntInt(LocalVariable(HeroID), 1054)") && sk.contains("\"Hero 1014;1014001|Default;1014100|Skin 100;") && !sk.contains("1054999"), "the menu lists the skins the game has a body file for: {sk}");
    let hk = fs::read_to_string(b.join(".scripts/Construct.txt")).unwrap(); assert!(hk.contains("RmsBrainStart") && hk.contains("ExecuteUbergraph_WBP_Sigeon(799)") && !hk.contains('\r'), "{hk}");
    assert!(events.lock().unwrap().iter().any(|e| e.0 == "task:event:ingame" && st(&e.1, "line") == "The F8 menu lists 122 skins of 2 heroes"), "{:?}", events.lock().unwrap());
    let said = |line: &str| events.lock().unwrap().iter().any(|e| e.0 == "task:event:ingame" && st(&e.1, "line") == line);
    assert!(said("Gave the extra mod's 3 files generic names"), "{:?}", events.lock().unwrap());
    assert!(c.iter().filter(|l| l.contains("mods move ") || l.starts_with("move ")).all(|l| l.matches("--package").count() == 1), "one file per move: {c:?}");
    // a file the Toolkit cannot follow keeps its name, and the others are still renamed
    assert!(bs(&call("ig:unbuild", "[]"), "ok"), "put back before building again");
    std::env::set_var("FAKE_MOVE_FAIL", "WBP_FOVHeroSelectBootstrap"); std::env::remove_var("FAKE_ASSETS_FILE"); let s = call("ig:build", "[]"); std::env::remove_var("FAKE_MOVE_FAIL"); assert_eq!(st(&s, "error"), "", "{s:?}");
    assert!(b.join("Marvel/Content/FOV/WBP_FOVHeroSelectBootstrap.uasset").exists() && b.join(format!("{extra}/BP_SaveData.uasset")).exists() && b.join(format!("{extra}/Settings/Extra_SettingsRows.uasset")).exists());
    assert!(said("The game's skin files could not be listed (it showed only 0): some skins in the menu may not work") && said("Read the game's skin table: 120 skins"), "the skin table is the fall back: {:?}", events.lock().unwrap());
    assert!(said("Gave 2 of the extra mod's 3 files generic names") && said("The file that would be WBP_HeroSelectBootstrap keeps its original name: a game screen that uses it could not be repointed safely, so it works as before"), "{:?}", events.lock().unwrap());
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
