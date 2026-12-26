//! Films on a connected drive: the folder list and where each film was left.
//! The streaming helper reads the drive (`/files/list`, `/files/get`), the app
//! only talks to the helper.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::json::{self, Value};

pub const MARKS_PATH: &str = "/data/nuvio-rs/files.json";
const DRIVES: &str = "/mnt";
const MAX_MARKS: usize = 300;
/// Shorter views are not worth resuming; the same limits as for streams.
const MIN_POS_MS: i64 = 30_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileItem {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

pub struct Listing {
    pub items: Vec<FileItem>,
    pub more: bool,
}

/// How far a film was watched. `pos_ms` is 0 once it is finished.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub key: String,
    pub pos_ms: i64,
    pub dur_ms: i64,
}

#[derive(Default)]
pub struct Files {
    /// Empty for the list of drives.
    pub path: String,
    pub items: Vec<FileItem>,
    pub idx: usize,
    pub more: bool,
    pub loading: bool,
    /// The main loop asks for this folder.
    pub dirty: bool,
    pub error: &'static str,
    /// The folder we came out of gets the focus.
    came_from: String,
    /// Most recent first.
    pub marks: Vec<Mark>,
    /// The film in the player, as a key.
    pub playing: Option<String>,
}

impl Files {
    pub fn open(&mut self, path: &str) {
        self.path = String::from(path);
        self.came_from.clear();
        self.reload();
    }

    pub fn reload(&mut self) {
        self.items.clear();
        self.idx = 0;
        self.more = false;
        self.error = "";
        self.loading = true;
        self.dirty = true;
    }

    pub fn result(&mut self, got: Result<Listing, &'static str>) {
        self.loading = false;
        match got {
            Ok(mut l) => {
                l.items.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| natural(&a.name, &b.name)));
                self.items = l.items;
                self.more = l.more;
                self.idx = self.items.iter().position(|i| i.name == self.came_from).unwrap_or(0);
            }
            Err(e) => self.error = e,
        }
    }

    pub fn full_path(&self, i: &FileItem) -> String {
        format!("{}/{}", if self.path.is_empty() { DRIVES } else { self.path.as_str() }, i.name)
    }

    pub fn enter(&mut self) {
        if let Some(i) = self.items.get(self.idx).filter(|i| i.dir) {
            let p = self.full_path(i);
            self.open(&p);
        }
    }

    /// One folder up. False on the list of drives.
    pub fn leave(&mut self) -> bool {
        if self.path.is_empty() {
            return false;
        }
        let at = self.path.rfind('/').unwrap_or(0);
        let name = String::from(&self.path[at + 1..]);
        let up = String::from(if &self.path[..at] == DRIVES { "" } else { &self.path[..at] });
        self.open(&up);
        self.came_from = name;
        true
    }

    /// Without the drive number, so a film is known again in another USB port.
    pub fn key(&self, i: &FileItem) -> String {
        let full = self.full_path(i);
        let inside = full.splitn(4, '/').nth(3).unwrap_or("");
        format!("{}|{}", inside, i.size)
    }

    pub fn mark(&self, key: &str) -> Option<&Mark> {
        self.marks.iter().find(|m| m.key == key)
    }

    /// "USB drive 1 / Films / 2024"
    pub fn heading(&self) -> String {
        let mut parts = self.path.split('/').skip(2);
        let mut out = match parts.next() {
            Some(d) => drive_label(d),
            None => return String::from("USB drive"),
        };
        for p in parts {
            out.push_str("  /  ");
            out.push_str(p);
        }
        out
    }

    /// True when there is something to save.
    pub fn record(&mut self, pos_ms: i64, dur_ms: i64, ended: bool) -> bool {
        let key = match &self.playing {
            Some(k) => k.clone(),
            None => return false,
        };
        let finished = ended || (dur_ms > 0 && pos_ms >= dur_ms / 100 * 92);
        if !finished && pos_ms < MIN_POS_MS {
            return false;
        }
        self.marks.retain(|m| m.key != key);
        self.marks.insert(0, Mark { key, pos_ms: if finished { 0 } else { pos_ms }, dur_ms });
        self.marks.truncate(MAX_MARKS);
        true
    }

    pub fn load_marks(&mut self) {
        self.marks = parse_marks(&crate::fs::read_file(MARKS_PATH, 1024 * 1024).unwrap_or_default());
    }

    pub fn save_marks(&self) -> bool {
        crate::fs::write_file_str(MARKS_PATH, &marks_json(&self.marks))
    }
}

pub fn marks_json(marks: &[Mark]) -> String {
    let list = marks
        .iter()
        .map(|m| json::object(&[("file", json::s(&m.key)), ("pos", json::num(m.pos_ms as f64)), ("dur", json::num(m.dur_ms as f64))]))
        .collect();
    json::to_string(&json::array(list))
}

pub fn parse_marks(body: &[u8]) -> Vec<Mark> {
    let v = json::parse_bytes(body).unwrap_or(Value::Null);
    let ms = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as i64;
    v.as_array()
        .unwrap_or(&[])
        .iter()
        .filter_map(|m| Some(Mark { key: String::from(m.get("file")?.as_str()?), pos_ms: ms(m, "pos"), dur_ms: ms(m, "dur") }))
        .collect()
}

pub fn parse_listing(body: &[u8]) -> Option<Listing> {
    let v = json::parse_bytes(body).ok()?;
    let items = v
        .get("items")?
        .as_array()?
        .iter()
        .filter_map(|i| {
            Some(FileItem {
                name: String::from(i.get("n")?.as_str()?),
                dir: i.get("d").and_then(Value::as_bool).unwrap_or(false),
                size: i.get("s").and_then(Value::as_u64).unwrap_or(0),
            })
        })
        .collect();
    Some(Listing { items, more: v.get("more").and_then(Value::as_bool).unwrap_or(false) })
}

/// "usb0" is what the PS5 calls it.
pub fn drive_label(name: &str) -> String {
    let n = name.get(3..).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0) + 1;
    if name.starts_with("ext") {
        return String::from("Extended storage");
    }
    format!("USB drive {}", n)
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 => (&name[..at], &name[at + 1..]),
        _ => (name, ""),
    }
}

/// The file name as a title: "The.Matrix.1999.mkv" is "The Matrix 1999".
pub fn title(name: &str) -> String {
    let (stem, _) = split_name(name);
    if stem.contains(' ') {
        return String::from(stem);
    }
    stem.chars().map(|c| if c == '.' || c == '_' { ' ' } else { c }).collect()
}

pub fn kind(name: &str) -> String {
    split_name(name).1.to_uppercase()
}

pub fn size_text(bytes: u64) -> String {
    let mb = bytes >> 20;
    if mb >= 1024 {
        let tenths = bytes / ((1 << 30) / 10);
        format!("{}.{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{} MB", mb.max(1))
    }
}

/// "Episode 2" before "Episode 10", capitals do not matter.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let mut num = |it: &mut core::iter::Peekable<core::str::Chars<'_>>| {
                    let mut n = 0u64;
                    while let Some(d) = it.peek().and_then(|c| c.to_digit(10)) {
                        n = n.saturating_mul(10).saturating_add(d as u64);
                        it.next();
                    }
                    n
                };
                let (m, n) = (num(&mut x), num(&mut y));
                if m != n {
                    return m.cmp(&n);
                }
            }
            (Some(p), Some(q)) => {
                let o = p.to_lowercase().cmp(q.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}
