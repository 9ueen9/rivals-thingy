//! The game-table edits of Skin Swap (MVP scene, costume-page background, voice / physics, lobby portrait): port of the table builders of engine/mrswap.py.
//! A table is edited in its .uexp using the byte spans of the JSON dump rivals-cli writes next to it; nothing is guessed.
use crate::json::{self, V};
use crate::pkg::*;
use crate::rx::Regex;
use crate::swap::{Engine, Record};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

type Span = (i64, i64);
#[derive(Clone, Debug)]
struct F { value: V, span: Span }
impl F { fn vstr(&self, k: &str) -> Option<&str> { self.value.get(k).and_then(|x| x.str()) } }
type Fields = HashMap<String, F>;

fn span_of(f: &V) -> Option<Span> { let s = f.get("span")?; Some((s.at(0)?.int()?, s.at(1)?.int()?)) }
fn field_list(v: &V) -> Fields {
    let mut m = Fields::new();
    for x in v.get("fields").map(|f| f.arr()).unwrap_or(&[]) { if let (Some(n), Some(sp)) = (x.get("name").and_then(|n| n.str()), span_of(x)) { m.insert(n.to_string(), F { value: x.get("value").cloned().unwrap_or(V::Null), span: sp }); } }
    m
}
fn ex0(doc: &V) -> Res<&V> { doc.get("exports").and_then(|e| e.at(0)).ok_or_else(|| "KeyError: 'exports'".to_string()) }
fn rows_of(ex: &V) -> &[V] { ex.get("data_table").and_then(|d| d.get("rows")).map(|r| r.arr()).unwrap_or(&[]) }
fn tdir_find(dir: &str, name: &str) -> Option<String> { files_where(Path::new(dir), &|f| f == name).into_iter().next().map(|p| p.to_string_lossy().to_string()) }
fn fstr_val(u: &[u8], at: i64) -> Option<String> { if at < 0 { return None; } fstr_at(u, at as usize).ok().map(|x| x.0) }
fn slice(u: &[u8], a: i64, b: i64) -> Option<&[u8]> { if a < 0 || b < a { return None; } u.get(a as usize..b as usize) }
fn leaf_of(path: &str) -> String { path.rsplit('/').next().unwrap().split('.').next().unwrap().to_string() }

/// a table package read for editing: .uasset parsed, .uexp bytes, whether it still agrees with its JSON dump
struct Table { b: Vec<u8>, h: Pkg, u: Vec<u8>, ex: Vec<Export>, hdr: i64, bulk_pos: usize }
fn load_table(ua: &str) -> Res<Table> {
    let h = Pkg::parse(Path::new(ua))?; let u = rd(&with_ext(ua, ".uexp"))?; let ex = h.exports()?;
    Ok(Table { b: h.b.clone(), hdr: h.hdrsize as i64, bulk_pos: h.tail + 76, ex, u, h })
}
impl Table {
    fn matches(&self, ex0: &V, check_bulk: bool) -> bool {
        let n = self.u.len() as i64;
        self.ex.len() == 1 && Some(self.ex[0].off) == ex0.get("serial_offset").and_then(|v| v.int()) && Some(self.ex[0].size) == ex0.get("serial_size").and_then(|v| v.int()) && self.ex[0].size == n - 4
            && (!check_bulk || i64_at(&self.b, self.bulk_pos).map_or(false, |x| x == self.hdr + n - 4))
    }
    /// apply `edits` (start -> (end, new bytes)) from the end of the file backwards, fix the export size and the bulk-data offset, write both files
    fn save(&self, out: &str, rel: &str, edits: &BTreeMap<i64, (i64, Vec<u8>)>, rel_to_hdr: bool, always_fix: bool) -> Res<()> {
        let mut nu = self.u.clone();
        for (st, (en, new)) in edits.iter().rev() { let (s, e) = if rel_to_hdr { (st - self.hdr, en - self.hdr) } else { (*st, *en) }; if s < 0 || e < s || e as usize > nu.len() { return Err("slice out of range".into()); } nu.splice(s as usize..e as usize, new.iter().copied()); }
        let delta = nu.len() as i64 - self.u.len() as i64; let mut nb = self.b.clone();
        if delta != 0 || always_fix { put_i64(&mut nb, self.h.expoff + 28, self.ex[0].size + delta); put_i64(&mut nb, self.bulk_pos, self.hdr + nu.len() as i64 - 4); }
        let dp = Path::new(out).join(rel); mkdirs(dp.parent().unwrap())?;
        wr(&dp.with_file_name(format!("{}.uasset", dp.file_name().unwrap().to_string_lossy())), &nb)?; wr(&dp.with_file_name(format!("{}.uexp", dp.file_name().unwrap().to_string_lossy())), &nu)
    }
}

