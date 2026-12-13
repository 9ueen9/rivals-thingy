//! Package (.uasset/.uexp) reading and rewriting used by Skin Swap: the port of the first half of engine/mrswap.py.
//! Everything keeps the .uasset header size identical (zero padded) so the .uexp and all export offsets stay valid.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub type Log<'a> = &'a mut dyn FnMut(&str);
pub type Res<T> = Result<T, String>;

pub fn rd(p: &Path) -> Res<Vec<u8>> { fs::read(p).map_err(|e| format!("{}: {e}", p.display())) }
pub fn wr(p: &Path, d: &[u8]) -> Res<()> { fs::write(p, d).map_err(|e| format!("{}: {e}", p.display())) }
pub fn mkdirs(p: &Path) -> Res<()> { fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display())) }
pub fn cp(a: &Path, b: &Path) -> Res<()> { fs::copy(a, b).map(|_| ()).map_err(|e| format!("{} -> {}: {e}", a.display(), b.display())) }
/// path text with forward slashes
pub fn fwd(p: &Path) -> String { p.to_string_lossy().replace('\\', "/") }
pub fn base(p: &str) -> String { p.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(p).to_string() }
/// `x.uasset` -> `x` (Python `p[:-7]`)
pub fn stem7(p: &str) -> String { p[..p.len() - 7].to_string() }
pub fn with_ext(p: &str, ext: &str) -> PathBuf { PathBuf::from(format!("{}{}", &p[..p.len() - 7], ext)) }

/// os.walk(top-down), directories and files sorted by name: [(dir, files)]
pub fn walk(root: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let mut out = vec![]; fn go(d: &Path, out: &mut Vec<(PathBuf, Vec<String>)>) {
        let mut dirs = vec![]; let mut files = vec![];
        if let Ok(rd) = fs::read_dir(d) { for e in rd.flatten() { let n = e.file_name().to_string_lossy().to_string(); if e.path().is_dir() { dirs.push(n) } else { files.push(n) } } }
        dirs.sort(); files.sort(); out.push((d.to_path_buf(), files)); for n in dirs { go(&d.join(n), out); }
    }
    go(root, &mut out); out
}
/// every file below root (sorted walk order) whose name satisfies `ok`
pub fn files_where(root: &Path, ok: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut v = vec![]; for (d, fs_) in walk(root) { for f in fs_ { if ok(&f) { v.push(d.join(f)); } } } v
}

// ---------------------------------------------------------------- reading
pub fn i32_at(b: &[u8], p: usize) -> Res<i32> { b.get(p..p + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap())).ok_or_else(|| format!("read past end at {p}")) }
pub fn u32_at(b: &[u8], p: usize) -> Res<u32> { Ok(i32_at(b, p)? as u32) }
pub fn i64_at(b: &[u8], p: usize) -> Res<i64> { b.get(p..p + 8).map(|x| i64::from_le_bytes(x.try_into().unwrap())).ok_or_else(|| format!("read past end at {p}")) }
pub fn put_i32(b: &mut [u8], p: usize, v: i32) { b[p..p + 4].copy_from_slice(&v.to_le_bytes()); }
pub fn put_i64(b: &mut [u8], p: usize, v: i64) { b[p..p + 8].copy_from_slice(&v.to_le_bytes()); }
pub fn put_u16(b: &mut [u8], p: usize, v: u16) { b[p..p + 2].copy_from_slice(&v.to_le_bytes()); }

/// (text, bytes used) of the FString at `p`
pub fn fstr_at(b: &[u8], p: usize) -> Res<(String, usize)> {
    let n = i32_at(b, p)?;
    if n == 0 { return Ok((String::new(), 4)); }
    if n < 0 {
        let len = (-(n as i64)) as usize * 2; let s = b.get(p + 4..p + 4 + len - 2).ok_or("string past end")?;
        let u: Vec<u16> = s.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Ok((String::from_utf16(&u).map_err(|_| "bad utf-16 name".to_string())?, 4 + len));
    }
    let len = n as usize; let s = b.get(p + 4..p + 4 + len - 1).ok_or("string past end")?;
    Ok((s.iter().map(|&c| c as char).collect(), 4 + len))
}
pub fn fstr_bytes(s: &str) -> Vec<u8> {
    if s.chars().all(|c| (c as u32) < 256) { let mut e: Vec<u8> = s.chars().map(|c| c as u8).collect(); e.push(0); let mut o = (e.len() as i32).to_le_bytes().to_vec(); o.extend(e); o }
    else { let mut e: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(); e.extend([0, 0]); let mut o = (-((e.len() / 2) as i32)).to_le_bytes().to_vec(); o.extend(e); o }
}

