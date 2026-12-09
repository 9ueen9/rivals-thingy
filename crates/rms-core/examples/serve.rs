//! Test harness: the real core behind a tiny HTTP server so the real pages can be driven in a browser (POST /ipc/<channel> with the args, GET /events). Not shipped.
use rms_core::ipc::{App, Paths};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
fn main() {
    let a: Vec<String> = std::env::args().collect(); let (ui, data, port) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]), a[3].clone());
    let ev: Arc<Mutex<Vec<String>>> = Default::default(); let e2 = ev.clone();
    let app = App::new_arc(Paths { data_dir: data.clone(), app_data: data.join("a"), app_dir: ui.clone(), exe_dir: data.join("exe"), resources: None, version: "9.9.9".into() }, Arc::new(move |n, p| e2.lock().unwrap().push(format!("{{\"ch\":{},\"payload\":{}}}", rms_core::json::V::s(n).dump(), rms_core::json::V::s(p).dump()))));
    app.start();
    let l = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap(); println!("listening {port}");
    for s in l.incoming().flatten() {
        let (app, ui, ev) = (app.clone(), ui.clone(), ev.clone());
        std::thread::spawn(move || {
            let mut s = s; let mut buf = vec![]; let mut tmp = [0u8; 65536]; let (head, mut body);
            loop { let n = s.read(&mut tmp).unwrap_or(0); if n == 0 { return; } buf.extend_from_slice(&tmp[..n]); if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") { head = String::from_utf8_lossy(&buf[..p]).to_string(); body = buf[p + 4..].to_vec(); break; } }
            let cl: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
            while body.len() < cl { let n = s.read(&mut tmp).unwrap_or(0); if n == 0 { break; } body.extend_from_slice(&tmp[..n]); }
            let first = head.lines().next().unwrap_or(""); let mut it = first.split(' '); let (method, path) = (it.next().unwrap_or(""), it.next().unwrap_or("/"));
            let (ct, out): (&str, Vec<u8>) = if method == "POST" && path.starts_with("/ipc/") { ("application/json", app.handle(&path[5..], &String::from_utf8_lossy(&body)).into_bytes()) }
                else if path.starts_with("/events") { let v: Vec<String> = std::mem::take(&mut *ev.lock().unwrap()); ("application/json", format!("[{}]", v.join(",")).into_bytes()) }
                else { let rel = path.trim_start_matches('/').split('?').next().unwrap_or(""); let f = ui.join(rel); let ct = if rel.ends_with(".js") { "text/javascript" } else if rel.ends_with(".css") { "text/css" } else if rel.ends_with(".html") { "text/html" } else { "application/octet-stream" }; (ct, std::fs::read(&f).unwrap_or_default()) };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()); let _ = s.write_all(&out);
        });
    }
}
