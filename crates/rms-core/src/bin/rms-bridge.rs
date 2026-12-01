//! The Skin Swap engine as a program: speaks the same line protocol as engine/bridge.py, so the app can start this instead of Python.
use rms_core::bridge::Bridge;
use std::io::{BufRead, Write};

fn main() {
    let dir = std::env::args().nth(1).or_else(|| std::env::var("RMS_ENGINE_DIR").ok())
        .unwrap_or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_string_lossy().to_string())).unwrap_or_else(|| ".".into()));
    let mut b = Bridge::new(&dir); let out = std::io::stdout(); let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break }; if line.trim().is_empty() { continue; }
        b.serve_line(&line, &mut |s| { let mut o = out.lock(); let _ = writeln!(o, "{s}"); let _ = o.flush(); });
    }
}
