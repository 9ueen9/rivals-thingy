//! Weapon sweep: what the game has, per hero, around the weapon in hand. Same text as lib/weaponsweep.js (tests/cue_golden.rs holds them equal).
//! rivals-cli lists every cue / weapon package of the game (asset list game --filter /Cues/ and /Weapons/), the weapon cue files read into the cache add who builds on whom.
//! Written once per game version to MRSwapperData/weapon-sweep.txt, so it can be looked at (or sent) without testing hero by hero.
use crate::cli::Cli;
use crate::cuecopy::{key_of_cue, list_cues};
use crate::extract::GameCache;
use crate::json::V;
use crate::pkg::Pkg;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub const SWEEP_VERSION: i64 = 2;
const GAME: &str = "/Game/Marvel/Characters/";

/// a package of a hero's skin folder: (hero, skin, what follows the skin folder, without the extension)
pub fn entries(list: &[String]) -> Vec<(String, String, String)> {
    let mut seen: HashSet<String> = HashSet::new(); let mut out = vec![];
    for p in list {
        let mut p = p.replace('\\', "/");
        for e in [".uasset", ".uexp", ".ubulk", ".umap"] { if p.len() >= e.len() && p.is_char_boundary(p.len() - e.len()) && p[p.len() - e.len()..].eq_ignore_ascii_case(e) { p.truncate(p.len() - e.len()); break; } }
        let Some((hero, h2, skin, rest)) = split(&p) else { continue };
        if hero != h2 { continue; }
        if seen.insert(format!("{hero}/{skin}/{rest}")) { out.push((hero, skin, rest)); }
    }
    out
}
/// the first "/Characters/dddd/dddddddd/<rest>" in the path (hero, hero again, skin, rest)
fn split(p: &str) -> Option<(String, String, String, String)> {
    let key = "/Characters/"; let mut from = 0;
    while let Some(i) = p[from..].find(key) {
        let s = &p[from + i + key.len()..]; let b = s.as_bytes();
        if b.len() > 13 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'/' && b[5..12].iter().all(u8::is_ascii_digit) && b[12] == b'/' && s.is_char_boundary(13) && !s[13..].is_empty() && !s[13..].contains('\n') {
            return Some((s[..4].to_string(), s[5..9].to_string(), s[9..12].to_string(), s[13..].to_string()));
        }
        from += i + 1;
    }
    None
}

struct Chain { skin: String, stem: String, parent: Option<usize>, same: bool, lp: bool, error: Option<String> }
/// who builds on whom among the weapon cue files of one hero (read from the extracted files)
fn chains(vanilla: &Path, hero: &str) -> Vec<Chain> {
    let root = vanilla.join("Marvel").join("Content").join("Marvel").join("Characters").join(hero);
    let Ok(rd) = std::fs::read_dir(&root) else { return vec![] };
    let mut skins: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|x| x.len() == 7 && x.bytes().all(|b| b.is_ascii_digit()) && x.starts_with(hero)).map(|x| x[4..].to_string()).collect(); skins.sort();
    let mut files = vec![]; let mut all: Vec<Chain> = vec![];
    for s in &skins { for c in list_cues(vanilla, hero, s) { all.push(Chain { skin: s.clone(), stem: c.stem, parent: None, same: false, lp: false, error: None }); files.push(c.file); } }
    let pkg_of = |c: &Chain| format!("{GAME}{hero}/{hero}{}/Cues/WeaponCue/{}", c.skin, c.stem);
    let by_pkg: std::collections::HashMap<String, usize> = all.iter().enumerate().map(|(i, c)| (pkg_of(c), i)).collect();
    for i in 0..all.len() {
        let names = match std::fs::read(&files[i]).map_err(|e| e.to_string()).and_then(Pkg::parse_bytes) { Ok(p) => p.names, Err(e) => { all[i].error = Some(e); continue } };
        let me = pkg_of(&all[i]);
        for n in &names { if *n != me { if let Some(&j) = by_pkg.get(n) { all[i].parent = Some(j); break; } } }
        all[i].same = all[i].parent.map_or(false, |j| all[j].stem == all[i].stem);
    }
    for i in 0..all.len() {
        let mut seen: HashSet<usize> = HashSet::new(); seen.insert(i); let mut p = all[i].parent;
        while let Some(j) = p { if !seen.insert(j) { all[i].lp = true; break; } p = all[j].parent; }
    }
    all
}

