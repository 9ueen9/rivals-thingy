//! No Shake planning, ported from app/features/noshake/plan.js: which camera files exist for which hero and ability,
//! what each sweep must zero, and whether a reported change is one the mod is allowed to make.
//! No regex crate: every pattern of the JavaScript is matched by hand, and tests/plan_golden.rs checks the results against the JS
//! over the real file list.
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------------------------------- text helpers
pub fn norm(p: &str) -> String { p.replace('\\', "/") }
fn ends_ci(s: &str, suf: &str) -> bool { s.len() >= suf.len() && s.as_bytes()[s.len() - suf.len()..].eq_ignore_ascii_case(suf.as_bytes()) }
fn starts_ci(s: &str, pre: &str) -> bool { s.len() >= pre.len() && s.as_bytes()[..pre.len()].eq_ignore_ascii_case(pre.as_bytes()) }
fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || from >= h.len() || n.len() > h.len() { return None; }
    h[from..].windows(n.len()).position(|w| w.eq_ignore_ascii_case(n)).map(|i| i + from)
}
fn digits(s: &str) -> usize { s.bytes().take_while(|b| b.is_ascii_digit()).count() }
fn last_seg(s: &str) -> &str { s.rsplit('/').next().unwrap_or(s) }
fn dir_of(s: &str) -> String { s[..s.len() - last_seg(s).len()].to_string() }
fn strip_ext_ci(s: &str, exts: &[&str]) -> String { for e in exts { if ends_ci(s, e) { return s[..s.len() - e.len()].to_string(); } } s.to_string() }

/// identity of a package: path from "Marvel/" without extension, lower case
pub fn key_of(p: &str) -> String {
    let n = strip_ext_ci(&norm(p), &[".uasset", ".uexp", ".umap", ".ubulk"]);
    let i = [find_ci(&n, "marvel/content/", 0), find_ci(&n, "marvel/plugins/", 0)].into_iter().flatten().min();
    n[i.unwrap_or(0)..].to_lowercase()
}
pub fn base_name(p: &str) -> String { let n = norm(p); strip_ext_ci(last_seg(&n), &[".uasset", ".uexp", ".umap"]) }
pub fn with_ext(p: &str) -> String { if ends_ci(p, ".uasset") { norm(p) } else { norm(p) + ".uasset" } }

// ---------------------------------------------------------------------------------------------------- classification
pub fn is_shake_name(n: &str) -> bool {
    let b = n.as_bytes();
    if starts_ci(n, "camera") { let mut p = 6; if b.get(p) == Some(&b' ') { p += 1; } if starts_ci(&n[p..], "shake") { return true; } }
    let mut start = None;
    if starts_ci(n, "bp_") { let d = digits(&n[3..]); if d > 0 && b.get(3 + d) == Some(&b'_') { start = Some(3 + d + 1); } }
    if start.is_none() { let d = digits(n); if d > 0 && b.get(d) == Some(&b'_') { start = Some(d + 1); } }
    let Some(p) = start else { return false };
    if !starts_ci(&n[p..], "shak") { return false; }
    let follow = |q: usize| q >= b.len() || b[q] == b'_' || b[q].is_ascii_digit();
    let q = p + 4;
    (b.get(q).map_or(false, |c| c.eq_ignore_ascii_case(&b'e')) && follow(q + 1)) || (starts_ci(&n[q..], "ing") && follow(q + 3))
}
pub fn is_interp_name(n: &str) -> bool { starts_ci(&n[digits(n)..], "camerainterp") }
/// the game's default aim/hit shakes under /Prototype/Camera/CameraShake/
pub fn is_proto_shake(p: &str) -> bool {
    let s = norm(p); let mark = "/prototype/camera/camerashake/"; let mut from = 0;
    while let Some(i) = find_ci(&s, mark, from) {
        from = i + 1; let rest = &s[i + mark.len()..]; let segs: Vec<&str> = rest.split('/').collect();
        if segs.iter().all(|x| !x.is_empty()) && ends_ci(segs[segs.len() - 1], ".uasset") && segs[segs.len() - 1].len() > 7 { return true; }
    }
    false
}
pub fn asset_sub(p: &str) -> Option<&'static str> {
    let n = base_name(p);
    if starts_ci(&n, "CameraShakeScaleToDamageCurve") { Some("curve") } else if starts_ci(&n, "Weapon_") { Some("weapon") } else { None }
}
pub fn asset_kind(p: &str) -> Option<&'static str> {
    let n = base_name(p);
    if is_shake_name(&n) || is_proto_shake(p) || asset_sub(p).is_some() { Some("shake") } else if is_interp_name(&n) { Some("interp") } else { None }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loc { pub hero: String, pub dir_id: String, pub dir: String, pub gas: bool }