#[derive(Debug, Clone)]
pub struct Export { pub cls: i32, pub sup: i32, pub tmpl: i32, pub outer: i32, pub name: (i32, i32), pub size: i64, pub off: i64 }
#[derive(Debug, Clone)]
pub struct Import { pub cn: (i32, i32), pub outer: i32, pub on: (i32, i32) }
#[derive(Debug, Clone)]
pub struct Pkg {
    pub b: Vec<u8>, pub hdrsize: i32, pub pkgname_pos: usize, pub pkgname: String, pub name_pos: usize, pub namecnt: i32, pub nameoff: usize,
    pub soft_pos: usize, pub expcnt: usize, pub expoff: usize, pub impcnt: usize, pub impoff: usize, pub tail: usize, pub namesref: i32,
    pub names: Vec<String>, pub hashes: Vec<[u8; 4]>, pub name_end: usize,
}
impl Pkg {
    pub fn parse_bytes(b: Vec<u8>) -> Res<Pkg> {
        let hdrsize = i32_at(&b, 28)?; let pkgname_pos = 32; let (pkgname, used) = fstr_at(&b, 32)?; let mut p = 32 + used + 4;
        let name_pos = p; let namecnt = i32_at(&b, p)?; let nameoff = i32_at(&b, p + 4)?; p += 8;
        let soft_pos = p; p += 16;
        let expcnt = i32_at(&b, p)?; let expoff = i32_at(&b, p + 4)?; let impcnt = i32_at(&b, p + 8)?; let impoff = i32_at(&b, p + 12)?; p += 16;
        let tail = p + 20; let namesref = i32_at(&b, tail + 100)?;
        let mut q = nameoff as usize; let mut names = vec![]; let mut hashes = vec![];
        for _ in 0..namecnt { let (s, u) = fstr_at(&b, q)?; names.push(s); q += u; hashes.push(b.get(q..q + 4).ok_or("past end")?.try_into().unwrap()); q += 4; }
        Ok(Pkg { b, hdrsize, pkgname_pos, pkgname, name_pos, namecnt, nameoff: nameoff as usize, soft_pos, expcnt: expcnt as usize, expoff: expoff as usize, impcnt: impcnt as usize, impoff: impoff as usize, tail, namesref, names, hashes, name_end: q })
    }
    pub fn parse(path: &Path) -> Res<Pkg> { Pkg::parse_bytes(rd(path)?) }
    pub fn name(&self, i: i32) -> Res<&str> { self.names.get(i as usize).map(|s| s.as_str()).ok_or_else(|| format!("name index {i} out of range")) }
    /// name + `_<n-1>` instance suffix (FName number)
    pub fn nm(&self, t: (i32, i32)) -> Res<String> { Ok(self.name(t.0)?.to_string() + &if t.1 != 0 { format!("_{}", t.1 - 1) } else { String::new() }) }
    pub fn exports(&self) -> Res<Vec<Export>> {
        let mut out = vec![]; let mut p = self.expoff;
        for _ in 0..self.expcnt {
            let b = &self.b;
            out.push(Export { cls: i32_at(b, p)?, sup: i32_at(b, p + 4)?, tmpl: i32_at(b, p + 8)?, outer: i32_at(b, p + 12)?, name: (i32_at(b, p + 16)?, i32_at(b, p + 20)?), size: i64_at(b, p + 28)?, off: i64_at(b, p + 36)? });
            p += 96;
        }
        Ok(out)
    }
    pub fn imports(&self) -> Res<Vec<Import>> {
        let mut out = vec![]; let mut p = self.impoff;
        for _ in 0..self.impcnt { let b = &self.b; out.push(Import { cn: (i32_at(b, p + 8)?, i32_at(b, p + 12)?), outer: i32_at(b, p + 16)?, on: (i32_at(b, p + 20)?, i32_at(b, p + 24)?) }); p += 32; }
        Ok(out)
    }
}

pub fn find(d: &[u8], pat: &[u8], from: usize, to: usize) -> Option<usize> {
    let to = to.min(d.len()); if pat.is_empty() || from > to || to - from < pat.len() { return None; }
    (from..=to - pat.len()).find(|&i| &d[i..i + pat.len()] == pat)
}
pub fn pack3(a: i32, b: i32, c: i32) -> Vec<u8> { let mut v = a.to_le_bytes().to_vec(); v.extend(b.to_le_bytes()); v.extend(c.to_le_bytes()); v }

