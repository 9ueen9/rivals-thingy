//! Runs rivals-cli.exe (port of lib/cli.js): one cap on how many run at once, JSON documents parsed out of stdout, cancel kills the children.
use crate::json::{self, V};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// rivals-cli prints pretty JSON, and on a failed run the report and then an error object, so stdout can hold several documents: split by bracket depth (string-aware).
pub fn parse_json_docs(text: &str) -> Vec<V> {
    let b: Vec<char> = text.chars().collect(); let mut docs = vec![]; let (mut depth, mut start, mut in_str, mut esc) = (0usize, None::<usize>, false, false);
    for (i, &c) in b.iter().enumerate() {
        if in_str { if esc { esc = false } else if c == '\\' { esc = true } else if c == '"' { in_str = false } continue; }
        if c == '"' { if depth > 0 { in_str = true } continue; }
        if c == '{' || c == '[' { if depth == 0 { start = Some(i) } depth += 1; }
        else if c == '}' || c == ']' {
            if depth > 0 { depth -= 1; if depth == 0 { if let Some(s) = start { let t: String = b[s..=i].iter().collect(); if let Ok(v) = json::parse(&t) { docs.push(v); } start = None; } } }
        }
    }
    docs
}

struct Gate { limit: usize, running: usize, low: bool, next: u64, serving: u64 }
static GATE: Mutex<Gate> = Mutex::new(Gate { limit: 2, running: 0, low: true, next: 0, serving: 0 });
static GATE_CV: Condvar = Condvar::new();
/// one cap for every rivals-cli process in the app (Settings > Speed)
pub fn set_limits(limit: Option<usize>, low_priority: Option<bool>) {
    let mut g = GATE.lock().unwrap(); if let Some(l) = limit { if l >= 1 { g.limit = l } } if let Some(p) = low_priority { g.low = p } GATE_CV.notify_all();
}
fn take_slot() { let mut g = GATE.lock().unwrap(); let t = g.next; g.next += 1; while !(g.serving == t && g.running < g.limit) { g = GATE_CV.wait(g).unwrap(); } g.running += 1; g.serving += 1; GATE_CV.notify_all(); }
fn free_slot() { let mut g = GATE.lock().unwrap(); g.running = g.running.saturating_sub(1); GATE_CV.notify_all(); }
#[cfg(windows)]
fn low_priority() -> bool { GATE.lock().unwrap().low }

#[derive(Clone, Debug, Default)]
pub struct Res { pub code: i32, pub out: String, pub err: String, pub docs: Vec<V>, pub error: String }

type Fallback = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;
pub struct Cli { pub exe: String, pub prefix: Vec<String>, pub game_root: String, pub usmap: Mutex<String>, pub usmap_fallback: Option<Fallback>, gen: AtomicU64, children: Mutex<Vec<Arc<Mutex<Child>>>> }
impl Cli {
    pub fn new(exe: &str, game_root: &str, usmap: &str) -> Cli { Cli { exe: exe.into(), prefix: vec![], game_root: game_root.into(), usmap: Mutex::new(usmap.into()), usmap_fallback: None, gen: AtomicU64::new(0), children: Mutex::new(vec![]) } }
    fn globals(&self) -> Vec<String> { let mut g = vec![]; if !self.game_root.is_empty() { g.push("--game-root".into()); g.push(self.game_root.clone()); } let u = self.usmap.lock().unwrap().clone(); if !u.is_empty() { g.push("--usmap".into()); g.push(u); } g }
    /// run(args, json) -> Res. Never fails for a non-zero exit; it fills `error`.
    pub fn run(&self, args: &[&str], json: bool) -> Res {
        let born = self.gen.load(Ordering::SeqCst);
        take_slot();
        let r = (|| {
            if self.gen.load(Ordering::SeqCst) != born { return Res { code: -1, error: "Cancelled.".into(), ..Default::default() }; }
            let mut r = self.run_once(args, json);
            if let Some(fb) = &self.usmap_fallback {
                let low = format!("{}\n{}", r.err, r.error).to_lowercase();
                if low.contains("parse usmap") || low.contains("reading without mappings") {
                    let cur = self.usmap.lock().unwrap().clone();
                    if let Some(alt) = fb(&cur) { if !alt.is_empty() && alt != cur && self.gen.load(Ordering::SeqCst) == born { *self.usmap.lock().unwrap() = alt; r = self.run_once(args, json); } }
                }
            }
            r
        })();
        free_slot(); r
    }
    fn run_once(&self, args: &[&str], json: bool) -> Res {
        let mut full: Vec<String> = self.prefix.clone(); full.extend(self.globals()); full.extend(args.iter().map(|s| s.to_string())); if json { full.push("--json".into()); }
        let mut cmd = Command::new(&self.exe); cmd.args(&full).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        if let Some(d) = std::path::Path::new(&self.exe).parent() { if d.is_dir() { cmd.current_dir(d); } }
        #[cfg(windows)] { use std::os::windows::process::CommandExt; cmd.creation_flags(0x08000000 | if low_priority() { 0x00004000 } else { 0 }); }
        let mut child = match cmd.spawn() { Ok(c) => c, Err(e) => return fin(-1, String::new(), String::new(), json, Some(e.to_string())) };
        let mut so = child.stdout.take().unwrap(); let mut se = child.stderr.take().unwrap();
        let t1 = std::thread::spawn(move || { let mut b = vec![]; let _ = so.read_to_end(&mut b); b }); let t2 = std::thread::spawn(move || { let mut b = vec![]; let _ = se.read_to_end(&mut b); b });
        let me = Arc::new(Mutex::new(child)); self.children.lock().unwrap().push(me.clone());
        let code = loop {
            { let mut c = me.lock().unwrap(); match c.try_wait() { Ok(Some(s)) => break s.code().unwrap_or(-1), Ok(None) => {} Err(_) => break -1 } }
            std::thread::sleep(Duration::from_millis(5));
        };
        self.children.lock().unwrap().retain(|c| !Arc::ptr_eq(c, &me));
        let out = String::from_utf8_lossy(&t1.join().unwrap_or_default()).to_string(); let err = String::from_utf8_lossy(&t2.join().unwrap_or_default()).to_string();
        fin(code, out, err, json, None)
    }
    pub fn cancel(&self) { self.gen.fetch_add(1, Ordering::SeqCst); for c in self.children.lock().unwrap().iter() { let _ = c.lock().unwrap().kill(); } }
}
fn fin(code: i32, out: String, err: String, json: bool, spawn_err: Option<String>) -> Res {
    let docs = if json { parse_json_docs(&out) } else { vec![] };
    let mut error = spawn_err.unwrap_or_default();
    if error.is_empty() && code != 0 {
        let e = docs.iter().find(|d| matches!(d, V::Obj(_)) && (d.get("error").map_or(false, |x| x.truthy()) || d.get("ok").and_then(|x| x.bool()) == Some(false)));
        error = e.and_then(|e| e.get("error")).filter(|x| x.truthy()).and_then(|x| x.str().map(String::from)).filter(|s| !s.is_empty()).unwrap_or_default();
        if error.is_empty() { error = err.trim().to_string(); }
        if error.is_empty() { error = out.trim().lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty()).last().unwrap_or("").to_string(); }
        if error.is_empty() { error = format!("exit code {code}"); }
    }
    Res { code, out, err, docs, error }
}
