//! rx.rs must answer like Python's `re` (tests/rx/golden.txt is written by `python3 gen-golden-rx.py`).
use rms_core::rx::Regex;
use std::fs;
use std::path::Path;

fn dec(s: &str) -> String { let mut o = String::new(); let mut it = s.chars(); while let Some(c) = it.next() { if c == '\\' { match it.next() { Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some(x) => o.push(x), None => {} } } else { o.push(c) } } o }
fn enc(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t") }
fn g(m: Option<rms_core::rx::Match>) -> String {
    match m { None => "-".into(), Some(m) => { let n = m.caps.len(); let mut v = vec![]; for i in 0..n { v.push(m.group(i).unwrap_or("~".into())); } format!("{}:{}|{}", m.start(), m.end(), v.join("|")) } }
}
#[test]
fn matches_python_re() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/rx");
    let cases = fs::read_to_string(dir.join("cases.txt")).unwrap(); let gold = fs::read_to_string(dir.join("golden.txt")).unwrap();
    let (cl, gl): (Vec<&str>, Vec<&str>) = (cases.lines().collect(), gold.lines().collect());
    assert_eq!(cl.len(), gl.len());
    let mut bad = 0; let mut cache: std::collections::HashMap<(String, bool), Regex> = Default::default();
    for (i, (c, want)) in cl.iter().zip(&gl).enumerate() {
        let f: Vec<&str> = c.splitn(3, '\t').collect(); let (pat, ic, text) = (f[0], f[1] == "1", dec(f[2]));
        let rx = cache.entry((pat.to_string(), ic)).or_insert_with(|| if ic { Regex::new_i(pat) } else { Regex::new(pat) });
        let it = rx.find_iter(&text).iter().map(|m| format!("{}:{}", m.start(), m.end())).collect::<Vec<_>>().join(";");
        let sb = rx.sub(&text, |m| format!("<{}>", m.all()));
        let got = format!("{}\t{}\t{}\t{}\t{}", enc(&g(rx.search(&text))), enc(&g(rx.match_(&text))), enc(&g(rx.fullmatch(&text))), it, enc(&sb));
        if &got != want { bad += 1; if bad <= 10 { eprintln!("case {i}: /{pat}/ i={ic} on {:?}\n rust: {got}\n py  : {want}", text); } }
    }
    assert_eq!(bad, 0, "{bad} of {} cases differ", cl.len());
}