// ---------------------------------------------------------------- MVP table
struct Ent { rn: String, f: Fields, start: i64, end: i64 }
fn mvp_entries(doc: &V) -> Res<Vec<Ent>> {
    let mut out = vec![];
    for row in rows_of(ex0(doc)?) {
        for f in row.get("fields").map(|x| x.arr()).unwrap_or(&[]) {
            if f.get("name").and_then(|n| n.str()) == Some("SkinBindList") && f.get("value").and_then(|v| v.get("kind")).and_then(|k| k.str()) == Some("array") {
                let mut pos = span_of(f).ok_or("no span")?.0 + 4;
                for it in f.get("value").unwrap().get("items").map(|i| i.arr()).unwrap_or(&[]) {
                    let fl = field_list(it); let end = it.get("fields").and_then(|x| x.arr().last()).and_then(span_of).ok_or("IndexError: list index out of range")?.1;
                    out.push(Ent { rn: row.get("name").and_then(|n| n.str()).unwrap_or("").to_string(), f: fl, start: pos, end }); pos = end;
                }
            }
        }
    }
    Ok(out)
}
const MVP_KEYS: [&str; 6] = ["LevelSequencePlayStyle", "LobbyID", "Level", "HeroShapeID", "MVPActorClass", "ShowDarkBg"];
fn item_id(e: &Ent) -> Res<Option<String>> { Ok(e.f.get("SkinItemID").ok_or("KeyError: 'SkinItemID'")?.vstr("value").map(String::from)) }
fn mvp_pick<'a>(ents: &'a [Ent], ch: &str, skin: &str, special_only: bool) -> Option<&'a Ent> {
    let ids = [format!("{ch}{skin}"), format!("ps{ch}{skin}")];
    let mine: Vec<&Ent> = ents.iter().filter(|e| e.f.get("SkinItemID").and_then(|f| f.vstr("value")).map_or(false, |v| ids.iter().any(|i| i == v))).collect();
    let l3 = |e: &&Ent| e.rn.chars().rev().take(3).collect::<String>().chars().rev().collect::<String>() == "301";
    let mut special: Vec<&Ent> = mine.iter().filter(|e| !l3(e)).copied().collect(); special.sort_by(|a, b| a.rn.cmp(&b.rn));
    let mut plain: Vec<&Ent> = mine.iter().filter(|e| l3(e)).copied().collect(); plain.sort_by(|a, b| a.rn.cmp(&b.rn));
    special.first().copied().or(if special_only { None } else { plain.first().copied() })
}
fn mvp_plan<'a>(ents: &'a [Ent], r: &Record, log: Log) -> Res<Option<(&'a Ent, &'a Ent)>> {
    let d_id = format!("{}{}", r.ch, r.target);
    let mut dst = None; for e in ents { if e.rn == format!("{d_id}301") && item_id(e)?.as_deref() == Some(d_id.as_str()) { dst = Some(e); break; } }
    let Some(dst) = dst else { log(&format!("MVP skin {d_id} has no MVP entry in the game's table - MVP left unchanged")); return Ok(None) };
    let chain: Vec<String> = match &r.sources { Some(s) if !s.is_empty() => s.clone(), _ => vec![r.skin.clone()] };
    let mut src = None; for sk in &chain { src = mvp_pick(ents, &r.ch, sk, true); if src.is_some() { break; } }
    if src.is_none() { for sk in &chain { src = mvp_pick(ents, &r.ch, sk, false); if src.is_some() { break; } } }
    let Some(src) = src else { log(&format!("MVP skin {}{} has no MVP entry in the game's table - MVP left unchanged", r.ch, r.skin)); return Ok(None) };
    for e in [dst, src] {
        let fine = MVP_KEYS.iter().all(|k| e.f.contains_key(*k)) && (0..MVP_KEYS.len() - 1).all(|i| e.f[MVP_KEYS[i]].span.1 == e.f[MVP_KEYS[i + 1]].span.0);
        if !fine { log("MVP the game's MVP table has an unexpected layout - MVP left unchanged"); return Ok(None); }
    }
    Ok(Some((dst, src)))
}
/// One edit per record: the default skin's entry becomes a copy of the chosen skin's entry (its own property header, then the default's SkinItemID, then the settings).
pub fn build_mvp_table(out: &str, dir: &str, records: &[Record], log: Log) -> Res<usize> {
    let ua = tdir_find(dir, "UIHeroMVPTable.uasset"); let js = Path::new(dir).join("UIHeroMVPTable.json");
    let Some(ua) = ua.filter(|_| js.exists()) else { log("MVP the game's MVP table could not be read - MVP left unchanged"); return Ok(0) };
    let doc = json::parse(&String::from_utf8(rd(&js)?).map_err(|e| e.to_string())?)?; let ents = mvp_entries(&doc)?; let ex = ex0(&doc)?;
    let t = load_table(&ua)?; let (hdr, n) = (t.hdr, t.u.len() as i64);
    if !t.matches(ex, true) { log("MVP the MVP table file does not match its dump (game updated?) - MVP left unchanged"); return Ok(0); }
    let mut edits: BTreeMap<i64, (i64, Vec<u8>)> = BTreeMap::new();
    for r in records {
        let Some((d, sf)) = mvp_plan(&ents, r, log)? else { continue };
        let d_id = format!("{}{}", r.ch, r.target);
        let mut ok = [d, sf].iter().all(|e| e.start >= hdr && e.end <= hdr + n - 4);
        let src_id = sf.f["SkinItemID"].vstr("value").unwrap_or("").to_string();
        for (e, want) in [(d, d_id.clone()), (sf, src_id.clone())] { ok = ok && fstr_val(&t.u, e.f["SkinItemID"].span.0 - hdr).as_deref() == Some(want.as_str()); }
        if !ok { log("MVP the MVP table file does not match its dump (game updated?) - MVP left unchanged"); return Ok(0); }
        let g = |a: i64, b: i64| -> Res<&[u8]> { slice(&t.u, a - hdr, b - hdr).ok_or_else(|| "slice out of range".to_string()) };
        let mut new = g(sf.start, sf.f["SkinItemID"].span.0)?.to_vec(); new.extend(g(d.f["SkinItemID"].span.0, d.f["SkinItemID"].span.1)?);
        new.extend(g(sf.f["LevelSequencePlayStyle"].span.0, sf.f["ShowDarkBg"].span.1)?);
        edits.insert(d.start, (d.end, new));
        let lvl = { let l = leaf_of(sf.f["Level"].value.get("path").and_then(|p| p.str()).unwrap_or("")); if l.is_empty() { "the shared MVP map".to_string() } else { l } };
        log(&format!("MVP skin {d_id} now plays the MVP scene of skin {} (scene {}, {lvl})", src_id.strip_prefix("ps").unwrap_or(&src_id), sf.rn));
    }
    if edits.is_empty() { return Ok(0); }
    t.save(out, "Marvel/Content/Marvel/Data/DataTable/UI/HeroSkin/UIHeroMVPTable", &edits, true, true)?;
    Ok(edits.len())
}

