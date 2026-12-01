//! The Rust port must answer exactly like the JavaScript it replaces. tests/golden.txt is written by `node gen-golden.js`
//! (run from the repo root) from app/lib/montage-edit.js over the sample files in tests/fixtures.
use rms_core::{camera, uasset};
use std::fs;
use std::path::Path;

fn fnv(b: &[u8]) -> String { let mut h: u64 = 0xcbf29ce484222325; for &x in b { h ^= x as u64; h = h.wrapping_mul(0x100000001b3); } format!("{:x}", h) }

fn same(a: &str, b: &str) -> bool {   // identical, or the same numbers written differently
    a == b || a.split(' ').zip(b.split(' ')).all(|(x, y)| x == y || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(p), Ok(q)) if p == q)) && a.split(' ').count() == b.split(' ').count()
}

fn lines_for(dir: &Path, f: &str) -> Vec<String> {
    let ua = fs::read(dir.join(f)).unwrap(); let ue = fs::read(dir.join(f.replace(".uasset", ".uexp"))).unwrap();
    let mut out = vec![format!("FILE {f}")];
    let h = uasset::parse(&ua).unwrap(); out.push(format!("PARSE {} {} {} {}", h.names.len(), h.exports.len(), h.imports.len(), h.hdrsize));
    for keep in [false, true] {
        let z = camera::zero_camera_curves(&ua, &ue, keep).unwrap();
        out.push(format!("ZERO {keep} changed={} curves={} skipped={} kept={} offsets={} hash={}", z.changed,
            z.curves.iter().map(|(n, k)| format!("{n}:{k}")).collect::<Vec<_>>().join(","), z.skipped.join(","), z.kept.join(","), z.offsets.len(), fnv(&z.buf)));
        for i in &z.info { out.push(format!("INFO {keep} {} {} {} {} {}", i.name, i.keys, i.peak, i.span, i.shape)); }
    }
    let (rb, names) = camera::rename_camera_curves(&ua).unwrap(); out.push(format!("RENAME {} hash={}", names.join(","), fnv(&rb)));
    let ins = camera::inspect_camera_curves(&ua, &ue).unwrap();
    out.push(format!("INSPECT {} {} names={}", ins.kind, ins.curves.iter().map(|c| format!("{}:{}:{}:{}:{}", c.label, c.keys, c.peak, c.span, c.shape)).collect::<Vec<_>>().join(";"), ins.names.join(";")));
    out
}

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let golden = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden.txt")).unwrap();
    let mut files: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".uasset")).collect(); files.sort();
    let mine: Vec<String> = files.iter().flat_map(|f| lines_for(&dir, f)).collect();
    let want: Vec<&str> = golden.lines().collect();
    assert_eq!(mine.len(), want.len(), "number of lines");
    for (i, (a, b)) in mine.iter().zip(&want).enumerate() { assert!(same(a, b), "line {i}\n rust: {a}\n  js : {b}"); }
}

#[test]
fn refuses_garbage() {
    assert!(uasset::parse(&[0u8; 10]).is_err());
    assert!(uasset::parse(&[0u8; 200]).is_err());
    assert!(camera::rename_camera_curves(&[1, 2, 3]).is_err());
}
