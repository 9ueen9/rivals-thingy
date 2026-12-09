use rms_core::art::decode_texture;
use std::fs;
fn fnv(b: &[u8]) -> String { let mut h = 0xcbf29ce484222325u64; for &x in b { h ^= x as u64; h = h.wrapping_mul(0x100000001b3); } format!("{h:016x}") }
fn raw(p: &[u8]) -> Vec<u8> { let mut o = 8; let mut z = vec![]; while o < p.len() { let l = u32::from_be_bytes([p[o], p[o + 1], p[o + 2], p[o + 3]]) as usize; if &p[o + 4..o + 8] == b"IDAT" { z.extend_from_slice(&p[o + 8..o + 8 + l]); } o += 12 + l; }
    let mut out = vec![]; let mut i = 2; loop { let last = z[i] & 1; let n = u16::from_le_bytes([z[i + 1], z[i + 2]]) as usize; out.extend_from_slice(&z[i + 5..i + 5 + n]); i += 5 + n; if last == 1 { break; } } out }
#[test]
fn textures_match_js() {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tex"); let g = fs::read_to_string(d.join("golden.txt")).unwrap(); let mut n = 0;
    for l in g.lines() { let p: Vec<&str> = l.split(' ').collect(); let e = fs::read(d.join(format!("{}.uexp", p[0]))).unwrap();
        let bx = if p[1] == "sq" { None } else { let q: Vec<usize> = p[1].split('x').map(|x| x.parse().unwrap()).collect(); Some((q[0], q[1])) };
        let (png, w, h) = decode_texture(&e, None, bx, 64).unwrap(); assert_eq!(format!("{w}x{h}"), p[2], "{l}"); assert_eq!(fnv(&raw(&png)), p[3], "{l}"); n += 1; }
    assert!(n >= 27);
}
