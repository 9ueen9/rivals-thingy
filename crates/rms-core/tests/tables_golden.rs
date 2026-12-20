//! The game-table edits (tables.rs) must equal the Python engine's: same log, same bytes. tests/tables/golden.txt is written by `python3 gen-golden-tables.py`.
use rms_core::swap::{Engine, Record};
use rms_core::tables::*;
use std::fs;
use std::path::Path;
mod support;

fn fnv(b: &[u8]) -> String { let mut h: u64 = 0xcbf29ce484222325; for &x in b { h = (h ^ x as u64).wrapping_mul(0x100000001b3); } format!("{h:016x}") }
fn tree(root: &Path) -> Vec<String> {
    fn go(d: &Path, root: &Path, v: &mut Vec<(String, usize, String)>) { if let Ok(rd) = fs::read_dir(d) { for e in rd.flatten() { let p = e.path(); if p.is_dir() { go(&p, root, v) } else { let b = fs::read(&p).unwrap(); v.push((p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), b.len(), fnv(&b))); } } } }
    let mut t = vec![]; go(root, root, &mut t); t.sort(); t.into_iter().map(|(p, n, h)| format!("F\t{p}\t{n}\t{h}")).collect()
}
fn list(x: &str) -> Option<Vec<String>> { if x == "-" { None } else if x == "~" { Some(vec![]) } else { Some(x.split('+').map(String::from).collect()) } }
fn rec(s: &str) -> Record {
    let f: Vec<&str> = s.split(',').collect();
    Record { ch: f[0].into(), skin: f[1].into(), target: f[2].into(), sources: if f[3] == "-" { None } else { list(f[3]) }, voice: if f[4] == "-" { None } else { Some(f[4].into()) }, look: f[5] == "1", look_state: !f.get(7).map_or(false, |x| x.contains("nostate")), look_res: !f.get(7).map_or(false, |x| x.contains("nores")), look_files: f.get(7).map_or(false, |x| x.contains("files")), have: if f[6] == "-" { None } else { list(f[6]) } }
}

#[test]
fn matches_the_python_engine() {
    let dir = support::root().join("tables");
    let golden = fs::read_to_string(dir.join("golden.txt")).unwrap(); let want: Vec<&str> = golden.split('\n').filter(|l| !l.is_empty()).collect();
    let tmp = std::env::temp_dir().join(format!("rms-tables-{}", std::process::id())); let _ = fs::remove_dir_all(&tmp);
    let mut out: Vec<String> = vec![]; let mut n = 0;
    let mut eng = Engine::new(); eng.load_family(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine/skin_parents.json").to_string_lossy());
    for l in want.iter().filter(|l| l.starts_with("T\t")) {
        let f: Vec<&str> = l.split('\t').collect(); let (b, d, rs) = (f[1], dir.join(f[2]).to_string_lossy().to_string(), f[3]);
        let recs: Vec<Record> = rs.split(';').map(rec).collect(); n += 1; let o = tmp.join(format!("o{n}")); let os = o.to_string_lossy().to_string();
        let mut logs: Vec<String> = vec![];
        let r = { let lg = &mut |m: &str| logs.push(m.to_string());
            match b { "mvp" => build_mvp_table(&os, &d, &recs, lg), "skin" => build_skin_table(&os, &d, &recs, lg), "voice" => build_voice_table(&os, &d, &recs, lg), "files" => build_anim_files(&os, &d, &dir.join("vfiles").to_string_lossy(), &recs, lg), "hero" => build_hero_table(&os, &d, &recs, lg), "item" => build_item_table(&os, &d, &recs, lg), _ => panic!() } };
        out.push(l.to_string()); out.push(match &r { Ok(k) => format!("R\t{k}\t"), Err(e) => { eprintln!("error in {l}: {e}"); "R\t-1\t?".into() } });
        for x in logs.join("\n").split('\n') { if !x.is_empty() { out.push(format!("L\t{x}")); } }
        if o.is_dir() { out.extend(tree(&o)); }
    }
    for l in want.iter().filter(|l| l.starts_with("C\t")) {
        let f: Vec<&str> = l.split('\t').collect();
        out.push(format!("C\t{}\t{}\t{}\t{}", f[1], f[2], f[3], eng.mvp_chain(&dir.join(f[1]).to_string_lossy(), f[2], f[3]).unwrap().join(",")));
    }
    let _ = fs::remove_dir_all(&tmp);
    let mut bad = 0;
    for (i, (a, b)) in out.iter().zip(&want).enumerate() { if a != b { bad += 1; if bad <= 12 { eprintln!("line {i}\n rust: {a}\n  py : {b}"); } } }
    assert_eq!(out.len(), want.len(), "number of lines");
    assert_eq!(bad, 0, "{bad} lines differ");
}

#[test]
fn the_costume_a_skin_speaks_with_is_read_from_the_skin_table() {
    let dir = support::root().join("tables"); let vc = |d: &str, ch: &str, sk: &str| voice_costume(&dir.join(d).to_string_lossy(), ch, sk);
    assert_eq!(vc("voice", "1016", "504").as_deref(), Some("502"), "Seaside Siren speaks with Lady Loki's voice");
    assert_eq!(vc("voice3", "1016", "004").as_deref(), Some("502"), "a recolor of Lady Loki too");
    assert_eq!(vc("voice", "1016", "502"), None, "a skin with a voice of its own");
    assert_eq!(vc("voice2", "1020", "302"), None); assert_eq!(vc("nowhere", "1016", "504"), None, "no saved table: nothing is assumed");
}
