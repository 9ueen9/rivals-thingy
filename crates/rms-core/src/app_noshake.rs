//! No Shake (features/noshake/ipc.js + abilitynames.js): scan the camera files of the heroes in scope, per-ability switches, build / verify / install, update detection,
//! the Edit tab and Skin Swap's sounds inside the montages. Channels prefixed "ns:" (plus the shell's roles / portraits / ability icons).
use crate::app_noimpact as nia;
use crate::cli::Cli;
use crate::edit::{self, Item};
use crate::extract::{self as x, Event};
use crate::install;
use crate::ipc::App;
use crate::json::{self, V};
use crate::ns_build;
use crate::ns_edit::{self, EditReq};
use crate::ns_montage as nm;
use crate::ns_util::{self as u, dur, Rec, SwapSfx};
use crate::plan::{self, Ability, Asset, HeroPlan, Plan};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

const F: &str = "noshake";
const CACHE_V: i64 = 7;
const ROLES_JSON: &str = include_str!("../../../app/shared/roles.json");

struct Scan { plan: Option<Plan>, sig: String, hash: String, at: i64 }
static S: Mutex<Scan> = Mutex::new(Scan { plan: None, sig: String::new(), hash: String::new(), at: 0 });
fn sc() -> MutexGuard<'static, Scan> { S.lock().unwrap_or_else(|p| p.into_inner()) }
/// what the last Read mod showed (the files in the mod and the ones it lacks), so Apply does not read the mod again
struct EditC { m: String, items: Vec<Item> }
static EDITC: Mutex<EditC> = Mutex::new(EditC { m: String::new(), items: Vec::new() });
/// what the installed mod holds (its container index), kept until the mod changes
struct Pk { key: String, list: Vec<String>, ok: bool, at: i64 }
static PK: Mutex<Pk> = Mutex::new(Pk { key: String::new(), list: Vec::new(), ok: false, at: 0 });

fn sget(s: &V, k: &str) -> String { match s.get(k) { Some(V::Str(x)) => x.clone(), Some(V::Int(i)) => i.to_string(), _ => String::new() } }
fn flag(s: &V, k: &str) -> bool { s.get(k).map_or(false, |x| x.truthy()) }
fn strs_of(v: Option<&V>) -> Vec<String> { v.map(|a| a.arr().iter().filter_map(|x| x.str().map(String::from)).collect()).unwrap_or_default() }
fn log(app: &App, line: &str, level: &str) { app.task_emit(F, App::event_v(&Event::Log { line: line.to_string(), level: level.to_string() })); }
fn emit_to<'a>(app: &'a App, feat: &'a str) -> impl Fn(Event) + Sync + 'a { move |e| app.task_emit(feat, App::event_v(&e)) }
fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
fn ok_obj(v: Vec<(&str, V)>) -> Result<V, String> { Ok(V::obj_of(v)) }
fn heroes(app: &App) -> HashMap<String, String> { nia::heroes(app) }
fn hero_name(h: &HashMap<String, String>, id: &str) -> String { h.get(id).cloned().unwrap_or_else(|| format!("Hero {id}")) }
fn hero_or_id(h: &HashMap<String, String>, id: &str) -> String { h.get(id).cloned().unwrap_or_else(|| id.to_string()) }
/// the whole roster: every hero in the app's hero list (each hero's montages are read from the game, nothing is stored per hero)
fn default_heroes(app: &App) -> Vec<String> { let mut v: Vec<String> = heroes(app).into_keys().collect(); v.sort(); v }
fn user_file(app: &App, n: &str) -> PathBuf { app.user_dir().join(n) }
fn swap_sfx_file(app: &App) -> PathBuf { user_file(app, "swap-sfx.json") }
fn state(app: &App) -> V { app.read_json(&user_file(app, "noshake-state.json")) }
fn game_sig(app: &App) -> String { let e = app.env(); if flag(&e, "gameFound") { x::signature(&x::list_containers(&sget(&e, "gameRoot"), true)) } else { String::new() } }
fn set_of(s: &V, k: &str) -> HashSet<String> { strs_of(s.get(k)).into_iter().collect() }
fn vadd(v: &mut Vec<String>, x: &str) { if !v.iter().any(|a| a == x) { v.push(x.to_string()); } }
fn vdel(v: &mut Vec<String>, x: &str) { v.retain(|a| a != x); }
fn backup_dir(app: &App, s: &V) -> String { let b = sget(s, "backupDir"); if b.is_empty() { app.user_dir().join("backups").to_string_lossy().to_string() } else { b } }
fn strip_ext_ci(p: &str) -> String { let l = p.to_ascii_lowercase(); if l.ends_with(".uasset") { p[..p.len() - 7].to_string() } else { p.to_string() } }
fn st_str(st: &V, k: &str) -> Option<String> { match st.get(k) { Some(V::Str(s)) => Some(s.clone()), _ => None } }
fn interp_on(s: &V) -> bool { !matches!(s.get("nsInterp"), Some(V::Bool(false))) }

/// everything about camera movement that changes what a build contains: the global switch and the zero lists
fn interp_tok(s: &V) -> String {
    let mut h = strs_of(s.get("nsInterpHeroZero")); h.sort(); let mut a = strs_of(s.get("nsInterpZero")); a.sort();
    format!("{}|{}|{}", if interp_on(s) { 1 } else { 0 }, h.join(","), a.join(","))
}
/// old state files held just the boolean
fn st_interp(st: &V) -> Option<String> { match st.get("interp") { Some(V::Bool(b)) => Some(format!("{}||", if *b { 1 } else { 0 })), Some(V::Str(s)) => Some(s.clone()), _ => None } }

// ---------------------------------------------------------------------------------------------------- the plan, saved as plain JSON
fn kind_of(s: &str) -> &'static str { match s { "shake" => "shake", "interp" => "interp", _ => "montage" } }
fn sub_of(s: &str) -> Option<&'static str> { match s { "curve" => Some("curve"), "weapon" => Some("weapon"), _ => None } }
fn ty_of(s: &str) -> &'static str { match s { "Shared" => "Shared", "Team-Up" => "Team-Up", _ => "Ability" } }
fn counts_v(c: &[usize; 3]) -> V { V::obj_of(vec![("shake", V::Int(c[0] as i64)), ("interp", V::Int(c[1] as i64)), ("montage", V::Int(c[2] as i64))]) }
fn slot_v(s: &Option<(u32, u32)>) -> V { s.map_or(V::Null, |(a, b)| V::obj_of(vec![("slot", V::Int(a as i64)), ("variant", V::Int(b as i64))])) }
fn plan_to_v(p: &Plan) -> V {
    V::obj_of(vec![("total", V::Int(p.total as i64)), ("heroes", V::Arr(p.heroes.iter().map(|h| V::obj_of(vec![("hero", V::s(&h.hero)), ("abilities", V::Arr(h.abilities.iter().map(|a| {
        V::obj_of(vec![("key", V::s(&a.key)), ("hero", V::s(&a.hero)), ("dirId", V::s(&a.dir_id)), ("gas", V::Bool(a.gas)), ("dir", V::s(&a.dir)), ("montageOnly", V::Bool(a.montage_only)), ("misc", V::Bool(a.misc)), ("miscLabel", V::s(&a.misc_label)),
            ("counts", counts_v(&a.counts)), ("label", V::s(&a.label)), ("nameZh", V::s(&a.name_zh)), ("named", V::Bool(a.named)), ("slot", slot_v(&a.slot)), ("type", V::s(a.ty)),
            ("assets", V::Arr(a.assets.iter().map(|s| { let mut o = vec![("path", V::s(&s.path)), ("name", V::s(&s.name)), ("kind", V::s(s.kind))];
                if s.key != plan::key_of(&s.path) { o.push(("key", V::s(&s.key))); } if let Some(d) = &s.dir { o.push(("dir", V::s(d))); } if let Some(b) = s.sub { o.push(("sub", V::s(b))); } if let Some(h) = &s.hero { o.push(("hero", V::s(h))); } V::obj_of(o) }).collect()))])
    }).collect()))])).collect()))])
}
fn plan_from_v(v: &V) -> Option<Plan> {
    let hs = v.get("heroes")?; let mut heroes = vec![];
    for h in hs.arr() {
        let mut abilities = vec![];
        for a in h.get("abilities")?.arr() {
            let assets = a.get("assets")?.arr().iter().map(|s| { let path = sget(s, "path"); Asset { key: s.get("key").and_then(|k| k.str()).map(String::from).unwrap_or_else(|| plan::key_of(&path)), name: sget(s, "name"), kind: kind_of(&sget(s, "kind")),
                dir: s.get("dir").and_then(|d| d.str()).map(String::from), sub: s.get("sub").and_then(|d| d.str()).and_then(sub_of), hero: s.get("hero").and_then(|d| d.str()).map(String::from), path } }).collect();
            let c = |k: &str| a.get("counts").and_then(|c| c.get(k)).and_then(|n| n.int()).unwrap_or(0) as usize;
            let slot = a.get("slot").and_then(|s| Some((s.get("slot")?.int()? as u32, s.get("variant")?.int()? as u32)));
            abilities.push(Ability { key: sget(a, "key"), hero: sget(a, "hero"), dir_id: sget(a, "dirId"), gas: flag(a, "gas"), dir: sget(a, "dir"), assets, montage_only: flag(a, "montageOnly"), misc: flag(a, "misc"), misc_label: sget(a, "miscLabel"),
                counts: [c("shake"), c("interp"), c("montage")], label: sget(a, "label"), name_zh: sget(a, "nameZh"), named: flag(a, "named"), slot, ty: ty_of(&sget(a, "type")) });
        }
        heroes.push(HeroPlan { hero: sget(h, "hero"), abilities });
    }
    Some(Plan { heroes, total: v.get("total").and_then(|t| t.int()).unwrap_or(0) as usize })
}
fn cache_file(app: &App) -> PathBuf { user_file(app, "noshake-scan.json") }
fn roster_sig(app: &App) -> String { crate::sha1::sha1_hex(default_heroes(app).join(",").as_bytes())[..12].to_string() }
fn save_scan(app: &App, p: &Plan, sig: &str) {
    if sig.is_empty() { return; }
    let v = V::obj_of(vec![("v", V::Int(CACHE_V)), ("sig", V::s(sig)), ("roster", V::s(&roster_sig(app))), ("at", V::Int(now_ms())), ("plan", plan_to_v(p))]);
    if let Err(e) = fs::write(cache_file(app), v.dump()) { app.crash_log(&format!("noshake scan cache save {e}")); }
}
fn load_scan(app: &App) -> Option<(Plan, String, i64)> {
    let sig = game_sig(app); if sig.is_empty() { return None; }
    let c = json::parse(&fs::read_to_string(cache_file(app)).ok()?).ok()?;
    if c.get("v").and_then(|v| v.int()) != Some(CACHE_V) || sget(&c, "sig") != sig || sget(&c, "roster") != roster_sig(app) { return None; }
    let mut p = plan_from_v(c.get("plan")?)?; u::apply_names(&mut p, &HashMap::new(), &u::english());          // English names are applied on every load
    Some((p, sig, c.get("at").and_then(|a| a.int()).unwrap_or(0)))
}
/// the plan to use: the one in memory or the saved one while the game files are unchanged
fn use_saved(app: &App) -> bool {
    { let g = sc(); if g.plan.is_some() && !g.sig.is_empty() && g.sig == game_sig(app) { return true; } }
    let Some((p, sig, at)) = load_scan(app) else { return false };
    let h = plan::plan_hash(&p); let mut g = sc(); g.plan = Some(p); g.sig = sig; g.hash = h; g.at = at; true
}
fn set_scan(app: &App, p: Plan) { let sig = game_sig(app); let h = plan::plan_hash(&p); save_scan(app, &p, &sig); let mut g = sc(); g.plan = Some(p); g.sig = sig; g.hash = h; g.at = now_ms(); }

