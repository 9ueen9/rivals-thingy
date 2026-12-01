//! No Impact, ported from app/features/noimpact/{plan,edit}.js and the pure parts of app/lib/install.js:
//! which Niagara systems the game ships, which of them the list shows, how a selection becomes `asset sweep` calls,
//! and how `mods overrides` output reads back as the edit page's rows. Checked against the JavaScript by tests/ni_golden.rs.
use crate::edit;
use crate::plan::locale_cmp;
use std::collections::{HashMap, HashSet};

pub fn norm(p: &str) -> String { p.replace('\\', "/") }
fn ends_ci(s: &str, suf: &str) -> bool { s.len() >= suf.len() && s.as_bytes()[s.len() - suf.len()..].eq_ignore_ascii_case(suf.as_bytes()) }
fn starts_ci(s: &str, pre: &str) -> bool { s.len() >= pre.len() && s.as_bytes()[..pre.len()].eq_ignore_ascii_case(pre.as_bytes()) }
fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || from >= h.len() || n.len() > h.len() { return None; }
    h[from..].windows(n.len()).position(|w| w.eq_ignore_ascii_case(n)).map(|i| i + from)
}
fn digits(s: &str) -> usize { s.bytes().take_while(u8::is_ascii_digit).count() }
fn strip_ext(s: &str, exts: &[&str]) -> String { for e in exts { if ends_ci(s, e) { return s[..s.len() - e.len()].to_string(); } } s.to_string() }

/// identity of a package: path without extension, lower case
pub fn key_of(p: &str) -> String { strip_ext(&norm(p), &[".uasset", ".uexp", ".umap", ".ubulk"]).to_lowercase() }
pub fn base_name(p: &str) -> String { let n = norm(p); strip_ext(n.rsplit('/').next().unwrap_or(""), &[".uasset", ".uexp", ".umap"]) }
pub fn with_ext(p: &str) -> String { if ends_ci(p, ".uasset") { norm(p) } else { norm(p) + ".uasset" } }
pub fn is_system_name(p: &str) -> bool { starts_ci(&base_name(p), "NS_") }
/// /Characters/<4 digits>(/|end)
pub fn hero_of(p: &str) -> Option<String> {
    let s = norm(p); let mut from = 0;
    while let Some(i) = find_ci(&s, "/characters/", from) {
        from = i + 1; let r = &s[i + 12..];
        if digits(r) >= 4 && (r.len() == 4 || r.as_bytes()[4] == b'/') { return Some(r[..4].to_string()); }
    }
    None
}

pub const DEFAULT_NON_ABILITY: [&str; 6] = ["MVP", "Chronovium", "Lobby", "Emote", "Activity", "GameMode"];
/// lower-case words: "LobbyShow_01" -> ["lobby","show","01"]
pub fn words(s: &str) -> Vec<String> {
    let mut sp = String::new(); let mut prev: Option<char> = None;
    for c in norm(s).chars() { if let Some(p) = prev { if (p.is_ascii_lowercase() || p.is_ascii_digit()) && c.is_ascii_uppercase() { sp.push(' '); } } sp.push(c); prev = Some(c); }
    sp.to_lowercase().split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|w| !w.is_empty()).map(String::from).collect()
}
fn has_words(hay: &[String], needle: &[String]) -> bool {
    if needle.is_empty() { return false; }
    (0..=hay.len().saturating_sub(needle.len())).any(|i| i + needle.len() <= hay.len() && needle.iter().enumerate().all(|(j, n)| hay[i + j] == *n || hay[i + j] == format!("{n}s")))
}
/// label of the first matching keyword, or "" when the system is an ability effect
pub fn non_ability_cat(p: &str, keywords: &[String]) -> String {
    let hay = words(&strip_ext(p, &[".uasset", ".umap"]));
    for kw in keywords {
        let k = kw.trim(); if k.is_empty() { continue; }
        if has_words(&hay, &words(k)) { let flat: String = k.to_lowercase().split_whitespace().collect(); return match flat.as_str() { "activity" => "Event".into(), "gamemode" => "Game mode".into(), _ => k.to_string() }; }
    }
    String::new()
}
pub fn area_of(p: &str) -> &'static str {
    let s = norm(p); let has = |m: &str| find_ci(&s, m, 0).is_some();
    if has("/slots/upgradedskinfx/") { "Skin FX" } else if has("/vfx/activity/") { "Event" } else if has("/vfx/gamemode/") { "Game mode" } else if has("/marvelgas/") { "GAS" } else if has("/mvp/") { "MVP" } else { "Ability" }
}

/// Every Niagara system the game ships under a hero's folders: (key, path) in the order first seen (a later duplicate replaces the path, keeps the place).
pub fn build_index(entries: &[String]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![]; let mut ix: HashMap<String, usize> = HashMap::new();
    for e in entries {
        let p = norm(e); if !ends_ci(&p, ".uasset") || !is_system_name(&p) || hero_of(&p).is_none() { continue; }
        let k = key_of(&p); match ix.get(&k) { Some(&i) => v[i].1 = p, None => { ix.insert(k.clone(), v.len()); v.push((k, p)); } }
    }
    v
}

