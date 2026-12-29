//! Bounded LRU poster/backdrop texture cache + C stb_image/background fetch bridge.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ffi::{c_int, c_uint, c_void};
use core::sync::atomic::{AtomicU32, Ordering};

extern "C" {
    fn nuvio_image_decode(
        data: *const u8,
        len: c_int,
        out_w: *mut c_int,
        out_h: *mut c_int,
        out_argb: *mut *mut u32,
    ) -> c_int;
    fn nuvio_image_free(p: *mut c_void);
    fn nuvio_img_enqueue(url: *const u8) -> c_int;
    fn nuvio_img_now_ms() -> i64;
    fn nuvio_img_take(
        url: *const u8,
        out_w: *mut c_int,
        out_h: *mut c_int,
        out_pixels: *mut *mut u32,
        out_result: *mut c_int,
    ) -> c_int;
}

#[derive(Clone)]
pub struct Texture {
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u32>,
    /// Different for every picture, so its copy for the GPU can be found again.
    pub id: u32,
}

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

impl Texture {
    pub fn new(w: u32, h: u32, pixels: Vec<u32>) -> Self {
        Self { w, h, pixels, id: NEXT_ID.fetch_add(1, Ordering::Relaxed) & 0x3FFF_FFFF }
    }

    pub fn byte_len(&self) -> usize {
        self.pixels.len() * 4
    }
}

struct CacheEntry {
    url: String,
    tex: Texture,
    stamp: Cell<u64>,
}

/// A picture that did not come. It counts as failed until a retry works, so a
/// backup picture stays in its place meanwhile.
struct Failed {
    url: String,
    tries: u32,
    /// When to download it again, None = never (it came but cannot be read).
    retry_at: Option<i64>,
    /// Drawn since it failed; others are not worth a retry.
    wanted: Cell<bool>,
}

/// Wait before the first retry. It doubles every time, up to 32 times this.
const RETRY_MS: i64 = 30_000;
/// The C side adds this to errors of the decoder.
const DECODE_ERROR: c_int = -100;

/// First byte of a key that asks for the small (card) version of a URL.
const CARD_MARK: char = '\u{1}';
/// The same, and the file is kept on the console (profile pictures).
const KEEP_MARK: char = '\u{2}';

/// Cache key for a poster or card image: decoded small, so many fit in memory.
pub fn card_key(url: &str) -> String {
    let mut s = String::with_capacity(url.len() + 1);
    if !url.is_empty() {
        s.push(CARD_MARK);
        s.push_str(url);
    }
    s
}

/// Like `card_key`, for pictures that should be there at once next time.
pub fn kept_key(url: &str) -> String {
    let mut s = card_key(url);
    if !s.is_empty() {
        s.replace_range(..1, KEEP_MARK.encode_utf8(&mut [0u8; 4]));
    }
    s
}

fn host_of(url: &str) -> &str {
    let u = url.trim_start_matches([CARD_MARK, KEEP_MARK]);
    let u = u.split("://").nth(1).unwrap_or("");
    u.split(|c| c == '/' || c == '?').next().unwrap_or("")
}

pub struct ImageStore {
    entries: Vec<CacheEntry>,
    pending: Vec<String>,
    failed: Vec<Failed>,
    stamp: Cell<u64>,
    max_entries: usize,
    max_bytes: usize,
    pub decode_ok: u32,
    pub decode_fail: u32,
    /// Host and error code of recent failures (never the full link: it can hold a key).
    pub fail_log: Vec<(String, i32)>,
    /// Finished backdrop of the source list, so loading animations stay smooth.
    pub scene_key: String,
    pub scene: Vec<u32>,
    /// What moves on the details page.
    pub hero: crate::motion::Hero,
}

