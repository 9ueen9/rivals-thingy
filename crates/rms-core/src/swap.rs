//! Skin Swap engine (port of engine/mrswap.py, the part the app uses): scanning a vanilla extraction, what a swap needs (preflight),
//! the from-scratch build and the consistency check of the result.
use crate::pkg::*;
use crate::rx::{self, Regex};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 3] = ["Child", "Show", "Like"];
const HDR: [u8; 6] = [0x80, 0x03, 0x01, 0x80, 0x03, 0x01];
pub const GAS_ROWS: [(&str, [&str; 2]); 1] = [("1014", ["10147005", "10147006"])];
pub fn gas_rows_of(c: &str) -> Option<[&'static str; 2]> { GAS_ROWS.iter().find(|(k, _)| *k == c).map(|(_, v)| *v) }

fn valid_skin(v: i32) -> bool { v == 0 || v == 1 || v == 999 || (100..=899).contains(&v) }
fn tag_ok(v: i32) -> bool { valid_skin(v) || (2..=99).contains(&v) }
pub fn class_name(h: &Pkg, imps: &[Import], e: &Export) -> Res<String> {
    if e.cls < 0 { Ok(h.name(imps.get((-(e.cls as i64) - 1) as usize).ok_or("import index out of range")?.on.0)?.to_string()) } else { Ok("?".into()) }
}
fn imp(im: &[Import], v: i32) -> Res<&Import> { im.get((-(v as i64) - 1) as usize).ok_or_else(|| "import index out of range".to_string()) }

/// 'AnimationDataAssets@1016001 x7, ...': which skin folders the animation assets a Blueprint refers to live in (for the build log)
fn anim_refs(path: &str) -> Res<String> {
    const KINDS: [(&str, &str); 4] = [("AnimationDataAssets", "/AnimationDataAssets/"), ("Animations", "/Animations/"), ("AnimBP", "AnimBP"), ("ResTable", "ResTable")];
    let mut c: BTreeMap<(String, String), usize> = BTreeMap::new(); let names: BTreeSet<String> = Pkg::parse(Path::new(path))?.names.iter().cloned().collect();
    for n in &names {
        let p: Vec<&str> = n.split('/').collect();
        if p.len() < 6 || p[..4] != ["", "Game", "Marvel", "Characters"] { continue; }
        for (kind, key) in KINDS { if n.contains(key) { *c.entry((kind.to_string(), p[5].to_string())).or_insert(0) += 1; break; } }
    }
    Ok(if c.is_empty() { "none".to_string() } else { c.iter().map(|(k, v)| format!("{}@{} x{}", k.0, k.1, v)).collect::<Vec<_>>().join(", ") })
}

// ---------------------------------------------------------------- sounds that live in animation files
/// (position, skin) of the skin-tag field of the notify record whose name FName sits at d[k]
fn locate_tag(d: &[u8], k: usize) -> Res<Option<(usize, i32)>> {
    let Some(hp) = find(d, &HDR, k, k + 90) else { return Ok(None) };
    let (a, b) = (i32_at(d, hp + 6)?, i32_at(d, hp + 10)?);
    if valid_skin(a) && !(a == 1 && b != 0 && tag_ok(b)) { return Ok(Some((hp + 6, a))); }
    if (2..100).contains(&a) || (a == 1 && tag_ok(b)) { if tag_ok(b) { return Ok(Some((hp + 10, b))); } }
    Ok(None)
}
pub struct AnimRec { pub cls: String, pub tag: Option<i32>, pub upos: Option<usize> }
/// (.uexp bytes, a record per AN_Ak* sound notify)
fn anim_records(uasset: &str) -> Res<(Vec<u8>, Vec<AnimRec>)> {
    let h = Pkg::parse(Path::new(uasset))?; let u = rd(&with_ext(uasset, ".uexp"))?; let mut out = vec![];
    let akn: Vec<&String> = h.names.iter().filter(|n| n.starts_with("AN_Ak")).collect();
    if akn.is_empty() { return Ok((u, out)); }
    let (exps, imps) = (h.exports()?, h.imports()?);
    for (i, e) in exps.iter().enumerate() {
        let c = class_name(&h, &imps, e)?; if !c.starts_with("AN_Ak") { continue; }
        let mut k = None;
        for nm in &akn { let idx = h.names.iter().position(|x| x == *nm).unwrap() as i32; k = find(&u, &pack3(idx, 0, i as i32 + 1), 0, u.len()); if k.is_some() { break; } }
        let loc = match k { Some(k) => locate_tag(&u, k)?, None => None };
        out.push(AnimRec { cls: c, tag: loc.map(|l| l.1), upos: loc.map(|l| l.0) });
    }
    Ok((u, out))
}
/// default skin assets that can hold skin-tagged sounds: everything under <char>001/Animations and <char>001/Weapons
pub fn find_sound_assets(vanilla: &str, ch: &str) -> Vec<String> { find_skin_sound_assets(vanilla, ch, "001") }
/// the same for any skin's folder (<char><skin>/Animations and /Weapons)
pub fn find_skin_sound_assets(vanilla: &str, ch: &str, skin: &str) -> Vec<String> {
    let rx = Regex::new(&format!(r"(?:^|/){ch}/{ch}{skin}/(?:Animations|Weapons)(?:/|$)")); let mut res = vec![];
    for (dp, fs) in walk(Path::new(vanilla)) {
        if rx.search(&format!("{}/", fwd(&dp))).is_none() { continue; }
        for f in fs { let p = dp.join(&f); let ps = p.to_string_lossy().to_string(); if f.ends_with(".uasset") && with_ext(&ps, ".uexp").is_file() { res.push(ps); } }
    }
    res
}
#[derive(Clone, Default)]
pub struct SoundInfo { pub assets: usize, pub tags: BTreeMap<i32, usize>, pub tables: BTreeSet<String> }
#[derive(Clone, Default)]
pub struct GasSkin { pub path: String, pub rows: Vec<(String, (String, String))> }
#[derive(Clone, Default)]
pub struct GasInfo { pub default: Option<String>, pub skins: BTreeMap<String, GasSkin> }

/// {row name: (AkAudioEvent name, its package path)} for a *_GAS_SoundTable (each row holds exactly one event reference)
pub fn gas_rows(uasset: &str) -> Res<Vec<(String, (String, String))>> {
    let h = Pkg::parse(Path::new(uasset))?; let u = rd(&with_ext(uasset, ".uexp"))?; let im = h.imports()?;
    let rowidx: Vec<usize> = h.names.iter().enumerate().filter(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).map(|(i, _)| i).collect();
    let mut keys: Vec<(usize, usize)> = vec![];
    for &i in &rowidx { let mut pat = (i as i32).to_le_bytes().to_vec(); pat.extend(0i32.to_le_bytes()); pat.extend([0x80, 0x1f, 0x40]);
        let mut k = find(&u, &pat, 0, u.len()); while let Some(p) = k { keys.push((p, i)); k = find(&u, &pat, p + 1, u.len()); } }
    keys.sort(); let starts: Vec<usize> = keys.iter().map(|k| k.0).collect(); let mut out: Vec<(String, (String, String))> = vec![];
    if u.len() >= 8 { for o in 0..u.len() - 8 {
        let v = i32_at(&u, o)?;
        if !(-(im.len() as i64) <= v as i64 && v <= -1 && &u[o + 4..o + 7] == [1, 1, 1]) { continue; }
        let ii = imp(&im, v)?; let ev = h.nm(ii.on)?; if !ev.starts_with("sfx_") { continue; }
        let j = starts.partition_point(|&s| s < o) as i64 - 1; if j < 0 { continue; }
        let pk = if ii.outer < 0 { h.nm(imp(&im, ii.outer)?.on)? } else { String::new() };
        let key = h.names[keys[j as usize].1].clone();
        match out.iter_mut().find(|(k, _)| *k == key) { Some(e) => e.1 = (ev, pk), None => out.push((key, (ev, pk))) }
    } }
    if out.len() != rowidx.len() { return Err(format!("ValueError: could not read all {} rows of {} (found {})", rowidx.len(), base(uasset), out.len())); }
    Ok(out)
}
fn row_of<'a>(rows: &'a [(String, (String, String))], r: &str) -> Option<&'a (String, String)> { rows.iter().find(|x| x.0 == r).map(|x| &x.1) }

// ---------------------------------------------------------------- scanning a vanilla folder
#[derive(Clone, Debug)]
pub struct Hero {
    pub char: String, pub name: String, pub full: Vec<String>, pub partial: Vec<(String, Vec<String>)>, pub stems: BTreeMap<String, BTreeMap<String, String>>,
    pub tables: Vec<String>, pub default_ok: bool, pub listed: Vec<String>, pub missing: Vec<String>, pub unlisted: Vec<String>,
}
#[derive(Clone, Debug)]
pub struct Info { pub vanilla: String, pub hero_names: Vec<(String, String)>, pub skin_names: HashMap<String, String>, pub heroes: Vec<(String, Hero)>, pub bp_files: usize, pub tables: usize }
pub type Bps = BTreeMap<(String, String, String), String>;
pub type Tabs = BTreeMap<(String, String), String>;

pub fn bp_stem_re() -> &'static str { r"(?:[A-Z][A-Za-z]+_){0,2}(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?" }
/// 'ChildBP' -> 'Child'; 'ChildBP_Vanguard' -> 'Child_Vanguard'; '10111_ChildBP' -> 'Child_10111'
pub fn bp_kind(stem: &str) -> String {
    let m = Regex::new(r"^((?:[A-Z][A-Za-z]+_){0,2})(?:(\d{5})_)?(Child|Show|Like)(?:BP|Actor_BP)(?:_([A-Z][a-z]+))?$").match_(stem).unwrap();
    let g = |i: usize| m.group(i).unwrap_or_default();
    let (g1, g2, g4) = (g(1), g(2), g(4));
    format!("{}{}{}{}", g(3), if !g1.is_empty() { format!("_{}", g1.trim_end_matches('_')) } else { String::new() }, if !g2.is_empty() { format!("_{g2}") } else { String::new() }, if !g4.is_empty() { format!("_{g4}") } else { String::new() })
}
pub fn stem_of(path: &str) -> String { let b = base(path); let b = Regex::new(r"^\d{7}_").sub(&b, |_| String::new()); b[..b.len() - 7].to_string() }
pub fn to_bq_name(n: &str) -> String {
    let re = Regex::new(r"BP(?=(?:_[A-Z][a-z]+)?$)"); match re.search(n) { Some(m) => { let c: Vec<char> = n.chars().collect(); format!("{}BQ{}", c[..m.start()].iter().collect::<String>(), c[m.end()..].iter().collect::<String>()) } None => n.to_string() }
}

