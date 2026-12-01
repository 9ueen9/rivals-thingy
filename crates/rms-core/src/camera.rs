//! Camera-offset curves of animation montages and sequences (CameraLocation/RotationOffset X/Y/Z):
//! find them, tell a shake from a camera move, zero them, or - for sequences, whose curves are compressed - rename them.
use crate::uasset::{self, Rd};

const KEY: i64 = 27;   // FRichCurveKey as stored in a montage: 3 flag bytes + 6 floats

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key { pub t: f64, pub v: f64 }

/// Name of one of the six camera-offset curves: `...Camera(Location|Rotation)Offset[XYZ]`.
pub fn is_camera_name(s: &str) -> bool {
    let b = s.as_bytes();
    if !matches!(b.last(), Some(b'X' | b'Y' | b'Z')) { return false; }
    let stem = &s[..s.len() - 1];
    stem.ends_with("CameraLocationOffset") || stem.ends_with("CameraRotationOffset")
}

/// A curve that holds a big offset for a good part of its length is a camera MOVE (an ultimate pulling the camera back), not a shake.
pub fn is_hold(keys: &[Key]) -> bool {
    if keys.len() < 3 { return false; }
    let span = keys[keys.len() - 1].t - keys[0].t; if !(span >= 1.5) { return false; }
    let (mut peak, mut sign) = (0.0f64, 1.0f64);
    for k in keys { if k.v.abs() > peak { peak = k.v.abs(); sign = if k.v < 0.0 { -1.0 } else { 1.0 }; } }
    if peak < 20.0 { return false; }
    let hi = |k: &Key| sign * k.v >= peak / 2.0; let mut held = 0.0;
    for i in 1..keys.len() { if hi(&keys[i - 1]) && hi(&keys[i]) { held += keys[i].t - keys[i - 1].t; } }
    held >= span / 2.0
}

/// A smooth swing of 1.1 s or more, big peak, at most two sign changes: a camera move rather than a shake.
pub fn is_move(keys: &[Key]) -> bool {
    if keys.len() < 3 { return false; }
    let span = keys[keys.len() - 1].t - keys[0].t; if !(span >= 1.1) { return false; }
    let (mut peak, mut cross, mut prev) = (0.0f64, 0, 0i32);
    for k in keys {
        peak = peak.max(k.v.abs());
        let sg = if k.v > 0.0 { 1 } else if k.v < 0.0 { -1 } else { 0 };
        if sg != 0 && prev != 0 && sg != prev { cross += 1; }
        if sg != 0 { prev = sg; }
    }
    peak >= 40.0 && cross <= 2
}

