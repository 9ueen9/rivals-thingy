//! Which packages are camera animations, and which of a hero's files are ability montages (from app/features/noshake/montage.js).
//! Hand-matched like plan.rs; tests/montage_golden.rs checks it against the JavaScript over the real file lists.
use crate::plan::norm;
use std::collections::HashSet;

fn starts_ci(s: &str, pre: &str) -> bool { s.len() >= pre.len() && s.as_bytes()[..pre.len()].eq_ignore_ascii_case(pre.as_bytes()) }
fn ends_ci(s: &str, suf: &str) -> bool { s.len() >= suf.len() && s.as_bytes()[s.len() - suf.len()..].eq_ignore_ascii_case(suf.as_bytes()) }
fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || from >= h.len() || n.len() > h.len() { return None; }
    h[from..].windows(n.len()).position(|w| w.eq_ignore_ascii_case(n)).map(|i| i + from)
}
fn digits(s: &str) -> usize { s.bytes().take_while(|b| b.is_ascii_digit()).count() }

/// (?:_mt|montage)(?:_?\d+)?$  |  _mt_      (any case)
pub fn is_montage_name(name: &str) -> bool {
    if find_ci(name, "_mt_", 0).is_some() { return true; }
    let kw = |t: &str| ends_ci(t, "_mt") || ends_ci(t, "montage");
    if kw(name) { return true; }
    let d = name.bytes().rev().take_while(u8::is_ascii_digit).count();
    if d > 0 { let t = &name[..name.len() - d]; if kw(t) || (t.ends_with('_') && kw(&t[..t.len() - 1])) { return true; } }
    false
}

