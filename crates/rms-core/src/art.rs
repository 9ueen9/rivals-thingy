//! Pictures read from the game for the hero lists: hero portraits, small ability icons and skin pictures. The textures are extracted with rivals-cli, decoded here
//! (BC7, BC1/BC3/BC4/BC5, plain 8 bit), scaled down and kept as small PNGs in json files in the data folder (same files and formats as lib/portraits.js,
//! lib/abilityicons.js and lib/skinart.js). Channels: portraits:get, abicons:get, skin:art.
use crate::b64;
use crate::extract as x;
use crate::ipc::App;
use crate::json::{self, V};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// ---------------------------------------------------------------------------------------------------- BC7 tables (from tex.js)
const PART2: [u32; 64] = [52428, 34952, 61166, 60616, 51328, 65260, 65224, 60544, 51200, 65516, 65152, 59392, 65512, 65280, 65520, 61440, 63248, 142, 28928, 2254, 140, 29456, 12544, 36046, 2188, 12560, 26214, 13932, 6120, 4080, 29070, 14748, 43690, 61680, 23130, 13260, 15420, 21930, 38550, 42330, 29646, 5064, 12876, 15324, 27030, 49980, 39270, 1632, 626, 1252, 20032, 10016, 51510, 37740, 14790, 25500, 37686, 40134, 33150, 59160, 52464, 4044, 30532, 60962];
const PART3: [u32; 64] = [2858963024, 1784303680, 1515864576, 1414570152, 2779054080, 2694860880, 1431675040, 1515868240, 2857697280, 2857719040, 2863289600, 2425393296, 2492765332, 2762253476, 2846200912, 705315408, 2777960512, 172118100, 2779096320, 1436590240, 2829603924, 1785348160, 2762231808, 437912832, 5285028, 2862977168, 342452500, 1768494080, 2693105056, 2860651540, 1352967248, 1784283648, 2846195712, 1351655592, 2829094992, 606348324, 11162880, 613566756, 608801316, 1352993360, 1342874960, 2863285316, 1717960704, 2778768800, 1352683680, 1764256040, 1152035396, 1717986816, 2856600644, 1420317864, 2508232064, 2526451200, 2824098984, 2157286784, 2853442580, 2526412800, 2863272980, 2689618080, 2695210400, 2516582400, 1082146944, 2846402984, 2863311428, 709513812];
const ANCHOR2: [usize; 64] = [15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15];
const ANCHOR3_1: [usize; 64] = [3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3];
const ANCHOR3_2: [usize; 64] = [15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8];

const W2: [i32; 4] = [0, 21, 43, 64];
const W3: [i32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const W4: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
/// ns subsets, pb partition bits, rb rotation bits, isb index-select bit, cb color bits, ab alpha bits, ep unique p-bits, sp shared p-bit, ib index bits, ib2 second index bits
struct Mode { ns: usize, pb: u32, rb: u32, isb: u32, cb: u32, ab: u32, ep: bool, sp: bool, ib: u32, ib2: u32 }
const fn md(ns: usize, pb: u32, rb: u32, isb: u32, cb: u32, ab: u32, ep: bool, sp: bool, ib: u32, ib2: u32) -> Mode { Mode { ns, pb, rb, isb, cb, ab, ep, sp, ib, ib2 } }
const MODES: [Mode; 8] = [md(3, 4, 0, 0, 4, 0, true, false, 3, 0), md(2, 6, 0, 0, 6, 0, false, true, 3, 0), md(3, 6, 0, 0, 5, 0, false, false, 2, 0), md(2, 6, 0, 0, 7, 0, true, false, 2, 0),
    md(1, 0, 2, 1, 5, 6, false, false, 2, 3), md(1, 0, 2, 0, 7, 8, false, false, 2, 2), md(1, 0, 0, 0, 7, 7, true, false, 4, 0), md(2, 6, 0, 0, 5, 5, true, false, 2, 0)];

struct Bits<'a> { b: &'a [u8], o: usize, pos: usize }
impl Bits<'_> { fn get(&mut self, n: u32) -> u32 { let mut v = 0u32; for i in 0..n { v |= (((self.b[self.o + (self.pos >> 3)] >> (self.pos & 7)) & 1) as u32) << i; self.pos += 1; } v } }
fn expand(v: i32, bits: u32) -> i32 { if bits >= 8 { v } else { (v << (8 - bits)) | (v >> (2 * bits - 8)) } }
fn lerp(a: i32, b: i32, w: i32) -> i32 { ((64 - w) * a + w * b + 32) >> 6 }