fn repoint_header(h: &Pkg, hdr: &mut [u8], keep_len: usize, old_cnt: i32, delta: usize) -> Res<()> {
    put_i32(hdr, h.name_pos, keep_len as i32);
    let npos = h.tail + 100; let mut p = h.soft_pos;
    while p + 4 <= h.nameoff {
        let v = i32_at(hdr, p)?;
        if p == npos && v == old_cnt { put_i32(hdr, p, keep_len as i32); }
        else if p != npos && (h.name_end as i64) <= v as i64 && (v as i64) < h.hdrsize as i64 { put_i32(hdr, p, (v as i64 - delta as i64) as i32); }
        p += 4;
    }
    Ok(())
}
fn remap_body(h: &Pkg, body: &mut [u8], remap: &[usize]) -> Res<()> {
    for i in 0..h.impcnt { let o = h.impoff - h.name_end + i * 32; for fo in [0usize, 8, 20] { let idx = i32_at(body, o + fo)?; let num = i32_at(body, o + fo + 4)?; put_i32(body, o + fo, *remap.get(idx as usize).ok_or("name index out of range")? as i32); put_i32(body, o + fo + 4, num); } }
    for i in 0..h.expcnt { let o = h.expoff - h.name_end + i * 96; let idx = i32_at(body, o + 16)?; put_i32(body, o + 16, *remap.get(idx as usize).ok_or("name index out of range")? as i32); }
    Ok(())
}

/// New .uasset bytes with every name-table entry passed through `name_fn` (`pkg_fn` for the package name; default the same), or None if nothing changed.
pub fn rewrite_asset(src: &str, name_fn: &dyn Fn(&str) -> String, pkg_fn: Option<&dyn Fn(&str) -> String>, log: Log) -> Res<Option<Vec<u8>>> {
    let h = Pkg::parse(Path::new(src))?;
    let old = h.names.clone(); let new: Vec<String> = old.iter().map(|n| name_fn(n)).collect();
    let pkg = match pkg_fn { Some(f) => f(&h.pkgname), None => name_fn(&h.pkgname) };
    if new == old && pkg == h.pkgname { return Ok(None); }
    let (old_cnt, old_end, old_hdr) = (h.namecnt, h.name_end, h.hdrsize as usize);
    let newset: HashSet<&String> = new.iter().collect(); let mut pos: HashMap<String, usize> = HashMap::new(); let mut fin: Vec<(String, [u8; 4])> = vec![]; let mut remap = vec![]; let mut tombs: Vec<usize> = vec![];
    for (i, n) in new.iter().enumerate() {
        if !pos.contains_key(n) { pos.insert(n.clone(), fin.len()); fin.push((n.clone(), h.hashes[i])); remap.push(pos[n]); }
        else if (i as i64) >= h.namesref as i64 { remap.push(pos[n]); }
        else { let mut t = old[i].clone(); while newset.contains(&t) || pos.contains_key(&t) { t.push('_'); } fin.push((t, h.hashes[i])); remap.push(pos[n]); tombs.push(i); }
    }
    for i in 0..(h.namesref.max(0) as usize).min(remap.len()) { if !tombs.contains(&i) && remap[i] != i { return Err(format!("AssertionError: export-data names moved: {src}")); } }
    if !tombs.is_empty() {
        let u = rd(&with_ext(src, ".uexp"))?; let mut hits = 0; let tset: HashSet<i32> = tombs.iter().map(|&t| t as i32).collect();
        for e in h.exports()? {
            let s = (e.off - old_hdr as i64).max(0) as usize; let en = ((e.off - old_hdr as i64 + e.size).max(0) as usize).min(u.len()); let d = &u[s.min(en)..en];
            if d.len() >= 4 { for o in 0..d.len() - 3 { if tset.contains(&i32::from_le_bytes(d[o..o + 4].try_into().unwrap())) { hits += 1; } } }
        }
        if hits > 0 { log(&format!("     note: {} - {} number(s) in the export data equal a merged name index; these are normally object references, not names", base(src), hits)); }
    }
    let mut nb = vec![]; for (t, hs) in &fin { nb.extend(fstr_bytes(t)); nb.extend(hs); }
    let d0 = (old_end - h.nameoff) as i64 - nb.len() as i64; if d0 < 0 { return Err("AssertionError".into()); } let delta = d0 as usize;
    let mut hdr = h.b[..h.nameoff].to_vec(); let (a, c) = (fstr_bytes(&h.pkgname), fstr_bytes(&pkg)); if a.len() != c.len() { return Err("AssertionError: package name length changed".into()); }
    hdr[h.pkgname_pos..h.pkgname_pos + c.len()].copy_from_slice(&c);
    repoint_header(&h, &mut hdr, fin.len(), old_cnt, delta)?;
    let mut body = h.b[old_end..old_hdr].to_vec(); remap_body(&h, &mut body, &remap)?;
    let mut out = hdr; out.extend(nb); out.extend(body); out.extend(vec![0u8; delta]);
    if out.len() != old_hdr { return Err("AssertionError".into()); }
    Ok(Some(out))
}

