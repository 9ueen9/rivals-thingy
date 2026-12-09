fn main() {
    // payload.bin (ui + engine files, made by pack-payload.js) is compiled into the exe; an empty one means "use the folders next to the exe"
    let p = std::path::Path::new("payload.bin"); if !p.exists() { let _ = std::fs::write(p, b""); }
    println!("cargo:rerun-if-changed=payload.bin");
    tauri_build::build()
}
