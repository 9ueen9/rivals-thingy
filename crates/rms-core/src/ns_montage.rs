//! No Shake - animation montages (features/noshake/montage.js): the camera curves of every wanted montage are read out of the game on every build,
//! zeroed in place (camera.rs), given Skin Swap's sound tags, checked, and written into a folder laid out for `mods pack`.
use crate::camera;
use crate::cli::Cli;
use crate::extract::{self as x, Event};
use crate::install;
use crate::ns_util::{walk_files, SwapSfx};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub type Emit<'a> = &'a (dyn Fn(Event) + Sync);
pub type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);

/// a montage to read: key = lower-case path without extension, path = without extension
#[derive(Debug, Clone)]
pub struct Wanted { pub key: String, pub path: String, pub name: String, pub hero: String }
/// weapon fire / reload / switch montages: their camera kick is recoil, never an ability's camera move
fn weapon_mt(name: &str) -> bool { let l = name.to_ascii_lowercase(); ["fire", "reload", "switch", "shoot", "primary", "attack", "combo", "pistol", "rifle", "shotgun", "gatling"].iter().any(|w| l.contains(w)) }

pub struct Opts<'a> {
    pub cli: &'a Cli, pub game_root: String, pub wanted: Vec<Wanted>, pub work_dir: PathBuf, pub swap_sfx: Vec<SwapSfx>,
    pub keep_moves: bool, pub keep_moves_off: Vec<String>, pub sound_only: bool, pub label_of: &'a (dyn Fn(&SwapSfx) -> String + Sync),
    pub emit: Emit<'a>, pub cancelled: Cancelled<'a>, pub jobs: usize,
}
#[derive(Debug, Default)]
pub struct Prep {
    pub ok: bool, pub used: usize, pub none: usize, pub skipped: Vec<(String, String)>, pub keys: Vec<String>, pub by_hero: Vec<(String, usize)>, pub src: PathBuf,
    pub sfx_packages: usize, pub renamed: usize, pub no_sound: usize, pub cancelled: bool, pub empty: bool, work_dir: PathBuf,
}
impl Prep { pub fn cleanup(&self) { if !self.work_dir.as_os_str().is_empty() { let _ = fs::remove_dir_all(&self.work_dir); } } }

fn log(e: Emit, line: &str, level: &str) { e(Event::Log { line: line.to_string(), level: level.to_string() }); }
/// the package path from Marvel/Content|Plugins on, lower case, extension kept (how the extracted files are found again)
fn rel_key(f: &Path) -> String {
    let n = f.to_string_lossy().replace('\\', "/").to_lowercase();
    let at = ["marvel/content/", "marvel/plugins/"].iter().filter_map(|p| n.find(p)).min(); match at { Some(i) => n[i..].to_string(), None => n }
}
fn bump(v: &mut Vec<(String, usize)>, k: &str) { match v.iter_mut().find(|(h, _)| h == k) { Some(e) => e.1 += 1, None => v.push((k.to_string(), 1)) } }

