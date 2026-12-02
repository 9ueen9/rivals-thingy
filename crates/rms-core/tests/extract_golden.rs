//! Runs the same script as gen-golden-extract.js (the original lib/extract.js + lib/cli.js, against the fake rivals-cli) with the Rust port and compares line by line.
use rms_core::cli::{self, Cli};
use rms_core::extract::{self as x, Ctx, Event, GameCache};
use rms_core::json::{self, V};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-cli");
fn t() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("extract") }
fn fnv(b: &[u8]) -> String { let mut h: u64 = 0xcbf29ce484222325; for &x in b { h ^= x as u64; h = h.wrapping_mul(0x100000001b3); } format!("{h:016x}") }
fn slash(p: &Path) -> String { p.to_string_lossy().replace('\\', "/") }
fn tree(root: &Path, out: &mut Vec<String>) {
    fn w(root: &Path, d: &Path, out: &mut Vec<String>) {
        let mut es: Vec<_> = fs::read_dir(d).unwrap().flatten().collect(); es.sort_by_key(|e| e.file_name().to_string_lossy().to_string());
        for e in es { let f = e.path(); let rel = slash(f.strip_prefix(root).unwrap());
            if f.is_dir() { out.push(format!("D {rel}")); w(root, &f, out); } else {
                let mut b = fs::read(&f).unwrap(); let mut extra = String::new(); let n = b.len();
                if e.file_name().to_string_lossy() == ".mrswapper-stamp.json" { let s = String::from_utf8_lossy(&b).to_string(); let i = s.find("\"at\":\"").unwrap() + 6; let j = i + s[i..].find('"').unwrap(); extra = format!("{}X{}", &s[..i], &s[j..]); b = extra.clone().into_bytes(); extra = format!(" {extra}"); }
                out.push(format!("F {rel} {n} {}{extra}", fnv(&b))); } }
    }
    w(root, root, out);
}
fn copy_dir(a: &Path, b: &Path) { fs::create_dir_all(b).unwrap(); for e in fs::read_dir(a).unwrap().flatten() { let (s, d) = (e.path(), b.join(e.file_name())); if s.is_dir() { copy_dir(&s, &d) } else { fs::copy(&s, &d).unwrap(); } } }
fn norm(s: &str, tmp: &str) -> String {
    let s = s.replace(tmp, "$TMP"); let mut o = String::new(); let b: Vec<char> = s.chars().collect(); let mut i = 0;
    while i < b.len() { // " in <digits>.<digit>s" -> " in Xs"
        if b[i..].starts_with(&[' ', 'i', 'n', ' ']) { let mut j = i + 4; let k = j; while j < b.len() && b[j].is_ascii_digit() { j += 1 } if j > k && j + 2 < b.len() + 0 && b.get(j) == Some(&'.') && b.get(j + 1).map_or(false, |c| c.is_ascii_digit()) && b.get(j + 2) == Some(&'s') { o.push_str(" in Xs"); i = j + 3; continue; } }
        o.push(b[i]); i += 1;
    }
    o.replace('\\', "/")
}
fn drop_key(st: &mut V, k: &str) { if let V::Obj(m) = st { m.retain(|(a, _)| a != k) } }

