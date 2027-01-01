//! A stand-in for rivals-cli.exe used only by the tests (the Node original and the Rust port run against the same fake, so their results can be compared).
//!   fake-cli [--game-root X] [--usmap Y] mods extract <container.utoc> --out <dir> --filter <text>... [--json]
//!       the "container" is a text file listing its packages, one per line ("path [!sound] [!err]"); a package whose path holds a filter is written out as .uasset/.uexp (+.ubulk)
//!   fake-cli echo <text>...          prints the arguments as JSON            fake-cli exit <n> <text>   prints <text> on stdout and stderr, exits n
//!   fake-cli docs                    prints a report, then an error object (two JSON documents), exits 1
//!   fake-cli usmap                   fails with "failed to parse usmap" unless the usmap given ends with .fixed.usmap
//!   fake-cli mods pack|check|overrides|copy|delete|rename ...   a mod store in the folder $FAKE_MODS (one sub-folder per mod). pack copies the folder; it "crashes" ("panicked ... out of bounds", exit 101) while
//!       a file whose path holds $FAKE_PACK_PANIC is in the folder; $FAKE_CHECK_FAIL makes check fail; $FAKE_OVERRIDES_FILE is what overrides prints; $FAKE_COPY_FAIL / $FAKE_DELETE_FAIL / $FAKE_RENAME_FAIL make those fail.
//!       Every call is appended to $FAKE_MODS/../mods-calls.log, one line each, so a test can see what was run.
//!   fake-cli mods conflicts --assets [--json]   prints the file named by $FAKE_CONFLICTS_FILE; waits $FAKE_CONFLICTS_SLEEP ms first; fails when $FAKE_CONFLICTS_FAIL is set
//!   fake-cli asset dump --from game <table>   prints $FAKE_DUMP_DIR/<hero>.txt (the hero in the table's path), fails when there is none
//!   a container line may end in !fixture=NAME: its bytes are $FAKE_FIXTURES/NAME.uasset / .uexp. mods pack --into MOD adds the folder to an installed mod.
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
        Some("mods") if matches!(a.get(1).map(|s| s.as_str()), Some("pack" | "check" | "overrides" | "copy" | "delete" | "rename" | "list" | "convert" | "files" | "disable" | "enable" | "move")) => mods_store(&a[1..], json),
        Some("asset") => asset(&a[1..]),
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
        let mut ue = format!("EXP:{path}:{stem}").into_bytes();
        if let Some(fx) = flags.iter().find_map(|f| f.strip_prefix("!fixture=")) { let dir = std::env::var("FAKE_FIXTURES").unwrap_or_default(); ua = fs::read(Path::new(&dir).join(format!("{fx}.uasset"))).unwrap(); ue = fs::read(Path::new(&dir).join(format!("{fx}.uexp"))).unwrap(); }
        fs::write(format!("{}.uasset", base.display()), ua).unwrap(); fs::write(format!("{}.uexp", base.display()), ue).unwrap();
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

