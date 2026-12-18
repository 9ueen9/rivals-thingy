//! Takes the files the swap engine needs straight out of the game with rivals-cli (port of lib/extract.js):
//! `mods extract <container.utoc> --out <cache> --filter <text> ... --json`. Base pass = every hero's Blueprints and sound tables,
//! hero pass = one hero's default-skin Animations + Weapons. The cache is thrown away when the game's container files change.
use crate::cli::{Cli, Res};
use crate::json::{self, V};
use crate::sha1::sha1_hex;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const EXTRACT_VERSION: u32 = 2;
pub const BASE_FILTERS: [&str; 7] = ["_ChildBP", "_ShowBP", "_LikeBP", "_ChildActor_BP", "_ShowActor_BP", "_LikeActor_BP", "_SoundTable"];
pub fn hero_filters(c: &str) -> Vec<String> { vec![format!("/Characters/{c}/{c}001/Animations/"), format!("/Characters/{c}/{c}001/Weapons/")] }

#[derive(Clone, Debug, PartialEq)]
pub enum Event { Log { line: String, level: String }, Progress { done: usize, total: usize, label: String } }
type Emit<'a> = &'a (dyn Fn(Event) + Sync);
type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);
pub struct Ctx<'a> { pub cli: &'a Cli, pub game_root: String, pub cache: &'a GameCache, pub emit: Emit<'a>, pub cancelled: Cancelled<'a>, pub force: bool, pub jobs: usize }
fn log(emit: Emit, line: &str, level: &str) { emit(Event::Log { line: line.to_string(), level: level.to_string() }); }

pub fn norm(p: &str) -> String { p.replace('\\', "/") }
/// identity of a package: path without extension, lower case
pub fn key_of(p: &str) -> String {
    let n = norm(p); let l = n.to_lowercase();
    for e in [".uasset", ".uexp", ".umap", ".ubulk"] { if l.ends_with(e) { return l[..l.len() - e.len()].to_string(); } }
    l
}
pub fn paks_dir(game_root: &str) -> PathBuf { Path::new(game_root).join("MarvelGame").join("Marvel").join("Content").join("Paks") }

/// containers that never hold hero files (maps, UI, VFX, movies, shaders, audio banks, localisation...): /^pakchunk(Common|Env|HQ|Locres|Map\d*|Movies|ShaderAsset|UI|VFX|Wwise)(-|_|$)/i
pub fn skip_container(n: &str) -> bool {
    let l = n.to_lowercase(); let Some(rest) = l.strip_prefix("pakchunk") else { return false };
    let ok = |r: &str| r.is_empty() || r.starts_with('-') || r.starts_with('_');
    for a in ["common", "env", "hq", "locres", "movies", "shaderasset", "ui", "vfx", "wwise"] { if let Some(r) = rest.strip_prefix(a) { if ok(r) { return true; } } }
    if let Some(r) = rest.strip_prefix("map") { if ok(r.trim_start_matches(|c: char| c.is_ascii_digit())) { return true; } }
    false
}
fn tokens(s: &str) -> Vec<String> { let mut v: Vec<String> = vec![]; let mut last: Option<bool> = None; for c in s.chars() { let d = c.is_ascii_digit(); if last == Some(d) { v.last_mut().unwrap().push(c) } else { v.push(c.to_string()); last = Some(d) } } v }
/// natural ordering: pakchunk0-Windows < pakchunk0-Windows_1_P < pakchunk0-Windows_2_P < pakchunk10-Windows
pub fn natural_compare(a: &str, b: &str) -> i64 {
    let (ta, tb) = (tokens(&a.to_lowercase()), tokens(&b.to_lowercase()));
    for i in 0..ta.len().min(tb.len()) {
        if ta[i] == tb[i] { continue; }
        let (na, nb) = (ta[i].chars().next().unwrap().is_ascii_digit(), tb[i].chars().next().unwrap().is_ascii_digit());
        if na && nb { let d = ta[i].parse::<f64>().unwrap_or(0.0) - tb[i].parse::<f64>().unwrap_or(0.0); return if d < 0.0 { -1 } else if d > 0.0 { 1 } else { 0 }; }
        return if encode16(&ta[i]) < encode16(&tb[i]) { -1 } else { 1 };
    }
    ta.len() as i64 - tb.len() as i64
}
fn encode16(s: &str) -> Vec<u16> { s.encode_utf16().collect() }