// ---------------------------------------------------------------- UISkinTable (costume page background)
pub fn build_skin_table(out: &str, dir: &str, records: &[Record], log: Log) -> Res<usize> {
    let ua = tdir_find(dir, "UISkinTable.uasset"); let js = Path::new(dir).join("UISkinTable.json");
    let Some(ua) = ua.filter(|_| js.exists()) else { log(&format!("BG the game's skin table could not be read ({}) - background left unchanged", if tdir_find(dir, "UISkinTable.uasset").is_none() { "file not extracted" } else { "no JSON dump" })); return Ok(0) };
    let doc = json::parse(&String::from_utf8(rd(&js)?).map_err(|e| e.to_string())?)?; let t = load_table(&ua)?; let (hdr, _n) = (t.hdr, t.u.len());
    let ex = ex0(&doc)?;
    if !t.matches(ex, true) { log("BG the skin table file does not match its dump (game updated?) - background left unchanged"); return Ok(0); }
    let mut rows: Vec<(String, Vec<(String, Fields)>)> = vec![];
    for r in rows_of(ex) {
        let f = field_list(r);
        if let (Some(id), Some(l), Some(s)) = (f.get("SkinItemID"), f.get("LobbyID"), f.get("SkinLevel")) {
            if l.span.1 == s.span.0 { let key = id.vstr("value").unwrap_or("").to_string(); let nm = r.get("name").and_then(|n| n.str()).unwrap_or("").to_string();
                match rows.iter_mut().find(|x| x.0 == key) { Some(x) => x.1.push((nm, f)), None => rows.push((key, vec![(nm, f)])) } }
        }
    }
    let rows_for = |k: &str| -> &[(String, Fields)] { rows.iter().find(|x| x.0 == k).map(|x| x.1.as_slice()).unwrap_or(&[]) };
    let mut edits: BTreeMap<i64, (i64, Vec<u8>)> = BTreeMap::new(); let mut done = 0;
    for r in records {
        let d_id = format!("{}{}", r.ch, r.target);
        let Some((_, d)) = rows_for(&d_id).iter().find(|(n, _)| *n == format!("{d_id}0")) else { log(&format!("BG skin {d_id} has no row in the game's skin table - background left unchanged")); continue };
        let mut src: Option<(&String, &Fields, String)> = None;
        let sks: Vec<String> = match &r.sources { Some(s) if !s.is_empty() => s.clone(), _ => vec![r.skin.clone()] };
        'o: for sk in &sks { for (n, f) in rows_for(&format!("{}{}", r.ch, sk)) {
            let lid = f["LobbyID"].vstr("value").unwrap_or("").to_string();
            if *n == format!("{}{}0", r.ch, sk) && !lid.is_empty() && lid != "00_skin" && f["SkinLevel"].value.get("path").map_or(false, |p| p.truthy()) { src = Some((n, f, lid)); break 'o; } } }
        let Some((n, f, lid)) = src else { log(&format!("BG skin {}{} has no costume-page background of its own in the game's table - background left unchanged", r.ch, r.skin)); continue };
        let dl = d["LobbyID"].vstr("value").unwrap_or("").to_string();
        let ok = fstr_val(&t.u, f["LobbyID"].span.0 - hdr).as_deref() == Some(lid.as_str()) && fstr_val(&t.u, d["LobbyID"].span.0 - hdr).as_deref() == Some(dl.as_str()) && !dl.is_empty() && d["SkinLevel"].value.get("path").map_or(false, |p| p.truthy());
        if !ok { log("BG the skin table file does not match its dump (game updated?) - background left unchanged"); return Ok(0); }
        let new = slice(&t.u, f["LobbyID"].span.0 - hdr, f["SkinLevel"].span.1 - hdr).ok_or("slice out of range")?.to_vec();
        edits.insert(d["LobbyID"].span.0, (d["SkinLevel"].span.1, new));
        log(&format!("BG skin {d_id} now uses the Costumes-page background of skin {} ({lid}, {})", &n[..n.len() - 1][r.ch.len()..], leaf_of(f["SkinLevel"].value.get("path").and_then(|p| p.str()).unwrap_or("")))); done += 1;
    }
    if done == 0 { return Ok(0); }
    t.save(out, "Marvel/Content/Marvel/Data/DataTable/HeroGallery/UISkinTable", &edits, true, true)?;
    Ok(done)
}

// ---------------------------------------------------------------- MarvelHeroSkinTable (voice, hair / cloth physics)
type Soft = Option<(String, Span)>;
#[derive(Clone, Default)]
struct Spec { voice: Soft, sculpts: Vec<(Soft, Soft)>, kawaii: Soft, state: Soft, acc: Soft, res: Soft }
fn soft(f: Option<&V>, fixed: bool) -> Soft {
    let f = f?; if !f.truthy() { return None; } let sp = span_of(f)?; let v = f.get("value").filter(|v| v.truthy());
    if fixed && !(v.and_then(|v| v.get("kind")).and_then(|k| k.str()) == Some("soft_object") && sp.1 - sp.0 == 20) { return None; }
    let path = v.and_then(|v| v.get("path")).and_then(|p| p.str()).filter(|p| !p.is_empty()).map(String::from).or_else(|| v.and_then(first_path)).unwrap_or_default();
    Some((path, sp))
}
/// a list of soft objects (HeroStateAnimData[0] = /Game/...): the first path inside it
fn first_path(v: &V) -> Option<String> {
    match v {
        V::Obj(o) => { for k in ["path", "value"] { if let Some(p) = v.get(k).and_then(|p| p.str()).filter(|p| p.starts_with("/Game/")) { return Some(p.to_string()); } } o.iter().find_map(|(_, x)| first_path(x)) }
        V::Arr(a) => a.iter().find_map(first_path),
        _ => None,
    }
}
fn fields_v(v: &V) -> Vec<(&str, &V)> { v.get("fields").map(|f| f.arr()).unwrap_or(&[]).iter().filter_map(|x| x.get("name").and_then(|n| n.str()).map(|n| (n, x))).collect() }
fn fget<'a>(f: &[(&str, &'a V)], k: &str) -> Option<&'a V> { f.iter().rev().find(|(n, _)| *n == k).map(|(_, v)| *v) }
fn voice_specs(v: &V, out: &mut Vec<(String, Spec)>) {
    match v {
        V::Obj(o) => {
            let f = fields_v(v);
            if let (Some(sidf), Some(vt)) = (fget(&f, "SkinItemID"), fget(&f, "VoiceTable")) {
                let sid = sidf.get("value").filter(|x| x.truthy()).and_then(|x| x.get("value")).and_then(|x| x.str()).unwrap_or("").to_string();
                let (mut sc, mut kw, mut stt) = (vec![], None, None);
                let items = fget(&f, "SculptSpecs").and_then(|s| s.get("value")).and_then(|s| s.get("items")).map(|i| i.arr()).unwrap_or(&[]);
                for (n, it) in items.iter().enumerate() { let g = fields_v(it); sc.push((soft(fget(&g, "VoiceItem"), true), soft(fget(&g, "BreathItem"), true))); if n == 0 { kw = soft(fget(&g, "KawaiiCollisionAssetInBattle"), true); stt = soft(fget(&g, "HeroStateAnimData"), false); } }
                if !sid.is_empty() && !out.iter().any(|x| x.0 == sid) { out.push((sid, Spec { voice: soft(Some(vt), true), sculpts: sc, kawaii: kw, state: stt, acc: soft(fget(&f, "AccessorySocketConfig"), false), res: soft(fget(&f, "ResTable"), false) })); }
            }
            for (_, x) in o { voice_specs(x, out); }
        }
        V::Arr(a) => for x in a { voice_specs(x, out); },
        _ => {}
    }
}
/// per skin of the chain: itself, then the costume its voice belongs to (Loki 004 speaks with 1016502_HeroVoice = Lady Loki)
fn costumes(row: &dyn Fn(&str, &str) -> Option<Spec>, ch: &str, sks: &[String]) -> Vec<String> {
    let mut cands: Vec<String> = vec![];
    for sk in sks {
        cands.push(sk.clone());
        let Some(v) = row(ch, sk).and_then(|x| x.voice) else { continue };
        let leaf = v.0.as_str(); let mut from = 0;                      // the first "<hero><3 digits>_HeroVoice" in the voice table's path
        while let Some(p) = leaf[from..].find(ch) {
            let i = from + p; let rest = &leaf[i + ch.len()..];
            if rest.len() >= 3 && rest.as_bytes()[..3].iter().all(|c| c.is_ascii_digit()) && rest[3..].starts_with("_HeroVoice") { let c = &rest[..3]; if c != "001" && c != sk { cands.push(c.to_string()); } break; }
            from = i + 1;
        }
    }
    cands
}
/// the costume whose voice a skin speaks with, read from the saved dump of the game's hero skin table (Seaside Siren 504 -> 502: its voice is 1016502_HeroVoice);
/// None when the dump is not at hand or the skin speaks with its own voice
pub fn voice_costume(dir: &str, ch: &str, skin: &str) -> Option<String> {
    let js = Path::new(dir).join("MarvelHeroSkinTable.json"); if !js.exists() { return None; }
    let doc = json::parse(&String::from_utf8(rd(&js).ok()?).ok()?).ok()?; let ex = ex0(&doc).ok()?;
    let mut specs: Vec<(String, Spec)> = vec![]; voice_specs(ex, &mut specs);
    let spec = |k: &str| specs.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    let row = |c: &str, sk: &str| spec(&format!("{c}{sk}")).or_else(|| spec(&format!("ps{c}{sk}")));
    costumes(&row, ch, &[skin.to_string()]).get(1).cloned()
}
pub fn build_voice_table(out: &str, dir: &str, records: &[Record], log: Log) -> Res<usize> {
    let ua = tdir_find(dir, "MarvelHeroSkinTable.uasset"); let js = Path::new(dir).join("MarvelHeroSkinTable.json");
    let Some(ua) = ua.filter(|_| js.exists()) else { log("VOICE the game's hero skin table could not be read - voice / physics left unchanged"); return Ok(0) };
    let doc = json::parse(&String::from_utf8(rd(&js)?).map_err(|e| e.to_string())?)?; let t = load_table(&ua)?; let hdr = t.hdr; let ex = ex0(&doc)?;
    if !t.matches(ex, false) { log("VOICE the hero skin table file does not match its dump (game updated?) - voice / physics left unchanged"); return Ok(0); }
    let mut specs: Vec<(String, Spec)> = vec![]; voice_specs(ex, &mut specs);
    let spec = |k: &str| specs.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    let row = |c: &str, sk: &str| spec(&format!("{c}{sk}")).or_else(|| spec(&format!("ps{c}{sk}")));
    let mut edits: BTreeMap<i64, (i64, Vec<u8>)> = BTreeMap::new(); let mut done = 0;
    let put = |edits: &mut BTreeMap<i64, (i64, Vec<u8>)>, dst: &Soft, src: &Soft| -> Res<bool> {
        let (Some(d), Some(s)) = (dst, src) else { return Ok(false) };
        if !d.0.is_empty() && d.0 == s.0 { return Ok(false); }
        let new = slice(&t.u, s.1 .0 - hdr, s.1 .1 - hdr).ok_or("slice out of range")?.to_vec();
        if new == slice(&t.u, d.1 .0 - hdr, d.1 .1 - hdr).ok_or("slice out of range")? { return Ok(false); }
        edits.insert(d.1 .0 - hdr, (d.1 .1 - hdr, new)); Ok(true)
    };
    for r in records {
        let d_id = format!("{}{}", r.ch, r.target); let mut changed: Vec<String> = vec![];
        let Some(d) = spec(&d_id) else { log(&format!("VOICE skin {d_id} has no entry in the game's hero skin table - left unchanged")); continue };
        if let Some(vc) = r.voice.as_deref().filter(|s| !s.is_empty()) {
            match row(&r.ch, vc) {
                Some(s) if s.voice.is_some() && d.voice.is_some() => {
                    let n0 = edits.len(); put(&mut edits, &d.voice, &s.voice)?;
                    for (dv, dbr) in &d.sculpts { if let Some(s0) = s.sculpts.first() { put(&mut edits, dv, &s0.0)?; put(&mut edits, dbr, &s0.1)?; } }
                    if edits.len() > n0 { changed.push(format!("voice of skin {vc} ({})", leaf_of(&s.voice.as_ref().unwrap().0))); }
                    else { log(&format!("VOICE skin {d_id} already speaks with skin {}{vc}'s voice - nothing to change", r.ch)); }
                }
                _ => log(&format!("VOICE skin {}{vc} has no voice entry in the game's hero skin table - voice left unchanged", r.ch)),
            }
        }
        if r.look {
            let sks: Vec<String> = match &r.sources { Some(s) if !s.is_empty() => s.clone(), _ => vec![r.skin.clone()] };
            let found = sks.iter().filter_map(|sk| row(&r.ch, sk).map(|x| (sk.clone(), x))).find(|(_, s)| s.kawaii.is_some() || s.acc.is_some() || s.state.is_some());
            let src = found.as_ref().map(|f| f.1.clone());
            if let Some(src) = src { let n0 = edits.len(); put(&mut edits, &d.kawaii, &src.kawaii)?; put(&mut edits, &d.acc, &src.acc)?;
                let mut stt = src.state.clone();
                let own_state = |sk: &str| -> Soft { row(&r.ch, sk).and_then(|x| x.state).filter(|st| !st.0.is_empty() && st.0.contains(&format!("{}{}", r.ch, sk))) };
                let cands = costumes(&row, &r.ch, &sks);
                if let Some(st) = cands.iter().find_map(|c| own_state(c)) { stt = Some(st); }
                let own_res = |sk: &str| -> Soft { row(&r.ch, sk).and_then(|x| x.res).filter(|st| !st.0.is_empty() && st.0.contains(&format!("{}{}", r.ch, sk))) };
                let res = cands.iter().find_map(|c| own_res(c)).or_else(|| src.res.clone());
                if r.look_state { put(&mut edits, &d.state, &stt)?; }
                if let Some(st) = stt.as_ref().filter(|_| r.look_state) { if !st.0.is_empty() { log(&format!("VOICE state animations (walk, jump...) of skin {d_id}: {}{}", leaf_of(&st.0), if src.state.as_ref().map(|x| &x.0) == Some(&st.0) { "" } else { " (the costume's own data; the chosen skin's row points elsewhere)" })); } }
                if edits.len() > n0 { changed.push(format!("hair/cloth collision, accessory sockets and state animations of skin {}", r.skin)); }
                if r.look_res && put(&mut edits, &d.res, &res)? { changed.push(format!("ability animations ({})", leaf_of(&res.as_ref().map(|x| x.0.clone()).unwrap_or_default()))); } }
        }
        if !changed.is_empty() { log(&format!("VOICE skin {d_id} now has the {}", changed.join(" and the "))); done += 1; }
    }
    if done == 0 { return Ok(0); }
    t.save(out, "Marvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable", &edits, false, false)?;
    Ok(done)
}

