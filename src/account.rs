//! Nuvio account: QR sign-in and add-on sync, translated from Nuvio Android TV
//! (`AuthManager.kt`, `AccountViewModel.kt`, `AddonSyncService.kt`, `ProfileSyncService.kt`).
//!
//! Reading is always on. The only things written are the ones in `share::Op`, and
//! those exist only while "Sync changes to your account" is on.
//!
//! PRIVACY: tokens, the device nonce and add-on links are secrets. Never log them.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{self, Value};
use crate::net;
use crate::share::{self, Op, SavedItem, What};

pub const ACCOUNT_PATH: &str = "/data/nuvio-rs/account.json";
/// Tells the TV which device a change came from. Random, says nothing about the owner.
const CLIENT_PATH: &str = "/data/nuvio-rs/client_id";
const SERVER: &str = "https://api.nuvio.tv";
const LINK_PAGE: &str = "https://nuvio.tv/link";
/// The app's public (anonymous) key: it identifies the app, not a person.
const PUBLIC_KEY: &str = include_str!("nuvio_public_key.txt");
const MAX_BODY: usize = 2 * 1024 * 1024;

const OFFLINE: &str = "Could not reach Nuvio. Check the connection.";
pub const SIGNED_OUT: &str = "Your sign-in is no longer valid. Sign in again.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    pub access: String,
    pub refresh: String,
    pub email: String,
    /// Chosen profile; 0 until one is picked.
    pub profile: u32,
    pub profile_name: String,
    /// As of the last sync, so "Who's watching?" can open at once.
    pub profiles: Vec<Profile>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub index: u32,
    pub name: String,
    pub color: u32,
    /// Link of the picture; until the list was read, the id of one of Nuvio's own.
    pub avatar: String,
    pub uses_primary_addons: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteAddon {
    pub url: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SyncData {
    pub profiles: Vec<Profile>,
    /// `None` when a profile has to be picked first.
    pub addons: Option<Vec<RemoteAddon>>,
    /// `None` when it could not be read: what is on this PS5 stays.
    pub watch: Option<WatchData>,
    pub library: Option<Vec<SavedItem>>,
    /// What was sent on the way, and what went wrong with it.
    pub sent: Vec<u32>,
    pub send_error: String,
}

/// A position or a finished episode, watched on any device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchRow {
    pub id: String,
    pub series: bool,
    pub season: u16,
    pub episode: u16,
    pub pos_ms: i64,
    pub dur_ms: i64,
    /// Unix milliseconds.
    pub at: i64,
}

impl WatchRow {
    /// WatchProgress.COMPLETED_THRESHOLD
    pub fn completed(&self) -> bool {
        self.dur_ms > 0 && self.pos_ms >= self.dur_ms / 10 * 9
    }
}

#[derive(Clone, Debug, Default)]
pub struct WatchData {
    pub progress: Vec<WatchRow>,
    pub watched: Vec<WatchRow>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoginSession {
    pub device_code: String,
    pub user_code: String,
    pub page: String,
    pub qr_url: String,
    pub nonce: String,
    /// Unix seconds, 0 when unknown.
    pub expires_at: i64,
    pub interval_sec: u32,
}

pub enum LoginStep {
    Pending,
    Ended(&'static str),
    SignedIn(Account),
}

impl Account {
    pub fn signed_in(&self) -> bool {
        !self.refresh.is_empty()
    }

    pub fn to_json(&self) -> String {
        json::to_string(&json::object(&[
            ("access", json::s(&self.access)),
            ("refresh", json::s(&self.refresh)),
            ("email", json::s(&self.email)),
            ("profile", json::num(self.profile as f64)),
            ("profile_name", json::s(&self.profile_name)),
            ("profiles", json::array(self.profiles.iter().map(|p| json::object(&[
                ("index", json::num(p.index as f64)),
                ("name", json::s(&p.name)),
                ("color", json::num(p.color as f64)),
                ("avatar", json::s(&p.avatar)),
                ("primary", json::boolean(p.uses_primary_addons)),
                ("locked", json::boolean(p.locked)),
            ])).collect())),
        ]))
    }

