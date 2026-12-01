//! Unpacks tests/swap.pack and tests/tables.pack (see pack-fixtures.py) into a temp folder once per test run.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn unpack(pack: &Path, dest: &Path) {
    let b = fs::read(pack).unwrap_or_else(|e| panic!("{}: {e}", pack.display())); let mut p = 0;
    while p < b.len() {
        let n = u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as usize; p += 4; let rel = std::str::from_utf8(&b[p..p + n]).unwrap(); p += n;
        let len = u64::from_le_bytes(b[p..p + 8].try_into().unwrap()) as usize; p += 8;
        let f = dest.join(rel); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(&f, &b[p..p + len]).unwrap(); p += len;
    }
}
/// a folder holding `swap/` and `tables/` exactly as the generators wrote them
pub fn root() -> PathBuf {
    static R: OnceLock<PathBuf> = OnceLock::new();
    R.get_or_init(|| {
        let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let root = std::env::temp_dir().join(format!("rms-fixtures-{}", std::process::id())); let _ = fs::remove_dir_all(&root);
        for n in ["swap", "tables"] { let dir = tests.join(n); if dir.join("golden.txt").exists() { copy_dir(&dir, &root.join(n)); } else { unpack(&tests.join(format!("{n}.pack")), &root.join(n)); } }
        root
    }).clone()
}
fn copy_dir(a: &Path, b: &Path) { fs::create_dir_all(b).unwrap(); for e in fs::read_dir(a).unwrap().flatten() { let p = e.path(); let t = b.join(e.file_name()); if p.is_dir() { copy_dir(&p, &t) } else { fs::copy(&p, &t).unwrap(); } } }
