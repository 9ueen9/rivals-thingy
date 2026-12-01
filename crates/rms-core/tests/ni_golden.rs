//! ni.rs must answer exactly like the JavaScript. tests/ni/golden.txt is written by `node gen-golden-ni.js` (repo root)
//! over the real Niagara system lists of several heroes and real `mods overrides --values` output.
use rms_core::ni::*;
use std::fs;
use std::path::Path;

fn read(dir: &Path, f: &str) -> String { fs::read_to_string(dir.join(f)).unwrap().replace('\r', "") }
fn lines(t: &str) -> Vec<String> { t.split('\n').filter(|l| !l.is_empty()).map(String::from).collect() }
fn j(o: Option<&str>) -> String { o.map_or("-".into(), |s| s.to_string()) }

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ni");
    let all = lines(&read(&dir, "paths.txt")); let preset: Vec<String> = lines(&read(&dir, "preset.txt")).iter().map(|p| key_of(p)).collect();
    let mut out: Vec<String> = vec![];
    let index = build_index(&all);
    for (k, p) in &index { out.push(format!("X\t{k}\t{p}\t{}\t{}\t{}", j(hero_of(p).as_deref()), area_of(p), base_name(p))); }
    let keys: Vec<String> = index.iter().map(|(k, _)| k.clone()).collect();
    let pick = |m: usize| -> Vec<String> { keys.iter().enumerate().filter(|(i, _)| i % m == 0).map(|(_, k)| k.clone()).collect() };
    let mut hit_sel = pick(7); hit_sel.push("marvel/content/marvel/characters/1099/gone_ns_x".into()); hit_sel.push("marvel/content/marvel/vfx/mvp/ns_gone_mvp".into());
    let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
    let sets: Vec<(&str, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Option<Vec<String>>)> = vec![
        ("hit", s(&["Hit", "Impact"]), hit_sel, preset.clone(), pick(3), None),
        ("empty", vec![], vec![], vec![], vec![], None),
        ("gat", s(&["Gatling", " skill ", "a.b(c"]), keys[..30].to_vec(), preset[..50].to_vec(), vec![], Some(s(&["Lobby", "Game Mode", "Hit", ""]))),
        ("none-na", s(&["Hit"]), vec![], preset.clone(), keys[..5].to_vec(), Some(vec![])),
    ];
    for (name, kw, sel, pre, base, na) in &sets {
        let c = build_candidates(&index, kw, sel, pre, base, na.as_deref());
        out.push(format!("CANDS {name} {}", c.len()));
        for x in &c { out.push(format!("N\t{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", x.key, x.path, x.name, j(x.hero.as_deref()), x.area, x.cb as u8, x.group, x.cat, x.preset as u8, x.is_new as u8, x.missing as u8)); }
    }
    for w in ["LobbyShow_01", "Hit_MVPEmotes", "marvel/Content/VFX/GameMode/NS_x", "Activity", "x/y/z.uasset"] { out.push(format!("W\t{w}\t{}", non_ability_cat(w, &DEFAULT_NON_ABILITY.iter().map(|x| x.to_string()).collect::<Vec<_>>()))); }
    let paths: Vec<String> = index.iter().map(|(_, p)| p.clone()).collect();
    let hit_paths: Vec<String> = build_candidates(&index, &s(&["Hit"]), &[], &[], &[], None).iter().map(|c| c.path.clone()).collect();
    let dup: Vec<String> = paths[..40].iter().chain(paths[..5].iter()).cloned().collect();
    let groups = vec![("hit", hit_paths), ("every2", paths.iter().enumerate().filter(|(i, _)| i % 2 == 0).map(|(_, p)| p.clone()).collect()),
        ("hero1", paths.iter().filter(|p| hero_of(p).as_deref() == Some("1022")).cloned().collect()), ("all", paths.clone()), ("dup", dup), ("empty", vec![])];
    for (name, sel) in &groups { let g = plan_groups(sel, &paths); out.push(format!("GROUPS {name} {}", g.len())); for x in &g { out.push(format!("G\t{}\t{}\t{}", x.kind, x.filter, x.expect.join(","))); } }
    for f in ["overrides-b.txt", "overrides-c.txt"] {
        let t = read(&dir, f);
        for r in parse_rows(&t) { out.push(format!("R\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", r.path, r.name, if r.hero.is_empty() { "-".to_string() } else { r.hero.clone() }, r.ability, r.area, r.cb as u8, r.on as u8, r.masks.join(";"), r.partial as u8)); }
        let o = parse_overrides(&t); out.push(format!("O\t{f}\t{}\t{}\t{}\t{}\t{}", o.packages, o.matching, o.changes, o.other.len(), o.other.iter().map(|(p, v)| format!("{p}={v}")).collect::<Vec<_>>().join(";")));
    }
    for p in ["Marvel/x/NS_104301_Hit.uasset", "Marvel/x/104302/NS_Foo.uasset", "Marvel/x/1043021/NS_Foo.uasset", "Marvel/ns_104303_x/NS_Foo.uasset", "NS_abc"] { out.push(format!("A\t{p}\t{}", ability_of(p))); }
    for n in ["Punisher_501_9999999_P", "Punisher_501_P", "x_1_2_P", "x_P", "a_12_p", "_5_P", "Name_9999999_P_P"] { out.push(format!("B\t{n}\t{}", staging_name(n))); }
    let ov = "  Marvel/Content/a/b.uasset  (NiagaraSystem)\n    matches the game's CURRENT layout\n    changes 3 values:\n  Marvel/Content/a/c.umap  (World)\n    differs: x\n   changes 12 value(s)\n  Marvel/Content/a/d.uassetx  (Foo)\n    ok\n  Marvel/Content/a/e.UASSET  (Foo9)\n  ( odd\n  x(\n  y (a)\n";
    let o = parse_overrides(ov); out.push(format!("O2\t{}\t{}\t{}\t{}", o.packages, o.matching, o.changes, o.other.iter().map(|(p, v)| format!("{p}={v}")).collect::<Vec<_>>().join(";")));

    let golden = read(&dir, "golden.txt"); let want: Vec<&str> = golden.split('\n').filter(|l| !l.is_empty()).collect();
    let mut bad = 0;
    for (i, (a, b)) in out.iter().zip(&want).enumerate() { if a != b { bad += 1; if bad <= 8 { eprintln!("line {i}\n rust: {a}\n  js : {b}"); } } }
    assert_eq!(out.len(), want.len(), "number of lines");
    assert_eq!(bad, 0, "{bad} lines differ");
}