    pub fn from_json(body: &[u8]) -> Self {
        let v = json::parse_bytes(body).unwrap_or(Value::Null);
        Self {
            access: text(&v, "access"),
            refresh: text(&v, "refresh"),
            email: text(&v, "email"),
            profile: v.get("profile").and_then(Value::as_u64).unwrap_or(0).min(1000) as u32,
            profile_name: text(&v, "profile_name"),
            profiles: v.get("profiles").and_then(Value::as_array).unwrap_or(&[]).iter().map(|p| {
                let n = |k: &str| p.get(k).and_then(Value::as_u64).unwrap_or(0);
                let b = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
                Profile { index: n("index").min(1000) as u32, name: text(p, "name"), color: n("color") as u32, avatar: text(p, "avatar"), uses_primary_addons: b("primary"), locked: b("locked") }
            }).collect(),
        }
    }

    pub fn load() -> Self {
        Self::from_json(&crate::fs::read_file(ACCOUNT_PATH, 65536).unwrap_or_default())
    }

    pub fn save(&self) -> bool {
        crate::fs::write_file_str(ACCOUNT_PATH, &self.to_json())
    }
}

fn text(v: &Value, key: &str) -> String {
    String::from(v.get(key).and_then(Value::as_str).unwrap_or("").trim())
}

// ---------------------------------------------------------------------------
// HTTP through the local proxy
// ---------------------------------------------------------------------------

fn call(method: &str, path: &str, token: &str, body: &str) -> Option<net::HttpResponse> {
    let target = net::streambuf_fetch_path(&format!("{}{}", SERVER, path));
    let bearer = format!("Bearer {}", token);
    let mut headers: Vec<(&str, &str)> = Vec::new();
    headers.push(("X-Fwd-apikey", PUBLIC_KEY.trim()));
    headers.push(("X-Fwd-Accept", "application/json"));
    if method == "POST" {
        headers.push(("X-Fwd-Content-Type", "application/json"));
    }
    if !token.is_empty() {
        headers.push(("X-Fwd-Authorization", &bearer));
    }
    net::request(&net::HttpRequest {
        method,
        port: net::STREAMBUF_PORT,
        path: &target,
        headers: &headers,
        body: body.as_bytes(),
        timeout_sec: 15,
        max_bytes: MAX_BODY,
    })
}

/// The first row of a database function's answer, or the object itself.
fn first_row(body: &[u8]) -> Option<Value> {
    match json::parse_bytes(body).ok()? {
        Value::Array(rows) => rows.into_iter().next(),
        v => Some(v),
    }
}

// ---------------------------------------------------------------------------
// QR sign-in
// ---------------------------------------------------------------------------

/// Random device secret; only this console can finish the sign-in it started.
fn new_nonce() -> Option<String> {
    let raw = crate::fs::read_random(32)?;
    if raw.len() < 32 || raw.iter().all(|&b| b == raw[0]) {
        return None;
    }
    let mut out = String::with_capacity(64);
    for b in raw {
        out.push_str(&format!("{:02x}", b));
    }
    Some(out)
}

pub fn parse_login_session(body: &[u8], nonce: &str) -> Option<LoginSession> {
    let v = first_row(body)?;
    let s = LoginSession {
        device_code: text(&v, "device_code"),
        user_code: text(&v, "user_code"),
        page: text(&v, "verification_uri"),
        qr_url: text(&v, "verification_uri_complete"),
        nonce: String::from(nonce),
        expires_at: parse_time(&text(&v, "expires_at")).unwrap_or(0),
        interval_sec: v.get("poll_interval_seconds").and_then(Value::as_u64).unwrap_or(3).clamp(2, 60) as u32,
    };
    if s.device_code.is_empty() || s.qr_url.is_empty() { None } else { Some(s) }
}

pub fn start_login() -> Result<LoginSession, &'static str> {
    let nonce = new_nonce().ok_or("This console could not create a secure code.")?;
    let body = json::to_string(&json::object(&[
        ("p_device_nonce", json::s(&nonce)),
        ("p_redirect_base_url", json::s(LINK_PAGE)),
        ("p_device_type", json::s("tv")),
        ("p_device_name", json::s("PlayStation 5")),
    ]));
    let r = call("POST", "/rest/v1/rpc/start_device_login_session", "", &body).ok_or(OFFLINE)?;
    if r.status == 502 {
        return Err(OFFLINE);
    }
    if !r.ok() {
        return Err("Failed to start QR login");
    }
    parse_login_session(&r.body, &nonce).ok_or("Failed to start QR login")
}

pub fn parse_tokens(body: &[u8]) -> Option<Account> {
    let v = json::parse_bytes(body).ok()?;
    let a = Account {
        access: text(&v, "access_token"),
        refresh: text(&v, "refresh_token"),
        email: v.get("user").map(|u| text(u, "email")).unwrap_or_default(),
        ..Account::default()
    };
    if a.access.is_empty() || a.refresh.is_empty() { None } else { Some(a) }
}

/// One check. Once the phone approved, it also collects the tokens.
pub fn login_step(s: &LoginSession) -> LoginStep {
    let body = json::to_string(&json::object(&[
        ("p_code", json::s(&s.device_code)),
        ("p_device_nonce", json::s(&s.nonce)),
    ]));
    let r = match call("POST", "/rest/v1/rpc/poll_tv_login_session", "", &body) {
        Some(r) if r.ok() => r,
        // A dropped request is not a refusal.
        None => return LoginStep::Pending,
        Some(r) if r.status >= 500 || r.status == 429 => return LoginStep::Pending,
        Some(_) => return LoginStep::Ended("Invalid QR login code."),
    };
    let status = first_row(&r.body).map(|v| text(&v, "status").to_ascii_lowercase()).unwrap_or_default();
    match status.as_str() {
        "approved" => {}
        "expired" | "used" | "cancelled" => return LoginStep::Ended("QR login expired. Generate a new code."),
        _ => return LoginStep::Pending,
    }
    let body = json::to_string(&json::object(&[
        ("code", json::s(&s.device_code)),
        ("device_nonce", json::s(&s.nonce)),
    ]));
    match call("POST", "/functions/v1/tv-logins-exchange", "", &body) {
        Some(r) if r.ok() => match parse_tokens(&r.body) {
            Some(a) => LoginStep::SignedIn(a),
            None => LoginStep::Ended("Could not complete QR sign in"),
        },
        None => LoginStep::Pending,
        Some(r) if r.status >= 500 => LoginStep::Pending,
        Some(_) => LoginStep::Ended("Could not complete QR sign in"),
    }
}

// ---------------------------------------------------------------------------
// Signed-in requests
// ---------------------------------------------------------------------------

/// True when the server says this session is over, not just that a request failed.
pub fn refresh_rejected(status: u16, body: &[u8]) -> bool {
    if !matches!(status, 400 | 401 | 403) {
        return false;
    }
    let v = match json::parse_bytes(body) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let all = format!("{} {} {}", text(&v, "error_code"), text(&v, "msg"), text(&v, "error_description")).to_ascii_lowercase();
    all.contains("refresh") || all.contains("session") || all.contains("user_not_found") || all.contains("user_banned")
}

impl Account {
    fn renew(&mut self) -> Result<(), &'static str> {
        let body = json::to_string(&json::object(&[("refresh_token", json::s(&self.refresh))]));
        let r = call("POST", "/auth/v1/token?grant_type=refresh_token", "", &body).ok_or(OFFLINE)?;
        if !r.ok() {
            return Err(if refresh_rejected(r.status, &r.body) { SIGNED_OUT } else { OFFLINE });
        }
        let fresh = parse_tokens(&r.body).ok_or(OFFLINE)?;
        self.access = fresh.access;
        self.refresh = fresh.refresh;
        if !fresh.email.is_empty() {
            self.email = fresh.email;
        }
        // The old refresh token stops working now, so store the new one at once.
        let _ = self.save();
        Ok(())
    }