#[derive(Default)]
struct Hero { folders: BTreeMap<String, usize>, skins: BTreeMap<String, BTreeMap<String, Vec<String>>>, weapons: BTreeMap<String, usize> }
fn folders_text(h: &Hero) -> String { h.folders.iter().map(|(f, n)| format!("{f} {n}")).collect::<Vec<_>>().join(", ") }

/// the report text. cues / weapons: the package lists from rivals-cli; vanilla: the cache folder with the weapon cue files (None = not looked at)
pub fn build(cues: &[String], weapons: &[String], vanilla: Option<&Path>, version: &str) -> String {
    let mut heroes: BTreeMap<String, Hero> = BTreeMap::new();
    for (hero, skin, rest) in entries(cues) {
        let Some(r) = rest.strip_prefix("Cues/") else { continue }; let Some(i) = r.rfind('/') else { continue }; if i == 0 || i + 1 >= r.len() { continue; }
        let (folder, name) = (&r[..i], &r[i + 1..]); let h = heroes.entry(hero).or_default();
        *h.folders.entry(folder.to_string()).or_insert(0) += 1; h.skins.entry(skin).or_default().entry(folder.to_string()).or_default().push(name.to_string());
    }
    for (hero, skin, rest) in entries(weapons) { if rest.len() >= 8 && rest.is_char_boundary(8) && rest[..8].eq_ignore_ascii_case("Weapons/") { *heroes.entry(hero).or_default().weapons.entry(skin).or_insert(0) += 1; } }
    let with_w: Vec<&String> = heroes.iter().filter(|(_, h)| h.folders.contains_key("WeaponCue")).map(|(k, _)| k).collect();
    let without: Vec<&String> = heroes.iter().filter(|(_, h)| !h.folders.contains_key("WeaponCue")).map(|(k, _)| k).collect();
    let mut l: Vec<String> = vec![];
    l.push(format!("Rivals Mods Suite weapon sweep{}", if version.is_empty() { String::new() } else { format!(" ({version})") }));
    l.push(format!("Heroes with cue packages in the game: {}; with Cues/WeaponCue: {}", heroes.len(), with_w.len()));
    l.push(format!("Heroes without Cues/WeaponCue (the weapon cue step has nothing to copy for them): {}", if without.is_empty() { "none".to_string() } else { without.iter().map(|h| { let t = folders_text(&heroes[*h]); format!("{h} ({})", if t.is_empty() { "no cues".to_string() } else { t }) }).collect::<Vec<_>>().join(", ") }));
    let mut flagged = 0;
    for (h, d) in &heroes {
        let mut l2: Vec<String> = vec![];
        l2.push(format!("Cue folders: {}", folders_text(d)));
        if !d.weapons.is_empty() { l2.push(format!("Weapons folder: {} package(s) in skin(s) {}", d.weapons.values().sum::<usize>(), d.weapons.keys().cloned().collect::<Vec<_>>().join(", "))); }
        let wc: Vec<&String> = d.skins.iter().filter(|(_, f)| f.contains_key("WeaponCue")).map(|(s, _)| s).collect();
        if !wc.is_empty() {
            l2.push("WeaponCue per skin:".to_string());
            for s in &wc { let mut v = d.skins[*s]["WeaponCue"].clone(); v.sort(); l2.push(format!("  {s}: {}", v.join(", "))); }
            let keys = |s: &str| -> Vec<String> { let mut o: Vec<String> = vec![]; for x in d.skins.get(s).and_then(|f| f.get("WeaponCue")).map(|v| v.as_slice()).unwrap_or(&[]) { let k = key_of_cue(x, h); if !o.contains(&k) { o.push(k); } } o };
            let base = keys("001");
            if base.is_empty() { l2.push("  ! skin 001 has no weapon cue of its own: a swap onto the default skin changes nothing here".to_string()); }
            for s in &wc { if s.as_str() == "001" || base.is_empty() { continue; } let miss: Vec<String> = keys(s).into_iter().filter(|k| !base.contains(k)).collect(); if !miss.is_empty() { l2.push(format!("  ! skin {s}: no counterpart in skin 001 for {}", miss.join(", "))); } }
            if let Some(v) = vanilla {
                let ch = chains(v, h);
                if !ch.is_empty() {
                    l2.push("Builds on (read from the game files):".to_string());
                    for c in &ch {
                        let tail = if let Some(e) = &c.error { format!("! could not be read: {e}") } else if let Some(j) = c.parent { format!("-> {} {}{}{}", ch[j].skin, ch[j].stem, if c.same { "  ! same short name as the cue it builds on" } else { "" }, if c.lp { "  ! builds on itself" } else { "" }) } else { "(no parent cue)".to_string() };
                        l2.push(format!("  {} {} {}", c.skin, c.stem, tail));
                    }
                    let lost: Vec<&str> = wc.iter().filter(|s| !ch.iter().any(|c| &c.skin == **s)).map(|s| s.as_str()).collect(); if !lost.is_empty() { l2.push(format!("  (not read: skin(s) {})", lost.join(", "))); }
                } else { l2.push("Builds on: weapon cue files not read yet".to_string()); }
            }
        }
        let mut other: Vec<String> = vec![];                                    // cue folders named like a weapon that the weapon cue step does not touch
        for (s, fs) in &d.skins { for (f, stems) in fs { if f != "WeaponCue" && f.to_lowercase().contains("weapon") { let mut v = stems.clone(); v.sort(); other.push(format!("  {f} (skin {s}): {}", v.join(", "))); } } }
        if !other.is_empty() { l2.push("Other cue folders with \"weapon\" in the name (not copied by the weapon cue step):".to_string()); l2.extend(other); }
        if l2.iter().any(|x| x.contains('!')) { flagged += 1; }
        l.push(String::new()); l.push(format!("== Hero {h} ==")); l.extend(l2);
    }
    l.push(String::new()); l.push(format!("Flagged heroes (a line with \"!\"): {flagged}"));
    l.join("\n") + "\n"
}