// ---------------------------------------------------------------------------------------------------- ability names (the game's string tables)
pub struct Names { pub names: HashMap<String, String>, pub read: usize, pub missing: Vec<String> }
/// one `asset dump` per hero (several at once); a hero with no readable table is skipped
pub fn load_names(cli: &Cli, heroes: &[String], jobs: usize, stopped: &(dyn Fn() -> bool + Sync)) -> Names {
    let out: Mutex<(HashMap<String, String>, usize, Vec<String>)> = Mutex::new((HashMap::new(), 0, vec![]));
    x::pool(jobs, heroes.len(), &|i| {
        if stopped() { return; } let h = &heroes[i]; let r = cli.run(&["asset", "dump", "--from", "game", &u::table_path(h)], false);
        let m = if r.code == 0 { u::parse_names(&r.out) } else { HashMap::new() };
        let mut g = out.lock().unwrap(); if m.is_empty() { g.2.push(h.clone()); } else { g.1 += 1; g.0.extend(m); }
    }, stopped);
    let g = out.into_inner().unwrap(); Names { names: g.0, read: g.1, missing: g.2 }
}
/// ability names of the given heroes, read in the background and kept in a small file (also the No Impact Edit tab's `ni:edit:names`)
pub fn ability_names_for(app: &App, feature: &str, heroes: &[String]) -> Result<V, String> {
    let file = user_file(app, "ni-ability-names.json"); let hf = user_file(app, "ni-ability-names.json.heroes");
    let have = app.read_json(&file); let have = if matches!(have, V::Obj(_)) { have } else { V::Obj(vec![]) }; let done = strs_of(Some(&app.read_json(&hf)));
    let todo: Vec<String> = heroes.iter().filter(|h| !done.contains(h)).cloned().collect();
    if todo.is_empty() { return ok_obj(vec![("names", have), ("read", V::Int(0))]); }
    let cli = app.make_cli(feature)?; let r = load_names(&cli, &todo, app.jobs(), &|| false);
    let mut names: Vec<(String, V)> = have.obj().to_vec(); let en = u::english();
    for (k, v) in r.names.iter().chain(en.iter()) { match names.iter_mut().find(|(a, _)| a == k) { Some(e) => e.1 = V::s(v), None => names.push((k.clone(), V::s(v))) } }
    let nv = V::Obj(names); app.write_json(&file, &nv);
    let mut d = done; for h in &todo { if !r.missing.contains(h) { vadd(&mut d, h); } } app.write_json(&hf, &V::strs(&d));
    ok_obj(vec![("names", nv), ("read", V::Int(r.read as i64)), ("missing", V::strs(&r.missing))])
}

// ---------------------------------------------------------------------------------------------------- scanning the game
/// Reads the camera files of the heroes in scope (one `asset list` per hero, several at once) and builds the plan. None: stopped.
fn scan_game(app: &App, cli: &Cli, jobs: usize) -> Result<Option<Plan>, String> {
    let hs = default_heroes(app); let stopped = || app.was_cancelled(F);
    let got: Mutex<Vec<Option<Vec<String>>>> = Mutex::new(vec![None; hs.len()]); let failed: Mutex<Option<String>> = Mutex::new(None);
    x::pool(jobs, hs.len(), &|i| {
        if failed.lock().unwrap().is_some() { return; } let h = &hs[i];
        let r = cli.run(&["asset", "list", "game", "--filter", &format!("/{h}/")], true);
        match r.docs.iter().find(|d| matches!(d, V::Arr(_))) {
            None => { if !stopped() { *failed.lock().unwrap() = Some(format!("rivals-cli returned no list for hero {h}: {}", if r.error.is_empty() { "no result" } else { &r.error })); } }
            Some(l) => { let keep: Vec<String> = l.arr().iter().filter_map(|e| e.str()).filter(|e| { let l = e.to_ascii_lowercase(); l.contains("/abilitysystem/") || l.contains("/characters/") }).map(String::from).collect(); got.lock().unwrap()[i] = Some(keep); }
        }
    }, &|| stopped() || failed.lock().unwrap().is_some());
    if stopped() { return Ok(None); } if let Some(e) = failed.into_inner().unwrap() { return Err(e); }
    let got: Vec<Vec<String>> = got.into_inner().unwrap().into_iter().map(|g| g.unwrap_or_default()).collect();
    let mut lists: Vec<String> = got.iter().flatten().cloned().collect();
    let montages: Vec<plan::Montage> = hs.iter().zip(&got).flat_map(|(h, l)| crate::montage::discover_entries(l, h)).map(|e| plan::Montage { hero: e.hero, ability: e.ability, gas: e.gas, path: e.path, name: e.name }).collect();
    // shared camera files (landing, taking hits ...): game-wide lists of every CameraShake / CameraInterp package; the ones outside every hero's folders become the "Misc" card
    let mut shared: Vec<String> = vec![];
    let r: Result<(), String> = (|| {
        for word in ["CameraShake", "CameraInterp"] {
            if stopped() { return Ok(()); }
            let r = cli.run(&["asset", "list", "game", "--filter", word], true);
            let Some(l) = r.docs.iter().find(|d| matches!(d, V::Arr(_))) else { return Err(if r.error.is_empty() { "no result".into() } else { r.error }) };
            for e in l.arr().iter().filter_map(|e| e.str()) { if plan::is_shared_camera(e) { shared.push(e.to_string()); } }
        }
        let r = cli.run(&["asset", "list", "game", "--filter", "_Shak"], true);                  // shakes that are not called CameraShake; optional
        if let Some(l) = r.docs.iter().find(|d| matches!(d, V::Arr(_))) { for e in l.arr().iter().filter_map(|e| e.str()) { if plan::locate_vfx(e).is_some() || (plan::locate(e).is_some() && plan::asset_kind(e).is_some()) { lists.push(e.to_string()); } } }
        Ok(())
    })();
    if stopped() { return Ok(None); }
    if let Err(e) = r { log(app, &format!("Misc (shared camera files) could not be listed: {e}"), "warn"); }
    let mut plan = plan::build_plan(&lists, &lists, &hs, &montages, &shared);
    // ability names from the game's string tables (not fatal when unreadable)
    let t0 = std::time::Instant::now(); let ids: Vec<String> = plan.heroes.iter().map(|h| h.hero.clone()).filter(|h| h.len() == 4 && h.bytes().all(|b| b.is_ascii_digit())).collect();
    let nm = load_names(cli, &ids, jobs, &stopped); if stopped() { return Ok(None); }
    let named = u::apply_names(&mut plan, &nm.names, &u::english());
    let miss = if nm.missing.is_empty() { String::new() } else { format!("; no table for {}{}", nm.missing.iter().take(6).cloned().collect::<Vec<_>>().join(", "), if nm.missing.len() > 6 { "..." } else { "" }) };
    log(app, &format!("Ability names: read {} of {} hero string table(s), {named} abilities named ({:.1}s){miss}", nm.read, ids.len(), t0.elapsed().as_secs_f64()), if nm.read > 0 { "dim" } else { "warn" });
    Ok(Some(plan))
}

