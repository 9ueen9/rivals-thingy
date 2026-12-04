//! Binary data over the IPC: the pages send and receive file contents as {"__u8": "<base64>"} (see tauri/prepare-ui.js).
use crate::json::V;
const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn encode(d: &[u8]) -> String {
    let mut o = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(A[(n >> 18) as usize & 63] as char); o.push(A[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' }); o.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    o
}
pub fn decode(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() / 4 * 3); let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes() { if ch == b'=' || ch == b'\n' || ch == b'\r' { continue; } let v = A.iter().position(|&a| a == ch)? as u32; acc = acc << 6 | v; bits += 6; if bits >= 8 { bits -= 8; o.push((acc >> bits) as u8); acc &= (1 << bits) - 1; } }
    Some(o)
}
/// bytes -> {"__u8": ...}
pub fn to_v(d: &[u8]) -> V { V::obj_of(vec![("__u8", V::s(&encode(d)))]) }
/// {"__u8": ...} (or a plain array of numbers, the way a Uint8Array serialises without the shim) -> bytes
pub fn from_v(v: &V) -> Option<Vec<u8>> {
    if let Some(s) = v.get("__u8").and_then(|x| x.str()) { return decode(s); }
    if let V::Arr(a) = v { return a.iter().map(|x| x.int().filter(|n| (0..256).contains(n)).map(|n| n as u8)).collect(); }
    if let V::Obj(o) = v { let mut k: Vec<(usize, u8)> = vec![]; for (a, b) in o { k.push((a.parse().ok()?, b.int().filter(|n| (0..256).contains(n))? as u8)); } k.sort(); return Some(k.into_iter().map(|x| x.1).collect()); }
    None
}
#[cfg(test)]
mod t { use super::*; #[test] fn round() { for n in 0..40 { let d: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect(); assert_eq!(decode(&encode(&d)).unwrap(), d); } assert_eq!(encode(b"Man"), "TWFu"); assert_eq!(encode(b"Ma"), "TWE="); assert_eq!(from_v(&to_v(&[1, 2, 255])).unwrap(), vec![1, 2, 255]); assert_eq!(from_v(&crate::json::parse("{\"0\":5,\"1\":6}").unwrap()).unwrap(), vec![5, 6]); } }