#[derive(Debug, Clone)]
pub struct CurveInfo { pub name: String, pub keys: usize, pub peak: f64, pub span: f64, pub shape: &'static str }

#[derive(Debug, Default)]
pub struct Zeroed {
    pub buf: Vec<u8>,
    pub curves: Vec<(String, usize)>,
    pub skipped: Vec<String>,
    pub kept: Vec<String>,
    pub changed: usize,
    pub offsets: Vec<usize>,
    pub info: Vec<CurveInfo>,
}

fn find(hay: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() || pat.len() > hay.len() { return None; }
    hay[from..].windows(pat.len()).position(|w| w == pat).map(|i| i + from)
}

/// Sets every value of the six camera-offset curves of a montage to zero (`keep_moves`: leave camera moves as the game has them).
pub fn zero_camera_curves(uasset: &[u8], uexp: &[u8], keep_moves: bool) -> Result<Zeroed, String> {
    let h = uasset::parse(uasset)?; let mut z = Zeroed { buf: uexp.to_vec(), ..Default::default() };
    let len = uexp.len() as i64;
    let spans: Vec<(i64, i64)> = h.exports.iter().map(|e| (e.off - h.hdrsize as i64, e.off - h.hdrsize as i64 + e.size)).filter(|s| s.0 >= 0 && s.1 <= len && s.1 > s.0).collect();
    let rd = Rd(uexp);
    for (idx, nm) in h.names.iter().enumerate() {
        if !is_camera_name(nm) { continue; }
        let mut pat = [0u8; 8]; pat[..4].copy_from_slice(&(idx as i32).to_le_bytes());
        let (mut from, mut hit, mut used) = (0usize, false, false);
        while let Some(p) = find(uexp, &pat, from) {
            from = p + 1; used = true;
            if p < 12 || uexp[p - 2] != 4 || uexp[p - 1] != 4 { continue; }
            let pi = p as i64;
            let Some(ex) = spans.iter().find(|s| pi >= s.0 && pi < s.1) else { continue };   // a record lies wholly inside ONE export
            let mut best: i64 = -1;
            for c in 0..2000i64 {
                let q = pi - 6 - KEY * c - 4; if q < ex.0 { break; }
                if rd.i32(q as usize)? as i64 != c { continue; }
                let mut ok = true; let mut k = 0;
                while k < c && ok { let o = (q + 4 + KEY * k) as usize; ok = uexp[o] <= 3 && uexp[o + 1] <= 4 && uexp[o + 2] <= 3; k += 1; }
                if ok { best = c; }
            }
            if best < 0 { continue; }
            let q = pi - 6 - KEY * best - 4;
            let mut ks = Vec::with_capacity(best as usize);
            for k in 0..best { let o = (q + 4 + KEY * k) as usize; ks.push(Key { t: rd.f32(o + 3)? as f64, v: rd.f32(o + 7)? as f64 }); }
            let shape = if is_hold(&ks) { "hold" } else if is_move(&ks) { "move" } else { "shake" };
            z.info.push(CurveInfo { name: nm.clone(), keys: best as usize, peak: ks.iter().fold(0.0, |m, k| m.max(k.v.abs())), span: if best > 1 { ks[ks.len() - 1].t - ks[0].t } else { 0.0 }, shape });
            if is_hold(&ks) || (keep_moves && is_move(&ks)) { z.kept.push(nm.clone()); hit = true; continue; }
            for k in 0..best { for f in 0..6 { zero(&mut z, (q + 4 + KEY * k + 3 + 4 * f) as usize); } }
            zero(&mut z, p - 6); z.curves.push((nm.clone(), best as usize)); hit = true;
        }
        if !hit && used { z.skipped.push(nm.clone()); }   // a name nothing refers to (another skin's curve) is not a curve to miss
    }
    Ok(z)
}
fn zero(z: &mut Zeroed, o: usize) {
    z.offsets.push(o);
    let w = u32::from_le_bytes(z.buf[o..o + 4].try_into().unwrap());
    if w != 0 && w != 0x8000_0000 { z.buf[o..o + 4].copy_from_slice(&0u32.to_le_bytes()); z.changed += 1; }
}

/// An animation SEQUENCE keeps its curves compressed. The camera reads them by NAME, so the six names are renamed in the name table
/// (same length, last letter X/Y/Z -> U/V/W): the game finds none and the camera gets no offset. -> (new bytes, old names)
pub fn rename_camera_curves(uasset: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut b = uasset.to_vec(); let r = Rd(uasset);
    let (count, off) = uasset::name_table(&r)?; let mut renamed = Vec::new(); let mut q = off;
    for _ in 0..count {
        let n = r.i32(q)?;
        if n <= 0 { let len = if n < 0 { (-(n as i64)) as usize } else { 0 }; q += 4 + len * 2 + 4; continue; }
        let n = n as usize; let raw = r.bytes(q + 4, n)?; let s: String = raw[..n - 1].iter().map(|&c| c as char).collect();
        if is_camera_name(&s) {
            b[q + 4 + n - 2] = match s.as_bytes()[s.len() - 1] { b'X' => b'U', b'Y' => b'V', _ => b'W' }; renamed.push(s);
        }
        q += 4 + n + 4;
    }
    Ok((b, renamed))
}

#[derive(Debug)]
pub struct Curve { pub label: String, pub keys: usize, pub peak: f64, pub span: f64, pub shape: &'static str }
#[derive(Debug)]
pub struct Inspection { pub kind: &'static str, pub curves: Vec<Curve>, pub names: Vec<String> }

fn label(n: &str) -> String {
    let mut s = n; if let Some(rest) = s.strip_prefix("__skin") { let d = rest.trim_start_matches(|c: char| c.is_ascii_digit()); if d.len() < rest.len() && d.starts_with('_') { s = &d[1..]; } }
    let s = s.strip_prefix("Camera").unwrap_or(s);
    for kind in ["Location", "Rotation"] { if let Some(a) = s.strip_prefix(kind).and_then(|x| x.strip_prefix("Offset")) { if a.len() == 1 && matches!(a, "X" | "Y" | "Z") { return format!("{kind} {a}"); } } }
    s.to_string()
}
/// The default skin's curves (the other skins' are the same, per skin).
fn mine(n: &str) -> bool {
    let skin = n.strip_prefix("__skin").map(|r| { let d = r.trim_start_matches(|c: char| c.is_ascii_digit()); (r.len() - d.len(), d.starts_with('_'), &r[..r.len() - d.len()]) });
    match skin { Some((digits, true, num)) if digits > 0 => num == "1", _ => true }
}
/// Read-only look at a camera file: a montage keeps readable keys; a sequence keeps them compressed, so only the curve NAMES can be listed.
pub fn inspect_camera_curves(uasset: &[u8], uexp: &[u8]) -> Result<Inspection, String> {
    let z = zero_camera_curves(uasset, uexp, false)?;
    let curves: Vec<Curve> = z.info.iter().filter(|c| mine(&c.name)).map(|c| Curve { label: label(&c.name), keys: c.keys, peak: c.peak, span: c.span, shape: c.shape }).collect();
    if !curves.is_empty() { return Ok(Inspection { kind: "montage", curves, names: vec![] }); }
    let names: Vec<String> = uasset::parse(uasset)?.names.iter().filter(|n| is_camera_name(n) && mine(n)).map(|n| label(n)).collect();
    Ok(Inspection { kind: if names.is_empty() { "none" } else { "sequence" }, curves: vec![], names })
}