    fn get(&mut self, method: &str, path: &str) -> Result<Vec<u8>, &'static str> {
        self.send(method, path, if method == "POST" { "{}" } else { "" })
    }

    fn send(&mut self, method: &str, path: &str, body: &str) -> Result<Vec<u8>, &'static str> {
        let mut r = call(method, path, &self.access, body).ok_or(OFFLINE)?;
        if r.status == 401 {
            self.renew()?;
            r = call(method, path, &self.access, body).ok_or(OFFLINE)?;
        }
        if r.ok() {
            Ok(r.body)
        } else if r.status == 401 {
            Err(SIGNED_OUT)
        } else {
            Err("Nuvio could not answer. Try again later.")
        }
    }

    /// Asks Nuvio whether this PIN opens the profile.
    pub fn verify_pin(&mut self, profile: u32, pin: &str) -> Result<PinResult, &'static str> {
        let body = json::to_string(&json::object(&[("p_profile_id", json::num(profile as f64)), ("p_pin", json::s(pin))]));
        Ok(parse_pin_result(&self.send("POST", "/rest/v1/rpc/verify_profile_pin", &body)?))
    }

    /// Sends `ops` first, so the answers below already know them. Then the
    /// profiles and the add-ons of the chosen one.
    pub fn sync(&mut self, ops: &[Op]) -> Result<SyncData, &'static str> {
        let (sent, send_error) = self.push(ops);
        let owner = parse_owner(&self.get("POST", "/rest/v1/rpc/get_sync_owner")?).ok_or("Nuvio could not answer. Try again later.")?;
        let mut profiles = parse_profiles(&self.get("POST", "/rest/v1/rpc/sync_pull_profiles")?);
        let locks = parse_locks(&self.get("POST", "/rest/v1/rpc/sync_pull_profile_locks")?);
        for p in profiles.iter_mut() {
            p.locked = locks.contains(&p.index);
        }
        if profiles.iter().any(|p| !p.avatar.is_empty() && !p.avatar.starts_with("https://")) {
            // Only decoration: the profiles work without it.
            let list = self.get("POST", "/rest/v1/rpc/get_avatar_catalog").unwrap_or_default();
            find_avatars(&mut profiles, &list, &self.profiles);
        }
        self.profiles = profiles.clone();
        if self.profile == 0 || !(profiles.is_empty() || profiles.iter().any(|p| p.index == self.profile)) {
            match profiles.as_slice() {
                [] => self.profile = 1,
                [one] if !one.locked => self.profile = one.index,
                _ => {
                    self.profile = 0;
                    self.profile_name.clear();
                    return Ok(SyncData { profiles, sent, send_error, ..SyncData::default() });
                }
            }
        }
        let chosen = profiles.iter().find(|p| p.index == self.profile);
        self.profile_name = chosen.map(|p| p.name.clone()).unwrap_or_default();
        let source = match chosen {
            Some(p) if p.index != 1 && p.uses_primary_addons => 1,
            _ => self.profile,
        };
        let path = format!(
            "/rest/v1/addons?select=url,name,enabled,sort_order&user_id=eq.{}&profile_id=eq.{}&order=sort_order.asc",
            net::percent_encode(&owner),
            source
        );
        let addons = parse_addons(&self.get("GET", &path)?).ok_or("Nuvio could not answer. Try again later.")?;
        let watch = self.pull_watch().ok();
        let library = self.pull_library().ok();
        Ok(SyncData { profiles, addons: Some(addons), watch, library, sent, send_error })
    }

    /// SupabaseLibrarySyncRemoteDataSource.pullSnapshot
    fn pull_library(&mut self) -> Result<Vec<SavedItem>, &'static str> {
        const PAGE: usize = 500;
        let mut all = Vec::new();
        for page in 0..10 {
            let body = json::to_string(&json::object(&[
                ("p_profile_id", json::num(self.profile as f64)),
                ("p_limit", json::num(PAGE as f64)),
                ("p_offset", json::num((page * PAGE) as f64)),
            ]));
            let rows = share::parse_remote(&self.send("POST", "/rest/v1/rpc/sync_pull_library", &body)?).ok_or("Nuvio could not answer. Try again later.")?;
            let last = rows.len() < PAGE;
            all.extend(rows);
            if last {
                break;
            }
        }
        Ok(all)
    }

    /// Like `send`, but says what the server did not like.
    fn write(&mut self, name: &str, body: &str) -> Result<(), String> {
        let path = format!("/rest/v1/rpc/{}", name);
        let mut r = call("POST", &path, &self.access, body).ok_or_else(|| String::from(OFFLINE))?;
        if r.status == 401 {
            self.renew()?;
            r = call("POST", &path, &self.access, body).ok_or_else(|| String::from(OFFLINE))?;
        }
        if r.ok() {
            return Ok(());
        }
        let v = json::parse_bytes(&r.body).unwrap_or(Value::Null);
        let why: String = text(&v, "message").chars().take(120).collect();
        Err(format!("{} HTTP {} {} {}", name, r.status, text(&v, "code"), why))
    }

    /// Sends what is waiting. Returns the numbers that arrived and the last problem.
    pub fn push(&mut self, ops: &[Op]) -> (Vec<u32>, String) {
        let (mut sent, mut error) = (Vec::new(), String::new());
        if ops.is_empty() || self.profile == 0 {
            return (sent, error);
        }
        let client = client_id();
        let forget: Vec<&Op> = ops.iter().filter(|o| o.what == What::Forget).collect();
        if !forget.is_empty() {
            match self.forget_keys(&forget) {
                Ok(keys) => match self.write("sync_delete_watch_progress", &share::forget_request(&keys, self.profile, &client)) {
                    Ok(()) => sent.extend(forget.iter().map(|o| o.seq)),
                    Err(e) => error = e,
                },
                Err(e) => error = String::from(e),
            }
        }
        for r in share::requests(ops, self.profile, &client) {
            match self.write(r.path, &r.body) {
                Ok(()) => sent.extend(r.seqs),
                Err(e) => error = e,
            }
        }
        (sent, error)
    }

    /// Every position the account has for these titles, but nothing watched later
    /// on another device.
    fn forget_keys(&mut self, ops: &[&Op]) -> Result<Vec<String>, &'static str> {
        let body = json::to_string(&json::object(&[("p_profile_id", json::num(self.profile as f64))]));
        let rows = parse_watch(&self.send("POST", "/rest/v1/rpc/sync_pull_watch_progress", &body)?, "last_watched").ok_or(OFFLINE)?;
        Ok(keys_to_forget(&rows, ops))
    }

    /// WatchProgressSyncService.pullFromRemote and WatchedItemsSyncService.pullFromRemote.
    fn pull_watch(&mut self) -> Result<WatchData, &'static str> {
        const PAGE: usize = 900;
        const BAD: &str = "Nuvio could not answer. Try again later.";
        let who = ("p_profile_id", json::num(self.profile as f64));
        let body = json::to_string(&json::object(&[who.clone()]));
        let progress = parse_watch(&self.send("POST", "/rest/v1/rpc/sync_pull_watch_progress", &body)?, "last_watched").ok_or(BAD)?;
        let mut watched = Vec::new();
        for page in 1..=15 {
            let body = json::to_string(&json::object(&[
                who.clone(),
                ("p_page", json::num(page as f64)),
                ("p_page_size", json::num(PAGE as f64)),
            ]));
            let rows = parse_watch(&self.send("POST", "/rest/v1/rpc/sync_pull_watched_items", &body)?, "watched_at").ok_or(BAD)?;
            let last = rows.len() < PAGE;
            watched.extend(rows);
            if last {
                break;
            }
        }
        Ok(WatchData { progress, watched })
    }
}