pub fn scan_vanilla(root: &str) -> (Bps, Tabs) {
    let bpname = Regex::new(&format!(r"^(\d{{4}})(\d{{3}})_({})\.uasset$", bp_stem_re())); let tabre = Regex::new(r"^(\d{4})(\d{3})_SoundTable\.uasset$");
    let (mut bps, mut tabs) = (Bps::new(), Tabs::new());
    for (dp, mut fs) in walk(Path::new(root)) {
        fs.sort_by(|a, b| (a.contains("Actor_BP"), a).cmp(&(b.contains("Actor_BP"), b)));      // a plain _ChildBP wins over _ChildActor_BP
        for f in fs {
            if let Some(m) = bpname.match_(&f) { if dp.join(format!("{}.uexp", &f[..f.len() - 7])).exists() { bps.entry((m.group(1).unwrap(), m.group(2).unwrap(), bp_kind(&m.group(3).unwrap()))).or_insert_with(|| dp.join(&f).to_string_lossy().to_string()); } }
            if let Some(m) = tabre.match_(&f) { tabs.entry((m.group(1).unwrap(), m.group(2).unwrap())).or_insert_with(|| dp.join(&f).to_string_lossy().to_string()); }
        }
    }
    (bps, tabs)
}

fn id_cells(line: &str) -> (Vec<String>, usize, bool) {
    // -> (cells, skin column, is a '|' table line)
    if line.contains('|') { (line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect(), 2, true) }
    else { let cells: Vec<String> = line.split('\t').map(|c| c.trim().to_string()).collect(); let d4 = cells.first().map_or(false, |c| Regex::new(r"\d{4}").fullmatch(c).is_some()); let col = if cells.len() >= 3 && d4 { 2 } else { 0 }; (cells, col, false) }
}
fn read_lines(path: &str) -> Res<Vec<String>> { let t = String::from_utf8(rd(Path::new(path))?).map_err(|e| e.to_string())?; Ok(t.split('\n').map(|l| l.trim_end_matches(|c| c == '\r' || c == '\n').to_string()).collect::<Vec<_>>()) }
fn is_n(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|c| c.is_ascii_digit()) }
/// skin ids listed for a hero (MarvelRivalsCharacterIDs.md or hero_id.txt)
pub fn read_ids(path: &str, ch: &str) -> Res<Vec<String>> {
    let (mut skins, mut cur) = (vec![], None::<String>);
    for line in read_lines(path)? {
        let (cells, col, _) = id_cells(&line);
        if cells.len() <= col || !is_n(&cells[col], 7) { continue; }
        if is_n(&cells[0], 4) { cur = Some(cells[0].clone()); }
        if cur.as_deref() == Some(ch) { skins.push(cells[col].clone()); }
    }
    Ok(skins)
}
pub fn read_names(path: &str) -> Res<HashMap<String, String>> {
    let mut names = HashMap::new();
    for line in read_lines(path)? { let (cells, col, _) = id_cells(&line); if cells.len() > col + 1 && is_n(&cells[col], 7) { names.insert(cells[col].clone(), cells[col + 1].clone()); } }
    Ok(names)
}
pub fn read_heroes(path: &str) -> Res<Vec<(String, String)>> {
    let mut heroes: Vec<(String, String)> = vec![];
    for line in read_lines(path)? {
        let cells: Vec<String> = if line.contains('|') { line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect() } else { line.split('\t').map(|c| c.trim().to_string()).collect() };
        if cells.len() >= 3 && is_n(&cells[0], 4) && is_n(&cells[2], 7) { match heroes.iter_mut().find(|h| h.0 == cells[0]) { Some(h) => h.1 = cells[1].clone(), None => heroes.push((cells[0].clone(), cells[1].clone())) } }
    }
    Ok(heroes)
}

#[derive(Default)]
pub struct Engine { sound: HashMap<(String, String), SoundInfo>, gas: HashMap<(String, String), GasInfo>, pub(crate) family: crate::json::V }
fn abs_key(v: &str, ch: &str) -> (String, String) { (std::fs::canonicalize(v).map(|p| p.to_string_lossy().to_string()).unwrap_or(v.to_string()), ch.to_string()) }

impl Engine {
    pub fn new() -> Engine { Engine::default() }
    pub fn clear_caches(&mut self) { self.sound.clear(); self.gas.clear(); }
    pub fn forget(&mut self, vanilla: &str, ch: &str) { let k = abs_key(vanilla, ch); self.sound.remove(&k); self.gas.remove(&k); }
    /// {'assets': animation files found, 'tags': {skin tag: sound entries}} (cached)
    pub fn sound_info(&mut self, vanilla: &str, ch: &str) -> SoundInfo {
        let key = abs_key(vanilla, ch);
        if !self.sound.contains_key(&key) {
            let files = find_sound_assets(vanilla, ch); let mut tags = BTreeMap::new();
            for f in &files {
                let mut run = || -> Res<()> {
                    if !Pkg::parse(Path::new(f))?.names.iter().any(|n| n.starts_with("AN_Ak")) { return Ok(()); }
                    for r in anim_records(f)?.1 { if let Some(t) = r.tag { if (2..=899).contains(&t) { *tags.entry(t).or_insert(0) += 1; } } }
                    Ok(())
                }; let _ = run();
            }
            let trx = Regex::new(&format!(r"^{ch}(\d{{3}})_SoundTable\.uasset$")); let mut tables = BTreeSet::new();
            for (_, fs) in walk(Path::new(vanilla)) { for f in fs { if let Some(m) = trx.match_(&f) { if let Some(g) = m.group(1) { tables.insert(g); } } } }
            self.sound.insert(key.clone(), SoundInfo { assets: files.len(), tags, tables });
        }
        self.sound[&key].clone()
    }
    /// 3-digit skin numbers whose sounds can be used: a SoundTable and/or tagged sounds in the default's animations
    pub fn sound_skins(&mut self, vanilla: &str, ch: &str, tabs: &[String]) -> Vec<String> {
        let mut s: BTreeSet<String> = tabs.iter().filter(|x| *x != "001").cloned().collect();
        for t in self.sound_info(vanilla, ch).tags.keys() { s.insert(format!("{t:03}")); }
        for k in self.gas_info(vanilla, ch).skins.keys() { s.insert(k.clone()); }
        s.into_iter().collect()
    }
    pub fn gas_info(&mut self, vanilla: &str, ch: &str) -> GasInfo {
        let key = abs_key(vanilla, ch); if let Some(g) = self.gas.get(&key) { return g.clone(); }
        let mut res = GasInfo::default();
        if let Some(need) = gas_rows_of(ch) {
            let re = Regex::new(&format!(r"^{ch}(\d{{3}})_GAS_SoundTable\.uasset$"));
            for (dp, fs) in walk(Path::new(vanilla)) { for f in fs {
                let p = dp.join(&f).to_string_lossy().to_string(); let Some(mt) = re.match_(&f) else { continue }; if !with_ext(&p, ".uexp").is_file() { continue; }
                let sk = mt.group(1).unwrap();
                if sk == "001" { if res.default.is_none() { res.default = Some(p); } continue; }
                if res.skins.contains_key(&sk) { continue; }
                let Ok(rows) = gas_rows(&p) else { continue };
                if need.iter().all(|r| row_of(&rows, r).map_or(false, |v| v.0.starts_with(&format!("sfx_{ch}{sk}_")))) { res.skins.insert(sk, GasSkin { path: p, rows }); }
            } }
        }
        self.gas.insert(key, res.clone()); res
    }
    pub fn analyze_folder(&mut self, vanilla: &str, ids: Option<&str>) -> Res<Info> {
        let (bps, tabs) = scan_vanilla(vanilla);
        let hero_names = match ids { Some(i) => read_heroes(i)?, None => vec![] }; let skin_names = match ids { Some(i) => read_names(i)?, None => HashMap::new() };
        let mut res = Info { vanilla: vanilla.into(), hero_names: hero_names.clone(), skin_names, heroes: vec![], bp_files: bps.len(), tables: tabs.len() };
        let chars: BTreeSet<&String> = bps.keys().map(|k| &k.0).collect();
        for c in chars {
            let mut kinds: BTreeMap<&String, BTreeSet<&String>> = BTreeMap::new();
            for (cc, s, k) in bps.keys() { if cc == c { kinds.entry(s).or_default().insert(k); } }
            let has_all = |v: &BTreeSet<&String>| KINDS.iter().all(|k| v.iter().any(|x| x.as_str() == *k));
            let full: Vec<String> = kinds.iter().filter(|(_, v)| has_all(v)).map(|(s, _)| (*s).clone()).collect();
            let partial: Vec<(String, Vec<String>)> = kinds.iter().filter(|(_, v)| !has_all(v)).map(|(s, v)| ((*s).clone(), KINDS.iter().filter(|k| !v.iter().any(|x| x.as_str() == **k)).map(|k| k.to_string()).collect::<Vec<_>>())).collect();
            let mut partial = partial; for p in partial.iter_mut() { p.1.sort(); }
            let listed: Vec<String> = match ids { Some(i) => read_ids(i, c)?.iter().map(|x| x[4..].to_string()).collect(), None => vec![] };
            let mut stems: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
            for s in kinds.keys() { stems.insert((*s).clone(), BTreeMap::new()); }
            for ((cc, ss, k), p) in &bps { if cc == c { stems.get_mut(ss).unwrap().insert(k.clone(), stem_of(p)); } }
            let tables: Vec<String> = tabs.keys().filter(|(cc, _)| cc == c).map(|(_, s)| s.clone()).collect();
            let missing: Vec<String> = listed.iter().filter(|s| !full.contains(s)).cloned().collect();
            let unlisted: Vec<String> = full.iter().filter(|s| *s != "001" && !listed.is_empty() && !listed.contains(s)).cloned().collect();
            let name = hero_names.iter().find(|h| h.0 == *c).map(|h| h.1.clone()).unwrap_or_default();
            res.heroes.push((c.clone(), Hero { char: c.clone(), name, default_ok: full.iter().any(|s| s == "001"), full, partial, stems, tables, listed, missing, unlisted }));
        }
        Ok(res)
    }
}

