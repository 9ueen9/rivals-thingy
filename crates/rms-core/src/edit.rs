//! No Shake edit page, ported from app/features/noshake/edit.js: reading `mods overrides MOD --values`, what the page shows for a package,
//! and the rivals-cli calls one edit turns into. Checked against the JavaScript by tests/edit_golden.rs.
use crate::plan::{self, INTERP_PROPS};

#[derive(Debug, Clone, Default)]
pub struct Change { pub obj: String, pub prop: String, pub game: String, pub here: String }
#[derive(Debug, Clone, Default)]
pub struct Item { pub path: String, pub name: String, pub cls: String, pub kind: String, pub sub: Option<&'static str>, pub changes: Vec<Change>, pub more: u32, pub layout: String, pub tweak: bool, pub in_mod: bool }

fn is_ws(c: char) -> bool { c.is_whitespace() }
fn lead_ws(s: &str) -> usize { s.chars().take_while(|&c| is_ws(c)).count() }
fn skip_chars(s: &str, n: usize) -> &str { match s.char_indices().nth(n) { Some((i, _)) => &s[i..], None => "" } }
fn ci_has(s: &str, needle: &str) -> bool { s.to_ascii_lowercase().contains(needle) }

/// A zero or false value: 0, -0.0, 0e5, false, off.
pub fn is_zero(v: &str) -> bool { let l = v.trim().to_ascii_lowercase(); l == "false" || l == "off" || is_zero_num(v) }
/// Only the numbers: 0, -0.0, 0e5 (no false/off).
pub fn is_zero_num(v: &str) -> bool {
    let t = v.trim(); let l = t.to_ascii_lowercase();
    let b = l.as_bytes(); let mut i = 0; if b.get(i) == Some(&b'-') { i += 1; }
    let z = b[i..].iter().take_while(|&&c| c == b'0').count(); if z == 0 { return false; } i += z;
    if b.get(i) == Some(&b'.') { let z2 = b[i + 1..].iter().take_while(|&&c| c == b'0').count(); if z2 > 0 { i += 1 + z2; } }
    if b.get(i) == Some(&b'e') { let mut j = i + 1; if matches!(b.get(j), Some(b'+' | b'-')) { j += 1; } let d = b[j..].iter().take_while(|c| c.is_ascii_digit()).count(); if d > 0 { i = j + d; } }
    i == b.len()
}

fn header(l: &str) -> Option<(String, String)> {   // ^ {2}(Marvel\/\S+\.uasset)\s+\((\w+)\)\s*$
    let r = l.strip_prefix("  ")?; let tok: String = r.chars().take_while(|&c| !is_ws(c)).collect();
    if !tok.starts_with("Marvel/") || !tok.ends_with(".uasset") || tok.len() < "Marvel/".len() + 1 + ".uasset".len() { return None; }
    let rest = &r[tok.len()..]; let n = lead_ws(rest); if n == 0 { return None; }
    let rest = skip_chars(rest, n).trim_end(); let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return None; }
    Some((tok, inner.to_string()))
}
fn change_line(l: &str) -> Option<Change> {   // ^\s{6}(\S+) (\S+): game (.+?), here (.+?)\s*$
    if lead_ws(l) != 6 { return None; } let r = skip_chars(l, 6);
    let (obj, r) = r.split_once(' ')?; if obj.is_empty() { return None; }
    let gi = r.find(": game ")?; let prop = &r[..gi]; if prop.is_empty() || prop.contains(char::is_whitespace) { return None; }
    let r = &r[gi + 7..]; let mut from = 1;
    while let Some(i) = r.get(from..).and_then(|x| x.find(", here ")).map(|i| i + from) {
        let rest = &r[i + 7..]; let here = if rest.trim_end().is_empty() { rest.chars().next().map_or("", |c| &rest[..c.len_utf8()]) } else { rest.trim_end() };   // (.+?)\s*$ takes one character even if it is a space
        if !here.is_empty() { return Some(Change { obj: obj.into(), prop: prop.into(), game: r[..i].into(), here: here.into() }); }
        from = i + 1;
    }
    None
}