fn bc7_block(b: &[u8], o: usize, out: &mut [u8; 64]) -> Result<(), String> {
    let mut mode = 0usize; let f = b[o]; while mode < 8 && (f >> mode) & 1 == 0 { mode += 1; }
    if mode >= 8 { return Err(format!("Unsupported BC7 mode {mode}")); }
    let m = &MODES[mode]; let mut r = Bits { b, o, pos: 0 }; r.get(mode as u32 + 1);
    let part = if m.pb > 0 { r.get(m.pb) as usize } else { 0 }; let rot = if m.rb > 0 { r.get(m.rb) as usize } else { 0 }; let isel = if m.isb > 0 { r.get(1) } else { 0 };
    let ne = m.ns * 2; let mut ep = vec![[0i32, 0, 0, 255]; ne];
    for c in 0..3 { for i in 0..ne { ep[i][c] = r.get(m.cb) as i32; } }
    if m.ab > 0 { for i in 0..ne { ep[i][3] = r.get(m.ab) as i32; } }
    let mut pbits: Vec<i32> = vec![];
    if m.ep { for _ in 0..ne { pbits.push(r.get(1) as i32); } } else if m.sp { for _ in 0..m.ns { let p = r.get(1) as i32; pbits.push(p); pbits.push(p); } }
    let has_p = !pbits.is_empty();
    for i in 0..ne { for c in 0..4 { let mut bits = if c < 3 { m.cb } else { m.ab }; if bits == 0 { continue; } let mut v = ep[i][c]; if has_p { v = (v << 1) | pbits[i]; bits += 1; } ep[i][c] = expand(v, bits); } }
    let subset = |i: usize| -> usize { if m.ns == 2 { ((PART2[part] >> i) & 1) as usize } else if m.ns == 3 { ((PART3[part] >> (2 * i)) & 3) as usize } else { 0 } };
    let is_anchor = |i: usize| i == 0 || (m.ns == 2 && i == ANCHOR2[part] && subset(i) == 1) || (m.ns == 3 && ((i == ANCHOR3_1[part] && subset(i) == 1) || (i == ANCHOR3_2[part] && subset(i) == 2)));
    let mut idx1 = [0usize; 16]; let mut idx2 = [0usize; 16];
    for i in 0..16 { idx1[i] = r.get(m.ib - if is_anchor(i) { 1 } else { 0 }) as usize; }
    if m.ib2 > 0 { for i in 0..16 { idx2[i] = r.get(m.ib2 - if i == 0 { 1 } else { 0 }) as usize; } }
    let wt = |bits: u32, i: usize| -> i32 { match bits { 2 => W2[i], 3 => W3[i], _ => W4[i] } };
    for i in 0..16 {
        let s = subset(i); let (e0, e1) = (ep[s * 2], ep[s * 2 + 1]);
        let (mut ci, mut ai, mut cbits, mut abits) = (idx1[i], idx1[i], m.ib, m.ib);
        if m.ib2 > 0 { if isel == 1 { ci = idx2[i]; cbits = m.ib2; ai = idx1[i]; abits = m.ib; } else { ci = idx1[i]; cbits = m.ib; ai = idx2[i]; abits = m.ib2; } }
        let mut px = [lerp(e0[0], e1[0], wt(cbits, ci)), lerp(e0[1], e1[1], wt(cbits, ci)), lerp(e0[2], e1[2], wt(cbits, ci)), if m.ab > 0 { lerp(e0[3], e1[3], wt(abits, ai)) } else { 255 }];
        if rot > 0 { px.swap(3, rot - 1); }
        for c in 0..4 { out[i * 4 + c] = px[c] as u8; }
    }
    Ok(())
}
/// RGBA of the padded size (((w+3)/4)*4 wide)
pub fn bc7_decode(bytes: &[u8], off: usize, w: usize, h: usize) -> Result<Vec<u8>, String> {
    let (bw, bh) = ((w + 3) >> 2, (h + 3) >> 2); let ww = bw * 4; let mut img = vec![0u8; ww * bh * 16]; let mut blk = [0u8; 64];
    for by in 0..bh { for bx in 0..bw {
        bc7_block(bytes, off + (by * bw + bx) * 16, &mut blk)?;
        for y in 0..4 { let d = ((by * 4 + y) * ww + bx * 4) * 4; img[d..d + 16].copy_from_slice(&blk[y * 16..y * 16 + 16]); }
    } }
    Ok(img)
}