// ---------------------------------------------------------------- what a swap needs (shown before building)
pub fn preflight(eng: &mut Engine, info: &Info, ch: &str, new_skin: &str, sfx: &str, target: &str, follow: bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![]; let mut add = |l: &str, t: String| out.push((l.to_string(), t));
    let target = if target.is_empty() { "001" } else { target }; let is_default = target == "001";
    let Some(h) = info.heroes.iter().find(|x| x.0 == ch).map(|x| &x.1) else { return vec![("error".into(), format!("No Blueprints for hero {ch} were found in the folder."))] };
    let kinds_s: Vec<String> = KINDS.iter().map(|k| k.to_string()).collect();
    let part = |s: &str| -> Vec<String> { h.partial.iter().find(|p| p.0 == s).map(|p| p.1.clone()).unwrap_or(kinds_s.clone()) };
    if is_default && !h.default_ok { add("error", format!("The default skin ({ch}001) needs all three Blueprints (ChildBP, ShowBP, LikeBP). Missing: {}.", part("001").join(", "))); }
    if !is_default {
        if !h.full.iter().any(|s| s == target) { add("error", format!("The skin to replace ({ch}{target}) does not have all three Blueprints in the folder (missing: {}).", part(target).join(", "))); }
        if !new_skin.is_empty() && new_skin == target { add("error", "The new skin and the skin to replace are the same.".into()); }
    }
    if !new_skin.is_empty() && is_default && h.default_ok && h.full.iter().any(|s| s == new_skin) {
        for k in KINDS { let a_ = h.stems["001"].get(k); let b_ = h.stems[new_skin].get(k);
            if let (Some(a_), Some(b_)) = (a_, b_) { if a_.chars().count() != b_.chars().count() { add("error", format!("The default skin's {k} Blueprint is named {ch}001_{a_} but skin {new_skin}'s is {ch}{new_skin}_{b_}. Names of different length cannot be swapped yet (the file header would have to grow). Pick a skin that uses the same name, or send me the hero's file list.")); } } }
    }
    if !new_skin.is_empty() {
        if !h.full.iter().any(|s| s == new_skin) { add("error", format!("Skin {ch}{new_skin} does not have all three Blueprints in the folder (missing: {}).", part(new_skin).join(", "))); }
        let ss = eng.sound_skins(&info.vanilla, ch, &h.tables); let sinf = eng.sound_info(&info.vanilla, ch);
        if sfx != "same" && sfx != "default" && !ss.iter().any(|s| s == sfx) { add("error", format!("Skin {sfx} has no sounds in your folder (no {ch}{sfx}_SoundTable and no tagged sounds in the default skin's animations).")); }
        if sfx == target { add("error", "Sounds cannot come from the skin that is being replaced.".into()); }
        if sfx == "same" && !ss.iter().any(|s| s == new_skin) { add("info", format!("Skin {new_skin} has no sounds of its own, so {} keeps its sounds. Pick another skin under \"Sound effects from\" (e.g. its base skin) to change them.", if is_default { "the default skin".to_string() } else { format!("skin {target}") })); }
        if sfx != "default" && sinf.assets == 0 { add("warn", format!("No {ch}001/Animations or {ch}001/Weapons files in the folder. Many sounds (primary fire, footsteps, abilities - all of Psylocke's) live there and cannot be swapped without them.")); }
    }
    if !new_skin.is_empty() && gas_rows_of(ch).is_some() && sfx != "default" {
        let gi = eng.gas_info(&info.vanilla, ch); let tgt = if sfx == "same" { new_skin } else { sfx };
        if gi.skins.contains_key(tgt) && (is_default || gi.skins.contains_key(target)) {
            add("info", format!("Team-up primary-fire sounds will come from skin {tgt} ({ch}{tgt}_GAS_SoundTable)."));
            if is_default && gi.default.is_none() { add("info", format!("No {ch}001_GAS_SoundTable in the folder - it will be built from the skin's own table. Extract the vanilla one too for an exact copy.")); }
        }
    }
    let others = h.full.iter().filter(|s| *s != "001").count();
    if is_default && follow { add("info", format!("The {others} other skin(s) will take the new look too (they inherit the swapped default).")); }
    else if is_default { add("info", format!("{others} other skin(s) will be re-pointed to the original default.")); }
    else { add("info", format!("Skin {target} will be overwritten in place. The default and all other skins stay untouched.")); }
    if !h.missing.is_empty() { add("warn", format!("Skins in your ID list with no complete Blueprints in the folder: {}. Extract their _ChildBP/_ShowBP/_LikeBP too, or they will inherit the swapped default and can crash the lobby.", h.missing.join(", "))); }
    if !h.unlisted.is_empty() { add("warn", format!("Skins found in the folder but not in your ID list (new skins?): {}. They will be handled; update the ID list so future warnings stay accurate.", h.unlisted.join(", "))); }
    if !h.partial.is_empty() { add("warn", format!("Incomplete Blueprint sets: {}.", h.partial.iter().filter(|(s, _)| s != "001").map(|(s, m)| format!("{s} missing {}", m.join("/"))).collect::<Vec<_>>().join("; "))); }
    out
}

// ---------------------------------------------------------------- building
/// another swap of the same hero whose sound choice this build keeps too ("keep both skins' sounds"): the animation files the default folder shares carry every skin's tagged sounds, so a build that writes them must also write the other swap's retag, or whichever mod loads last undoes the other
#[derive(Debug, Clone, PartialEq)]
pub struct Also { pub sfx: i32, pub tgt: i32, pub alias: Option<i32>, pub voice: Option<i32> }
#[derive(Clone, Debug, Default)]
pub struct Args { pub vanilla: String, pub out: String, pub ch: String, pub new_skin: String, pub target: String, pub sfx_skin: Option<String>, pub voice_skin: Option<String>, pub no_sfx: bool, pub replace: String, pub follow: bool, pub ids: Option<String>, pub also: Vec<Also> }
impl Args { pub fn tgt(&self) -> &str { if self.target.is_empty() { "001" } else { &self.target } } }

/// the costume number whose voice the chosen skin speaks with (from the game's skin table), when it is another one than the skin itself / its animation tag / the replaced skin; else None
fn voice_tag(a: &Args, tag: i32, used: i32, tgt_tag: i32) -> Option<i32> { voice_of(a.voice_skin.as_deref(), tag, used, tgt_tag) }
fn voice_of(voice: Option<&str>, tag: i32, used: i32, tgt_tag: i32) -> Option<i32> {
    let v: i32 = voice?.trim().parse().ok()?;
    if v != 0 && ![tag, used, tgt_tag].contains(&v) && (100..=899).contains(&v) { Some(v) } else { None }
}
/// the other swaps of this hero whose sounds this build keeps: (sound skin, replaced skin, voice costume or "") of each; only those whose sounds live in the default folder's animations count, and not the one replaced by this build
pub fn also_list(info: &SoundInfo, own_tgt: &str, list: &[(String, String, String)]) -> Vec<Also> {
    let own: i32 = if own_tgt.is_empty() || own_tgt == "001" { 1 } else { own_tgt.parse().unwrap_or(0) };
    list.iter().filter_map(|(sfx, tgt, voice)| {
        let s: i32 = sfx.trim().parse().ok()?; let t: i32 = if tgt.is_empty() || tgt == "001" { 1 } else { tgt.trim().parse().ok()? };
        if t == own { return None; }
        let used = anim_tag(info, s)?;
        Some(Also { sfx: s, tgt: t, alias: if used != s { Some(used) } else { None }, voice: voice_of(if voice.is_empty() { None } else { Some(voice.as_str()) }, s, used, t) })
    }).collect()
}
/// skin folders besides the default's whose animations the swapped default may play: the chosen skin's, its animation tag's, and the costume whose voice it speaks with (Lady Loki = 502, her Blueprint folder 002)
fn sound_folders(a: &Args, tag: i32, used: i32, tgt_tag: i32) -> Vec<String> {
    let mut f: Vec<String> = vec![]; let mut add = |x: String| if !f.contains(&x) { f.push(x) };
    add(format!("{tag:03}")); add(format!("{used:03}"));
    if let Some(v) = voice_tag(a, tag, used, tgt_tag) { add(format!("{v:03}")); if (502..=599).contains(&v) { add(format!("{:03}", v - 500)); } }
    f
}

/// folder of a Blueprint below its skin folder: '' for 1024001/1024001_ChildBP, 'CrowStorm/' for Hela's 1024001/CrowStorm/1024001_CrowStorm_ChildActor_BP
pub fn sub_of(path: &str) -> String {
    Regex::new(r"/Characters/\d{4}/\d{7}/((?:[^/]+/)*)[^/]+$").search(&path.replace('\\', "/")).and_then(|m| m.group(1)).unwrap_or_default()
}
pub fn write(out_dir: &str, ch: &str, skin: &str, name: &str, uasset: &[u8], uexp_src: &str, sub: &str) -> Res<()> {
    let mut d = Path::new(out_dir).join("Marvel").join("Content").join("Marvel").join("Characters").join(ch).join(skin);
    for x in sub.split('/').filter(|x| !x.is_empty()) { d = d.join(x); }
    mkdirs(&d)?; wr(&d.join(format!("{name}.uasset")), uasset)?; cp(&with_ext(uexp_src, ".uexp"), &d.join(format!("{name}.uexp")))
}
fn pyrepr(m: &BTreeMap<String, usize>) -> String { format!("{{{}}}", m.iter().map(|(k, v)| format!("'{k}': {v}")).collect::<Vec<_>>().join(", ")) }