// ---------------------------------------------------------------- animation data files the game finds by the skin's id
/// {(root, name with the skin id written as '{S}'): path}: <skin>/AnimationDataAssets/*, <skin>_AbilityResTable and the MarvelGAS plugin's <skin>_GAS_AbilityResTable
fn anim_data_files(vanilla: &str, ch: &str, skin: &str) -> BTreeMap<(usize, String), String> {
    let s = format!("{ch}{skin}"); let mut out = BTreeMap::new(); let marker = format!("/{s}/AnimationDataAssets/");
    let roots: [Vec<&str>; 2] = [vec!["Marvel", "Content", "Marvel", "Characters"], crate::swap::GAS_ROOT_PARTS.to_vec()];
    for (ri, root) in roots.iter().enumerate() {
        let mut top = Path::new(vanilla).to_path_buf(); for x in root { top = top.join(x); } top = top.join(ch);
        for (dp, fs_) in walk(&top) {
            for f in fs_ {
                if !f.ends_with(".uasset") || !dp.join(format!("{}.uexp", &f[..f.len() - 7])).exists() { continue; }
                let p = dp.join(&f); let q = fwd(&p);
                let rest = q.find(&marker).and_then(|i| q.get(i + marker.len()..q.len() - 7)).filter(|r| !r.is_empty());
                if let Some(rest) = rest { out.insert((ri, format!("AnimationDataAssets/{}", rest.replace(&s, "{S}"))), p.to_string_lossy().to_string()); }
                else if f == format!("{s}_AbilityResTable.uasset") || f == format!("{s}_GAS_AbilityResTable.uasset") { out.insert((ri, f[..f.len() - 7].replace(&s, "{S}")), p.to_string_lossy().to_string()); }
            }
        }
    }
    out
}
/// For a record with look + lookFiles: the default's animation data files are written again with the content of the chosen skin's - or, when it has none of its own, its costume's
/// (the skin its voice belongs to: Loki 004 -> 502) - under the default's names, so whatever the game finds by the default's id is the costume's. What these files point at stays where it is.
pub fn build_anim_files(out: &str, dir: &str, vanilla: &str, records: &[Record], log: Log) -> Res<usize> {
    let recs: Vec<&Record> = records.iter().filter(|r| r.look && r.look_files).collect();
    if recs.is_empty() || vanilla.is_empty() { return Ok(0); }
    let js = Path::new(dir).join("MarvelHeroSkinTable.json");
    if !js.exists() { log("VOICE the game's hero skin table could not be read - animation data files left unchanged"); return Ok(0); }
    let doc = json::parse(&String::from_utf8(rd(&js)?).map_err(|e| e.to_string())?)?; let mut specs: Vec<(String, Spec)> = vec![]; voice_specs(ex0(&doc)?, &mut specs);
    let spec = |k: &str| specs.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    let row = |c: &str, sk: &str| spec(&format!("{c}{sk}")).or_else(|| spec(&format!("ps{c}{sk}")));
    let mut done = 0;
    for r in recs {
        let t_id = format!("{}{}", r.ch, r.target); let dflt = anim_data_files(vanilla, &r.ch, &r.target);
        if dflt.is_empty() { log(&if r.target == "001" { format!("VOICE skin {t_id} has no animation data files in your folder - they could not be replaced (press Rescan in Skin Swap)") } else { format!("VOICE skin {t_id} has no animation data files of its own in the game (it uses the default skin's) - nothing to replace for it") }); continue; }
        let sks: Vec<String> = match &r.sources { Some(s) if !s.is_empty() => s.clone(), _ => vec![r.skin.clone()] };
        let mut seen: Vec<String> = vec![]; let mut srcs: Vec<(String, BTreeMap<(usize, String), String>)> = vec![];
        for c in costumes(&row, &r.ch, &sks) {
            if seen.contains(&c) { continue; } seen.push(c.clone());
            if c == r.target { continue; }
            let f = anim_data_files(vanilla, &r.ch, &c); if !f.is_empty() { srcs.push((c, f)); }
        }
        if srcs.is_empty() { log(&format!("VOICE skin {t_id}: neither skin {}{} nor its costume has animation data files of its own in your folder - nothing replaced", r.ch, r.skin)); continue; }
        // per file: the first skin that has it - the chosen skin's own (Loki 506: just its GAS table), else its costume's (502: the rest)
        let mut pick: BTreeMap<(usize, String), (String, String)> = BTreeMap::new();
        for (c, f) in &srcs { for (key, pth) in f { pick.entry(key.clone()).or_insert((c.clone(), pth.clone())); } }
        let mut wrote: Vec<(String, Vec<String>)> = vec![]; let mut skipped: Vec<String> = vec![];
        for (key, (c, sp)) in &pick {
            let s_id = format!("{}{}", r.ch, c); let short = |n: &str| n.replacen(&format!("{s_id}_"), "", 1);
            let leaf = base(sp)[..base(sp).len() - 7].to_string();
            let Some(dp) = dflt.get(key) else { skipped.push(short(&leaf)); continue };
            let res: Res<bool> = (|| {
                let dh = Pkg::parse(Path::new(dp))?; let sh = Pkg::parse(Path::new(sp))?; let (opk, npk) = (sh.pkgname.clone(), dh.pkgname.clone());
                let (ob, nb) = (leaf.clone(), base(dp)[..base(dp).len() - 7].to_string());
                let f = |n: &str| -> String {
                    if n == opk { return npk.clone(); }
                    if n == ob || n == format!("{ob}_C") { return format!("{nb}{}", &n[ob.len()..]); }
                    if n == format!("Default__{ob}_C") { format!("Default__{nb}_C") } else { n.to_string() }
                };
                let Some(data) = rewrite_asset(sp, &f, Some(&f), &mut *log)? else { return Ok(false) };
                let rel = Path::new(dp).strip_prefix(vanilla).map_err(|e| e.to_string())?; let dest = Path::new(out).join(rel);
                if let Some(d) = dest.parent() { mkdirs(d)?; }
                wr(&dest, &data)?; cp(&with_ext(sp, ".uexp"), &with_ext(&dest.to_string_lossy(), ".uexp"))?; Ok(true)
            })();
            match res {
                Ok(true) => { match wrote.iter_mut().find(|w| &w.0 == c) { Some(w) => w.1.push(short(&leaf)), None => wrote.push((c.clone(), vec![short(&leaf)])) } }
                Ok(false) => skipped.push(short(&leaf)),
                Err(e) => skipped.push(format!("{} ({})", short(&leaf), e.chars().take(60).collect::<String>())),
            }
        }
        if !wrote.is_empty() {
            let groups: Vec<&(String, Vec<String>)> = srcs.iter().filter_map(|(c, _)| wrote.iter().find(|w| &w.0 == c)).collect();
            let more: String = groups[1..].iter().map(|(c, w)| format!(" and of skin {}{c} ({})", r.ch, w.join(", "))).collect();
            log(&format!("VOICE skin {t_id} now has the animation data files of skin {}{} ({}){more}{}", r.ch, groups[0].0, groups[0].1.join(", "), if skipped.is_empty() { String::new() } else { format!("; not in the default skin, left out: {}", skipped.join(", ")) })); done += 1;
        } else { log(&format!("VOICE skin {t_id}: none of skin {}{}'s animation data files could be written under the default's names ({})", r.ch, srcs[0].0, if skipped.is_empty() { "none found".to_string() } else { skipped.join(", ") })); }
    }
    Ok(done)
}

