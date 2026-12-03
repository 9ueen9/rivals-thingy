//! A stand-in for rivals-cli.exe used only by the tests (the Node original and the Rust port run against the same fake, so their results can be compared).
//!   fake-cli [--game-root X] [--usmap Y] mods extract <container.utoc> --out <dir> --filter <text>... [--json]
//!       the "container" is a text file listing its packages, one per line ("path [!sound] [!err]"); a package whose path holds a filter is written out as .uasset/.uexp (+.ubulk)
//!   fake-cli echo <text>...          prints the arguments as JSON            fake-cli exit <n> <text>   prints <text> on stdout and stderr, exits n
//!   fake-cli docs                    prints a report, then an error object (two JSON documents), exits 1
//!   fake-cli usmap                   fails with "failed to parse usmap" unless the usmap given ends with .fixed.usmap
//!   fake-cli mods conflicts --assets [--json]   prints the file named by $FAKE_CONFLICTS_FILE; waits $FAKE_CONFLICTS_SLEEP ms first; fails when $FAKE_CONFLICTS_FAIL is set
//!   fake-cli sleep <ms>              waits, then prints "slept"
use std::fs;
use std::path::Path;

fn esc(s: &str) -> String { let mut o = String::new(); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), c => o.push(c) } } o }
fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect(); let mut usmap = String::new();
    while a.len() >= 2 && (a[0] == "--game-root" || a[0] == "--usmap") { if a[0] == "--usmap" { usmap = a[1].clone(); } a.drain(0..2); }
    let json = a.last().map_or(false, |x| x == "--json"); if json { a.pop(); }
    match a.first().map(|s| s.as_str()) {
        Some("echo") => { let v: Vec<String> = a[1..].iter().map(|x| format!("\"{}\"", esc(x))).collect(); println!("{{\n  \"args\": [{}]\n}}", v.join(", ")); }
        Some("exit") => { let n: i32 = a[1].parse().unwrap_or(1); let t = a[2..].join(" "); println!("{t}"); eprintln!("{t}"); std::process::exit(n); }
        Some("docs") => { println!("{{\n  \"report\": [\"a {{ b }}\", \"x\\\"y\"]\n}}\n[1, 2]\n{{\n  \"ok\": false, \"error\": \"the error object\"\n}}"); std::process::exit(1); }
        Some("usmap") => { if usmap.ends_with(".fixed.usmap") { println!("{{\"used\": \"{}\"}}", esc(&usmap)); } else { eprintln!("failed to parse usmap: unknown trailing block"); std::process::exit(1); } }
        Some("sleep") => { std::thread::sleep(std::time::Duration::from_millis(a[1].parse().unwrap_or(0))); println!("slept"); }
        Some("mods") if a.get(1).map(|s| s.as_str()) == Some("extract") => extract(&a[2..]),
        Some("mods") if a.get(1).map(|s| s.as_str()) == Some("conflicts") => conflicts(),
        _ => { eprintln!("fake-cli: unknown command {a:?}"); std::process::exit(2); }
    }
}
fn extract(a: &[String]) {
    let utoc = &a[0]; let (mut out, mut filters) = (String::new(), vec![]); let mut i = 1;
    while i < a.len() { match a[i].as_str() { "--out" => { out = a[i + 1].clone(); i += 2 } "--filter" => { filters.push(a[i + 1].clone()); i += 2 } _ => i += 1 } }
    let text = fs::read_to_string(utoc).unwrap_or_default();
    if text.starts_with("FAIL") { eprintln!("cannot read container {}", Path::new(utoc).file_name().unwrap().to_string_lossy()); std::process::exit(1); }
    let stem = Path::new(utoc).file_stem().unwrap().to_string_lossy().to_string();
    let (mut ex, mut errs) = (vec![], vec![]);
    for line in text.lines() {
        let line = line.trim(); if line.is_empty() { continue; }
        let mut parts = line.split(' '); let path = parts.next().unwrap(); let flags: Vec<&str> = parts.collect();
        if !filters.iter().any(|f| path.contains(f.as_str())) { continue; }
        if flags.contains(&"!err") { errs.push(format!("{path}: could not convert")); continue; }
        let stemp = path.strip_suffix(".uasset").unwrap_or(path); let base = Path::new(&out).join(stemp); fs::create_dir_all(base.parent().unwrap()).unwrap();
        let mut ua = format!("FAKE:{path}:{stem}").into_bytes(); if flags.contains(&"!sound") { ua.extend_from_slice(b" AN_AkEvent "); }
        fs::write(format!("{}.uasset", base.display()), ua).unwrap(); fs::write(format!("{}.uexp", base.display()), format!("EXP:{path}:{stem}")).unwrap();
        ex.push(format!("{stemp}.uasset")); ex.push(format!("{stemp}.uexp"));
        if flags.contains(&"!bulk") { fs::write(format!("{}.ubulk", base.display()), vec![7u8; 2048]).unwrap(); ex.push(format!("{stemp}.ubulk")); }
    }
    if ex.is_empty() && errs.is_empty() { println!("No matching packages in {stem}"); std::process::exit(1); }
    let q = |v: &[String]| v.iter().map(|x| format!("\"{}\"", esc(x))).collect::<Vec<_>>().join(", ");
    println!("{{\n  \"extracted\": [{}],\n  \"errors\": [{}]\n}}", q(&ex), q(&errs));
}

fn conflicts() {
    if let Some(ms) = std::env::var("FAKE_CONFLICTS_SLEEP").ok().and_then(|v| v.parse::<u64>().ok()) { std::thread::sleep(std::time::Duration::from_millis(ms)); }
    if let Ok(m) = std::env::var("FAKE_CONFLICTS_FAIL") { if !m.is_empty() { eprintln!("{m}"); std::process::exit(1); } }
    match std::env::var("FAKE_CONFLICTS_FILE").ok().and_then(|f| fs::read_to_string(f).ok()) { Some(t) => print!("{t}"), None => { eprintln!("no report"); std::process::exit(1); } }
}