// ---------------------------------------------------------------------------------------------------- the other block formats
fn block_size(pf: &str) -> usize { match pf { "PF_DXT1" | "PF_BC4" => 8, "PF_DXT5" | "PF_BC5" => 16, _ => 0 } }
fn alpha_block(b: &[u8], o: usize, out: &mut [u8; 16]) {
    let (a0, a1) = (b[o] as i32, b[o + 1] as i32); let mut pal = vec![a0, a1];
    if a0 > a1 { for i in 1..=6 { pal.push(((7 - i) * a0 + i * a1) / 7); } } else { for i in 1..=4 { pal.push(((5 - i) * a0 + i * a1) / 5); } pal.push(0); pal.push(255); }
    let mut bits = 0u64; for i in 0..6 { bits |= (b[o + 2 + i] as u64) << (8 * i); }
    for i in 0..16 { out[i] = pal[((bits >> (3 * i)) & 7) as usize] as u8; }
}
fn color_block(b: &[u8], o: usize, px: &mut [u8], bw: usize, x0: usize, y0: usize, opaque: bool) {
    let c0 = b[o] as i32 | (b[o + 1] as i32) << 8; let c1 = b[o + 2] as i32 | (b[o + 3] as i32) << 8;
    let rgb = |c: i32| [((c >> 11) & 31) * 255 / 31, ((c >> 5) & 63) * 255 / 63, (c & 31) * 255 / 31];
    let (p0, p1) = (rgb(c0), rgb(c1)); let mut pal = [p0, p1, [0; 3], [0; 3]];
    if c0 > c1 || opaque { for i in 0..3 { pal[2][i] = (2 * p0[i] + p1[i]) / 3; pal[3][i] = (p0[i] + 2 * p1[i]) / 3; } } else { for i in 0..3 { pal[2][i] = (p0[i] + p1[i]) / 2; } }
    let idx = b[o + 4] as u32 | (b[o + 5] as u32) << 8 | (b[o + 6] as u32) << 16 | (b[o + 7] as u32) << 24;
    for i in 0..16 { let k = ((idx >> (2 * i)) & 3) as usize; let c = pal[k]; let q = ((y0 + (i >> 2)) * bw + x0 + (i & 3)) * 4;
        px[q] = c[0] as u8; px[q + 1] = c[1] as u8; px[q + 2] = c[2] as u8; px[q + 3] = if !opaque && c0 <= c1 && k == 3 { 0 } else { 255 }; }
}
fn decode_blocks(pf: &str, buf: &[u8], off: usize, w: usize, h: usize) -> Vec<u8> {
    let (bw, bh) = ((w + 3) & !3, (h + 3) & !3); let mut px = vec![0u8; bw * bh * 4]; let size = block_size(pf); let (mut a, mut g) = ([0u8; 16], [0u8; 16]); let mut o = off;
    let mut by = 0; while by < bh { let mut bx = 0; while bx < bw {
        if pf == "PF_DXT1" { color_block(buf, o, &mut px, bw, bx, by, false); }
        else if pf == "PF_DXT5" { alpha_block(buf, o, &mut a); color_block(buf, o + 8, &mut px, bw, bx, by, true); for i in 0..16 { px[((by + (i >> 2)) * bw + bx + (i & 3)) * 4 + 3] = a[i]; } }
        else { alpha_block(buf, o, &mut a); if pf == "PF_BC5" { alpha_block(buf, o + 8, &mut g); } for i in 0..16 { let q = ((by + (i >> 2)) * bw + bx + (i & 3)) * 4; px[q] = 255; px[q + 1] = 255; px[q + 2] = 255; px[q + 3] = a[i]; } }
        o += size; bx += 4; } by += 4; }
    px
}