/// `mods overrides MOD --values` text -> the packages it lists
pub fn parse_mod_overrides(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = vec![];
    for l in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        if let Some((p, cls)) = header(l) {
            let kind = match cls.as_str() { "AnimMontage" => "montage".to_string(), "CameraInterp" => "interp".to_string(), _ => plan::asset_kind(&p).map(String::from).unwrap_or_else(|| if is_camera_anim(&p) { "montage".into() } else { "other".into() }) };
            items.push(Item { name: plan::base_name(&p), sub: plan::asset_sub(&p), path: p, cls, kind, ..Default::default() }); continue;
        }
        let Some(cur) = items.last_mut() else { continue };
        if let Some(c) = change_line(l) { cur.changes.push(c); continue; }
        let n = lead_ws(l);
        if n > 0 { let r = skip_chars(l, n); if let Some(d) = r.strip_prefix("and ") { let k = d.bytes().take_while(u8::is_ascii_digit).count(); if k > 0 && d[k..].starts_with(" more") { cur.more = d[..k].parse().unwrap_or(0); continue; } } }
        if n >= 4 { let r = skip_chars(l, 4); if r.to_ascii_lowercase().starts_with("differs") || ci_has(r, "layout") { cur.layout = r.to_string(); } }
    }
    items
}

/// a camera animation by name: an ability montage, or an animation sequence the camera reads offsets from (see montage.js isCameraAnim)
pub fn is_camera_anim(p: &str) -> bool {
    crate::montage::is_camera_anim(p)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Described { pub state: &'static str, pub options: Vec<&'static str>, pub flags: Vec<(&'static str, Option<bool>)> }
pub fn describe(it: &Item) -> Described {
    let leaf = |c: &Change| -> String { let p = c.prop.rsplit('.').next().unwrap_or(""); let mut o = String::new(); let b: Vec<char> = p.chars().collect(); let mut i = 0;
        while i < b.len() { if b[i] == '[' { let mut j = i + 1; while j < b.len() && b[j].is_ascii_digit() { j += 1; } if j > i + 1 && j < b.len() && b[j] == ']' { i = j + 1; continue; } } o.push(b[i]); i += 1; } o };
    match it.kind.as_str() {
        "shake" => { let zeroed = !it.changes.is_empty() && it.changes.iter().all(|c| is_zero(&c.here)); Described { state: if zeroed { "removed" } else { "changed" }, options: vec!["removed", "game"], flags: vec![] } }
        "interp" => {
            let flags: Vec<(&'static str, Option<bool>)> = INTERP_PROPS.iter().map(|&f| (f, it.changes.iter().find(|c| leaf(c) == f).map(|c| !is_zero(&c.here)))).collect();
            Described { state: if flags.iter().any(|(_, v)| *v == Some(false)) { "removed" } else { "game" }, options: vec!["flags", "game"], flags }
        }
        "montage" => Described { state: "removed", options: vec!["removed", "game"], flags: vec![] },
        _ => Described { state: "changed", options: vec!["game"], flags: vec![] },
    }
}

/// the hero a package of the mod belongs to: /AbilitySystem|Characters/[Activity/n/|GameMode/n/]<4 digits>/
pub fn mod_hero(p: &str) -> String {
    for root in ["/AbilitySystem/", "/Characters/"] {
        let mut from = 0;
        while let Some(i) = p[from..].find(root).map(|i| i + from) {
            from = i + 1; let rest = &p[i + root.len()..];
            let mut tries = vec![];
            for pre in ["Activity/", "GameMode/"] { if let Some(r) = rest.strip_prefix(pre) { let d = r.bytes().take_while(u8::is_ascii_digit).count(); if d > 0 && r.as_bytes().get(d) == Some(&b'/') { tries.push(&r[d + 1..]); } } }
            tries.push(rest);
            for r in tries { let b = r.as_bytes(); if b.len() >= 5 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'/' { return r[..4].to_string(); } }
        }
    }
    String::new()
}

#[derive(Debug, Clone, Default)]
pub struct Edit { pub action: String, pub values: Vec<(String, String)>, pub flags: Vec<(String, bool)> }
#[derive(Debug, Clone, PartialEq)]
pub struct Op { pub args: Vec<String>, pub what: String, pub revert: bool, pub sets: Vec<String> }
fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }

/// one edit -> the rivals-cli calls that make it
pub fn ops_for(item: &Item, edit: &Edit, stage: &str) -> Vec<Op> {
    let action = if edit.action == "add" { "removed" } else { edit.action.as_str() };
    let path = plan::norm(&item.path); let filter = path.strip_suffix(".uasset").map(String::from).unwrap_or_else(|| path.clone());
    if action == "game" { let mut a = s(&["asset", "revert"]); a.push(path); a.extend(s(&["--from", stage])); return vec![Op { args: a, what: "back to the game".into(), revert: true, sets: vec![] }]; }
    if item.kind == "montage" { return vec![]; }
    if action == "values" {
        let mut out = vec![];
        for (i, (k, v)) in edit.values.iter().enumerate() {
            let mut parts = k.split('|'); let obj = parts.next().unwrap_or(""); let Some(prop) = parts.next() else { continue }; let val = v.trim();
            if obj.is_empty() || prop.is_empty() || val.is_empty() { continue; }
            let from = if item.tweak && !item.in_mod && i == 0 { "game" } else { stage };
            let mut a = s(&["asset", "set"]); a.push(path.clone()); a.extend(s(&["--from", from, "--into", stage, "--export", obj, "--path", prop, "--value", val]));
            out.push(Op { args: a, what: format!("{prop} = {val}"), revert: false, sets: vec![] });
        } return out;
    }
    let sweep = |cls: &str, sets: Vec<String>, what: &str| { let mut a = s(&["asset", "sweep", "game", "--filter"]); a.push(filter.clone()); a.extend(s(&["--class", cls])); for x in &sets { a.push("--set".into()); a.push(x.clone()); } a.extend(s(&["--into", stage])); Op { args: a, what: what.into(), revert: false, sets } };
    if action == "removed" {
        let (cls, sets): (&str, Vec<String>) = if let Some(sub) = item.sub { let (c, st) = plan::sub_kind(sub); (c, st.iter().map(|x| x.to_string()).collect()) }
            else if item.kind == "shake" { ("LegacyCameraShakePattern", s(&["Amplitude=0", "AmplitudeEnhanced=0", "AnimScale=0"])) }
            else if item.kind == "interp" { ("CameraInterp", INTERP_PROPS.iter().map(|p| format!("{p}=false")).collect()) } else { return vec![] };
        return vec![sweep(cls, sets, "removed")];
    }
    if action == "flags" && item.kind == "interp" {
        let sets: Vec<String> = edit.flags.iter().filter(|(k, _)| INTERP_PROPS.contains(&k.as_str())).map(|(k, v)| format!("{k}={}", if *v { "true" } else { "false" })).collect();
        if sets.is_empty() { return vec![]; } return vec![sweep("CameraInterp", sets, "camera interp switches")];
    }
    vec![]
}

#[derive(Debug, Clone, PartialEq)] pub struct Step { pub status: String, pub name: String, pub desc: String }
/// `mods check` text -> its steps ("  ok   name" followed by a line of detail)
pub fn parse_check(out: &str) -> Vec<Step> {
    let lines: Vec<&str> = out.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect(); let mut steps = vec![];
    for (i, l) in lines.iter().enumerate() {
        let n = lead_ws(l); if !(2..=6).contains(&n) { continue; } let r = skip_chars(l, n);
        let w = r.bytes().take_while(u8::is_ascii_alphabetic).count(); let word = r[..w].to_ascii_lowercase();
        if !matches!(word.as_str(), "ok" | "warn" | "fail") { continue; }
        let rest = &r[w..]; let k = lead_ws(rest); if k == 0 { continue; } let name = skip_chars(rest, k).trim_end(); if name.is_empty() { continue; }
        steps.push(Step { status: word, name: name.into(), desc: lines.get(i + 1).map_or("", |x| x.trim()).to_string() });
    }
    steps
}
