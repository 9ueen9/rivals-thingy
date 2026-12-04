//! No Shake (features/noshake/ipc.js + build.js and helpers): its channels, autoCheck and autoSfx.
use crate::ipc::App;
use crate::json::V;
use std::sync::Arc;

/// Some(answer) when the channel belongs to this page, None otherwise
pub fn route(_app: &App, _ch: &str, _a: &[V]) -> Option<Result<V, String>> { None }
/// a few seconds after the window opened
pub fn on_start(_app: &Arc<App>) {}
/// what settings:get adds for this page (core.js extras)
pub fn extras(_app: &App) -> Vec<(&'static str, V)> { vec![] }
/// ability names of the given heroes (shared with No Impact's Edit tab); filled in with the No Shake port
pub fn ability_names_for(app: &App, _feature: &str, _heroes: &[String]) -> Result<V, String> {
    let have = app.read_json(&app.user_dir().join("ni-ability-names.json"));
    Ok(V::obj_of(vec![("names", if matches!(have, V::Obj(_)) { have } else { V::Obj(vec![]) }), ("read", V::Int(0))]))
}
