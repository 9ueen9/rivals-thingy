//! The weapon-cue copy (cuecopy.rs) must equal the JS version (app/lib/cuecopy.js): same files, same bytes, same log lines.
//! tests/cues/<scenario>/golden.txt is written by `node test/gen-cue-golden.js` from the synthetic packages in tests/cues/<scenario>/vanilla.
use rms_core::cuecopy::swap_weapon_cues;
use rms_core::weaponsweep;
use std::fs;
use std::path::Path;

fn fnv(b: &[u8]) -> String { let mut h: u64 = 0xcbf29ce484222325; for &x in b { h = (h ^ x as u64).wrapping_mul(0x100000001b3); } format!("{h:016x}") }
fn tree(root: &Path) -> Vec<String> {
    fn go(d: &Path, root: &Path, v: &mut Vec<String>) {
        let mut es: Vec<_> = fs::read_dir(d).unwrap().flatten().collect(); es.sort_by_key(|e| e.file_name());
        for e in es { let p = e.path(); if p.is_dir() { go(&p, root, v) } else { let b = fs::read(&p).unwrap(); v.push(format!("F\t{}\t{}\t{}", p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), b.len(), fnv(&b))); } }
    }
    let mut v = vec![]; go(root, root, &mut v); v
}

#[test]
fn matches_the_js_version() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("cues"); let mut scenarios = 0;
    let mut names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); names.sort();
    for name in names {
        let sc = dir.join(&name); if !sc.is_dir() { continue; }
        let golden = fs::read_to_string(sc.join("golden.txt")).unwrap(); let mut lines = golden.lines();
        let head: Vec<&str> = lines.next().unwrap().split('\t').collect(); assert_eq!(head[0], "C");
        let out = std::env::temp_dir().join(format!("rms-cue-{}-{name}", std::process::id())); let _ = fs::remove_dir_all(&out);
        let mut logs: Vec<String> = vec![];
        let n = swap_weapon_cues(&sc.join("vanilla"), &out, head[1], head[2], head[3], &mut |l, lv| logs.push(format!("L\t{lv}\t{l}")));
        let mut got = vec![format!("C\t{}\t{}\t{}\t{}", head[1], head[2], head[3], n)]; got.extend(logs); got.extend(tree(&out));
        let want: Vec<String> = golden.lines().map(String::from).collect();
        assert_eq!(got, want, "scenario {name}");
        let _ = fs::remove_dir_all(&out); scenarios += 1; let _ = &mut lines;
        // the sweep report (lib/weaponsweep.js) over the same files
        let list = |f: &str| -> Vec<String> { fs::read_to_string(sc.join(f)).unwrap().lines().filter(|l| !l.is_empty()).map(String::from).collect() };
        let report = weaponsweep::build(&list("cues.txt"), &list("weapons.txt"), Some(&sc.join("vanilla")), "T.1");
        assert_eq!(report, fs::read_to_string(sc.join("sweep.txt")).unwrap(), "sweep report of scenario {name}");
    }
    assert!(scenarios >= 4);
}
