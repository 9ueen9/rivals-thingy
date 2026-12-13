//! Weapon cues for Skin Swap (port of app/lib/cuecopy.js).
//! In the lobby a hero shows the skin's weapon through its ShowBP (which a swap replaces). In a match the weapon is shown by a gameplay cue Blueprint in the
//! skin's own folder, Cues/WeaponCue/<name>, and the game picks it by skin ID - so a swapped default skin kept its own weapon. This copies the new skin's weapon
//! cues over the replaced skin's, under the replaced skin's names (the same idea as the BQ copies of the Blueprints).
//!
//! A skin's cue usually BUILDS ON the cue it replaces (its parent class is the default skin's cue), directly or through another skin's cue. When the default's cue
//! becomes the new skin's cue that parent must not be the cue itself (a class that is its own ancestor crashes the game), so the original default cue is kept:
//!   - under a BQ name, when every cue that builds on it has a different short name;
//!   - under the same short name in the sibling folder Cues/WeaponCve, when one of them has the SAME short name as the cue it builds on - the package file stores
//!     one name for both, so only the package path can tell them apart. The path keeps its length, so the header does not change size.
//! Every other cue that builds on the default's is pointed at the kept original, so no other skin's weapon changes.
use crate::pkg::{rd, rewrite_bytes, wr, mkdirs, cp, Pkg, Res};
use std::path::{Path, PathBuf};

const GAME: &str = "/Game/Marvel/Characters/";
pub const MOVED: &str = "WeaponCve";                                // same length as WeaponCue, sorts after it

#[derive(Debug, Clone)]
pub struct Cue { pub stem: String, pub key: String, pub file: PathBuf }

/// the cue's key within its hero = its name without what differs from skin to skin: a 3-digit skin token (..._101402_501_BP -> ..._101402_BP) and a hero+skin ID
/// (Cue_Weapon_Loop_1045101_BP and ..._1045800_BP are the same cue). Any file in Cues/WeaponCue counts, whatever the hero's cues are called.
pub fn key_of_cue(stem: &str, ch: &str) -> String {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit());
    stem.split('_').filter(|t| !(t.len() == 3 && digits(t))).map(|t| if t.len() == 7 && digits(t) && t.starts_with(ch) { "HS" } else { t }).collect::<Vec<_>>().join("_")
}
/// the name of the kept copy of the original cue: ..._BP -> ..._BQ (same length, so the header never grows)
pub fn to_bq(n: &str) -> String {
    if let Some(h) = n.strip_suffix("BP") { return format!("{h}BQ"); }
    let mut c: Vec<char> = n.chars().collect(); if let Some(l) = c.last_mut() { *l = char::from_u32(*l as u32 + 1).unwrap_or('Q'); } c.into_iter().collect()
}
/// whole-token replacement of one short name inside a longer one (X, X_C, Default__X_C, X_GEN_VARIABLE): the first occurrence only, as in the JS
pub fn swap_tok(n: &str, from: &str, to: &str) -> String {
    let Some(i) = n.find(from) else { return n.to_string() }; let e = i + from.len(); let b = n.as_bytes();
    let ok_l = i == 0 || !b[i - 1].is_ascii_alphanumeric(); let ok_r = e == n.len() || !b[e].is_ascii_alphanumeric();
    if ok_l && ok_r { format!("{}{}{}", &n[..i], to, &n[e..]) } else { n.to_string() }
}
/// the package path (or an object path below it) with `from` replaced by `to`
fn swap_path(n: &str, from: &str, to: &str) -> String {
    if n == from { to.to_string() } else if n.starts_with(from) && n[from.len()..].starts_with('.') { format!("{to}{}", &n[from.len()..]) } else { n.to_string() }
}
fn moved_pkg(p: &str) -> String { p.replacen("/Cues/WeaponCue/", &format!("/Cues/{MOVED}/"), 1) }
fn cue_dir(root: &Path, ch: &str, skin: &str, dir: &str) -> PathBuf { root.join("Marvel").join("Content").join("Marvel").join("Characters").join(ch).join(format!("{ch}{skin}")).join("Cues").join(dir) }

