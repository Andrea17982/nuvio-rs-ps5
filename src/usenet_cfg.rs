//! Built-in Usenet configuration model & /probe response parser for nuvio-rs.
//! Designed for setup on the console, without ever hardcoding or logging real credentials.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexerEntry {
    pub name: String,
    pub url: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsenetConfig {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub conns: u8,
    pub username: String,
    pub password_set: bool,
    pub indexers: Vec<IndexerEntry>,
}

impl Default for UsenetConfig {
    fn default() -> Self {
        Self {
            host: String::from("news.example.com"),
            port: 563,
            tls: true,
            conns: 10,
            username: String::new(),
            password_set: false,
            indexers: Vec::new(),
        }
    }
}

impl UsenetConfig {
    /// Validate basic NNTP parameters before saving to /data/usenet/config.json.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.host.trim().is_empty() || self.host.contains(' ') {
            return Err("INVALID NNTP HOST");
        }
        if self.port == 0 {
            return Err("INVALID NNTP PORT");
        }
        if self.conns == 0 || self.conns > 50 {
            return Err("CONNECTIONS MUST BE 1-50");
        }
        Ok(())
    }

    /// Cycle common NNTP connection counts (6 -> 8 -> 10 -> 12 -> 16 -> 20).
    pub fn cycle_conns(&mut self) {
        self.conns = match self.conns {
            0..=5 => 6,
            6..=7 => 8,
            8..=9 => 10,
            10..=11 => 12,
            12..=15 => 16,
            16..=19 => 20,
            _ => 6,
        };
    }

    /// Toggle TLS (563 <-> 119).
    pub fn toggle_tls(&mut self) {
        self.tls = !self.tls;
        if self.tls && self.port == 119 {
            self.port = 563;
        } else if !self.tls && self.port == 563 {
            self.port = 119;
        }
    }

    /// Masked display label for UI rendering (never reveals password).
    pub fn password_mask(&self) -> &'static str {
        if self.password_set {
            "******** (CONFIGURED)"
        } else {
            "(NOT SET)"
        }
    }

    /// Build a redacted JSON representation (never writes raw secret unless supplied at runtime).
    pub fn to_status_json(&self) -> String {
        format!(
            "{{\"host\":\"{}\",\"port\":{},\"tls\":{},\"conns\":{},\"indexers\":{}}}",
            self.host,
            self.port,
            self.tls,
            self.conns,
            self.indexers.len()
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsenetHealth {
    pub ok: bool,
    pub configured: bool,
    pub conns: u8,
    pub indexers_count: u8,
    pub host_label: String,
    pub version: String,
}

fn find_json_bool(body: &[u8], key: &[u8]) -> Option<bool> {
    let pos = find_after_colon(body, key)?;
    if body[pos..].starts_with(b"true") {
        Some(true)
    } else if body[pos..].starts_with(b"false") {
        Some(false)
    } else {
        None
    }
}

fn find_json_u64(body: &[u8], key: &[u8]) -> Option<u64> {
    let mut pos = find_after_colon(body, key)?;
    let mut val: u64 = 0;
    let mut any = false;
    while pos < body.len() && body[pos].is_ascii_digit() {
        val = val * 10 + (body[pos] - b'0') as u64;
        any = true;
        pos += 1;
    }
    if any { Some(val) } else { None }
}

fn find_json_str(body: &[u8], key: &[u8]) -> Option<String> {
    let pos = find_after_colon(body, key)?;
    if pos >= body.len() || body[pos] != b'"' {
        return None;
    }
    let mut s = String::new();
    let mut i = pos + 1;
    while i < body.len() && body[i] != b'"' {
        let b = body[i];
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        }
        i += 1;
    }
    Some(s)
}

fn find_after_colon(body: &[u8], key: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i + key.len() + 2 < body.len() {
        if &body[i..i + key.len()] == key {
            let mut j = i + key.len();
            while j < body.len() && matches!(body[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if j < body.len() && body[j] == b':' {
                j += 1;
                while j < body.len() && matches!(body[j], b' ' | b'\t' | b'\r' | b'\n') {
                    j += 1;
                }
                return Some(j);
            }
        }
        i += 1;
    }
    None
}

/// Parse ps5-usenet `/health` JSON without leaking any secrets (server only returns non-secret metadata).
pub fn parse_health(body: &[u8]) -> UsenetHealth {
    UsenetHealth {
        ok: find_json_bool(body, b"\"ok\"").unwrap_or(false),
        configured: find_json_bool(body, b"\"configured\"").unwrap_or(false),
        conns: find_json_u64(body, b"\"conns\"").unwrap_or(0) as u8,
        indexers_count: find_json_u64(body, b"\"indexers\"").unwrap_or(0) as u8,
        host_label: find_json_str(body, b"\"host\"").unwrap_or_default(),
        version: find_json_str(body, b"\"version\"").unwrap_or_default(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeResult {
    pub ok: bool,
    pub banner_code: u16,
    pub auth_code: u16,
    pub handshake_ms: u32,
}

/// Parse ps5-usenet `/probe` JSON.
pub fn parse_probe(body: &[u8]) -> ProbeResult {
    ProbeResult {
        ok: find_json_bool(body, b"\"ok\"").unwrap_or(false),
        banner_code: find_json_u64(body, b"\"banner_code\"").unwrap_or(0) as u16,
        auth_code: find_json_u64(body, b"\"auth_code\"").unwrap_or(0) as u16,
        handshake_ms: find_json_u64(body, b"\"handshake_ms\"").unwrap_or(0) as u32,
    }
}
