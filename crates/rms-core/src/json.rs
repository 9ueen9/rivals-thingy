//! Minimal JSON (std only): parse, build and write. Objects keep their key order; a repeated key keeps the last value (like Python's json).
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum V { Null, Bool(bool), Int(i64), Num(f64), Str(String), Arr(Vec<V>), Obj(Vec<(String, V)>) }

impl Default for V { fn default() -> Self { V::Null } }
impl V {
    pub fn get(&self, k: &str) -> Option<&V> { if let V::Obj(o) = self { o.iter().rev().find(|(a, _)| a == k).map(|(_, v)| v) } else { None } }
    pub fn at(&self, i: usize) -> Option<&V> { if let V::Arr(a) = self { a.get(i) } else { None } }
    pub fn str(&self) -> Option<&str> { if let V::Str(s) = self { Some(s) } else { None } }
    pub fn int(&self) -> Option<i64> { match self { V::Int(i) => Some(*i), V::Num(f) if f.fract() == 0.0 => Some(*f as i64), _ => None } }
    pub fn bool(&self) -> Option<bool> { if let V::Bool(b) = self { Some(*b) } else { None } }
    pub fn arr(&self) -> &[V] { if let V::Arr(a) = self { a } else { &[] } }
    pub fn obj(&self) -> &[(String, V)] { if let V::Obj(o) = self { o } else { &[] } }
    pub fn is_null(&self) -> bool { matches!(self, V::Null) }
    /// Python truthiness
    pub fn truthy(&self) -> bool { match self { V::Null => false, V::Bool(b) => *b, V::Int(i) => *i != 0, V::Num(f) => *f != 0.0, V::Str(s) => !s.is_empty(), V::Arr(a) => !a.is_empty(), V::Obj(o) => !o.is_empty() } }
    pub fn s(x: &str) -> V { V::Str(x.to_string()) }
    pub fn obj_of(v: Vec<(&str, V)>) -> V { V::Obj(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect()) }
    pub fn strs<S: AsRef<str>>(v: &[S]) -> V { V::Arr(v.iter().map(|x| V::s(x.as_ref())).collect()) }
    pub fn write(&self, o: &mut String) {
        match self {
            V::Null => o.push_str("null"), V::Bool(b) => o.push_str(if *b { "true" } else { "false" }), V::Int(i) => { let _ = write!(o, "{i}"); }
            V::Num(f) => { if f.is_finite() { if f.fract() == 0.0 && f.abs() < 1e15 { let _ = write!(o, "{f:.1}"); } else { let _ = write!(o, "{f}"); } } else { o.push_str("null"); } }
            V::Str(s) => { o.push('"'); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"), c if (c as u32) < 0x20 => { let _ = write!(o, "\\u{:04x}", c as u32); } c => o.push(c) } } o.push('"'); }
            V::Arr(a) => { o.push('['); for (i, x) in a.iter().enumerate() { if i > 0 { o.push(','); } x.write(o); } o.push(']'); }
            V::Obj(m) => { o.push('{'); for (i, (k, x)) in m.iter().enumerate() { if i > 0 { o.push(','); } V::Str(k.clone()).write(o); o.push(':'); x.write(o); } o.push('}'); }
        }
    }
    pub fn dump(&self) -> String { let mut s = String::new(); self.write(&mut s); s }
    /// JSON.stringify(v, null, 1) as JavaScript writes it (settings.json and the other files the Electron app wrote): 1-space indent, `[]` / `{}` when empty, whole numbers without ".0"
    pub fn pretty(&self) -> String { let mut s = String::new(); self.write_pretty(&mut s, 0); s }
    fn write_pretty(&self, o: &mut String, d: usize) {
        let pad = |o: &mut String, n: usize| { for _ in 0..n { o.push(' '); } };
        match self {
            V::Num(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 => { let _ = write!(o, "{}", *f as i64); }
            V::Arr(a) if !a.is_empty() => { o.push_str("[\n"); for (i, x) in a.iter().enumerate() { if i > 0 { o.push_str(",\n"); } pad(o, d + 1); x.write_pretty(o, d + 1); } o.push('\n'); pad(o, d); o.push(']'); }
            V::Obj(m) if !m.is_empty() => { o.push_str("{\n"); for (i, (k, x)) in m.iter().enumerate() { if i > 0 { o.push_str(",\n"); } pad(o, d + 1); V::Str(k.clone()).write(o); o.push_str(": "); x.write_pretty(o, d + 1); } o.push('\n'); pad(o, d); o.push('}'); }
            _ => self.write(o),
        }
    }
}

struct P<'a> { s: &'a [u8], i: usize }
impl<'a> P<'a> {
    fn ws(&mut self) { while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') { self.i += 1; } }
    fn err<T>(&self, m: &str) -> Result<T, String> { Err(format!("JSON error at {}: {m}", self.i)) }
    fn val(&mut self, depth: usize) -> Result<V, String> {
        if depth > 200 { return self.err("too deep"); }
        self.ws();
        match self.s.get(self.i) {
            None => self.err("unexpected end"),
            Some(b'{') => { self.i += 1; let mut o = vec![]; self.ws(); if self.s.get(self.i) == Some(&b'}') { self.i += 1; return Ok(V::Obj(o)); }
                loop { self.ws(); let k = match self.val(depth + 1)? { V::Str(s) => s, _ => return self.err("key must be a string") }; self.ws();
                    if self.s.get(self.i) != Some(&b':') { return self.err("expected ':'"); } self.i += 1; let v = self.val(depth + 1)?; o.push((k, v)); self.ws();
                    match self.s.get(self.i) { Some(b',') => self.i += 1, Some(b'}') => { self.i += 1; return Ok(V::Obj(o)); } _ => return self.err("expected ',' or '}'") } } }
            Some(b'[') => { self.i += 1; let mut a = vec![]; self.ws(); if self.s.get(self.i) == Some(&b']') { self.i += 1; return Ok(V::Arr(a)); }
                loop { a.push(self.val(depth + 1)?); self.ws(); match self.s.get(self.i) { Some(b',') => self.i += 1, Some(b']') => { self.i += 1; return Ok(V::Arr(a)); } _ => return self.err("expected ',' or ']'") } } }
            Some(b'"') => { self.i += 1; let mut out: Vec<u8> = vec![];
                loop { let c = *self.s.get(self.i).ok_or_else(|| "JSON error: unterminated string".to_string())?; self.i += 1;
                    match c { b'"' => break, b'\\' => { let e = *self.s.get(self.i).ok_or("JSON error: bad escape")?; self.i += 1;
                        match e { b'n' => out.push(b'\n'), b't' => out.push(b'\t'), b'r' => out.push(b'\r'), b'b' => out.push(8), b'f' => out.push(12), b'/' => out.push(b'/'), b'\\' => out.push(b'\\'), b'"' => out.push(b'"'),
                            b'u' => { let mut cp = self.hex4()?; if (0xD800..0xDC00).contains(&cp) && self.s.get(self.i) == Some(&b'\\') && self.s.get(self.i + 1) == Some(&b'u') { self.i += 2; let lo = self.hex4()?; cp = 0x10000 + ((cp - 0xD800) << 10) + (lo.wrapping_sub(0xDC00)); }
                                let ch = char::from_u32(cp).unwrap_or('\u{fffd}'); let mut b = [0u8; 4]; out.extend(ch.encode_utf8(&mut b).as_bytes()); }
                            _ => return self.err("bad escape") } }
                        c => out.push(c) } }
                String::from_utf8(out).map(V::Str).map_err(|_| "JSON error: invalid utf-8".to_string()) }
            Some(b't') if self.s[self.i..].starts_with(b"true") => { self.i += 4; Ok(V::Bool(true)) }
            Some(b'f') if self.s[self.i..].starts_with(b"false") => { self.i += 5; Ok(V::Bool(false)) }
            Some(b'n') if self.s[self.i..].starts_with(b"null") => { self.i += 4; Ok(V::Null) }
            Some(c) if *c == b'-' || c.is_ascii_digit() => {
                let st = self.i; self.i += 1; let mut fl = false;
                while self.i < self.s.len() && matches!(self.s[self.i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') { if matches!(self.s[self.i], b'.' | b'e' | b'E') { fl = true; } self.i += 1; }
                let t = std::str::from_utf8(&self.s[st..self.i]).unwrap();
                if !fl { if let Ok(n) = t.parse::<i64>() { return Ok(V::Int(n)); } }
                t.parse::<f64>().map(V::Num).map_err(|_| format!("JSON error: bad number {t}"))
            }
            Some(_) => self.err("unexpected character"),
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let h = self.s.get(self.i..self.i + 4).ok_or("JSON error: bad \\u escape")?; self.i += 4;
        u32::from_str_radix(std::str::from_utf8(h).map_err(|_| "JSON error: bad \\u escape")?, 16).map_err(|_| "JSON error: bad \\u escape".to_string())
    }
}
pub fn parse(t: &str) -> Result<V, String> {
    let t = t.strip_prefix('\u{feff}').unwrap_or(t); let mut p = P { s: t.as_bytes(), i: 0 }; let v = p.val(0)?; p.ws();
    if p.i != p.s.len() { return p.err("extra data"); } Ok(v)
}