fn tail_alt(r: &str) -> bool {   // Combo_\d | Ejection_(Fwd|Bwd|LF|LB|RF|RB|L|R) | Throwing | BuildShield | SoulControl | Fight_Out\d* | JumpAgain | Start_Jump\d* | Bulletproof_End\w*   (whole text, any case)
    let l = r.to_ascii_lowercase();
    if let Some(x) = l.strip_prefix("combo_") { return x.len() == 1 && x.as_bytes()[0].is_ascii_digit(); }
    if let Some(x) = l.strip_prefix("ejection_") { return ["fwd", "bwd", "lf", "lb", "rf", "rb", "l", "r"].contains(&x); }
    if ["throwing", "buildshield", "soulcontrol", "jumpagain"].contains(&l.as_str()) { return true; }
    if let Some(x) = l.strip_prefix("fight_out") { return x.bytes().all(|b| b.is_ascii_digit()); }
    if let Some(x) = l.strip_prefix("start_jump") { return x.bytes().all(|b| b.is_ascii_digit()); }
    if let Some(x) = l.strip_prefix("bulletproof_end") { return x.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'); }
    false
}
fn anim_file(f: &str) -> bool {   // (?:[A-Za-z]{1,3}_)?\d{5,8}_<alt>$
    let try_at = |s: &str| { let d = digits(s); (5..=8).contains(&d) && s.as_bytes().get(d) == Some(&b'_') && tail_alt(&s[d + 1..]) };
    if try_at(f) { return true; }
    let l = f.bytes().take_while(u8::is_ascii_alphabetic).count();
    (1..=3).contains(&l) && f.as_bytes().get(l) == Some(&b'_') && try_at(&f[l + 1..])
}
/// /Characters/dddd/ddddddd/Animations/[one folder/]<ability animation>   (path without extension)
pub fn is_ability_anim(p: &str) -> bool {
    let mark = "/characters/"; let mut from = 0;
    while let Some(i) = find_ci(p, mark, from) {
        from = i + 1; let r = &p[i + mark.len()..]; let b = r.as_bytes();
        if b.len() < 5 || !b[..4].iter().all(u8::is_ascii_digit) || b[4] != b'/' { continue; }
        let r = &r[5..]; let b = r.as_bytes(); if b.len() < 8 || !b[..7].iter().all(u8::is_ascii_digit) || b[7] != b'/' { continue; }
        let r = &r[8..]; if !starts_ci(r, "animations/") { continue; }
        let segs: Vec<&str> = r["animations/".len()..].split('/').collect();
        if (segs.len() == 1 || (segs.len() == 2 && !segs[0].is_empty())) && anim_file(segs[segs.len() - 1]) { return true; }
    }
    false
}
/// MVP / emote / lobby / Chronovium / showcase style folders and names
pub fn is_non_ability(p: &str) -> bool {
    const W: [&str; 17] = ["mvp", "emote", "emotes", "chronovium", "lobby", "victory", "showcase", "spray", "sprays", "social", "cinematic", "cutscene", "intro", "selectscreen", "heroselect", "taunt", "dance"];
    let b = p.as_bytes();
    for i in 0..=b.len() {
        if !(i == 0 || b[i - 1] == b'/' || b[i - 1] == b'_') { continue; }
        for w in W.iter().chain(["pose"].iter()) {
            if i + w.len() <= b.len() && b[i..i + w.len()].eq_ignore_ascii_case(w.as_bytes()) {
                let n = i + w.len(); if n == b.len() || matches!(b[n], b'/' | b'_' | b'.') || b[n].is_ascii_digit() { return true; }
            }
        }
    }
    false
}
/// ^(?:[A-Za-z]{1,3}_)?\d{4,}
pub fn is_own_name(n: &str) -> bool {
    if digits(n) >= 4 { return true; }
    let l = n.bytes().take_while(u8::is_ascii_alphabetic).count();
    (1..=3).contains(&l) && n.as_bytes().get(l) == Some(&b'_') && digits(&n[l + 1..]) >= 4
}

fn has_char_or_ability_root(p: &str) -> bool { find_ci(p, "/characters/", 0).is_some() || find_ci(p, "/abilitysystem/", 0).is_some() }
/// a camera animation by name: an ability montage, or an animation the camera reads offsets from
pub fn is_camera_anim(p: &str) -> bool {
    let q: &str = if ends_ci(p, ".uasset") { &p[..p.len() - 7] } else { p };
    let name = q.rsplit('/').next().unwrap_or("");
    (is_montage_name(name) || is_ability_anim(q)) && has_char_or_ability_root(p)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub hero: String, pub ability: String, pub gas: bool, pub path: String, pub name: String }

/// The ability montages (and camera animations) of one hero among a list of package paths.
pub fn discover_entries(list: &[String], hero: &str) -> Vec<Entry> {
    let mut out = vec![]; let mut seen: HashSet<String> = HashSet::new();
    for e in list {
        if !ends_ci(e, ".uasset") { continue; }
        let n = norm(e);
        let i = [find_ci(&n, "marvel/content/", 0), find_ci(&n, "marvel/plugins/", 0)].into_iter().flatten().min(); let Some(i) = i else { continue };
        let p = &n[i..n.len() - 7]; let name = p.rsplit('/').next().unwrap_or("");
        if !(is_montage_name(name) || is_ability_anim(p)) || !has_char_or_ability_root(p) { continue; }
        if is_non_ability(p) || !is_own_name(name) { continue; }
        if !p.contains(&format!("/{hero}/")) { continue; }
        if find_ci(p, "/characters/", 0).is_some() && { let v: Vec<&str> = p.split('/').collect(); v.len() > 2 && v[1..v.len() - 1].iter().any(|s| s.len() == 7 && s.bytes().all(|b| b.is_ascii_digit())) } && !p.contains(&format!("/{hero}001/")) { continue; }
        if !seen.insert(p.to_lowercase()) { continue; }
        let b = name.as_bytes(); let mut id = None;
        for k in 0..b.len() { if (k == 0 || b[k - 1] == b'_') && b.len() >= k + 6 && b[k..k + 6].iter().all(u8::is_ascii_digit) { id = Some(&name[k..k + 6]); break; } }
        out.push(Entry { hero: hero.into(), ability: id.unwrap_or("other").into(), gas: find_ci(p, "/plugins/marvelgas/", 0).is_some(), path: p.to_string(), name: name.to_string() });
    }
    out
}
