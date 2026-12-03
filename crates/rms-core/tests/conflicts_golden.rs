//! conflicts.rs must answer exactly like lib/conflicts.js. tests/conflicts/golden.txt is written by `node gen-golden-conflicts.js` (repo root).
use rms_core::conflicts::*;
use rms_core::json::{self, V};
use std::fs;
use std::path::Path;

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("conflicts");
    let mut out: Vec<String> = vec![];
    for raw in fs::read_to_string(dir.join("scenario.txt")).unwrap().replace('\r', "").split('\n').filter(|l| !l.is_empty()) {
        let p: Vec<&str> = raw.split('\t').collect();
        match p[0] {
            "base" => out.push(format!("base\t{}\t{}\t{}", base_name(p[1]), name_key(p[1]), prio(p[1]))),
            "order" => { let mut v: Vec<&str> = p[1].split('|').collect(); v.sort_by(|a, b| load_order(a, b)); out.push(format!("order\t{}", v.join("|"))); }
            "nsn" => out.push(format!("nsn\t{}", V::strs(&no_shake_names(p[1])).dump())),
            "swapnames" => out.push(format!("swapnames\t{}", V::strs(&read_swap_names(&dir.join(p[1]))).dump())),
            "doc" => {
                let strs = |t: &str| -> Vec<String> { json::parse(t).unwrap().arr().iter().map(|x| x.str().unwrap().to_string()).collect() };
                let (ns, sw) = (strs(p[1]), strs(p[2]));
                match json::parse(p[3]).and_then(|d| parse_report(&d)) {
                    Ok(r) => { let res = classify(&r, &ns, &sw); out.push(format!("doc\t{}", V::obj_of(vec![("report", r), ("result", res)]).dump())); }
                    Err(e) => out.push(format!("doc\tERR {e}")),
                }
            }
            o => panic!("op {o}"),
        }
    }
    let want: Vec<String> = fs::read_to_string(dir.join("golden.txt")).unwrap().replace('\r', "").split('\n').filter(|l| !l.is_empty()).map(String::from).collect();
    if let Some(i) = out.iter().zip(&want).position(|(a, b)| a != b) { panic!("line {}:\n  rust: {}\n  js:   {}", i + 1, out[i], want[i]); }
    assert_eq!(out.len(), want.len());
}