// ---------------------------------------------------------------------------------------------------- PNG and scaling
fn crc32(b: &[u8]) -> u32 { let mut c = 0xffff_ffffu32; for &x in b { c ^= x as u32; for _ in 0..8 { c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } } !c }
fn adler32(b: &[u8]) -> u32 { let (mut a, mut s) = (1u32, 0u32); for &x in b { a = (a + x as u32) % 65521; s = (s + a) % 65521; } (s << 16) | a }
fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) { out.extend_from_slice(&(data.len() as u32).to_be_bytes()); let mut td = ty.to_vec(); td.extend_from_slice(data); out.extend_from_slice(&td); out.extend_from_slice(&crc32(&td).to_be_bytes()); }
/// RGBA (w*h*4) -> PNG; the pixel data is stored, not compressed (the pictures are small)
pub fn png(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 4 + 1) * h); for y in 0..h { raw.push(0); raw.extend_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]); }
    let mut z = vec![0x78u8, 0x01]; let n = raw.len(); let mut i = 0;
    loop { let len = (n - i).min(65535); let last = i + len >= n; z.push(last as u8); z.extend_from_slice(&(len as u16).to_le_bytes()); z.extend_from_slice(&(!(len as u16)).to_le_bytes()); z.extend_from_slice(&raw[i..i + len]); i += len; if last { break; } }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = vec![137u8, 80, 78, 71, 13, 10, 26, 10]; let mut ihdr = vec![]; ihdr.extend_from_slice(&(w as u32).to_be_bytes()); ihdr.extend_from_slice(&(h as u32).to_be_bytes()); ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr); chunk(&mut out, b"IDAT", &z); chunk(&mut out, b"IEND", &[]); out
}
/// box-filter scale of an RGBA image (alpha weighted, so transparent edges do not darken); stride = pixels per source row
pub fn scale(src: &[u8], sw: usize, sh: usize, stride: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh * 4]; let rnd = |v: f64| (v + 0.5).floor() as u8;
    for y in 0..dh { for x in 0..dw {
        let x0 = x * sw / dw; let x1 = (x0 + 1).max((x + 1) * sw / dw); let y0 = y * sh / dh; let y1 = (y0 + 1).max((y + 1) * sh / dh);
        let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for yy in y0..y1 { for xx in x0..x1 { let i = (yy * stride + xx) * 4; let al = src[i + 3] as u64; r += src[i] as u64 * al; g += src[i + 1] as u64 * al; b += src[i + 2] as u64 * al; a += al; n += 1; } }
        let o = (y * dw + x) * 4; if a > 0 { out[o] = rnd(r as f64 / a as f64); out[o + 1] = rnd(g as f64 / a as f64); out[o + 2] = rnd(b as f64 / a as f64); } out[o + 3] = rnd(a as f64 / n as f64);
    } }
    out
}