/// the tag the sounds of skin `n` carry inside the animations: `n` itself, or - for the 00x skins, whose animation sounds are filed under the same costume's 5xx number
/// (skin 002 = Lady Loki = tag 502: her melee voice is only there) - `n + 500`. None when there are none
pub fn anim_tag(info: &SoundInfo, n: i32) -> Option<i32> {
    let tags = &info.tags;
    if tags.get(&n).copied().unwrap_or(0) > 0 { return Some(n); }
    if n > 0 && n < 100 && info.tables.contains(&format!("{n:03}")) && tags.get(&(n + 500)).copied().unwrap_or(0) > 0 { return Some(n + 500); }
    None
}

/// one retag pass over an asset's sound notifies (the tags are changed in the .uexp bytes and in `recs`, so a second pass sees the first one's result) -> (parked, promoted, notes, promoted by the voice)
/// `voice` = the costume whose voice the chosen skin speaks with: its breathing notifies carry that costume's tag, so where the chosen skin has none of its own they are used
fn retag_pass(u: &mut Vec<u8>, recs: &mut [AnimRec], sfx_tag: i32, tgt_tag: i32, alias: Option<i32>, voice: Option<i32>) -> (usize, usize, Vec<String>, usize) {
    let (mut parked, mut promoted, mut by_voice) = (0, 0, 0); let mut notes = vec![];
    let classes: BTreeSet<String> = recs.iter().map(|r| r.cls.clone()).collect();
    for cls in classes {
        let grp: Vec<usize> = (0..recs.len()).filter(|&i| recs[i].cls == cls && recs[i].tag.is_some()).collect();
        let d: Vec<usize> = grp.iter().copied().filter(|&i| recs[i].tag == Some(tgt_tag)).collect(); let mut t: Vec<usize> = grp.iter().copied().filter(|&i| recs[i].tag == Some(sfx_tag)).collect(); let mut used = sfx_tag;
        if t.is_empty() { if let Some(al) = alias { t = grp.iter().copied().filter(|&i| recs[i].tag == Some(al)).collect(); used = al; } }      // a 00x skin with a SoundTable of its own: its animation sounds are tagged 5xx
        let mut via = false;
        if t.is_empty() && cls.starts_with("AN_AkEventBreath") { if let Some(vt) = voice { t = grp.iter().copied().filter(|&i| recs[i].tag == Some(vt)).collect(); used = vt; via = !t.is_empty(); } }      // breathing is part of the voice
        if t.is_empty() { continue; }
        if d.len() > t.len() { notes.push(format!("{cls}: default has {} entries but skin {used} only {} - left unchanged", d.len(), t.len())); continue; }
        for &i in &d { put_u16(u, recs[i].upos.unwrap(), 999); recs[i].tag = Some(999); parked += 1; }
        for &i in &t { put_u16(u, recs[i].upos.unwrap(), tgt_tag as u16); recs[i].tag = Some(tgt_tag); promoted += 1; }
        if via { by_voice += t.len(); }
    }
    (parked, promoted, notes, by_voice)
}

/// -> (new .uexp, parked, promoted, notes, unreadable, promoted by the voice)
fn retag_asset(uasset: &str, sfx_tag: i32, tgt_tag: i32, alias: Option<i32>, voice: Option<i32>) -> Res<(Vec<u8>, usize, usize, Vec<String>, usize, usize)> {
    let (mut u, mut recs) = anim_records(uasset)?;
    let (parked, promoted, notes, by_voice) = retag_pass(&mut u, &mut recs, sfx_tag, tgt_tag, alias, voice);
    Ok((u, parked, promoted, notes, recs.iter().filter(|r| r.tag.is_none()).count(), by_voice))
}
/// the own retag first, then the other swaps' (`Args.also`): -> (new .uexp, parked, promoted, notes, unreadable, promoted by the voice, promoted for the other swaps)
fn retag_asset_also(uasset: &str, sfx_tag: i32, tgt_tag: i32, alias: Option<i32>, voice: Option<i32>, also: &[Also]) -> Res<(Vec<u8>, usize, usize, Vec<String>, usize, usize, usize)> {
    let (mut u, mut recs) = anim_records(uasset)?;
    let (parked, promoted, mut notes, by_voice) = retag_pass(&mut u, &mut recs, sfx_tag, tgt_tag, alias, voice); let mut other = 0;
    for x in also { let (_, p, n, _) = retag_pass(&mut u, &mut recs, x.sfx, x.tgt, x.alias, x.voice); other += p; notes.extend(n.into_iter().map(|m| format!("(other swap, skin {}) {m}", x.sfx))); }
    Ok((u, parked, promoted, notes, recs.iter().filter(|r| r.tag.is_none()).count(), by_voice, other))
}

/// write every default animation asset that holds skin-`sfx` sounds into the mod with the tags swapped -> number written
pub fn swap_animation_sounds(a: &Args, ch: &str, sfx: &str, used_tag: i32, log: Log) -> Res<usize> {
    let tag: i32 = sfx.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{sfx}'"))?;
    let (mut written, mut parked_t, mut prom_t, mut voice_t, mut other_t, mut only_other) = (0, 0, 0, 0, 0usize, 0usize); let mut byfolder: BTreeMap<String, usize> = BTreeMap::new(); let mut issues = vec![];
    let tgt = a.tgt(); let tgt_tag = if tgt == "001" { 1 } else { tgt.parse().map_err(|_| "ValueError".to_string())? }; let d = format!("{ch}001"); let voice = voice_tag(a, tag, used_tag, tgt_tag);
    if used_tag != tag { log(&format!("SFX skin {tag:03} keeps its sounds inside the animations under its other number {used_tag} - those are used")); }
    for f in find_sound_assets(&a.vanilla, ch) {
        if !Pkg::parse(Path::new(&f))?.names.iter().any(|n| n.starts_with("AN_Ak")) { continue; }
        let (data, pk, pr, notes, unres, bv, ot) = retag_asset_also(&f, tag, tgt_tag, if used_tag != tag { Some(used_tag) } else { None }, voice, &a.also)?;
        if unres > 0 {
            let ev: Vec<String> = Pkg::parse(Path::new(&f))?.names.iter().filter(|n| { let l = n.to_lowercase(); ["vo_", "sfx_", "play_", "stop_"].iter().any(|p| l.starts_with(p)) }).take(6).cloned().collect();
            issues.push(format!("{}: {unres} sound entries with an unreadable tag (no skin tag = they play for every skin){}", base(&f), if ev.is_empty() { String::new() } else { format!(" events: {}", ev.join(", ")) }));
        }
        for x in notes { issues.push(format!("{}: {x}", base(&f)[..base(&f).len() - 7].to_string())); }
        if pr == 0 && ot == 0 { continue; }
        if pr == 0 { only_other += 1; }
        other_t += ot;
        let norm = f.replace('\\', "/"); let i = norm.rfind(&format!("/{ch}/{d}/")).ok_or("ValueError: substring not found")?;
        let rel: Vec<&str> = norm[i + 1..].split('/').collect();
        let mut dest = Path::new(&a.out).join("Marvel").join("Content").join("Marvel").join("Characters"); for x in &rel { dest = dest.join(x); }
        mkdirs(dest.parent().unwrap())?; cp(Path::new(&f), &dest)?; wr(&with_ext(&dest.to_string_lossy(), ".uexp"), &data)?;
        written += 1; parked_t += pk; prom_t += pr; voice_t += bv;
        let key = { let m = rel[2..rel.len() - 1].join("/"); if m.is_empty() { "(top)".to_string() } else { m } }; *byfolder.entry(key).or_insert(0) += 1;
    }
    log(&format!("SFX animations: {written} file(s) changed {}", pyrepr(&byfolder)));
    log(&format!("SFX {} sound entries parked: {parked_t} | skin {sfx} entries made {}'s: {prom_t}", if tgt == "001" { "default".to_string() } else { format!("skin {tgt}") }, if tgt == "001" { "the default".to_string() } else { format!("skin {tgt}") }));
    if !a.also.is_empty() { log(&format!("SFX also keeping the sounds of your other swap(s) of this hero: {} - {other_t} sound entr{} of theirs are in these files ({only_other} file(s) written only for them)", a.also.iter().map(|x| format!("{} <- skin {}", if x.tgt == 1 { "default".to_string() } else { format!("skin {}", x.tgt) }, x.sfx)).collect::<Vec<_>>().join(", "), if other_t == 1 { "y" } else { "ies" })); }
    if let Some(v) = voice.filter(|_| voice_t > 0) { log(&format!("SFX breathing: skin {sfx} has none of its own - {voice_t} breathing entr{} of skin {v} (the voice it speaks with) {} used", if voice_t == 1 { "y" } else { "ies" }, if voice_t == 1 { "is" } else { "are" })); }
    for x in issues.iter().take(10) { log(&format!("     note: {x}")); }
    Ok(written)
}

/// ({tag: sound entries} over the readable tags, entries without a readable tag, files that hold sounds)
fn tag_counts(files: &[String]) -> (BTreeMap<i32, usize>, usize, usize) {
    let (mut tags, mut unres, mut held) = (BTreeMap::new(), 0, 0);
    for f in files {
        let run = || -> Res<Vec<AnimRec>> { if !Pkg::parse(Path::new(f))?.names.iter().any(|n| n.starts_with("AN_Ak")) { return Ok(vec![]); } Ok(anim_records(f)?.1) };
        let Ok(recs) = run() else { continue };
        if !Pkg::parse(Path::new(f)).map_or(false, |h| h.names.iter().any(|n| n.starts_with("AN_Ak"))) { continue; }
        held += 1;
        for r in recs { match r.tag { None => unres += 1, Some(t) => *tags.entry(t).or_insert(0) += 1 } }
    }
    (tags, unres, held)
}
fn pyrepr_tags(t: &BTreeMap<i32, usize>) -> String { format!("{{{}}}", t.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(", ")) }