#[derive(Clone, Debug, PartialEq)]
pub struct Container { pub name: String, pub utoc: String, pub size: u64 }
/// The game's own IoStore containers (not ~mods), oldest first: when two hold the same package the later one wins.
pub fn list_containers(game_root: &str, include_all: bool) -> Vec<Container> {
    let dir = paks_dir(game_root); let Ok(rd) = fs::read_dir(&dir) else { return vec![] };
    let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    names.retain(|n| n.to_lowercase().ends_with(".utoc") && !n.to_lowercase().starts_with("global.") && (include_all || !skip_container(n)));
    names.sort_by(|a, b| natural_compare(a, b).cmp(&0));
    names.into_iter().map(|n| { let utoc = dir.join(&n); let size = fs::metadata(&utoc).map(|m| m.len()).unwrap_or(0); Container { name: n[..n.len() - 5].to_string(), utoc: utoc.to_string_lossy().to_string(), size } }).collect()
}
pub fn signature(c: &[Container]) -> String { sha1_hex(format!("{}|{}", EXTRACT_VERSION, c.iter().map(|x| format!("{}:{}", x.name, x.size)).collect::<Vec<_>>().join("|")).as_bytes()) }

pub fn iso_now() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let (ms, secs) = (t % 1000, t / 1000); let (days, sod) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", if m <= 2 { y + 1 } else { y }, m, d, sod / 3600, sod % 3600 / 60, sod % 60, ms)
}
/// JS (x).toFixed(d): ties go away from zero
fn to_fixed(x: f64, d: u32) -> String { let p = 10f64.powi(d as i32); format!("{:.*}", d as usize, (x * p).round() / p) }

fn set(o: &mut V, k: &str, v: V) { if let V::Obj(m) = o { if let Some(e) = m.iter_mut().find(|(a, _)| a == k) { e.1 = v } else { m.push((k.to_string(), v)) } } }

pub struct GameCache { pub dir: PathBuf, stamp_file: PathBuf }
impl GameCache {
    pub fn new(dir: &str) -> GameCache { let d = PathBuf::from(dir); GameCache { stamp_file: d.join(".mrswapper-stamp.json"), dir: d } }
    pub fn read_stamp(&self) -> Option<V> { let t = fs::read_to_string(&self.stamp_file).ok()?; let v = json::parse(&t).ok()?; if matches!(v, V::Obj(_)) { Some(v) } else { None } }
    pub fn write_stamp(&self, st: &V) { let _ = fs::create_dir_all(&self.dir); let _ = fs::write(&self.stamp_file, st.dump()); }
    pub fn clear(&self) { let _ = fs::remove_dir_all(&self.dir); }
}

#[derive(Default, Debug)]
pub struct Pass { pub containers: usize, pub extracted: usize, pub errors: Vec<String>, pub failed: Vec<(String, String)>, pub overwritten: usize, pub cancelled: bool }

pub fn walk_files(d: &Path, o: &mut Vec<PathBuf>) { let Ok(rd) = fs::read_dir(d) else { return }; for e in rd.flatten() { let p = e.path(); if p.is_dir() { walk_files(&p, o) } else { o.push(p) } } }
fn mv(a: &Path, b: &Path) { if fs::rename(a, b).is_err() { let _ = fs::copy(a, b); let _ = fs::remove_file(a); } }
fn is_ext(p: &str, exts: &[&str]) -> bool { let l = p.to_lowercase(); exts.iter().any(|e| l.ends_with(&format!(".{e}"))) }

/// `jobs` workers run f(i) for i in 0..count in order of start; stops starting new ones once stop() is true
pub fn pool(jobs: usize, count: usize, f: &(dyn Fn(usize) + Sync), stop: &(dyn Fn() -> bool + Sync)) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| { for _ in 0..jobs.min(count).max(1) { s.spawn(|| loop { if stop() { break; } let i = next.fetch_add(1, Ordering::SeqCst); if i >= count { break; } f(i); }); } });
}

fn take(c: &Container, r: &Res, res: &mut Pass, seen: &mut HashSet<String>, emit: Emit) {
    let doc = r.docs.iter().find(|d| matches!(d, V::Obj(_)) && matches!(d.get("extracted"), Some(V::Arr(_))));
    let Some(doc) = doc else {
        let t = if r.error.is_empty() { &r.out } else { &r.error };
        if t.to_lowercase().contains("no matching packages") { return; }
        let why = if r.error.is_empty() { "no result".to_string() } else { r.error.clone() };
        res.failed.push((c.name.clone(), why.clone())); log(emit, &format!("{}: {}", c.name, why), "dim"); return;
    };
    let ex = doc.get("extracted").unwrap().arr();
    for p in ex { let k = key_of(p.str().unwrap_or("")); if seen.contains(&k) { res.overwritten += 1 } else { seen.insert(k); } }
    res.extracted += ex.len();
    if let Some(e) = doc.get("errors") { for x in e.arr() { res.errors.push(format!("{}: {}", c.name, x.str().map(String::from).unwrap_or_else(|| x.dump()))); } }
    if !ex.is_empty() { log(emit, &format!("{}: {} package(s)", c.name, ex.iter().filter(|p| is_ext(p.str().unwrap_or(""), &["uasset"])).count()), "dim"); }
}