pub fn keys_to_forget(rows: &[WatchRow], ops: &[&Op]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut add = |k: String| {
        if !keys.contains(&k) {
            keys.push(k);
        }
    };
    for o in ops {
        let newer = rows.iter().any(|r| r.id == o.item.id && r.at > o.at);
        add(o.progress_key());
        if !newer {
            add(o.item.id.clone());
        }
        for r in rows.iter().filter(|r| r.id == o.item.id && r.at <= o.at && (r.season > 0 || r.episode > 0)) {
            add(format!("{}_s{}e{}", r.id, r.season, r.episode));
        }
    }
    keys
}

fn client_id() -> String {
    let fine = |s: &str| (16..=96).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if let Some(s) = crate::fs::read_file_string(CLIENT_PATH, 200).map(|s| String::from(s.trim())).filter(|s| fine(s)) {
        return s;
    }
    let mut id = String::from("nuvio-ps5-");
    for b in crate::fs::read_random(16).unwrap_or_default() {
        id.push_str(&format!("{:02x}", b));
    }
    if fine(&id) {
        let _ = crate::fs::write_file_str(CLIENT_PATH, &id);
        return id;
    }
    String::from("nuvio-ps5-00000000")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinResult {
    Open,
    Wrong,
    /// Too many tries: seconds to wait.
    Wait(u32),
}

pub fn parse_pin_result(body: &[u8]) -> PinResult {
    let v = first_row(body).unwrap_or(Value::Null);
    if v.get("unlocked").and_then(Value::as_bool) == Some(true) {
        return PinResult::Open;
    }
    match v.get("retry_after_seconds").and_then(Value::as_u64) {
        Some(n) if n > 0 => PinResult::Wait(n.min(86_400) as u32),
        _ => PinResult::Wrong,
    }
}

pub fn parse_owner(body: &[u8]) -> Option<String> {
    let v = first_row(body)?;
    let id = match &v {
        Value::String(s) => s.clone(),
        _ => text(&v, "get_sync_owner"),
    };
    if id.is_empty() { None } else { Some(id) }
}

/// AvatarRepository: ids to links. What the list does not have (it could not be
/// read, or it is a supporter's picture) stays as it was, or shows the initial.
pub fn find_avatars(profiles: &mut [Profile], list: &[u8], before: &[Profile]) {
    let v = json::parse_bytes(list).unwrap_or(Value::Null);
    let rows = v.as_array().unwrap_or(&[]);
    for p in profiles.iter_mut().filter(|p| !p.avatar.is_empty() && !p.avatar.starts_with("https://")) {
        let path = rows.iter().find(|r| text(r, "id") == p.avatar).map(|r| text(r, "storage_path")).filter(|s| !s.is_empty());
        p.avatar = match path {
            Some(s) if s.starts_with("https://") => s,
            Some(s) => format!("{}/storage/v1/object/public/avatars/{}", SERVER, s.trim_start_matches('/')),
            None if rows.is_empty() => before.iter().find(|b| b.index == p.index).map(|b| b.avatar.clone()).unwrap_or_default(),
            None => String::new(),
        };
    }
}

pub fn parse_profiles(body: &[u8]) -> Vec<Profile> {
    let v = json::parse_bytes(body).unwrap_or(Value::Null);
    let mut out: Vec<Profile> = v
        .as_array()
        .unwrap_or(&[])
        .iter()
        .filter_map(|p| {
            let index = p.get("profile_index").and_then(Value::as_u64)?.min(1000) as u32;
            let name = text(p, "name");
            Some(Profile {
                index,
                name: if name.is_empty() { format!("Profile {}", index) } else { name },
                color: u32::from_str_radix(text(p, "avatar_color_hex").trim_start_matches('#'), 16).unwrap_or(0x1E88E5) | 0xFF00_0000,
                avatar: Some(text(p, "avatar_url")).filter(|u| u.starts_with("https://")).unwrap_or_else(|| text(p, "avatar_id")),
                uses_primary_addons: p.get("uses_primary_addons").and_then(Value::as_bool).unwrap_or(false),
                locked: false,
            })
        })
        .collect();
    out.sort_by_key(|p| p.index);
    out
}

/// `None` when the answer is not a list. Rows without an id stay in, so the
/// caller can still tell a full page from the last one.
pub fn parse_watch(body: &[u8], time_key: &str) -> Option<Vec<WatchRow>> {
    let v = json::parse_bytes(body).ok()?;
    let rows = v
        .as_array()?
        .iter()
        .map(|r| {
            let n = |k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1e15) as i64;
            let kind = text(r, "content_type");
            WatchRow {
                id: text(r, "content_id"),
                series: kind.eq_ignore_ascii_case("series") || kind.eq_ignore_ascii_case("tv"),
                season: n("season").min(9999) as u16,
                episode: n("episode").min(9999) as u16,
                pos_ms: n("position"),
                dur_ms: n("duration"),
                at: n(time_key),
            }
        })
        .collect();
    Some(rows)
}

