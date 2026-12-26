//! Small QR encoder for sign-in screens: byte mode, error level L, versions 1-10
//! (up to 271 bytes, plenty for a sign-in link).

use alloc::vec;
use alloc::vec::Vec;

const ECC_PER_BLOCK: [usize; 10] = [7, 10, 15, 20, 26, 18, 20, 24, 30, 18];
const BLOCKS: [usize; 10] = [1, 1, 1, 1, 1, 2, 2, 2, 2, 4];
const TOTAL: [usize; 10] = [26, 44, 70, 100, 134, 172, 196, 242, 292, 346];
const ALIGN: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

#[derive(Clone, Debug)]
pub struct QrCode {
    pub size: usize,
    modules: Vec<bool>,
}

struct Canvas {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Canvas {
    fn set(&mut self, x: usize, y: usize, on: bool) {
        let i = y * self.size + x;
        self.dark[i] = on;
        self.fixed[i] = true;
    }

    fn finder(&mut self, cx: i32, cy: i32) {
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let (x, y) = (cx + dx, cy + dy);
                if x >= 0 && y >= 0 && (x as usize) < self.size && (y as usize) < self.size {
                    let d = dx.abs().max(dy.abs());
                    self.set(x as usize, y as usize, d != 2 && d != 4);
                }
            }
        }
    }

    fn format_bits(&mut self, mask: u32) {
        let data = (1 << 3) | mask; // level L = 0b01
        let mut rem = data;
        for _ in 0..10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
        }
        let bits = ((data << 10) | rem) ^ 0x5412;
        let bit = |i: usize| (bits >> i) & 1 != 0;
        for i in 0..6 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        let n = self.size;
        for i in 0..8 {
            self.set(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, n - 15 + i, bit(i));
        }
        self.set(8, n - 8, true);
    }
}

fn gf_mul(x: u8, y: u8) -> u8 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= (((y >> i) & 1) as u32) * x as u32;
    }
    z as u8
}

fn rs_divisor(degree: usize) -> Vec<u8> {
    let mut out = vec![0u8; degree];
    out[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            out[j] = gf_mul(out[j], root);
            if j + 1 < degree {
                out[j] ^= out[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    out
}

fn rs_remainder(data: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; divisor.len()];
    for &b in data {
        let factor = b ^ out.remove(0);
        out.push(0);
        for (o, d) in out.iter_mut().zip(divisor) {
            *o ^= gf_mul(*d, factor);
        }
    }
    out
}

fn masked(mask: u32, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3) % 2 == 0,
        _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
    }
}

/// Simplified penalty: long runs and solid 2x2 blocks (what hurts scanning most).
fn penalty(size: usize, m: &[bool]) -> usize {
    let mut score = 0usize;
    for a in 0..size {
        for vertical in [false, true] {
            let at = |b: usize| if vertical { m[b * size + a] } else { m[a * size + b] };
            let mut run = 1usize;
            for b in 1..size {
                if at(b) == at(b - 1) {
                    run += 1;
                    if run == 5 {
                        score += 3;
                    } else if run > 5 {
                        score += 1;
                    }
                } else {
                    run = 1;
                }
            }
        }
    }
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let c = m[y * size + x];
            if c == m[y * size + x + 1] && c == m[(y + 1) * size + x] && c == m[(y + 1) * size + x + 1] {
                score += 3;
            }
        }
    }
    score
}

impl QrCode {
    pub fn dark(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }

