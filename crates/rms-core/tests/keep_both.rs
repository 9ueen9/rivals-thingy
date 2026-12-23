//! "Keep both skins' sounds": the record keeps one entry per hero AND replaced skin, and No Shake's montages apply every swap of a hero in turn.
use rms_core::camera::{retag_bytes, retag_records, SoundRec};
use rms_core::ns_util::{self as u, Rec, SwapSfx};

fn e(c: &str, s: &str, t: &str, n: &str, both: bool) -> SwapSfx { SwapSfx { ch: c.into(), sfx: s.into(), target: t.into(), name: n.into(), detected: false, both } }
fn tmpfile(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("rms-keepboth-{}-{n}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d.join("swap-sfx.json") }

#[test]
fn the_record_keeps_the_default_and_the_replaced_skin_side_by_side() {
    let f = tmpfile("rec");
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "304", "001", "!ss_A", true)));
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "301", "100", "!ss_B", true)));
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1016", "502", "001", "!ss_L", true)));
    let all = u::read_swap_sfx(&f);
    assert_eq!(all.iter().map(|x| (x.ch.as_str(), x.sfx.as_str(), x.target.as_str(), x.both)).collect::<Vec<_>>(), vec![("1048", "304", "001", true), ("1048", "301", "100", true), ("1016", "502", "001", true)]);
    // building the same replaced skin again replaces just its entry (also when it got another name)
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "306", "100", "!ss_B2", true)));
    let all = u::read_swap_sfx(&f); assert_eq!(all.iter().filter(|x| x.ch == "1048").map(|x| x.sfx.as_str()).collect::<Vec<_>>(), vec!["304", "306"]);
    // without the option the newest build is the hero's only entry, as before
    u::record_swap_sfx(&f, Rec::Set(&e("1048", "301", "100", "!ss_C", false)));
    let all = u::read_swap_sfx(&f); assert_eq!(all.iter().filter(|x| x.ch == "1048").count(), 1);
    // switching one skin's swap off drops only that skin's entry
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "304", "001", "!ss_A", true)));
    u::record_swap_sfx(&f, Rec::ClearTarget("1048", "100"));
    let all = u::read_swap_sfx(&f); assert_eq!(all.iter().filter(|x| x.ch == "1048").map(|x| x.target.as_str()).collect::<Vec<_>>(), vec!["001"]);
    let _ = std::fs::remove_dir_all(f.parent().unwrap());
}

#[test]
fn a_record_without_the_flag_reads_as_built_without_the_option() {
    let f = tmpfile("old"); std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, r#"{"entries":[{"char":"1048","sfx":"304","target":"001","name":"!ss_A","at":"2026-12-01T00:00:00.000Z"}]}"#).unwrap();
    let all = u::read_swap_sfx(&f); assert_eq!(all.len(), 1); assert!(!all[0].both);
    let _ = std::fs::remove_dir_all(f.parent().unwrap());
}

#[test]
fn montages_apply_each_swap_of_a_hero_to_the_tags_the_one_before_left() {
    let rec = |t: i32, pos: usize| SoundRec { cls: "AN_AkEvent".into(), tag: Some(t), pos: Some(pos) };
    let mk = || { let mut b = vec![0u8; 12]; let tags = [1u16, 304, 301, 301, 1, 304]; for (i, t) in tags.iter().enumerate() { b[i * 2..i * 2 + 2].copy_from_slice(&t.to_le_bytes()); } (b, vec![rec(1, 0), rec(304, 2), rec(301, 4), rec(301, 6), rec(1, 8), rec(304, 10)]) };
    let tags = |b: &[u8]| -> Vec<u16> { (0..6).map(|i| u16::from_le_bytes([b[i * 2], b[i * 2 + 1]])).collect() };
    let (mut b, mut s) = mk();
    assert_eq!(retag_records(&mut b, &mut s, 304, 1), (2, 2)); assert_eq!(retag_records(&mut b, &mut s, 301, 100), (0, 2));
    assert_eq!(tags(&b), vec![999, 1, 100, 100, 999, 1]);
    // one swap alone does what it always did, and retag_bytes (which leaves the records alone) agrees
    let (mut b1, s1) = mk(); assert_eq!(retag_bytes(&mut b1, &s1, 304, 1), (2, 2));
    let (mut b2, mut s2) = mk(); assert_eq!(retag_records(&mut b2, &mut s2, 304, 1), (2, 2)); assert_eq!(b1, b2);
}

mod support;
use rms_core::swap::{run_scratch, Also, Args, Engine};