// ---------------------------------------------------------------------------------------------------- what the page shows
fn view(app: &App, p: &Plan) -> V {
    let s = app.load_settings(); let off = set_of(&s, "nsOff"); let hoff = set_of(&s, "nsHeroOff"); let ko = set_of(&s, "nsInterpZero"); let kh = set_of(&s, "nsInterpHeroZero"); let hs = heroes(app);
    let real: Vec<&HeroPlan> = p.heroes.iter().filter(|h| h.hero != plan::MISC).collect();
    let ability = |h: &HeroPlan, a: &Ability| -> V {
        let assets: Vec<V> = a.assets.iter().map(|x| V::obj_of(vec![("name", V::s(&x.name)), ("kind", V::s(x.kind))])).collect();
        V::obj_of(vec![("key", V::s(&a.key)), ("dirId", V::s(&a.dir_id)), ("label", V::s(&a.label)), ("nameZh", V::s(&a.name_zh)), ("named", V::Bool(a.named)), ("type", V::s(a.ty)), ("gas", V::Bool(a.gas)), ("slot", slot_v(&a.slot)),
            ("counts", counts_v(&a.counts)), ("on", V::Bool(!off.contains(&a.key))), ("zeroOwn", V::Bool(ko.contains(&a.key))), ("zeroInterp", V::Bool(ko.contains(&a.key) || kh.contains(&h.hero))), ("assets", V::Arr(assets))])
    };
    let hero = |h: &&HeroPlan| -> V {
        let abs: Vec<V> = h.abilities.iter().map(|a| ability(h, a)).collect();
        V::obj_of(vec![("hero", V::s(&h.hero)), ("name", V::s(&hero_name(&hs, &h.hero))), ("on", V::Bool(!hoff.contains(&h.hero))), ("zeroInterp", V::Bool(kh.contains(&h.hero))), ("abilities", V::Arr(abs))])
    };
    let total: usize = real.iter().map(|h| h.abilities.iter().map(|a| a.assets.len()).sum::<usize>()).sum();
    V::obj_of(vec![("heroes", V::Arr(real.iter().map(hero).collect())), ("total", V::Int(total as i64)), ("interp", V::Bool(interp_on(&s)))])
}
fn status(app: &App) -> V {
    let st = state(app); let (sig, hash) = { let g = sc(); (if g.sig.is_empty() { None } else { Some(g.sig.clone()) }, g.hash.clone()) }; let sig = sig.unwrap_or_else(|| game_sig(app)); let e = app.env(); let s = app.load_settings();
    if !matches!(st, V::Obj(_)) { return V::obj_of(vec![("kind", V::s("never")), ("text", V::s("No mod built yet."))]); }
    let cur_sfx = u::sig_of(&current_swap_sfx(app)); let tok = interp_tok(&s);
    let changed_game = !sig.is_empty() && sget(&st, "sig") != sig; let changed_plan = !hash.is_empty() && sget(&st, "hash") != hash;
    let st_sfx = st_str(&st, "sfxSig"); let changed_sfx = !matches!(s.get("nsSfxCheck"), Some(V::Bool(false))) && st_sfx.as_ref().map_or(false, |x| *x != cur_sfx);
    let at = st.get("at").cloned().unwrap_or(V::Null);
    let failed = sget(&st, "failedSig");
    if !failed.is_empty() && (failed == format!("{sig}|{cur_sfx}|{tok}") || failed == format!("{sig}|{cur_sfx}")) {
        return V::obj_of(vec![("kind", V::s("failed")), ("text", V::s("The last rebuild after a game update failed checks. The installed mod is from the old game files.")), ("builtAt", at), ("error", st.get("error").cloned().unwrap_or(V::Null))]);
    }
    let changed_interp = st_interp(&st).map_or(false, |x| x != tok);
    let up = |t: &str| V::obj_of(vec![("kind", V::s("update")), ("text", V::s(t)), ("builtAt", at.clone())]);
    if changed_interp && !changed_game && !changed_plan && !changed_sfx { return up("The camera movement settings (the switch or the zero list) changed since the last build - rebuild to apply them."); }
    if changed_sfx && !changed_game && !changed_plan { return up("Skin Swap's sound choice changed since the last build - rebuild so the montages keep the swapped sounds."); }
    if changed_game || changed_plan { return up(if changed_plan { "The game added, removed or renamed camera files since the last build." } else { "The game files changed since the last build (update)." }); }
    V::obj_of(vec![("kind", V::s("current")), ("text", V::s("Up to date with the game files.")), ("builtAt", at), ("packages", st.get("packages").cloned().unwrap_or(V::Null)), ("modsFound", e.get("modsFound").cloned().unwrap_or(V::Null))])
}
fn prune_bad_settings(app: &App) { let s = app.load_settings(); if !install::has_suffix(&sget(&s, "nsModName")) { app.save_settings(&V::obj_of(vec![("nsModName", V::s("zzNoShake_9999999_P"))])); } }

// ---------------------------------------------------------------------------------------------------- Skin Swap's sound choice
/// Skin Swap's sound choice for the heroes in scope (what the montages must carry)
fn recorded_swaps(app: &App) -> Vec<SwapSfx> { let act: HashSet<String> = default_heroes(app).into_iter().collect(); u::read_swap_sfx(&swap_sfx_file(app)).into_iter().filter(|e| act.contains(&e.ch)).collect() }
fn current_swap_sfx(app: &App) -> Vec<SwapSfx> { u::newest_choice(recorded_swaps(app)) }
fn skin_names(app: &App) -> HashMap<String, String> {
    let s = app.load_settings(); let mut files: Vec<PathBuf> = vec![]; let ids = sget(&s, "ids"); if !ids.is_empty() { files.push(PathBuf::from(ids)); }
    files.push(app.user_dir().join("MRSwapperData").join("MarvelRivalsCharacterIDs.md")); files.push(app.engine_dir().join("hero_id.txt")); u::load_skin_names(&files)
}
fn sfx_label(hs: &HashMap<String, String>, sn: &HashMap<String, String>, e: &SwapSfx) -> String { format!("{} <- {}", hero_or_id(hs, &e.ch), u::skin_label(sn, &e.ch, &e.sfx)) }
fn mod_names(cli: &Cli) -> Result<Vec<String>, String> { Ok(nia::list_mods(cli)?.iter().map(|m| sget(m, "name")).collect()) }
/// the recorded sound choice plus Skin Swap mods found by name for heroes that have none. Detected ones are recorded, so later steps agree. -> (all, recorded before the name detection)
fn effective_swap_sfx(app: &App, cli: &Cli, emit: Option<&(dyn Fn(Event) + Sync)>, record: bool) -> (Vec<SwapSfx>, Vec<SwapSfx>) {
    let mut rec = recorded_swaps(app); let mut found: Vec<SwapSfx> = vec![]; let hs = heroes(app);      // every recorded swap, oldest first: the newest decides, and when it is deleted the one before it is back
    if let Ok(names) = mod_names(cli) {
        let act: HashSet<String> = default_heroes(app).into_iter().collect(); found = u::detect_swap_mods(&names, &hs).into_iter().filter(|e| act.contains(&e.ch)).collect();
        // a Skin Swap mod that was deleted (by hand, outside the app) must not keep its sound choice
        let norm = |n: &str| { let l = n.to_string(); let l = if l.to_ascii_lowercase().ends_with(".disabled") { l[..l.len() - 9].to_string() } else { l }; let l = if l.to_ascii_lowercase().ends_with(".pak") { l[..l.len() - 4].to_string() } else { l }; l.to_lowercase() };
        let live: HashSet<String> = names.iter().map(|n| norm(n)).collect();
        let gone: Vec<SwapSfx> = rec.iter().filter(|e| !e.name.is_empty() && !live.contains(&{ let n = e.name.to_ascii_lowercase(); n.strip_suffix(".pak").map(String::from).unwrap_or(n) })).cloned().collect();
        for e in &gone { if record { u::record_swap_sfx(&swap_sfx_file(app), Rec::RemoveName(&e.name)); if let Some(em) = emit { em(Event::Log { line: format!("Skin Swap mod {} is no longer installed - its sound choice for {} is dropped", e.name, hero_or_id(&hs, &e.ch)), level: "dim".into() }); } } }
        if !gone.is_empty() { rec.retain(|e| !gone.contains(e)); }
    }
    let known: HashSet<String> = rec.iter().map(|e| e.ch.clone()).collect(); found.retain(|e| !known.contains(&e.ch));      // a hero the app recorded a swap for keeps its recorded choice (also "no sound change"); only mods the app knows nothing about are read from their name
    let eff = u::newest_choice(rec);
    let merged = u::merge_swap_sfx(&eff, &found); let add: Vec<SwapSfx> = merged.iter().filter(|e| e.detected).cloned().collect();
    if !record { return (merged, eff); }
    let sn = skin_names(app);
    for e in &add { u::record_swap_sfx(&swap_sfx_file(app), Rec::Set(e)); if let Some(em) = emit { em(Event::Log { line: format!("Skin Swap mod {}: sound choice {} found from its name", e.name, sfx_label(&hs, &sn, e)), level: "dim".into() }); } }
    let all = if add.is_empty() { eff.clone() } else { current_swap_sfx(app) }; (all, eff)
}
/// per hero "sfx/target" - with several swaps of one hero ("keep both skins' sounds") the choices joined with "+" in a fixed order, so a change in any of them makes the montages again
fn map_of(l: &[SwapSfx]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for e in l { let v = format!("{}/{}", e.sfx, e.target); match out.iter_mut().find(|x| x.0 == e.ch) { Some(x) => { let mut parts: Vec<String> = x.1.split('+').map(String::from).collect(); parts.push(v); parts.sort(); x.1 = parts.join("+"); } None => out.push((e.ch.clone(), v)) } }
    out
}
/// which heroes' montages must be made again: new, changed or dropped sound choices. rec_before: the recorded choice before name detection.
fn sfx_todo(st: &V, m: &str, rec_before: &[SwapSfx], all: &[SwapSfx]) -> Vec<String> {
    let ours = sget(st, "name") == m && matches!(st, V::Obj(_)); let cur = map_of(all);
    if ours { if let Some(V::Obj(old)) = st.get("sfxMap") {
        let mut keys: Vec<String> = cur.iter().map(|c| c.0.clone()).collect(); for (k, _) in old { vadd(&mut keys, k); }
        let get = |l: &[(String, String)], k: &str| l.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
        let old_l: Vec<(String, String)> = old.iter().filter_map(|(k, v)| v.str().map(|s| (k.clone(), s.to_string()))).collect();
        return keys.into_iter().filter(|k| get(&cur, k) != get(&old_l, k)).collect();
    } }
    if ours && st_str(st, "sfxSig").map_or(false, |x| x == u::sig_of(rec_before)) { return all.iter().filter(|e| !rec_before.iter().any(|r| r.ch == e.ch)).map(|e| e.ch.clone()).collect(); }
    let mut keys: Vec<String> = vec![]; for (k, _) in cur { vadd(&mut keys, &k); } keys
}
fn anim_name(s: &V) -> String { let n = sget(s, "nsModName"); match install::suffix_at(&n) { Some(i) => format!("{}Anim{}", &n[..i], &n[i..]), None => n } }