impl ImageStore {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            pending: Vec::new(),
            failed: Vec::new(),
            stamp: Cell::new(0),
            max_entries: 260,
            max_bytes: 224 * 1024 * 1024,
            decode_ok: 0,
            decode_fail: 0,
            fail_log: Vec::new(),
            scene_key: String::new(),
            scene: Vec::new(),
            hero: Default::default(),
        }
    }

    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        let mut s = Self::new();
        s.max_entries = max_entries.max(1);
        s.max_bytes = max_bytes.max(1024);
        s
    }

    fn with_cstr<R>(text: &str, f: impl FnOnce(*const u8) -> R) -> R {
        let b = text.as_bytes();
        let mut v = Vec::with_capacity(b.len() + 1);
        v.extend_from_slice(b);
        v.push(0);
        f(v.as_ptr())
    }

    pub fn is_cached(&self, url: &str) -> bool {
        self.entries.iter().any(|e| e.url == url)
    }

    /// Every image that is drawn counts as used, so visible ones are never dropped first.
    pub fn get(&self, url: &str) -> Option<&Texture> {
        let e = self.entries.iter().find(|e| e.url == url)?;
        e.stamp.set(self.next_stamp());
        Some(&e.tex)
    }

    fn next_stamp(&self) -> u64 {
        let s = self.stamp.get().wrapping_add(1);
        self.stamp.set(s);
        s
    }

    pub fn has_failed(&self, url: &str) -> bool {
        let f = self.failed.iter().find(|f| f.url == url);
        if let Some(f) = f {
            f.wanted.set(true);
        }
        f.is_some()
    }

    /// Insert a decoded texture and enforce LRU limits.
    pub fn insert(&mut self, url: &str, tex: Texture) {
        if tex.pixels.len() != (tex.w as usize) * (tex.h as usize) || tex.w == 0 || tex.h == 0 {
            return;
        }
        let s = self.next_stamp();
        if let Some(e) = self.entries.iter_mut().find(|e| e.url == url) {
            e.tex = tex;
            e.stamp.set(s);
        } else {
            self.entries.push(CacheEntry {
                url: String::from(url),
                tex,
                stamp: Cell::new(s),
            });
        }
        self.evict();
    }

    pub fn evict(&mut self) {
        loop {
            let total: usize = self.entries.iter().map(|e| e.tex.byte_len()).sum();
            if self.entries.len() <= self.max_entries && total <= self.max_bytes {
                break;
            }
            let mut oldest = 0usize;
            let mut oldest_stamp = u64::MAX;
            for (i, e) in self.entries.iter().enumerate() {
                if e.stamp.get() < oldest_stamp {
                    oldest_stamp = e.stamp.get();
                    oldest = i;
                }
            }
            if self.entries.is_empty() {
                break;
            }
            self.entries.remove(oldest);
        }
    }

    /// Ask the C worker (or a test queue) for an image URL. Returns true if queued/known.
    pub fn ensure(&mut self, url: &str) {
        if url.is_empty() || self.is_cached(url) || self.pending.iter().any(|u| u == url) {
            return;
        }
        if self.has_failed(url) {
            return; // retry_failed asks again
        }
        match Self::with_cstr(url, |p| unsafe { nuvio_img_enqueue(p) }) {
            1 => self.pending.push(String::from(url)),
            0 => self.mark_failed(url, None),
            _ => {} // queue full: asked for again on the next draw
        }
    }

    /// `now`: the time of a download error, None when a retry makes no sense.
    fn mark_failed(&mut self, url: &str, now: Option<i64>) {
        let tries = match self.failed.iter().position(|f| f.url == url) {
            Some(i) => self.failed.remove(i).tries + 1,
            None => 0,
        };
        if self.failed.len() >= 600 {
            self.failed.remove(0);
        }
        let retry_at = now.map(|t| t + (RETRY_MS << tries.min(5)));
        self.failed.push(Failed { url: String::from(url), tries, retry_at, wanted: Cell::new(false) });
    }

    /// Downloads a failed picture again when its time has come. One at a time:
    /// a host that does not answer must not hold up the others.
    pub fn retry_failed(&mut self, now: i64) {
        let Some(f) = self.failed.iter().find(|f| f.wanted.get() && f.retry_at.map_or(false, |t| now >= t)) else {
            return;
        };
        if self.failed.iter().any(|f| self.pending.contains(&f.url)) {
            return;
        }
        if Self::with_cstr(&f.url, |p| unsafe { nuvio_img_enqueue(p) }) == 1 {
            self.pending.push(f.url.clone());
        }
    }

    pub fn now_ms() -> i64 {
        unsafe { nuvio_img_now_ms() }
    }

    /// Collect finished images. Safe to call every frame; takes at most 8.
    pub fn pump(&mut self) {
        self.retry_failed(Self::now_ms());
        let mut taken_now = 0usize;
        let mut i = 0usize;
        while i < self.pending.len() && taken_now < 8 {
            let mut w: c_int = 0;
            let mut h: c_int = 0;
            let mut ptr: *mut u32 = core::ptr::null_mut();
            let mut result: c_int = -999;
            let taken = Self::with_cstr(&self.pending[i], |p| unsafe {
                nuvio_img_take(p, &mut w, &mut h, &mut ptr, &mut result)
            });
            if taken == 0 {
                i += 1;
                continue;
            }
            let url = self.pending.remove(i);
            if taken < 0 {
                continue; // dropped from the queue; the next draw asks again
            }
            taken_now += 1;
            if result == 0 && !ptr.is_null() && w > 0 && h > 0 {
                let count = (w as usize).saturating_mul(h as usize);
                let mut pixels = Vec::with_capacity(count);
                unsafe {
                    pixels.extend_from_slice(core::slice::from_raw_parts(ptr, count));
                    nuvio_image_free(ptr as *mut c_void);
                }
                self.failed.retain(|f| f.url != url);
                self.insert(&url, Texture::new(w as u32, h as u32, pixels));
                self.decode_ok = self.decode_ok.saturating_add(1);
            } else {
                if self.fail_log.len() < 16 {
                    self.fail_log.push((String::from(host_of(&url)), result));
                }
                self.mark_failed(&url, if result > DECODE_ERROR { Some(Self::now_ms()) } else { None });
                self.decode_fail = self.decode_fail.saturating_add(1);
            }
        }
    }

    /// Decode bytes synchronously via C stb_image and insert into the cache.
    pub fn seed_from_bytes(&mut self, url: &str, bytes: &[u8]) -> bool {
        let mut w: c_int = 0;
        let mut h: c_int = 0;
        let mut ptr: *mut u32 = core::ptr::null_mut();
        let rc = unsafe {
            nuvio_image_decode(bytes.as_ptr(), bytes.len() as c_int, &mut w, &mut h, &mut ptr)
        };
        if rc != 0 || ptr.is_null() || w <= 0 || h <= 0 {
            self.decode_fail = self.decode_fail.saturating_add(1);
            return false;
        }
        let count = (w as usize) * (h as usize);
        let mut pixels = Vec::with_capacity(count);
        unsafe {
            for k in 0..count {
                pixels.push(*ptr.add(k));
            }
            nuvio_image_free(ptr as *mut c_void);
        }
        self.insert(url, Texture::new(w as u32, h as u32, pixels));
        self.decode_ok = self.decode_ok.saturating_add(1);
        true
    }

    pub fn mark_used(&mut self, url: &str) {
        let _ = self.get(url);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn memory_bytes(&self) -> usize {
        self.entries.iter().map(|e| e.tex.byte_len()).sum()
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    #[allow(dead_code)]
    pub fn total_textures(&self) -> usize {
        self.entries.len() + self.pending.len()
    }
}

impl Default for ImageStore {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
fn _unused(_: c_uint) {}