/// one extracted texture (.uexp, and the .ubulk next to it for streamed ones) -> (png, w, h) or why not. bx: fit inside (w, h) keeping the aspect; None: a square of `out` px
pub fn decode_texture(e: &[u8], bulk: Option<&[u8]>, bx: Option<(usize, usize)>, out: usize) -> Result<(Vec<u8>, usize, usize), String> {
    if e.len() < 130 { return Err(format!("file too small ({} bytes)", e.len())); }
    let head = &e[..e.len().min(400)]; let is = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let at = (0..head.len().saturating_sub(3)).find(|&i| &head[i..i + 3] == b"PF_" && head.get(i + 3).map_or(false, |&c| is(c)));
    let at = at.map_or(usize::MAX, |a| a); let pf = if at == usize::MAX || at < 20 { String::new() } else { let s = &e[at..(at + 40).min(e.len())]; s.iter().take_while(|&&c| is(c) || false).map(|&c| c as char).collect::<String>() };
    if pf != "PF_BC7" && block_size(&pf) == 0 && pf != "PF_B8G8R8A8" && pf != "PF_G8" { return Err(format!("pixel format {} is not supported", if pf.is_empty() { "unknown" } else { &pf })); }
    let u32at = |o: usize| u32::from_le_bytes([e[o], e[o + 1], e[o + 2], e[o + 3]]) as usize;
    let (w, h) = (u32at(at - 16), u32at(at - 12)); let first = at + u32at(at - 4) + 12; if w == 0 || h == 0 || w > 2048 || h > 2048 { return Err(format!("odd size {w}x{h}")); }
    let need = if pf == "PF_B8G8R8A8" { w * h * 4 } else if pf == "PF_G8" { w * h } else { ((w + 3) >> 2) * ((h + 3) >> 2) * if block_size(&pf) > 0 { block_size(&pf) } else { 16 } };
    let (buf, off): (&[u8], usize) = if e.len() >= first + need { (e, first) } else if bulk.map_or(false, |b| b.len() >= need) { (bulk.unwrap(), 0) } else {
        return Err(format!("pixel data missing ({w}x{h} needs {need} bytes, uexp has {}{})", e.len().saturating_sub(first), match bulk { Some(b) => format!(", ubulk {}", b.len()), None => ", no ubulk".into() })); };
    let mut stride = ((w + 3) >> 2) * 4;
    let img = if pf == "PF_BC7" { bc7_decode(buf, off, w, h)? } else if block_size(&pf) > 0 { decode_blocks(&pf, buf, off, w, h) } else {
        stride = w; let mut img = vec![0u8; w * h * 4];
        for i in 0..w * h { if pf == "PF_G8" { img[i * 4] = 255; img[i * 4 + 1] = 255; img[i * 4 + 2] = 255; img[i * 4 + 3] = buf[off + i]; } else { img[i * 4] = buf[off + i * 4 + 2]; img[i * 4 + 1] = buf[off + i * 4 + 1]; img[i * 4 + 2] = buf[off + i * 4]; img[i * 4 + 3] = buf[off + i * 4 + 3]; } }
        img };
    if let Some((bw, bh)) = bx { let k = 1f64.min(bw as f64 / w as f64).min(bh as f64 / h as f64); let dw = ((w as f64 * k).round() as usize).max(1); let dh = ((h as f64 * k).round() as usize).max(1); return Ok((png(&scale(&img, w, h, stride, dw, dh), dw, dh), dw, dh)); }
    let side = out.min(w).min(h); Ok((png(&scale(&img, w, h, stride, side, side), side, side), side, side))
}

