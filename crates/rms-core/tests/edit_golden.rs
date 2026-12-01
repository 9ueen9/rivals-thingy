//! montage.rs and edit.rs must answer exactly like the JavaScript. tests/edit/golden.txt is written by `node gen-golden-edit.js` (repo root)
//! over real file lists (paths.txt) and real `mods overrides --values` output (overrides-a.txt, overrides-b.txt).
use rms_core::edit::*;
use rms_core::montage;
use std::fs;
use std::path::Path;

fn read(dir: &Path, f: &str) -> String { fs::read_to_string(dir.join(f)).unwrap().replace('\r', "") }
fn lines(t: &str) -> Vec<String> { t.split('\n').filter(|l| !l.is_empty()).map(String::from).collect() }

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/edit");
    let mut all = lines(&read(&dir, "paths.txt")); for e in lines(&read(&dir, "edge-paths.txt")) { if !all.contains(&e) { all.push(e); } }
    let heroes = lines(&read(&dir.join("../plan"), "heroes.txt"));
    let mut out: Vec<String> = vec![];
    for p in &all { out.push(format!("M\t{p}\t{}", montage::is_camera_anim(p) as u8)); }
    for h in &heroes { for m in montage::discover_entries(&all, h) { out.push(format!("E\t{}\t{}\t{}\t{}\t{}", m.hero, m.ability, m.gas as u8, m.path, m.name)); } }
    let values: Vec<(String, String)> = [("Obj|Prop", "1.5"), ("Obj2|Prop2", " 2 "), ("bad", "3"), ("X|", "4"), ("|Y", "5"), ("Z|W", "")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let flags = vec![("EnableCameraLag".to_string(), true), ("EnableFOVInterp".to_string(), false), ("Bogus".to_string(), true)];
    for f in ["overrides-a.txt", "overrides-b.txt", "overrides-c.txt"] {
        for it in parse_mod_overrides(&read(&dir, f)) {
            out.push(format!("I\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", it.path, it.name, it.cls, it.kind, it.sub.unwrap_or("-"), it.more, it.layout, it.changes.len(), mod_hero(&it.path)));
            for c in &it.changes { out.push(format!("C\t{}\t{}\t{}\t{}", c.obj, c.prop, c.game, c.here)); }
            let d = describe(&it);
            out.push(format!("D\t{}\t{}\t{}", d.state, d.options.join(","), if d.flags.is_empty() { "-".to_string() } else { d.flags.iter().map(|(k, v)| format!("{k}={}", v.map_or("null".to_string(), |b| b.to_string()))).collect::<Vec<_>>().join(",") }));
            for tweak in [false, true] {
                let mut item = it.clone(); if tweak { item.tweak = true; item.in_mod = false; }
                let edits = [Edit { action: "game".into(), ..Default::default() }, Edit { action: "removed".into(), ..Default::default() }, Edit { action: "add".into(), ..Default::default() },
                    Edit { action: "flags".into(), flags: flags.clone(), ..Default::default() }, Edit { action: "flags".into(), flags: vec![("Bogus".into(), true)], ..Default::default() },
                    Edit { action: "values".into(), values: values.clone(), ..Default::default() }, Edit { action: "nope".into(), ..Default::default() }];
                for e in &edits { for o in ops_for(&item, e, "STG") { out.push(format!("O\t{}\t{}\t{}\t{}\t{}\t{}", tweak as u8, e.action, o.args.join(" "), o.what, o.revert as u8, o.sets.join(","))); } }
            }
        }
    }
    for s in parse_check("  ok   step one\n    all fine\n  warn  step two  \n    be careful\n      fail   deep\nxx ok no\n  okay nope\n  FAIL   upper\n  ok\n  ok   x\n") { out.push(format!("K\t{}\t{}\t{}", s.status, s.name, s.desc)); }
    out.push(format!("Z {} {} {}", mod_hero("Marvel/Content/Marvel/AbilitySystem/Activity/12/1043/x"), mod_hero("Marvel/Content/Marvel/Characters/GameMode/7/1044/x"), mod_hero("Marvel/Content/Marvel/Characters/ab/1044/x")));

    let golden = read(&dir, "golden.txt"); let want: Vec<&str> = golden.split('\n').filter(|l| !l.is_empty()).collect();
    let mut bad = 0;
    for (i, (a, b)) in out.iter().zip(&want).enumerate() { if a != b { bad += 1; if bad <= 8 { eprintln!("line {i}\n rust: {a}\n  js : {b}"); } } }
    assert_eq!(out.len(), want.len(), "number of lines");
    assert_eq!(bad, 0, "{bad} lines differ");
}
