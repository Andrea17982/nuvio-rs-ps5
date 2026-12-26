//! Trailers, the way the TV app gets them (`InAppYouTubeExtractor.kt`): a visitor id
//! from the watch page, then the player API. The answer lists small pieces of video
//! and sound apart; they are joined into one transport stream file for the player.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};

use crate::bg::{self, Got, Work};
use crate::json::{self, Value};
use crate::{fs, net};

pub const PATH: &str = "/data/nuvio-rs/trailer.ts";
const MAX_BYTES: u64 = 150_000_000;
/// Pieces of video, each with its sound, that are fetched side by side.
const BATCH: usize = 5;
/// The first ones, before the picture starts.
const FIRST: usize = 3;
/// Not empty once `PATH` has everything; the helper waits for more until then.
const END: &str = "/data/nuvio-rs/trailer.end";

static mut VISITOR: String = String::new();
static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static RUNS: AtomicU32 = AtomicU32::new(0);
static SECONDS: AtomicU32 = AtomicU32::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);

extern "C" {
    fn usleep(us: u32) -> i32;
}

pub fn seconds() -> u32 {
    SECONDS.load(SeqCst)
}

/// What the player is told as the size: more than enough. The helper fills up
/// the rest with empty packets.
pub fn total() -> u64 {
    TOTAL.load(SeqCst)
}

/// The player is closed: no more downloads, and the file is emptied.
pub fn stop() {
    STOP.store(true, SeqCst);
    let _ = fs::write_file(END, b"1");
    if !BUSY.load(SeqCst) {
        let _ = fs::write_file(PATH, &[]);
    }
}

fn fetch(url: &str, max: usize) -> Option<Vec<u8>> {
    net::get(net::STREAMBUF_PORT, &net::streambuf_fetch_path(url), &[], 20, max).filter(|r| r.ok()).map(|r| r.body)
}

/// The id in "dQw4w9WgXcQ" or in a link to the video.
pub fn video_id(s: &str) -> Option<String> {
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let from = ["v=", "youtu.be/", "/embed/", "/shorts/"].iter().find_map(|m| s.find(m).map(|i| i + m.len()));
    let id = &s[from.unwrap_or(0)..];
    let id = &id[..id.find(|c| !fine(c)).unwrap_or(id.len())];
    (id.len() == 11).then(|| String::from(id))
}

pub fn visitor(page: &[u8]) -> Option<String> {
    const MARK: &[u8] = b"\"VISITOR_DATA\":\"";
    let at = page.windows(MARK.len()).position(|w| w == MARK)? + MARK.len();
    let len = page[at..].iter().take(600).position(|&b| b == b'"')?;
    net::percent_decode(core::str::from_utf8(&page[at..at + len]).ok()?)
}

fn request(id: &str, visitor: &str) -> String {
    let s = |v: &str| Value::String(String::from(v));
    let mut client = Vec::new();
    for (k, v) in [
        ("clientName", "VISIONOS"), ("clientVersion", "1.02"), ("deviceMake", "Apple"), ("deviceModel", "RealityDevice17,1"),
        ("osName", "visionOS"), ("osVersion", "26.5.23O471"), ("hl", "en"), ("gl", "US"),
    ] {
        client.push((k, s(v)));
    }
    if !visitor.is_empty() {
        client.push(("visitorData", s(visitor)));
    }
    json::to_string(&json::object(&[
        ("videoId", s(id)),
        ("contentCheckOk", json::boolean(true)),
        ("racyCheckOk", json::boolean(true)),
        ("context", json::object(&[("client", json::object(&client))])),
    ]))
}

// -- playlists ---------------------------------------------------------------

/// `KEY="value"` or `KEY=value` of a playlist line.
fn attr<'a>(line: &'a str, key: &str) -> &'a str {
    let mut rest = line.split_once(':').map_or("", |(_, r)| r);
    while let Some((k, r)) = rest.split_once('=') {
        let (v, next) = match r.strip_prefix('"') {
            Some(q) => q.split_once('"').unwrap_or((q, "")),
            None => r.split_at(r.find(',').unwrap_or(r.len())),
        };
        if k.trim_start_matches(',').trim() == key {
            return v;
        }
        rest = next;
    }
    ""
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub height: u32,
    pub bandwidth: u64,
    pub video: String,
    pub sound: String,
}