// ---------------------------------------------------------------------------------------------------- collecting and caching
fn walk(d: &Path, o: &mut Vec<PathBuf>) { let Ok(rd) = fs::read_dir(d) else { return }; for e in rd.flatten() { let p = e.path(); if p.is_dir() { walk(&p, o) } else { o.push(p) } } }
fn read_tex(f: &Path, bx: Option<(usize, usize)>, out: usize) -> Result<Vec<u8>, String> {
    let e = fs::read(f).map_err(|e| format!("error {e}"))?; let bf = f.with_extension("ubulk"); let bulk = fs::read(&bf).ok();
    std::panic::catch_unwind(|| decode_texture(&e, bulk.as_deref(), bx, out)).map_err(|_| "error while decoding".to_string())?.map(|r| r.0)
}
fn data_url(png: &[u8]) -> String { format!("data:image/png;base64,{}", b64::encode(png)) }
fn lower(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default() }
/// `img_squarehead_2<hero 4><form 3>_avatar` (proficiency icons, lowest form first) before `img_squarehead_<hero 4><4>_avatar`
fn portrait_key(name: &str) -> Option<(String, u8, String)> {
    let n = name.strip_prefix("img_squarehead_")?.strip_suffix("_avatar.uexp")?; if !n.bytes().all(|c| c.is_ascii_digit()) { return None; }
    if n.len() == 8 && n.starts_with('2') { Some((n[1..5].to_string(), 0, n[5..].to_string())) } else if n.len() == 8 { Some((n[..4].to_string(), 1, n[4..].to_string())) } else { None }
}
pub fn collect_portraits(dir: &Path) -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    let mut files = vec![]; walk(dir, &mut files); let mut cands: BTreeMap<String, Vec<(u8, String, PathBuf)>> = BTreeMap::new();
    for f in files { if let Some((hero, rank, form)) = portrait_key(&lower(&f)) { cands.entry(hero).or_default().push((rank, form, f)); } }
    let (mut map, mut report) = (BTreeMap::new(), vec![]);
    for (hero, mut list) in cands { list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1))); let mut why = vec![];
        for (_, _, f) in &list { match read_tex(f, None, 64) { Ok(p) => { report.push(format!("{hero}: ok  {}", f.file_name().unwrap().to_string_lossy())); map.insert(hero.clone(), p); break; } Err(w) => why.push(format!("{}: {w}", f.file_name().unwrap().to_string_lossy())) } }
        if !map.contains_key(&hero) { report.push(format!("{hero}: FAILED  {}", why.join(" | "))); } }
    (map, report)
}
/// `icon_<6 digits>[_<name>].uexp`: icon_<id> before icon_<id>_1.. before *_weapon; the team-up icons (MarvelGAS) after the plain ones; Big_AbilityIcon is the hover preview
pub fn collect_abicons(dir: &Path) -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    let mut files = vec![]; walk(dir, &mut files); let (mut cands, mut bigs): (BTreeMap<String, Vec<(u32, String, PathBuf)>>, BTreeMap<String, Vec<(u32, String, PathBuf)>>) = (BTreeMap::new(), BTreeMap::new());
    for f in files { let n = lower(&f); let Some(r) = n.strip_prefix("icon_").and_then(|s| s.strip_suffix(".uexp")) else { continue };
        if r.len() < 6 || !r[..6].bytes().all(|c| c.is_ascii_digit()) { continue; } let (id, rest) = (&r[..6], &r[6..]); let name = if rest.is_empty() { String::new() } else if let Some(x) = rest.strip_prefix('_') { x.to_string() } else { continue };
        let path_s = f.to_string_lossy().replace('\\', "/"); let big = path_s.to_lowercase().contains("/big_abilityicon/"); let gas = path_s.to_lowercase().contains("marvelgas");
        let rank = (if name.is_empty() { 0 } else if name.contains("weapon") { 9 } else { 1 }) + if gas && !big { 20 } else { 0 };
        (if big { &mut bigs } else { &mut cands }).entry(id.to_string()).or_default().push((rank, name, f)); }
    let (mut map, mut report) = (BTreeMap::new(), vec![]);
    for (group, bx, key, label) in [(cands, (96usize, 96usize), "", ""), (bigs, (192, 192), "big:", "big ")] {
        for (id, mut list) in group { list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1))); let mut why = vec![];
            for (_, _, f) in &list { match read_tex(f, Some(bx), 0) { Ok(p) => { map.insert(format!("{key}{id}"), p); break; } Err(w) => why.push(format!("{}: {w}", f.file_name().unwrap().to_string_lossy())) } }
            if !map.contains_key(&format!("{key}{id}")) { report.push(format!("{label}{id}: FAILED {}", why.join(" | "))); } }
    }
    (map, report)
}
/// `item_skin_<7 digits>` (head icon) and `img_skin_<7 digits>` (half body picture)
pub fn collect_skinart(dir: &Path) -> (BTreeMap<String, Vec<u8>>, BTreeMap<String, Vec<u8>>, Vec<String>) {
    let mut files = vec![]; walk(dir, &mut files); let (mut heads, mut shows, mut report) = (BTreeMap::new(), BTreeMap::new(), vec![]);
    for f in files { let n = lower(&f); let Some(r) = n.strip_suffix(".uexp") else { continue };
        let (head, id) = if let Some(i) = r.strip_prefix("item_skin_") { (true, i) } else if let Some(i) = r.strip_prefix("img_skin_") { (false, i) } else { continue };
        if id.len() != 7 || !id.bytes().all(|c| c.is_ascii_digit()) { continue; }
        match read_tex(&f, Some(if head { (64, 64) } else { (360, 480) }), 0) { Ok(p) => { (if head { &mut heads } else { &mut shows }).insert(id.to_string(), p); } Err(w) => report.push(format!("{id} {}: {w}", if head { "head" } else { "show" })) } }
    (heads, shows, report)
}

