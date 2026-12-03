//! Conflicts page, the pure part (port of lib/conflicts.js): the `rivals-cli mods conflicts --assets --json` document -> a clean report -> classified
//! (merged by design vs real). Index 0 of every mod list is the mod whose copy of the file the game uses.
use crate::json::V;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

/// JavaScript truthiness (an empty array or object is truthy, unlike Python)
fn js_truthy(v: &V) -> bool { match v { V::Null => false, V::Bool(b) => *b, V::Int(i) => *i != 0, V::Num(f) => *f != 0.0 && !f.is_nan(), V::Str(s) => !s.is_empty(), V::Arr(_) | V::Obj(_) => true } }
/// String(v)
fn js_string(v: &V) -> String {
    match v {
        V::Null => "null".into(), V::Bool(b) => b.to_string(), V::Int(i) => i.to_string(), V::Str(s) => s.clone(),
        V::Num(f) => if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21 { format!("{}", *f as i128) } else { format!("{f}") },
        V::Arr(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        V::Obj(_) => "[object Object]".into(),
    }
}
/// Number(v) || 0
fn js_number(v: &V) -> f64 {
    let n = match v { V::Int(i) => *i as f64, V::Num(f) => *f, V::Bool(b) => *b as i64 as f64, V::Str(s) => s.trim().parse::<f64>().unwrap_or(if s.trim().is_empty() { 0.0 } else { f64::NAN }), _ => 0.0 };
    if n.is_nan() { 0.0 } else { n }
}
/// JavaScript compares strings by UTF-16 code unit
fn cmp16(a: &str, b: &str) -> Ordering { a.encode_utf16().cmp(b.encode_utf16()) }
fn lower(s: &str) -> String { s.to_lowercase() }

/// `Name_9999999_P.pak`, `sub/Name_100_P.utoc.disabled` -> `Name_9999999_P` (a `\` counts as a folder separator)
pub fn base_name(n: &str) -> String {
    let s = n.replace('\\', "/"); let last = s.rsplit('/').next().unwrap_or("").to_string(); let b = last.as_bytes(); let mut end = b.len();
    if end >= 9 && b[end - 9..end].eq_ignore_ascii_case(b".disabled") { end -= 9; }
    for e in [".pak", ".utoc", ".ucas"] { if end >= e.len() && b[end - e.len()..end].eq_ignore_ascii_case(e.as_bytes()) { end -= e.len(); break; } }
    last[..end].to_string()
}
pub fn name_key(n: &str) -> String { lower(&base_name(n)) }
/// the patch number of `..._<number>_P` (-1 when the name has none: it sits below every patch)
pub fn prio(n: &str) -> f64 {
    let b = base_name(n); let l = b.as_bytes(); if l.len() < 4 || !(l[l.len() - 1] == b'P' || l[l.len() - 1] == b'p') || l[l.len() - 2] != b'_' { return -1.0; }
    let mut i = l.len() - 2; let end = i; while i > 0 && l[i - 1].is_ascii_digit() { i -= 1; }
    if i == end || i == 0 || l[i - 1] != b'_' { return -1.0; }
    b[i..end].parse::<f64>().unwrap_or(-1.0)
}
/// sort comparator: the mod that wins comes first (highest patch number; with the same number the name that sorts first)
pub fn load_order(a: &str, b: &str) -> Ordering {
    let d = prio(b) - prio(a); if d < 0.0 { return Ordering::Less; } if d > 0.0 { return Ordering::Greater; }
    cmp16(&name_key(a), &name_key(b))
}

/// the document of `mods conflicts --assets --json` -> { mods_scanned, asset_conflicts: [{asset, mods, overrides_game}], groups }, or an error
pub fn parse_report(doc: &V) -> Result<V, String> {
    let Some(V::Arr(list)) = doc.get("asset_conflicts") else { return Err("rivals-cli returned no conflict report".into()) };
    let mut out = vec![];
    for c in list {
        let (Some(asset), Some(V::Arr(mods))) = (c.get("asset"), c.get("mods")) else { continue };
        if !js_truthy(asset) || mods.len() < 2 { continue; }
        let mut m: Vec<String> = mods.iter().map(js_string).collect(); m.sort_by(|a, b| load_order(a, b));
        out.push(V::obj_of(vec![("asset", V::s(&js_string(asset))), ("mods", V::strs(&m)), ("overrides_game", V::Bool(c.get("overrides_game").map_or(false, js_truthy)))]));
    }
    let n = js_number(doc.get("mods_scanned").unwrap_or(&V::Null));
    let groups = match doc.get("groups") { Some(g @ V::Arr(_)) => g.clone(), _ => V::Arr(vec![]) };
    Ok(V::obj_of(vec![("mods_scanned", if n.fract() == 0.0 && n.abs() < 9e15 { V::Int(n as i64) } else { V::Num(n) }), ("asset_conflicts", V::Arr(out)), ("groups", groups)]))
}
/// the report document among the documents the CLI printed
pub fn find_doc(docs: &[V]) -> Option<&V> { docs.iter().find(|d| matches!(d, V::Obj(_)) && matches!(d.get("asset_conflicts"), Some(V::Arr(_)))) }

/// the mods No Shake installs: its name, and the `...Anim` variant of the old two-mod layout
pub fn no_shake_names(mod_name: &str) -> Vec<String> {
    let n = base_name(mod_name); if n.is_empty() { return vec![]; }
    let b = n.as_bytes(); let l = b.len();
    // /^(.*)(_\d+_P)$/i
    if l >= 4 && (b[l - 1] | 0x20) == b'p' && b[l - 2] == b'_' {
        let end = l - 2; let mut i = end; while i > 0 && b[i - 1].is_ascii_digit() { i -= 1; }
        if i < end && i > 0 && b[i - 1] == b'_' { let cut = i - 1; return vec![n.clone(), format!("{}Anim{}", &n[..cut], &n[cut..])]; }
    }
    vec![n]
}
/// the Skin Swap mods the app recorded: swap-mods.json {names:[...]} and swap-sfx.json {entries:[{name}]}
pub fn read_swap_names(dir: &Path) -> Vec<String> {
    let rd = |f: &str| std::fs::read_to_string(dir.join(f)).ok().and_then(|t| crate::json::parse(&t).ok());
    let mut out: Vec<String> = vec![]; let mut seen: HashSet<String> = HashSet::new();
    let mut add = |s: String| { if seen.insert(s.clone()) { out.push(s); } };
    if let Some(a) = rd("swap-mods.json") { if let Some(V::Arr(n)) = a.get("names") { for x in n { add(js_string(x)); } } }
    if let Some(b) = rd("swap-sfx.json") { if let Some(V::Arr(e)) = b.get("entries") { for x in e { if let Some(n) = x.get("name") { if js_truthy(n) { add(js_string(n)); } } } } }
    out
}

struct Row { name: String, files: i64, wins: i64, overridden: i64, merged: i64, with: Vec<String> }
fn item(asset: &str, mods: &[String], og: bool) -> V { V::obj_of(vec![("asset", V::s(asset)), ("mods", V::strs(mods)), ("overridesGame", V::Bool(og))]) }

/// report (from parse_report) + the names No Shake and Skin Swap install -> { merged, real, mods, scanned, summary }
pub fn classify(report: &V, ns: &[String], sw: &[String]) -> V {
    let nsk: HashSet<String> = ns.iter().map(|x| name_key(x)).collect(); let swk: HashSet<String> = sw.iter().map(|x| name_key(x)).collect();
    struct C { asset: String, mods: Vec<String>, og: bool }
    let (mut merged, mut real): (Vec<C>, Vec<C>) = (vec![], vec![]);
    for c in report.get("asset_conflicts").map(|a| a.arr()).unwrap_or(&[]) {
        let mods: Vec<String> = c.get("mods").map(|m| m.arr().iter().map(|x| x.str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        let keys: Vec<String> = mods.iter().map(|m| name_key(m)).collect();
        let it = C { asset: c.get("asset").and_then(|x| x.str()).unwrap_or("").to_string(), mods, og: c.get("overrides_game").and_then(|x| x.bool()).unwrap_or(false) };
        if keys.iter().any(|k| nsk.contains(k)) && keys.iter().all(|k| nsk.contains(k) || swk.contains(k)) { merged.push(it) } else { real.push(it) }
    }
    let mut rows: Vec<(String, Row)> = vec![];
    let row = |rows: &mut Vec<(String, Row)>, n: &str| -> usize {
        let k = name_key(n); if let Some(i) = rows.iter().position(|r| r.0 == k) { return i; }
        rows.push((k, Row { name: base_name(n), files: 0, wins: 0, overridden: 0, merged: 0, with: vec![] })); rows.len() - 1
    };
    for c in &real { for (i, m) in c.mods.iter().enumerate() {
        let r = row(&mut rows, m); let r = &mut rows[r].1; r.files += 1; if i == 0 { r.wins += 1 } else { r.overridden += 1 }
        for o in &c.mods { if o != m { let b = base_name(o); if !r.with.contains(&b) { r.with.push(b); } } }
    } }
    for c in &merged { for m in &c.mods { let r = row(&mut rows, m); rows[r].1.merged += 1; } }
    let mut mods: Vec<Row> = rows.into_iter().map(|(_, mut r)| { r.with.sort_by(|a, b| cmp16(&lower(a), &lower(b))); r }).collect();
    mods.sort_by(|a, b| b.files.cmp(&a.files).then(b.merged.cmp(&a.merged)).then(cmp16(&lower(&a.name), &lower(&b.name))));
    let by_count = |a: &C, b: &C| b.mods.len().cmp(&a.mods.len()).then(cmp16(&a.asset, &b.asset));
    real.sort_by(by_count); merged.sort_by(by_count);
    let scanned = report.get("mods_scanned").map(js_number).unwrap_or(0.0);
    let sc = if scanned.fract() == 0.0 { format!("{}", scanned as i64) } else { format!("{scanned}") };
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let summary = if scanned < 2.0 { format!("{sc} switched-on mod{} in ~mods: at least two are needed for a conflict.", if scanned == 1.0 { "" } else { "s" }) }
        else if real.is_empty() && merged.is_empty() { format!("No file is carried by more than one of the {sc} switched-on mods.") }
        else { format!("{} conflicting file{}{} across {sc} switched-on mods.", real.len(), plural(real.len()), if merged.is_empty() { String::new() } else { format!(", {} merged (Skin Swap + No Shake)", merged.len()) }) };
    let items = |v: &[C]| V::Arr(v.iter().map(|c| item(&c.asset, &c.mods, c.og)).collect());
    let mods_v = V::Arr(mods.iter().map(|r| V::obj_of(vec![("name", V::s(&r.name)), ("files", V::Int(r.files)), ("wins", V::Int(r.wins)), ("overridden", V::Int(r.overridden)), ("merged", V::Int(r.merged)), ("with", V::strs(&r.with))])).collect());
    V::obj_of(vec![("merged", items(&merged)), ("real", items(&real)), ("mods", mods_v), ("scanned", if scanned.fract() == 0.0 { V::Int(scanned as i64) } else { V::Num(scanned) }), ("summary", V::s(&summary))])
}
