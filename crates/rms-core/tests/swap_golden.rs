//! swap.rs must do exactly what engine/mrswap.py does: same log lines, same files (byte for byte), same scan and preflight answers.
//! tests/swap/golden.txt is written by `python3 gen-golden-swap.py` over the small vanilla folders in tests/swap/.
use rms_core::swap::*;
use std::fs;
use std::path::{Path, PathBuf};
mod support;

fn fnv(b: &[u8]) -> String { let mut h: u64 = 0xcbf29ce484222325; for &x in b { h = (h ^ x as u64).wrapping_mul(0x100000001b3); } format!("{h:016x}") }
fn tree(root: &Path) -> Vec<String> {
    let mut v = vec![]; fn go(d: &Path, root: &Path, v: &mut Vec<(String, usize, String)>) { if let Ok(rd) = fs::read_dir(d) { for e in rd.flatten() { let p = e.path(); if p.is_dir() { go(&p, root, v) } else { let b = fs::read(&p).unwrap(); v.push((p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), b.len(), fnv(&b))); } } } }
    let mut t = vec![]; go(root, root, &mut t); t.sort(); for (p, n, h) in t { v.push(format!("F\t{p}\t{n}\t{h}")); } v
}
fn dash(s: &str) -> Option<String> { if s == "-" { None } else { Some(s.to_string()) } }
fn j<S: AsRef<str>>(v: &[S], sep: &str) -> String { v.iter().map(|x| x.as_ref().to_string()).collect::<Vec<_>>().join(sep) }