// ---------------------------------------------------------------- lobby portrait (UIHeroTable, MarvelItemTable)
fn portrait_name(names: &[String], c: &str) -> Option<String> {
    let re = Regex::new(&format!(r"img_heroportrait_{c}0010_[A-Za-z0-9]+")); let cand: Vec<&String> = names.iter().filter(|n| re.fullmatch(n).is_some()).collect();
    cand.iter().find(|n| n.ends_with("_portrait")).or(cand.first()).map(|s| s.to_string())
}
fn variant(nm: &str, i: usize) -> String {
    if i == 0 { return nm.to_string(); }
    let c: Vec<char> = nm.chars().collect(); if i - 1 < c.len() { format!("{}{}{}", c[..i - 1].iter().collect::<String>(), c[i - 1].to_uppercase(), c[i..].iter().collect::<String>()) } else { nm.to_string() }
}
const SKIN_PKG: &str = "/Game/Marvel/UI/Textures/Show/Skin/";
fn src_skins(r: &Record) -> Vec<String> { match &r.sources { Some(s) if !s.is_empty() => s.clone(), _ => vec![r.skin.clone()] } }
pub fn build_hero_table(out: &str, dir: &str, records: &[Record], log: Log) -> Res<usize> {
    let Some(ua) = tdir_find(dir, "UIHeroTable.uasset") else { log("PORTRAIT the game's hero table could not be read - lobby portrait left unchanged"); return Ok(0) };
    let h = Pkg::parse(Path::new(&ua))?; let have: std::collections::HashSet<&String> = h.names.iter().collect(); let mut mp: HashMap<String, String> = HashMap::new(); let mut done = 0;
    for r in records {
        let c = r.ch.as_str(); let old = portrait_name(&h.names, c).unwrap_or(format!("img_heroportrait_{c}0010_portrait"));
        let olds = [old.clone(), format!("img_selecthero_{c}001")];
        let pk: Vec<Vec<&String>> = olds.iter().map(|o| h.names.iter().filter(|n| n.starts_with("/Game/") && n.ends_with(&format!("/{o}"))).collect()).collect();
        if !have.contains(&old) || pk.iter().all(|p| p.is_empty()) { log(&format!("PORTRAIT hero {c} has no lobby portrait entry in the game's hero table - left unchanged")); continue; }
        let hv = r.have.clone().unwrap_or_default();
        let Some(pick) = src_skins(r).into_iter().find(|sk| hv.contains(sk)) else { log(&format!("PORTRAIT skin {c}{} has no picture of its own (img_skin_{c}{}) - lobby portrait left unchanged", r.skin, r.skin)); continue };
        let new = format!("img_skin_{c}{pick}"); done += 1; let mut nxt = 0;
        for (k, o) in olds.iter().enumerate() { if have.contains(o) { mp.insert(o.clone(), variant(&new, k)); } for opkg in &pk[k] { mp.insert((*opkg).clone(), format!("{SKIN_PKG}{}", variant(&new, nxt))); nxt += 1; } }
        log(&format!("PORTRAIT hero {c} lobby portrait is now the picture of skin {pick} ({new})"));
    }
    if done == 0 { return Ok(0); }
    let id = |n: &str| n.to_string(); let f = |n: &str| mp.get(n).cloned().unwrap_or(n.to_string());
    let Some(nb) = rewrite_asset(&ua, &f, Some(&id), log)? else { return Ok(0) };
    let dp = Path::new(out).join("Marvel/Content/Marvel/Data/DataTable/HeroGallery/UIHeroTable"); mkdirs(dp.parent().unwrap())?;
    wr(&dp.with_file_name("UIHeroTable.uasset"), &nb)?; cp(&with_ext(&ua, ".uexp"), &dp.with_file_name("UIHeroTable.uexp"))?;
    Ok(done)
}
pub fn build_item_table(out: &str, dir: &str, records: &[Record], log: Log) -> Res<usize> {
    let Some(ua) = tdir_find(dir, "MarvelItemTable.uasset") else { log("PORTRAIT the game's item table could not be read - lobby portrait left unchanged"); return Ok(0) };
    let h = Pkg::parse(Path::new(&ua))?; let mut u = rd(&with_ext(&ua, ".uexp"))?; let names = &h.names; let mut idx: HashMap<&str, i32> = HashMap::new();
    for (i, n) in names.iter().enumerate() { idx.entry(n.as_str()).or_insert(i as i32); }
    let mut done = 0; let mut renames: Vec<(String, String)> = vec![];
    log(&format!("PORTRAIT item table: {} names, {} of them img_skin pictures", names.len(), names.iter().filter(|n| n.contains("img_skin_")).count()));
    for r in records {
        let c = r.ch.as_str(); let old = portrait_name(names, c).unwrap_or(format!("img_heroportrait_{c}0010_portrait"));
        let opk: Vec<&String> = names.iter().filter(|n| n.starts_with("/Game/") && n.ends_with(&format!("/{old}"))).collect();
        if opk.is_empty() || !idx.contains_key(old.as_str()) { log(&format!("PORTRAIT hero {c} has no default portrait in the game's item table - left unchanged")); continue; }
        let pkg_of = |n: &str| format!("{SKIN_PKG}{n}");
        let cand: Vec<String> = src_skins(r).into_iter().filter(|sk| r.have.as_ref().map_or(true, |h| h.is_empty() || h.contains(sk))).collect();
        let pick0 = cand.iter().find(|sk| idx.contains_key(format!("img_skin_{c}{sk}").as_str()) && idx.contains_key(pkg_of(&format!("img_skin_{c}{sk}")).as_str())).cloned();
        let mut hits: Vec<usize> = vec![]; let mut op_used = opk[0];
        for op in &opk {
            let mut pat = idx[op.as_str()].to_le_bytes().to_vec(); pat.extend(0i32.to_le_bytes()); pat.extend(idx[old.as_str()].to_le_bytes()); pat.extend(0i32.to_le_bytes());
            let mut hh = vec![]; if u.len() >= 16 { for m in 0..u.len() - 15 { if u[m..m + 16] == pat[..] { hh.push(m); } } }
            if hh.len() == 1 { hits = hh; op_used = op; break; }
        }
        if hits.len() != 1 { log(&format!("PORTRAIT the default portrait of hero {c} was found {} times in the item table (expected once) - left unchanged", hits.len())); continue; }
        let (pick, new);
        if let Some(p) = pick0 { new = format!("img_skin_{c}{p}"); let mut b = idx[pkg_of(&new).as_str()].to_le_bytes().to_vec(); b.extend(0i32.to_le_bytes()); b.extend(idx[new.as_str()].to_le_bytes()); b.extend(0i32.to_le_bytes()); u[hits[0]..hits[0] + 16].copy_from_slice(&b); pick = p; }
        else {
            let Some(p) = cand.first().cloned() else { log(&format!("PORTRAIT skin {c}{} has no picture of its own - lobby portrait left unchanged", r.skin)); continue };
            new = format!("img_skin_{c}{p}"); pick = p;
            renames.retain(|x| x.0 != *op_used); renames.push((op_used.clone(), pkg_of(&new))); renames.retain(|x| x.0 != old); renames.push((old.clone(), new.clone()));
            log(&format!("PORTRAIT (names of {new} are not in the item table; renaming the default portrait entry)"));
        }
        done += 1; log(&format!("PORTRAIT hero {c}: the default skin's lobby portrait is now the picture of skin {pick} ({new})"));
    }
    if done == 0 { return Ok(0); }
    let dp = Path::new(out).join("Marvel/Content/Marvel/Data/DataTable/MarvelItemTable"); mkdirs(dp.parent().unwrap())?;
    if !renames.is_empty() { let id = |n: &str| n.to_string(); let f = |n: &str| renames.iter().find(|x| x.0 == n).map(|x| x.1.clone()).unwrap_or(n.to_string());
        let nb = rewrite_asset(&ua, &f, Some(&id), log)?.ok_or("TypeError: a bytes-like object is required, not 'NoneType'")?; wr(&dp.with_file_name("MarvelItemTable.uasset"), &nb)?; }
    else { cp(Path::new(&ua), &dp.with_file_name("MarvelItemTable.uasset"))?; }
    wr(&dp.with_file_name("MarvelItemTable.uexp"), &u)?;
    Ok(done)
}

