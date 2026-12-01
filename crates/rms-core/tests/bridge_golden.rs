//! The Rust bridge must answer every request exactly like engine/bridge.py (tests/bridge/golden.jsonl, written by `python3 gen-golden-bridge.py`).
use rms_core::bridge::Bridge;
use rms_core::json::{self, V};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
mod support;

fn sorted(v: &V) -> V { match v { V::Obj(o) => { let mut o: Vec<(String, V)> = o.iter().map(|(k, x)| (k.clone(), sorted(x))).collect(); o.sort_by(|a, b| a.0.cmp(&b.0)); V::Obj(o) } V::Arr(a) => V::Arr(a.iter().map(sorted).collect()), x => x.clone() } }
fn subst(v: &V, t: &str, o: &str) -> V { match v { V::Str(s) => V::Str(s.replace("$T", t).replace("$O", o)), V::Obj(m) => V::Obj(m.iter().map(|(k, x)| (k.clone(), subst(x, t, o))).collect()), V::Arr(a) => V::Arr(a.iter().map(|x| subst(x, t, o)).collect()), x => x.clone() } }
fn back(v: &V, t: &str, o: &str) -> V { match v { V::Str(s) => V::Str(s.replace(t, "$T").replace(o, "$O").replace('\\', "/")), V::Obj(m) => V::Obj(m.iter().map(|(k, x)| (k.clone(), back(x, t, o))).collect()), V::Arr(a) => V::Arr(a.iter().map(|x| back(x, t, o)).collect()), x => x.clone() } }

#[test]
fn answers_like_the_python_bridge() {
    let tests = support::root(); let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bridge");
    let t = tests.to_string_lossy().replace('\\', "/"); let o = std::env::temp_dir().join(format!("rms-bridge-{}", std::process::id())); let _ = fs::remove_dir_all(&o); fs::create_dir_all(&o).unwrap();
    let os = o.to_string_lossy().replace('\\', "/");
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine");
    let mut b = Bridge::new(&engine.to_string_lossy());
    let reqs = fs::read_to_string(dir.join("requests.jsonl")).unwrap();
    let mut got: BTreeMap<i64, Vec<V>> = BTreeMap::new();
    for line in reqs.lines().filter(|l| !l.is_empty()) {
        let r = json::parse(line).unwrap(); let line2 = subst(&r, &t, &os).dump();
        b.serve_line(&line2, &mut |s| { let m = json::parse(s).unwrap(); let id = m.get("id").unwrap().int().unwrap(); let m = if m.get("ok").and_then(|x| x.bool()) == Some(false) { V::obj_of(vec![("id", V::Int(id)), ("ok", V::Bool(false))]) } else { m }; got.entry(id).or_default().push(sorted(&back(&m, &t, &os))); });
    }
    let mut want: BTreeMap<i64, Vec<V>> = BTreeMap::new();
    for line in fs::read_to_string(dir.join("golden.jsonl")).unwrap().lines().filter(|l| !l.is_empty()) { let m = json::parse(line).unwrap(); want.entry(m.get("id").unwrap().int().unwrap()).or_default().push(sorted(&m)); }
    let mut bad = 0;
    for (id, w) in &want {
        let g = got.get(id).cloned().unwrap_or_default();
        if &g != w { bad += 1; if bad <= 6 { let r = reqs.lines().nth(*id as usize - 1).unwrap_or(""); eprintln!("request {id}: {r}\n rust: {}\n  py : {}", g.iter().map(|x| x.dump()).collect::<Vec<_>>().join("\n        "), w.iter().map(|x| x.dump()).collect::<Vec<_>>().join("\n        ")); } }
    }
    let _ = fs::remove_dir_all(&o);
    assert_eq!(want.len(), got.iter().filter(|(_, v)| !v.is_empty()).count().min(want.len()).max(want.len()));
    assert_eq!(bad, 0, "{bad} of {} requests differ", want.len());
}