/// Runs `mods extract` on every game container in order with the given filters.
pub fn extract_pass(cli: &Cli, containers: &[Container], out: &Path, filters: &[&str], emit: Emit, cancelled: Cancelled, label: &str, jobs: usize) -> Pass {
    let mut res = Pass { containers: containers.len(), ..Default::default() }; let mut seen = HashSet::new();
    let fa: Vec<String> = filters.iter().flat_map(|f| ["--filter".to_string(), f.to_string()]).collect();
    let _ = fs::create_dir_all(out);
    let outs = out.to_string_lossy().to_string();
    let args_for = |c: &Container, o: &str| -> Vec<String> { let mut a = vec!["mods".to_string(), "extract".into(), c.utoc.clone(), "--out".into(), o.to_string()]; a.extend(fa.iter().cloned()); a };
    if jobs > 1 && containers.len() > 1 {
        let part_of = |i: usize| out.join(format!(".part-{i}"));
        let rm_parts = || { if let Ok(rd) = fs::read_dir(out) { for e in rd.flatten() { let n = e.file_name().to_string_lossy().to_string(); if n.starts_with(".part-") && n[6..].chars().all(|c| c.is_ascii_digit()) && n.len() > 6 { let _ = fs::remove_dir_all(e.path()); } } } };
        rm_parts();
        let results: Vec<Mutex<Option<Res>>> = containers.iter().map(|_| Mutex::new(None)).collect(); let done = AtomicUsize::new(0);
        emit(Event::Progress { done: 0, total: containers.len(), label: format!("{label}: {jobs} containers at once") });
        pool(jobs, containers.len(), &|i| {
            let c = &containers[i]; let a = args_for(c, &part_of(i).to_string_lossy()); let ar: Vec<&str> = a.iter().map(|s| s.as_str()).collect();
            *results[i].lock().unwrap() = Some(cli.run(&ar, true));
            emit(Event::Progress { done: done.fetch_add(1, Ordering::SeqCst) + 1, total: containers.len(), label: format!("{label}: {}", c.name) });
        }, cancelled);
        if cancelled() { rm_parts(); res.cancelled = true; return res; }
        for (i, c) in containers.iter().enumerate() {
            let r = results[i].lock().unwrap().take().unwrap_or_default(); take(c, &r, &mut res, &mut seen, emit);
            let part = part_of(i); let mut fl = vec![]; walk_files(&part, &mut fl);
            for f in fl { let dest = out.join(f.strip_prefix(&part).unwrap()); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } mv(&f, &dest); }
            let _ = fs::remove_dir_all(&part);
        }
        emit(Event::Progress { done: containers.len(), total: containers.len(), label: label.to_string() });
        return res;
    }
    for (i, c) in containers.iter().enumerate() {
        if cancelled() { res.cancelled = true; return res; }
        emit(Event::Progress { done: i, total: containers.len(), label: format!("{label}: {}", c.name) });
        let a = args_for(c, &outs); let ar: Vec<&str> = a.iter().map(|s| s.as_str()).collect();
        let r = cli.run(&ar, true); take(c, &r, &mut res, &mut seen, emit);
    }
    emit(Event::Progress { done: containers.len(), total: containers.len(), label: label.to_string() });
    res
}

pub type R<T> = Result<T, String>;
pub struct Base { pub containers: Vec<Container>, pub fresh: bool }

