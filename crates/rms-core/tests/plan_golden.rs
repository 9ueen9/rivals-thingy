//! plan.rs must answer exactly like plan.js. tests/plan/golden.txt is written by `node gen-golden-plan.js` (repo root) from the JavaScript,
//! over the real list of the game's camera files (tests/plan/camera.txt) and the montages of the saved scan.
use rms_core::plan::*;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

fn j(o: Option<&str>) -> String { o.map_or("-".into(), |s| s.to_string()) }
fn lines_of(p: &Path) -> Vec<String> { fs::read_to_string(p).unwrap().lines().filter(|l| !l.is_empty()).map(|s| s.trim_end_matches('\r').to_string()).collect() }
fn loc3(l: Option<Loc>, with_gas: bool) -> String { l.map_or("-".into(), |l| if with_gas { format!("{}|{}|{}|{}", l.hero, l.dir_id, l.dir, l.gas as u8) } else { format!("{}|{}|{}", l.hero, l.dir_id, l.dir) }) }

#[test]
fn matches_the_javascript() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plan");
    let lines = lines_of(&dir.join("camera.txt")); let heroes = lines_of(&dir.join("heroes.txt"));
    let montages: Vec<Montage> = fs::read_to_string(dir.join("montages.tsv")).unwrap().lines().filter(|l| !l.is_empty()).map(|l| { let f: Vec<&str> = l.split('\t').collect(); Montage { hero: f[0].into(), ability: f[1].into(), gas: f[2] == "1", path: f[3].into(), name: f[4].into() } }).collect();
    let mut out: Vec<String> = vec![];
    for e in &lines {
        out.push(["P".to_string(), e.clone(), key_of(e), base_name(e), j(asset_kind(e)), j(asset_sub(e)), (is_shared_camera(e) as u8).to_string(), loc3(locate(e), true), loc3(locate_vfx(e), false), loc3(locate_char(e), false), misc_label(&base_name(e))].join("\t"));
    }
    let plan = build_plan(&lines, &lines, &heroes, &montages, &lines);
    out.push(format!("TOTAL {}", plan.total));
    for h in &plan.heroes {
        out.push(format!("H {}", h.hero));
        for a in &h.abilities {
            out.push(["A".to_string(), a.key.clone(), a.hero.clone(), a.dir_id.clone(), (a.gas as u8).to_string(), a.dir.clone(), a.label.clone(), (a.named as u8).to_string(),
                a.slot.map_or("-".into(), |s| format!("{},{}", s.0, s.1)), a.ty.into(), (a.misc as u8).to_string(), (a.montage_only as u8).to_string(), format!("{},{},{}", a.counts[0], a.counts[1], a.counts[2])].join("\t"));
            for s in &a.assets { out.push(["S".to_string(), s.key.clone(), s.path.clone(), s.name.clone(), s.kind.into(), j(s.sub), j(s.dir.as_deref()), j(s.hero.as_deref())].join("\t")); }
        }
    }
    let sw = plan_sweeps(&plan, &Opts::default()); out.push(format!("SWEEPS {}", sw.len()));
    for s in &sw { out.push(["W".to_string(), s.ability.clone(), s.hero.clone(), s.kind.into(), s.filter.clone(), s.cls.into(), s.sets.join(","), s.expect.join(",")].join("\t")); }
    let set = |v: Vec<String>| -> HashSet<String> { v.into_iter().collect() };
    let off = set(plan.heroes[2].abilities.iter().take(2).map(|a| a.key.clone()).collect()); let hero_off = set(vec![plan.heroes[1].hero.clone()]);
    let variants = vec![
        Opts { off: off.clone(), hero_off: hero_off.clone(), ..Default::default() },
        Opts { interp: Some(false), interp_zero: set(vec![plan.heroes[0].abilities[0].key.clone()]), ..Default::default() },
        Opts { interp: Some(false), interp_hero_zero: set(vec![plan.heroes[3].hero.clone()]), hero_off: hero_off.clone(), ..Default::default() },
    ];
    for o in &variants {
        let s2 = plan_sweeps(&plan, o);
        out.push(format!("SWEEPS2 {} {}", s2.len(), s2.iter().map(|s| format!("{}:{}:{}", s.ability, s.kind, s.expect.len())).collect::<Vec<_>>().join(",")));
        out.push(format!("MONT {}", plan_montages(&plan, &o.off, &o.hero_off).iter().map(|x| x.key.clone()).collect::<Vec<_>>().join(",")));
    }
    for (l, k) in [("Amplitude = 3.5 -> 0", "shake"), ("Roll.Amplitude[2] = 2 → 0.0", "shake"), ("AnimScale: 1 => 0", "shake"), ("EnableCameraLag = true -> false", "interp"), ("EnableCameraLag = true -> true", "interp"), ("ShakePitch = 4 -> 0", "shake"), ("nonsense", "shake"), ("Foo = 1 -> 0", "interp")] {
        let c = check_change(l, k); out.push(["C".to_string(), l.into(), k.into(), (c.ok as u8).to_string(), (c.parsed as u8).to_string(), if c.parsed { c.prop.clone() } else { "-".into() }, if c.parsed { c.to.clone() } else { "-".into() }].join("\t"));
    }
    for l in ["  X Path.Amplitude: game 3, here 0", "A SubObj.Roll[1].AnimScale: game 1.5, here 0.00", "Y EnableFOVInterp: game true, here false", "Y Weird: game 1, here 0", "junk"] {
        out.push(["V".to_string(), l.into(), check_value_line(l).map_or("-".into(), |(p, t, ok)| format!("{p}|{t}|{}", ok as u8))].join("\t"));
    }
    for (n, id) in [("105951_Trap_MT", "105951"), ("CameraShake_Hit_Heavy", ""), ("Curve_Foo_BarBaz_01", "1"), ("105951_Start_Loop_MT", "105951")] { out.push(["D".to_string(), n.into(), id.into(), descriptor(n, id)].join("\t")); }

    let golden = fs::read_to_string(dir.join("golden.txt")).unwrap(); let want_lines: Vec<&str> = golden.lines().collect();
    let mut bad = 0;
    for (i, (a, b)) in out.iter().zip(&want_lines).enumerate() { if a != b { bad += 1; if bad <= 8 { eprintln!("line {i}\n rust: {a}\n  js : {b}"); } } }
    assert_eq!(out.len(), want_lines.len(), "number of lines");
    assert_eq!(bad, 0, "{bad} lines differ");
}