/// a whole build over the small test folder (hero 9996): with another swap's sound choice given, the animation files that hold its sounds are written too, and the log says so
#[test]
fn a_build_writes_the_other_swaps_sounds_into_the_shared_animation_files() {
    let dir = support::root().join("swap"); let tmp = std::env::temp_dir().join(format!("rms-keepboth-build-{}", std::process::id())); let _ = std::fs::remove_dir_all(&tmp);
    let run = |name: &str, also: Vec<Also>| -> (Vec<String>, Vec<String>) {
        let out = tmp.join(name);
        let a = Args { vanilla: dir.join("v9").to_string_lossy().to_string(), out: out.to_string_lossy().to_string(), ch: "9996".into(), new_skin: "004".into(), target: "001".into(), sfx_skin: Some("504".into()), voice_skin: Some("502".into()), no_sfx: false, replace: "child,show,like".into(), follow: false, ids: None, also };
        let mut logs: Vec<String> = vec![]; let (ok, err) = run_scratch(&mut Engine::new(), &a, &mut |m| logs.push(m.to_string())); assert!(ok && err.is_empty(), "{err}");
        let mut files: Vec<String> = vec![]; fn go(d: &std::path::Path, root: &std::path::Path, v: &mut Vec<String>) { for e in std::fs::read_dir(d).unwrap().flatten() { let p = e.path(); if p.is_dir() { go(&p, root, v) } else { v.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")); } } }
        go(&out, &out, &mut files); files.sort(); (logs.join("\n").split('\n').map(String::from).collect(), files)
    };
    let (l0, f0) = run("alone", vec![]);
    assert!(!l0.iter().any(|l| l.contains("also keeping")));
    // another swap of this hero: skin 100 <- 301 (AS_Share holds a 301 sound next to the default's own)
    let (l1, f1) = run("both", vec![Also { sfx: 301, tgt: 100, alias: None, voice: None }]);
    assert!(l1.iter().any(|l| l.contains("SFX also keeping the sounds of your other swap(s) of this hero: skin 100 <- skin 301")), "{l1:?}");
    assert!(f1.iter().any(|f| f.ends_with("AS_Share.uasset")) && !f0.iter().any(|f| f.ends_with("AS_Share.uasset")), "AS_Share is written only for the other swap");
    assert!(f1.len() > f0.len());
    // what the own swap wrote stays the same
    for f in &f0 { assert!(f1.contains(f), "{f}"); }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn only_lady_lokis_hero_reads_the_costume_animations() {
    assert!(rms_core::app_swapper::has_animation_toggle("1016"));
    for h in ["1048", "1014", "1011", "9996", ""] { assert!(!rms_core::app_swapper::has_animation_toggle(h), "{h}"); }
}

#[test]
fn deleting_the_newest_swap_brings_the_one_before_it_back() {
    let f = tmpfile("newest");
    let sfx_of = |f: &std::path::Path, hero: &str| u::newest_choice(u::read_swap_sfx(f)).into_iter().filter(|x| x.ch == hero).map(|x| format!("{}/{}", x.sfx, x.target)).collect::<Vec<_>>();
    // the default swap (sounds of 301), then another skin's swap (sounds of 506), both built without the option: the newest decides, as before
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "301", "001", "!ss_default", false)));
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "506", "100", "!ss_100", false)));
    assert_eq!(sfx_of(&f, "1048"), vec!["506/100"]);
    // deleting it: the default swap's own choice is back (not a guess from its name)
    u::record_swap_sfx(&f, Rec::RemoveName("!ss_100"));
    assert_eq!(sfx_of(&f, "1048"), vec!["301/001"]);
    // another skin's swap built with the default sounds: the montages carry nothing for the hero while it is the newest, and the default's choice returns when it is deleted
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", u::NO_SFX, "100", "!ss_100b", false)));
    assert!(sfx_of(&f, "1048").is_empty());
    u::record_swap_sfx(&f, Rec::RemoveName("!ss_100b"));
    assert_eq!(sfx_of(&f, "1048"), vec!["301/001"]);
    // rebuilding a swap replaces its own entry and makes it the newest
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "506", "100", "!ss_100", false)));
    u::record_swap_sfx(&f, Rec::SetKeep(&e("1048", "302", "001", "!ss_default", false)));
    assert_eq!(sfx_of(&f, "1048"), vec!["302/001"]);
    u::record_swap_sfx(&f, Rec::RemoveName("!ss_default"));
    assert_eq!(sfx_of(&f, "1048"), vec!["506/100"]);
    let _ = std::fs::remove_dir_all(f.parent().unwrap());
}

#[test]
fn a_newest_swap_with_the_option_carries_all_of_the_heros_swaps() {
    let all = vec![e("1048", "301", "001", "a", false), e("1048", "506", "100", "b", true), e("1048", u::NO_SFX, "200", "c", true), e("1016", "502", "001", "d", false)];
    let got: Vec<String> = u::newest_choice(all).into_iter().map(|x| format!("{}:{}/{}", x.ch, x.sfx, x.target)).collect();
    assert_eq!(got, vec!["1048:301/001", "1048:506/100", "1016:502/001"]);
}