fn one_file(r: &str) -> bool { !r.is_empty() && !r.contains('/') }
fn match_loc(r: &str, s: &str) -> Option<Loc> {
    let b = r.as_bytes();
    if b.len() < 5 || !b[..4].iter().all(u8::is_ascii_digit) || b[4] != b'/' { return None; }
    let hero = &r[..4]; let r = &r[5..];
    let dir_id = if starts_ci(r, "copiedability/") && r.len() >= 19 && r.as_bytes()[14..18].iter().all(u8::is_ascii_digit) && r.as_bytes()[18] == b'/' && one_file(&r[19..]) {
        format!("copied-{}", &r[14..18])
    } else {
        let segs: Vec<&str> = r.split('/').collect();
        if segs.len() == 2 && !segs[0].is_empty() && !segs[1].is_empty() { segs[0].to_string() } else { return None; }
    };
    Some(Loc { hero: hero.to_string(), dir_id, dir: dir_of(s), gas: find_ci(s, "/plugins/marvelgas/", 0).is_some() })
}
/// /Marvel/.../AbilitySystem/<hero>/<ability>/<file>
pub fn locate(p: &str) -> Option<Loc> {
    let s = norm(p); let mark = "/abilitysystem/"; let mut from = 0;
    while let Some(i) = find_ci(&s, mark, from) {
        from = i + 1; let rest = &s[i + mark.len()..];
        if starts_ci(rest, "activity/") { let r = &rest[9..]; let d = digits(r); if d > 0 && r.as_bytes().get(d) == Some(&b'/') { if let Some(l) = match_loc(&r[d + 1..], &s) { return Some(l); } } }
        if let Some(l) = match_loc(rest, &s) { return Some(l); }
    }
    None
}
/// /VFX/BluePrint/BP_<hero 4 digits><rest>_Shake*.uasset
pub fn locate_vfx(p: &str) -> Option<Loc> {
    let s = norm(p); let mark = "/vfx/blueprint/bp_"; let mut from = 0;
    while let Some(i) = find_ci(&s, mark, from) {
        from = i + 1; let r = &s[i + mark.len()..]; let d = digits(r);
        if d >= 4 && starts_ci(&r[d..], "_shak") { let rest = &r[d + 5..]; if !rest.contains('/') && ends_ci(rest, ".uasset") { return Some(Loc { hero: r[..4].to_string(), dir_id: "vfx".into(), dir: strip_ext_ci(&s, &[".uasset"]), gas: false }); } }
    }
    None
}
/// /Characters/<hero>/<hero>001/(Cues/<ability>|Weapons|Animations/Camera)/<file>
pub fn locate_char(p: &str) -> Option<Loc> {
    let s = norm(p); let mark = "/characters/"; let mut from = 0;
    while let Some(i) = find_ci(&s, mark, from) {
        from = i + 1; let r = &s[i + mark.len()..]; let b = r.as_bytes();
        if b.len() < 5 || !b[..4].iter().all(u8::is_ascii_digit) || b[4] != b'/' { continue; }
        let hero = &r[..4]; let r = &r[5..];
        if r.len() < 8 || &r[..4] != hero || &r[4..7] != "001" || r.as_bytes()[7] != b'/' { continue; }
        let r = &r[8..];
        let dir_id = if starts_ci(r, "cues/") { let segs: Vec<&str> = r[5..].split('/').collect(); if segs.len() == 2 && !segs[0].is_empty() && !segs[1].is_empty() { segs[0].to_string() } else { continue; } }
            else if starts_ci(r, "weapons/") && one_file(&r[8..]) { "weapon".to_string() }
            else if starts_ci(r, "animations/camera/") && one_file(&r[18..]) { "camera".to_string() }
            else { continue; };
        return Some(Loc { hero: hero.to_string(), dir_id, dir: dir_of(&s), gas: false });
    }
    None
}

/// a camera file that is not one hero's (landing, taking hits ...)
pub fn is_shared_camera(p: &str) -> bool {
    let s = norm(p);
    if !ends_ci(&s, ".uasset") || asset_kind(&s).is_none() || locate(&s).is_some() || locate_vfx(&s).is_some() { return false; }
    let segs: Vec<&str> = s.split('/').collect();
    if segs.len() > 2 && segs[1..segs.len() - 1].iter().any(|x| x.len() == 4 && x.bytes().all(|b| b.is_ascii_digit())) { return false; }
    if ["/gamemode/", "/qa/", "/test/", "/debug/"].iter().any(|m| find_ci(&s, m, 0).is_some()) { return false; }
    ["marvel/content/", "marvel/plugins/"].iter().any(|m| { let mut from = 0; while let Some(i) = find_ci(&s, m, from) { if i == 0 || s.as_bytes()[i - 1] == b'/' { return true; } from = i + 1; } false })
}