#[test]
fn scenario_matches_the_js_extractor() {
    let tmp_dir = std::env::temp_dir().join(format!("rms-x-{}", std::process::id())); let _ = fs::remove_dir_all(&tmp_dir); fs::create_dir_all(&tmp_dir).unwrap();
    let tmp = tmp_dir.to_string_lossy().to_string(); cli::set_limits(Some(4), None);
    let mut lines: Vec<String> = vec![]; let (mut game, mut cache_root) = (String::new(), PathBuf::new()); let mut n = 0;
    let script = fs::read_to_string(t().join("scenario.txt")).unwrap();
    for raw in script.lines().filter(|l| !l.is_empty()) {
        let p: Vec<&str> = raw.split(' ').collect(); let (op, a, b) = (p[0], p.get(1).copied().unwrap_or(""), p.get(2).copied().unwrap_or(""));
        let cache_dir = || cache_root.join("game-extract").to_string_lossy().to_string();
        match op {
            "game" => { n += 1; let g = tmp_dir.join(format!("g{n}")); copy_dir(&t().join(a), &g); game = g.to_string_lossy().to_string(); lines.push(format!("## {raw}")); }
            "cache" => { n += 1; cache_root = tmp_dir.join(format!("c{n}")); fs::create_dir_all(&cache_root).unwrap(); lines.push(format!("## {raw}")); }
            "list" => for all in [false, true] { let c = x::list_containers(&game, all); lines.push(format!("## list all={all}: {} sig={}", c.iter().map(|c| format!("{}:{}", c.name, c.size)).collect::<Vec<_>>().join(","), x::signature(&c))); },
            "addcontainer" => { fs::write(Path::new(&game).join("MarvelGame/Marvel/Content/Paks").join(a), "Marvel/Content/Marvel/Characters/1011/1011001/Blueprints/1011999_ChildBP.uasset\n").unwrap(); lines.push(format!("## {raw}")); }
            "unprune" => {
                let c = GameCache::new(&cache_dir()); if let Some(mut st) = c.read_stamp() { drop_key(&mut st, "pruned"); c.write_stamp(&st); } lines.push(format!("## {raw}"));
                let d = cache_root.join("game-extract/Marvel/Content/Marvel/Characters/1011/1011001/Animations"); fs::create_dir_all(&d).unwrap();
                fs::write(d.join("Old.uasset"), "no sounds here").unwrap(); fs::write(d.join("Old.uexp"), "x").unwrap(); fs::write(d.join("Old.ubulk"), vec![0u8; 600000]).unwrap();
            }
            "fresh" => { let c = GameCache::new(&cache_dir()); lines.push(format!("## fresh={}", x::is_fresh(&game, &c))); }
            "base" | "hero" => {
                let (jobs, force) = if op == "base" { (a.parse::<usize>().unwrap(), b == "force") } else { (b.parse::<usize>().unwrap(), false) };
                let ev: Mutex<Vec<String>> = Mutex::new(vec![]);
                let emit = |e: Event| { if let Event::Log { line, level } = e { ev.lock().unwrap().push(format!("L {level}|{}", norm(&line, &tmp))); } };
                let cli = Cli::new(FAKE, &game, ""); let cache = GameCache::new(&cache_dir()); let no = || false;
                let ctx = Ctx { cli: &cli, game_root: game.clone(), cache: &cache, emit: &emit, cancelled: &no, force, jobs };
                lines.push(format!("## {raw}"));
                let res = if op == "base" { x::ensure_base(&ctx).map(|r| format!("{{\"fresh\":{},\"n\":{}}}", r.fresh, r.containers.len())) } else { x::ensure_hero(&ctx, a).map(|f| format!("{{\"fresh\":{f}}}")) };
                lines.push(format!("= {}", match res { Ok(s) => s, Err(e) => format!("err {}", norm(&e, &tmp)) })); lines.extend(ev.into_inner().unwrap());
                tree(&cache_root, &mut lines);
            }
            _ => panic!("op {op}"),
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);
    let want: Vec<String> = fs::read_to_string(t().join("golden.txt")).unwrap().lines().map(String::from).collect();
    let bad = lines.iter().zip(&want).position(|(a, b)| a != b);
    if let Some(i) = bad { panic!("line {}:\n  rust: {}\n  js:   {}", i + 1, lines[i], want[i]); }
    assert_eq!(lines.len(), want.len());
}

#[test]
fn pure_functions_match() {
    let mut o: Vec<String> = vec![];
    for l in fs::read_to_string(t().join("pure.txt")).unwrap().lines().filter(|l| !l.is_empty()) {
        let p: Vec<&str> = l.split(' ').collect();
        match p[0] { "natural" => o.push(format!("{l} => {}", x::natural_compare(p[1], p[2]).signum())), "skip" => o.push(format!("{l} => {}", x::skip_container(p[1]))), "key" => o.push(format!("{l} => {}", x::key_of(p[1]))), _ => {} }
    }
    let mut list: Vec<V> = ["Marvel/Content/Marvel/Characters/1011/1011001/Blueprints/1011001_ChildBP.uasset", "Marvel\\Content\\Characters\\1011\\1011001\\1011001_ChildBP.UASSET", "a/1011001_ChildBP.uexp", "a/1011001_childactor_bp.uasset", "a/101100_ChildBP.uasset", "a/10110011_ChildBP.uasset", "a/1012001_ChildBP.uasset", "a/1011001_ChildBP.uasset"].iter().map(|s| V::s(s)).collect();
    list.push(V::Int(5)); list.push(V::Null); for s in ["a/x_1011001_ChildBP.uasset", "a/1011001_ChildActor_BP.uasset", "a/1011001_ChildBPx.uasset"] { list.push(V::s(s)); }
    o.push(format!("expected={}", x::expected_skins(&list)));
    let want: Vec<String> = fs::read_to_string(t().join("pure-golden.txt")).unwrap().lines().map(String::from).collect();
    assert_eq!(o, want);
}

#[test]
fn cli_runner_matches() {
    cli::set_limits(Some(2), None); let mut o: Vec<String> = vec![];
    let show = |r: &cli::Res| -> String { json::V::obj_of(vec![("code", V::Int(r.code as i64)), ("out", V::s(&r.out.replace('\r', ""))), ("err", V::s(&r.err.replace('\r', ""))), ("docs", V::Arr(r.docs.clone())), ("error", V::s(&r.error))]).dump() };
    let c = Cli::new(FAKE, "GR", "U.usmap");
    o.push("# echo json".into()); o.push(show(&c.run(&["echo", "a", "b c", "d\"e"], true)));
    o.push("# echo plain".into()); o.push(show(&c.run(&["echo", "x"], false)));
    o.push("# docs".into()); o.push(show(&c.run(&["docs"], true)));
    o.push("# exit 3 with text".into()); o.push(show(&c.run(&["exit", "3", "bad", "thing"], false)));
    o.push("# exit 4 json".into()); o.push(show(&c.run(&["exit", "4", "oops"], true)));
    o.push("# unknown".into()); o.push(show(&c.run(&["nope"], false)));
    o.push("# no usmap".into()); o.push(show(&Cli::new(FAKE, "", "").run(&["echo", "z"], false)));
    let mut fb = Cli::new(FAKE, "", "orig.usmap"); fb.usmap_fallback = Some(Box::new(|f: &str| Some(f.replace(".usmap", ".fixed.usmap"))));
    o.push("# usmap fallback".into()); o.push(show(&fb.run(&["usmap"], true))); o.push(format!("usmap now {}", fb.usmap.lock().unwrap())); o.push(show(&fb.run(&["usmap"], true)));
    let r = Cli::new("does-not-exist-anywhere", "", "").run(&["echo"], false); o.push(format!("# spawn failure code={} hasError={} docs={}", r.code, !r.error.is_empty(), r.docs.len()));
    let c2 = std::sync::Arc::new(Cli::new(FAKE, "", "")); let c3 = c2.clone(); let t0 = std::time::Instant::now();
    let h = std::thread::spawn(move || c3.run(&["sleep", "3000"], false)); std::thread::sleep(std::time::Duration::from_millis(300)); c2.cancel(); let rr = h.join().unwrap();
    o.push(format!("# cancel running: code!=0 {} fast={}", rr.code != 0, t0.elapsed().as_millis() < 2500));
    let rr2 = c2.run(&["echo", "after"], false); o.push(format!("# after cancel: still cancelled? code={} error={}", rr2.code, rr2.error));
    o.push("# parse".into());
    for tx in ["", "no json", "{\"a\":1}{\"b\":[1,2,{\"c\":\"}\"}]}", "x {\"a\":\"\\\"}\"} y [1,2] z", "{broken", "{\"a\":1", "[1,2", "{\"a\":1}}{\"b\":2}", "\"str\" {\"k\":\"v\"}", "{\"a\":\n\"\\\\\"}\n{\"b\":2}"] {
        o.push(format!("{} => {}", V::s(tx).dump(), V::Arr(cli::parse_json_docs(tx)).dump()));
    }
    let want: Vec<String> = fs::read_to_string(t().join("cli-golden.txt")).unwrap().lines().map(String::from).collect();
    let bad = o.iter().zip(&want).position(|(a, b)| a != b); if let Some(i) = bad { panic!("line {}:\n  rust: {}\n  js:   {}", i + 1, o[i], want[i]); }
    assert_eq!(o.len(), want.len());
}