// ---------------------------------------------------------------- which skin a recolor derives from
/// the skin whose ChildBP this skin's ChildBP derives from ('304' for a recolor of skin 304), '' when unknown
pub fn skin_parent(vanilla: &str, ch: &str, skin: &str) -> Res<String> {
    let want = format!("{ch}{skin}_ChildBP.uasset");
    let ps = files_where(Path::new(vanilla), &|f| f == want).into_iter().find(|p| { let c: Vec<String> = p.components().rev().skip(1).take(3).map(|x| x.as_os_str().to_string_lossy().to_string()).collect(); c.len() == 3 && c[0] == format!("{ch}{skin}") && c[1] == ch && c[2] == "Characters" });
    let Some(p) = ps else { return Ok(String::new()) };
    let h = Pkg::parse(&p)?; let (ex, im) = (h.exports()?, h.imports()?);
    for e in &ex {
        let n = h.nm(e.name)?;
        if n.ends_with("_C") && !n.starts_with("Default__") && e.sup < 0 {
            let mut o = im.get((-(e.sup as i64) - 1) as usize).ok_or("import index out of range")?;
            while o.outer < 0 { o = im.get((-(o.outer as i64) - 1) as usize).ok_or("import index out of range")?; }
            let m = Regex::new(&format!(r"^/Game/Marvel/Characters/{ch}/{ch}(\d{{3}})/")).match_(&h.nm(o.on)?);
            return Ok(match m { Some(m) if m.group(1).as_deref() != Some(skin) => m.group(1).unwrap(), _ => String::new() });
        }
    }
    Ok(String::new())
}
impl Engine {
    /// recolor -> parent skin per hero from the community skin list (skin_parents.json); used when the game files do not show the parent
    pub fn load_family(&mut self, path: &str) { self.family = std::fs::read_to_string(path).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(V::Null); }
    /// [skin, its parent, the parent's parent...]: a recolor has no MVP scene of its own, its parent's is the one the game shows
    pub fn mvp_chain(&self, vanilla: &str, ch: &str, skin: &str) -> Res<Vec<String>> {
        let mut seq = vec![skin.to_string()];
        while seq.len() < 5 {
            let mut p = skin_parent(vanilla, ch, seq.last().unwrap())?;
            if p.is_empty() || p == "001" { let f = self.family.get(ch).and_then(|c| c.get(seq.last().unwrap())).and_then(|x| x.str()).unwrap_or("").to_string(); if !f.is_empty() { p = f; } }
            if p.is_empty() || p == "001" || seq.contains(&p) { break; }
            seq.push(p);
        }
        Ok(seq)
    }
}