/// what the log needs to show where a hero's breathing comes from: per skin folder, the sound events with 'breath' in their name that its animation assets refer to
fn breath_report(vanilla: &str, ch: &str, folders: &[String], log: Log) {
    for f3 in folders {
        let mut hits: Vec<String> = vec![];
        for f in find_skin_sound_assets(vanilla, ch, f3) {
            let Ok(h) = Pkg::parse(Path::new(&f)) else { continue };
            let mut nm: Vec<&String> = h.names.iter().filter(|n| n.to_lowercase().contains("breath") && !n.starts_with('/') && !n.starts_with("AN_")).collect(); nm.sort();
            if !nm.is_empty() { hits.push(format!("{}: {}", &base(&f)[..base(&f).len() - 7], nm.iter().take(4).map(|x| x.as_str()).collect::<Vec<_>>().join(", "))); }
        }
        if !hits.is_empty() { log(&format!("SFX breath events in the animations of skin {ch}{f3}: {}{}", hits.iter().take(6).cloned().collect::<Vec<_>>().join("; "), if hits.len() > 6 { format!("; +{} more file(s)", hits.len() - 6) } else { String::new() })); }
    }
}

/// The skin whose sounds are used can have animations of its own (Lady Loki's costume, 1016502: her melee, walk... - the animation data files of the swap make the default play them). Their sound notifies
/// carry skin tags just like the default's: the default's own (male) ones are tagged 1, the costume's 5xx / 00x. So they get the same treatment as the default's animations: tag 1 parked, the costume's made 1.
/// Written under the costume's own folder. `used_tag` = what anim_tag found for the skin. -> number of files written
pub fn swap_costume_sounds(a: &Args, ch: &str, sfx: &str, used_tag: i32, log: Log) -> Res<usize> {
    let tag: i32 = sfx.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{sfx}'"))?;
    let tgt = a.tgt(); let tgt_tag = if tgt == "001" { 1 } else { tgt.parse().map_err(|_| "ValueError".to_string())? };
    let folders = sound_folders(a, tag, used_tag, tgt_tag); let voice = voice_tag(a, tag, used_tag, tgt_tag);
    { let mut bf: Vec<String> = vec!["001".to_string()]; for x in &folders { if !bf.contains(x) { bf.push(x.clone()); } } breath_report(&a.vanilla, ch, &bf, log); }
    let mut written = 0;
    for f3 in folders {
        if f3 == tgt { continue; }
        let files = find_skin_sound_assets(&a.vanilla, ch, &f3); if files.is_empty() { continue; }
        let (tags, unres, held) = tag_counts(&files); if held == 0 { continue; }
        log(&format!("SFX skin {ch}{f3} has animations of its own: {held} file(s) with sounds, entries by tag {}{}", pyrepr_tags(&tags), if unres > 0 { format!(", {unres} without a readable tag") } else { String::new() }));
        let (mut n, mut parked_t, mut prom_t) = (0, 0, 0); let mut byfolder: BTreeMap<String, usize> = BTreeMap::new(); let mut issues = vec![];
        for f in &files {
            if !Pkg::parse(Path::new(f))?.names.iter().any(|n| n.starts_with("AN_Ak")) { continue; }
            let (data, pk, pr, notes, _, _) = retag_asset(f, tag, tgt_tag, if used_tag != tag { Some(used_tag) } else { None }, voice)?;
            for x in notes { issues.push(format!("{}: {x}", &base(f)[..base(f).len() - 7])); }
            if pr == 0 { continue; }
            let norm = f.replace('\\', "/"); let i = norm.rfind(&format!("/{ch}/{ch}{f3}/")).ok_or("ValueError: substring not found")?;
            let rel: Vec<&str> = norm[i + 1..].split('/').collect();
            let mut dest = Path::new(&a.out).join("Marvel").join("Content").join("Marvel").join("Characters"); for x in &rel { dest = dest.join(x); }
            mkdirs(dest.parent().unwrap())?; cp(Path::new(f), &dest)?; wr(&with_ext(&dest.to_string_lossy(), ".uexp"), &data)?;
            n += 1; parked_t += pk; prom_t += pr;
            let key = { let m = rel[2..rel.len() - 1].join("/"); if m.is_empty() { "(top)".to_string() } else { m } }; *byfolder.entry(key).or_insert(0) += 1;
        }
        log(&format!("SFX skin {ch}{f3} animations: {n} file(s) changed {} | entries parked: {parked_t}, made {}: {prom_t}", pyrepr(&byfolder), if tgt == "001" { "the default's".to_string() } else { format!("skin {tgt}'s") }));
        for x in issues.iter().take(10) { log(&format!("     note: {x}")); }
        written += n;
    }
    Ok(written)
}

/// the voice number of a breath event name: "vo_10161_breath_v_play" of hero 1016 -> '1' (0 = the default skin's own voice); None for any other name
fn breath_digit(n: &str, ch: &str) -> Option<char> {
    if n.starts_with('/') { return None; }
    "0123456789".chars().find(|d| n.contains(&format!("vo_{ch}{d}_breath")))
}

