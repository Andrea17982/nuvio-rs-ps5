//! Tiny file helpers: PS5 uses raw libc, Linux host-check uses std::fs.

use alloc::string::String;
use alloc::vec::Vec;

#[cfg(target_os = "linux")]
pub fn ensure_dir(path: &str) {
    let _ = std::fs::create_dir_all(path);
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_dir(path: &str) {
    use core::ffi::{c_char, c_int};
    extern "C" {
        fn mkdir(path: *const c_char, mode: c_int) -> c_int;
    }
    let mut p = Vec::with_capacity(path.len() + 1);
    p.extend_from_slice(path.as_bytes());
    p.push(0);
    unsafe {
        let _ = mkdir(p.as_ptr() as *const c_char, 0o777);
    }
}

#[cfg(target_os = "linux")]
pub fn read_file(path: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let mut data = std::fs::read(path).ok()?;
    if data.len() > max_bytes {
        data.truncate(max_bytes);
    }
    Some(data)
}

#[cfg(not(target_os = "linux"))]
pub fn read_file(path: &str, max_bytes: usize) -> Option<Vec<u8>> {
    use core::ffi::{c_char, c_int, c_void};
    extern "C" {
        fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int;
        fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
    }
    let mut p = Vec::with_capacity(path.len() + 1);
    p.extend_from_slice(path.as_bytes());
    p.push(0);
    unsafe {
        let fd = open(p.as_ptr() as *const c_char, 0, 0);
        if fd < 0 {
            return None;
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = read(fd, buf.as_mut_ptr() as *mut c_void, buf.len());
            if n <= 0 {
                break;
            }
            let take = (n as usize).min(max_bytes.saturating_sub(out.len()));
            out.extend_from_slice(&buf[..take]);
            if out.len() >= max_bytes {
                break;
            }
        }
        close(fd);
        Some(out)
    }
}

#[cfg(target_os = "linux")]
pub fn write_file(path: &str, bytes: &[u8]) -> bool {
    std::fs::write(path, bytes).is_ok()
}

#[cfg(target_os = "linux")]
pub fn append_file(path: &str, bytes: &[u8]) -> bool {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(path).and_then(|mut f| f.write_all(bytes)).is_ok()
}

#[cfg(not(target_os = "linux"))]
pub fn write_file(path: &str, bytes: &[u8]) -> bool {
    write_with(path, bytes, 0x601) // WRONLY|CREAT|TRUNC
}

#[cfg(not(target_os = "linux"))]
pub fn append_file(path: &str, bytes: &[u8]) -> bool {
    write_with(path, bytes, 0x9) // WRONLY|APPEND
}

#[cfg(not(target_os = "linux"))]
fn write_with(path: &str, bytes: &[u8], flags: core::ffi::c_int) -> bool {
    use core::ffi::{c_char, c_int, c_void};
    extern "C" {
        fn open(path: *const c_char, flags: c_int, mode: c_int) -> c_int;
        fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
    }
    let mut p = Vec::with_capacity(path.len() + 1);
    p.extend_from_slice(path.as_bytes());
    p.push(0);
    unsafe {
        let fd = open(p.as_ptr() as *const c_char, flags, 0o666);
        if fd < 0 {
            return false;
        }
        let mut off = 0usize;
        while off < bytes.len() {
            let n = write(
                fd,
                bytes.as_ptr().add(off) as *const c_void,
                bytes.len() - off,
            );
            if n <= 0 {
                close(fd);
                return false;
            }
            off += n as usize;
        }
        close(fd);
        true
    }
}

pub fn write_file_str(path: &str, text: &str) -> bool {
    write_file(path, text.as_bytes())
}

/// `n` unpredictable bytes from the system, or `None`.
pub fn read_random(n: usize) -> Option<Vec<u8>> {
    #[cfg(target_os = "linux")]
    {
        use std::io::Read;
        let mut v = std::vec![0u8; n];
        std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut v).ok()?;
        Some(v)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let v = read_file("/dev/urandom", n)?;
        if v.len() == n { Some(v) } else { None }
    }
}

pub fn read_file_string(path: &str, max_bytes: usize) -> Option<String> {
    let raw = read_file(path, max_bytes)?;
    let mut s = String::new();
    for &b in &raw {
        if b != 0 {
            s.push(b as char);
        }
    }
    Some(s)
}
