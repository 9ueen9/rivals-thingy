//! usmap:update against a local "GitHub" (curl reads file:// URLs): download, keep, skip when up to date, remember a file rivals-cli cannot load.
use rms_core::ipc::{App, Paths};
use rms_core::json::{self, V};
use std::fs;
use std::sync::Arc;

fn j(t: &str) -> V { json::parse(t).unwrap() }
fn bs(v: &V, k: &str) -> bool { v.get(k).map_or(false, |x| x.truthy()) }

#[test]
fn usmap_update_flow() {
    let base = std::env::temp_dir().join(format!("rms-um-{}", std::process::id())); let _ = fs::remove_dir_all(&base); fs::create_dir_all(&base).unwrap();
    let mut body = vec![0xC4u8, 0x30]; body.resize(150_000, 7);
    let f1 = base.join("old.usmap"); fs::write(&f1, &body).unwrap(); let f2 = base.join("new.usmap"); fs::write(&f2, &body).unwrap();
    let url = |p: &std::path::Path| format!("file://{}", p.to_string_lossy().replace('\\', "/"));
    let api = base.join("api.json");
    let list = |names: &[(&str, &std::path::Path)]| V::Arr(names.iter().map(|(n, p)| V::obj_of(vec![("type", V::s("file")), ("name", V::s(n)), ("download_url", V::s(&url(p)))])).collect()).dump();
    fs::write(&api, list(&[("5.3.2-4042190+++depot_marvel+S11.0_release-Marvel.usmap", &f1), ("5.3.2-4100000+++depot_marvel+S12.0_release-Marvel.usmap", &f2), ("readme.md", &f1)])).unwrap();
    std::env::set_var("RMS_USMAP_API", url(&api));
    let app = App::new_arc(Paths { data_dir: base.join("u"), app_data: base.join("a"), app_dir: base.join("app"), exe_dir: base.join("exe"), resources: None, version: "1.0.0".into() }, Arc::new(|_, _| {}));
    let call = |ch: &str, a: &str| j(&app.handle(ch, a));

    let r = call("usmap:update", "[]"); assert!(bs(&r, "ok") && bs(&r, "fresh") && r.get("build").unwrap().int() == Some(4100000), "{r:?}");
    assert!(app.usmap_dir().join("5.3.2-4100000+++depot_marvel+S12.0_release-Marvel.usmap").exists());
    assert!(app.env().get("usmap").and_then(|x| x.str()).unwrap().contains("4100000"), "the downloaded file is the one in use");
    // an older file picked by hand is let go when a newer one was downloaded
    let old = base.join("picked.usmap"); fs::write(&old, &body).unwrap(); app.save_settings(&V::obj_of(vec![("usmap", V::s(&old.to_string_lossy()))]));
    let r = call("usmap:update", "[]"); assert_eq!(r.get("replaced").and_then(|x| x.str()), Some("picked.usmap"), "{r:?}"); assert!(bs(&r, "used"), "{r:?}");
    let r = call("usmap:update", "[]"); assert!(bs(&r, "ok") && !bs(&r, "fresh") && r.get("build").unwrap().int() == Some(4100000), "{r:?}");
    // a list without a usable file says what it saw
    fs::write(&api, list(&[("readme.md", &f1)])).unwrap();
    let r = call("usmap:update", "[]"); assert!(r.get("error").and_then(|e| e.str()).unwrap().contains("readme.md"), "{r:?}");
    // a file that is not a mappings file is refused
    let junk = base.join("junk.usmap"); fs::write(&junk, vec![1u8; 200_000]).unwrap(); fs::write(&api, list(&[("5.3.2-4200000+++x.usmap", &junk)])).unwrap();
    let r = call("usmap:update", "[]"); assert!(r.get("error").and_then(|e| e.str()).unwrap().contains("not a mappings file"), "{r:?}");
    let _ = fs::remove_dir_all(&base);
}