/// H.264 up to 1080p, best first, each with the original sound: many trailers
/// also carry voices dubbed by a machine, often listed first.
pub fn variants(master: &str) -> Vec<Variant> {
    let lines: Vec<&str> = master.lines().map(str::trim).collect();
    let sound = |group: &str| {
        lines
            .iter()
            .filter(|l| l.starts_with("#EXT-X-MEDIA:") && attr(l, "TYPE") == "AUDIO" && attr(l, "GROUP-ID") == group)
            .max_by_key(|l| {
                let name = attr(l, "NAME");
                (name.contains("original"), attr(l, "DEFAULT") == "YES", !name.contains("dubbed"))
            })
            .map(|l| String::from(attr(l, "URI")))
            .unwrap_or_default()
    };
    let mut out: Vec<Variant> = Vec::new();
    for w in lines.windows(2).filter(|w| w[0].starts_with("#EXT-X-STREAM-INF:") && w[1].starts_with("https://")) {
        let height = attr(w[0], "RESOLUTION").split('x').nth(1).and_then(|h| h.parse().ok()).unwrap_or(0);
        if attr(w[0], "CODECS").contains("avc1") && height > 0 && height <= 1088 {
            out.push(Variant {
                height,
                bandwidth: attr(w[0], "BANDWIDTH").parse().unwrap_or(0),
                video: String::from(w[1]),
                sound: sound(attr(w[0], "AUDIO")),
            });
        }
    }
    out.retain(|v| !v.sound.is_empty());
    out.sort_by_key(|v| core::cmp::Reverse((v.height, v.bandwidth)));
    out
}

/// Links of the pieces, and the length in ms.
pub fn pieces(list: &str) -> (Vec<String>, u64) {
    let ms = list.lines().filter_map(|l| l.trim().strip_prefix("#EXTINF:")).map(|l| (l.split(',').next().unwrap_or("").parse::<f64>().unwrap_or(0.0) * 1000.0) as u64).sum();
    (list.lines().map(str::trim).filter(|l| l.starts_with("https://")).map(String::from).collect(), ms)
}

// -- joining -----------------------------------------------------------------

const PACKET: usize = 188;
const PMT_PID: u16 = 0x1000;
const AUDIO_PID: u16 = 0x1F0;
const CLOCK: u64 = 90_000;

fn crc(data: &[u8]) -> u32 {
    data.iter().fold(0xFFFF_FFFF, |c, &b| {
        (0..8).fold(c ^ ((b as u32) << 24), |c, _| if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 })
    })
}

fn read_time(b: &[u8]) -> u64 {
    ((b[0] as u64 >> 1) & 7) << 30 | (b[1] as u64) << 22 | (b[2] as u64 >> 1) << 15 | (b[3] as u64) << 7 | b[4] as u64 >> 1
}

fn pid_of(p: &[u8]) -> u16 {
    ((p[1] as u16 & 0x1F) << 8) | p[2] as u16
}

/// Where the content of a packet starts.
fn body_at(p: &[u8]) -> usize {
    match p[3] & 0x30 {
        0x10 => 4,
        0x30 => (5 + p[4] as usize).min(PACKET),
        _ => PACKET,
    }
}

/// Writes the video packets as they are and puts the sound between them.
#[derive(Default)]
pub struct Joiner {
    pmt: Option<u16>,
    video: Option<u16>,
    clock_pid: u16,
    tables: u8,
    count: u8,
    /// Sound that is waiting for its place: time and frame.
    sound: Vec<(u64, Vec<u8>)>,
    pub frames: usize,
}