/// Like `rewrite_asset`, for a package held in memory, and the package name may get SHORTER (the header keeps its size, zero padded; the offsets after the
/// package name move). Used by the weapon-cue copy, which writes a cue under another skin's folder. Errors when the new header would not fit.
pub fn rewrite_bytes(b: &[u8], name_fn: &dyn Fn(&str) -> String, pkg_fn: Option<&dyn Fn(&str) -> String>) -> Res<Option<Vec<u8>>> {
    let h = Pkg::parse_bytes(b.to_vec())?;
    let old = h.names.clone(); let new: Vec<String> = old.iter().map(|n| name_fn(n)).collect();
    let pkg = match pkg_fn { Some(f) => f(&h.pkgname), None => name_fn(&h.pkgname) };
    if new == old && pkg == h.pkgname { return Ok(None); }
    let (old_cnt, old_end, old_hdr) = (h.namecnt, h.name_end, h.hdrsize as usize);
    let newset: HashSet<&String> = new.iter().collect(); let mut pos: HashMap<String, usize> = HashMap::new(); let mut fin: Vec<(String, [u8; 4])> = vec![]; let mut remap: Vec<usize> = vec![]; let mut tombs: Vec<usize> = vec![];
    for (i, n) in new.iter().enumerate() {
        if !pos.contains_key(n) { pos.insert(n.clone(), fin.len()); fin.push((n.clone(), h.hashes[i])); remap.push(pos[n]); }
        else if (i as i64) >= h.namesref as i64 { remap.push(pos[n]); }
        else { let mut t = old[i].clone(); while newset.contains(&t) || pos.contains_key(&t) { t.push('_'); } fin.push((t, h.hashes[i])); remap.push(pos[n]); tombs.push(i); }
    }
    for i in 0..(h.namesref.max(0) as usize).min(remap.len()) { if !tombs.contains(&i) && remap[i] != i { return Err("export-data names moved".into()); } }
    let mut nb = vec![]; for (t, hs) in &fin { nb.extend(fstr_bytes(t)); nb.extend(hs); }
    let (a, c) = (fstr_bytes(&h.pkgname), fstr_bytes(&pkg)); let shift = c.len() as i64 - a.len() as i64;
    let name_off_new = h.nameoff as i64 + shift; let delta_names = (old_end - h.nameoff) as i64 - nb.len() as i64;
    let mut hdr = h.b[..h.pkgname_pos].to_vec(); hdr.extend(&c); hdr.extend(&h.b[h.pkgname_pos + a.len()..h.nameoff]);
    let sh = |p: usize| (p as i64 + shift) as usize;
    put_i32(&mut hdr, sh(h.name_pos), fin.len() as i32); put_i32(&mut hdr, sh(h.name_pos) + 4, name_off_new as i32);
    let npos = sh(h.tail + 100); let mut p = sh(h.soft_pos);
    while p + 4 <= name_off_new as usize {
        let v = i32_at(&hdr, p)?;
        if p == npos && v == old_cnt { put_i32(&mut hdr, p, fin.len() as i32); }
        else if p != npos && (old_end as i64) <= v as i64 && (v as i64) < old_hdr as i64 { put_i32(&mut hdr, p, (v as i64 + shift - delta_names) as i32); }
        p += 4;
    }
    let mut body = h.b[old_end..old_hdr].to_vec(); remap_body(&h, &mut body, &remap)?;
    let used = hdr.len() + nb.len() + body.len();
    if used > old_hdr { return Err("the new header does not fit".into()); }
    let mut out = hdr; out.extend(nb); out.extend(body); out.extend(vec![0u8; old_hdr - used]);
    Ok(Some(out))
}