    pub fn encode(text: &str) -> Option<QrCode> {
        let bytes = text.as_bytes();
        let v = (0..10).find(|&v| {
            let cap = TOTAL[v] - ECC_PER_BLOCK[v] * BLOCKS[v];
            bytes.len() + if v < 9 { 2 } else { 3 } <= cap
        })?;
        let cap = TOTAL[v] - ECC_PER_BLOCK[v] * BLOCKS[v];

        // Data bits: mode 0100, length, payload, terminator, pad bytes.
        let mut bits: Vec<bool> = Vec::with_capacity(cap * 8);
        let mut put = |val: usize, n: usize| {
            for i in (0..n).rev() {
                bits.push((val >> i) & 1 != 0);
            }
        };
        put(4, 4);
        put(bytes.len(), if v < 9 { 8 } else { 16 });
        for &b in bytes {
            put(b as usize, 8);
        }
        put(0, 4);
        let mut data: Vec<u8> = bits
            .chunks(8)
            .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &b)| a | ((b as u8) << (7 - i))))
            .collect();
        data.truncate(cap);
        let mut pad = 0xECu8;
        while data.len() < cap {
            data.push(pad);
            pad ^= 0xEC ^ 0x11;
        }

        // Split in blocks, add error correction, interleave.
        let nb = BLOCKS[v];
        let ecc_len = ECC_PER_BLOCK[v];
        let short_blocks = nb - TOTAL[v] % nb;
        let short_len = TOTAL[v] / nb - ecc_len;
        let div = rs_divisor(ecc_len);
        let mut blocks: Vec<(&[u8], Vec<u8>)> = Vec::new();
        let mut off = 0usize;
        for i in 0..nb {
            let len = short_len + if i < short_blocks { 0 } else { 1 };
            let d = &data[off..off + len];
            off += len;
            blocks.push((d, rs_remainder(d, &div)));
        }
        let mut code: Vec<u8> = Vec::with_capacity(TOTAL[v]);
        for i in 0..=short_len {
            for (d, _) in &blocks {
                if let Some(&b) = d.get(i) {
                    code.push(b);
                }
            }
        }
        for i in 0..ecc_len {
            for (_, e) in &blocks {
                code.push(e[i]);
            }
        }

        // Function patterns.
        let size = v * 4 + 21;
        let mut c = Canvas { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
        for i in 0..size {
            c.set(6, i, i % 2 == 0);
            c.set(i, 6, i % 2 == 0);
        }
        c.finder(3, 3);
        c.finder(size as i32 - 4, 3);
        c.finder(3, size as i32 - 4);
        let al = ALIGN[v];
        for (i, &ax) in al.iter().enumerate() {
            for (j, &ay) in al.iter().enumerate() {
                let last = al.len() - 1;
                if (i == 0 && j == 0) || (i == 0 && j == last) || (i == last && j == 0) {
                    continue;
                }
                for dy in 0..5usize {
                    for dx in 0..5usize {
                        let ring = dx == 0 || dx == 4 || dy == 0 || dy == 4 || (dx == 2 && dy == 2);
                        c.set(ax + dx - 2, ay + dy - 2, ring);
                    }
                }
            }
        }
        c.format_bits(0);
        let ver = v + 1;
        if ver >= 7 {
            let mut rem = ver as u32;
            for _ in 0..12 {
                rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
            }
            let vb = ((ver as u32) << 12) | rem;
            for i in 0..18usize {
                let on = (vb >> i) & 1 != 0;
                let (a, b) = (size - 11 + i % 3, i / 3);
                c.set(a, b, on);
                c.set(b, a, on);
            }
        }

        // Zigzag data placement.
        let mut i = 0usize;
        let mut right = size as i32 - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let upward = (right + 1) & 2 == 0;
                    let y = if upward { size - 1 - vert } else { vert };
                    if !c.fixed[y * size + x] && i < code.len() * 8 {
                        c.dark[y * size + x] = (code[i >> 3] >> (7 - (i & 7))) & 1 != 0;
                        i += 1;
                    }
                }
            }
            right -= 2;
        }

        let mut best: Option<(usize, Vec<bool>)> = None;
        for mask in 0..8u32 {
            c.format_bits(mask);
            let mut m = c.dark.clone();
            for y in 0..size {
                for x in 0..size {
                    if !c.fixed[y * size + x] && masked(mask, x, y) {
                        m[y * size + x] = !m[y * size + x];
                    }
                }
            }
            let s = penalty(size, &m);
            if best.as_ref().map_or(true, |(b, _)| s < *b) {
                best = Some((s, m));
            }
        }
        best.map(|(_, modules)| QrCode { size, modules })
    }
}