/// The breathing of a hero's melee / jump / landing is an AN_AkEventBreath that names its sound event directly (vo_<hero>0_breath_v_play = the default's voice; a second voice, e.g. Lady Loki's, is vo_<hero>1_...).
/// The skin tags only choose between notifies; a notify that names the default's event and has no second one next to it stays the default's voice, whoever speaks. So in the animations the swapped default plays
/// (its own and the costume's) the default's breath event names become the chosen skin's - only where that name is really used by this hero's files. -> number of files written
pub fn swap_breath(a: &Args, ch: &str, sfx: &str, used_tag: i32, log: Log) -> Res<usize> {
    let tgt = a.tgt(); if tgt != "001" { return Ok(0); }
    let tag: i32 = sfx.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{sfx}'"))?;
    let mut folders: Vec<String> = vec!["001".to_string()]; for x in sound_folders(a, tag, used_tag, 1) { if !folders.contains(&x) { folders.push(x); } }
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new(); let mut names_of: HashMap<String, Vec<String>> = HashMap::new(); let mut digits: BTreeMap<String, BTreeSet<char>> = BTreeMap::new(); let mut known: BTreeSet<String> = BTreeSet::new();
    for f3 in &folders {
        let list = find_skin_sound_assets(&a.vanilla, ch, f3);
        for f in &list {
            let Ok(h) = Pkg::parse(Path::new(f)) else { continue };
            for n in &h.names { if let Some(d) = breath_digit(n, ch) { digits.entry(f3.clone()).or_default().insert(d); } known.insert(n.clone()); }
            names_of.insert(f.clone(), h.names.clone());
        }
        files.insert(f3.clone(), list);
    }
    if !digits.values().any(|v| v.contains(&'0')) { return Ok(0); }
    let own: BTreeSet<char> = folders[1..].iter().flat_map(|f3| digits.get(f3).cloned().unwrap_or_default()).filter(|d| *d != '0').collect();
    let dflt: BTreeSet<char> = digits.get("001").cloned().unwrap_or_default().into_iter().filter(|d| *d != '0').collect(); let mut fd: Option<char> = None;
    if own.len() > 1 { log(&format!("SFX breath: the animations of skin {sfx} use several voices ({}) - not changed", own.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "))); return Ok(0); }
    if own.len() == 1 { fd = own.iter().next().copied(); }
    else if dflt.len() == 1 {
        for f in &files["001"] {                                                     // the default's animations hold breath notifies of the chosen skin itself: it has a voice of its own
            let Some(ns) = names_of.get(f) else { continue };
            if !ns.iter().any(|n| n.starts_with("AN_AkEventBreath")) { continue; }
            if anim_records(f)?.1.iter().any(|r| r.cls.starts_with("AN_AkEventBreath") && (r.tag == Some(tag) || r.tag == Some(used_tag))) { fd = dflt.iter().next().copied(); break; }
        }
    }
    let Some(fd) = fd else { return Ok(0) };
    let old_tok = format!("vo_{ch}0_breath"); let new_tok = format!("vo_{ch}{fd}_breath");
    let (mut written, mut byfolder, mut issues) = (0usize, BTreeMap::<String, usize>::new(), Vec::<String>::new());
    for f3 in &folders {
        for f in &files[f3] {
            let Some(ns) = names_of.get(f) else { continue };
            if !ns.iter().any(|n| n.contains(&old_tok)) || !ns.iter().any(|n| n.starts_with("AN_AkEventBreath")) { continue; }
            let b = &base(f)[..base(f).len() - 7]; let norm = f.replace('\\', "/"); let i = norm.rfind(&format!("/{ch}/{ch}{f3}/")).ok_or("ValueError: substring not found")?;
            let rel: Vec<&str> = norm[i + 1..].split('/').collect();
            let mut dest = Path::new(&a.out).join("Marvel").join("Content").join("Marvel").join("Characters"); for x in &rel { dest = dest.join(x); }
            if dest.exists() { continue; }                                              // the sound swap wrote this one already (its second voice is promoted)
            let others: BTreeSet<i32> = anim_records(f)?.1.iter().filter_map(|r| r.tag).filter(|t| ![1, 999, 500].contains(t)).collect();
            if !others.is_empty() { issues.push(format!("{b}: also holds sounds of skin(s) {} - left unchanged", others.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "))); continue; }
            let want: HashMap<String, String> = ns.iter().filter(|n| n.contains(&old_tok)).map(|n| (n.clone(), n.replace(&old_tok, &new_tok))).collect();
            if let Some(m) = ns.iter().filter(|n| n.contains(&old_tok)).map(|n| n.replace(&old_tok, &new_tok)).find(|v| !known.contains(v)) { issues.push(format!("{b}: {m} is not used by any of the hero's animation files - left unchanged")); continue; }
            let fnc = |n: &str| -> String { want.get(n).cloned().unwrap_or_else(|| n.to_string()) };
            let Some(data) = rewrite_asset(f, &fnc, None, &mut *log)? else { continue };
            mkdirs(dest.parent().unwrap())?; wr(&dest, &data)?; cp(&with_ext(f, ".uexp"), &with_ext(&dest.to_string_lossy(), ".uexp"))?;
            written += 1; let key = { let m = rel[1..rel.len() - 1].join("/"); if m.is_empty() { "(top)".to_string() } else { m } }; *byfolder.entry(key).or_insert(0) += 1;
        }
    }
    log(&format!("SFX breath: the default's breath events (vo_{ch}0_...) are now the voice of skin {sfx} (vo_{ch}{fd}_...) in {written} animation file(s) {}", pyrepr(&byfolder)));
    for x in issues.iter().take(10) { log(&format!("     note: {x}")); }
    Ok(written)
}

/// write <char>001_GAS_SoundTable = the vanilla default table with its primary-fire team-up rows re-pointed to skin `sfx`'s events
pub fn swap_gas_table(eng: &mut Engine, a: &Args, ch: &str, sfx: &str, log: Log) -> Res<bool> {
    let info = eng.gas_info(&a.vanilla, ch); let Some(sk) = info.skins.get(sfx) else { return Ok(false) };
    let tgt = a.tgt(); if tgt == sfx { return Ok(false); }
    let d = format!("{ch}{tgt}"); let need = gas_rows_of(ch).ok_or("KeyError")?;
    let basep = if tgt == "001" { info.default.clone().unwrap_or(sk.path.clone()) } else if let Some(t) = info.skins.get(tgt) { t.path.clone() } else {
        log(&format!("SFX teamup primary fire: skin {tgt} has no GAS_SoundTable of its own - not swapped")); return Ok(false); };
    let brows = gas_rows(&basep)?; let mut ren: Vec<(String, String)> = vec![];
    for r in need {
        let (old, oldpk) = row_of(&brows, r).ok_or_else(|| format!("KeyError: '{r}'"))?.clone(); let (new, newpk) = row_of(&sk.rows, r).ok_or_else(|| format!("KeyError: '{r}'"))?.clone();
        if brows.iter().any(|(rr, v)| !need.contains(&rr.as_str()) && v.0 == old) { return Err(format!("ValueError: event {old} is also used by another row - refusing to rename it")); }
        if old != new { ren.push((old, new)); ren.push((oldpk, newpk)); }
    }
    let re = Regex::new(&format!(r"(?<![0-9]){ch}\d{{3}}(?=_GAS_SoundTable$)"));
    let f = |n: &str| -> String { if let Some(x) = ren.iter().rev().find(|x| x.0 == n) { return x.1.clone(); } if n.ends_with("_GAS_SoundTable") { return re.sub(n, |_| d.clone()); } n.to_string() };
    let data = match rewrite_asset(&basep, &f, None, log)? { Some(x) => x, None => rd(Path::new(&basep))? };
    let mut dir = PathBuf::from(&a.out); for x in crate::swap::GAS_ROOT_PARTS { dir = dir.join(x); } dir = dir.join(ch).join(format!("{ch}001")); mkdirs(&dir)?;
    let dest = dir.join(format!("{d}_GAS_SoundTable.uasset")); wr(&dest, &data)?; cp(&with_ext(&basep, ".uexp"), &with_ext(&dest.to_string_lossy(), ".uexp"))?;
    let got = gas_rows(&dest.to_string_lossy())?;
    for (r, v) in &brows { let want = if need.contains(&r.as_str()) { row_of(&sk.rows, r).unwrap().0.clone() } else { v.0.clone() };
        let have = row_of(&got, r); if have.map(|x| x.0.clone()).unwrap_or_default() != want { return Err(format!("RuntimeError: GAS table check failed for row {r}: {:?} instead of {want}", have)); } }
    log(&format!("SFX teamup primary fire: {d}_GAS_SoundTable rows {} now play skin {sfx}'s events", need.join(" / ")));
    for r in need { log(&format!("     {r} -> {}", row_of(&got, r).unwrap().0)); }
    if tgt == "001" && info.default.is_none() { log(&format!("     note: no {ch}001_GAS_SoundTable in your folder - built from skin {sfx}'s own table (the other rows are identical in the vanilla files checked). Extract the vanilla default table for an exact copy.")); }
    Ok(true)
}
pub const GAS_ROOT_PARTS: [&str; 6] = ["Marvel", "Plugins", "MarvelGAS", "Content", "Marvel", "Characters"];

fn first_uniq(v: &[&str]) -> Vec<String> { let mut o: Vec<String> = vec![]; for x in v { if !o.iter().any(|y| y == x) { o.push(x.to_string()); } } o }
fn lc_in(s: &str, l: &[&str]) -> bool { l.contains(&s.to_lowercase().as_str()) }

/// from-scratch build. a.target = the skin that gets replaced ('001' = the default skin). Returns the result of the final check.
pub fn scratch_build(eng: &mut Engine, a: &Args, log: Log) -> Res<bool> {
    let tgt = a.tgt().to_string(); let is_default = tgt == "001"; let follow = is_default && a.follow;
    let ch = a.ch.as_str(); let d = format!("{ch}{tgt}"); let s_id = format!("{ch}{}", a.new_skin);
    if a.new_skin == tgt { return Err(format!("the new skin and the skin to replace are the same ({tgt})")); }
    let (bps, tabs) = scan_vanilla(&a.vanilla);
    let skins: Vec<String> = bps.keys().filter(|k| k.0 == ch).map(|k| k.1.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    log(&format!("hero {ch}: skins with Blueprints found: {}", if skins.is_empty() { "none".to_string() } else { skins.join(", ") }));
    let key = |s: &str, k: &str| (ch.to_string(), s.to_string(), k.to_string());
    for k in KINDS { for need in first_uniq(&if is_default { vec!["001", a.new_skin.as_str()] } else { vec![tgt.as_str(), a.new_skin.as_str()] }) {
        if !bps.contains_key(&key(&need, k)) { return Err(format!("missing vanilla {ch}{need}_{k}BP (.uasset + .uexp) for skin {need}")); } } }
    if let Some(sk) = &a.sfx_skin { if !a.no_sfx && !lc_in(sk, &["default", "d", "001"]) {
        let have = eng.sound_skins(&a.vanilla, ch, &tabs.keys().filter(|t| t.0 == ch).map(|t| t.1.clone()).collect::<Vec<_>>());
        if !have.contains(sk) { return Err(format!("skin {sk} has no sounds in your extraction. Skins whose sounds can be used for hero {ch}: {}", if have.is_empty() { "none".to_string() } else { have.join(", ") })); } } }
    let dflt = Regex::new(&format!(r"^/Game/Marvel/Characters/{ch}/{d}/(?:[^/]+/)*{d}_{}$", bp_stem_re()));
    let to_bq = |n: &str| -> String { if is_default && dflt.match_(n).is_some() { to_bq_name(n) } else { n.to_string() } };
    let lg = log;
    if is_default {
        for k in bps.keys().filter(|x| x.0 == ch && x.1 == "001").map(|x| x.2.clone()).collect::<Vec<_>>() {
            let src = &bps[&key("001", &k)];
            let Some(bq) = rewrite_asset(src, &to_bq, None, lg)? else { lg(&format!("BQ  {}: does not name the default - no copy needed", stem_of(src))); continue };
            write(&a.out, ch, &d, &format!("{d}_{}", to_bq_name(&stem_of(src))), &bq, src, &sub_of(src))?;
        }
        lg("BQ  copies of the original default Child/Show/Like");
        let mut n_rep = 0;
        if follow { lg("BP  other skins are not re-pointed: they inherit the swapped default and take its look"); }
        for ((c, skin, _k), src) in &bps {
            if c != ch || skin == "001" || follow { continue; }
            let Some(out) = rewrite_asset(src, &to_bq, None, lg)? else { lg(&format!("     skin {skin} {_k}BP does not reference the default - not needed")); continue };
            write(&a.out, ch, &format!("{ch}{skin}"), &format!("{ch}{skin}_{}", stem_of(src)), &out, src, &sub_of(src))?; n_rep += 1;
        }
        if !follow { lg(&format!("BP  re-pointed {n_rep} Blueprint files of {} other skins", skins.iter().filter(|s| *s != "001").count())); }
    } else { lg(&format!("BP  replacing skin {tgt} in place - the default and every other skin stay untouched")); }
    let parts: BTreeSet<String> = a.replace.split(',').map(|p| p.trim().to_lowercase()).filter(|p| p != "none" && !p.is_empty()).collect();
    let is_kind = |k: &str| KINDS.contains(&k);
    let extras: Vec<String> = bps.keys().filter(|x| x.0 == ch && x.1 == tgt && !is_kind(&x.2) && bps.contains_key(&key(&a.new_skin, &x.2))).map(|x| x.2.clone()).collect();
    let lost: Vec<String> = bps.keys().filter(|x| x.0 == ch && x.1 == tgt && !is_kind(&x.2) && !bps.contains_key(&key(&a.new_skin, &x.2))).map(|x| x.2.clone()).collect();
    let keep_parented = |k: &str, lg: Log| -> Res<()> {
        let src = &bps[&key(&tgt, k)]; let own_pkg = format!("/Game/Marvel/Characters/{ch}/{d}/{}{d}_{}", sub_of(src), stem_of(src));
        let f = |n: &str| -> String { if n == own_pkg { n.to_string() } else { to_bq(n) } };
        if let Some(out) = rewrite_asset(src, &f, None, lg)? { write(&a.out, ch, &d, &format!("{d}_{}", stem_of(src)), &out, src, &sub_of(src))?; lg(&format!("BP  {}: kept, now inheriting the original default", stem_of(src))); }
        Ok(())
    };
    if !lost.is_empty() && is_default {
        for k in &lost { keep_parented(k, lg)?; }
        lg(&format!("BP  note: skin {} has no {} of its own - the default's copy stays as in the game (re-pointed to the original default)", a.new_skin, lost.join(", ")));
    } else if !lost.is_empty() { lg(&format!("BP  note: skin {} has no {} of its own, so that part stays as it is in the game", a.new_skin, lost.join(", "))); }
    let all_kinds: Vec<String> = KINDS.iter().map(|k| k.to_string()).chain(extras.iter().cloned()).collect();
    let part_of = |k: &str| k.split('_').next().unwrap().to_lowercase();
    let mut ren_pkg: HashMap<String, String> = HashMap::new(); let mut ren_cls: Vec<(Regex, String)> = vec![];
    for k in &all_kinds {
        if !parts.contains(&part_of(k)) { continue; }
        let s_src = &bps[&key(&a.new_skin, k)]; let (s_d, s_n) = (stem_of(&bps[&key(&tgt, k)]), stem_of(s_src));
        if s_d.chars().count() != s_n.chars().count() { continue; }
        ren_pkg.insert(format!("/Game/Marvel/Characters/{ch}/{s_id}/{}{s_id}_{s_n}", sub_of(s_src)), format!("/Game/Marvel/Characters/{ch}/{d}/{}{d}_{s_d}", sub_of(&bps[&key(&tgt, k)])));
        ren_cls.push((Regex::new(&format!(r"^(Default__)?{s_id}_{}_C$", rx::escape(&s_n))), format!("{d}_{s_d}_C")));
    }
    let mut parents: Vec<(String, String)> = vec![];                      // build log only: the skins the new skin's Blueprints derive from (004 -> 002), each with the skin it derives from
    if is_default {
        let mut c_ = a.new_skin.clone();
        while parents.len() < 4 {
            let p_ = crate::tables::skin_parent(&a.vanilla, ch, &c_)?;
            if p_.is_empty() || p_ == tgt || p_ == a.new_skin || parents.iter().any(|x| x.1 == p_) { break; }
            parents.push((c_.clone(), p_.clone())); c_ = p_;
        }
    }
    for k in &all_kinds {
        if !parts.contains(&part_of(k)) { lg(&format!("BP  {k}: default left unchanged (--replace)")); continue; }
        let src = &bps[&key(&a.new_skin, k)]; let (sd, sn) = (stem_of(&bps[&key(&tgt, k)]), stem_of(src));
        if sd.chars().count() != sn.chars().count() {
            if is_kind(k) { return Err(format!("the default skin's {k} Blueprint is named {d}_{sd} but skin {}'s is {s_id}_{sn} - names of different length cannot be swapped yet", a.new_skin)); }
            lg(&format!("BP  {k}: names differ in length ({sd} / {sn}) - left unchanged"));
            if is_default { keep_parented(k, lg)?; }
            continue;
        }
        let dsub = sub_of(&bps[&key(&tgt, k)]);
        let f = |n: &str| -> String {
            let n = to_bq(n); if let Some(x) = ren_pkg.get(&n) { return x.clone(); }
            for (rx_, nn) in &ren_cls { if let Some(m) = rx_.match_(&n) { return format!("{}{}", m.group(1).unwrap_or_default(), nn); } }
            n
        };
        let Some(nbp) = rewrite_asset(src, &f, Some(&f), lg)? else { lg(&format!("BP  {sd}: skin {}'s Blueprint has nothing to rename ({}) - default left unchanged", a.new_skin, src.replace('\\', "/").rsplit("/Characters/").next().unwrap())); continue };
        write(&a.out, ch, &d, &format!("{d}_{sd}"), &nbp, src, &dsub)?;
        lg(&if is_default { format!("BP  {sd} <- vanilla skin {}", a.new_skin) } else { format!("BP  {d}_{sd} <- vanilla skin {}", a.new_skin) });
        if is_default {
            lg(&format!("ANIM {sd} of skin {} refers to: {}", a.new_skin, anim_refs(src)?));
            let mut chain: Vec<(Option<String>, String)> = parents.iter().map(|(c, p)| (Some(c.clone()), p.clone())).collect(); chain.push((None, tgt.clone()));
            for (c_, p_) in chain {                                           // the Blueprints it derives from may name the animation assets instead (the last one is the original default)
                if let Some(bp) = bps.get(&key(&p_, k)) { lg(&format!("ANIM {} of skin {p_} ({}) refers to: {}", stem_of(bp), match &c_ { None => "the original default".to_string(), Some(c) => format!("parent of skin {c}") }, anim_refs(bp)?)); }
            }
        }
    }
    let sfx = a.sfx_skin.clone().unwrap_or(a.new_skin.clone());
    if a.no_sfx || lc_in(&sfx, &["default", "d", "001"]) || sfx == tgt {
        lg(&if is_default { "SFX kept: the default skin keeps its own sounds".to_string() } else { format!("SFX kept: skin {tgt} keeps its own sounds") });
    } else {
        let mut did = false;
        if !is_default && !tabs.contains_key(&(ch.to_string(), tgt.clone())) { lg(&format!("     note: skin {tgt} has no SoundTable of its own in the game, so the one written for it is probably never used - its sounds come from the default skin (sound table / animation sounds it inherits). Only replacing the DEFAULT skin changes those.")); }
        if let Some(src) = tabs.get(&(ch.to_string(), sfx.clone())) {
            let x = format!("{ch}{sfx}"); let pk = format!("/Game/Marvel/Characters/{ch}/{x}/{x}_SoundTable");
            let f = |n: &str| -> String { if n == pk { format!("/Game/Marvel/Characters/{ch}/{d}/{d}_SoundTable") } else if n == format!("{x}_SoundTable") { format!("{d}_SoundTable") } else { n.to_string() } };
            match rewrite_asset(src, &f, None, lg)? {
                None => lg(&format!("SFX skin {sfx} SoundTable ({}) holds no name to rename - it could not be written as the default's SoundTable", base(src))),
                Some(st) => { write(&a.out, ch, &d, &format!("{d}_SoundTable"), &st, src, "")?;
                    lg(&if is_default { format!("SFX default SoundTable <- skin {sfx} SoundTable (its sound events become the default skin's)") } else { format!("SFX skin {tgt} SoundTable <- skin {sfx} SoundTable (its sound events become skin {tgt}'s)") }); did = true; }
            }
        }
        let t: i32 = sfx.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{sfx}'"))?;
        if let Some(u) = anim_tag(&eng.sound_info(&a.vanilla, ch), t) { swap_animation_sounds(a, ch, &sfx, u, lg)?; swap_costume_sounds(a, ch, &sfx, u, lg)?; swap_breath(a, ch, &sfx, u, lg)?; did = true; }
        if gas_rows_of(ch).is_some() && swap_gas_table(eng, a, ch, &sfx, lg)? { did = true; }
        if !did {
            let have = eng.sound_skins(&a.vanilla, ch, &tabs.keys().filter(|t| t.0 == ch).map(|t| t.1.clone()).collect::<Vec<_>>());
            if a.sfx_skin.is_some() { return Err(format!("skin {sfx} has no sounds in your extraction. Skins whose sounds can be used for hero {ch}: {}", if have.is_empty() { "none".to_string() } else { have.join(", ") })); }
            lg(&format!("SFX skin {} has no sounds of its own (no SoundTable, no tagged animation sounds), so the {} keeps its sounds; nothing to swap", a.new_skin, if is_default { "default skin".to_string() } else { format!("skin {tgt}") }));
            if eng.sound_info(&a.vanilla, ch).assets == 0 { lg(&format!("     note: your folder has no {ch}001/Animations or {ch}001/Weapons files - extract them to be able to swap sounds that live in animations")); }
        }
    }
    if let Some(ids) = a.ids.as_deref().filter(|s| !s.is_empty()) {
        let miss: Vec<String> = read_ids(ids, ch)?.into_iter().filter(|s| !KINDS.iter().all(|k| bps.contains_key(&key(&s[4..], k)))).collect();
        if !miss.is_empty() { lg(&format!("!!  skins listed for this hero that have no/partial Blueprints in your extraction: {}\n    Extract <skin>_ChildBP/_ShowBP/_LikeBP for them too, otherwise those skins will inherit the swapped default.", miss.join(", "))); }
        else { lg("OK  every listed skin has its Blueprints in the extraction"); }
    }
    check_output(&a.out, ch, lg, &tgt)
}
/// GUI-friendly wrapper: (ok, error message or '')
pub fn run_scratch(eng: &mut Engine, a: &Args, log: Log) -> (bool, String) { match scratch_build(eng, a, log) { Ok(b) => (b, String::new()), Err(e) => (false, e) } }

// ---------------------------------------------------------------- consistency check of a built mod
struct Ck { h: Pkg, ex: Vec<Export>, im: Vec<Import> }
pub fn check_output(root: &str, ch: &str, log: Log, tgt: &str) -> Res<bool> {
    let mut files: Vec<(String, Ck)> = vec![]; let mut idx: HashMap<String, usize> = HashMap::new();
    for p in files_where(Path::new(root), &|f| f.ends_with(".uasset")) {
        let h = Pkg::parse(&p)?; let (ex, im) = (h.exports()?, h.imports()?); let k = h.pkgname.clone();
        match idx.get(&k) { Some(&i) => files[i].1 = Ck { h, ex, im }, None => { idx.insert(k.clone(), files.len()); files.push((k, Ck { h, ex, im })); } }
    }
    let mut bad: Vec<String> = vec![];
    for (pkg, _) in &files { if !(pkg.starts_with("/Game/") || pkg.starts_with("/MarvelGAS/")) || !pkg.ends_with(&base(pkg)) { bad.push(format!("odd package name {pkg}")); } }
    let mut paths: HashMap<&str, BTreeSet<String>> = HashMap::new();
    for (pkg, c) in &files {
        let mut s = BTreeSet::new();
        for e in &c.ex { let mut p = vec![c.h.nm(e.name)?]; let mut o = e.outer; let mut guard = 0;
            while o > 0 && guard < 10000 { let x = c.ex.get(o as usize - 1).ok_or("export index out of range")?; p.push(c.h.nm(x.name)?); o = x.outer; guard += 1; }
            p.reverse(); s.insert(p.join("/")); }
        paths.insert(pkg, s);
    }
    let (mut checked, mut hashed) = (0, 0);
    for (pkg, c) in &files {
        for imp_ in &c.im {
            if imp_.outer == 0 { continue; }
            let mut chain = vec![c.h.nm(imp_.on)?]; let mut o = imp_;
            while o.outer < 0 { o = imp(&c.im, o.outer)?; chain.push(c.h.nm(o.on)?); }
            let last = chain.last().unwrap().clone();
            if idx.contains_key(&last) {
                if chain[0].starts_with("__zenrawexporthash") { hashed += 1; continue; }
                checked += 1;
                let mut head: Vec<String> = chain[..chain.len() - 1].to_vec(); head.reverse();
                if !paths[last.as_str()].contains(&head.join("/")) { bad.push(format!("{} -> {} : {}", pkg.rsplit('/').next().unwrap(), last.rsplit('/').next().unwrap(), chain[0])); }
            }
        }
    }
    let d = format!("/Game/Marvel/Characters/{ch}/{ch}{tgt}/{ch}{tgt}_");
    let need_re = Regex::new(&format!(r"/{ch}\d{{3}}_(?:\d{{5}}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$"));
    let mut need: BTreeSet<String> = BTreeSet::new();
    for (_, c) in &files { for i in &c.im { if i.outer == 0 { let n = c.h.nm(i.on)?; if need_re.search(&n).is_some() { need.insert(n); } } } }
    let def_prefix = format!("/Game/Marvel/Characters/{ch}/{ch}001/");
    let mut miss: Vec<String> = if tgt == "001" { need.iter().filter(|p| !idx.contains_key(*p) && p.starts_with(&def_prefix)).map(|p| p.rsplit('/').next().unwrap().to_string()).collect() } else { vec![] }; miss.sort();
    let parent = |pkg: &str| -> Res<Option<(String, String)>> {
        let c = &files[idx[pkg]].1;
        for e in &c.ex { let n = c.h.nm(e.name)?;
            if n.ends_with("_C") && !n.starts_with("Default__") && e.sup < 0 { let mut o = imp(&c.im, e.sup)?; let sup = c.h.nm(o.on)?; while o.outer < 0 { o = imp(&c.im, o.outer)?; } return Ok(Some((c.h.nm(o.on)?, sup))); } }
        Ok(None)
    };
    let dre = Regex::new(&format!(r"^{}(?:\d{{5}}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?$", rx::escape(&d)));
    let mut dpk: Vec<&String> = files.iter().map(|f| &f.0).filter(|p| dre.match_(p).is_some()).collect(); dpk.sort();
    for k in KINDS { if !dpk.iter().any(|p| p[d.len()..].starts_with(k)) { log(&format!("chain {:<5} default {k} Blueprint not in the mod (vanilla file is used)", k)); } }
    for pk in &dpk {
        let k = &pk[d.len()..]; let mut chain: Vec<String> = vec![]; let mut cur: Option<String> = Some((*pk).clone());
        while let Some(c) = &cur { if !idx.contains_key(c) || chain.contains(c) { break; } chain.push(c.clone()); cur = parent(c)?.map(|x| x.0); }
        let cyc = cur.as_ref().map_or(false, |c| chain.contains(c));
        log(&format!("chain {:<16} {}{}", k, chain.iter().map(|c| c.rsplit('/').next().unwrap()).collect::<Vec<_>>().join(" -> "), format!(" -> {}{}", cur.as_ref().map(|c| c.rsplit('/').next().unwrap().to_string()).unwrap_or("?".into()), if cyc { " !!CYCLE" } else { "" })));
        if cyc { bad.push(format!("cycle in {k}")); }
    }
    let stale_self = Regex::new(&format!(r"{ch}001_(?:\d{{5}}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$"));
    let stale_imp = Regex::new(&format!(r"^{}(Child|Show|Like)(BP|Actor_BP)(_[A-Z][a-z]+)?$", rx::escape(&d)));
    let mut stale: Vec<String> = vec![];
    if tgt == "001" { for (pkg, c) in &files { if stale_self.search(pkg).is_none() { let mut hit = false; for i in &c.im { if i.outer == 0 && stale_imp.match_(&c.h.nm(i.on)?).is_some() { hit = true; break; } } if hit { stale.push(pkg.rsplit('/').next().unwrap().to_string()); } } } }
    log(&format!("check: {} files, {checked} cross-references into the mod resolved{}{}", files.len(), if hashed > 0 { format!(" ({hashed} by raw export hash, checked by rivals-cli instead)") } else { String::new() }, if !bad.is_empty() { format!(", PROBLEMS: {}", bad.iter().take(5).cloned().collect::<Vec<_>>().join("; ")) } else { " - no problems".into() }));
    if !miss.is_empty() { log(&format!("!!  referenced but missing from the mod: {}", miss.join(", "))); bad.push("missing BQ".into()); }
    if !stale.is_empty() { log(&format!("!!  still point at the replaced default (they would inherit the swap): {}", stale.join(", "))); bad.push("stale".into()); }
    Ok(bad.is_empty())
}

/// one entry of a table edit: which hero, which skin goes where, and where its sounds / pictures come from
#[derive(Clone, Debug, Default)]
pub struct Record { pub ch: String, pub skin: String, pub target: String, pub sources: Option<Vec<String>>, pub voice: Option<String>, pub look: bool, pub look_state: bool, pub look_res: bool, pub look_files: bool, pub have: Option<Vec<String>> }

#[cfg(test)]
mod keep_both_tests {
    use super::*;
    /// a .uexp stand-in: one u16 tag per notify, `n` notifies of two classes (sounds: AN_AkEvent, breath: AN_AkEventBreath)
    fn file(tags: &[(&str, i32)]) -> (Vec<u8>, Vec<AnimRec>) {
        let mut u = vec![0u8; tags.len() * 2]; let mut recs = vec![];
        for (i, (c, t)) in tags.iter().enumerate() { put_u16(&mut u, i * 2, *t as u16); recs.push(AnimRec { cls: c.to_string(), tag: Some(*t), upos: Some(i * 2) }); }
        (u, recs)
    }
    fn tags_of(u: &[u8], n: usize) -> Vec<i32> { (0..n).map(|i| u16::from_le_bytes([u[i * 2], u[i * 2 + 1]]) as i32).collect() }

    #[test]
    fn two_swaps_of_one_hero_keep_both_skins_sounds_in_one_file() {
        // the default's own (1), the default swap's sound skin (304), skin 100's own (none), the skin-100 swap's sound skin (301)
        let (mut u, mut recs) = file(&[("AN_AkEvent", 1), ("AN_AkEvent", 304), ("AN_AkEvent", 301), ("AN_AkEvent", 301), ("AN_AkEvent", 1), ("AN_AkEvent", 304)]);
        let (p1, m1, _, _) = retag_pass(&mut u, &mut recs, 301, 100, None, None);       // this build: skin 100 <- 301
        assert_eq!((p1, m1), (0, 2));
        let (p2, m2, n, _) = retag_pass(&mut u, &mut recs, 304, 1, None, None);          // the other swap: default <- 304
        assert_eq!((p2, m2), (2, 2)); assert!(n.is_empty());
        assert_eq!(tags_of(&u, 6), vec![999, 1, 100, 100, 999, 1]);
        // the same result in the other order
        let (mut u2, mut recs2) = file(&[("AN_AkEvent", 1), ("AN_AkEvent", 304), ("AN_AkEvent", 301), ("AN_AkEvent", 301), ("AN_AkEvent", 1), ("AN_AkEvent", 304)]);
        retag_pass(&mut u2, &mut recs2, 304, 1, None, None); retag_pass(&mut u2, &mut recs2, 301, 100, None, None);
        assert_eq!(u, u2);
    }
    #[test]
    fn a_swap_alone_changes_only_its_own_skin() {
        let (mut u, mut recs) = file(&[("AN_AkEvent", 1), ("AN_AkEvent", 304), ("AN_AkEvent", 301)]);
        retag_pass(&mut u, &mut recs, 301, 100, None, None);
        assert_eq!(tags_of(&u, 3), vec![1, 304, 100]);       // the default keeps its own (1) and 304's stays where it was: that is what the other swap's mod changes
    }
    #[test]
    fn the_other_swaps_passes_come_after_the_own_one_and_can_find_nothing() {
        let (mut u, mut recs) = file(&[("AN_AkEvent", 1), ("AN_AkEvent", 301)]);
        retag_pass(&mut u, &mut recs, 301, 1, None, None);                                  // own: default <- 301
        let (p, m, _, _) = retag_pass(&mut u, &mut recs, 301, 100, None, None);             // the other swap uses 301 too: its entries are already the default's
        assert_eq!((p, m), (0, 0)); assert_eq!(tags_of(&u, 2), vec![999, 1]);
    }
    #[test]
    fn the_other_swaps_are_those_whose_sounds_live_in_the_animations() {
        let mut info = SoundInfo::default(); info.tags.insert(304, 5); info.tags.insert(502, 3); info.tables.insert("002".to_string());
        let list = vec![("304".to_string(), "001".to_string(), String::new()), ("301".to_string(), "100".to_string(), String::new()), ("304".to_string(), "100".to_string(), "505".to_string()), ("002".to_string(), "001".to_string(), "".to_string())];
        let a = also_list(&info, "100", &list);                  // this build replaces skin 100: the swap of skin 100 itself is not kept, 301 has no animation sounds, 002 keeps its sounds under 502 (alias)
        assert_eq!(a, vec![Also { sfx: 304, tgt: 1, alias: None, voice: None }, Also { sfx: 2, tgt: 1, alias: Some(502), voice: None }]);
        let b = also_list(&info, "001", &list);
        assert_eq!(b.iter().map(|x| (x.sfx, x.tgt)).collect::<Vec<_>>(), vec![(304, 100)]); assert_eq!(b[0].voice, Some(505));
    }
}