// ---------------------------------------------------------------------------------------------------- the build
fn with_fields(v: &V, kv: Vec<(&str, V)>) -> V { let mut o: Vec<(String, V)> = v.obj().to_vec(); for (k, x) in kv { match o.iter_mut().find(|(a, _)| a == k) { Some(e) => e.1 = x, None => o.push((k.to_string(), x)) } } V::Obj(o) }
fn run_build(app: &App, dry_run: bool, auto: bool) -> Result<V, String> {
    let cli = app.make_cli(F)?; app.acquire(F, "build")?; app.clear_cancel(F);
    let mut prep: Option<nm::Prep> = None;
    let r = run_build_inner(app, &cli, dry_run, auto, &mut prep);
    if let Some(p) = &prep { p.cleanup(); } app.release(F); r
}
fn run_build_inner(app: &App, cli: &Cli, dry_run: bool, auto: bool, prep_out: &mut Option<nm::Prep>) -> Result<V, String> {
    let s = app.load_settings(); let emit = emit_to(app, F); let hs = heroes(app); let cancelled = || app.was_cancelled(F);
    if auto { log(app, "The game files or Skin Swap's sound choice changed since the last No Shake build - rebuilding automatically", "warn"); }
    let plan: Plan;
    if !auto && use_saved(app) { plan = sc().plan.clone().ok_or("no plan")?; log(app, "Using the saved scan (the game files have not changed since it was made)", "dim"); }
    else {
        log(app, "Reading the camera files from the game (rivals-cli asset list)...", "");
        match scan_game(app, cli, app.jobs())? {
            Some(p) => { set_scan(app, p.clone()); plan = p; }
            None => { log(app, "Cancelled. Nothing was installed.", "warn"); let v = V::obj_of(vec![("ok", V::Bool(false)), ("cancelled", V::Bool(true)), ("installed", V::Bool(false))]); app.task_emit(F, V::obj_of(vec![("type", V::s("done")), ("result", v.clone())])); return Ok(v); }
        }
    }
    app.task_emit(F, V::obj_of(vec![("type", V::s("plan")), ("plan", view(app, &plan)), ("status", status(app))]));
    let opts = plan::Opts { off: set_of(&s, "nsOff"), hero_off: set_of(&s, "nsHeroOff"), interp: Some(interp_on(&s)), interp_zero: set_of(&s, "nsInterpZero"), interp_hero_zero: set_of(&s, "nsInterpHeroZero") };
    let sweeps = plan::plan_sweeps(&plan, &opts);
    let wanted: Vec<nm::Wanted> = plan::plan_montages(&plan, &opts.off, &opts.hero_off).iter().map(|a| nm::Wanted { key: a.key.clone(), path: a.path.clone(), name: a.name.clone(), hero: a.hero.clone().unwrap_or_default() }).collect();
    if sweeps.is_empty() && wanted.is_empty() { return Err("Nothing is switched on.".into()); }
    let (swap_sfx, _) = effective_swap_sfx(app, cli, Some(&emit), true);
    let (bd, keep_backup, verify, obfuscate) = (backup_dir(app, &s), flag(&s, "keepBackup"), flag(&s, "verify"), flag(&s, "obfuscate"));
    let sn = skin_names(app); let label = |e: &SwapSfx| sfx_label(&hs, &sn, e); let mod_name = sget(&s, "nsModName"); let usmap = cli.usmap.lock().unwrap().clone();
    if !wanted.is_empty() {
        let mvp = app.read_json(&user_file(app, "swap-mvp.json")); let recs: Vec<V> = mvp.get("entries").map(|e| e.arr().to_vec()).unwrap_or_default();       // Skin Swap's skin-table records: the montages its abilities play get their camera curves zeroed too
        let wanted_all = nm::with_skin_copies(&wanted, &nm::skins_by_hero(&recs, &swap_sfx));
        *prep_out = Some(nm::prepare(&nm::Opts { cli, game_root: sget(&app.env(), "gameRoot"), wanted: wanted_all, work_dir: user_file(app, "ns-montage-work"), swap_sfx: swap_sfx.clone(), keep_moves: !interp_on(&s),
            keep_moves_off: strs_of(s.get("nsInterpHeroZero")), sound_only: false, label_of: &label, emit: &emit, cancelled: &cancelled, jobs: app.jobs() })?);
    }
    let prep = prep_out.as_ref();
    let ctx = |seed: Option<PathBuf>, keys: Vec<String>| ns_build::Ctx { cli, sweeps: &sweeps, mod_name: mod_name.clone(), keep_backup, backup_dir: bd.clone(), verify, obfuscate, dry_run, seed_dir: seed, montage_keys: keys, emit: &emit, cancelled: &cancelled };
    let sep = |name: &str, p: &nm::Prep| nm::install_separate(cli, p, name, keep_backup, &bd, verify, &usmap, &emit, &cancelled);
    let mut res = ns_build::R { dry_run, fin: mod_name.clone(), ..Default::default() };
    if prep.map_or(false, |p| p.cancelled) { log(app, "Cancelled. Nothing was installed.", "warn"); res.cancelled = true; }
    else {
        let use_mont = prep.map_or(false, |p| p.ok);
        if !sweeps.is_empty() {
            let (seed, keys) = match prep { Some(p) if use_mont => (Some(p.src.clone()), p.keys.clone()), _ => (None, vec![]) };
            res = match ns_build::build(&ctx(seed, keys)) {
                Ok(r) => r,
                Err(ns_build::Fail::Seed(e)) if use_mont => { log(app, &e, "err"); ns_build::R { dry_run, failed: vec![("montages".into(), e)], fin: mod_name.clone(), ..Default::default() } }
                Err(ns_build::Fail::Seed(e)) | Err(ns_build::Fail::Other(e)) => return Err(e),
            };
            if use_mont && !res.ok && !res.cancelled {                          // fall back to the old layout: shake mod + a montage mod of its own
                let p = prep.unwrap();
                log(app, "The single-mod build did not work - building the camera mod and the montages as two mods instead", "warn");
                res = match ns_build::build(&ctx(None, vec![])) { Ok(r) => r, Err(ns_build::Fail::Seed(e)) | Err(ns_build::Fail::Other(e)) => return Err(e) };
                if res.ok && !res.cancelled && !dry_run {
                    let r = sep(&anim_name(&s), p)?; res.two_mods = true;
                    if r.ok { res.installed = res.installed || r.installed; res.keys.extend(p.keys.clone()); } else { res.ok = false; res.failed.push(("montages".into(), "the montage mod was not installed - see the log".into())); }
                } else if res.ok && dry_run { res.keys.extend(p.keys.clone()); }
            } else if use_mont && res.ok { res.keys.extend(prep.unwrap().keys.clone()); }
            else if prep.is_some() && !use_mont { log(app, "No montage could be used - only the camera shake/interp part was built", "warn"); }
        } else {                                                                // only montages are switched on
            log(app, "Only montages are switched on - the camera shake/interp part is not built", "dim");
            if !use_mont { res.failed.push(("montages".into(), "no montage matches the game files".into())); }
            else if dry_run { res.ok = true; res.keys = prep.unwrap().keys.clone(); }
            else { let p = prep.unwrap(); let r = sep(&mod_name, p)?; res.ok = r.ok; res.installed = r.installed; res.fin = r.name.clone(); res.cancelled = r.cancelled; if r.ok { res.keys = p.keys.clone(); } }
        }
        if res.ok && res.installed && !dry_run && !res.two_mods {                       // clear out the old two-mod layout
            let mut olds = vec![anim_name(&s), "zzNoShakeAnim_9999999_P".to_string()]; olds.dedup();
            for n in olds { if n != mod_name { let rm = install::uninstall_mod(cli, &n); if flag(&rm, "ok") { log(app, &format!("removed the old separate montage mod {n} - the montages are now inside {mod_name}"), "dim"); } } }
        }
    }
    if !dry_run {
        let prev = state(app); let (sig, hash) = { let g = sc(); (g.sig.clone(), g.hash.clone()) }; let swap_sig = u::sig_of(&swap_sfx); let tok = interp_tok(&s);
        if res.ok && res.installed {
            let mut clean: Vec<String> = vec![]; for w in &wanted { if !swap_sfx.iter().any(|e| e.ch == w.hero) { vadd(&mut clean, &w.hero); } }
            app.write_json(&user_file(app, "noshake-state.json"), &V::obj_of(vec![("sig", V::s(&sig)), ("hash", V::s(&hash)), ("sfxSig", V::s(&swap_sig)), ("sfxMap", V::Obj(map_of(&swap_sfx).into_iter().map(|(k, v)| (k, V::s(&v))).collect())), ("interp", V::s(&tok)),
                ("at", V::s(&u::iso_now())), ("packages", V::Int(res.keys.len() as i64)), ("name", V::s(&res.fin)), ("perAbility", V::Obj(res.per_ability.iter().map(|(k, n)| (k.clone(), V::Int(*n as i64))).collect())),
                ("montages", V::Int(prep.filter(|p| p.ok).map_or(0, |p| p.used) as i64)), ("sfxChars", V::Arr(swap_sfx.iter().map(|e| V::s(&e.ch)).collect())), ("sfxClean", V::strs(&clean)), ("twoMods", V::Bool(res.two_mods))]));
            app.write_json(&user_file(app, "noshake-manifest.json"), &V::obj_of(vec![("name", V::s(&res.fin)), ("at", V::s(&u::iso_now())), ("keys", V::strs(&res.keys))]));
        } else if !res.cancelled && !sget(&prev, "sig").is_empty() && (sget(&prev, "sig") != sig || st_str(&prev, "sfxSig").as_deref() != Some(swap_sig.as_str()) || st_interp(&prev).map_or(false, |x| x != tok)) {
            let err = res.violations.first().cloned().or_else(|| res.failed.first().map(|f| f.1.clone()).filter(|r| !r.is_empty())).unwrap_or_else(|| "checks failed".into());
            app.write_json(&user_file(app, "noshake-state.json"), &with_fields(&prev, vec![("failedSig", V::s(&format!("{sig}|{swap_sig}|{tok}"))), ("error", V::s(&err))]));
        }
    }
    let out = with_fields(&res.to_v(), vec![("status", status(app))]);
    app.task_emit(F, V::obj_of(vec![("type", V::s("done")), ("result", out.clone())])); Ok(out)
}