static RUN: Mutex<()> = Mutex::new(());
fn art_dir(app: &App) -> PathBuf { app.paths.data_dir.join("MRSwapperData") }
fn sget<'a>(v: &'a V, k: &str) -> &'a str { v.get(k).and_then(|x| x.str()).unwrap_or("") }
struct Job<'a> { app: &'a App, feature: &'a str, version: &'a str, label: &'a str, filters: Vec<String>, cache: PathBuf }
/// the saved json when the game's containers did not change, else None. -> (signature, saved json)
fn cached(j: &Job, containers: &[x::Container]) -> (String, Option<V>) {
    let sig = format!("{}{}", x::signature(containers), j.version); let c = j.app.read_json(&j.cache);
    if sget(&c, "sig") == sig { (sig, Some(c)) } else { (sig, None) }
}
/// read the pictures out of the game into a temp folder and hand it to `then`; the temp folder is removed afterwards
fn from_game<T>(j: &Job, containers: &[x::Container], then: impl FnOnce(&Path, usize) -> T) -> Result<T, String> {
    let cli = j.app.make_cli(j.feature)?; let tmp = art_dir(j.app).join(format!("mr-{}-{}", j.feature, std::process::id())); let _ = fs::remove_dir_all(&tmp); let _ = fs::create_dir_all(&tmp);
    let filters: Vec<&str> = j.filters.iter().map(|s| s.as_str()).collect(); let jobs = j.app.jobs();
    let res = x::extract_pass(&cli, containers, &tmp, &filters, &|_| {}, &|| false, j.label, jobs); let r = then(&tmp, res.extracted); let _ = fs::remove_dir_all(&tmp); Ok(r)
}
fn game_containers(app: &App) -> Vec<x::Container> { let e = app.env(); if !e.get("gameFound").map_or(false, |x| x.truthy()) { return vec![]; } x::list_containers(sget(&e, "gameRoot"), true) }
fn save(app: &App, file: &Path, report_name: &str, report: String, v: V) { app.write_json(file, &v); let _ = fs::write(file.with_file_name(report_name), report); }