/// Makes sure the cache holds every hero's Blueprints and sound tables for the game's current files.
pub fn ensure_base(ctx: &Ctx) -> R<Base> {
    let (cache, emit) = (ctx.cache, ctx.emit);
    let containers = list_containers(&ctx.game_root, false);
    if containers.is_empty() { return Err(format!("No game containers (*.utoc) found in {}. Check the game folder in Settings.", paks_dir(&ctx.game_root).display())); }
    let sig = signature(&containers); let mut st = cache.read_stamp();
    match &st { None => log(emit, &format!("No saved extraction found in {} - reading the game", cache.dir.display()), "dim"), Some(s) if !s.get("base").map_or(false, |b| b.truthy()) => log(emit, "The saved extraction was incomplete - reading the game", "dim"), _ => {} }
    let same = st.as_ref().map_or(false, |s| s.get("sig").and_then(|x| x.str()) == Some(sig.as_str()));
    let has_base = st.as_ref().map_or(false, |s| s.get("base").map_or(false, |b| b.truthy()));
    if !ctx.force && same && has_base && !st.as_ref().unwrap().get("pruned").map_or(false, |b| b.truthy()) {
        let p = prune_animation_folders(&cache.dir); let s = st.as_mut().unwrap(); set(s, "pruned", V::Int(1)); cache.write_stamp(s);
        if p.2 > 0 { log(emit, &format!("Cache clean-up: removed {} animation files without sounds, freed {} MB", p.1, to_fixed(p.2 as f64 / 1048576.0, 0)), "ok"); }
    }
    if !ctx.force && same && has_base { log(emit, &format!("Game files unchanged since the last scan - using the cached extraction ({} containers)", containers.len()), "dim"); return Ok(Base { containers, fresh: false }); }
    if st.is_some() && !same { log(emit, "The game files changed (update?) - extracting again", "warn"); }
    cache.clear();
    log(emit, &format!("Reading hero Blueprints and sound tables from {} game container(s) with rivals-cli...", containers.len()), "");
    let t0 = std::time::Instant::now();
    let r = extract_pass(ctx.cli, &containers, &cache.dir, &BASE_FILTERS, emit, ctx.cancelled, "Extracting", ctx.jobs);
    if r.cancelled { cache.clear(); return Err("Cancelled.".into()); }
    if r.failed.len() == containers.len() { cache.clear(); return Err(format!("rivals-cli could not read any game container: {}", r.failed[0].1)); }
    if !r.failed.is_empty() { log(emit, &format!("{} container(s) could not be read ({})", r.failed.len(), r.failed.iter().map(|f| f.0.clone()).collect::<Vec<_>>().join(",")), "warn"); }
    if !r.errors.is_empty() { log(emit, &format!("{} package(s) failed to convert, for example: {}", r.errors.len(), r.errors[0]), "warn"); }
    if r.extracted == 0 { cache.clear(); return Err("rivals-cli read the game containers but found no hero Blueprints. Check the .usmap and game folder in Settings.".into()); }
    if r.overwritten > 0 { log(emit, &format!("{} package(s) exist in several containers - the newest container's copy was kept", r.overwritten), "dim"); }
    log(emit, &format!("Extracted {} file(s) in {}s", r.extracted, to_fixed(t0.elapsed().as_millis() as f64 / 1000.0, 1)), "ok");
    cache.write_stamp(&V::obj_of(vec![("sig", V::Str(sig)), ("base", V::Bool(true)), ("pruned", V::Int(1)), ("heroes", V::Obj(vec![])), ("at", V::Str(iso_now()))]));
    Ok(Base { containers, fresh: true })
}

