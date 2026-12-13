//! install_mod against fake-cli's mod store: pack, check, overrides, backup, replace, and the recovery when the packer crashes.
use rms_core::cli::Cli;
use rms_core::extract::Event;
use rms_core::install::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
struct Env { base: PathBuf, store: PathBuf, cli: Cli, log: Mutex<Vec<(String, String)>> }
fn env(tag: &str) -> Env {
    let base = std::env::temp_dir().join(format!("rms-inst-{}-{tag}", std::process::id())); let _ = fs::remove_dir_all(&base); let store = base.join("store"); fs::create_dir_all(&store).unwrap();
    Env { cli: Cli::new(FAKE, "", ""), store, base, log: Mutex::new(vec![]) }
}
fn touch(p: &Path, t: &str) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, t).unwrap(); }
fn run(e: &Env, src: &Path, name: &str, backup: bool, verify: bool) -> Result<Installed, String> {
    let emit = |ev: Event| if let Event::Log { line, level } = ev { e.log.lock().unwrap().push((line, level)); };
    install_mod(&Ctx { cli: &e.cli, src_dir: src.to_path_buf(), mod_name: name.into(), keep_backup: backup, backup_dir: e.base.join("backups").to_string_lossy().to_string(), verify, usmap: String::new(), emit: &emit, cancelled: &|| false, waive_check: false })
}
fn has(e: &Env, s: &str) -> bool { e.log.lock().unwrap().iter().any(|l| l.0.contains(s)) }
fn level(e: &Env, s: &str) -> String { e.log.lock().unwrap().iter().find(|l| l.0.contains(s)).map(|l| l.1.clone()).unwrap_or_default() }
fn calls(e: &Env) -> Vec<String> { fs::read_to_string(e.base.join("mods-calls.log")).unwrap_or_default().lines().map(String::from).collect() }