#[derive(Debug, Clone)]
pub struct Cand { pub key: String, pub path: String, pub name: String, pub hero: Option<String>, pub area: &'static str, pub cb: bool, pub group: &'static str, pub cat: String, pub preset: bool, pub is_new: bool, pub missing: bool }

/// What the list shows: systems whose name matches a keyword, plus anything selected or in the preset.
pub fn build_candidates(index: &[(String, String)], keywords: &[String], selected: &[String], preset: &[String], baseline: &[String], non_ability: Option<&[String]>) -> Vec<Cand> {
    let default: Vec<String> = DEFAULT_NON_ABILITY.iter().map(|s| s.to_string()).collect(); let na: &[String] = non_ability.unwrap_or(&default);
    let kws: Vec<String> = keywords.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    let sel: HashSet<&str> = selected.iter().map(|s| s.as_str()).collect(); let pre: HashSet<&str> = preset.iter().map(|s| s.as_str()).collect(); let base: HashSet<&str> = baseline.iter().map(|s| s.as_str()).collect();
    let have_base = !base.is_empty(); let known: HashSet<&str> = index.iter().map(|(k, _)| k.as_str()).collect();
    let mut out = vec![];
    for (key, p) in index {
        let name = base_name(p);
        if !(kws.iter().any(|k| name.to_lowercase().contains(k.as_str())) || sel.contains(key.as_str()) || pre.contains(key.as_str())) { continue; }
        let cat = non_ability_cat(p, na);
        out.push(Cand { key: key.clone(), path: p.clone(), cb: ends_ci(&name, "_cb"), name, hero: hero_of(p), area: area_of(p), group: if cat.is_empty() { "ability" } else { "other" }, cat, preset: pre.contains(key.as_str()), is_new: have_base && !base.contains(key.as_str()), missing: false });
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for key in selected.iter().chain(preset.iter()) {
        if known.contains(key.as_str()) || !seen.insert(key.as_str()) { continue; }
        let cat = non_ability_cat(key, na);
        out.push(Cand { key: key.clone(), path: key.clone(), name: key.rsplit('/').next().unwrap_or("").to_string(), hero: hero_of(key), area: area_of(key), cb: ends_ci(key, "_cb"), group: if cat.is_empty() { "ability" } else { "other" }, cat, preset: pre.contains(key.as_str()), is_new: false, missing: true });
    }
    use std::cmp::Ordering;
    out.sort_by(|a, b| {
        (if a.group == b.group { Ordering::Equal } else if a.group == "ability" { Ordering::Less } else { Ordering::Greater })
            .then_with(|| if a.group == "other" { locale_cmp(&a.cat, &b.cat, false) } else { Ordering::Equal })
            .then_with(|| locale_cmp(a.hero.as_deref().unwrap_or(""), b.hero.as_deref().unwrap_or(""), false))
            .then_with(|| locale_cmp(&a.path.to_lowercase(), &b.path.to_lowercase(), false))
    });
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group { pub kind: &'static str, pub filter: String, pub expect: Vec<String> }
fn dirs_of(p: &str) -> Vec<String> {
    let n = norm(p); let mut segs: Vec<&str> = n.split('/').collect(); segs.pop();
    let ci = segs.iter().position(|s| s.eq_ignore_ascii_case("characters")); let mut acc = String::new(); let mut dirs = vec![];
    for (i, s) in segs.iter().enumerate() { acc.push_str(s); acc.push('/'); if let Some(c) = ci { if i >= c + 2 { dirs.push(acc.clone()); } } }
    dirs
}
/// Batches the selected packages into as few `asset sweep` calls as possible: a folder is swept in one go only when every system inside it is selected.
pub fn plan_groups(selected_paths: &[String], all_systems: &[String]) -> Vec<Group> {
    let sel: HashSet<String> = selected_paths.iter().map(|p| key_of(p)).collect(); let _ = sel;
    let mut total: HashMap<String, usize> = HashMap::new(); let mut sel_n: Vec<(String, usize)> = vec![]; let mut six: HashMap<String, usize> = HashMap::new();
    for p in all_systems { for d in dirs_of(p) { *total.entry(d.to_lowercase()).or_insert(0) += 1; } }
    let sel_paths: Vec<String> = selected_paths.iter().map(|p| with_ext(p)).collect();
    for p in &sel_paths { for d in dirs_of(p) { let k = d.to_lowercase(); match six.get(&k) { Some(&i) => sel_n[i].1 += 1, None => { six.insert(k.clone(), sel_n.len()); sel_n.push((k, 1)); } } } }
    let mut valid: Vec<String> = sel_n.into_iter().filter(|(d, n)| *n >= 2 && total.get(d) == Some(n)).map(|(d, _)| d).collect();
    valid.sort_by(|a, b| a.split('/').count().cmp(&b.split('/').count()).then_with(|| locale_cmp(a, b, false)));
    let mut chosen: Vec<String> = vec![]; for d in valid { if !chosen.iter().any(|c| d.starts_with(c.as_str())) { chosen.push(d); } }
    let mut groups = vec![]; let mut covered: HashSet<String> = HashSet::new();
    for d in chosen {
        let members: Vec<&String> = sel_paths.iter().filter(|p| p.to_lowercase().starts_with(&d)).collect();
        for p in &members { covered.insert(key_of(p)); }
        groups.push(Group { kind: "dir", filter: d, expect: members.iter().map(|p| key_of(p)).collect() });
    }
    for p in &sel_paths { if !covered.contains(&key_of(p)) { groups.push(Group { kind: "file", filter: p.clone(), expect: vec![key_of(p)] }); } }
    groups
}

// ---------------------------------------------------------------------------------------------------- the edit page
/// /(\d{6})/ as a folder, else /NS_(\d{6})_
pub fn ability_of(p: &str) -> String {
    let segs: Vec<&str> = p.split('/').collect();
    if segs.len() > 2 { if let Some(s) = segs[1..segs.len() - 1].iter().find(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())) { return s.to_string(); } }
    let mut from = 0;
    while let Some(i) = find_ci(p, "/ns_", from) { from = i + 1; let r = &p[i + 4..]; if r.len() > 6 && r.as_bytes()[..6].iter().all(u8::is_ascii_digit) && r.as_bytes()[6] == b'_' { return r[..6].to_string(); } }
    String::new()
}
#[derive(Debug, Clone)]
pub struct Row { pub path: String, pub name: String, pub hero: String, pub ability: String, pub area: &'static str, pub cb: bool, pub on: bool, pub masks: Vec<String>, pub partial: bool }
/// `mods overrides MOD --values` text -> the Niagara systems of the mod and whether each is switched off (QualityLevelMask zero)
pub fn parse_rows(text: &str) -> Vec<Row> {
    edit::parse_mod_overrides(text).into_iter().filter(|it| it.cls.eq_ignore_ascii_case("NiagaraSystem") || is_system_name(&it.path)).map(|it| {
        let q: Vec<&edit::Change> = it.changes.iter().filter(|c| c.prop.to_ascii_lowercase().contains("qualitylevelmask")).collect();
        let all = q.iter().all(|c| edit::is_zero_num(&c.here)); let any = q.iter().any(|c| edit::is_zero_num(&c.here));
        Row { hero: hero_of(&it.path).unwrap_or_else(|| edit::mod_hero(&it.path)), ability: ability_of(&it.path), area: area_of(&it.path), cb: ends_ci(&it.name, "_cb"),
            on: if q.is_empty() { true } else { all }, masks: q.iter().map(|c| format!("{} > {}", c.game, c.here)).collect(), partial: !q.is_empty() && !all && any, path: it.path, name: it.name }
    }).collect()
}

// ---------------------------------------------------------------------------------------------------- install helpers
/// Punisher_501_9999999_P -> Punisher_501Build_9999999_P (the staging mod's name)
pub fn staging_name(fin: &str) -> String {
    if let Some(t) = fin.strip_suffix("_P") { let d = t.bytes().rev().take_while(u8::is_ascii_digit).count(); if d > 0 && t.as_bytes().get(t.len() - d - 1) == Some(&b'_') { let at = t.len() - d - 1; return format!("{}Build{}", &fin[..at], &fin[at..]); } }
    fin.to_string()
}
#[derive(Debug, Default, PartialEq)]
pub struct Overrides { pub packages: usize, pub matching: usize, pub other: Vec<(String, String)>, pub changes: usize }
/// "N packages / M match the game's layout / K changes" from `mods overrides` text
pub fn parse_overrides(text: &str) -> Overrides {
    let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect(); let mut res = Overrides::default();
    for (i, l) in lines.iter().enumerate() {
        if let Some(r) = l.strip_prefix("  ") {
            let cs: Vec<char> = r.chars().collect();
            let head = cs.first().map_or(false, |c| !c.is_whitespace()) && (1..cs.len().saturating_sub(1)).any(|j| cs[j] == '(' && (cs[j + 1].is_ascii_alphanumeric() || cs[j + 1] == '_'));
            if head && has_pkg_ext(l) {
                res.packages += 1; let verdict = lines.get(i + 1).map_or("", |x| x.trim());
                if find_ci(verdict, "matches the game's current layout", 0).is_some() { res.matching += 1; } else { let t = l.trim(); res.other.push((t.split("  (").next().unwrap_or("").to_string(), verdict.to_string())); }
            }
        }
        let n = l.chars().take_while(|c| c.is_whitespace()).count();
        if n > 0 { let r: String = l.chars().skip(n).collect(); if let Some(d) = r.strip_prefix("changes ") { let k = digits(d); if k > 0 && d[k..].starts_with(" value") { res.changes += d[..k].parse::<usize>().unwrap_or(0); } } }
    }
    res
}
fn has_pkg_ext(l: &str) -> bool {   // \.(uasset|umap)\b  (any case)
    for ext in [".uasset", ".umap"] { let mut from = 0; while let Some(i) = find_ci(l, ext, from) { from = i + 1; let e = i + ext.len(); if e >= l.len() || !(l.as_bytes()[e].is_ascii_alphanumeric() || l.as_bytes()[e] == b'_') { return true; } } }
    false
}