/// On start (and on the tab's first scan): when the game changed since the last build, rebuild by itself - unless the user turned that off.
pub fn auto_check(app: &App) -> Result<V, String> {
    let r = (|| -> Result<V, String> {
        let s = app.load_settings(); let e = app.env(); let st = state(app); let skip = || ok_obj(vec![("skipped", V::Bool(true))]);
        if !flag(&s, "nsAutoRun") || !matches!(st, V::Obj(_)) || !flag(&e, "exeFound") || !flag(&e, "gameFound") || !flag(&e, "usmapFound") { return skip(); }
        let sig = game_sig(app); let cur = u::sig_of(&current_swap_sfx(app)); let tok = interp_tok(&s); let full = format!("{sig}|{cur}|{tok}");
        let interp_same = st_interp(&st).map_or(true, |x| x == tok);
        let sfx_same = matches!(s.get("nsSfxCheck"), Some(V::Bool(false))) || st_str(&st, "sfxSig").map_or(true, |x| x == cur);
        if sig.is_empty() || (sget(&st, "sig") == sig && interp_same && sfx_same) || sget(&st, "failedSig") == full { return skip(); }
        run_build(app, false, true)
    })();
    match r { Err(e) => { app.crash_log(&format!("noshake autoCheck {e}")); log(app, &format!("Automatic rebuild did not start: {e}"), "warn"); ok_obj(vec![("error", V::s(&e))]) } o => o }
}
pub fn on_start(app: &Arc<App>) { let a = app.clone(); prune_bad_settings(&a); std::thread::spawn(move || { let _ = auto_check(&a); }); }
pub fn extras(app: &App) -> Vec<(&'static str, V)> { prune_bad_settings(app); vec![("userData", V::s(&app.user_dir().to_string_lossy())), ("defaultHeroes", V::strs(&default_heroes(app)))] }

// ---------------------------------------------------------------------------------------------------- Skin Swap sounds in the No Shake montages
fn touched() { let mut g = PK.lock().unwrap_or_else(|p| p.into_inner()); g.key.clear(); g.ok = false; }
/// what the installed mod holds, read from its container index only: quick, and kept until the mod changes
fn mod_packages(app: &App, cli: &Cli, m: &str) -> Result<Vec<String>, String> {
    let st = state(app); let key = [m.to_string(), sget(&st, "at"), sget(&st, "edited"), sget(&st, "sfxFixed")].join("|");
    { let g = PK.lock().unwrap_or_else(|p| p.into_inner()); if g.ok && g.key == key && now_ms() - g.at < 300_000 { return Ok(g.list.clone()); } }
    let l = ns_edit::list_packages(cli, m)?; let mut g = PK.lock().unwrap_or_else(|p| p.into_inner()); *g = Pk { key, list: l.clone(), ok: true, at: now_ms() }; Ok(l)
}
/// the montages of these heroes that the mod holds
fn montages_in(list: &[String], heroes: &[String]) -> Vec<nm::Wanted> { heroes.iter().flat_map(|h| crate::montage::discover_entries(list, h)).map(|e| nm::Wanted { key: e.path.to_lowercase(), path: e.path, name: e.name, hero: e.hero }).collect() }
fn sfx_state(app: &App, mod_arg: &str) -> Result<V, String> {
    let s = app.load_settings(); let st = state(app); let hs = heroes(app);
    let m = if !mod_arg.is_empty() { mod_arg.to_string() } else if !sget(&st, "name").is_empty() { sget(&st, "name") } else { sget(&s, "nsModName") };
    let cli = app.make_cli(F)?; let mods = mod_names(&cli).unwrap_or_default();
    let rec = current_swap_sfx(app); let act: HashSet<String> = default_heroes(app).into_iter().collect();
    let found: Vec<SwapSfx> = u::detect_swap_mods(&mods, &hs).into_iter().filter(|e| act.contains(&e.ch)).collect();
    let fresh: Vec<&SwapSfx> = found.iter().filter(|e| !rec.iter().any(|r| r.ch == e.ch)).collect(); let swap = u::merge_swap_sfx(&rec, &found);
    let installed = mods.iter().any(|n| *n == m); let todo: HashSet<String> = sfx_todo(&st, &m, &rec, &swap).into_iter().collect();
    let sn = skin_names(app); let show = |e: &SwapSfx| vec![("char", V::s(&e.ch)), ("sfx", V::s(&e.sfx)), ("target", V::s(&e.target)), ("heroName", V::s(hs.get(&e.ch).map(String::as_str).unwrap_or(""))), ("skinName", V::s(&u::skin_label(&sn, &e.ch, &e.sfx)))];
    let ours = sget(&st, "name") == m && (matches!(st.get("sfxMap"), Some(V::Obj(_))) || st_str(&st, "sfxSig").is_some());
    let entries: Vec<V> = swap.iter().filter(|e| !ours || todo.contains(&e.ch)).map(|e| V::obj_of(show(e))).collect();
    let status = if !installed { "nomod" } else if swap.is_empty() && todo.is_empty() { "none" } else if !ours { "unknown" } else if !todo.is_empty() { "stale" } else { "ok" };
    let sw: HashSet<&String> = swap.iter().map(|e| &e.ch).collect();
    let mut act_l: Vec<String> = act.iter().cloned().collect(); act_l.sort();
    let built: Option<Vec<String>> = if installed { mod_packages(app, &cli, &m).ok().map(|l| act_l.iter().filter(|id| !crate::montage::discover_entries(&l, id).is_empty()).cloned().collect()) } else { None };
    let clean: HashSet<String> = if sget(&st, "name") == m { strs_of(st.get("sfxClean")).into_iter().collect() } else { HashSet::new() };
    let mut hl: Vec<(String, bool)> = built.unwrap_or(act_l).into_iter().filter(|id| sw.contains(id) || !clean.contains(id)).map(|id| { let w = sw.contains(&id); (id, w) }).collect();
    hl.sort_by(|a, b| plan::locale_cmp(&hero_or_id(&hs, &a.0), &hero_or_id(&hs, &b.0), false));
    ok_obj(vec![("mod", V::s(&m)), ("status", V::s(status)), ("entries", V::Arr(entries)), ("heroes", V::Arr(hl.into_iter().map(|(id, w)| V::obj_of(vec![("name", V::s(&hero_or_id(&hs, &id))), ("id", V::s(&id)), ("sw", V::Bool(w))])).collect())),
        ("all", V::Int(swap.len() as i64)), ("built", V::Bool(sget(&st, "name") == m)), ("found", V::Arr(fresh.iter().map(|e| { let mut v = show(e); v.push(("name", V::s(&e.name))); V::obj_of(v) }).collect()))])
}
/// only the montages of the chosen heroes are made again and put straight into the installed mod: no copy of the mod, no check of every file in it
fn sfx_fix(app: &App, p: &V, to: &str) -> Result<V, String> {
    let t0 = std::time::Instant::now(); let emit = emit_to(app, to); let lg = |l: &str, lv: &str| emit(Event::Log { line: l.to_string(), level: lv.to_string() });
    let r = sfx_fix_run(app, p, &emit, &lg, to);
    match &r { Err(_) => lg(&format!("Stopped after {}", dur(t0.elapsed().as_millis())), "warn"), Ok(v) => lg(&format!("Finished in {}", dur(t0.elapsed().as_millis())), if flag(v, "ok") { "ok" } else { "warn" }) }
    r
}
fn sfx_fix_run(app: &App, p: &V, emit: &(dyn Fn(Event) + Sync), lg: &dyn Fn(&str, &str), _to: &str) -> Result<V, String> {
    let s = app.load_settings(); let cli = app.make_cli(F)?; app.acquire(F, "sfx")?; app.clear_cancel(F);
    let mut prep: Option<nm::Prep> = None;
    let r = (|| -> Result<V, String> {
        let st = state(app); let hs = heroes(app); let cancelled = || app.was_cancelled(F);
        let pm = sget(p, "mod"); let m = if !pm.is_empty() { pm } else if !sget(&st, "name").is_empty() { sget(&st, "name") } else { sget(&s, "nsModName") };
        let (swap, rec_before) = effective_swap_sfx(app, &cli, Some(emit), true);
        if m.is_empty() { return Err("No No Shake mod to fix.".into()); }
        let reset: Option<Vec<String>> = match p.get("reset") { Some(V::Arr(a)) if !a.is_empty() => { let mut v = vec![]; for x in a { vadd(&mut v, &match x { V::Str(s) => s.clone(), V::Int(i) => i.to_string(), _ => String::new() }); } Some(v) } _ => None };
        let swap_use: Vec<SwapSfx> = match &reset { Some(r) => swap.iter().filter(|e| !r.contains(&e.ch)).cloned().collect(), None => swap.clone() };
        let chars: Vec<String> = match &reset { Some(r) => r.clone(), None => sfx_todo(&st, &m, &rec_before, &swap) };
        if reset.is_none() && chars.is_empty() && swap.is_empty() { lg("No Skin Swap sound choice is recorded, so there is nothing to fix.", "dim"); return ok_obj(vec![("ok", V::Bool(true)), ("none", V::Bool(true))]); }
        if reset.is_none() && chars.is_empty() { lg("Every Skin Swap sound choice is already in the mod - nothing to make again.", "ok"); return ok_obj(vec![("ok", V::Bool(true)), ("none", V::Bool(true))]); }
        lg(&format!("{} {} hero(es){}: {}", if reset.is_some() { "Resetting the sounds of" } else { "Making the montages of" }, chars.len(), if reset.is_some() { " to the game's own" } else { " again" }, chars.iter().map(|c| hero_or_id(&hs, c)).collect::<Vec<_>>().join(", ")), "");
        let t1 = std::time::Instant::now(); let all = mod_packages(app, &cli, &m)?; let wanted = montages_in(&all, &chars);
        lg(&format!("{m} holds {} package(s), {} of them montages of these heroes ({})", all.len(), wanted.len(), dur(t1.elapsed().as_millis())), "dim");
        let save_state = || {
            let cur = state(app); if sget(&cur, "name") != m { return; } let mut clean = strs_of(cur.get("sfxClean"));
            for c in &chars { if swap_use.iter().any(|e| e.ch == *c) { vdel(&mut clean, c); } else { vadd(&mut clean, c); } }
            app.write_json(&user_file(app, "noshake-state.json"), &with_fields(&cur, vec![("sfxSig", V::s(&u::sig_of(&swap_use))), ("sfxMap", V::Obj(map_of(&swap_use).into_iter().map(|(k, v)| (k, V::s(&v))).collect())),
                ("sfxChars", V::Arr(swap_use.iter().map(|e| V::s(&e.ch)).collect())), ("sfxClean", V::strs(&clean)), ("sfxFixed", V::s(&u::iso_now()))])); touched();
        };
        if wanted.is_empty() { save_state(); lg("The mod holds no montage of these heroes, so there is nothing to make again. The check is now up to date.", "ok"); return ok_obj(vec![("ok", V::Bool(true)), ("none", V::Bool(true))]); }
        let sn = skin_names(app); let label = |e: &SwapSfx| sfx_label(&hs, &sn, e); let t2 = std::time::Instant::now();
        let pr = nm::prepare(&nm::Opts { cli: &cli, game_root: sget(&app.env(), "gameRoot"), wanted, work_dir: user_file(app, "ns-sfx-work"), swap_sfx: swap_use.clone(), keep_moves: !interp_on(&s), keep_moves_off: strs_of(s.get("nsInterpHeroZero")),
            sound_only: true, label_of: &label, emit, cancelled: &cancelled, jobs: app.jobs() })?;
        let (cancelled_p, used, src) = (pr.cancelled, pr.used, pr.src.clone()); prep = Some(pr);
        if cancelled_p { lg("Cancelled. The mod was not changed.", "warn"); return ok_obj(vec![("ok", V::Bool(false)), ("cancelled", V::Bool(true))]); }
        lg(&format!("Read and prepared in {}", dur(t2.elapsed().as_millis())), "dim");
        if used == 0 { save_state(); return ok_obj(vec![("ok", V::Bool(true)), ("none", V::Bool(true))]); }          // none of them holds a sound Skin Swap could have changed
        let t3 = std::time::Instant::now(); lg(&format!("Putting {used} montage(s) into {m} (nothing else in the mod is read or changed)..."), "");
        let pk = cli.run(&["mods", "pack", &src.to_string_lossy(), "--into", &m], false);
        if !pk.error.is_empty() { lg(&format!("Could not put the montages into the mod: {} - the mod was not changed.", pk.error), "err"); return Err(format!("Could not put the montages into the mod: {}", pk.error)); }
        lg(&format!("{used} montage(s) made again {} ({})", if reset.is_some() { "with the game's own sounds" } else { "with the current Skin Swap sounds" }, dur(t3.elapsed().as_millis())), "ok");
        save_state();
        ok_obj(vec![("ok", V::Bool(true)), ("applied", V::Int(used as i64)), ("name", V::s(&m)), ("failed", V::Arr(vec![])), ("warnings", V::Arr(vec![]))])
    })();
    if let Some(p) = &prep { p.cleanup(); } app.release(F); r
}
/// after a Skin Swap build: only the swapped hero's montages are made again, no button needed. `to`: the page whose log shows it
pub fn auto_sfx(app: &App, to: &str) -> Result<V, String> {
    let skipped = || ok_obj(vec![("skipped", V::Bool(true))]); let s = app.load_settings();
    if matches!(s.get("nsAutoSfx"), Some(V::Bool(false))) { return skipped(); }
    let st = state(app); let name = sget(&st, "name"); if name.is_empty() || !matches!(st.get("sfxMap"), Some(V::Obj(_))) { return skipped(); }
    let cli = app.make_cli(F)?; if !mod_names(&cli)?.iter().any(|n| *n == name) { return skipped(); }
    let (swap, rec_before) = effective_swap_sfx(app, &cli, None, false); if sfx_todo(&st, &name, &rec_before, &swap).is_empty() { return skipped(); }
    emit_to(app, to)(Event::Log { line: format!("No Shake sounds: the Skin Swap sound choice changed, so {name} is updated now (only those heroes' montages)."), level: String::new() });
    sfx_fix(app, &V::obj_of(vec![("mod", V::s(&name))]), to)
}

// ---------------------------------------------------------------------------------------------------- Edit
fn flags_v(d: &edit::Described, kind: &str) -> V { if kind == "interp" { V::Obj(d.flags.iter().map(|(k, v)| (k.to_string(), v.map_or(V::Null, V::Bool))).collect()) } else { V::Null } }
fn edit_load(app: &App, p: &V) -> Result<V, String> {
    let m = sget(p, "mod"); if m.is_empty() { return Err("Pick a mod first.".into()); }
    let cli = app.make_cli(F)?; app.acquire(F, "edit")?; let t0 = std::time::Instant::now();
    let r = (|| -> Result<V, String> {
        log(app, &format!("Reading what {m} changes (mods overrides)..."), "");
        let r = ns_edit::load_mod(&cli, &m)?; let hs = heroes(app); let hname = |h: &str| hs.get(h).cloned().unwrap_or_default();
        let key_of = |p: &str| strip_ext_ci(&plan::norm(p)).to_lowercase();
        let plan_now = sc().plan.clone(); let mut label: HashMap<String, String> = HashMap::new();
        if let Some(pl) = &plan_now { for h in &pl.heroes { for a in &h.abilities { for x in &a.assets { label.insert(key_of(&x.path), a.label.clone()); } } } }
        let mut shown: Vec<V> = vec![]; let mut items: Vec<Item> = vec![];
        for it in &r.items {
            let d = edit::describe(it); let hero = edit::mod_hero(&it.path);
            let params: Vec<V> = if it.kind == "montage" { vec![] } else { it.changes.iter().map(|c| V::obj_of(vec![("obj", V::s(&c.obj)), ("prop", V::s(&c.prop)), ("game", V::s(&c.game)), ("here", V::s(&c.here))])).collect() };
            shown.push(V::obj_of(vec![("path", V::s(&it.path)), ("name", V::s(&it.name)), ("kind", V::s(&it.kind)), ("cls", V::s(&it.cls)), ("hero", V::s(&hero)), ("heroName", V::s(&hname(&hero))), ("label", V::s(label.get(&key_of(&it.path)).map(String::as_str).unwrap_or(""))),
                ("state", V::s(d.state)), ("options", V::strs(&d.options)), ("flags", flags_v(&d, &it.kind)), ("changes", V::Int((it.changes.len() as u32 + it.more) as i64)), ("sub", it.sub.map_or(V::Null, V::s)), ("params", V::Arr(params))]));
            items.push(it.clone());
        }
        // the camera files the mod does NOT hold (an ability or hero switched off when it was built): listed from the saved scan so they can be added without a rebuild
        let mut absent: Vec<V> = vec![]; let mut no_scan = false;
        if plan_now.is_some() || use_saved(app) {
            let pl = sc().plan.clone().ok_or("no plan")?; let mut have: HashSet<String> = items.iter().map(|i| key_of(&i.path)).collect();
            for hh in &pl.heroes { for a in &hh.abilities { for xa in &a.assets {
                let k = key_of(&xa.path); if !have.insert(k) { continue; }
                let hero = if hh.hero == plan::MISC { String::new() } else { hh.hero.clone() }; let path = format!("{}.uasset", strip_ext_ci(&plan::norm(&xa.path)));
                absent.push(V::obj_of(vec![("path", V::s(&path)), ("name", V::s(&xa.name)), ("kind", V::s(xa.kind)), ("sub", xa.sub.map_or(V::Null, V::s)), ("cls", V::s("")), ("hero", V::s(&hero)), ("heroName", V::s(&hname(&hero))), ("label", V::s(&a.label)),
                    ("state", V::s("absent")), ("absent", V::Bool(true)), ("options", V::strs(&["add"])), ("flags", V::Null), ("changes", V::Int(0)), ("params", V::Arr(vec![]))]));
                items.push(Item { path, name: xa.name.clone(), kind: xa.kind.to_string(), sub: xa.sub, ..Default::default() });
            } } }
        } else { no_scan = true; }
        { let mut g = EDITC.lock().unwrap_or_else(|p| p.into_inner()); *g = EditC { m: m.clone(), items }; }
        let (swap_all, _) = effective_swap_sfx(app, &cli, None, false); let st = state(app);
        let swap_changed = sget(&st, "name") == m && st_str(&st, "sfxSig").map_or(false, |x| x != u::sig_of(&swap_all));
        log(app, &format!("{m}: {} package(s) - {} shake, {} CameraInterp, {} montage; {} camera file(s) of the game are not in it{} ({})", r.items.len(), r.counts[0], r.counts[1], r.counts[2], absent.len(), if no_scan { " (scan the game on the Main tab to list them)" } else { "" }, dur(t0.elapsed().as_millis())), "ok");
        let n_absent = absent.len(); shown.extend(absent);
        ok_obj(vec![("mod", V::s(&m)), ("items", V::Arr(shown)), ("counts", V::obj_of(vec![("shake", V::Int(r.counts[0] as i64)), ("interp", V::Int(r.counts[1] as i64)), ("montage", V::Int(r.counts[2] as i64)), ("other", V::Int(r.counts[3] as i64))])),
            ("absent", V::Int(n_absent as i64)), ("noScan", V::Bool(no_scan)), ("swapChanged", V::Bool(swap_changed)), ("swapHeroes", V::Arr(swap_all.iter().map(|e| V::s(&e.ch)).collect()))])
    })();
    app.release(F); r
}
fn edit_req(e: &V) -> EditReq {
    let val = |v: &V| match v { V::Str(s) => s.clone(), V::Int(i) => i.to_string(), V::Num(n) => n.to_string(), V::Bool(b) => b.to_string(), _ => String::new() };
    EditReq { path: sget(e, "path"), edit: edit::Edit { action: sget(e, "action"), values: e.get("values").map(|o| o.obj().iter().map(|(k, v)| (k.clone(), val(v))).collect()).unwrap_or_default(), flags: e.get("flags").map(|o| o.obj().iter().map(|(k, v)| (k.clone(), v.truthy())).collect()).unwrap_or_default() } }
}
fn edit_apply(app: &App, p: &V) -> Result<V, String> {
    let s = app.load_settings(); let cli = app.make_cli(F)?; app.acquire(F, "edit")?; app.clear_cancel(F);
    let r = (|| -> Result<V, String> {
        let m = sget(p, "mod"); let edits: Vec<EditReq> = p.get("edits").map(|a| a.arr().iter().map(edit_req).collect()).unwrap_or_default(); let emit = emit_to(app, F); let cancelled = || app.was_cancelled(F);
        let held = { let g = EDITC.lock().unwrap_or_else(|p| p.into_inner()); if g.m == m && !g.items.is_empty() { Some(g.items.clone()) } else { None } };
        let items = match held { Some(i) => i, None => ns_edit::load_mod(&cli, &m)?.items };
        let (swap, _) = effective_swap_sfx(app, &cli, None, false); let swap_heroes: HashSet<String> = swap.iter().map(|e| e.ch.clone()).collect();
        let hs = heroes(app); let sn = skin_names(app); let label = |e: &SwapSfx| sfx_label(&hs, &sn, e); let game_root = sget(&app.env(), "gameRoot");
        // montages the mod lacks: read from the game, zeroed (with the swapped sound where there is one), put into the mod
        let add = |its: &[&Item]| -> Result<(usize, Vec<(String, String)>), String> {
            let wanted: Vec<nm::Wanted> = its.iter().map(|it| { let pth = strip_ext_ci(&it.path); nm::Wanted { key: pth.to_lowercase(), path: pth, name: it.name.clone(), hero: edit::mod_hero(&it.path) } }).collect();
            let prep = nm::prepare(&nm::Opts { cli: &cli, game_root: game_root.clone(), wanted: wanted.clone(), work_dir: user_file(app, "ns-edit-work"), swap_sfx: swap.clone(), keep_moves: !interp_on(&s), keep_moves_off: strs_of(s.get("nsInterpHeroZero")),
                sound_only: false, label_of: &label, emit: &emit, cancelled: &cancelled, jobs: app.jobs() })?;
            let out = (|| {
                if prep.cancelled { return Ok((0, vec![])); }
                let failed: Vec<(String, String)> = wanted.iter().filter(|w| !prep.keys.contains(&w.path.to_lowercase())).map(|w| (w.path.clone(), prep.skipped.iter().find(|x| x.0 == w.name).map(|x| x.1.clone()).unwrap_or_else(|| "it has no camera curves to zero, so there is nothing to add".into()))).collect();
                if prep.used == 0 { return Ok((0, failed)); }
                let pk = cli.run(&["mods", "pack", &prep.src.to_string_lossy(), "--into", &m], false);
                if !pk.error.is_empty() { return Err(format!("could not put the montages into the mod: {}", pk.error)); }
                Ok((prep.used, failed))
            })();
            prep.cleanup(); out
        };
        let res = ns_edit::apply_edits(&ns_edit::Ctx { cli: &cli, mod_name: m.clone(), edits, items: &items, swap_heroes, add_montages: &add, emit: &emit, cancelled: &cancelled })?;
        for w in &res.warnings { log(app, &format!("note: {w}"), "warn"); }
        if res.ok && flag(&s, "conflictsAfterBuild") { log(app, "Open Conflicts to check this mod against Skin Swap and your other mods.", "dim"); }
        let st = state(app); if res.ok && sget(&st, "name") == m { app.write_json(&user_file(app, "noshake-state.json"), &with_fields(&st, vec![("edited", V::s(&u::iso_now()))])); } touched();
        Ok(res.to_v())
    })();
    app.release(F); r
}

// ---------------------------------------------------------------------------------------------------- hero roles (lib/roles.js)
const ROLE_TABLE: &str = "Marvel/Content/Marvel/Data/DataTable/MarvelHeroTable.uasset";
fn role_of(v: &V) -> Option<&'static str> {
    let n = match v { V::Int(i) => Some(*i), V::Num(f) => Some(*f as i64), V::Str(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(), _ => None };
    if let Some(n) = n { return match n { 1 => Some("vanguard"), 2 => Some("duelist"), 3 => Some("strategist"), _ => None }; }
    let l = v.str()?.to_lowercase();
    if l.contains("tank") || l.contains("vanguard") { Some("vanguard") } else if l.contains("duel") || l.contains("damage") || l.contains("dps") { Some("duelist") } else if l.contains("support") || l.contains("strateg") || l.contains("heal") { Some("strategist") } else { None }
}
/// parsed `asset dump --json` documents of the hero table -> { heroId: role }
fn parse_roles(docs: &[V]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for d in docs { for ex in d.get("exports").map(|e| e.arr()).unwrap_or(&[]) {
        let Some(rows) = ex.get("data_table").and_then(|t| t.get("rows")) else { continue };
        for r in rows.arr() {
            let mut f: HashMap<String, V> = HashMap::new();
            for x in r.get("fields").map(|a| a.arr()).unwrap_or(&[]) { let name = sget(x, "name"); let val = x.get("value").cloned().unwrap_or(V::Null);
                let plain = match &val { V::Obj(_) => val.get("value").or_else(|| val.get("display")).cloned().unwrap_or(V::Null), v => v.clone() }; f.insert(name.split('_').next().unwrap_or("").to_string(), plain); }
            let id = match f.get("HeroId") { Some(V::Null) | None => sget(r, "name"), Some(V::Int(i)) => i.to_string(), Some(V::Num(n)) => (*n as i64).to_string(), Some(V::Str(s)) => s.clone(), Some(_) => String::new() };
            let role = f.get("Role").and_then(role_of);
            if id.len() == 4 && id.bytes().all(|b| b.is_ascii_digit()) { if let Some(r) = role { match out.iter_mut().find(|(k, _)| *k == id) { Some(e) => e.1 = r.into(), None => out.push((id, r.into())) } } }
        }
    } }
    out
}
fn roles_get(app: &App) -> Result<V, String> {
    let e = app.env(); let sig = if flag(&e, "gameFound") { x::signature(&x::list_containers(&sget(&e, "gameRoot"), true)) } else { String::new() };
    let fb: Vec<(String, V)> = json::parse(ROLES_JSON).map(|v| v.obj().to_vec()).unwrap_or_default(); let file = user_file(app, "hero-roles.json"); let c = app.read_json(&file);
    let merge = |roles: &[(String, V)]| { let mut o = fb.clone(); for (k, v) in roles { match o.iter_mut().find(|(a, _)| a == k) { Some(x) => x.1 = v.clone(), None => o.push((k.clone(), v.clone())) } } V::Obj(o) };
    let saved: Vec<(String, V)> = c.get("roles").map(|r| r.obj().to_vec()).unwrap_or_default();
    if c.get("v").and_then(|v| v.int()) == Some(1) && !sig.is_empty() && sget(&c, "sig") == sig && !saved.is_empty() { return ok_obj(vec![("roles", merge(&saved)), ("source", V::s("game"))]); }
    if flag(&e, "exeFound") && flag(&e, "gameFound") && flag(&e, "usmapFound") {
        if let Ok(cli) = app.make_cli("roles") {
            let r = cli.run(&["asset", "dump", ROLE_TABLE, "--from", "game"], true); let roles: Vec<(String, V)> = parse_roles(&r.docs).into_iter().map(|(k, v)| (k, V::s(&v))).collect();
            if roles.len() >= 10 { if !sig.is_empty() { app.write_json(&file, &V::obj_of(vec![("v", V::Int(1)), ("sig", V::s(&sig)), ("roles", V::Obj(roles.clone()))])); } return ok_obj(vec![("roles", merge(&roles)), ("source", V::s("game"))]); }
        }
    }
    if !saved.is_empty() { return ok_obj(vec![("roles", merge(&saved)), ("source", V::s("saved"))]); }
    ok_obj(vec![("roles", V::Obj(fb)), ("source", V::s("fallback"))])
}

// ---------------------------------------------------------------------------------------------------- the channels
pub fn route(app: &App, ch: &str, a: &[V]) -> Option<Result<V, String>> {
    let a0 = a.get(0).cloned().unwrap_or(V::Null);
    Some(match ch {
        "roles:get" => roles_get(app),
        "portraits:get" => crate::art::portraits(app),                                              // pictures read from the game (art.rs)
        "abicons:get" => crate::art::abicons(app),
        "skin:art" => crate::art::skin_art(app, &a0),
        "ns:state" => { if sc().plan.is_none() { use_saved(app); } let pl = sc().plan.clone(); ok_obj(vec![("status", status(app)), ("plan", pl.map_or(V::Null, |p| view(app, &p))), ("state", state(app))]) }
        "ns:scan" => ns_scan(app),
        "ns:toggle" => { ns_toggle(app, &a0); Ok(V::Bool(true)) }
        "ns:build:start" => run_build(app, false, false),
        "ns:build:cancel" => { app.request_cancel(F); Ok(V::Bool(true)) }
        "ns:uninstall" => ns_uninstall(app),
        "ns:edit:mods" => app.make_cli(F).and_then(|c| { let mods = nia::list_mods(&c)?; let st = state(app); ok_obj(vec![("mods", V::Arr(mods)), ("current", V::s(&sget(&app.load_settings(), "nsModName"))), ("built", V::s(&sget(&st, "name")))]) }),
        "ns:edit:load" => edit_load(app, &a0),
        "ns:edit:curves" => {
            let path = sget(&a0, "path"); if path.is_empty() { return Some(Err("no file".into())); }
            app.make_cli(F).and_then(|c| nm::inspect_game(&c, &sget(&app.env(), "gameRoot"), &path, &user_file(app, "ns-curves-work"), app.jobs())).map(|i| V::obj_of(vec![("kind", V::s(i.kind)),
                ("curves", V::Arr(i.curves.iter().map(|c| V::obj_of(vec![("label", V::s(&c.label)), ("keys", V::Int(c.keys as i64)), ("peak", V::Num(c.peak)), ("span", V::Num(c.span)), ("shape", V::s(c.shape))])).collect())), ("names", V::strs(&i.names))]))
        }
        "ns:edit:apply" => edit_apply(app, &a0),
        "ns:sfx:state" => sfx_state(app, &sget(&a0, "mod")),
        "ns:sfx:fix" => { let to = sget(&a0, "log"); sfx_fix(app, &a0, if to.is_empty() { F } else { &to }) }
        "ns:auto" => auto_check(app),
        _ => return None,
    })
}
fn ns_scan(app: &App) -> Result<V, String> {
    let cli = app.make_cli(F)?; app.acquire(F, "scan")?; app.clear_cancel(F);
    let r = (|| -> Result<V, String> {
        log(app, "Reading the camera files from the game (rivals-cli asset list)...", ""); let t0 = std::time::Instant::now();
        match scan_game(app, &cli, app.jobs()) {
            Ok(Some(p)) => { let abilities: usize = p.heroes.iter().map(|h| h.abilities.len()).sum(); log(app, &format!("Found {} camera shake / interp / montage packages in {abilities} ability folders of {} hero(es) ({:.1}s)", p.total, p.heroes.len(), t0.elapsed().as_secs_f64()), "ok");
                set_scan(app, p.clone()); ok_obj(vec![("plan", view(app, &p)), ("status", status(app))]) }
            Ok(None) => { log(app, "Scan stopped", "dim"); ok_obj(vec![("cancelled", V::Bool(true))]) }
            Err(_) if app.was_cancelled(F) => { log(app, "Scan stopped", "dim"); ok_obj(vec![("cancelled", V::Bool(true))]) }
            Err(e) => Err(e),
        }
    })();
    app.release(F); r
}
fn ns_toggle(app: &App, p: &V) {
    let s = app.load_settings(); let mut off = strs_of(s.get("nsOff")); let mut hoff = strs_of(s.get("nsHeroOff")); let on = flag(p, "on");
    let ab = sget(p, "ability"); if !ab.is_empty() { if on { vdel(&mut off, &ab); } else { vadd(&mut off, &ab); } }
    let hero = sget(p, "hero"); if !hero.is_empty() { if on { vdel(&mut hoff, &hero); } else { vadd(&mut hoff, &hero); } }
    let plan_now = sc().plan.clone();
    if let Some(V::Arr(hs)) = p.get("heroes") {         // { heroes:[id], on, withAbilities?: also every ability of those heroes }
        let with_ab = p.get("withAbilities").map_or(false, |x| x.truthy());
        for h in hs { let h = match h { V::Str(s) => s.clone(), V::Int(i) => i.to_string(), _ => String::new() };
            if on { vdel(&mut hoff, &h); } else { vadd(&mut hoff, &h); }
            if with_ab { if let Some(pl) = &plan_now { for hh in pl.heroes.iter().filter(|x| x.hero == h) { for a in &hh.abilities { if on { vdel(&mut off, &a.key); } else { vadd(&mut off, &a.key); } } } } } } }
    if let (Some(all), Some(pl)) = (p.get("allHeroAbilities").filter(|x| x.truthy()), &plan_now) { let (h, o) = (sget(all, "hero"), flag(all, "on")); for hh in pl.heroes.iter().filter(|x| x.hero == h) { for a in &hh.abilities { if o { vdel(&mut off, &a.key); } else { vadd(&mut off, &a.key); } } } }
    let mut ko = strs_of(s.get("nsInterpZero")); let mut kh = strs_of(s.get("nsInterpHeroZero")); let keep = flag(p, "keep");     // CameraInterp exclusion list
    let ia = sget(p, "interpAbility"); if !ia.is_empty() { if keep { vadd(&mut ko, &ia); } else { vdel(&mut ko, &ia); } }
    let ih = sget(p, "interpHero");
    if !ih.is_empty() { if keep { vadd(&mut kh, &ih); } else { vdel(&mut kh, &ih); } if let Some(pl) = &plan_now { for hh in pl.heroes.iter().filter(|x| x.hero == ih) { for a in &hh.abilities { vdel(&mut ko, &a.key); } } } }       // the hero as a whole replaces its single abilities (on) / goes with them (off)
    if let Some(ex) = p.get("interpHeroExcept").filter(|x| x.truthy()) {       // the hero was on the list as a whole: expand it into its own abilities, minus this one
        let (hero, except) = (sget(ex, "hero"), sget(ex, "except")); vdel(&mut kh, &hero);
        if let Some(pl) = &plan_now { for hh in pl.heroes.iter().filter(|x| x.hero == hero) { for a in &hh.abilities { if a.counts[1] > 0 { if a.key == except { vdel(&mut ko, &a.key); } else { vadd(&mut ko, &a.key); } } } } } }
    app.save_settings(&V::obj_of(vec![("nsOff", V::strs(&off)), ("nsHeroOff", V::strs(&hoff)), ("nsInterpZero", V::strs(&ko)), ("nsInterpHeroZero", V::strs(&kh))]));
}
fn ns_uninstall(app: &App) -> Result<V, String> {
    let s = app.load_settings(); let cli = app.make_cli(F)?; let name = sget(&s, "nsModName");
    let r0 = install::uninstall_mod(&cli, &anim_name(&s)); install::uninstall_mod(&cli, "zzNoShakeAnim_9999999_P"); let mut r = install::uninstall_mod(&cli, &name);
    if !flag(&r, "ok") && flag(&r0, "ok") { r = with_fields(&r, vec![("ok", V::Bool(true))]); }
    if flag(&r, "ok") { let _ = fs::remove_file(user_file(app, "noshake-state.json")); let _ = fs::remove_file(user_file(app, "noshake-manifest.json")); log(app, &format!("Removed {name} from ~mods"), "ok"); }
    Ok(r)
}
