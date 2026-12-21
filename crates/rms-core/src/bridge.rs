//! The engine's command layer (port of engine/bridge.py): JSON in, JSON out. The same protocol the app already speaks to the Python bridge:
//!   stdin : {"id": 1, "cmd": "scan", "args": {...}}      one JSON object per line
//!   stdout: {"id": 1, "event": "log", "line": "..."}      (zero or more, during builds)
//!           {"id": 1, "ok": true, "result": {...}}  or  {"id": 1, "ok": false, "error": "..."}
use crate::json::{self, V};
use crate::pkg::*;
use crate::rx::Regex;
use crate::swap::*;
use crate::tables;
use std::path::Path;

pub struct Bridge { pub eng: Engine, cache: Option<((String, String), Info)>, pub engine_dir: String }

fn s_of(a: &V, k: &str) -> String { a.get(k).and_then(|x| x.str()).unwrap_or("").to_string() }
fn truthy(a: &V, k: &str) -> bool { a.get(k).map_or(false, |x| x.truthy()) }
fn req(a: &V, k: &str) -> Res<String> { a.get(k).and_then(|x| x.str()).map(String::from).ok_or_else(|| format!("KeyError: '{k}'")) }
fn clean_ids(ids: &str) -> String { if !ids.is_empty() && Path::new(ids).is_file() { ids.to_string() } else { String::new() } }
fn opt(s: &str) -> Option<&str> { if s.is_empty() { None } else { Some(s) } }
fn free_path(parent: &str, name: &str) -> String {
    let mut p = Path::new(parent).join(name); let mut n = 2;
    while p.exists() { p = Path::new(parent).join(format!("{name}_{n}")); n += 1; }
    p.to_string_lossy().to_string()
}
fn strs(v: Option<&V>) -> Option<Vec<String>> { v.filter(|x| x.truthy()).map(|x| x.arr().iter().filter_map(|s| s.str().map(String::from)).collect()) }
fn record(r: &V) -> Record {
    Record { ch: s_of(r, "char"), skin: s_of(r, "skin"), target: s_of(r, "target"), sources: strs(r.get("sources")), voice: r.get("voice").and_then(|x| x.str()).filter(|s| !s.is_empty()).map(String::from), look: truthy(r, "look"), look_state: !matches!(r.get("lookState"), Some(V::Bool(false))), look_res: !matches!(r.get("lookRes"), Some(V::Bool(false))), look_files: truthy(r, "lookFiles"), have: strs(r.get("have")) }
}

impl Bridge {
    pub fn new(engine_dir: &str) -> Bridge { let mut eng = Engine::new(); eng.load_family(&Path::new(engine_dir).join("skin_parents.json").to_string_lossy()); Bridge { eng, cache: None, engine_dir: engine_dir.to_string() } }

    fn analyze(&mut self, vanilla: &str, ids: &str, force: bool) -> Res<Info> {
        let key = (std::fs::canonicalize(vanilla).map(|p| p.to_string_lossy().to_string()).unwrap_or(vanilla.to_string()), ids.to_string());
        if force || self.cache.as_ref().map_or(true, |c| c.0 != key) { self.cache = None; let info = self.eng.analyze_folder(vanilla, opt(ids))?; self.cache = Some((key, info)); }
        Ok(self.cache.as_ref().unwrap().1.clone())
    }

    pub fn handle(&mut self, cmd: &str, a: &V, emit: &mut dyn FnMut(&str)) -> Res<V> {
        match cmd {
            "ping" => Ok(V::obj_of(vec![("python", V::s(&format!("built-in engine {}", env!("CARGO_PKG_VERSION"))))])),
            "scan" => self.scan(a),
            "hero" => self.hero(a),
            "preflight" => self.preflight(a),
            "build" => self.build(a, emit),
            "mvptable" => self.mvptable(a),
            "mvpchain" => { let c = self.eng.mvp_chain(&req(a, "vanilla")?, &req(a, "char")?, &req(a, "skin")?)?; Ok(V::obj_of(vec![("chain", V::strs(&c))])) }
            _ => Err(format!("KeyError: '{cmd}'")),
        }
    }

