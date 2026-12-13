//! weaponsweep::ensure against fake-cli: written once per game version, only after the weapon cues were read, nothing when the game lists nothing.
use rms_core::cli::Cli;
use rms_core::extract::GameCache;
use rms_core::json::V;
use rms_core::weaponsweep::{ensure, SWEEP_VERSION};
use std::fs;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");

#[test]
fn ensure_writes_once_per_game_version() {
    let base = std::env::temp_dir().join(format!("rms-sweep-{}", std::process::id())); let _ = fs::remove_dir_all(&base); fs::create_dir_all(base.join("store")).unwrap();
    std::env::set_var("FAKE_MODS", base.join("store"));
    let assets = base.join("assets.txt"); fs::write(&assets, "/Game/Marvel/Characters/1011/1011001/Cues/WeaponCue/Cue_A_BP\n/Game/Marvel/Characters/1011/1011301/Cues/WeaponCue/Cue_A_301_BP\n/Game/Marvel/Characters/1011/1011001/Weapons/W_Gun\n").unwrap();
    let cli = Cli::new(FAKE, "", ""); let cache = GameCache::new(&base.join("game-extract").to_string_lossy()); let mut logs: Vec<String> = vec![];
    let sweeps = || fs::read_to_string(base.join("store").parent().unwrap().join("mods-calls.log")).unwrap_or_default().lines().filter(|l| l.starts_with("asset list")).count();
    let stamp = |cues: bool| { let mut o = vec![("sig", V::s("x")), ("base", V::Bool(true))]; if cues { o.push(("cues", V::Int(2))); } cache.write_stamp(&V::obj_of(o)); };

    std::env::set_var("FAKE_ASSETS_FILE", &assets);
    assert_eq!(ensure(&cli, &cache, "1", &mut |l, _| logs.push(l.into())).unwrap(), "", "no stamp yet"); assert_eq!(sweeps(), 0);
    stamp(false); assert_eq!(ensure(&cli, &cache, "1", &mut |_, _| {}).unwrap(), "", "cues not read yet"); assert_eq!(sweeps(), 0);
    stamp(true); std::env::set_var("FAKE_ASSETS_FILE", base.join("none.txt"));
    assert_eq!(ensure(&cli, &cache, "1", &mut |_, _| {}).unwrap(), "", "the game listed nothing"); assert!(cache.read_stamp().unwrap().get("sweep").is_none());
    std::env::set_var("FAKE_ASSETS_FILE", &assets);
    let f = ensure(&cli, &cache, "9.9.9", &mut |l, lv| logs.push(format!("{lv}|{l}"))).unwrap();
    assert_eq!(f, base.join("weapon-sweep.txt").to_string_lossy()); let t = fs::read_to_string(&f).unwrap();
    assert!(t.starts_with("Rivals Mods Suite weapon sweep (9.9.9)") && t.contains("== Hero 1011 ==") && t.contains("Weapons folder: 1 package(s) in skin(s) 001"), "{t}");
    assert!(matches!(cache.read_stamp().unwrap().get("sweep"), Some(V::Int(i)) if *i == SWEEP_VERSION) && matches!(cache.read_stamp().unwrap().get("cues"), Some(V::Int(2))));
    assert!(logs.iter().any(|l| l.starts_with("dim|Weapon sweep: ") && l.contains("weapon-sweep.txt")), "{logs:?}");
    let n = sweeps(); assert_eq!(ensure(&cli, &cache, "9.9.9", &mut |_, _| {}).unwrap(), "", "second time"); assert_eq!(sweeps(), n);
    fs::remove_file(&f).unwrap(); assert_eq!(ensure(&cli, &cache, "9.9.9", &mut |_, _| {}).unwrap(), f, "the file is gone: written again");
    let _ = fs::remove_dir_all(&base);
}
