//! Movement on the details page: what is there glides to its new place, what is
//! new fades in (`animateContentSize` and `AnimatedVisibility` of HeroSection.kt).

use alloc::string::String;
use alloc::vec::Vec;

const MOVE_MS: f32 = 520.0;
const FADE_MS: f32 = 420.0;
const LONG_AGO: u32 = 100_000;

/// Starts soft, ends softer.
fn curve(t: f32) -> f32 {
    let t = t.max(0.0).min(1.0);
    let u = 1.0 - t;
    let out = 1.0 - u * u * u;
    let both = t * t * (3.0 - 2.0 * t);
    (out + both) * 0.5
}

fn part(now: u32, t0: u32, ms: f32) -> f32 {
    (now.wrapping_sub(t0) as i32).max(0) as f32 / ms
}

#[derive(Default)]
pub struct Ease {
    from: f32,
    to: f32,
    t0: u32,
    set: bool,
}

impl Ease {
    fn at(&self, now: u32) -> f32 {
        self.from + (self.to - self.from) * curve(part(now, self.t0, MOVE_MS))
    }

    /// Where it is now, on its way to `to`.
    pub fn go(&mut self, to: usize, now: u32, jump: bool, moving: &mut bool) -> usize {
        let to = to as f32;
        if jump || !self.set {
            *self = Ease { from: to, to, t0: now, set: true };
        } else if to != self.to {
            *self = Ease { from: self.at(now), to, t0: now, set: true };
        }
        *moving |= self.from != self.to && part(now, self.t0, MOVE_MS) < 1.0;
        (self.at(now) + 0.5) as usize
    }
}

/// A line or button that can appear later than the page.
#[derive(Default)]
pub struct Block {
    pos: Ease,
    what: String,
    t0: u32,
    /// It was not there before: it comes in from below instead of blending.
    fresh: bool,
    /// How it looked when it last stood still, and what it blends from.
    last: Shot,
    old: Shot,
}

/// A piece of the screen.
#[derive(Default)]
struct Shot {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    px: Vec<u32>,
}

impl Shot {
    fn at(&self, x: usize, y: usize) -> Option<u32> {
        if self.px.is_empty() || x < self.x || y < self.y || x >= self.x + self.w || y >= self.y + self.h {
            return None;
        }
        self.px.get((y - self.y) * self.w + x - self.x).copied()
    }
}

impl Block {
    /// Its place, and how much of it shows (0 to 256).
    pub fn go(&mut self, what: &str, to: usize, now: u32, delay: u32, rise: usize, jump: bool, moving: &mut bool) -> (usize, u32) {
        let fresh = self.what.is_empty();
        if jump {
            self.t0 = now.wrapping_sub(LONG_AGO);
            self.old = Shot::default();
            self.last = Shot::default();
        } else if self.what != what {
            self.fresh = fresh;
            self.t0 = if fresh { now.wrapping_add(delay) } else { now };
            // What is kept may belong to the title before this one.
            let last = core::mem::take(&mut self.last);
            self.old = if fresh { Shot::default() } else { last };
        }
        if self.what != what {
            self.what = String::from(what);
        }
        let pos = self.pos.go(to, now, jump || fresh, moving);
        if what.is_empty() {
            return (pos, 0);
        }
        let shown = (curve(part(now, self.t0, FADE_MS)) * 256.0) as u32;
        *moving |= shown < 256;
        let shown = shown.min(256);
        let low = if self.fresh { rise * (256 - shown as usize) / 256 } else { 0 };
        (pos + low, shown)
    }

    /// After it was drawn in this box: lets only a part show, over what was there.
    pub fn show(&mut self, fb: &mut [u32], base: &[u32], stride: usize, x: usize, y: usize, w: usize, h: usize, shown: u32) {
        let w = w.min(stride.saturating_sub(x));
        let h = h.min((fb.len().min(base.len()) / stride).saturating_sub(y));
        if shown >= 256 {
            self.old.px.clear();
            self.last = Shot { x, y, w, h, px: Vec::with_capacity(w * h) };
            for row in y..y + h {
                self.last.px.extend_from_slice(&fb[row * stride + x..row * stride + x + w]);
            }
            return;
        }
        for row in y..y + h {
            for col in x..x + w {
                let at = row * stride + col;
                fb[at] = mix(self.old.at(col, row).unwrap_or(base[at]), fb[at], shown);
            }
        }
        // Where only the old one was.
        let o = &self.old;
        if !o.px.is_empty() {
            for row in o.y..o.y + o.h {
                for col in o.x..o.x + o.w {
                    if row >= y && row < y + h && col >= x && col < x + w {
                        continue;
                    }
                    if let (Some(p), Some(b)) = (fb.get_mut(row * stride + col), o.at(col, row)) {
                        *p = mix(b, *p, shown);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Hero {
    /// The title these belong to.
    pub idx: Option<usize>,
    pub moving: bool,
    pub head: Ease,
    pub play_w: Ease,
    pub logo: Block,
    pub trailer: Block,
    pub credit: Block,
    pub story: Block,
    pub info: Block,
    pub badges: Block,
    pub key: String,
    scene: Vec<u32>,
    before: Vec<u32>,
    /// What is on the screen behind the text.
    pub base: Vec<u32>,
    t0: u32,
}

impl Hero {
    /// The finished backdrop changed: fade to it, unless it is another title.
    pub fn set_scene(&mut self, key: &str, picture: &[u32], now: u32, jump: bool) {
        self.key = String::from(key);
        let fade = !jump && self.base.len() == picture.len();
        if fade {
            self.before.clear();
            self.before.extend_from_slice(&self.base);
        } else {
            self.before = Vec::new();
            self.base.clear();
            self.base.extend_from_slice(picture);
        }
        self.scene.clear();
        self.scene.extend_from_slice(picture);
        self.t0 = now;
    }

    pub fn backdrop(&mut self, now: u32) {
        if self.before.is_empty() {
            return;
        }
        let shown = (curve(part(now, self.t0, FADE_MS)) * 256.0) as u32;
        if shown < 256 {
            self.moving = true;
            for ((b, &old), &new) in self.base.iter_mut().zip(&self.before).zip(&self.scene) {
                *b = mix(old, new, shown);
            }
        } else {
            self.base.copy_from_slice(&self.scene);
            self.before = Vec::new();
        }
    }
}

/// `t` from 0 (all `a`) to 256 (all `b`).
#[inline(always)]
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let u = 256 - t;
    let rb = (((a & 0x00FF_00FF) * u + (b & 0x00FF_00FF) * t) >> 8) & 0x00FF_00FF;
    let g = (((a & 0x0000_FF00) * u + (b & 0x0000_FF00) * t) >> 8) & 0x0000_FF00;
    0xFF00_0000 | rb | g
}