    fn scan(&mut self, a: &V) -> Res<V> {
        let (vanilla, ids) = (s_of(a, "vanilla"), clean_ids(&s_of(a, "ids")));
        if vanilla.is_empty() || !Path::new(&vanilla).is_dir() { return Ok(V::obj_of(vec![("heroes", V::Arr(vec![])), ("bpFiles", V::Int(0)), ("tables", V::Int(0)), ("error", V::s("folder not found"))])); }
        self.eng.clear_caches(); let info = self.analyze(&vanilla, &ids, true)?;
        let heroes: Vec<V> = info.heroes.iter().map(|(c, h)| V::obj_of(vec![("id", V::s(c)), ("name", V::s(&h.name)), ("skinCount", V::Int((h.full.len() as i64 - 1).max(0))), ("defaultOk", V::Bool(h.default_ok)), ("missing", V::strs(&h.missing)),
            ("skinIds", V::strs(&h.full.iter().filter(|x| *x != "001").collect::<Vec<_>>()))])).collect();
        let child = scan_vanilla(&vanilla).0.keys().filter(|k| k.2 == "Child").count();
        Ok(V::obj_of(vec![("heroes", V::Arr(heroes)), ("bpFiles", V::Int(info.bp_files as i64)), ("tables", V::Int(info.tables as i64)), ("childBps", V::Int(child as i64))]))
    }

    fn hero(&mut self, a: &V) -> Res<V> {
        let (vanilla, ids, ch) = (req(a, "vanilla")?, clean_ids(&s_of(a, "ids")), req(a, "char")?);
        let info = self.analyze(&vanilla, &ids, false)?; let h = info.heroes.iter().find(|x| x.0 == ch).map(|x| x.1.clone()).ok_or_else(|| format!("KeyError: '{ch}'"))?;
        let ss: Vec<String> = self.eng.sound_skins(&vanilla, &ch, &h.tables); let sinf = self.eng.sound_info(&vanilla, &ch); let gas = self.eng.gas_info(&vanilla, &ch);
        let light = truthy(a, "light"); let mut skins = vec![];
        let mut all: Vec<String> = h.full.iter().cloned().chain(h.partial.iter().map(|p| p.0.clone())).chain(h.missing.iter().cloned()).collect(); all.sort(); all.dedup();
        for s in all {
            if s == "001" { continue; }
            let parent = if light { String::new() } else { match self.eng.mvp_chain(&vanilla, &ch, &s) { Ok(c) if c.len() > 1 => c[1].clone(), _ => String::new() } };
            let n: i32 = s.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{s}'"))?;
            skins.push(V::obj_of(vec![("id", V::s(&s)), ("name", V::s(info.skin_names.get(&format!("{ch}{s}")).map(|x| x.as_str()).unwrap_or(""))), ("complete", V::Bool(h.full.contains(&s))), ("sounds", V::Bool(ss.contains(&s))), ("soundTable", V::Bool(h.tables.contains(&s))),
                ("animSounds", V::Int(anim_tag(&sinf, n).and_then(|u| sinf.tags.get(&u).copied()).unwrap_or(0) as i64)), ("gas", V::Bool(gas.skins.contains_key(&s))), ("missingKinds", V::strs(&h.partial.iter().find(|p| p.0 == s).map(|p| p.1.clone()).unwrap_or_default())), ("parent", V::s(&parent))]));
        }
        if light { self.eng.forget(&vanilla, &ch); }
        let rows = gas_rows_of(&ch);
        Ok(V::obj_of(vec![("light", V::Bool(light)), ("id", V::s(&ch)), ("name", V::s(&h.name)), ("defaultOk", V::Bool(h.default_ok)), ("skins", V::Arr(skins)), ("animAssets", V::Int(sinf.assets as i64)),
            ("hasGasRows", V::Bool(rows.is_some())), ("gasRows", V::strs(&rows.map(|r| r.to_vec()).unwrap_or_default())), ("gasDefault", V::Bool(gas.default.is_some())), ("soundSkins", V::strs(&ss))]))
    }

    fn preflight(&mut self, a: &V) -> Res<V> {
        let (vanilla, ids) = (req(a, "vanilla")?, clean_ids(&s_of(a, "ids"))); let info = self.analyze(&vanilla, &ids, false)?;
        let sfx = { let s = s_of(a, "sfx"); if s.is_empty() { "same".to_string() } else { s } }; let tg = { let s = s_of(a, "target"); if s.is_empty() { "001".to_string() } else { s } };
        let r = preflight(&mut self.eng, &info, &req(a, "char")?, &s_of(a, "newSkin"), &sfx, &tg, truthy(a, "others"));
        Ok(V::Arr(r.into_iter().map(|(l, t)| V::obj_of(vec![("level", V::s(&l)), ("text", V::s(&t))])).collect()))
    }

