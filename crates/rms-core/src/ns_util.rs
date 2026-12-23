//! Small No Shake helpers: skin names, Skin Swap mod detection, the sound choice record, overlap pruning, ability names.
//! Ported from features/noshake/{skinnames,swapdetect,overlap,abilitynames}.js and the helpers of montage.js.
use crate::json::{self, V};
use crate::plan::Plan;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub fn dur(ms: u128) -> String { let t = ms as f64 / 1000.0; if t < 60.0 { format!("{:.1}s", t) } else { format!("{}m {}s", (t / 60.0).floor() as u64, (t % 60.0).round() as u64) } }
fn norm(s: &str) -> String { s.replace('\\', "/") }

// ---- skin names
/// text of the ids list (markdown table or the bundled tab list) -> '1045501' -> 'Retro X-Uniform'
pub fn parse_skin_names(text: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in text.lines() {
        let cells: Vec<String> = line.split(|c| c == '\t' || c == '|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        for i in 0..cells.len().saturating_sub(1) {
            let id = &cells[i]; let nx = &cells[i + 1];
            if id.len() == 7 && id.bytes().all(|b| b.is_ascii_digit()) && !nx.bytes().all(|b| b.is_ascii_digit()) && !m.contains_key(id) { m.insert(id.clone(), crate::app_noimpact::pretty(nx)); }
        }
    }
    m
}
pub fn load_skin_names(files: &[PathBuf]) -> HashMap<String, String> {
    for f in files { if let Ok(t) = fs::read_to_string(f) { let m = parse_skin_names(&t); if m.len() > 50 { return m; } } }
    HashMap::new()
}
/// 'Retro X-Uniform' for hero 1045 + skin 501; the default skin is 'Default'; unknown -> 'skin 501'
pub fn skin_label(names: &HashMap<String, String>, ch: &str, skin: &str) -> String {
    if skin == "001" { return "Default".into(); }
    names.get(&format!("{ch}{skin}")).cloned().filter(|x| !x.is_empty()).unwrap_or_else(|| format!("skin {skin}"))
}