/// "UltimateHunting_Call" -> "Ultimate Hunting Call"
pub fn human(s: &str) -> String {
    let mut o = String::new(); let mut prev: Option<char> = None; let mut under = false;
    for c in s.chars() {
        if c == '_' { if !under { o.push(' '); } under = true; prev = Some(' '); continue; }
        under = false;
        if let Some(p) = prev { if (p.is_ascii_lowercase() || p.is_ascii_digit()) && c.is_ascii_uppercase() { o.push(' '); } }
        o.push(c); prev = Some(c);
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn is_noise(t: &str) -> bool {
    const W: [&str; 17] = ["MT", "Montage", "G", "L", "R", "BP", "C", "Hit", "Loop", "Start", "End", "Cancel", "Release", "Active", "Acitve", "Recoil", "Land"];
    W.iter().any(|w| t.eq_ignore_ascii_case(w)) || t.eq_ignore_ascii_case("Pass") || (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
}
fn strip_camera_prefix<'a>(n: &'a str, alts: &[&str]) -> &'a str {
    let mut p = 0;
    if starts_ci(n, "camera") && alts.contains(&"shake") {
        let q = if n.as_bytes().get(6) == Some(&b' ') { 7 } else { 6 }; if starts_ci(&n[q..], "shake") { p = q + 5; }
    }
    if p == 0 && alts.contains(&"camerainterp") && starts_ci(n, "camerainterp") { p = 12; }
    if p == 0 && alts.contains(&"curve") && starts_ci(n, "curve") { p = 5; }
    if p > 0 && n.as_bytes().get(p) == Some(&b'_') { p += 1; }
    &n[p..]
}
/// the descriptive word(s) of an animation / shake name once the leading ability id is dropped
pub fn descriptor(name: &str, ability_id: &str) -> String {
    let rest = strip_camera_prefix(name, &["shake", "camerainterp", "curve"]);
    let keep: Vec<&str> = rest.split('_').filter(|t| !t.is_empty()).filter(|t| !(*t == ability_id || (t.len() >= 5 && t.len() <= 8 && t.bytes().all(|b| b.is_ascii_digit())))).filter(|t| !is_noise(t)).collect();
    if keep.is_empty() { String::new() } else { human(&keep.join("_")) }
}
pub fn misc_label(name: &str) -> String {
    let n = strip_camera_prefix(name, &["shake", "camerainterp"]);
    if find_ci(n, "land", 0).is_some() { return "Landing".into(); }
    if find_ci(n, "hit", 0).is_some() { return "Taking hits".into(); }
    let h = human(n); if !h.is_empty() { h } else { human(name) }
}

// ---------------------------------------------------------------------------------------------------- sorting like JavaScript's localeCompare
enum Tok { P(u32), N(String) }
fn toks(s: &str, numeric: bool) -> Vec<Tok> {
    let cs: Vec<char> = s.chars().collect(); let mut out = Vec::new(); let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if numeric && c.is_ascii_digit() { let mut j = i; while j < cs.len() && cs[j].is_ascii_digit() { j += 1; } let t: String = cs[i..j].iter().collect(); out.push(Tok::N(t.trim_start_matches('0').to_string())); i = j; continue; }
        out.push(Tok::P(match c {
            ' ' => 1, '_' => 2, '-' => 3, ',' => 4, ';' => 5, ':' => 6, '!' => 7, '?' => 8, '.' => 9, '\'' => 10, '"' => 11, '(' => 12, ')' => 13, '[' => 14, ']' => 15, '{' => 16, '}' => 17,
            '@' => 18, '*' => 19, '/' => 20, '\\' => 21, '&' => 22, '#' => 23, '%' => 24, '`' => 25, '^' => 26, '+' => 27, '<' => 28, '=' => 29, '>' => 30, '|' => 31, '~' => 32, '$' => 33,
            '0'..='9' => 100 + (c as u32 - '0' as u32), 'a'..='z' => 200 + (c as u32 - 'a' as u32), 'A'..='Z' => 200 + (c as u32 - 'A' as u32), _ => 1000 + c as u32,
        })); i += 1;
    }
    out
}
fn weight(t: &Tok) -> u32 { match t { Tok::P(w) => *w, Tok::N(_) => 100 } }
/// an approximation of ICU's default order: punctuation < digits < letters, letters ignoring case first, lower case before upper case on a tie
pub fn locale_cmp(a: &str, b: &str, numeric: bool) -> Ordering {
    let (ta, tb) = (toks(a, numeric), toks(b, numeric));
    for (x, y) in ta.iter().zip(&tb) {
        let o = match (x, y) { (Tok::N(p), Tok::N(q)) => p.len().cmp(&q.len()).then_with(|| p.cmp(q)), _ => weight(x).cmp(&weight(y)) };
        if o != Ordering::Equal { return o; }
    }
    ta.len().cmp(&tb.len()).then_with(|| {
        for (x, y) in a.chars().zip(b.chars()) { if x != y && x.eq_ignore_ascii_case(&y) { return if x.is_ascii_lowercase() { Ordering::Less } else { Ordering::Greater }; } }
        Ordering::Equal
    })
}