    fn build(&mut self, a: &V, emit: &mut dyn FnMut(&str)) -> Res<V> {
        let (vanilla, ids, ch, new_skin) = (req(a, "vanilla")?, clean_ids(&s_of(a, "ids")), req(a, "char")?, req(a, "newSkin")?);
        let target = { let s = s_of(a, "target"); if s.is_empty() { "001".to_string() } else { s } }; let sfx = { let s = s_of(a, "sfx"); if s.is_empty() { "same".to_string() } else { s } };
        let parts = a.get("parts").cloned().unwrap_or(V::Null); let on = |k: &str| parts.get(k).map_or(true, |x| x.truthy());
        let replace: Vec<&str> = ["child", "show", "like"].into_iter().filter(|k| on(k)).collect();
        let (w_st, w_gas, w_anim) = (on("soundTable"), on("gas"), on("anim"));
        let parent = { let p = s_of(a, "outDir"); if p.is_empty() { self.engine_dir.clone() } else { p } };
        if !Path::new(&parent).is_dir() { return Err(format!("ValueError: The output folder does not exist: {parent}")); }
        let nm = Regex::new(r#"[\\/:*?"<>|]+"#).sub(s_of(a, "name").trim(), |_| "_".to_string());
        let name = if !nm.is_empty() { nm } else if target == "001" { format!("{ch}_{new_skin}_9999999_P") } else { format!("{ch}_{new_skin}_on_{target}_9999999_P") };
        let out = free_path(&parent, &name);
        let skip = std::cell::Cell::new(false);
        let mut log = |m: &str| { for l in m.lines() { if skip.get() && (l.starts_with("check:") || l.starts_with("chain ") || l.starts_with("SFX kept")) { continue; } emit(l); } };
        let sfx_eff = if sfx == "same" { new_skin.clone() } else { sfx.clone() };
        let deferred = sfx != "default" && !(w_st && w_gas && w_anim);
        let also = { let list: Vec<(String, String, String)> = a.get("also").map(|x| x.arr().iter().map(|e| (s_of(e, "sfx"), s_of(e, "target"), s_of(e, "voice"))).collect()).unwrap_or_default();
            if list.is_empty() { vec![] } else { crate::swap::also_list(&self.eng.sound_info(&vanilla, &ch), &target, &list) } };
        let args = Args { vanilla: vanilla.clone(), out: out.clone(), ch: ch.clone(), new_skin: new_skin.clone(), target: target.clone(), sfx_skin: if sfx == "same" { None } else { Some(sfx.clone()) }, voice_skin: { let v = s_of(a, "voiceSkin"); if v.is_empty() { None } else { Some(v) } }, no_sfx: sfx == "default" || deferred,
            replace: if replace.is_empty() { "none".into() } else { replace.join(",") }, follow: truthy(a, "others") || truthy(&parts, "others"), ids: opt(&ids).map(String::from), also };
        log(&format!("Building {ch}: {} <- skin {new_skin} (sounds: {sfx}) -> {}", if target == "001" { "default".to_string() } else { format!("skin {target}") }, base(&out)));
        skip.set(deferred); let (mut ok, err) = run_scratch(&mut self.eng, &args, &mut log); skip.set(false);
        if !err.is_empty() { return Err(format!("RuntimeError: {err}")); }
        if deferred {
            let tabs = scan_vanilla(&vanilla).1; let d = format!("{ch}{target}");
            if w_st { if let Some(src) = tabs.get(&(ch.clone(), sfx_eff.clone())) {
                let x = format!("{ch}{sfx_eff}"); let pk = format!("/Game/Marvel/Characters/{ch}/{x}/{x}_SoundTable");
                let f = |n: &str| -> String { if n == pk { format!("/Game/Marvel/Characters/{ch}/{d}/{d}_SoundTable") } else if n == format!("{x}_SoundTable") { format!("{d}_SoundTable") } else { n.to_string() } };
                let data = rewrite_asset(src, &f, None, &mut log)?.ok_or("TypeError: nothing to write")?;
                write(&out, &ch, &d, &format!("{d}_SoundTable"), &data, src, "")?; log(&format!("SFX default SoundTable <- skin {sfx_eff} SoundTable")); } }
            let t: i32 = sfx_eff.parse().map_err(|_| format!("ValueError: invalid literal for int() with base 10: '{sfx_eff}'"))?;
            if w_anim { if let Some(u) = anim_tag(&self.eng.sound_info(&vanilla, &ch), t) { swap_animation_sounds(&args, &ch, &sfx_eff, u, &mut log)?; swap_costume_sounds(&args, &ch, &sfx_eff, u, &mut log)?; swap_breath(&args, &ch, &sfx_eff, u, &mut log)?; } }
            if w_gas && gas_rows_of(&ch).is_some() { swap_gas_table(&mut self.eng, &args, &ch, &sfx_eff, &mut log)?; }
            ok = check_output(&out, &ch, &mut log, &target)? && ok;
        }
        let at = if w_anim && sfx != "default" && sfx_eff.len() == 3 && sfx_eff.bytes().all(|c| c.is_ascii_digit()) { sfx_eff.parse::<i32>().ok().and_then(|t| anim_tag(&self.eng.sound_info(&vanilla, &ch), t)).map(|u| u.to_string()).unwrap_or_default() } else { String::new() };
        Ok(V::obj_of(vec![("ok", V::Bool(ok)), ("out", V::s(&out)), ("name", V::s(&base(&out))), ("animTag", V::s(&at))]))
    }

    fn mvptable(&mut self, a: &V) -> Res<V> {
        let (out, dir) = (req(a, "out")?, req(a, "mvpDir")?); let recs_v = a.get("records").ok_or("KeyError: 'records'")?.arr().to_vec();
        let mut lines: Vec<String> = vec![]; let mut n = 0;
        let pick = |f: &dyn Fn(&V) -> bool| -> Vec<Record> { recs_v.iter().filter(|r| f(r)).map(record).collect() };
        let mv = pick(&|r| r.get("mvp").map_or(true, |x| x.truthy())); let bg = pick(&|r| truthy(r, "bg")); let vo = pick(&|r| truthy(r, "voice") || truthy(r, "look")); let pt = pick(&|r| truthy(r, "portrait"));
        let mut log = |m: &str| lines.push(m.to_string());
        if !mv.is_empty() { n += tables::build_mvp_table(&out, &dir, &mv, &mut log)?; }
        if !bg.is_empty() { n += tables::build_skin_table(&out, &dir, &bg, &mut log)?; }
        if !vo.is_empty() { n += tables::build_voice_table(&out, &dir, &vo, &mut log)?; }
        if !vo.is_empty() { let van = a.get("vanilla").and_then(|x| x.str()).unwrap_or(""); if !van.is_empty() { n += tables::build_anim_files(&out, &dir, van, &vo, &mut log)?; } }
        if !pt.is_empty() { n += tables::build_item_table(&out, &dir, &pt, &mut log)?; n += tables::build_hero_table(&out, &dir, &pt, &mut log)?; }
        Ok(V::obj_of(vec![("ok", V::Bool(n > 0)), ("edits", V::Int(n as i64)), ("log", V::strs(&lines))]))
    }

    /// run one protocol line; every output line (log events and the final reply) goes to `send`
    pub fn serve_line(&mut self, line: &str, send: &mut dyn FnMut(&str)) {
        let Ok(req) = json::parse(line.trim()) else { return };
        let id = req.get("id").cloned().unwrap_or(V::Null); let cmd = s_of(&req, "cmd"); let args = req.get("args").filter(|x| x.truthy()).cloned().unwrap_or(V::Obj(vec![]));
        let res = { let mut emit = |l: &str| send(&V::obj_of(vec![("id", id.clone()), ("event", V::s("log")), ("line", V::s(l))]).dump()); self.handle(&cmd, &args, &mut emit) };
        send(&match res { Ok(r) => V::obj_of(vec![("id", id), ("ok", V::Bool(true)), ("result", r)]), Err(e) => V::obj_of(vec![("id", id), ("ok", V::Bool(false)), ("error", V::s(&e))]) }.dump());
    }
}