// ---- Skin Swap's sound choice
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SwapSfx { pub ch: String, pub sfx: String, pub target: String, pub name: String, pub detected: bool, pub both: bool }
fn d3(v: Option<&V>) -> Option<String> { let s = match v? { V::Str(s) => s.clone(), V::Int(i) => i.to_string(), _ => return None }; if s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()) { Some(s) } else { None } }
pub fn read_swap_sfx(file: &Path) -> Vec<SwapSfx> {
    let Ok(t) = fs::read_to_string(file) else { return vec![] }; let Ok(j) = json::parse(&t) else { return vec![] };
    let Some(V::Arr(es)) = j.get("entries") else { return vec![] };
    es.iter().filter_map(|e| { let c = e.get("char").and_then(|x| x.str())?; if c.len() != 4 || !c.bytes().all(|b| b.is_ascii_digit()) { return None; }
        Some(SwapSfx { ch: c.into(), sfx: d3(e.get("sfx"))?, target: d3(e.get("target"))?, name: e.get("name").and_then(|x| x.str()).unwrap_or("").into(), detected: false, both: matches!(e.get("both"), Some(V::Bool(true))) }) }).collect()
}
/// sound skin recorded for a swap that changes no sounds (built with the default sounds): it still counts as that hero's newest swap, but the montages carry nothing for it
pub const NO_SFX: &str = "000";
/// What No Shake's montages carry: with several recorded swaps of one hero (the file lists them oldest first) the newest swap decides - so deleting it brings the one before it back.
/// A newest swap built with "keep both skins' sounds" is the exception: then all of the hero's swaps are carried together.
pub fn newest_choice(all: Vec<SwapSfx>) -> Vec<SwapSfx> {
    let mut heroes: Vec<String> = vec![]; for e in &all { if !heroes.contains(&e.ch) { heroes.push(e.ch.clone()); } }
    let mut out = vec![];
    for h in heroes {
        let of: Vec<&SwapSfx> = all.iter().filter(|e| e.ch == h).collect(); let Some(last) = of.last() else { continue };
        if last.both { out.extend(of.iter().filter(|e| e.sfx != NO_SFX).map(|e| (*e).clone())); } else if last.sfx != NO_SFX { out.push((*last).clone()); }
    }
    out
}
pub enum Rec<'a> { Set(&'a SwapSfx), Clear(&'a str), RemoveName(&'a str), SetKeep(&'a SwapSfx), ClearTarget(&'a str, &'a str) }
/// one entry per hero (the newest build wins); Clear / RemoveName drop entries.
/// SetKeep / ClearTarget ("keep both skins' sounds"): one entry per hero AND replaced skin, so the default's and another skin's sound choice are both kept
fn entry_v(s: &SwapSfx) -> V { let mut o = vec![("char", V::s(&s.ch)), ("sfx", V::s(&s.sfx)), ("target", V::s(&s.target)), ("name", V::s(&s.name)), ("at", V::s(&iso_now()))]; if s.both { o.push(("both", V::Bool(true))); } V::obj_of(o) }
pub fn record_swap_sfx(file: &Path, r: Rec) {
    let mut es: Vec<V> = match fs::read_to_string(file).ok().and_then(|t| json::parse(&t).ok()) { Some(j) => match j.get("entries") { Some(V::Arr(a)) => a.clone(), _ => vec![] }, None => vec![] };
    match r {
        Rec::RemoveName(n) => es.retain(|e| e.get("name").and_then(|x| x.str()) != Some(n)),
        Rec::Clear(c) => es.retain(|e| e.get("char").and_then(|x| x.str()) != Some(c)),
        Rec::Set(s) => { es.retain(|e| e.get("char").and_then(|x| x.str()) != Some(s.ch.as_str())); es.push(entry_v(s)); }
        Rec::SetKeep(s) => { es.retain(|e| !(e.get("char").and_then(|x| x.str()) == Some(s.ch.as_str()) && e.get("target").and_then(|x| x.str()) == Some(s.target.as_str())) && e.get("name").and_then(|x| x.str()) != Some(s.name.as_str())); es.push(entry_v(s)); }
        Rec::ClearTarget(c, t) => es.retain(|e| !(e.get("char").and_then(|x| x.str()) == Some(c) && e.get("target").and_then(|x| x.str()) == Some(t))),
    }
    if let Some(d) = file.parent() { let _ = fs::create_dir_all(d); }
    let _ = fs::write(file, V::obj_of(vec![("entries", V::Arr(es))]).pretty());
}
pub fn iso_now() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64; let (days, s) = (d.div_euclid(86400), d.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let dd = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 }; let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}.000Z", s / 3600, s % 3600 / 60, s % 60)
}
/// sha1 of the choice (heroes in order): changes when a hero's sound choice does
pub fn sig_of(entries: &[SwapSfx]) -> String {
    let mut v: Vec<&SwapSfx> = entries.iter().collect(); v.sort_by(|a, b| a.ch.cmp(&b.ch).then_with(|| a.target.cmp(&b.target)));
    let j = V::Arr(v.iter().map(|e| V::strs(&[e.ch.as_str(), e.sfx.as_str(), e.target.as_str()])).collect());
    crate::sha1::sha1_hex(j.dump().as_bytes())
}
fn alnum(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase() }
/// the hero a mod name starts with once a prefix of the user's own is left out: the longest hero name the name ends with
pub fn hero_of(by_name: &HashMap<String, String>, text: &str) -> String {
    let t = alnum(text); if let Some(h) = by_name.get(&t) { return h.clone(); }
    let mut best = String::new(); for k in by_name.keys() { if k.len() > best.len() && t.ends_with(k.as_str()) { best = k.clone(); } }
    by_name.get(&best).cloned().unwrap_or_default()
}
/// ^!*(.+?)_(\d{3})(?:_on_(\d{3}))?_\d+_P$ (case-insensitive) -> (hero text, sfx, target)
pub fn swap_name(name: &str) -> Option<(String, String, String)> {
    let n = name.trim_start_matches('!'); let core = n.strip_suffix("_P").or_else(|| n.strip_suffix("_p"))?;
    let i = core.rfind('_')?; let digits = &core[i + 1..]; if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let rest = &core[..i]; let d3 = |s: Option<&str>| s.map_or(false, |s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()));
    let l = rest.len();
    if l > 11 { if let (Some(tail), Some(r2)) = (rest.get(l - 7..), rest.get(..l - 7)) {
        if tail.get(..4).map_or(false, |t| t.eq_ignore_ascii_case("_on_")) && d3(tail.get(4..)) { let m = r2.len();
            if m > 4 { if let (Some(h), Some(sf)) = (r2.get(..m - 4), r2.get(m - 4..)) { if sf.starts_with('_') && d3(sf.get(1..)) && !h.is_empty() { return Some((h.to_string(), sf[1..].to_string(), tail[4..].to_string())); } } } } } }
    if l > 4 { if let (Some(h), Some(sf)) = (rest.get(..l - 4), rest.get(l - 4..)) { if sf.starts_with('_') && d3(sf.get(1..)) && !h.is_empty() { return Some((h.to_string(), sf[1..].to_string(), String::new())); } } }
    None
}
/// Skin Swap mods found by name: one entry per hero (the first mod found); heroes = id -> name
pub fn detect_swap_mods(mod_names: &[String], heroes: &HashMap<String, String>) -> Vec<SwapSfx> {
    let by_name: HashMap<String, String> = heroes.iter().map(|(id, n)| (alnum(n), id.clone())).collect();
    let mut out: Vec<SwapSfx> = vec![];
    for raw in mod_names { let name = if raw.to_lowercase().ends_with(".pak") { raw[..raw.len() - 4].to_string() } else { raw.clone() };
        let Some((h, sfx, tgt)) = swap_name(&name) else { continue }; let ch = hero_of(&by_name, &h);
        if ch.is_empty() || out.iter().any(|e| e.ch == ch) { continue; }
        out.push(SwapSfx { ch, sfx, target: if tgt.is_empty() { "001".into() } else { tgt }, name, detected: true, both: false });
    }
    out
}
/// recorded entries first; a hero without one takes the detected entry
pub fn merge_swap_sfx(rec: &[SwapSfx], det: &[SwapSfx]) -> Vec<SwapSfx> {
    let have: HashSet<&str> = rec.iter().map(|e| e.ch.as_str()).collect();
    let mut v = rec.to_vec(); v.extend(det.iter().filter(|e| !have.contains(e.ch.as_str())).cloned()); v
}

