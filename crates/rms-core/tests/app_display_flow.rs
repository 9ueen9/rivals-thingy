//! The Display page's channels (ds:*) against a GameUserSettings.ini in a temp folder.
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::sync::Arc;

fn j(t: &str) -> V { json::parse(t).unwrap() }
fn n(v: &V, k: &str) -> i64 { v.get(k).and_then(|x| x.int()).unwrap_or(-1) }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }
const INI: &str = "[/Script/Engine.GameUserSettings]\r\nbUseVSync=False\r\n\r\n[/Script/Marvel.MarvelGameUserSettings]\r\nResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nLastUserConfirmedResolutionSizeX=1920\r\nLastUserConfirmedResolutionSizeY=1080\r\nDesiredScreenWidth=1920\r\nDesiredScreenHeight=1080\r\nFullscreenMode=1\r\nLastConfirmedFullscreenMode=1\r\nFrameRateLimit=0.000000\r\nbUseVSync=False\r\nCASSharpness=0.800000\r\n\r\n[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\n";

#[test]
fn display_flow() {
    let base = std::env::temp_dir().join(format!("rms-display-{}", std::process::id())); let _ = fs::remove_dir_all(&base); fs::create_dir_all(&base).unwrap();
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(|_, _| {}));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));
    let ini = base.join("GameUserSettings.ini"); let ps = ini.to_string_lossy().replace('\\', "/");

    // no file yet: the page says so and nothing can be written
    app.save_settings(&V::obj_of(vec![("dsIni", V::s(&ps))]));
    let s = call("ds:state", "[]"); assert!(!bs(&s, "exists") && !bs(&s, "readable"), "{s:?}");
    assert!(call("ds:apply", r#"[{"x":1280,"y":720}]"#).get("error").unwrap().str().unwrap().contains("was not found"));

    // read it
    fs::write(&ini, INI).unwrap();
    let s = call("ds:state", "[]"); assert!(bs(&s, "exists") && bs(&s, "readable") && !bs(&s, "readOnly") && !bs(&s, "hasBackup") && !bs(&s, "instant"), "{s:?}");
    assert_eq!((n(&s, "x"), n(&s, "y"), n(&s, "mode")), (1920, 1080, 1));

    // the other settings: only those with a line in the file are listed
    let ids: Vec<String> = s.get("opts").unwrap().arr().iter().map(|o| o.get("id").unwrap().str().unwrap().to_string()).collect();
    assert_eq!(ids, ["fps", "vsync", "cas", "sgShadow"], "{ids:?}");
    // a bad value is refused and the file stays
    for bad in [r#"[{"x":100,"y":720}]"#, r#"[{"x":1280,"y":99999}]"#, r#"[{"mode":3}]"#, r#"[{"o":{"fps":9999}}]"#, r#"[{"o":{"vsync":5}}]"#, r#"[{"o":{"nope":1}}]"#, r#"[{"o":{"hdr":true}}]"#] { assert!(call("ds:apply", bad).get("error").is_some(), "{bad}"); }
    assert_eq!(fs::read_to_string(&ini).unwrap(), INI);

    // resolution + mode written to every key; the first change keeps a copy of the original
    let s = call("ds:apply", r#"[{"x":2560,"y":1440,"mode":2}]"#);
    assert!(bs(&s, "changed") && bs(&s, "hasBackup"), "{s:?}"); assert_eq!((n(&s, "x"), n(&s, "y"), n(&s, "mode")), (2560, 1440, 2));
    let t = fs::read_to_string(&ini).unwrap();
    for k in ["ResolutionSizeX", "LastUserConfirmedResolutionSizeX", "DesiredScreenWidth"] { assert!(t.contains(&format!("{k}=2560\r\n")), "{k}"); }
    for k in ["ResolutionSizeY", "LastUserConfirmedResolutionSizeY", "DesiredScreenHeight"] { assert!(t.contains(&format!("{k}=1440\r\n")), "{k}"); }
    assert!(t.contains("FullscreenMode=2\r\n") && t.contains("LastConfirmedFullscreenMode=2\r\n") && t.contains("bUseVSync=False\r\n"));
    // the other settings, with the resolution in the same save; the file keeps its own spelling
    let s = call("ds:apply", r#"[{"o":{"fps":144,"vsync":true,"cas":0.55,"sgShadow":1}}]"#); assert!(s.get("error").is_none() && bs(&s, "changed"), "{s:?}");
    let t = fs::read_to_string(&ini).unwrap();
    for l in ["FrameRateLimit=144.000000\r\n", "bUseVSync=True\r\n", "CASSharpness=0.550000\r\n", "sg.ShadowQuality=1\r\n", "FullscreenMode=2\r\n"] { assert!(t.contains(l), "{l}"); }
    let val = |s: &V, id: &str| s.get("opts").unwrap().arr().iter().find(|o| o.get("id").unwrap().str() == Some(id)).unwrap().get("v").unwrap().clone();
    assert_eq!(val(&s, "fps").int(), Some(144)); assert_eq!(val(&s, "vsync").bool(), Some(true)); assert_eq!(val(&s, "sgShadow").int(), Some(1));
    let s = call("ds:apply", r#"[{"o":{"fps":144,"vsync":true,"cas":0.55,"sgShadow":1}}]"#); assert!(!bs(&s, "changed"));
    let s = call("ds:apply", r#"[{"o":{"fps":0,"vsync":false,"cas":0.8,"sgShadow":3}}]"#); assert!(bs(&s, "changed"));
    assert_eq!(fs::read_to_string(&ini).unwrap(), t.replace("FrameRateLimit=144.000000", "FrameRateLimit=0.000000").replace("bUseVSync=True", "bUseVSync=False").replace("CASSharpness=0.550000", "CASSharpness=0.800000").replace("sg.ShadowQuality=1", "sg.ShadowQuality=3"));
    // the same values again write nothing
    let s = call("ds:apply", r#"[{"x":2560,"y":1440,"mode":2}]"#); assert!(!bs(&s, "changed"));
    // one part alone
    let s = call("ds:apply", r#"[{"mode":0}]"#); assert_eq!((n(&s, "x"), n(&s, "y"), n(&s, "mode")), (2560, 1440, 0));

    // a read-only file is written anyway and locked again
    let mut perm = fs::metadata(&ini).unwrap().permissions(); perm.set_readonly(true); fs::set_permissions(&ini, perm).unwrap();
    assert!(bs(&call("ds:state", "[]"), "readOnly"));
    let s = call("ds:apply", r#"[{"x":1280,"y":720}]"#); assert!(s.get("error").is_none(), "{s:?}"); assert_eq!(n(&s, "x"), 1280);
    assert!(fs::metadata(&ini).unwrap().permissions().readonly(), "locked again");

    // restore: the file as it was before the first change (also when it is read-only)
    let s = call("ds:restore", "[]"); assert!(s.get("error").is_none(), "{s:?}");
    let mut perm = fs::metadata(&ini).unwrap().permissions(); perm.set_readonly(false); fs::set_permissions(&ini, perm).unwrap();
    assert_eq!(fs::read_to_string(&ini).unwrap(), INI);

    // presets: save, rename by saving the same size again, delete
    let s = call("ds:preset:save", r#"[{"name":"  Stretched  ","x":1440,"y":1080}]"#); assert_eq!(s.get("presets").unwrap().arr().len(), 1);
    assert_eq!(s.get("presets").unwrap().arr()[0].get("name").unwrap().str(), Some("Stretched"));
    let s = call("ds:preset:save", r#"[{"x":1440,"y":1080,"name":"4:3"}]"#); assert_eq!(s.get("presets").unwrap().arr().len(), 1); assert_eq!(s.get("presets").unwrap().arr()[0].get("name").unwrap().str(), Some("4:3"));
    let s = call("ds:preset:save", r#"[{"x":2560,"y":1080}]"#); let list = s.get("presets").unwrap().arr(); assert_eq!(list.len(), 2); assert_eq!(list[1].get("name").unwrap().str(), Some("2560 \u{d7} 1080"));
    assert!(call("ds:preset:save", r#"[{"x":5,"y":5}]"#).get("error").is_some());
    let id = list[0].get("id").unwrap().str().unwrap().to_string();
    let s = call("ds:preset:delete", &format!(r#"["{id}"]"#)); assert_eq!(s.get("presets").unwrap().arr().len(), 1);
    // the presets and the instant-save choice are kept with the settings
    let s = call("ds:instant", "[true]"); assert!(bs(&s, "instant")); assert!(bs(&call("ds:state", "[]"), "instant")); assert_eq!(call("ds:state", "[]").get("presets").unwrap().arr().len(), 1);
    assert!(!bs(&call("ds:instant", "[false]"), "instant"));
    // the Read only toggle locks and unlocks the file; saving still works while it is locked
    let s = call("ds:readonly", "[true]"); assert!(bs(&s, "readOnly"), "{s:?}"); assert!(fs::metadata(&ini).unwrap().permissions().readonly());
    let s = call("ds:apply", r#"[{"x":1366,"y":768}]"#); assert!(s.get("error").is_none() && bs(&s, "readOnly"), "{s:?}"); assert!(fs::metadata(&ini).unwrap().permissions().readonly(), "locked again");
    let s = call("ds:readonly", "[false]"); assert!(!bs(&s, "readOnly")); assert!(!fs::metadata(&ini).unwrap().permissions().readonly());
    // the aspect ratio lock is remembered; wrong values are refused
    assert!(call("ds:state", "[]").get("ratio").unwrap().get("w").is_none());
    let s = call("ds:ratio", r#"[{"on":true,"w":21,"h":9,"fill":"x"}]"#); let r = s.get("ratio").unwrap(); assert!(bs(r, "on") && r.get("w").unwrap().int() == Some(21) && r.get("h").unwrap().int() == Some(9) && r.get("fill").unwrap().str() == Some("x"), "{s:?}");
    for bad in [r#"[{"on":true,"w":0,"h":9,"fill":"x"}]"#, r#"[{"on":true,"w":16,"h":1000,"fill":"x"}]"#, r#"[{"on":true,"w":16,"h":9,"fill":"z"}]"#, r#"[{"on":true,"w":16}]"#] { assert!(call("ds:ratio", bad).get("error").is_some(), "{bad}"); }
    assert_eq!(call("ds:state", "[]").get("ratio").unwrap().get("w").unwrap().int(), Some(21));
    let _ = fs::remove_dir_all(&base);
}