// ---------------------------------------------------------------------------------------------------- the plan
#[derive(Debug, Clone, Default)]
pub struct Asset { pub key: String, pub path: String, pub name: String, pub kind: &'static str, pub dir: Option<String>, pub sub: Option<&'static str>, pub hero: Option<String> }
#[derive(Debug, Clone, Default)]
pub struct Ability {
    pub key: String, pub hero: String, pub dir_id: String, pub gas: bool, pub dir: String, pub assets: Vec<Asset>, pub montage_only: bool,
    pub misc: bool, pub misc_label: String, pub counts: [usize; 3], pub label: String, pub name_zh: String, pub named: bool, pub slot: Option<(u32, u32)>, pub ty: &'static str,
}
#[derive(Debug, Clone)] pub struct HeroPlan { pub hero: String, pub abilities: Vec<Ability> }
#[derive(Debug, Clone)] pub struct Plan { pub heroes: Vec<HeroPlan>, pub total: usize }
#[derive(Debug, Clone)] pub struct Montage { pub hero: String, pub ability: String, pub gas: bool, pub path: String, pub name: String }

pub const MISC: &str = "misc";
struct Map { v: Vec<Ability>, ix: HashMap<String, usize> }   // insertion-ordered, like a JS Map
impl Map {
    fn get(&self, k: &str) -> Option<usize> { self.ix.get(k).copied() }
    fn set(&mut self, a: Ability) -> usize { if let Some(&i) = self.ix.get(&a.key) { self.v[i] = a; i } else { self.ix.insert(a.key.clone(), self.v.len()); self.v.push(a); self.v.len() - 1 } }
}
fn new_ab(key: String, hero: &str, dir_id: &str, gas: bool, dir: &str) -> Ability { Ability { key, hero: hero.into(), dir_id: dir_id.into(), gas, dir: dir.into(), ..Default::default() } }
fn asset_of(e: &str, kind: &'static str, dir: Option<String>) -> Asset { Asset { key: key_of(e), path: norm(e), name: base_name(e), kind, dir, sub: asset_sub(e), hero: None } }

/// Plan from the game's own file lists. `heroes` is the roster in scope (the caller falls back to the default roster when none is given).
pub fn build_plan(ability_entries: &[String], anim_entries: &[String], heroes: &[String], montages: &[Montage], shared_entries: &[String]) -> Plan {
    let scope: HashSet<&str> = heroes.iter().map(|h| h.as_str()).collect();
    let mut by = Map { v: vec![], ix: HashMap::new() };
    for e in ability_entries {
        if !ends_ci(e, ".uasset") { continue; }
        let Some(k) = asset_kind(e) else { continue }; let Some(loc) = locate(e) else { continue }; if !scope.contains(loc.hero.as_str()) { continue; }
        let key = format!("{}/{}{}", loc.hero, loc.dir_id, if loc.gas { "/gas" } else { "" });
        let i = by.get(&key).unwrap_or_else(|| by.set(new_ab(key.clone(), &loc.hero, &loc.dir_id, loc.gas, &loc.dir)));
        by.v[i].assets.push(asset_of(e, k, Some(loc.dir)));
    }
    for e in ability_entries {   // shakes kept with the character (hit impacts in Cues/<ability>/, weapon fire in Weapons/)
        if !ends_ci(e, ".uasset") { continue; }
        let Some(k) = asset_kind(e) else { continue }; let Some(loc) = locate_char(e) else { continue }; if !scope.contains(loc.hero.as_str()) { continue; }
        let base = format!("{}/{}", loc.hero, loc.dir_id);
        let i = by.get(&base).or_else(|| by.get(&format!("{base}/gas"))).unwrap_or_else(|| by.set(new_ab(base.clone(), &loc.hero, &loc.dir_id, false, &loc.dir)));
        let key = key_of(e); if !by.v[i].assets.iter().any(|a| a.key == key) { by.v[i].assets.push(asset_of(e, k, Some(loc.dir))); }
    }
    for e in ability_entries {   // shakes kept with the effects (VFX/BluePrint/BP_<hero...>_Shake)
        if asset_kind(e) != Some("shake") { continue; }
        let Some(loc) = locate_vfx(e) else { continue }; if !scope.contains(loc.hero.as_str()) { continue; }
        let key = format!("{}/vfx", loc.hero);
        let i = by.get(&key).unwrap_or_else(|| by.set(new_ab(key.clone(), &loc.hero, "vfx", false, &loc.dir)));
        let k = key_of(e); if !by.v[i].assets.iter().any(|a| a.key == k) { by.v[i].assets.push(asset_of(e, "shake", Some(loc.dir))); }
    }
    // camera files that belong to no single hero: one "Misc" group per purpose
    struct G { label: String, dir: String, assets: Vec<Asset> }
    let mut grp: Vec<G> = vec![]; let mut gix: HashMap<String, usize> = HashMap::new();
    for e in shared_entries {
        if !is_shared_camera(e) { continue; }
        let name = base_name(e); let label = if is_proto_shake(e) { "Aim shakes".to_string() } else { misc_label(&name) }; let dir = dir_of(&norm(e)); let gk = format!("{}|{}", label, dir.to_lowercase());
        let i = *gix.entry(gk).or_insert_with(|| { grp.push(G { label, dir, assets: vec![] }); grp.len() - 1 });
        let key = key_of(e); if !grp[i].assets.iter().any(|a| a.key == key) { grp[i].assets.push(Asset { key, path: norm(e), name, kind: asset_kind(e).unwrap(), sub: asset_sub(e), ..Default::default() }); }
    }
    grp.sort_by(|a, b| locale_cmp(&a.label, &b.label, false).then_with(|| locale_cmp(&a.dir, &b.dir, false)));
    let mut used: HashSet<String> = HashSet::new();
    for g in grp {
        let mut slug = String::new(); let mut dash = false;
        for c in g.label.to_lowercase().chars() { if c.is_ascii_lowercase() || c.is_ascii_digit() { slug.push(c); dash = false; } else if !dash { slug.push('-'); dash = true; } }
        let slug = slug.trim_matches('-').to_string(); let slug = if slug.is_empty() { "misc".to_string() } else { slug };
        let (mut key, mut label) = (format!("{MISC}/{slug}"), g.label.clone());
        if used.contains(&key) { let f = g.dir.split('/').filter(|x| !x.is_empty()).last().unwrap_or("").to_string(); key += &format!("/{}", f.to_lowercase()); label += &format!(" ({f})"); }
        used.insert(key.clone());
        by.set(Ability { key, hero: MISC.into(), dir_id: slug, dir: g.dir, assets: g.assets, misc: true, misc_label: label, ..Default::default() });
    }
    // ability names from the hero's own animation files (105951_Trap_MT -> Trap)
    let mut anim: HashMap<String, HashMap<String, usize>> = HashMap::new();
    for e in anim_entries {
        if !ends_ci(e, ".uasset") { continue; }
        let n = base_name(e); let d = digits(&n); if !(5..=8).contains(&d) || n.as_bytes().get(d) != Some(&b'_') { continue; }
        let desc = descriptor(&n[d + 1..], &n[..d]); if desc.is_empty() { continue; }
        *anim.entry(n[..d].to_string()).or_default().entry(desc).or_insert(0) += 1;
    }
    // animation montages (camera-offset curves): attached to the ability that owns them, or to an ability of their own
    for m in montages {
        if !scope.contains(m.hero.as_str()) { continue; }
        let id = if m.ability.is_empty() { "other" } else { &m.ability }; let gas = m.gas; let sfx = if gas { "/gas" } else { "" };
        let found = by.get(&format!("{}/{}{}", m.hero, id, sfx)).or_else(|| if !gas { by.get(&format!("{}/{}/gas", m.hero, id)) } else { None })
            .or_else(|| by.v.iter().position(|a| a.hero == m.hero && a.dir_id == id));
        let i = found.unwrap_or_else(|| { let mut a = new_ab(format!("{}/{}{}", m.hero, id, sfx), &m.hero, id, gas, ""); a.montage_only = true; by.set(a) });
        by.v[i].assets.push(Asset { key: m.path.to_lowercase(), path: m.path.clone(), name: m.name.clone(), kind: "montage", hero: Some(m.hero.clone()), ..Default::default() });
    }
    for ab in by.v.iter_mut() {
        let ord = |k: &str| match k { "shake" => 0, "interp" => 1, _ => 2 };
        ab.assets.sort_by(|a, b| if a.kind == b.kind { locale_cmp(&a.name, &b.name, false) } else { ord(a.kind).cmp(&ord(b.kind)) });
        let c = |k: &str| ab.assets.iter().filter(|a| a.kind == k).count(); ab.counts = [c("shake"), c("interp"), c("montage")];
        let mut label = String::new();
        if let Some(names) = anim.get(&ab.dir_id) { let mut v: Vec<(&String, &usize)> = names.iter().collect(); v.sort_by(|a, b| b.1.cmp(a.1).then_with(|| locale_cmp(a.0, b.0, false))); label = v[0].0.clone(); }
        if label.is_empty() { if let Some(d) = ab.assets.iter().map(|a| descriptor(&a.name, &ab.dir_id)).find(|d| !d.is_empty()) { label = d; } }
        match ab.dir_id.as_str() { "other" => label = "Other animations".into(), "weapon" => label = "Weapon".into(), "camera" => label = "Camera animations".into(), "vfx" => label = "Effect shakes".into(), _ => {} }
        if ab.dir_id.starts_with("copied-") { label = format!("Copied ability ({})", &ab.dir_id[7..]); }
        if ab.misc { label = ab.misc_label.clone(); }
        ab.named = !label.is_empty(); ab.label = label;
        let d = ab.dir_id.as_bytes(); ab.slot = if d.len() >= 6 && d[..6].iter().all(u8::is_ascii_digit) { Some(((d[4] - b'0') as u32, (d[5] - b'0') as u32)) } else { None };
        ab.ty = if ab.misc { "Shared" } else if ab.gas { "Team-Up" } else { "Ability" };
    }
    let mut roster: Vec<&str> = scope.iter().copied().collect(); roster.sort();
    let mut out: HashMap<String, Vec<Ability>> = HashMap::new();
    for ab in by.v.into_iter() { out.entry(ab.hero.clone()).or_default().push(ab); }
    let mut list = vec![];
    for h in roster { if let Some(mut abs) = out.remove(h) { abs.sort_by(|a, b| (a.gas as u8).cmp(&(b.gas as u8)).then_with(|| locale_cmp(&a.dir_id, &b.dir_id, true))); list.push(HeroPlan { hero: h.to_string(), abilities: abs }); } }
    if let Some(mut abs) = out.remove(MISC) { abs.sort_by(|a, b| locale_cmp(&a.label, &b.label, false)); list.push(HeroPlan { hero: MISC.into(), abilities: abs }); }   // always last
    let total = list.iter().map(|h| h.abilities.iter().map(|a| a.assets.len()).sum::<usize>()).sum();
    Plan { heroes: list, total }
}

// ---------------------------------------------------------------------------------------------------- sweeps
pub const SHAKE_PROPS: [&str; 3] = ["Amplitude", "AmplitudeEnhanced", "AnimScale"];
pub const INTERP_PROPS: [&str; 5] = ["EnableInterpSpringArmLength", "EnableInterpSpringArmSocketOffset", "EnableCameraLag", "EnableFOVInterp", "EnableCameraCurves"];
const SHAKE_SETS: [&str; 3] = ["Amplitude=0", "AmplitudeEnhanced=0", "AnimScale=0"];
const INTERP_SETS: [&str; 5] = ["EnableInterpSpringArmLength=false", "EnableInterpSpringArmSocketOffset=false", "EnableCameraLag=false", "EnableFOVInterp=false", "EnableCameraCurves=false"];
const WEAPON_SETS: [&str; 9] = ["ShakePitch=0", "ShakePitchMax=0", "ShakeBlendTime=0", "ShakeResetPercent=0", "ShakeResetBlendTime=0", "ShakeAmplitudePerShotMin=0", "ShakeAmplitudePerShotMax=0", "ShakeFixedDuration=0", "ShakeAmplitudeLimitAbs=0"];
/// (class, sets) of the assets that are not shake patterns but still shake the view
pub fn sub_kind(sub: &str) -> (&'static str, &'static [&'static str]) { if sub == "curve" { ("CurveFloat", &["Value=0"]) } else { ("WeaponCrosshairSpec", &WEAPON_SETS) } }
fn kind_class(kind: &str) -> (&'static str, &'static [&'static str]) { if kind == "shake" { ("LegacyCameraShakePattern", &SHAKE_SETS) } else { ("CameraInterp", &INTERP_SETS) } }

#[derive(Debug, Clone, Default)]
pub struct Opts { pub off: HashSet<String>, pub hero_off: HashSet<String>, pub interp: Option<bool>, pub interp_zero: HashSet<String>, pub interp_hero_zero: HashSet<String> }
#[derive(Debug, Clone)]
pub struct Sweep { pub ability: String, pub hero: String, pub kind: &'static str, pub filter: String, pub cls: &'static str, pub sets: Vec<&'static str>, pub expect: Vec<String> }

/// One sweep per (ability folder, kind) for every switched-on ability.
pub fn plan_sweeps(plan: &Plan, o: &Opts) -> Vec<Sweep> {
    let mut out = vec![];
    for h in &plan.heroes {
        let must = h.hero == MISC;   // the shared camera files are always built
        if o.hero_off.contains(&h.hero) && !must { continue; }
        for a in &h.abilities {
            if o.off.contains(&a.key) && !must { continue; }
            let kinds: &[&'static str] = if o.interp == Some(false) && !o.interp_zero.contains(&a.key) && !o.interp_hero_zero.contains(&a.hero) { &["shake"] } else { &["shake", "interp"] };
            for &kind in kinds {
                let mut by_dir: Vec<(String, Vec<String>)> = vec![];
                for x in a.assets.iter().filter(|x| x.kind == kind) {
                    if let Some(sub) = x.sub { let (cls, sets) = sub_kind(sub); out.push(Sweep { ability: a.key.clone(), hero: a.hero.clone(), kind, filter: strip_ext_ci(&norm(&x.path), &[".uasset"]), cls, sets: sets.to_vec(), expect: vec![x.key.clone()] }); continue; }
                    let d = x.dir.clone().unwrap_or_else(|| a.dir.clone());
                    match by_dir.iter_mut().find(|(k, _)| *k == d) { Some((_, v)) => v.push(x.key.clone()), None => by_dir.push((d, vec![x.key.clone()])) }
                }
                for (dir, expect) in by_dir { let (cls, sets) = kind_class(kind); out.push(Sweep { ability: a.key.clone(), hero: a.hero.clone(), kind, filter: dir, cls, sets: sets.to_vec(), expect }); }
            }
        }
    }
    out
}
/// montage packages of every switched-on ability
pub fn plan_montages<'a>(plan: &'a Plan, off: &HashSet<String>, hero_off: &HashSet<String>) -> Vec<&'a Asset> {
    let mut out = vec![];
    for h in &plan.heroes { if hero_off.contains(&h.hero) { continue; } for a in &h.abilities { if off.contains(&a.key) { continue; } out.extend(a.assets.iter().filter(|x| x.kind == "montage")); } }
    out
}

/// property names the weapon / damage-curve sweeps are allowed to zero
pub fn sub_props() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = vec![];
    for sub in ["curve", "weapon"] { for s in sub_kind(sub).1 { let p = s.split('=').next().unwrap().rsplit('.').next().unwrap(); if !v.contains(&p) { v.push(p); } } }
    v
}
fn is_zero(to: &str) -> bool {
    let t = to.to_ascii_lowercase(); if t == "false" || t == "off" { return true; }
    let (a, b) = match t.split_once('.') { Some((a, b)) => (a, Some(b)), None => (t.as_str(), None) };
    !a.is_empty() && a.bytes().all(|c| c == b'0') && b.map_or(true, |b| !b.is_empty() && b.bytes().all(|c| c == b'0'))
}
fn drop_indexes(s: &str) -> String {   // remove every [digits]
    let b: Vec<char> = s.chars().collect(); let mut o = String::new(); let mut i = 0;
    while i < b.len() {
        if b[i] == '[' { let mut j = i + 1; while j < b.len() && b[j].is_ascii_digit() { j += 1; } if j > i + 1 && j < b.len() && b[j] == ']' { i = j + 1; continue; } }
        o.push(b[i]); i += 1;
    }
    o
}
fn ws_run(c: &[char], p: usize) -> usize { c[p.min(c.len())..].iter().take_while(|x| x.is_whitespace()).count() }
fn no_nl(c: &[char], a: usize, b: usize) -> bool { !c[a..b].iter().any(|x| matches!(x, '\n' | '\r' | '\u{2028}' | '\u{2029}')) }

#[derive(Debug, Clone, PartialEq)]
pub struct Change { pub ok: bool, pub parsed: bool, pub prop: String, pub to: String }
/// One change line of a sweep report ("Amplitude = 3.5 -> 0"): only the kind's own properties may change, and only to zero/false.
pub fn check_change(line: &str, kind: &str) -> Change {
    let c: Vec<char> = line.chars().collect(); let n = c.len();
    // ^\s*(.+?)\s*[=:]\s*(.+?)\s*(?:->|→|=>)\s*(.+?)\s*$   (lazy groups, greedy spaces: tried in the regex's own order)
    let mut found: Option<(usize, usize, usize, usize, usize, usize)> = None;
    'o: for ws0 in (0..=ws_run(&c, 0)).rev() {
        for g1e in ws0 + 1..=n { if !no_nl(&c, ws0, g1e) { break; }
            for w1 in (g1e..=g1e + ws_run(&c, g1e)).rev() {
                if w1 >= n || !(c[w1] == '=' || c[w1] == ':') { continue; }
                let p = w1 + 1;
                for w2 in (p..=p + ws_run(&c, p)).rev() {
                    for g2e in w2 + 1..=n { if !no_nl(&c, w2, g2e) { break; }
                        for w3 in (g2e..=g2e + ws_run(&c, g2e)).rev() {
                            let alen = if w3 + 1 < n + 0 && c[w3] == '-' && c[w3 + 1] == '>' { 2 } else if w3 + 1 < n && c[w3] == '=' && c[w3 + 1] == '>' { 2 } else if w3 < n && c[w3] == '→' { 1 } else { continue };
                            let a = w3 + alen;
                            for w4 in (a..=a + ws_run(&c, a)).rev() {
                                for g3e in w4 + 1..=n { if !no_nl(&c, w4, g3e) { break; }
                                    if g3e + ws_run(&c, g3e) == n { found = Some((ws0, g1e, w2, g2e, w4, g3e)); break 'o; }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let Some((s1, e1, _, _, s3, e3)) = found else { return Change { ok: false, parsed: false, prop: String::new(), to: String::new() } };
    let g1: String = c[s1..e1].iter().collect(); let to: String = c[s3..e3].iter().collect(); let to = to.trim().to_string();
    let prop = drop_indexes(&g1).rsplit(|x| x == '.' || x == '/' || x == ':').next().unwrap_or("").trim().to_string();
    let own: &[&str] = if kind == "shake" { &SHAKE_PROPS } else { &INTERP_PROPS };
    let allowed = (own.contains(&prop.as_str()) || sub_props().contains(&prop.as_str())) && is_zero(&to);
    Change { ok: allowed, parsed: true, prop, to }
}

/// `mods overrides NAME --values`-style lines ("X Path.Prop: game 3, here 0"): same rule
pub fn check_value_line(line: &str) -> Option<(String, String, bool)> {
    let c: Vec<char> = line.chars().collect(); let n = c.len();
    let word = |x: char| x.is_ascii_alphanumeric() || x == '_' || x == '.' || x == '[' || x == ']' || x == '{' || x == '}';
    let lit = |p: usize, s: &str| { let t: Vec<char> = s.chars().collect(); p + t.len() <= n && c[p..p + t.len()] == t[..] };
    // ^\s*\S*\s*([\w.\[\]{}]+):\s*game\s+(.+?),\s*here\s+(.+?)\s*$
    for ws0 in (0..=ws_run(&c, 0)).rev() {
        let nons = c[ws0..].iter().take_while(|x| !x.is_whitespace()).count();
        for s1 in (0..=nons).rev() { let p = ws0 + s1;
            for w1 in (p..=p + ws_run(&c, p)).rev() {
                let run = c[w1..].iter().take_while(|&&x| word(x)).count();
                for ge in (w1 + 1..=w1 + run).rev() {
                    if ge >= n || c[ge] != ':' { continue; }
                    let mut q = ge + 1;
                    for w2 in (q..=q + ws_run(&c, q)).rev() {
                        if !lit(w2, "game") { continue; } q = w2 + 4;
                        let wr = ws_run(&c, q); if wr == 0 { continue; }
                        for w3 in (q + 1..=q + wr).rev() {
                            for g2e in w3 + 1..=n { if !no_nl(&c, w3, g2e) { break; }
                                if g2e >= n || c[g2e] != ',' { continue; }
                                let r = g2e + 1;
                                for w4 in (r..=r + ws_run(&c, r)).rev() {
                                    if !lit(w4, "here") { continue; } let h = w4 + 4; let hr = ws_run(&c, h); if hr == 0 { continue; }
                                    for w5 in (h + 1..=h + hr).rev() {
                                        for g3e in w5 + 1..=n { if !no_nl(&c, w5, g3e) { break; }
                                            if g3e + ws_run(&c, g3e) == n {
                                                let prop_full: String = c[w1..ge].iter().collect(); let to: String = c[w5..g3e].iter().collect();
                                                let prop = drop_indexes(&prop_full).rsplit('.').next().unwrap_or("").to_string();
                                                let known = SHAKE_PROPS.contains(&prop.as_str()) || INTERP_PROPS.contains(&prop.as_str()) || sub_props().contains(&prop.as_str());
                                                return Some((prop, to.clone(), known && is_zero(&to)));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// stable fingerprint of what the plan contains: changes when the game adds, removes or renames a camera asset
pub fn plan_hash(plan: &Plan) -> String {
    let mut lines: Vec<&str> = vec![]; for h in &plan.heroes { for a in &h.abilities { for s in &a.assets { lines.push(&s.key); } } }
    lines.sort(); crate::sha1::sha1_hex(lines.join("\n").as_bytes())
}
pub fn kind_label(kind: &str) -> &'static str { if kind == "shake" { "CameraShake" } else { "CameraInterp" } }
/// `--set P=false` -> `P=0` for a rivals-cli that wants bools as 0/1
pub fn numeric_bools(sets: &[String]) -> Vec<String> {
    sets.iter().map(|s| { let l = s.to_ascii_lowercase(); if l.ends_with("=false") { format!("{}=0", &s[..s.len() - 6]) } else if l.ends_with("=true") { format!("{}=1", &s[..s.len() - 5]) } else { s.clone() } }).collect()
}