pub fn portraits(app: &App) -> Result<V, String> {
    let _g = RUN.lock().unwrap_or_else(|e| e.into_inner()); let containers = game_containers(app); if containers.is_empty() { return Ok(V::Obj(vec![])); }
    let j = Job { app, feature: "portraits", version: "p2", label: "Portraits", filters: vec!["img_squarehead_".into()], cache: art_dir(app).join("portraits.json") };
    let (sig, hit) = cached(&j, &containers); if let Some(c) = hit { if let Some(m) = c.get("map") { if !m.obj().is_empty() { return Ok(m.clone()); } } }
    let (map, report, extracted) = from_game(&j, &containers, |d, n| { let (m, r) = collect_portraits(d); (m, r, n) })?;
    let out: Vec<(String, V)> = map.iter().map(|(k, p)| (k.clone(), V::s(&data_url(p)))).collect();
    if !out.is_empty() { save(app, &j.cache, "portraits-report.txt", format!("extracted {extracted} file(s), {} portrait(s)\n{}\n", out.len(), report.join("\n")), V::obj_of(vec![("sig", V::s(&sig)), ("at", V::s(&x::iso_now())), ("map", V::Obj(out.clone()))])); }
    Ok(V::Obj(out))
}
pub fn abicons(app: &App) -> Result<V, String> {
    let _g = RUN.lock().unwrap_or_else(|e| e.into_inner()); let containers = game_containers(app); if containers.is_empty() { return Ok(V::Obj(vec![])); }
    let j = Job { app, feature: "abicons", version: "a3", label: "Ability icons", filters: vec!["UI/Textures/Ability/".into(), "Common/Textures/AbilityIcon/".into(), "Common/Textures/Big_AbilityIcon/".into()], cache: art_dir(app).join("abilityicons.json") };
    let (sig, hit) = cached(&j, &containers); if let Some(c) = hit { if let Some(m) = c.get("map") { if !m.obj().is_empty() { return Ok(m.clone()); } } }
    let (map, report, extracted) = from_game(&j, &containers, |d, n| { let (m, r) = collect_abicons(d); (m, r, n) })?;
    let out: Vec<(String, V)> = map.iter().map(|(k, p)| (k.clone(), V::s(&data_url(p)))).collect();
    if !out.is_empty() { save(app, &j.cache, "abilityicons-report.txt", format!("extracted {extracted} file(s), {} icon(s)\n{}\n", out.iter().filter(|(k, _)| !k.starts_with("big:")).count(), report.join("\n")), V::obj_of(vec![("sig", V::s(&sig)), ("at", V::s(&x::iso_now())), ("map", V::Obj(out.clone()))])); }
    Ok(V::Obj(out))
}
pub fn skin_art(app: &App, hero: &V) -> Result<V, String> {
    let empty = || V::obj_of(vec![("heads", V::Obj(vec![])), ("shows", V::Obj(vec![]))]); let hero = hero.str().map(String::from).or_else(|| hero.int().map(|i| i.to_string())).unwrap_or_default();
    if hero.len() != 4 || !hero.bytes().all(|c| c.is_ascii_digit()) { return Ok(empty()); }
    let _g = RUN.lock().unwrap_or_else(|e| e.into_inner()); let containers = game_containers(app); if containers.is_empty() { return Ok(empty()); }
    let j = Job { app, feature: "skinart", version: "s1", label: "Skin pictures", filters: vec![format!("item_skin_{hero}"), format!("img_skin_{hero}")], cache: art_dir(app).join(format!("skinart-{hero}.json")) };
    let (sig, hit) = cached(&j, &containers); if let Some(c) = hit { return Ok(V::obj_of(vec![("heads", c.get("heads").cloned().unwrap_or(V::Obj(vec![]))), ("shows", c.get("shows").cloned().unwrap_or(V::Obj(vec![])))])); }
    let (heads, shows, report, extracted) = from_game(&j, &containers, |d, n| { let (h, s, r) = collect_skinart(d); (h, s, r, n) })?;
    let to_v = |m: &BTreeMap<String, Vec<u8>>| V::Obj(m.iter().map(|(k, p)| (k.clone(), V::s(&data_url(p)))).collect());
    let out = V::obj_of(vec![("heads", to_v(&heads)), ("shows", to_v(&shows))]);
    let _ = fs::write(art_dir(app).join("skinart-report.txt"), format!("hero {hero}: extracted {extracted} file(s), {} head(s), {} preview(s)\n{}\n", heads.len(), shows.len(), report.join("\n")));
    if !heads.is_empty() || !shows.is_empty() { app.write_json(&j.cache, &V::obj_of(vec![("sig", V::s(&sig)), ("at", V::s(&x::iso_now())), ("heads", to_v(&heads)), ("shows", to_v(&shows))])); }
    Ok(out)
}