#[test]
fn matches_the_python_engine() {
    let dir = support::root().join("swap");
    let golden = fs::read_to_string(dir.join("golden.txt")).unwrap(); let want: Vec<&str> = golden.split('\n').filter(|l| !l.is_empty()).collect();
    let mut out: Vec<String> = vec![]; let tmp = std::env::temp_dir().join(format!("rms-swap-{}", std::process::id())); let _ = fs::remove_dir_all(&tmp);
    // scenarios, in the order of the golden file
    for l in want.iter().filter(|l| l.starts_with("S\t")) {
        let f: Vec<&str> = l.split('\t').collect(); let (name, v, ch, new, target, sfx, no_sfx, replace, follow, ids, voice) = (f[1], f[2], f[3], f[4], f[5], f[6], f[7], f[8], f[9], f[10], f[11]);
        let o = tmp.join(name).join("mod");
        let a = Args { vanilla: dir.join(v).to_string_lossy().to_string(), out: o.to_string_lossy().to_string(), ch: ch.into(), new_skin: new.into(), target: target.into(), sfx_skin: dash(sfx), voice_skin: dash(voice), no_sfx: no_sfx == "1", replace: replace.into(), follow: follow == "1", ids: dash(ids).map(|i| dir.join(i).to_string_lossy().to_string()), also: vec![] };
        let mut eng = Engine::new(); let mut logs: Vec<String> = vec![];
        let (ok, err) = run_scratch(&mut eng, &a, &mut |m| logs.push(m.to_string()));
        out.push(l.to_string());
        out.push(format!("R\t{}\t{}", ok as u8, if err.starts_with("the ") || err.starts_with("skin ") || err.starts_with("missing") { err.replace('\n', "\\n") } else if !err.is_empty() { "~".into() } else { String::new() }));
        for x in logs.join("\n").split('\n') { if !x.is_empty() { out.push(format!("L\t{x}")); } }
        if o.is_dir() { out.extend(tree(&o)); }
    }
    // scan / analysis / preflight
    let cases = [("v9", "9996", None), ("v1", "9999", None), ("v1", "9999", Some("v1-ids.md")), ("v1", "9999", Some("v1-ids.txt")), ("v2", "9999", None), ("v3", "9999", None), ("v4", "9999", None), ("v5", "1014", Some("v5-ids.md")), ("v5", "1014", None), ("v6", "1014", None), ("v7", "9998", None), ("v8", "9997", None)];
    let pre = [("same", "302", "same", "001", false), ("sfx301", "302", "301", "001", false), ("sfxdef", "302", "default", "001", false), ("t302", "303", "same", "302", false), ("t302same", "302", "same", "302", false), ("follow", "302", "same", "001", true), ("missing", "999", "same", "001", false), ("nosfx", "301", "303", "001", false), ("sfx=target", "301", "302", "302", false), ("tmissing", "301", "same", "777", false), ("nonew", "", "same", "001", false), ("300", "300", "same", "001", false), ("501", "501", "300", "001", false), ("501t", "501", "same", "300", false)];
    for (v, ch, ids) in cases {
        let mut eng = Engine::new(); let van = dir.join(v).to_string_lossy().to_string(); let ip = ids.map(|i| dir.join(i).to_string_lossy().to_string());
        let info = eng.analyze_folder(&van, ip.as_deref()).unwrap();
        let mut sn: Vec<(&String, &String)> = info.skin_names.iter().collect(); sn.sort();
        out.push(format!("I\t{v}\t{ch}\t{}\t{}\t{}\t{}\t{}", ids.unwrap_or("-"), info.bp_files, info.tables, j(&info.hero_names.iter().map(|h| format!("{}={}", h.0, h.1)).collect::<Vec<_>>(), ";"), j(&sn.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(), ";")));
        for (c, h) in &info.heroes {
            let partial: Vec<String> = h.partial.iter().map(|(s, m)| format!("{s}:{}", j(m, "/"))).collect();
            let stems: Vec<String> = h.stems.iter().map(|(s, st)| format!("{s}:{}", j(&st.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(), "/"))).collect();
            out.push(format!("H\t{c}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", h.name, j(&h.full, ","), j(&partial, ";"), j(&h.tables, ","), h.default_ok as u8, j(&h.listed, ","), j(&h.missing, ","), j(&h.unlisted, ","), j(&stems, ";")));
        }
        let si = eng.sound_info(&van, ch); let gi = eng.gas_info(&van, ch); let h = info.heroes.iter().find(|x| x.0 == ch).map(|x| &x.1);
        let ss = eng.sound_skins(&van, ch, &h.map(|h| h.tables.clone()).unwrap_or_default());
        out.push(format!("Z\t{v}\t{}\t{}\t{}\t{}\t{}", si.assets, j(&si.tags.iter().map(|(k, n)| format!("{k}={n}")).collect::<Vec<_>>(), ","), j(&ss, ","), j(&gi.skins.keys().cloned().collect::<Vec<_>>(), ","), if gi.default.is_some() { "1" } else { "0" }));
        for (sk, g) in &gi.skins { out.push(format!("G\t{v}\t{sk}\t{}", j(&g.rows.iter().map(|(r, (e, p))| format!("{r}={e}|{p}")).collect::<Vec<_>>(), ";"))); }
        if h.is_some() { for (pn, new, sfx, tgt, fol) in pre { for (lv, t) in preflight(&mut eng, &info, ch, new, sfx, tgt, fol) { out.push(format!("P\t{v}\t{ch}\t{pn}\t{lv}\t{t}")); } } }
    }
    for f in ["v1-ids.md", "v1-ids.txt"] { for c in ["9999", "1015", "0000"] { out.push(format!("D\t{f}\t{c}\t{}", j(&read_ids(&dir.join(f).to_string_lossy(), c).unwrap(), ","))); } }
    let _ = fs::remove_dir_all(&tmp);
    let mut bad = 0;
    for (i, (a, b)) in out.iter().zip(&want).enumerate() { if a != b { bad += 1; if bad <= 12 { eprintln!("line {i}\n rust: {a}\n  py : {b}"); } } }
    assert_eq!(out.len(), want.len(), "number of lines");
    assert_eq!(bad, 0, "{bad} lines differ");
    let _ = PathBuf::new();
}
