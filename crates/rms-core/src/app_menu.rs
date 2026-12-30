//! F8 menu page (channels "fm:*"): the CVars the in-game menu offers, and the ones the mod keeps locked.
//! The list lives in the app's settings (`igCvars`). The CVars marked Hold go into `RMS_Cvars.txt` in the game's data folder (`name value;name value`). The mod's `RmsCvarLock`
//! script reads that file twice a second, sets back any CVar the game changed, and writes what the game really has into `RMS_CvarState.txt`, which this page shows.
use crate::app_ingame::{age_secs, data_dir, queue, sget};
use crate::ipc::App;
use crate::json::V;
use std::collections::HashMap;
use std::fs;

const HOLD_FILE: &str = "RMS_Cvars.txt";
const SEEN_FILE: &str = "RMS_CvarState.txt";
/// how far the game's value may be from the wanted one and still count as held (the mod uses the same margin)
const SAME: f64 = 0.01;

fn num_of(v: Option<&V>, d: f64) -> f64 { match v { Some(V::Int(i)) => *i as f64, Some(V::Num(f)) if f.is_finite() => *f, Some(V::Str(s)) => s.parse::<f64>().ok().filter(|f| f.is_finite()).unwrap_or(d), _ => d } }
fn default_cvars() -> Vec<V> {
    vec![V::obj_of(vec![("name", V::s("r.ScreenPercentage")), ("label", V::s("Render scale")), ("value", V::Num(100.0)), ("min", V::Num(30.0)), ("max", V::Num(100.0)), ("step", V::Num(1.0)), ("hold", V::Bool(false))])]
}
fn clean_cvar_name(raw: &str) -> Option<String> {
    let n = raw.trim();
    if n.is_empty() || n.len() > 80 { return None; }
    if !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-') { return None; }
    Some(n.to_string())
}
fn fmt_cvar_val(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 { format!("{}", v.round() as i64) }
    else { let s = format!("{v:.4}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }
}
/// the console command line for RMS_Cmd.txt: `cvar,<name> <value>`
pub fn cvar_cmd(name: &str, value: f64) -> Result<String, String> {
    let n = clean_cvar_name(name).ok_or_else(|| "Use a valid CVar name (letters, numbers, dots, underscores, dashes).".to_string())?;
    if !value.is_finite() { return Err("CVar value must be a number.".into()); }
    Ok(format!("cvar,{n} {}", fmt_cvar_val(value)))
}
/// a list entry as the page keeps it; a list from before Hold existed holds everything (that is what the CVars were added for)
fn normalize_cvar(v: &V) -> Option<V> {
    let name = clean_cvar_name(&sget(v, "name"))?;
    let label = { let l = sget(v, "label").trim().to_string(); if l.is_empty() { name.clone() } else { l.chars().take(48).collect() } };
    let mut min = num_of(v.get("min"), 0.0);
    let mut max = num_of(v.get("max"), 100.0);
    if max < min { std::mem::swap(&mut min, &mut max); }
    let step = num_of(v.get("step"), 1.0).abs();
    let step = if step > 0.0 { step } else { 1.0 };
    let value = num_of(v.get("value"), min).clamp(min, max);
    let hold = v.get("hold").map_or(true, |h| h.truthy());
    Some(V::obj_of(vec![("name", V::s(&name)), ("label", V::s(&label)), ("value", V::Num(value)), ("min", V::Num(min)), ("max", V::Num(max)), ("step", V::Num(step)), ("hold", V::Bool(hold))]))
}
fn clean_list(items: &[V]) -> Vec<V> {
    let mut seen: Vec<String> = vec![]; let mut out = vec![];
    for item in items { if let Some(n) = normalize_cvar(item) { let k = sget(&n, "name").to_ascii_lowercase(); if !seen.contains(&k) { seen.push(k); out.push(n); } } }
    out
}
fn cvars(app: &App) -> Vec<V> {
    match app.load_settings().get("igCvars") { Some(V::Arr(list)) => clean_list(list), _ => default_cvars() }
}
/// what RMS_Cvars.txt holds: `name value` for every CVar marked Hold, joined by `;`
pub fn hold_text(list: &[V]) -> String {
    list.iter().filter(|c| c.get("hold").map_or(false, |h| h.truthy())).map(|c| format!("{} {}", sget(c, "name"), fmt_cvar_val(num_of(c.get("value"), 0.0)))).collect::<Vec<_>>().join(";")
}
/// `name=value;name=value` as the mod writes it -> lower-case name to the value the game has
pub fn parse_seen(text: &str) -> HashMap<String, f64> {
    text.split(';').filter_map(|e| { let (n, v) = e.trim().split_once('=')?; let v = v.trim().parse::<f64>().ok().filter(|f| f.is_finite())?; Some((n.trim().to_ascii_lowercase(), v)) }).collect()
}
/// what to tell about one CVar: `off` (not held), `waiting` (the game is not running or has not reported yet), `nolock` (the game runs but this mod build has no lock),
/// `held` (the game has the wanted value) or `reset` (the game has another value and the mod sets it back)
pub fn status_of(hold: bool, alive: bool, lock_runs: bool, want: f64, seen: Option<f64>) -> &'static str {
    if !hold { return "off"; }
    if !alive { return "waiting"; }
    if !lock_runs { return "nolock"; }
    match seen { None => "waiting", Some(v) if (v - want).abs() <= SAME => "held", Some(_) => "reset" }
}
/// write the held list where the mod reads it (only when it differs); false when the game's folder is not known yet or the file cannot be written
pub fn sync_file(app: &App) -> bool {
    let Some(d) = data_dir(app) else { return false };
    let text = hold_text(&cvars(app)); let f = d.join(HOLD_FILE);
    if fs::read_to_string(&f).map_or(false, |old| old == text) { return true; }
    fs::write(&f, text).is_ok()
}

fn state(app: &App) -> Result<V, String> {
    let list = cvars(app); let synced = sync_file(app); let dd = data_dir(app);
    let alive_age = dd.as_ref().and_then(|d| age_secs(&d.join("RMS_Alive.txt"))); let alive = alive_age.map_or(false, |a| a <= 6);
    let seen_age = dd.as_ref().and_then(|d| age_secs(&d.join(SEEN_FILE))); let lock_runs = seen_age.map_or(false, |a| a <= 6);
    let seen = dd.as_ref().and_then(|d| fs::read_to_string(d.join(SEEN_FILE)).ok()).map(|t| parse_seen(&t)).unwrap_or_default();
    let rows: Vec<V> = list.iter().map(|c| {
        let name = sget(c, "name"); let hold = c.get("hold").map_or(false, |h| h.truthy()); let want = num_of(c.get("value"), 0.0); let now = seen.get(&name.to_ascii_lowercase()).copied();
        let st = status_of(hold, alive, lock_runs, want, now);
        let mut o: Vec<(&str, V)> = vec![("name", V::s(&name)), ("label", V::s(&sget(c, "label"))), ("value", V::Num(want)), ("min", c.get("min").cloned().unwrap_or(V::Num(0.0))), ("max", c.get("max").cloned().unwrap_or(V::Num(100.0))), ("step", c.get("step").cloned().unwrap_or(V::Num(1.0))), ("hold", V::Bool(hold)), ("status", V::s(st))];
        if let (true, Some(v)) = (hold && alive && lock_runs, now) { o.push(("now", V::Num(v))); }
        V::obj_of(o)
    }).collect();
    Ok(V::obj_of(vec![("cvars", V::Arr(rows)), ("data", V::obj_of(vec![("found", V::Bool(dd.is_some())), ("alive", V::Bool(alive)), ("age", alive_age.map_or(V::Null, V::Int)), ("synced", V::Bool(synced))])), ("lock", V::Bool(lock_runs))]))
}
fn save(app: &App, a: &V) -> Result<V, String> {
    let V::Arr(arr) = a else { return Err("Expected a list of CVars.".into()) };
    app.save_settings(&V::obj_of(vec![("igCvars", V::Arr(clean_list(arr)))]));
    state(app)
}
fn not_talking() -> String { "The game has not talked to the mod yet, so there is nowhere to send this. Start the game, log in, then press Find in the Connection card of the In-game page.".into() }
/// one CVar, once (the way a CVar that is not held is set)
fn apply(app: &App, a: &V) -> Result<V, String> {
    let cmd = cvar_cmd(&sget(a, "name"), num_of(a.get("value"), f64::NAN))?;
    let (sent, live) = queue(app, &cmd)?; if !sent { return Err(not_talking()); }
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("sent", V::Bool(sent)), ("live", V::Bool(live)), ("cmd", V::s(&cmd))]))
}
fn apply_all(app: &App) -> Result<V, String> {
    let mut cmds = vec![];
    for c in cvars(app) { cmds.push(cvar_cmd(&sget(&c, "name"), num_of(c.get("value"), f64::NAN))?); }
    if cmds.is_empty() { return Err("No CVars to apply.".into()); }
    let (sent, live) = queue(app, &cmds.join(";"))?; if !sent { return Err(not_talking()); }
    Ok(V::obj_of(vec![("ok", V::Bool(true)), ("sent", V::Bool(sent)), ("live", V::Bool(live)), ("count", V::Int(cmds.len() as i64))]))
}

pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "fm:state" => state(app),
        "fm:save" => save(app, &a0),
        "fm:apply" => apply(app, &a0),
        "fm:apply-all" => apply_all(app),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn cvar_commands_are_validated_and_formatted() {
        assert_eq!(cvar_cmd("r.ScreenPercentage", 75.0).unwrap(), "cvar,r.ScreenPercentage 75");
        assert_eq!(cvar_cmd("r.ToneMapper.Sharpen", 0.5).unwrap(), "cvar,r.ToneMapper.Sharpen 0.5");
        assert!(cvar_cmd("r.Bad;cmd", 1.0).is_err());
        assert!(cvar_cmd("r.Bad,cmd", 1.0).is_err());
        assert!(cvar_cmd("", 1.0).is_err());
    }
    #[test] fn only_the_held_cvars_reach_the_mod() {
        let list = clean_list(&[
            V::obj_of(vec![("name", V::s("r.ScreenPercentage")), ("value", V::Num(75.0)), ("min", V::Num(30.0)), ("max", V::Num(100.0)), ("hold", V::Bool(true))]),
            V::obj_of(vec![("name", V::s("r.Sharpen")), ("value", V::Num(0.5)), ("min", V::Num(0.0)), ("max", V::Num(2.0)), ("hold", V::Bool(false))]),
            V::obj_of(vec![("name", V::s("r.Old")), ("value", V::Num(2.0)), ("min", V::Num(0.0)), ("max", V::Num(4.0))]),
            V::obj_of(vec![("name", V::s("R.SCREENPERCENTAGE")), ("value", V::Num(50.0))]),
            V::obj_of(vec![("name", V::s("bad name"))]),
        ]);
        assert_eq!(list.len(), 3, "a repeated name and a bad name are dropped");
        assert_eq!(hold_text(&list), "r.ScreenPercentage 75;r.Old 2", "a list from before Hold existed holds everything");
        assert_eq!(hold_text(&[]), "");
        assert_eq!(hold_text(&clean_list(&default_cvars())), "", "the starting list holds nothing until you ask");
        let v = clean_list(&[V::obj_of(vec![("name", V::s("r.X")), ("value", V::Num(500.0)), ("min", V::Num(0.0)), ("max", V::Num(10.0)), ("hold", V::Bool(true))])]);
        assert_eq!(hold_text(&v), "r.X 10", "the value stays inside the range");
    }
    #[test] fn reads_what_the_game_has() {
        let m = parse_seen("r.ScreenPercentage=75.000000;r.Sharpen=0.500000;broken;r.Bad=abc;");
        assert_eq!(m.len(), 2); assert_eq!(m["r.screenpercentage"], 75.0); assert_eq!(m["r.sharpen"], 0.5);
        assert!(parse_seen("").is_empty());
    }
    #[test] fn says_whether_a_cvar_is_held() {
        assert_eq!(status_of(false, true, true, 75.0, Some(100.0)), "off");
        assert_eq!(status_of(true, false, false, 75.0, None), "waiting");
        assert_eq!(status_of(true, true, false, 75.0, None), "nolock");
        assert_eq!(status_of(true, true, true, 75.0, None), "waiting");
        assert_eq!(status_of(true, true, true, 75.0, Some(75.004)), "held");
        assert_eq!(status_of(true, true, true, 75.0, Some(100.0)), "reset");
    }
}
