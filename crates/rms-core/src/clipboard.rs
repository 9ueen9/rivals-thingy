//! Put text on the Windows clipboard (the Copy log buttons). The page's own navigator.clipboard is refused in these views, so the text comes here.
//! Plain Win32 calls, no outside crate. False when it did not work: the page then tries its own ways.

/// text of up to 5 million characters (as the Electron app's clipboard:write)
pub fn write_text(t: &str) -> bool { let t: String = t.chars().take(5_000_000).collect(); write_impl(&t) }

#[cfg(windows)]
fn write_impl(t: &str) -> bool {
    use std::ffi::c_void;
    use std::ptr::{copy_nonoverlapping, null_mut};
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    }
    const GMEM_MOVEABLE: u32 = 0x0002; const CF_UNICODETEXT: u32 = 13;
    let mut w: Vec<u16> = t.encode_utf16().collect(); w.push(0);
    unsafe {
        let mut open = false;
        for _ in 0..20 { if OpenClipboard(null_mut()) != 0 { open = true; break; } std::thread::sleep(std::time::Duration::from_millis(25)); }   // another program may hold it for a moment
        if !open { return false; }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if mem.is_null() { CloseClipboard(); return false; }
        let p = GlobalLock(mem) as *mut u16;
        if p.is_null() { GlobalFree(mem); CloseClipboard(); return false; }
        copy_nonoverlapping(w.as_ptr(), p, w.len()); GlobalUnlock(mem);
        if SetClipboardData(CF_UNICODETEXT, mem).is_null() { GlobalFree(mem); CloseClipboard(); return false; }      // on success the clipboard owns the memory
        CloseClipboard(); true
    }
}
#[cfg(not(windows))]
fn write_impl(_t: &str) -> bool { false }