/// Makes the zeroed montages from the game's CURRENT files. -> Err only when the game cannot be read at all
pub fn prepare(o: &Opts) -> Result<Prep, String> {
    let (cli, emit, cancelled) = (o.cli, o.emit, o.cancelled);
    let mut r = Prep { src: o.work_dir.join("src"), work_dir: o.work_dir.clone(), ..Default::default() };
    if o.wanted.is_empty() { log(emit, "Montages: nothing switched on", "dim"); r.ok = true; r.empty = true; return Ok(r); }
    let containers = x::list_containers(&o.game_root, false);
    if containers.is_empty() { return Err("No game containers (*.utoc) found - check the game folder in Settings.".into()); }
    let game = o.work_dir.join("game"); let _ = fs::remove_dir_all(&o.work_dir); fs::create_dir_all(&game).map_err(|e| e.to_string())?; fs::create_dir_all(&r.src).map_err(|e| e.to_string())?;
    let swap: HashMap<&str, &SwapSfx> = o.swap_sfx.iter().map(|e| (e.ch.as_str(), e)).collect();
    log(emit, &format!("Montages: reading {} animation montage(s) from the game and zeroing their camera curves...", o.wanted.len()), "");
    let mut names: Vec<String> = vec![]; for w in &o.wanted { let n = format!("/{}", w.name); if !names.contains(&n) { names.push(n); } }
    for chunk in names.chunks(250) {
        let fl: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let ex = x::extract_pass(cli, &containers, &game, &fl, emit, cancelled, "Montages", o.jobs);
        if ex.cancelled { r.cancelled = true; return Ok(r); }
        if ex.failed.len() == containers.len() { return Err(format!("rivals-cli could not read any game container: {}", ex.failed[0].1)); }
    }
    let mut found: HashMap<String, PathBuf> = HashMap::new(); for f in walk_files(&game) { found.insert(rel_key(&f), f); }
    let mut used: HashSet<String> = HashSet::new();
    for p in &o.wanted {
        let pl = p.path.replace('\\', "/").to_lowercase();
        let (Some(ua), Some(ue)) = (found.get(&format!("{pl}.uasset")), found.get(&format!("{pl}.uexp"))) else { r.skipped.push((p.name.clone(), "not found in the game (moved or removed)".into())); continue };
        let (Ok(ua_b), Ok(ue_b)) = (fs::read(ua), fs::read(ue)) else { r.skipped.push((p.name.clone(), "could not be read".into())); continue };
        let keep = o.keep_moves && !o.keep_moves_off.contains(&p.hero) && !weapon_mt(&p.name);
        let z = match camera::zero_camera_curves(&ua_b, &ue_b, keep) { Ok(z) => z, Err(e) => { r.skipped.push((p.name.clone(), format!("layout not recognised: {e}"))); continue } };
        let dest = |ext: &str| r.src.join(format!("{}.{ext}", p.path));
        if !z.skipped.is_empty() && z.curves.is_empty() && !o.sound_only {          // an animation sequence: compressed curves, renamed instead of zeroed
            match camera::rename_camera_curves(&ua_b) {
                Ok((buf, renamed)) if !renamed.is_empty() => {
                    if let Some(d) = dest("uasset").parent() { let _ = fs::create_dir_all(d); }
                    if fs::write(dest("uasset"), &buf).is_err() || fs::write(dest("uexp"), &ue_b).is_err() { r.skipped.push((p.name.clone(), "could not be written".into())); continue; }
                    r.used += 1; r.renamed += 1; r.keys.push(p.path.to_lowercase()); bump(&mut r.by_hero, &p.hero); continue;
                }
                Ok(_) => {}
                Err(e) => { r.skipped.push((p.name.clone(), format!("camera curves not renamed: {e}"))); continue }
            }
        }
        if !z.skipped.is_empty() { r.skipped.push((p.name.clone(), format!("camera curve layout not recognised ({} curve(s))", z.skipped.len()))); continue; }
        if o.sound_only {                                                          // only a montage that has tagged sounds can carry (or still carry) a swapped one
            let tagged = camera::sound_records(&ua_b, &ue_b).map(|s| s.iter().filter(|x| x.tag.is_some()).count()).unwrap_or(1);
            if tagged == 0 { r.no_sound += 1; continue; }
        } else if z.curves.is_empty() || z.changed == 0 { r.none += 1; continue; }
        let mut buf = z.buf.clone();
        if let Some(sw) = swap.get(p.hero.as_str()) {
            match camera::sound_records(&ua_b, &ue_b) {
                Ok(all) => { let sounds: Vec<camera::SoundRec> = all.into_iter().filter(|x| x.tag.is_some()).collect();
                    if !sounds.is_empty() { let sfx: i32 = sw.sfx.parse().unwrap_or(0); let tgt: i32 = if sw.target == "001" { 1 } else { sw.target.parse().unwrap_or(0) };
                        let (_, promoted) = camera::retag_bytes(&mut buf, &sounds, sfx, tgt); if promoted > 0 { r.sfx_packages += 1; used.insert(sw.ch.clone()); } } }
                Err(e) => { r.skipped.push((p.name.clone(), format!("sound notifies not readable: {e}"))); continue }
            }
        }
        if !camera::all_zero(&buf, &z) { r.skipped.push((p.name.clone(), "self-check failed".into())); continue; }
        if let Some(d) = dest("uasset").parent() { let _ = fs::create_dir_all(d); }
        if fs::write(dest("uasset"), &ua_b).is_err() || fs::write(dest("uexp"), &buf).is_err() { r.skipped.push((p.name.clone(), "could not be written".into())); continue; }
        r.used += 1; r.keys.push(p.path.to_lowercase()); bump(&mut r.by_hero, &p.hero);
    }
    let entries: Vec<&SwapSfx> = o.swap_sfx.iter().filter(|e| used.contains(&e.ch)).collect();
    for (h, n) in &r.by_hero { log(emit, &format!("Montages: hero {h}: {n} montage(s) zeroed"), "ok"); }
    let sk = if r.skipped.is_empty() { String::new() } else { format!(", {} left as the game ships them", r.skipped.len()) };
    if o.sound_only { log(emit, &format!("Montages: {} with sounds made again, {} without sounds left in the mod as they are{sk}", r.used, r.no_sound), if r.skipped.is_empty() { "ok" } else { "warn" }); }
    else { log(emit, &format!("Montages: {} zeroed{}, {} had no camera curves to change{sk}", r.used, if r.renamed > 0 { format!(" ({} by renaming the camera curves)", r.renamed) } else { String::new() }, r.none), if r.skipped.is_empty() { "ok" } else { "warn" }); }
    if o.sound_only && o.swap_sfx.is_empty() { /* a reset: no swapped sound is wanted */ }
    else if o.swap_sfx.is_empty() { log(emit, "Montages: no Skin Swap sound choice is recorded. If you use swapped sounds, rebuild your Skin Swap mod once (with 'Animations' sounds on) and then this mod - until then the montages keep the game's own sounds.", "dim"); }
    else if r.sfx_packages == 0 { log(emit, &format!("Montages: Skin Swap's sound choice ({}) is recorded, but none of these montages holds sounds of that skin - nothing to change", o.swap_sfx.iter().map(|e| (o.label_of)(e)).collect::<Vec<_>>().join(", ")), "warn"); }
    if r.sfx_packages > 0 { log(emit, &format!("Montages: Skin Swap's sound choice ({}) was applied to {} montage(s), so the swapped sounds stay", entries.iter().map(|e| (o.label_of)(e)).collect::<Vec<_>>().join(", "), r.sfx_packages), "ok"); }
    if !r.skipped.is_empty() { log(emit, &format!("Left as the game ships them: {}{}. If a game update changed the montage layout, send me one of these.", r.skipped.iter().take(5).map(|(n, w)| format!("{n} ({w})")).collect::<Vec<_>>().join(", "), if r.skipped.len() > 5 { ", ..." } else { "" }), "warn"); }
    r.ok = r.used > 0;
    if !r.ok && o.sound_only { log(emit, "None of these montages holds a sound that Skin Swap could have changed - the mod is already right.", "ok"); }
    else if !r.ok { log(emit, "No montage needed changing or could be changed - only the camera shake/interp part is built.", "warn"); }
    Ok(r)
}