fn copy_tree(from: &Path, to: &Path) { fs::create_dir_all(to).unwrap(); for e in fs::read_dir(from).unwrap().flatten() { let p = e.path(); let d = to.join(e.file_name()); if p.is_dir() { copy_tree(&p, &d); } else { fs::copy(&p, &d).unwrap(); } } }
fn rel_files(root: &Path, dir: &Path, out: &mut Vec<String>) { if let Ok(rd) = fs::read_dir(dir) { for e in rd.flatten() { let p = e.path(); if p.is_dir() { rel_files(root, &p, out); } else { out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")); } } } }
fn has_file_with(dir: &Path, needle: &str) -> bool { fs::read_dir(dir).map(|rd| rd.flatten().any(|e| { let p = e.path(); if p.is_dir() { has_file_with(&p, needle) } else { p.to_string_lossy().replace('\\', "/").contains(needle) } })).unwrap_or(false) }
/// the packages (`/Game/...`, no extension) and loose files of a fake mod: a folder of the store, or a `.utoc` path whose text lists one package per line
fn mod_files(store: &Path, name: &str) -> (Vec<String>, Vec<String>) {
    let low = name.to_lowercase();
    if low.ends_with(".utoc") || low.ends_with(".pak") { let t = fs::read_to_string(Path::new(name).with_extension("utoc")).unwrap_or_default(); let mut loose = vec![]; let mut pk = vec![]; for l in t.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) { if l.ends_with(".uasset") { pk.push(l.to_string()); } else { loose.push(l.to_string()); } } return (pk, loose); }
    let d = store.join(name); let mut all = vec![]; rel_files(&d, &d, &mut all); all.retain(|f| !f.starts_with('.')); all.sort();
    (all.iter().filter(|f| f.ends_with(".uasset")).cloned().collect(), all.iter().filter(|f| !f.ends_with(".uasset") && !f.ends_with(".uexp")).cloned().collect())
}
/// `mods copy X --to NAME [--overwrite]` / `mods copy X --into NAME`: the packages of X go into the mod NAME of the store
fn bundle_copy(store: &Path, name: &str, a: &[String], flag: &dyn Fn(&str) -> Option<String>) {
    if let Ok(m) = std::env::var("FAKE_COPY_FAIL") { if !m.is_empty() && name.contains(&m) { eprintln!("error: could not copy {name}"); std::process::exit(1); } }
    let (pk, _) = mod_files(store, name); let pk: Vec<String> = pk.iter().map(|x| x.trim_end_matches(".uasset").to_string()).collect(); let into = flag("--into"); let to = flag("--to").unwrap_or_default(); let dst_name = into.clone().unwrap_or(to); let dst = store.join(&dst_name);
    if into.is_some() { if !dst.exists() { eprintln!("error: no mod named '{dst_name}'"); std::process::exit(1); } }
    else { if dst.exists() && !a.iter().any(|x| x == "--overwrite") { eprintln!("error: {dst_name} is already there: pass --overwrite to write over it"); std::process::exit(1); } let _ = fs::remove_dir_all(&dst); fs::create_dir_all(&dst).unwrap(); }
    let mut replaced = vec![]; for p in &pk { let f = dst.join(format!("{p}.uasset")); if f.exists() { replaced.push(p.clone()); } fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(&f, name).unwrap(); }
    let q = |v: &[String]| v.iter().map(|x| format!("\"{}\"", esc(&format!("/Game/{x}")))).collect::<Vec<_>>().join(", ");
    let warn = if store.join(name).exists() && !store.join(name).join(".disabled").exists() { format!("\"{name} is still switched on and holds the same packages, so whichever mounts later wins: switch one off\"") } else { String::new() };
    if into.is_some() { println!("{{\"from\": \"{}\", \"into\": \"{}\", \"copied\": [{}], \"replaced\": [{}], \"needed\": [], \"warnings\": [{}], \"written\": true}}", esc(name), esc(&dst_name), q(&pk), q(&replaced), warn); }
    else { println!("{{\"from\": \"{}\", \"to\": \"{}\", \"kept\": [{}], \"dropped\": [], \"needed\": [], \"warnings\": [{}], \"written\": true}}", esc(name), esc(&dst_name), q(&pk), warn); }
}
fn mods_store(a: &[String], json: bool) {
    let store = std::path::PathBuf::from(std::env::var("FAKE_MODS").unwrap_or_else(|_| "fake-mods".into())); fs::create_dir_all(&store).unwrap();
    if let Some(par) = store.parent() { use std::io::Write; if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(par.join("mods-calls.log")) { let _ = writeln!(f, "{}", a.join(" ")); } }
    let flag = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let fail = |var: &str| { if let Ok(m) = std::env::var(var) { if !m.is_empty() { eprintln!("{m}"); std::process::exit(1); } } };
    let name = a.get(1).cloned().unwrap_or_default();
    match a[0].as_str() {
        "pack" => {
            let (src, to) = (Path::new(&name), flag("--to").unwrap_or_default());
            if let Ok(p) = std::env::var("FAKE_PACK_PANIC") { if !p.is_empty() && has_file_with(src, &p) { eprintln!("thread 'main' panicked at src/convert.rs:1: index out of bounds"); std::process::exit(101); } }
            if let Some(into) = flag("--into") { let dst = store.join(&into); if !dst.exists() { eprintln!("no mod named {into}"); std::process::exit(1); } copy_tree(src, &dst); println!("Packed into {into}"); return; }
            let dst = store.join(&to); let _ = fs::remove_dir_all(&dst); copy_tree(src, &dst); println!("Packed {to}\nwrote 1 container");
        }
        "check" => { fail("FAKE_CHECK_FAIL"); println!("checked {name}: 1 package(s) read back"); }
        "overrides" => { match std::env::var("FAKE_OVERRIDES_FILE").ok().and_then(|f| fs::read_to_string(f).ok()) { Some(t) => print!("{t}"), None => println!("Overrides in {name}:\n  Game/Content/a.uasset  (Blueprint)\n    matches the game's current layout\n") } }
        "copy" if flag("--into").is_some() || flag("--to").map_or(false, |t| !t.contains('/') && !t.contains('\\')) => bundle_copy(&store, &name, &a, &flag),
        "files" => {
            let (pk, loose) = mod_files(&store, &name); let q = |v: &[String]| v.iter().map(|x| format!("\"{}\"", esc(x))).collect::<Vec<_>>().join(", ");
            println!("{{\"container\": [{}], \"enabled\": {}, \"kind\": \"iostore\", \"mod\": \"{}\", \"pak\": [{}]}}", q(&pk), !store.join(&name).join(".disabled").exists(), esc(&name), q(&loose));
        }
        "disable" | "enable" => { let d = store.join(&name); if !d.exists() { eprintln!("error: no mod named '{name}'"); std::process::exit(1); } fail("FAKE_SWITCH_FAIL"); if a[0] == "disable" { fs::write(d.join(".disabled"), "1").unwrap(); } else { let _ = fs::remove_file(d.join(".disabled")); } println!("{}d {name}", a[0]); }
        "copy" => { fail("FAKE_COPY_FAIL"); let to = flag("--to").unwrap_or_default(); let dst = Path::new(&to).join(&name); if dst.exists() && !a.iter().any(|x| x == "--overwrite") { eprintln!("error: {} is already there: pass --overwrite to write over it", dst.display()); std::process::exit(1); } let _ = fs::remove_dir_all(&dst); copy_tree(&store.join(&name), &dst); println!("copied {name}"); }   // like the real rivals-cli
        "move" => {      // `mods move <mod> --package /Game/Old=/Game/New ...`: the files move inside the mod (/Game/ is Marvel/Content/ there); a move naming $FAKE_MOVE_FAIL is refused as the Toolkit refuses one it cannot follow
            if let Ok(m) = std::env::var("FAKE_MOVE_FAIL") { if !m.is_empty() && a.iter().any(|x| x.contains(&m)) { eprintln!("error: moving {m}: Marvel/Content/Screen.uasset names what was renamed, and following it failed: it reads as (failed) rather than (complete)"); std::process::exit(1); } }
            let d = store.join(&name); let file = |g: &str| d.join(format!("Marvel/Content/{}.uasset", g.trim_start_matches("/Game/")));
            let mut n = 0; for (i, x) in a.iter().enumerate() { if x != "--package" { continue; } let Some((old, new)) = a.get(i + 1).and_then(|s| s.split_once('=')) else { continue };
                let (from, to) = (file(old), file(new)); if !from.exists() { eprintln!("error: {name} holds no {old}"); std::process::exit(1); } fs::create_dir_all(to.parent().unwrap()).unwrap(); fs::rename(from, to).unwrap(); n += 1; }
            println!("moved {n} package(s)");
        }
        "rename" => { fail("FAKE_RENAME_FAIL"); let to = flag("--to").unwrap_or_default(); fs::rename(store.join(&name), store.join(&to)).unwrap(); println!("renamed {name} to {to}"); }
        "list" => {
            let mut names: Vec<String> = fs::read_dir(&store).map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default(); names.sort();
            let ms: Vec<String> = names.iter().map(|n| { let off = store.join(n).join(".disabled").exists(); format!("{{\"full_name\": \"{}.pak{}\", \"display_name\": \"{}.pak\", \"kind\": \"iostore\", \"enabled\": {}, \"size_bytes\": {}, \"obfuscated\": {}}}", n, if off { ".disabled" } else { "" }, n, !off, 100 + mod_files(&store, n).0.len(), store.join(n).join(".obf").exists()) }).collect();
            println!("{{\"mods\": [{}]}}", ms.join(", "));
        }
        "convert" => {
            if let Ok(m) = std::env::var("FAKE_CONVERT_FAIL") { if !m.is_empty() { println!("{{\"results\": [{{\"ok\": false, \"error\": \"{}\"}}]}}", esc(&m)); std::process::exit(1); } }
            let d = store.join(&name); if d.exists() { fs::write(d.join(".obf"), "1").unwrap(); }
            println!("{{\"results\": [{{\"ok\": true, \"report\": {{\"obfuscated\": {}}}}}]}}", std::env::var("FAKE_CONVERT_NOOBF").is_err());
        }
        "delete" => {
            let dry = a.iter().any(|x| x == "--dry-run"); let here = store.join(&name).exists();
            if !dry { fail("FAKE_DELETE_FAIL"); if here { fs::remove_dir_all(store.join(&name)).unwrap(); } }
            if json { println!("{{\n  \"results\": [{{\"name\": \"{}\", \"ok\": {}}}]\n}}", name.replace('\\', "\\\\"), here); } else if here || dry { println!("{}{name}", if dry { "would delete " } else { "deleted " }); } else { eprintln!("no mod named {name}"); std::process::exit(1); }
        }
        _ => unreachable!(),
    }
}

/// fake-cli asset list|sweep|revert: the game is the list of paths in $FAKE_ASSETS_FILE (one per line); $FAKE_SWEEP_FAIL / $FAKE_NOCHANGE name a path fragment that fails / is left unchanged
fn asset(a: &[String]) {
    let store = std::path::PathBuf::from(std::env::var("FAKE_MODS").unwrap_or_else(|_| "fake-mods".into())); fs::create_dir_all(&store).unwrap();
    if let Some(par) = store.parent() { use std::io::Write; if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(par.join("mods-calls.log")) { let _ = writeln!(f, "asset {}", a.join(" ")); } }
    let flag = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned();
    let all: Vec<String> = std::env::var("FAKE_ASSETS_FILE").ok().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let q = |v: &[String]| v.iter().map(|x| format!("\"{}\"", esc(x))).collect::<Vec<_>>().join(", ");
    match a[0].as_str() {
        "list" => {
            if a.get(1).map_or(false, |m| m != "game") { let d = store.join(&a[1]); let mut v: Vec<String> = vec![]; rel_files(&d, &d, &mut v); v.sort(); println!("[{}]", q(&v)); return; }
            let f = flag("--filter").unwrap_or_default().to_lowercase(); let v: Vec<String> = all.iter().filter(|p| p.to_lowercase().contains(&f)).cloned().collect(); println!("[{}]", q(&v));
        }
        "sweep" => {
            let f = flag("--filter").unwrap_or_default().to_lowercase(); let into = flag("--into").unwrap_or_default(); let dry = a.iter().any(|x| x == "--dry-run");
            let cls = flag("--class").unwrap_or_default().to_lowercase();
            let by_class = |l: &str| { let n = l.rsplit('/').next().unwrap_or(""); match cls.as_str() { "legacycamerashakepattern" => n.contains("shake"), "camerainterp" => n.contains("camerainterp"), _ => true } };
            let hit: Vec<&String> = all.iter().filter(|p| { let l = p.to_lowercase(); (if f.ends_with('/') { l.starts_with(&f) } else { l == f || l == format!("{f}.uasset") }) && by_class(&l) }).collect();
            let sets: Vec<String> = a.iter().enumerate().filter(|(_, x)| *x == "--set").filter_map(|(i, _)| a.get(i + 1)).map(|s| { let (k, v) = s.split_once('=').unwrap_or((s, "0")); format!("\"{} = {} -> {}\"", k, if v == "false" { "true" } else { "1" }, v) }).collect();
            let changes_of = |p: &str| if cls == "niagarasystem" || cls.is_empty() { let _ = p; "{\"prop\": \"QualityLevelMask\"}".to_string() } else { sets.join(", ") };
            let fail = std::env::var("FAKE_SWEEP_FAIL").unwrap_or_default(); let nochange = std::env::var("FAKE_NOCHANGE").unwrap_or_default();
            let (mut changed, mut failed, mut untouched) = (vec![], vec![], 0);
            for p in hit { if !fail.is_empty() && p.contains(&fail) { failed.push(format!("{{\"entry\": \"{}\", \"reason\": \"could not read\"}}", esc(p))); } else if !nochange.is_empty() && p.contains(&nochange) { untouched += 1; } else {
                changed.push(format!("{{\"entry\": \"{}\", \"changes\": [{}]}}", esc(p), changes_of(p)));
                if !dry { let d = store.join(&into); fs::create_dir_all(&d).unwrap(); fs::write(d.join(Path::new(p).file_name().unwrap()), p.as_bytes()).unwrap(); } } }
            println!("{{\"matched\": {}, \"changed\": [{}], \"untouched\": {untouched}, \"failed\": [{}]}}", changed.len() + failed.len() + untouched, changed.join(", "), failed.join(", "));
            if !failed.is_empty() { std::process::exit(1); }
            if changed.is_empty() && untouched == 0 { eprintln!("no match"); std::process::exit(1); }
        }
        "info" => {      // `asset info <package> --from <mod>`: the exports of pps's UID panel
            let from = flag("--from").unwrap_or_default(); if !store.join(&from).exists() { eprintln!("error: no mod named '{from}'"); std::process::exit(1); }
            if !a[1].ends_with("WBP_UIDPanel") { eprintln!("error: no info for {}", a[1]); std::process::exit(1); }
            println!("{{\"exports\": [{{\"index\": 0, \"object_name\": \"CanvasPanel_0\"}}, {{\"index\": 2, \"object_name\": \"CanvasPanelSlot_0\"}}, {{\"index\": 15, \"object_name\": \"WidgetTree\"}}]}}");
        }
        "table" => {      // `asset table <table> --from game`: $FAKE_TABLES_DIR/<table>.json
            let stem = Path::new(&a[1]).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(); let dir = std::env::var("FAKE_TABLES_DIR").unwrap_or_default();
            match fs::read_to_string(Path::new(&dir).join(format!("{stem}.json"))) { Ok(t) => println!("{}", t.trim()), Err(_) => { eprintln!("error: no table {stem}"); std::process::exit(1); } }
        }
        "save-as" => {      // `asset save-as <package> --to <new> --from <mod> --into <mod>`: a copy under the new name
            let into = flag("--into").unwrap_or_default(); let to = flag("--to").unwrap_or_default(); if !store.join(&into).exists() { eprintln!("error: no mod named '{into}'"); std::process::exit(1); }
            let f = store.join(&into).join(format!("Marvel/Content/{}.uasset", to.trim_start_matches("/Game/"))); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, &a[1]).unwrap(); println!("saved {to}");
        }
        "apply" => {      // `asset apply <edit file>`: the file is kept in the mod under .applied/; $FAKE_APPLY_FAIL (an edit file's name) makes that one fail
            let file = Path::new(&a[1]); let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(); let text = fs::read_to_string(file).unwrap_or_default();
            let Ok(doc) = rms_core::json::parse(&text) else { eprintln!("error: {name} is not an edit file"); std::process::exit(1) };
            let into = doc.get("into").and_then(|x| x.str()).unwrap_or("").to_string(); if !store.join(&into).exists() { eprintln!("error: no mod named '{into}'"); std::process::exit(1); }
            if let Ok(m) = std::env::var("FAKE_APPLY_FAIL") { if !m.is_empty() && name == m { eprintln!("error: {name} was refused"); std::process::exit(1); } }
            let d = store.join(&into).join(".applied"); fs::create_dir_all(&d).unwrap(); fs::write(d.join(&name), &text).unwrap(); println!("1 item(s), 0 failed");
        }
        "dump" if a.get(1).map_or(false, |p| p.ends_with("WBP_UIDPanel")) => {      // the root canvas of the UID panel; $FAKE_UID_SLOTS makes it another one
            let n = std::env::var("FAKE_UID_SLOTS").unwrap_or_else(|_| "2".into());
            print!("[0] CanvasPanel_0 (CanvasPanel)  ok\n    Slots: [{n}]\n    RenderOpacity: 0.699999988079071\n\n[1] CanvasPanel_529 (CanvasPanel)  ok\n    Slots: [1]\n");
        }
        "dump" => {
            let table = a[1..].iter().rev().find(|s| s.contains(".uasset") || s.contains('/')).cloned().unwrap_or_default();
            if table.contains("/DataTable/") {      // the game's data tables as a JSON dump: $FAKE_TABLES_DIR/<table>.json
                let stem = Path::new(&table).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(); let dir = std::env::var("FAKE_TABLES_DIR").unwrap_or_default();
                match fs::read_to_string(Path::new(&dir).join(format!("{stem}.json"))) { Ok(t) => { println!("{}", t.trim()); return; } Err(_) => { eprintln!("no dump for {stem}"); std::process::exit(1); } }
            }
            let hero = table.split("Hero_ST/").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
            let dir = std::env::var("FAKE_DUMP_DIR").unwrap_or_default();
            match fs::read_to_string(Path::new(&dir).join(format!("{hero}.txt"))) { Ok(t) => print!("{t}"), Err(_) => { eprintln!("no table for {hero}"); std::process::exit(1); } }
        }
        "script" => {      // `asset script <package> --export <fn> --as-text --from <mod>`: a function's assembler text (here always the same few lines of MountMods)
            let from = flag("--from").unwrap_or_default(); if !from.is_empty() && !store.join(&from).exists() { eprintln!("error: no mod named '{from}'"); std::process::exit(1); }
            if flag("--export").as_deref() == Some("Construct") {      // pps's widget in the UID panel: a Construct that only starts the ubergraph
                if let Ok(done) = fs::read_to_string(store.join(&from).join(".scripts").join("Construct.txt")) { print!("{done}"); return; }
                print!("LocalFinalFunction /Game/Marvel/ProjectSigeon/UI/WBP_Sigeon.WBP_Sigeon_C:ExecuteUbergraph_WBP_Sigeon(799)\r\nReturn Nothing\r\nEndOfScript\r\n"); return;
            }
            if flag("--export").as_deref() != Some("MountMods") { eprintln!("error: no function {}", flag("--export").unwrap_or_default()); std::process::exit(1); }
            if let Ok(done) = fs::read_to_string(store.join(&from).join(".scripts").join("MountMods.txt")) { print!("{done}"); return; }
            print!("PushExecutionFlow @128E\r\nLet LocalVariable(X) = 1\r\nCallMulticastDelegate /Game/Marvel/ProjectSigeon/Blueprints/SIG_ModLoader.SIG_ModLoader_C:OnModsMounted__DelegateSignature(InstanceVariable(OnModsMounted))\r\nPopExecutionFlow\r\nEndOfScript\r\n");
        }
        "add-variable" => {      // `asset add-variable <package> --name N --type T --into <mod>`: noted in .variables
            let into = flag("--into").unwrap_or_default(); if !store.join(&into).exists() { eprintln!("error: no mod named '{into}'"); std::process::exit(1); }
            let d = store.join(&into).join(".variables"); fs::create_dir_all(&d).unwrap(); fs::write(d.join(flag("--name").unwrap_or_default()), format!("{} {}", a[1], flag("--type").unwrap_or_default())).unwrap(); println!("added");
        }
        "assemble-script" => {      // writes the text it was given into the mod, under .scripts/<function>.txt; $FAKE_ASSEMBLE_FAIL (a function name) makes that one fail
            let into = flag("--into").unwrap_or_default(); let name = flag("--new-function").or_else(|| flag("--export")).unwrap_or_default();
            if !store.join(&into).exists() { eprintln!("error: no mod named '{into}'"); std::process::exit(1); }
            if let Ok(m) = std::env::var("FAKE_ASSEMBLE_FAIL") { if !m.is_empty() && name == m { eprintln!("error: {name} could not be assembled"); std::process::exit(1); } }
            let text = fs::read_to_string(flag("--text-file").unwrap_or_default()).unwrap_or_else(|_| { eprintln!("error: text file not found"); std::process::exit(1) });
            let d = store.join(&into).join(".scripts"); fs::create_dir_all(&d).unwrap(); fs::write(d.join(format!("{name}.txt")), text).unwrap(); println!("{name}: ok");
        }
        "revert" => {
            let from = flag("--from").unwrap_or_default(); let want = Path::new(&a[1]).file_name().unwrap().to_string_lossy().to_lowercase();
            let f = fs::read_dir(store.join(&from)).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.file_name().map_or(false, |n| n.to_string_lossy().to_lowercase() == want))).unwrap_or_else(|| store.join(&from).join("?"));
            if !f.exists() { eprintln!("{} is not in {from}", a[1]); std::process::exit(1); }
            fs::remove_file(f).unwrap(); println!("reverted {}", a[1]);
        }
        _ => { eprintln!("fake-cli: unknown asset command {a:?}"); std::process::exit(2); }
    }
}