/// the weapon cues of one skin (a .uasset with its .uexp), sorted by name
pub fn list_cues(root: &Path, ch: &str, skin: &str) -> Vec<Cue> {
    let d = cue_dir(root, ch, skin, "WeaponCue"); let mut out = vec![];
    let Ok(rdir) = std::fs::read_dir(&d) else { return out };
    let mut names: Vec<String> = rdir.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); names.sort();
    for f in names {
        if !f.to_lowercase().ends_with(".uasset") { continue; } let stem = f[..f.len() - 7].to_string();
        if d.join(format!("{stem}.uexp")).exists() { out.push(Cue { key: key_of_cue(&stem, ch), file: d.join(&f), stem }); }
    }
    out
}
fn put_at(out: &Path, ch: &str, skin: &str, dir: &str, stem: &str, uasset: &[u8], uexp_src: &Path) -> Res<()> {
    let d = cue_dir(out, ch, skin, dir); mkdirs(&d)?; wr(&d.join(format!("{stem}.uasset")), uasset)?; cp(uexp_src, &d.join(format!("{stem}.uexp")))
}
fn uexp_of(f: &Path) -> PathBuf { f.with_extension("uexp") }

struct Kid { skin: String, cue: Cue, d: String }

/// Skin `s_skin`'s weapon cues replace those of skin `d_skin` (the skin being replaced; "001" = the default). Returns how many cues were copied.
/// `log(line, level)`: the lines start with "Weapon cues:".
pub fn swap_weapon_cues(vanilla: &Path, out: &Path, ch: &str, s_skin: &str, d_skin: &str, log: &mut dyn FnMut(&str, &str)) -> usize {
    let sc = list_cues(vanilla, ch, s_skin); let dc = list_cues(vanilla, ch, d_skin);
    if dc.is_empty() { log(&format!("Weapon cues: skin {d_skin} has none of its own - nothing to change"), "dim"); return 0; }
    if sc.is_empty() { log(&format!("Weapon cues: skin {s_skin} has no weapon cue of its own - the weapon of skin {d_skin} stays as the game has it"), "dim"); return 0; }
    let mut pairs: Vec<(&Cue, &Cue)> = vec![];
    for s in &sc {
        let d = dc.iter().find(|x| x.key == s.key).or(if sc.len() == 1 && dc.len() == 1 { Some(&dc[0]) } else { None });
        match d { Some(d) => pairs.push((s, d)), None => log(&format!("Weapon cues: {} has no counterpart in skin {d_skin} - left out", s.stem), "dim") }
    }
    let pkg_of = |skin: &str, stem: &str| format!("{GAME}{ch}/{ch}{skin}/Cues/WeaponCue/{stem}");

    // every cue of the other skins that builds directly on one of the replaced skin's cues
    let d_pkgs: Vec<(String, &Cue)> = dc.iter().map(|d| (pkg_of(d_skin, &d.stem), d)).collect();
    let mut refs: Vec<Kid> = vec![];
    let mut skins: Vec<String> = std::fs::read_dir(vanilla.join("Marvel").join("Content").join("Marvel").join("Characters").join(ch)).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|x| x.len() == 7 && x.bytes().all(|c| c.is_ascii_digit())).map(|x| x[4..].to_string()).collect()).unwrap_or_default();
    skins.sort();
    for t in &skins {
        if t == d_skin || t == s_skin { continue; }
        for c in list_cues(vanilla, ch, t) {
            match rd(&c.file).and_then(|b| Pkg::parse_bytes(b)) {
                Ok(p) => { if let Some((_, d)) = d_pkgs.iter().find(|(pk, _)| p.names.contains(pk)) { refs.push(Kid { skin: t.clone(), d: d.stem.clone(), cue: c }); } }
                Err(e) => log(&format!("Weapon cues: skin {t} {} could not be read ({e})", c.stem), "warn"),
            }
        }
    }

    let (mut n, mut kept) = (0usize, 0usize);
    for (s, d) in pairs {
        let r: Res<()> = (|| {
            let sb = rd(&s.file)?; let sp = Pkg::parse_bytes(sb.clone())?;
            let (s_pkg, d_pkg) = (pkg_of(s_skin, &s.stem), pkg_of(d_skin, &d.stem)); let mv_pkg = moved_pkg(&d_pkg);
            let inherits = sp.names.contains(&d_pkg);                              // the new skin's cue builds on the cue that is being replaced
            let kids: Vec<&Kid> = refs.iter().filter(|r| r.d == d.stem).collect();   // other skins' cues that build on it
            let same = (inherits && s.stem == d.stem) || kids.iter().any(|r| r.cue.stem == d.stem);
            let keep = inherits || !kids.is_empty();
            let d_bq = to_bq(&d.stem);
            // the tag the game fires: the new skin's cue may carry another one than the replaced skin's cue answers to
            let dp = Pkg::parse_bytes(rd(&d.file)?)?;
            let tags_d: Vec<&String> = dp.names.iter().filter(|x| x.starts_with("GameplayCue.")).collect(); let tags_s: Vec<&String> = sp.names.iter().filter(|x| x.starts_with("GameplayCue.")).collect();
            let free_s: Vec<&&String> = tags_s.iter().filter(|x| !tags_d.contains(x)).collect(); let free_d: Vec<&&String> = tags_d.iter().filter(|x| !tags_s.contains(x)).collect();
            let mut tag_map: Option<(String, String)> = None;
            if free_s.len() == 1 && free_d.len() == 1 { tag_map = Some((free_s[0].to_string(), free_d[0].to_string())); }
            else if !free_s.is_empty() || !free_d.is_empty() {
                let j = |v: &Vec<&&String>| if v.is_empty() { "-".to_string() } else { v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ") };
                log(&format!("Weapon cues: {}: tag names differ ({} / {}) - kept as the new skin has them", s.stem, j(&free_s), j(&free_d)), "warn");
            }
            // where the original replaced cue lives on, as the package path / short name the cues that build on it must use
            let orig_pkg = if same { mv_pkg.clone() } else { pkg_of(d_skin, &d_bq) }; let orig_tok = if same { d.stem.clone() } else { d_bq.clone() };
            let f = |nm: &str| -> String {
                let sw = swap_path(nm, &s_pkg, &d_pkg); if sw != nm { return sw; }
                if keep { let r = swap_path(nm, &d_pkg, &orig_pkg); if r != nm { return r; } }
                if let Some((from, to)) = &tag_map { if from == nm { return to.clone(); } }
                if keep && !same && nm.contains(&d.stem) { return swap_tok(nm, &d.stem, &orig_tok); }
                if nm.contains(&s.stem) { swap_tok(nm, &s.stem, &d.stem) } else { nm.to_string() }
            };
            let Some(nb) = rewrite_bytes(&sb, &f, Some(&f))? else { return Ok(()) };
            if keep {                                                               // the original replaced cue stays, so what builds on it keeps its weapon
                let g = |nm: &str| -> String { let r = swap_path(nm, &d_pkg, &orig_pkg); if r != nm { r } else if same { nm.to_string() } else { swap_tok(nm, &d.stem, &d_bq) } };
                if let Some(dbq) = rewrite_bytes(&rd(&d.file)?, &g, Some(&g))? {
                    if same { put_at(out, ch, d_skin, MOVED, &d.stem, &dbq, &uexp_of(&d.file))?; } else { put_at(out, ch, d_skin, "WeaponCue", &d_bq, &dbq, &uexp_of(&d.file))?; }
                }
                if inherits {                                                       // the new skin's own package builds on it too: it follows the original as well (left alone it would build on the copy of itself in the replaced slot and the game reads its properties wrongly)
                    match rewrite_bytes(&sb, &g, Some(&g)) { Ok(Some(rb)) => { if let Err(e) = put_at(out, ch, s_skin, "WeaponCue", &s.stem, &rb, &uexp_of(&s.file)) { log(&format!("Weapon cues: skin {s_skin} {} could not be re-pointed ({e})", s.stem), "warn"); } } Ok(None) => {}, Err(e) => log(&format!("Weapon cues: skin {s_skin} {} could not be re-pointed ({e})", s.stem), "warn") }
                }
                for r in &kids {                                                    // every other skin's cue that builds on it follows the original
                    let one: Res<bool> = (|| { let cb = rd(&r.cue.file)?; match rewrite_bytes(&cb, &g, Some(&g))? { Some(rb) => { put_at(out, ch, &r.skin, "WeaponCue", &r.cue.stem, &rb, &uexp_of(&r.cue.file))?; Ok(true) } None => Ok(false) } })();
                    match one { Ok(true) => kept += 1, Ok(false) => {}, Err(e) => log(&format!("Weapon cues: skin {} {} could not be re-pointed ({e})", r.skin, r.cue.stem), "warn") }
                }
            }
            put_at(out, ch, d_skin, "WeaponCue", &d.stem, &nb, &uexp_of(&s.file))?; n += 1;
            let kept_as = if keep { format!(", original kept as {}", if same { format!("{MOVED}/{}", d.stem) } else { d_bq.clone() }) } else { String::new() };
            let tag = tag_map.as_ref().map(|(a, b)| format!(", tag {a} -> {b}")).unwrap_or_default();
            log(&format!("Weapon cues: {} <- skin {s_skin} ({}){kept_as}{tag}", d.stem, s.stem), "ok");
            Ok(())
        })();
        if let Err(e) = r { log(&format!("Weapon cues: {} could not be copied ({e}) - the weapon of skin {d_skin} stays as the game has it", s.stem), "warn"); }
    }
    if kept > 0 { log(&format!("Weapon cues: {kept} cue(s) of other skins now build on the original {}cue", if d_skin == "001" { "default " } else { "" }), "dim"); }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_names() {
        assert_eq!(key_of_cue("Cue_Weapon_Loop_101401_102_BP", "1014"), "Cue_Weapon_Loop_101401_BP");
        assert_eq!(key_of_cue("Cue_Weapon_Loop_101401_BP", "1014"), "Cue_Weapon_Loop_101401_BP");
        assert_eq!(key_of_cue("Cue_Weapon_Loop_1045101_BP", "1045"), key_of_cue("Cue_Weapon_Loop_1045800_BP", "1045"));
        assert_eq!(key_of_cue("Cue_Weapon_Loop_1045101_800_BP", "1045"), "Cue_Weapon_Loop_HS_BP");
        assert_eq!(key_of_cue("Cue_Weapon_Fire_103301_300_BP", "1033"), "Cue_Weapon_Fire_103301_BP");
        assert_ne!(key_of_cue("Cue_Weapon_Fire_103301_BP", "1033"), key_of_cue("Cue_Weapon_Loop_103301_BP", "1033"));
        assert_eq!(to_bq("Cue_Weapon_Loop_101401_BP"), "Cue_Weapon_Loop_101401_BQ"); assert_eq!(to_bq("Cue_Fire"), "Cue_Firf");
        assert_eq!(swap_tok("Cue_X_BP_C", "Cue_X_BP", "Cue_X_BQ"), "Cue_X_BQ_C"); assert_eq!(swap_tok("Cue_X_BPx", "Cue_X_BP", "Q"), "Cue_X_BPx"); assert_eq!(swap_tok("Default__Cue_X_BP_C", "Cue_X_BP", "Cue_X_BQ"), "Default__Cue_X_BQ_C");
        assert_eq!(moved_pkg("/Game/Marvel/Characters/1014/1014001/Cues/WeaponCue/A").len(), "/Game/Marvel/Characters/1014/1014001/Cues/WeaponCue/A".len());
        assert_eq!(swap_path("/a/b.c", "/a/b", "/x/y"), "/x/y.c"); assert_eq!(swap_path("/a/bb", "/a/b", "/x/y"), "/a/bb");
    }
}