fn list(cli: &Cli, filter: &str) -> Result<Vec<String>, String> {
    let r = cli.run(&["asset", "list", "game", "--filter", filter], true);
    match r.docs.iter().find(|d| matches!(d, V::Arr(_))) { Some(V::Arr(a)) => Ok(a.iter().filter_map(|x| x.str().map(String::from)).collect()), _ => Err(format!("rivals-cli returned no list for {filter}: {}", if !r.error.is_empty() { r.error.clone() } else { "no result".to_string() })) }
}
/// ask rivals-cli for the packages and write the report. -> the file, or "" when the game listed nothing
pub fn write(cli: &Cli, vanilla: &Path, file: &Path, version: &str) -> Result<String, String> {
    let cues = list(cli, "/Cues/")?; if cues.is_empty() { return Ok(String::new()); }
    let weapons = list(cli, "/Weapons/")?;
    if let Some(d) = file.parent() { let _ = std::fs::create_dir_all(d); }
    std::fs::write(file, build(&cues, &weapons, Some(vanilla), version)).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file.to_string_lossy().to_string())
}
/// once per game version (the cache stamp remembers it): write MRSwapperData/weapon-sweep.txt next to the cache. -> the file when it was written now, else ""
pub fn ensure(cli: &Cli, cache: &GameCache, version: &str, log: &mut dyn FnMut(&str, &str)) -> Result<String, String> {
    let st = match cache.read_stamp() { Some(s) if s.get("cues").map_or(false, |x| x.truthy()) => s, _ => return Ok(String::new()) };       // the weapon cue files are read first
    let file = cache.dir.parent().unwrap_or(Path::new(".")).join("weapon-sweep.txt");
    if matches!(st.get("sweep"), Some(V::Int(i)) if *i == SWEEP_VERSION) && file.exists() { return Ok(String::new()); }
    let f = write(cli, &cache.dir, &file, version)?; if f.is_empty() { return Ok(f); }
    let mut st2 = cache.read_stamp().unwrap_or(st);
    if let V::Obj(m) = &mut st2 { if let Some(e) = m.iter_mut().find(|(a, _)| a == "sweep") { e.1 = V::Int(SWEEP_VERSION) } else { m.push(("sweep".to_string(), V::Int(SWEEP_VERSION))) } }
    cache.write_stamp(&st2);
    log(&format!("Weapon sweep: the game's cue and weapon files are listed in {f}"), "dim");
    Ok(f)
}