impl Joiner {
    /// ADTS frames, after a tag that says when the first one plays.
    fn add_sound(&mut self, d: &[u8]) {
        const TAG: &[u8] = b"com.apple.streaming.transportStreamTimestamp\0";
        let (mut at, mut start, mut samples) = (0usize, 0u64, 0u64);
        while at + 10 <= d.len() {
            if &d[at..at + 3] == b"ID3" {
                let len = d[at + 6..at + 10].iter().fold(0usize, |n, &b| n << 7 | (b & 0x7F) as usize);
                let end = (at + 10 + len).min(d.len());
                if let Some(i) = d[at..end].windows(TAG.len()).position(|w| w == TAG) {
                    let t = at + i + TAG.len();
                    if t + 8 <= end {
                        start = d[t..t + 8].iter().fold(0, |n, &b| n << 8 | b as u64);
                        samples = 0;
                    }
                }
                at = end;
                continue;
            }
            const RATES: [u64; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
            let len = ((d[at + 3] as usize & 3) << 11) | (d[at + 4] as usize) << 3 | d[at + 5] as usize >> 5;
            let rate = RATES.get((d[at + 2] >> 2 & 15) as usize).copied().unwrap_or(0);
            if d[at] != 0xFF || d[at + 1] & 0xF6 != 0xF0 || len < 8 || at + len > d.len() || rate == 0 {
                at += 1;
                continue;
            }
            self.sound.push((start + samples * CLOCK / rate, Vec::from(&d[at..at + len])));
            samples += 1024;
            at += len;
        }
    }

    fn section(&mut self, pid: u16, body: &[u8], out: &mut Vec<u8>) {
        let at = out.len();
        out.extend_from_slice(&[0x47, 0x40 | (pid >> 8) as u8, pid as u8, 0x10 | (self.tables & 15), 0]);
        out.extend_from_slice(body);
        out.extend_from_slice(&crc(body).to_be_bytes());
        out.resize(at + PACKET, 0xFF);
    }

    fn write_tables(&mut self, video: u16, out: &mut Vec<u8>) {
        let hi = |p: u16| 0xE0 | (p >> 8) as u8;
        let pat = [0, 0xB0, 13, 0, 1, 0xC1, 0, 0, 0, 1, hi(PMT_PID), PMT_PID as u8];
        self.section(0, &pat, out);
        let c = self.clock_pid;
        let pmt = [
            2, 0xB0, 23, 0, 1, 0xC1, 0, 0, hi(c), c as u8, 0xF0, 0,
            0x1B, hi(video), video as u8, 0xF0, 0,
            0x0F, hi(AUDIO_PID), AUDIO_PID as u8, 0xF0, 0,
        ];
        self.section(PMT_PID, &pmt, out);
        self.tables = self.tables.wrapping_add(1);
    }

    /// Up to four frames in one packet group.
    fn write_sound(&mut self, frames: &[(u64, Vec<u8>)], out: &mut Vec<u8>) {
        let t = frames[0].0;
        let size: usize = frames.iter().map(|f| f.1.len()).sum();
        let len = size + 8;
        let mut pes = Vec::with_capacity(size + 14);
        pes.extend_from_slice(&[0, 0, 1, 0xC0, (len >> 8) as u8, len as u8, 0x80, 0x80, 5]);
        pes.extend_from_slice(&[0x21 | (t >> 29 & 0x0E) as u8, (t >> 22) as u8, (t >> 14) as u8 | 1, (t >> 7) as u8, (t << 1) as u8 | 1]);
        for f in frames {
            pes.extend_from_slice(&f.1);
        }
        self.frames += frames.len();
        for (i, part) in pes.chunks(PACKET - 4).enumerate() {
            let fill = PACKET - 4 - part.len();
            let start = if i == 0 { 0x40 } else { 0 };
            out.extend_from_slice(&[0x47, start | (AUDIO_PID >> 8) as u8, AUDIO_PID as u8, if fill > 0 { 0x30 } else { 0x10 } | (self.count & 15)]);
            self.count = self.count.wrapping_add(1);
            if fill > 0 {
                out.push(fill as u8 - 1);
                if fill > 1 {
                    out.push(0);
                    out.resize(out.len() + fill - 2, 0xFF);
                }
            }
            out.extend_from_slice(part);
        }
    }

    fn sound_until(&mut self, t: u64, out: &mut Vec<u8>) {
        let n = self.sound.iter().position(|f| f.0 > t).unwrap_or(self.sound.len());
        let due: Vec<(u64, Vec<u8>)> = self.sound.drain(..n).collect();
        for group in due.chunks(4) {
            self.write_sound(group, out);
        }
    }

    pub fn add(&mut self, video: &[u8], sound: &[u8], out: &mut Vec<u8>) {
        self.add_sound(sound);
        for p in video.chunks_exact(PACKET).filter(|p| p[0] == 0x47) {
            let pid = pid_of(p);
            let at = body_at(p);
            let first = p[1] & 0x40 != 0;
            if pid == 0 {
                // Pointer, 8 bytes of header, then programs of 4 bytes.
                if let (true, Some(s)) = (first, p.get(at + 1 + p.get(at).copied().unwrap_or(0) as usize..)) {
                    if s.len() >= 12 {
                        self.pmt = Some(((s[10] as u16 & 0x1F) << 8) | s[11] as u16);
                    }
                }
                if let Some(v) = self.video {
                    self.write_tables(v, out);
                }
            } else if Some(pid) == self.pmt {
                if let (true, None, Some(s)) = (first, self.video, p.get(at + 1 + p.get(at).copied().unwrap_or(0) as usize..)) {
                    if s.len() >= 12 {
                        let end = (3 + ((s[1] as usize & 15) << 8 | s[2] as usize)).min(s.len()).saturating_sub(4);
                        self.clock_pid = ((s[8] as u16 & 0x1F) << 8) | s[9] as u16;
                        let mut i = 12 + ((s[10] as usize & 15) << 8 | s[11] as usize);
                        while i + 5 <= end {
                            if s[i] == 0x1B {
                                let v = ((s[i + 1] as u16 & 0x1F) << 8) | s[i + 2] as u16;
                                self.video = Some(v);
                                self.write_tables(v, out);
                                break;
                            }
                            i += 5 + ((s[i + 3] as usize & 15) << 8 | s[i + 4] as usize);
                        }
                    }
                }
            } else if Some(pid) == self.video {
                let b = &p[at..];
                if first && b.len() >= 19 && b[..3] == [0, 0, 1] {
                    let t = match b[7] >> 6 {
                        3 => Some(read_time(&b[14..19])),
                        2 => Some(read_time(&b[9..14])),
                        _ => None,
                    };
                    if let Some(t) = t {
                        self.sound_until(t, out);
                    }
                }
                out.extend_from_slice(p);
            }
        }
    }

    pub fn finish(&mut self, out: &mut Vec<u8>) {
        self.sound_until(u64::MAX, out);
    }
}

// -- all together ------------------------------------------------------------

struct Run {
    video: Vec<String>,
    sound: Vec<String>,
    at: usize,
    join: Joiner,
}

impl Run {
    /// Adds the next `n` pieces to the file. True when that was all.
    fn step(&mut self, n: usize) -> Result<bool, String> {
        let to = (self.at + n).min(self.video.len());
        let n = to - self.at;
        let jobs: Vec<Work> = self.video[self.at..to]
            .iter()
            .chain(&self.sound[self.at..to])
            .cloned()
            .map(|url| Box::new(move || fetch(&url, 16 << 20).or_else(|| fetch(&url, 16 << 20)).map_or(Got::Failed, Got::Bytes)) as Work)
            .collect();
        let got: Vec<Vec<u8>> = bg::run_all(0x7A00_0000 + RUNS.fetch_add(1, SeqCst), jobs, 45_000).into_iter().filter_map(|g| if let Got::Bytes(b) = g { Some(b) } else { None }).collect();
        if got.len() != n * 2 {
            return Err(format!("pieces missing at {}", self.at));
        }
        let mut out = Vec::with_capacity(got.iter().map(|b| b.len() + b.len() / 16).sum());
        for i in 0..n {
            self.join.add(&got[i], &got[i + n], &mut out);
        }
        self.at = to;
        let all = to == self.video.len();
        if all {
            self.join.finish(&mut out);
        }
        if STOP.load(SeqCst) || net::gave_up() {
            return Err(String::from("stopped"));
        }
        if !fs::append_file(PATH, &out) {
            return Err(String::from("file not writable"));
        }
        Ok(all)
    }
}

/// Fetches the start of the trailer into `PATH` and the rest while it plays.
/// The error says what went wrong, for the log.
pub fn prepare(id: &str) -> Result<String, String> {
    let e = |s: &str| String::from(s);
    // The last one may still be busy with its final pieces.
    stop();
    for _ in 0..600 {
        if !BUSY.load(SeqCst) || net::gave_up() {
            break;
        }
        unsafe { usleep(50_000) };
    }
    if BUSY.load(SeqCst) {
        return Err(e("the last trailer is still stopping"));
    }
    STOP.store(false, SeqCst);
    // Only ever used here, and one trailer is prepared at a time.
    let known = unsafe { &mut *core::ptr::addr_of_mut!(VISITOR) };
    if known.is_empty() {
        *known = visitor(&fetch("https://www.youtube.com/watch?v=dQw4w9WgXcQ&hl=en", 8 << 20).unwrap_or_default()).unwrap_or_default();
    }
    // Taken out, so a refusal leads to a new one next time.
    let who = core::mem::take(known);
    let path = net::streambuf_fetch_path("https://www.youtube.com/youtubei/v1/player");
    let r = net::post(net::STREAMBUF_PORT, &path, &[("X-Fwd-Content-Type", "application/json")], request(id, &who).as_bytes(), 20, 4 << 20).ok_or_else(|| e("no answer"))?;
    let v = json::parse_bytes(&r.body).map_err(|_| format!("answer {} not readable", r.status))?;
    let said = |k: &str| v.get("playabilityStatus").and_then(|p| p.get(k)).and_then(Value::as_str).unwrap_or("");
    let master = v
        .get("streamingData")
        .and_then(|s| s.get("hlsManifestUrl"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("refused: http={} visitor={} {} {}", r.status, !who.is_empty(), said("status"), said("reason")))?;
    *known = who;
    let text = |url: &str| fetch(url, 4 << 20).and_then(|b| String::from_utf8(b).ok());
    let all = variants(&text(master).ok_or_else(|| e("no list"))?);
    let mut chosen = None;
    for v in &all {
        let (video, ms) = pieces(&text(&v.video).ok_or_else(|| e("no list of pieces"))?);
        if !video.is_empty() && v.bandwidth / 8 * ms / 1000 <= MAX_BYTES {
            chosen = Some((v, video, ms));
            break;
        }
    }
    let (v, video, ms) = chosen.ok_or_else(|| format!("nothing fits, {} versions", all.len()))?;
    let (sound, _) = pieces(&text(&v.sound).ok_or_else(|| e("no list of sound"))?);
    if sound.len() != video.len() {
        return Err(format!("{} pieces of video, {} of sound", video.len(), sound.len()));
    }
    if !fs::write_file(PATH, &[]) || !fs::write_file(END, &[]) {
        return Err(e("file not writable"));
    }
    SECONDS.store((ms / 1000) as u32, SeqCst);
    TOTAL.store((v.bandwidth * ms / 8000 * 12 / 10 + 2_000_000) / PACKET as u64 * PACKET as u64, SeqCst);
    let said = format!("{}p {} s, {} pieces", v.height, ms / 1000, video.len());
    let mut run = Run { video, sound, at: 0, join: Joiner::default() };
    let all = run.step(FIRST)?;
    if run.join.frames == 0 || run.join.video.is_none() {
        return Err(e("pieces not understood"));
    }
    if all {
        let _ = fs::write_file(END, b"1");
        return Ok(said);
    }
    BUSY.store(true, SeqCst);
    bg::submit(bg::Slot::Streams, 0, 0, true, Box::new(move || {
        while let Ok(false) = run.step(BATCH) {}
        if STOP.load(SeqCst) {
            let _ = fs::write_file(PATH, &[]);
        }
        let _ = fs::write_file(END, b"1");
        BUSY.store(false, SeqCst);
        Got::Failed
    }));
    Ok(said)
}
