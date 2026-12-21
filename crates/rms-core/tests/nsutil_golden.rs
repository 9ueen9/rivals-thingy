//! ns_util against what the JavaScript helpers answer (tests/nsutil/golden.txt, written by gen-golden-nsutil.js)
use rms_core::json::{self, V};
use rms_core::ns_util as u;
use std::collections::HashMap;

fn pairs(v: &V) -> Vec<(String, String)> { let mut o: Vec<(String, String)> = v.arr().iter().map(|p| (p.at(0).unwrap().str().unwrap().to_string(), p.at(1).unwrap().str().unwrap().to_string())).collect(); o.sort(); o }
fn sorted(m: &HashMap<String, String>) -> Vec<(String, String)> { let mut o: Vec<(String, String)> = m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(); o.sort(); o }

#[test]
fn matches_the_javascript_helpers() {
    let text = include_str!("nsutil/golden.txt"); let mut n = 0;
    let heroes: HashMap<String, String> = [("1045", "Namor"), ("1011", "Hulk"), ("1029", "Magik"), ("1014", "Punisher"), ("1025", "Cloak & Dagger")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let c: Vec<&str> = line.split('\t').collect(); let (kind, inp, out) = (c[0], json::parse(c[1]).unwrap(), json::parse(c[2]).unwrap()); n += 1;
        match kind {
            "detect" => { let names: Vec<String> = inp.arr().iter().map(|x| x.str().unwrap().to_string()).collect();
                let got = V::Arr(u::detect_swap_mods(&names, &heroes).iter().map(|e| V::strs(&[e.ch.as_str(), e.sfx.as_str(), e.target.as_str(), e.name.as_str()])).collect()); assert_eq!(got.dump(), out.dump(), "{line}"); }
            "sig" => { let es: Vec<u::SwapSfx> = inp.arr().iter().map(|e| u::SwapSfx { ch: e.get("char").unwrap().str().unwrap().into(), sfx: e.get("sfx").unwrap().str().unwrap().into(), target: e.get("target").unwrap().str().unwrap().into(), ..Default::default() }).collect(); assert_eq!(u::sig_of(&es), out.str().unwrap(), "{line}"); }
            "names" => { assert_eq!(sorted(&u::parse_names(inp.str().unwrap())), pairs(&out), "{line}"); }
            "pick" => { let m: HashMap<String, String> = inp.at(1).unwrap().obj().iter().map(|(k, v)| (k.clone(), v.str().unwrap().to_string())).collect();
                let got: Vec<String> = ["105451", "1054511", "104511", "1054599", "999999"].iter().map(|id| u::pick(&m, id)).collect(); assert_eq!(V::strs(&got).dump(), out.dump()); }
            "skins" => { assert_eq!(sorted(&u::parse_skin_names(inp.str().unwrap())), pairs(&out), "{line}"); }
            "skinlabel" => { let m: HashMap<String, String> = inp.at(2).unwrap().arr().iter().map(|p| (p.at(0).unwrap().str().unwrap().to_string(), p.at(1).unwrap().str().unwrap().to_string())).collect();
                assert_eq!(u::skin_label(&m, inp.at(0).unwrap().str().unwrap(), inp.at(1).unwrap().str().unwrap()), out.str().unwrap(), "{line}"); }
            "keyfile" => { let got = u::key_from_file(inp.str().unwrap()); assert_eq!(got.as_deref(), out.str(), "{line}"); }
            "pretty" => { assert_eq!(rms_core::app_noimpact::pretty(inp.str().unwrap()), out.str().unwrap(), "{line}"); }
            "table" => { assert_eq!(u::table_path(inp.str().unwrap()), out.str().unwrap()); }
            k => panic!("unknown kind {k}"),
        }
    }
    assert!(n >= 25, "{n} cases");
}

#[test]
fn record_and_prune() {
    let d = std::env::temp_dir().join(format!("rms-nsutil-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    let f = d.join("swap-sfx.json"); let e = |c: &str, s: &str| u::SwapSfx { ch: c.into(), sfx: s.into(), target: "001".into(), name: format!("n{c}"), detected: false, both: false };
    u::record_swap_sfx(&f, u::Rec::Set(&e("1045", "501"))); u::record_swap_sfx(&f, u::Rec::Set(&e("1011", "201"))); u::record_swap_sfx(&f, u::Rec::Set(&e("1045", "502")));
    let r = u::read_swap_sfx(&f); assert_eq!(r.len(), 2); assert_eq!(r.iter().find(|x| x.ch == "1045").unwrap().sfx, "502");
    u::record_swap_sfx(&f, u::Rec::Clear("1011")); assert_eq!(u::read_swap_sfx(&f).len(), 1); u::record_swap_sfx(&f, u::Rec::RemoveName("n1045")); assert!(u::read_swap_sfx(&f).is_empty());
    let out = d.join("out"); let p = out.join("Marvel/Content/Marvel/Characters/1045/A"); std::fs::create_dir_all(&p).unwrap(); std::fs::create_dir_all(out.join("Marvel/Content/Other")).unwrap();
    for n in ["X.uasset", "X.uexp", "Y.uasset"] { std::fs::write(p.join(n), "1").unwrap(); } std::fs::write(out.join("Marvel/Content/Other/Z.uasset"), "1").unwrap();
    let keys: std::collections::HashSet<String> = ["marvel/content/marvel/characters/1045/a/x"].iter().map(|s| s.to_string()).collect();
    let (rm, files) = u::prune_overlap(&out, &keys); assert_eq!(rm.len(), 1); assert_eq!(files, 2); assert!(p.join("Y.uasset").exists() && !p.join("X.uasset").exists());
    let (rm, _) = u::prune_overlap(&out, &["marvel/content/other/z".to_string()].into_iter().collect()); assert_eq!(rm.len(), 1); assert!(!out.join("Marvel/Content/Other").exists(), "empty folders go");
    std::fs::write(d.join("m.json"), "{\"keys\":[\"a\",\"b\"]}").unwrap(); assert_eq!(u::read_manifest(&d.join("m.json")), vec!["a", "b"]); assert!(u::read_manifest(&d.join("none.json")).is_empty());
}
