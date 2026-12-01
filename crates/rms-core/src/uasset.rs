//! The package summary of a `.uasset`: name table, exports, imports (the same offsets the Skin Swap engine reads).

/// Reads little-endian values and says "outside the file" instead of panicking.
pub struct Rd<'a>(pub &'a [u8]);

impl<'a> Rd<'a> {
    pub fn bytes(&self, p: usize, n: usize) -> Result<&'a [u8], String> {
        p.checked_add(n).and_then(|e| self.0.get(p..e)).ok_or_else(|| format!("read past the end of the file at {p}"))
    }
    pub fn i32(&self, p: usize) -> Result<i32, String> { Ok(i32::from_le_bytes(self.bytes(p, 4)?.try_into().unwrap())) }
    pub fn u32(&self, p: usize) -> Result<u32, String> { Ok(u32::from_le_bytes(self.bytes(p, 4)?.try_into().unwrap())) }
    pub fn i64(&self, p: usize) -> Result<i64, String> { Ok(i64::from_le_bytes(self.bytes(p, 8)?.try_into().unwrap())) }
    pub fn f32(&self, p: usize) -> Result<f32, String> { Ok(f32::from_le_bytes(self.bytes(p, 4)?.try_into().unwrap())) }
    /// An FString: length (negative = UTF-16), characters, trailing zero. -> (text, position after it)
    pub fn fstr(&self, p: usize) -> Result<(String, usize), String> {
        let n = self.i32(p)?; let p = p + 4;
        if n == 0 { return Ok((String::new(), p)); }
        if n < 0 {
            let len = (-(n as i64)) as usize; let raw = self.bytes(p, len * 2)?;
            let units: Vec<u16> = raw[..raw.len().saturating_sub(2)].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            return Ok((String::from_utf16_lossy(&units), p + len * 2));
        }
        let n = n as usize; let raw = self.bytes(p, n)?;
        Ok((raw[..n - 1].iter().map(|&b| b as char).collect(), p + n))   // latin1
    }
}

#[derive(Debug, Clone)]
pub struct Export { pub cls: i32, pub name: [i32; 2], pub size: i64, pub off: i64 }
#[derive(Debug, Clone)]
pub struct Import { pub cn: [i32; 2], pub on: [i32; 2] }
#[derive(Debug, Clone)]
pub struct Header { pub names: Vec<String>, pub exports: Vec<Export>, pub imports: Vec<Import>, pub hdrsize: i32 }

/// Where the name table starts: (count, offset). Refuses anything that does not look like a package header.
pub fn name_table(r: &Rd) -> Result<(usize, usize), String> {
    let mut p = 28usize; p += 4;
    let (_, q) = r.fstr(p)?; p = q + 4;
    let namecnt = r.i32(p)?; let nameoff = r.i32(p + 4)?;
    if namecnt < 0 || namecnt > 100_000 || nameoff <= 0 || nameoff as usize >= r.0.len() { return Err("not a package header this reader knows".into()); }
    Ok((namecnt as usize, nameoff as usize))
}

pub fn parse(b: &[u8]) -> Result<Header, String> {
    let r = Rd(b);
    let hdrsize = r.i32(28)?;
    let mut p = 32usize; let (_, q) = r.fstr(p)?; p = q + 4;
    let _namecnt = r.i32(p)?; p += 8; p += 16;
    let (expcnt, expoff, impcnt, impoff) = (r.i32(p)?, r.i32(p + 4)?, r.i32(p + 8)?, r.i32(p + 12)?);
    let (namecnt, nameoff) = name_table(&r)?;
    let mut names = Vec::with_capacity(namecnt); let mut q = nameoff;
    for _ in 0..namecnt { let (s, n) = r.fstr(q)?; names.push(s); q = n + 4; }
    let mut exports = Vec::new(); let mut q = expoff.max(0) as usize;
    for _ in 0..expcnt.max(0) {
        exports.push(Export { cls: r.i32(q)?, name: [r.i32(q + 16)?, r.i32(q + 20)?], size: r.i64(q + 28)?, off: r.i64(q + 36)? }); q += 96;
    }
    let mut imports = Vec::new(); let mut q = impoff.max(0) as usize;
    for _ in 0..impcnt.max(0) { imports.push(Import { cn: [r.i32(q + 8)?, r.i32(q + 12)?], on: [r.i32(q + 20)?, r.i32(q + 24)?] }); q += 32; }
    Ok(Header { names, exports, imports, hdrsize })
}
