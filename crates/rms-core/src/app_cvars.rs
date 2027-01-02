//! CVars page: runs the CVar slider builder (resources/cvars/cvar_mod.py, unchanged) on the page's list. Channels cv:*.
use crate::{ipc::App, json::V};
use std::{fs, path::PathBuf, process::Command};
const SCRIPT: &[u8] = include_bytes!("../resources/cvars/cvar_mod.py");
const LIST: &str = include_str!("../resources/cvars/cvars.txt");
const TEMPLATE: [(&str, &[u8]); 3] = [("pak", include_bytes!("../resources/cvars/_LatTest_9999999_P.pak")), ("ucas", include_bytes!("../resources/cvars/_LatTest_9999999_P.ucas")), ("utoc", include_bytes!("../resources/cvars/_LatTest_9999999_P.utoc"))];
fn dir(app: &App) -> PathBuf { app.paths.data_dir.join("cvars") }
fn state(app: &App) -> V {
    let t = fs::read_to_string(dir(app).join("cvars.txt")).unwrap_or_else(|_| LIST.into());
    let rows = t.trim_start_matches('\u{feff}').lines().map(|l| l.split('#').next().unwrap_or("").split('|').map(|x| V::s(x.trim())).collect::<Vec<_>>()).filter(|r| r.len() == 6).map(V::Arr).collect();
    V::obj_of(vec![("cvars", V::Arr(rows))])
}
fn save(app: &App, rows: &V, build: bool) -> Result<V, String> {
    let mut text = String::from("# cvar | label | min | max | step | reset value\n"); let mut seen = vec![];
    for r in rows.arr() {
        let c: Vec<&str> = r.arr().iter().map(|x| x.str().unwrap_or("").trim()).collect();
        if c.len() != 6 || c[0].is_empty() || !c[0].chars().all(|x| x.is_ascii_alphanumeric() || x == '.' || x == '_') { return Err("CVar name: letters, numbers, . and _ only.".into()); }
        if c[1].is_empty() || c[1].contains(['"', '|', '#', '\n']) { return Err(format!("{}: needs a label, without \" | or #.", c[0])); }
        let n: Vec<f64> = c[2..].iter().filter_map(|x| x.parse::<f64>().ok().filter(|v| v.is_finite())).collect();
        if n.len() != 4 || !(n[0] < n[1] && n[2] > 0.0 && n[0] <= n[3] && n[3] <= n[1]) { return Err(format!("{}: need Min below Max, Step above 0, Default between them.", c[0])); }
        if seen.contains(&c[0].to_ascii_lowercase()) { return Err(format!("{} is in the list twice.", c[0])); }
        seen.push(c[0].to_ascii_lowercase()); text += &(c.join(" | ") + "\n");
    }
    if seen.is_empty() { return Err("Add at least one slider.".into()); }
    let d = dir(app); let io = |e: std::io::Error| e.to_string();
    fs::create_dir_all(&d).map_err(io)?; fs::write(d.join("cvars.txt"), text).map_err(io)?;
    if !build { return Ok(V::s("Saved.")); }
    fs::write(d.join("cvar_mod.py"), SCRIPT).map_err(io)?;
    for (ext, b) in TEMPLATE { fs::write(d.join(format!("_LatTest_9999999_P.{ext}")), b).map_err(io)?; }
    let env = app.env(); let get = |k: &str| env.get(k).and_then(|v| v.str()).unwrap_or("").to_string();
    let _ = fs::remove_file(d.join("app.usmap"));
    if !get("usmap").is_empty() { fs::copy(get("usmap"), d.join("app.usmap")).map_err(io)?; }
    for (py, pre) in [("py", Some("-3")), ("python", None)] {
        let mut c = Command::new(py); c.args(pre).arg(d.join("cvar_mod.py")).arg(get("gameRoot")).env("RIVALS_CLI", get("exe")).env("PYTHONIOENCODING", "utf-8");
        #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
        let Ok(o) = c.output() else { continue };
        let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).trim().to_string();
        return if o.status.success() { Ok(V::s(&out)) } else { Err(out) };
    }
    Err("Python was not found. Install Python 3, then build again.".into())
}
pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    Some(match ch {
        "cv:state" => Ok(state(app)),
        "cv:save" => save(app, a.first().unwrap_or(&V::Null), a.get(1).and_then(|v| v.bool()).unwrap_or(false)),
        _ => return None,
    })
}