#[test]
fn install_flow() {
    // one test: the fake reads its settings from environment variables, which are shared by the whole process
    for v in ["FAKE_PACK_PANIC", "FAKE_CHECK_FAIL", "FAKE_OVERRIDES_FILE", "FAKE_COPY_FAIL", "FAKE_DELETE_FAIL", "FAKE_RENAME_FAIL"] { std::env::remove_var(v); }

    // 1. a clean install
    let e = env("clean"); std::env::set_var("FAKE_MODS", &e.store);
    let src = e.base.join("src"); touch(&src.join("Marvel/Content/a.uasset"), "A"); touch(&src.join("Marvel/Content/a.uexp"), "E");
    let r = run(&e, &src, "Hero_9999999_P", true, true).unwrap();
    assert!(r.ok && r.installed && r.name == "Hero_9999999_P" && r.stage == "HeroBuild_9999999_P", "{r:?}");
    assert!(e.store.join("Hero_9999999_P/Marvel/Content/a.uexp").exists() && !e.store.join("HeroBuild_9999999_P").exists());
    for s in ["Packing the mod with rivals-cli (mods pack, obfuscated) as HeroBuild_9999999_P...", "check: every package reads back and every import resolves", "verify: all 1 overriding package(s) match the game's current layout", "Installed Hero_9999999_P in the game's ~mods folder"] { assert!(has(&e, s), "missing log: {s}\n{:?}", e.log.lock().unwrap()); }
    assert_eq!(level(&e, "Installed Hero"), "ok"); assert!(!has(&e, "backed up"));
    assert_eq!(r.verified.as_ref().map(|v| (v.packages, v.matching)), Some((1, 1)));
    let c = calls(&e); assert!(c.iter().any(|l| l.starts_with("pack ") && l.ends_with("--to HeroBuild_9999999_P --overwrite --obfuscate")), "{c:?}"); assert!(c.iter().any(|l| l == "rename HeroBuild_9999999_P --to Hero_9999999_P"));

    // 2. replacing an installed mod keeps a backup; a leftover build is removed first
    let e = env("replace"); std::env::set_var("FAKE_MODS", &e.store);
    touch(&e.store.join("Hero_9999999_P/old.txt"), "old"); touch(&e.store.join("HeroBuild_9999999_P/junk.txt"), "j");
    let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    let r = run(&e, &src, "Hero_9999999_P", true, true).unwrap(); assert!(r.installed);
    assert!(has(&e, "removing leftover build HeroBuild_9999999_P") && has(&e, "old mod backed up to"));
    assert!(e.base.join("backups/Hero_9999999_P/old.txt").exists(), "the old mod is in the backup folder"); assert!(!e.store.join("Hero_9999999_P/old.txt").exists() && e.store.join("Hero_9999999_P/a.uasset").exists());
    // 2b. a second install over a mod whose backup folder already exists still works (the backup is overwritten)
    let e = env("replace2"); std::env::set_var("FAKE_MODS", &e.store);
    touch(&e.store.join("Hero_9999999_P/old.txt"), "old"); touch(&e.base.join("backups/Hero_9999999_P/older.txt"), "older");
    let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    let r = run(&e, &src, "Hero_9999999_P", true, true).unwrap(); assert!(r.installed, "{r:?}\n{:?}", e.log.lock().unwrap());
    assert!(!has(&e, "backup failed") && e.base.join("backups/Hero_9999999_P/old.txt").exists() && e.store.join("Hero_9999999_P/a.uasset").exists() && !e.store.join("HeroBuild_9999999_P").exists());
    let e = env("nobackup"); std::env::set_var("FAKE_MODS", &e.store); touch(&e.store.join("Hero_9999999_P/old.txt"), "old"); let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    run(&e, &src, "Hero_9999999_P", false, false).unwrap(); assert!(!e.base.join("backups").exists()); assert!(has(&e, "Verification is switched off in Settings")); assert!(!calls(&e).iter().any(|l| l.starts_with("check") || l.starts_with("overrides")));

    // 3. check fails: nothing is replaced, the unfinished build is removed
    let e = env("check"); std::env::set_var("FAKE_MODS", &e.store); touch(&e.store.join("Hero_9999999_P/old.txt"), "old"); let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    std::env::set_var("FAKE_CHECK_FAIL", "import missing"); let r = run(&e, &src, "Hero_9999999_P", true, true).unwrap(); std::env::remove_var("FAKE_CHECK_FAIL");
    assert!(!r.ok && !r.installed); assert!(has(&e, "check failed: import missing") && has(&e, "The finished mod was NOT installed.")); assert!(e.store.join("Hero_9999999_P/old.txt").exists() && !e.store.join("HeroBuild_9999999_P").exists(), "the unfinished build is removed"); assert!(has(&e, "The unfinished build HeroBuild_9999999_P was removed from ~mods."));

    // 4. a layout that differs from the game's copy is only a note
    let e = env("ovr"); std::env::set_var("FAKE_MODS", &e.store); let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    let f = e.base.join("ovr.txt"); fs::write(&f, "x\n  G/a.uasset  (Blueprint)\n    matches the game's current layout\n  G/b.uasset  (Blueprint)\n    differs: moved\n").unwrap(); std::env::set_var("FAKE_OVERRIDES_FILE", &f);
    let r = run(&e, &src, "Hero_9999999_P", false, true).unwrap(); std::env::remove_var("FAKE_OVERRIDES_FILE");
    assert!(r.installed && has(&e, "note: 1 replaced package(s) are laid out differently") && has(&e, "  G/b.uasset: differs: moved")); assert_eq!(r.verified.unwrap().other.len(), 1);

    // 5. the packer crashes on a sound-edited animation: it is left out, the rest installs
    let e = env("panic"); std::env::set_var("FAKE_MODS", &e.store); let src = e.base.join("src");
    for f in ["Marvel/Characters/1011/1011001/Animations/Snd.uasset", "Marvel/Characters/1011/1011001/Animations/Snd.uexp", "Marvel/Characters/1011/1011001/Animations/Ok.uasset", "Marvel/Characters/1011/1011001/Animations/Ok.uexp", "Marvel/Other/z.uasset"] { touch(&src.join(f), "x"); }
    std::env::set_var("FAKE_PACK_PANIC", "Animations/Snd"); let r = run(&e, &src, "Hero_9999999_P", false, false).unwrap(); std::env::remove_var("FAKE_PACK_PANIC");
    assert!(r.installed, "{r:?}\n{:?}", e.log.lock().unwrap()); assert_eq!(r.skipped, Some(vec!["Snd".to_string()]));
    assert!(has(&e, "The packer crashed on one of the files. Looking for the file that does it (2 sound-edited animation file(s) are suspects)...") && has(&e, "Packed without the sound change in: Snd (those animations keep the default skin's sounds)."));
    assert!(e.store.join("Hero_9999999_P/Marvel/Characters/1011/1011001/Animations/Ok.uexp").exists() && !e.store.join("Hero_9999999_P/Marvel/Characters/1011/1011001/Animations/Snd.uasset").exists());
    assert!(src.join("Marvel/Characters/1011/1011001/Animations/Ok.uasset").exists(), "the files that packed stay in the folder"); assert!(!src.join("Marvel/Characters/1011/1011001/Animations/Snd.uasset").exists() && Path::new(&format!("{}_skipped", src.display())).exists());

    // 6. the crash is not the sounds: it is reported, nothing is installed
    let e = env("panic2"); std::env::set_var("FAKE_MODS", &e.store); let src = e.base.join("src");
    for f in ["Marvel/Characters/1011/1011001/Animations/Snd.uasset", "Marvel/Other/Bad.uasset", "Marvel/Other/Fine.uasset"] { touch(&src.join(f), "x"); }
    std::env::set_var("FAKE_PACK_PANIC", "Other/Bad"); let r = run(&e, &src, "Hero_9999999_P", false, false).unwrap(); std::env::remove_var("FAKE_PACK_PANIC");
    assert!(!r.ok && !r.installed); assert!(has(&e, "Still failing without the sound edits, so they are not the cause.") && has(&e, "The packer crashes on these 1 file(s) when packed alone:") && has(&e, "  Marvel/Other/Bad"));
    assert!(has(&e, "mods pack failed:") && !e.store.join("Hero_9999999_P").exists() && !e.store.join("HeroBuild_9999999_P").exists() && !e.store.join("HeroBuild_9999999_PDiag").exists(), "{:?}", e.log.lock().unwrap());
    assert!(src.join("Marvel/Characters/1011/1011001/Animations/Snd.uasset").exists(), "the folder is put back as it was");

    // 7. refused input, and a rename that fails
    let e = env("bad"); std::env::set_var("FAKE_MODS", &e.store); let src = e.base.join("src"); touch(&src.join("a.uasset"), "A");
    assert_eq!(run(&e, &src, "Hero", false, false).unwrap_err(), "The mod name must end with _9999999_P (or another _<number>_P) so the game loads it.");
    assert!(run(&e, &e.base.join("nope"), "Hero_9999999_P", false, false).unwrap_err().starts_with("The built mod folder is missing: "));
    std::env::set_var("FAKE_RENAME_FAIL", "locked"); let r = run(&e, &src, "Hero_9999999_P", false, false).unwrap(); std::env::remove_var("FAKE_RENAME_FAIL");
    assert!(r.ok && r.installed && r.name == "HeroBuild_9999999_P" && has(&e, "rename failed: locked. The new mod is installed as \"HeroBuild_9999999_P\"."));
    // uninstall
    assert_eq!(uninstall_mod(&e.cli, "Nope_9999999_P").dump(), "{\"ok\":false,\"error\":\"No mod named Nope_9999999_P in ~mods\"}");
    assert_eq!(uninstall_mod(&e.cli, "HeroBuild_9999999_P").dump(), "{\"ok\":true}"); assert!(!e.store.join("HeroBuild_9999999_P").exists());
    std::env::set_var("FAKE_DELETE_FAIL", "in use"); fs::create_dir_all(e.store.join("X_9999999_P")).unwrap(); assert_eq!(uninstall_mod(&e.cli, "X_9999999_P").dump(), "{\"ok\":false,\"error\":\"in use\"}"); std::env::remove_var("FAKE_DELETE_FAIL");
    let _ = fs::remove_dir_all(&e.base);
}
