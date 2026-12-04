//! install.rs must answer exactly like lib/install.js (name rules, staging name, `mods overrides` parsing). tests/install/golden.txt is written by `node gen-golden-install.js` (repo root).
use rms_core::install::*;
use std::fs;
use std::path::Path;

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("install"); let rd = |f: &str| fs::read_to_string(dir.join(f)).unwrap().replace('\r', "");
    let mut out: Vec<String> = vec![];
    for n in rd("names.txt").split('\n').filter(|l| !l.is_empty()) { out.push(format!("name\t{n}\t{}\t{}", has_suffix(n), staging_name(n))); }
    for f in ["ovr-hand.txt", "ovr-empty.txt", "../ni/overrides-b.txt", "../ni/overrides-c.txt"] { out.push(format!("ovr\t{f}\t{}", parse_overrides(&rd(f)).to_v().dump())); }
    let want: Vec<String> = rd("golden.txt").split('\n').filter(|l| !l.is_empty()).map(String::from).collect();
    if let Some(i) = out.iter().zip(&want).position(|(a, b)| a != b) { panic!("line {}:\n  rust: {}\n  js:   {}", i + 1, out[i], want[i]); }
    assert_eq!(out.len(), want.len());
}
