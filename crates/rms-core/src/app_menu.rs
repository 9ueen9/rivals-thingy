//! F8 menu page (channels "fm:*"): the CVars the in-game menu offers, and the ones the mod keeps locked.
//! The list lives in the app's settings (`igCvars`). All of it goes into `RMS_Cvars.txt` in the game's data folder, one entry per CVar: `name|value|min|max|step|hold|label`, joined by `;`.
//! The in-game F8 menu reads it to draw its Graphics rows and writes it back when a value or Hold is changed there; the app takes those changes over (three-way: `fmSeen` is the text the
//! app wrote last, so a file that differs from it was changed in the game). The mod's `RmsCvarLock` script reads the file twice a second, sets back any held CVar the game changed,
//! and writes what the game really has into `RMS_CvarState.txt`, which this page shows. The lock and the menu live in a widget that runs in the lobby and in a match.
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
    let label = { let l: String = sget(v, "label").chars().map(|c| if c == '|' || c == ';' || c == '"' || c.is_control() { ' ' } else { c }).collect(); let l = l.trim().to_string(); if l.is_empty() { name.clone() } else { l.chars().take(40).collect() } };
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
/// what RMS_Cvars.txt holds: `name|value|min|max|step|hold|label` for every CVar, joined by `;`
pub fn file_text(list: &[V]) -> String {
    list.iter().map(|c| format!("{}|{}|{}|{}|{}|{}|{}", sget(c, "name"), fmt_cvar_val(num_of(c.get("value"), 0.0)), fmt_cvar_val(num_of(c.get("min"), 0.0)), fmt_cvar_val(num_of(c.get("max"), 100.0)), fmt_cvar_val(num_of(c.get("step"), 1.0)),
        if c.get("hold").map_or(false, |h| h.truthy()) { "1" } else { "0" }, sget(c, "label"))).collect::<Vec<_>>().join(";")
}
/// the file as the game left it -> (lower-case name, value, hold)
pub fn parse_file(text: &str) -> Vec<(String, f64, bool)> {
    text.split(';').filter_map(|e| { let p: Vec<&str> = e.trim().split('|').collect(); if p.len() < 6 { return None; }
        let v = p[1].trim().parse::<f64>().ok().filter(|f| f.is_finite())?; if clean_cvar_name(p[0]).is_none() { return None; } Some((p[0].trim().to_ascii_lowercase(), v, p[5].trim() == "1")) }).collect()
}
/// the list with what the game changed in the file taken over: the value (kept inside the range) and Hold of each entry it still knows
pub fn merge_game_edits(list: &[V], edits: &[(String, f64, bool)]) -> Vec<V> {
    list.iter().map(|c| {
        let Some((_, v, h)) = edits.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(&sget(c, "name"))) else { return c.clone() };
        let (min, max) = (num_of(c.get("min"), 0.0), num_of(c.get("max"), 100.0));
        let mut o: Vec<(String, V)> = c.obj().iter().filter(|(k, _)| k != "value" && k != "hold").cloned().collect();
        o.push(("value".into(), V::Num(v.clamp(min, max)))); o.push(("hold".into(), V::Bool(*h))); V::Obj(o)
    }).collect()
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
/// what is in the file now and what to write: (text to write, list to keep). A file that is not the text the app wrote last was changed in the game: its values win,
/// the label, range and step stay the app's. `None` as the text means the file is already right.
pub fn plan_sync(list: &[V], seen: &str, file: Option<&str>) -> (Option<String>, Option<Vec<V>>) {
    let mine = file_text(list);
    match file {
        Some(f) if f == mine => (None, None),
        Some(f) if f != seen && !f.trim().is_empty() => { let merged = merge_game_edits(list, &parse_file(f)); let text = file_text(&merged); (if text == f { None } else { Some(text) }, Some(merged)) }
        _ => (Some(mine), None),
    }
}
/// keep RMS_Cvars.txt and the saved list in step; false when the game's folder is not known yet or the file cannot be written
pub fn sync_file(app: &App) -> bool {
    let Some(d) = data_dir(app) else { return false };
    let list = cvars(app); let f = d.join(HOLD_FILE); let file = fs::read_to_string(&f).ok(); let seen = sget(&app.load_settings(), "fmSeen");
    let (write, keep) = plan_sync(&list, &seen, file.as_deref());
    let final_list = keep.clone().unwrap_or(list);
    if keep.is_some() { app.save_settings(&V::obj_of(vec![("igCvars", V::Arr(final_list.clone()))])); }
    let now = match write { Some(t) => { if fs::write(&f, &t).is_err() { return false; } t } None => file.unwrap_or_else(|| file_text(&final_list)) };
    if now != seen { app.save_settings(&V::obj_of(vec![("fmSeen", V::s(&now))])); }
    true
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
    let list = clean_list(arr); app.save_settings(&V::obj_of(vec![("igCvars", V::Arr(list.clone())), ("fmSeen", V::s(&file_text(&list)))]));
    if let Some(d) = data_dir(app) { let _ = fs::write(d.join(HOLD_FILE), file_text(&list)); }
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
    fn list_of(items: Vec<V>) -> Vec<V> { clean_list(&items) }
    fn entry(name: &str, label: &str, value: f64, min: f64, max: f64, hold: bool) -> V { V::obj_of(vec![("name", V::s(name)), ("label", V::s(label)), ("value", V::Num(value)), ("min", V::Num(min)), ("max", V::Num(max)), ("step", V::Num(1.0)), ("hold", V::Bool(hold))]) }
    #[test] fn the_whole_list_reaches_the_mod_with_its_ranges() {
        let list = list_of(vec![
            entry("r.ScreenPercentage", "Render scale", 75.0, 30.0, 100.0, true),
            entry("r.Sharpen", "Sharpen | strong; really", 0.5, 0.0, 2.0, false),
            V::obj_of(vec![("name", V::s("r.Old")), ("value", V::Num(2.0)), ("min", V::Num(0.0)), ("max", V::Num(4.0))]),
            V::obj_of(vec![("name", V::s("R.SCREENPERCENTAGE")), ("value", V::Num(50.0))]),
            V::obj_of(vec![("name", V::s("bad name"))]),
        ]);
        assert_eq!(list.len(), 3, "a repeated name and a bad name are dropped");
        assert_eq!(file_text(&list), "r.ScreenPercentage|75|30|100|1|1|Render scale;r.Sharpen|0.5|0|2|1|0|Sharpen   strong  really;r.Old|2|0|4|1|1|r.Old", "a list from before Hold existed holds everything, and a label cannot break the file");
        assert_eq!(file_text(&[]), "");
        assert_eq!(file_text(&clean_list(&default_cvars())), "r.ScreenPercentage|100|30|100|1|0|Render scale", "the starting list holds nothing until you ask");
        let v = list_of(vec![entry("r.X", "X", 500.0, 0.0, 10.0, true)]);
        assert!(file_text(&v).starts_with("r.X|10|"), "the value stays inside the range");
    }
    #[test] fn reads_what_the_game_wrote_back() {
        let got = parse_file("r.ScreenPercentage|66|30|100|1|1|Render scale;broken;r.Bad|abc|0|1|1|1|x;r.Sharpen|0.5|0|2|1|0|Sharpen;");
        assert_eq!(got, vec![("r.screenpercentage".to_string(), 66.0, true), ("r.sharpen".to_string(), 0.5, false)]);
        assert!(parse_file("").is_empty());
    }
    #[test] fn a_change_in_the_game_wins_over_the_file_but_not_over_the_app() {
        let list = list_of(vec![entry("r.ScreenPercentage", "Render scale", 100.0, 30.0, 100.0, false)]);
        let mine = file_text(&list);
        // nothing changed anywhere
        assert_eq!(plan_sync(&list, &mine, Some(&mine)), (None, None));
        // no file yet, or an empty one: the app writes it
        assert_eq!(plan_sync(&list, "", None).0.as_deref(), Some(mine.as_str()));
        assert_eq!(plan_sync(&list, &mine, Some("")).0.as_deref(), Some(mine.as_str()));
        // the app changed the list: the file still holds what the app wrote before, so the app writes again
        let newer = list_of(vec![entry("r.ScreenPercentage", "Render scale", 80.0, 30.0, 100.0, true)]);
        assert_eq!(plan_sync(&newer, &mine, Some(&mine)).0.as_deref(), Some(file_text(&newer).as_str()));
        // the player changed it in the game: its value and Hold come into the app, the file keeps what the game wrote
        let game = "r.ScreenPercentage|55|30|100|1|1|Render scale";
        let (write, keep) = plan_sync(&list, &mine, Some(game)); assert_eq!(write, None);
        let keep = keep.unwrap(); assert_eq!(num_of(keep[0].get("value"), 0.0), 55.0); assert!(keep[0].get("hold").unwrap().truthy()); assert_eq!(sget(&keep[0], "label"), "Render scale");
        // a value outside the range from the game is held to the range, and the file is put right
        let (write, keep) = plan_sync(&list, &mine, Some("r.ScreenPercentage|500|30|100|1|1|x")); assert_eq!(write.as_deref(), Some("r.ScreenPercentage|100|30|100|1|1|Render scale")); assert_eq!(num_of(keep.unwrap()[0].get("value"), 0.0), 100.0);
        // an entry the game does not mention stays as it was
        let two = list_of(vec![entry("r.A", "A", 1.0, 0.0, 5.0, false), entry("r.B", "B", 2.0, 0.0, 5.0, false)]);
        let (_, keep) = plan_sync(&two, &file_text(&two), Some("r.B|4|0|5|1|1|B")); let keep = keep.unwrap();
        assert_eq!(num_of(keep[0].get("value"), 0.0), 1.0); assert_eq!(num_of(keep[1].get("value"), 0.0), 4.0);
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