// ---- No Shake wins over Skin Swap
pub fn key_from_file(f: &str) -> Option<String> {
    let mut n = norm(f); for e in [".uasset", ".uexp", ".umap", ".ubulk", ".uptnl"] { if n.to_lowercase().ends_with(e) { n.truncate(n.len() - e.len()); break; } }
    let l = n.to_lowercase(); let at = ["marvel/content/", "marvel/plugins/"].iter().filter_map(|p| l.find(p)).min()?; Some(l[at..].to_string())
}
fn walk(d: &Path, o: &mut Vec<PathBuf>) { let Ok(rd) = fs::read_dir(d) else { return }; let mut es: Vec<_> = rd.flatten().collect(); es.sort_by_key(|e| e.file_name()); for e in es { let p = e.path(); if p.is_dir() { walk(&p, o) } else { o.push(p) } } }
pub fn walk_files(d: &Path) -> Vec<PathBuf> { let mut o = vec![]; walk(d, &mut o); o }
fn remove_empty_dirs(d: &Path, root: &Path) { if let Ok(rd) = fs::read_dir(d) { for e in rd.flatten() { if e.path().is_dir() { remove_empty_dirs(&e.path(), root); } } } if d != root && fs::read_dir(d).map(|mut r| r.next().is_none()).unwrap_or(false) { let _ = fs::remove_dir(d); } }
/// removes from a loose output the packages a No Shake mod also holds. -> (removed keys, files removed)
pub fn prune_overlap(out_dir: &Path, keys: &HashSet<String>) -> (Vec<String>, usize) {
    if keys.is_empty() { return (vec![], 0); } let mut hit: HashSet<String> = HashSet::new(); let mut files = 0;
    for f in walk_files(out_dir) { if let Some(k) = key_from_file(&f.to_string_lossy()) { if keys.contains(&k) && fs::remove_file(&f).is_ok() { files += 1; hit.insert(k); } } }
    let mut v: Vec<String> = hit.into_iter().collect(); v.sort(); remove_empty_dirs(out_dir, out_dir); (v, files)
}
pub fn read_manifest(file: &Path) -> Vec<String> { fs::read_to_string(file).ok().and_then(|t| json::parse(&t).ok()).and_then(|j| match j.get("keys") { Some(V::Arr(a)) => Some(a.iter().filter_map(|x| x.str().map(String::from)).collect()), _ => None }).unwrap_or_default() }