fn parse_locks(body: &[u8]) -> Vec<u32> {
    let v = json::parse_bytes(body).unwrap_or(Value::Null);
    v.as_array()
        .unwrap_or(&[])
        .iter()
        .filter(|p| p.get("pin_enabled").and_then(Value::as_bool) == Some(true))
        .filter_map(|p| p.get("profile_index").and_then(Value::as_u64).map(|n| n as u32))
        .collect()
}

/// `None` when the answer is not a list, so a bad answer never looks like
/// "no add-ons".
pub fn parse_addons(body: &[u8]) -> Option<Vec<RemoteAddon>> {
    let v = json::parse_bytes(body).ok()?;
    let mut rows: Vec<(f64, RemoteAddon)> = v
        .as_array()?
        .iter()
        .filter_map(|a| {
            let url = text(a, "url");
            if url.is_empty() {
                return None;
            }
            let order = a.get("sort_order").and_then(Value::as_f64).unwrap_or(0.0);
            let enabled = a.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            Some((order, RemoteAddon { url, name: text(a, "name"), enabled }))
        })
        .collect();
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    Some(rows.into_iter().map(|(_, a)| a).collect())
}

/// `2026-12-23T20:06:09.034268+00:00` to Unix seconds. Only UTC is expected.
pub fn parse_time(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, sec) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&m) {
        return None;
    }
    // Days since 1970-01-01, counting years from March.
    let (yy, mm) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = yy * 365 + yy / 4 - yy / 100 + yy / 400 + (mm * 153 + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec)
}