/// The engine only reads animation/weapon assets that hold sound notifies; everything else is deleted with its .uexp/.ubulk. -> (kept, removed, freed)
pub fn keep_only_sound_assets(dir: &Path) -> (usize, usize, u64) {
    let (mut kept, mut removed, mut freed) = (0, 0, 0u64);
    let mut files = vec![]; walk_files(dir, &mut files);
    let mut order: Vec<String> = vec![]; let mut groups: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
    for f in files { let s = f.to_string_lossy().to_string(); let l = s.to_lowercase(); let Some(e) = [".uasset", ".uexp", ".ubulk", ".uptnl"].iter().find(|e| l.ends_with(**e)) else { continue }; let k = s[..s.len() - e.len()].to_string(); if !groups.contains_key(&k) { order.push(k.clone()); } groups.entry(k).or_default().push(f); }
    for k in order {
        let fl = &groups[&k]; let ua = fl.iter().find(|f| f.to_string_lossy().to_lowercase().ends_with(".uasset"));
        let keep = ua.map_or(false, |u| fs::read(u).map_or(false, |b| b.windows(5).any(|w| w == b"AN_Ak")));
        if keep { kept += 1; for f in fl.iter().filter(|f| { let l = f.to_string_lossy().to_lowercase(); l.ends_with(".ubulk") || l.ends_with(".uptnl") }) { if let Ok(m) = fs::metadata(f) { if fs::remove_file(f).is_ok() { freed += m.len(); } } } continue; }
        for f in fl { if let Ok(m) = fs::metadata(f) { if fs::remove_file(f).is_ok() { freed += m.len(); if f.to_string_lossy().to_lowercase().ends_with(".uasset") { removed += 1; } } } }
    }
    (kept, removed, freed)
}
/// one-off clean-up of animation/weapon folders extracted by an older version
pub fn prune_animation_folders(cache_dir: &Path) -> (usize, usize, u64) {
    let root = cache_dir.join("Marvel").join("Content").join("Marvel").join("Characters"); let mut t = (0, 0, 0u64);
    let Ok(rd) = fs::read_dir(&root) else { return t };
    let mut heroes: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); heroes.sort();
    for h in heroes { for sub in ["Animations", "Weapons"] { let d = root.join(&h).join(format!("{h}001")).join(sub); if !d.exists() { continue; } let r = keep_only_sound_assets(&d); t.0 += r.0; t.1 += r.1; t.2 += r.2; } }
    t
}
/// True when the cache was made from the game's current container files (no game update since).
pub fn is_fresh(game_root: &str, cache: &GameCache) -> bool {
    let st = cache.read_stamp(); let c = list_containers(game_root, false);
    st.map_or(false, |s| s.get("base").map_or(false, |b| b.truthy()) && !c.is_empty() && s.get("sig").and_then(|x| x.str()) == Some(signature(&c).as_str()))
}
fn is_child_bp(b: &str) -> bool { let l = b.to_lowercase(); let (h, r) = (l.get(..7), l.get(7..)); h.map_or(false, |h| h.chars().all(|c| c.is_ascii_digit())) && matches!(r, Some("_childbp") | Some("_childactor_bp")) }
/// how many hero skins (one _ChildBP each) does the game list
pub fn expected_skins(list: &[V]) -> usize {
    let mut keys = BTreeSet::new();
    for e in list { let Some(s) = e.str() else { continue }; if !is_ext(s, &["uasset"]) { continue; } let n = norm(s); let base = n.rsplit('/').next().unwrap_or(""); if is_child_bp(&base[..base.len() - 7]) { keys.insert(key_of(s)); } }
    keys.len()
}
fn common_wanted(rel: &str, ch: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect(); let l = rel.to_lowercase();
    let in_common = (0..segs.len()).any(|i| i + 4 < segs.len() + 0 && segs[i].eq_ignore_ascii_case("common") && !segs[i + 1].is_empty() && segs[i + 2].eq_ignore_ascii_case(ch) && segs[i + 3].eq_ignore_ascii_case("skins"));
    in_common && !l.contains("/mergetexture/") && !segs.last().map_or(false, |s| s.starts_with("T_")) && is_ext(rel, &["uasset", "uexp"])
}
/// Per-skin assets kept outside the skin's own folder (Characters/Common/<kind>/<hero>/Skins/<skin>/): everything but textures. Idempotent.
pub fn ensure_common(ctx: &Ctx, ch: &str) -> R<()> {
    let (cache, emit) = (ctx.cache, ctx.emit); let Some(st) = cache.read_stamp() else { return Ok(()) };
    if !st.get("base").map_or(false, |b| b.truthy()) { return Ok(()); }
    if st.get("common").and_then(|c| c.get(ch)).map_or(false, |x| x.truthy()) { return Ok(()); }
    let containers = list_containers(&ctx.game_root, false); if Some(signature(&containers).as_str()) != st.get("sig").and_then(|x| x.str()) { return Ok(()); }
    let stage = cache.dir.parent().unwrap_or(Path::new(".")).join(format!("stagec-{ch}")); let _ = fs::remove_dir_all(&stage);
    let skins = format!("/{ch}/Skins/");
    let r = extract_pass(ctx.cli, &containers, &stage, &[skins.as_str()], emit, ctx.cancelled, &format!("Hero {ch} shared"), ctx.jobs);
    if r.cancelled { let _ = fs::remove_dir_all(&stage); return Err("Cancelled.".into()); }
    let mut fl = vec![]; walk_files(&stage, &mut fl);
    for f in fl { let rel = norm(&f.strip_prefix(&stage).unwrap().to_string_lossy()); if !common_wanted(&format!("/{rel}"), ch) { continue; } let dest = cache.dir.join(&rel); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } let _ = fs::rename(&f, &dest); }
    let _ = fs::remove_dir_all(&stage);
    let mut st2 = cache.read_stamp().unwrap_or(st); let mut c = st2.get("common").cloned().unwrap_or(V::Obj(vec![])); set(&mut c, ch, V::Bool(true)); set(&mut st2, "common", c); cache.write_stamp(&st2);
    Ok(())
}
/// Animations + Weapons of one hero's default skin (sound notifies). Idempotent.
pub fn ensure_hero(ctx: &Ctx, ch: &str) -> R<bool> {
    let fresh = ensure_hero_anims(ctx, ch)?;
    if let Err(e) = ensure_common(ctx, ch) { if e.contains("Cancelled") { return Err(e); } }
    if let Err(e) = ensure_cues(ctx) { if e.contains("Cancelled") { return Err(e); } log(ctx.emit, &format!("Weapon cues: could not be read from the game ({e})"), "warn"); }
    Ok(fresh)
}
/// 2 = every file of Cues/WeaponCue, not only Cue_Weapon_Loop_*
const CUES_VERSION: i64 = 2;
fn cue_wanted(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    segs.len() == 9 && segs[0] == "Marvel" && segs[1] == "Content" && segs[2] == "Marvel" && segs[3] == "Characters" && segs[4].len() == 4 && segs[4].bytes().all(|c| c.is_ascii_digit())
        && segs[5].len() == 7 && segs[5].bytes().all(|c| c.is_ascii_digit()) && segs[6].eq_ignore_ascii_case("Cues") && segs[7].eq_ignore_ascii_case("WeaponCue") && is_ext(rel, &["uasset", "uexp"])
}
/// The weapon cue Blueprints of every skin of every hero (a few hundred small files, read once): in a match they show the skin's weapon.
pub fn ensure_cues(ctx: &Ctx) -> R<()> {
    let (cache, emit) = (ctx.cache, ctx.emit);
    let st = match cache.read_stamp() { Some(s) if s.get("base").map_or(false, |b| b.truthy()) => s, _ => return Ok(()) };
    if matches!(st.get("cues"), Some(V::Int(i)) if *i == CUES_VERSION) { return Ok(()); }
    let containers = list_containers(&ctx.game_root, false);
    if Some(signature(&containers).as_str()) != st.get("sig").and_then(|x| x.str()) { log(emit, "Weapon cues: not read - the game files changed since the last scan (press Rescan in Skin Swap)", "warn"); return Ok(()); }
    let stage = cache.dir.parent().unwrap_or(Path::new(".")).join("stagew"); let _ = fs::remove_dir_all(&stage);
    let r = extract_pass(ctx.cli, &containers, &stage, &["/Cues/WeaponCue/"], emit, ctx.cancelled, "Weapon cues", ctx.jobs);
    if r.cancelled { let _ = fs::remove_dir_all(&stage); return Err("Cancelled.".into()); }
    let mut fl = vec![]; walk_files(&stage, &mut fl); let mut n = 0;
    for f in fl { let rel = norm(&f.strip_prefix(&stage).unwrap().to_string_lossy()); if !cue_wanted(&rel) { continue; } let dest = cache.dir.join(&rel); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } if fs::rename(&f, &dest).is_ok() { n += 1; } }
    let _ = fs::remove_dir_all(&stage);
    log(emit, &format!("Weapon cues read: {n} file(s)"), "dim");
    let mut st2 = cache.read_stamp().unwrap_or(st); set(&mut st2, "cues", V::Int(CUES_VERSION)); cache.write_stamp(&st2);
    Ok(())
}
/// The data files the game finds by a skin's id - <skin>/AnimationDataAssets/*, <skin>_AbilityResTable and the MarvelGAS plugin's <skin>_GAS_AbilityResTable - of every skin of every hero
/// (a few thousand small files, read once). Only read when Skin Swap's "Animation data files" switch is used.
const ANIMDATA_VERSION: i64 = 1;
pub fn anim_data_wanted(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect(); if !is_ext(rel, &["uasset", "uexp"]) { return false; }
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|c| c.is_ascii_digit());
    // Marvel/Content/Marvel/Characters/<4>/<7>/AnimationDataAssets/<anything>
    if segs.len() >= 8 && segs[0] == "Marvel" && segs[1] == "Content" && segs[2] == "Marvel" && segs[3] == "Characters" && digits(segs[4], 4) && digits(segs[5], 7) && segs[6].eq_ignore_ascii_case("AnimationDataAssets") { return true; }
    // Marvel/(Content | Plugins/<x>/Content)/Marvel/Characters/<4>/.../<7>_(GAS_)?AbilityResTable.(uasset|uexp)
    let head = if segs.len() > 2 && segs[1] == "Content" { 2 } else if segs.len() > 4 && segs[1] == "Plugins" && segs[3] == "Content" { 4 } else { return false };
    if segs[0] != "Marvel" || segs.len() < head + 4 || segs[head] != "Marvel" || segs[head + 1] != "Characters" || !digits(segs[head + 2], 4) { return false; }
    let leaf = segs[segs.len() - 1]; let stem = leaf.rsplit_once('.').map_or(leaf, |x| x.0);
    stem.len() > 7 && digits(&stem[..7], 7) && (stem[7..].eq_ignore_ascii_case("_AbilityResTable") || stem[7..].eq_ignore_ascii_case("_GAS_AbilityResTable"))
}
pub fn ensure_anim_data(ctx: &Ctx) -> R<usize> {
    let (cache, emit) = (ctx.cache, ctx.emit);
    let st = match cache.read_stamp() { Some(s) if s.get("base").map_or(false, |b| b.truthy()) => s, _ => return Ok(0) };
    if matches!(st.get("animdata"), Some(V::Int(i)) if *i == ANIMDATA_VERSION) { return Ok(0); }
    let containers = list_containers(&ctx.game_root, false);
    if Some(signature(&containers).as_str()) != st.get("sig").and_then(|x| x.str()) { log(emit, "Animation data files: not read - the game files changed since the last scan (press Rescan in Skin Swap)", "warn"); return Ok(0); }
    log(emit, "Reading the animation data files of every skin (walk / hit / aim sets, ability animation tables) from the game...", "");
    let stage = cache.dir.parent().unwrap_or(Path::new(".")).join("stagea"); let _ = fs::remove_dir_all(&stage);
    let r = extract_pass(ctx.cli, &containers, &stage, &["/AnimationDataAssets/", "_AbilityResTable"], emit, ctx.cancelled, "Animation data", ctx.jobs);
    if r.cancelled { let _ = fs::remove_dir_all(&stage); return Err("Cancelled.".into()); }
    let mut fl = vec![]; walk_files(&stage, &mut fl); let mut n = 0;
    for f in fl { let rel = norm(&f.strip_prefix(&stage).unwrap().to_string_lossy()); if !anim_data_wanted(&rel) { continue; } let dest = cache.dir.join(&rel); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } if fs::rename(&f, &dest).is_ok() && rel.to_ascii_lowercase().ends_with(".uasset") { n += 1; } }
    let _ = fs::remove_dir_all(&stage);
    log(emit, &format!("Animation data files read: {n} asset(s)"), "dim");
    let mut st2 = cache.read_stamp().unwrap_or(st); set(&mut st2, "animdata", V::Int(ANIMDATA_VERSION)); cache.write_stamp(&st2);
    Ok(n)
}
/// Animations + Weapons (sound notifies) of another skin's own folder - the costume whose sounds a swap uses can have animations of its own (Lady Loki: 1016502). Idempotent, once per game version.
pub fn skin_filters(c: &str, skin: &str) -> Vec<String> { vec![format!("/Characters/{c}/{c}{skin}/Animations/"), format!("/Characters/{c}/{c}{skin}/Weapons/")] }
pub fn ensure_skin_anims(ctx: &Ctx, ch: &str, skin: &str) -> R<bool> {
    let (cache, emit) = (ctx.cache, ctx.emit); let key = format!("{ch}{skin}");
    let mut st = match cache.read_stamp() { Some(s) if s.get("base").map_or(false, |b| b.truthy()) => s, _ => return Ok(false) };
    if st.get("skinanims").and_then(|h| h.get(&key)).map_or(false, |x| x.truthy()) { return Ok(false); }
    let containers = list_containers(&ctx.game_root, false);
    if Some(signature(&containers).as_str()) != st.get("sig").and_then(|x| x.str()) { return Err("The game files changed since the last scan. Press Rescan.".into()); }
    log(emit, &format!("Reading the animations of skin {key} (its own sound data) from the game..."), "");
    let t0 = std::time::Instant::now();
    let stage = cache.dir.parent().unwrap_or(Path::new(".")).join(format!("stage-{key}")); let _ = fs::remove_dir_all(&stage);
    let hf = skin_filters(ch, skin); let hr: Vec<&str> = hf.iter().map(|s| s.as_str()).collect();
    let r = extract_pass(ctx.cli, &containers, &stage, &hr, emit, ctx.cancelled, &format!("Skin {key}"), ctx.jobs);
    if r.cancelled { let _ = fs::remove_dir_all(&stage); return Err("Cancelled.".into()); }
    if r.failed.len() == containers.len() { return Err(format!("rivals-cli could not read any game container: {}", r.failed[0].1)); }
    let k = keep_only_sound_assets(&stage);
    let mut fl = vec![]; walk_files(&stage, &mut fl);
    for f in fl { let dest = cache.dir.join(f.strip_prefix(&stage).unwrap()); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } let _ = fs::rename(&f, &dest); }
    let _ = fs::remove_dir_all(&stage);
    log(emit, &format!("Skin {key}: {} animation/weapon file(s) read in {}s - kept the {} with sounds", r.extracted, to_fixed(t0.elapsed().as_millis() as f64 / 1000.0, 1), k.0), "dim");
    let mut h = st.get("skinanims").cloned().unwrap_or(V::Obj(vec![])); set(&mut h, &key, V::Bool(true)); set(&mut st, "skinanims", h); cache.write_stamp(&st);
    Ok(true)
}
pub fn ensure_hero_anims(ctx: &Ctx, ch: &str) -> R<bool> {
    let (cache, emit) = (ctx.cache, ctx.emit);
    let mut st = match cache.read_stamp() { Some(s) if s.get("base").map_or(false, |b| b.truthy()) => s, _ => return Err("Scan the game first.".into()) };
    if st.get("heroes").and_then(|h| h.get(ch)).map_or(false, |x| x.truthy()) { return Ok(false); }
    let containers = list_containers(&ctx.game_root, false);
    if Some(signature(&containers).as_str()) != st.get("sig").and_then(|x| x.str()) { return Err("The game files changed since the last scan. Press Rescan.".into()); }
    log(emit, &format!("Reading hero {ch}'s animations and weapons (sound data) from the game..."), "");
    let t0 = std::time::Instant::now();
    let stage = cache.dir.parent().unwrap_or(Path::new(".")).join(format!("stage-{ch}")); let _ = fs::remove_dir_all(&stage);
    let hf = hero_filters(ch); let hr: Vec<&str> = hf.iter().map(|s| s.as_str()).collect();
    let r = extract_pass(ctx.cli, &containers, &stage, &hr, emit, ctx.cancelled, &format!("Hero {ch}"), ctx.jobs);
    if r.cancelled { let _ = fs::remove_dir_all(&stage); return Err("Cancelled.".into()); }
    if r.failed.len() == containers.len() { return Err(format!("rivals-cli could not read any game container: {}", r.failed[0].1)); }
    if !r.errors.is_empty() { log(emit, &format!("{} animation package(s) failed to convert, for example: {}", r.errors.len(), r.errors[0]), "warn"); }
    let k = keep_only_sound_assets(&stage);
    let mut fl = vec![]; walk_files(&stage, &mut fl);
    for f in fl { let dest = cache.dir.join(f.strip_prefix(&stage).unwrap()); if let Some(d) = dest.parent() { let _ = fs::create_dir_all(d); } let _ = fs::rename(&f, &dest); }
    let _ = fs::remove_dir_all(&stage);
    log(emit, &format!("Hero {ch}: {} animation/weapon file(s) read in {}s - kept the {} with sounds ({} MB not stored)", r.extracted, to_fixed(t0.elapsed().as_millis() as f64 / 1000.0, 1), k.0, to_fixed(k.2 as f64 / 1048576.0, 0)), if r.extracted > 0 { "ok" } else { "warn" });
    let mut h = st.get("heroes").cloned().unwrap_or(V::Obj(vec![])); set(&mut h, ch, V::Bool(true)); set(&mut st, "heroes", h); cache.write_stamp(&st);
    Ok(true)
}

#[cfg(test)]
mod anim_data_tests {
    use super::anim_data_wanted;
    #[test]
    fn animation_data_files_are_picked_like_the_js_side() {
        for r in ["Marvel/Content/Marvel/Characters/1016/1016502/AnimationDataAssets/1016502_HeroStateAnimData.uasset", "Marvel/Content/Marvel/Characters/1016/1016502/AnimationDataAssets/1016502_HeroStateAnimData.uexp",
            "Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTable.uasset", "Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016001/1016502_GAS_AbilityResTable.uexp", "Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016502/1016502_GAS_AbilityResTable.uasset"] { assert!(anim_data_wanted(r), "{r}"); }
        for r in ["Marvel/Content/Marvel/Characters/1016/1016502/Animations/1016502_AS_Walk.uasset", "Marvel/Content/Marvel/Characters/Common/AnimationDataAssets/x.uasset", "Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTable.ubulk",
            "Marvel/Content/Marvel/Characters/1016/1016502/1016502_AbilityResTableX.uasset", "Marvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable.uasset", "Marvel/Plugins/MarvelGAS/Content/Marvel/Characters/1016/1016502/1016502_GAS_SoundTable.uasset"] { assert!(!anim_data_wanted(r), "{r}"); }
    }
}
