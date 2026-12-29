//! Display page, "In-game list": builds a mod that adds your sizes (and their aspect ratios) to the game's dropdowns can raise the Custom FPS Cap and can add FXAA to Anti-Aliasing (channel "ds:mod").
use crate::ipc::App;
use crate::json::V;
use std::fs;

const MOD: &str = "FPSCap_9999999_P";
const TABLE: &str = "/Game/Marvel/Data/DataTable/UI/Setting/GameUserSettingPlatform/GraphicSetting_Default/GraphicSettingEntryTable_Default";
const NAME: &str = "GraphicSettingEntryTable_Default";
const RANGE: &str = "OptionRange_18_7EF652294079F65CEA4DCD821B1190D8";
/// the sizes the game's list already has
const GAME: [(i64, i64); 11] = [(3840, 2160), (2560, 1440), (2560, 1080), (1920, 1080), (1280, 720), (3840, 2400), (2560, 1600), (1920, 1200), (5160, 2160), (1280, 800), (3440, 1440)];

fn gcd(a: i64, b: i64) -> i64 { if b == 0 { a } else { gcd(b, a % b) } }
/// None when the game's Aspect Ratio list already covers the size (16:9, 16:10, 21:9)
fn new_ratio(x: i64, y: i64) -> Option<(i64, i64)> {
    let r = x * 1000 / y;
    if (1760..=1795).contains(&r) || (1590..=1610).contains(&r) || (2300..=2450).contains(&r) { return None; }
    let g = gcd(x, y); Some((x / g, y / g))
}
fn op(row: &str, path: &str, rest: String) -> String { format!("{{\"export\":\"{NAME}\",\"row\":\"{row}\",\"path\":\"{RANGE}.{path}\",{rest}}}") }
/// a new entry in a dropdown: the key first, then its text
fn entry(e: &mut Vec<String>, row: &str, key: usize, text: String) {
    e.push(op(row, "Options", format!("\"op\":\"insert\",\"key\":\"{key}\"")));
    e.push(op(row, &format!("Options{{{key}}}"), format!("\"op\":\"set\",\"text\":\"INVTEXT(\\\"{text}\\\")\"")));
}
/// the edit file for `rivals-cli asset apply`; None when there is nothing to change. It starts from the game's copy, so FPS off puts the game's limit back.
pub fn edit_file(sizes: &[(i64, i64)], fps: Option<i64>, fxaa: bool) -> Option<String> {
    let mut e = vec![];
    // the game's list skips 1, which is FXAA in r.AntiAliasingMethod
    if fxaa { entry(&mut e, "AntiAliasing", 1, "FXAA".into()); }
    if let Some(max) = fps { for row in ["MaxFPSCustom", "MaxFPSLobbyCustom"] { e.push(op(row, "MaxValue", format!("\"op\":\"set\",\"text\":\"{max}\""))); } }
    let (mut seen, mut ratios, mut key) = (GAME.to_vec(), vec![], 11);
    for &(x, y) in sizes {
        if seen.contains(&(x, y)) { continue; }
        seen.push((x, y)); entry(&mut e, "Resolution", key, format!("{x}x{y}")); key += 1;
        if let Some(r) = new_ratio(x, y) { if !ratios.contains(&r) { entry(&mut e, "AspectRatio", 3 + ratios.len(), format!("{}:{}", r.0, r.1)); ratios.push(r); } }
    }
    if e.is_empty() { return None; }
    Some(format!("{{\"asset\":\"{TABLE}\",\"from\":\"game\",\"into\":\"{MOD}\",\"overwrite\":true,\"edits\":{{\"paths\":[\n{}\n]}}}}", e.join(",\n")))
}
fn build(app: &App, a: &V) -> Result<(), String> {
    if crate::launcher::state(app).get("running").map_or(false, |r| r.truthy()) { return Err("Close Marvel Rivals first.".into()); }
    let sizes: Vec<(i64, i64)> = a.get("sizes").map(|s| s.arr().to_vec()).unwrap_or_default().iter()
        .filter_map(|s| { let (x, y) = s.str()?.split_once('x')?; Some((x.parse().ok()?, y.parse().ok()?)) })
        .filter(|&(x, y)| (800..=16384).contains(&x) && (600..=16384).contains(&y)).collect();
    let fps = a.get("fps").map_or(false, |v| v.truthy()).then(|| a.get("max").and_then(|m| m.int()).unwrap_or(1000).clamp(241, 1000));
    let fxaa = a.get("fxaa").map_or(false, |v| v.truthy());
    let Some(json) = edit_file(&sizes, fps, fxaa) else { return Err(format!("Nothing to build. To undo, switch off or delete the {MOD} mod.")) };
    let dir = app.user_dir().join("display"); let file = dir.join("game-list.json");
    fs::create_dir_all(&dir).and_then(|_| fs::write(&file, json)).map_err(|e| format!("Could not write the edit file: {e}"))?;
    let cli = app.make_cli("display")?; let path = file.to_string_lossy();
    for dry in [Some("--dry-run"), None] {
        let mut args: Vec<&str> = vec!["asset", "apply", &path]; args.extend(dry);
        let r = cli.run(&args, false); if !r.error.is_empty() { return Err(r.error); }
    }
    Ok(())
}
/// { sizes: ["1440x1080", ..], fps, max, build } -> the page state. The list is always saved; with `build` the mod is made from it.
pub fn run(app: &App, a: &V) -> Result<V, String> {
    app.save_settings(&V::obj_of(vec![("dsGameMod", a.clone())]));
    if a.get("build").map_or(false, |v| v.truthy()) { build(app, a)?; }
    Ok(crate::app_display::state(app))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_ratio_is_added_once_and_listed_sizes_are_left_out() {
        let j = edit_file(&[(1440, 1080), (1600, 1200), (1920, 1080)], None, false).unwrap();
        assert_eq!((j.matches("\"insert\"").count(), crate::cli::parse_json_docs(&j).len()), (3, 1));
        assert!(edit_file(&[(1920, 1080)], None, false).is_none());
    }
    #[test]
    fn fxaa_goes_into_the_anti_aliasing_list_as_key_1() {
        let j = edit_file(&[], None, true).unwrap();
        assert_eq!((j.matches("\"insert\"").count(), crate::cli::parse_json_docs(&j).len()), (1, 1));
        assert!(j.contains("\"row\":\"AntiAliasing\"") && j.contains("Options{1}") && j.contains("FXAA"));
    }
}