/// fallback only: the montages as a mod of their own (used when the single-mod build fails)
pub fn install_separate(cli: &Cli, prep: &Prep, mod_name: &str, keep_backup: bool, backup_dir: &str, verify: bool, usmap: &str, emit: Emit, cancelled: Cancelled) -> Result<install::Installed, String> {
    install::install_mod(&install::Ctx { cli, src_dir: prep.src.clone(), mod_name: mod_name.to_string(), keep_backup, backup_dir: backup_dir.to_string(), verify, usmap: usmap.to_string(), emit, cancelled, waive_check: true })
}

/// Edit page: what camera curves does this game file hold? (one package, read from the game, nothing written to a mod)
pub fn inspect_game(cli: &Cli, game_root: &str, path: &str, work_dir: &Path, jobs: usize) -> Result<camera::Inspection, String> {
    let containers = x::list_containers(game_root, false); if containers.is_empty() { return Err("No game containers (*.utoc) found - check the game folder in Settings.".into()); }
    let base = path.replace('\\', "/"); let base = base.strip_suffix(".uasset").or_else(|| base.strip_suffix(".uexp")).unwrap_or(&base).to_string(); let name = base.rsplit('/').next().unwrap_or("").to_string();
    let game = work_dir.join("game"); let _ = fs::remove_dir_all(work_dir); fs::create_dir_all(&game).map_err(|e| e.to_string())?;
    let res = (|| {
        let filter = format!("/{name}"); let ex = x::extract_pass(cli, &containers, &game, &[filter.as_str()], &|_| {}, &|| false, "Curves", jobs);
        if ex.failed.len() == containers.len() { return Err(format!("rivals-cli could not read any game container: {}", ex.failed[0].1)); }
        let want = rel_key(Path::new(&base)); let (mut ua, mut ue) = (None, None);
        for f in walk_files(&game) { let k = rel_key(&f); if k == format!("{want}.uasset") { ua = Some(f); } else if k == format!("{want}.uexp") { ue = Some(f); } }
        let (Some(ua), Some(ue)) = (ua, ue) else { return Err("the file was not found in the game".to_string()) };
        camera::inspect_camera_curves(&fs::read(ua).map_err(|e| e.to_string())?, &fs::read(ue).map_err(|e| e.to_string())?)
    })();
    let _ = fs::remove_dir_all(work_dir); res
}