// ---- ability names (the game's own string tables)
pub fn table_path(h: &str) -> String { format!("Marvel/Content/Marvel/Data/StringTable/Hero_ST/{h}/604_Ability_{h}_ST.uasset") }
/// text of `asset dump` -> id -> name (the first name found for an id wins)
pub fn parse_names(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for l in text.lines() {
        let t = l.trim(); let Some(eq) = t.find('=') else { continue }; let (lhs, rhs) = (t[..eq].trim(), t[eq + 1..].trim());
        let Some(tail) = lhs.strip_suffix("_TName") else { continue };
        let id = if let Some(r) = tail.strip_prefix("MarvelAbilityTable_") { r } else if tail.len() > 17 && tail.as_bytes()[..4].iter().all(|b| b.is_ascii_digit()) && tail[4..].starts_with("_AbilityTable_") { &tail[18..] } else { continue };
        if id.len() < 5 || id.len() > 8 || !id.bytes().all(|b| b.is_ascii_digit()) { continue; }
        if !(rhs.len() >= 2 && rhs.starts_with('"') && rhs.ends_with('"')) { continue; } let v = &rhs[1..rhs.len() - 1];
        if !v.is_empty() && !out.contains_key(id) { out.insert(id.to_string(), v.to_string()); }
    }
    out
}
pub fn english() -> HashMap<String, String> {
    let mut o = HashMap::new(); let j = json::parse(include_str!("../../../app/features/noshake/data/ability-names-en.json")).unwrap_or_default();
    for (k, v) in j.obj() { if let Some(s) = v.str() { let s = s.trim(); if (5..=8).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() { o.insert(k.clone(), s.to_string()); } } }
    o
}
pub fn pick(map: &HashMap<String, String>, id: &str) -> String { if let Some(v) = map.get(id) { return v.clone(); } if id.len() > 6 { if let Some(v) = map.get(&id[..6]) { return v.clone(); } } String::new() }
/// puts the names on the plan's abilities: label (English > existing guess > game text) and name_zh (the game's text, always)
pub fn apply_names(plan: &mut Plan, names: &HashMap<String, String>, en: &HashMap<String, String>) -> usize {
    let mut n = 0;
    for h in &mut plan.heroes { for a in &mut h.abilities {
        if !(5..=8).contains(&a.dir_id.len()) || !a.dir_id.bytes().all(|b| b.is_ascii_digit()) { continue; }
        let zh = pick(names, &a.dir_id); let e = pick(en, &a.dir_id);
        if !zh.is_empty() { a.name_zh = zh.clone(); }
        if !e.is_empty() { a.label = e; a.named = true; n += 1; } else if a.label.is_empty() && !zh.is_empty() { a.label = zh; a.named = true; n += 1; } else if !a.label.is_empty() { n += 1; }
    } }
    n
}
