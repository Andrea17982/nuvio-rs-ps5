//! Track metadata, audio-track switching, and live embedded text subtitles.
//!
//! Mirrors the C engine APIs added in `pkg/nuvio_engine.c`. All functions are
//! safe to call from the main UI/playback thread while playback is running;
//! `get_subtitle_text` takes the engine's cue-cache lock for the copy only.
#![allow(dead_code)]

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int};

use crate::subtitles;

pub const TRACK_KIND_VIDEO: i32 = 0;
pub const TRACK_KIND_AUDIO: i32 = 1;
pub const TRACK_KIND_SUBTITLE: i32 = 2;

/// Layout must match `NuvioTrackInfo` in `pkg/nuvio_engine.c` exactly.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NuvioTrackInfo {
    pub kind: i32,
    pub stream_index: i32,
    pub codec: [u8; 32],
    pub language: [u8; 16],
    pub title: [u8; 128],
    pub channels: i32,
    pub sample_rate: i32,
    pub width: i32,
    pub height: i32,
    pub is_default: i32,
    pub is_forced: i32,
    pub is_selected: i32,
    pub decodable: i32,
}

impl Default for NuvioTrackInfo {
    fn default() -> Self {
        Self {
            kind: 0,
            stream_index: -1,
            codec: [0; 32],
            language: [0; 16],
            title: [0; 128],
            channels: 0,
            sample_rate: 0,
            width: 0,
            height: 0,
            is_default: 0,
            is_forced: 0,
            is_selected: 0,
            decodable: 0,
        }
    }
}

extern "C" {
    fn nuvio_player_track_count() -> c_int;
    fn nuvio_player_track_atmos(stream_index: c_int) -> c_int;
    fn nuvio_player_get_track(ordinal: c_int, out: *mut NuvioTrackInfo) -> c_int;
    fn nuvio_player_track_info(buf: *mut c_char, cap: c_int) -> c_int;
    fn nuvio_player_get_current_streams(
        video_idx: *mut c_int,
        audio_idx: *mut c_int,
        sub_idx: *mut c_int,
    ) -> c_int;
    fn nuvio_player_get_active_audio() -> c_int;
    fn nuvio_player_get_active_subtitle() -> c_int;
    fn nuvio_player_select_audio(stream_index: c_int) -> c_int;
    fn nuvio_player_select_subtitle(stream_index: c_int) -> c_int;
    fn nuvio_player_get_subtitle_text(
        time_us: i64,
        buf: *mut c_char,
        cap: c_int,
    ) -> c_int;
    fn nuvio_player_get_subtitle_now(buf: *mut c_char, cap: c_int) -> c_int;
}

fn c_bytes_to_string(src: &[u8]) -> String {
    let end = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    String::from_utf8_lossy(&src[..end]).into_owned()
}

impl NuvioTrackInfo {
    pub fn codec_name(&self) -> String {
        c_bytes_to_string(&self.codec)
    }
    /// Known a moment after playback starts.
    pub fn atmos(&self) -> bool {
        self.kind == TRACK_KIND_AUDIO && unsafe { nuvio_player_track_atmos(self.stream_index as c_int) != 0 }
    }
    pub fn language(&self) -> String {
        c_bytes_to_string(&self.language)
    }
    pub fn title(&self) -> String {
        c_bytes_to_string(&self.title)
    }
}

pub fn track_count() -> i32 {
    unsafe { nuvio_player_track_count() }
}

pub fn get_track(ordinal: i32) -> Option<NuvioTrackInfo> {
    let mut info = NuvioTrackInfo::default();
    let rc = unsafe { nuvio_player_get_track(ordinal as c_int, &mut info as *mut NuvioTrackInfo) };
    if rc == 0 {
        Some(info)
    } else {
        None
    }
}

pub fn all_tracks() -> Vec<NuvioTrackInfo> {
    let n = track_count();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if let Some(t) = get_track(i) {
            out.push(t);
        }
        i += 1;
    }
    out
}

/// Human-readable multi-line listing from `nuvio_player_track_info`.
pub fn track_info_text() -> String {
    let mut buf = [0u8; 2048];
    let rc = unsafe {
        nuvio_player_track_info(
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as c_int,
        )
    };
    if rc <= 0 {
        return String::new();
    }
    let len = (rc as usize).min(buf.len().saturating_sub(1));
    let mut end = len;
    while end > 0 && buf[end - 1] == 0 {
        end -= 1;
    }
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

pub fn current_streams() -> (i32, i32, i32) {
    let (mut v, mut a, mut s) = (-1i32, -1i32, -1i32);
    unsafe {
        nuvio_player_get_current_streams(
            &mut v as *mut c_int,
            &mut a as *mut c_int,
            &mut s as *mut c_int,
        );
    }
    (v, a, s)
}

pub fn active_audio() -> i32 {
    unsafe { nuvio_player_get_active_audio() }
}

pub fn active_subtitle() -> i32 {
    unsafe { nuvio_player_get_active_subtitle() }
}

/// Switch the active audio track. The engine re-syncs at the current playback
/// position via a seek-epoch restart; returns 0 when the switch is queued.
pub fn select_audio(stream_index: i32) -> i32 {
    unsafe { nuvio_player_select_audio(stream_index as c_int) }
}

/// Select an embedded text subtitle stream, or pass -1 to turn subtitles off.
pub fn select_subtitle(stream_index: i32) -> i32 {
    unsafe { nuvio_player_select_subtitle(stream_index as c_int) }
}

/// Decode embedded active cue text at `time_us` (microseconds). Returns 1 when
/// a cue is active, 0 when blank.
pub fn subtitle_text_at(time_us: i64) -> Option<String> {
    let mut buf = [0u8; 1024];
    let rc = unsafe {
        nuvio_player_get_subtitle_text(
            time_us,
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as c_int,
        )
    };
    if rc != 1 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if end == 0 {
        None
    } else {
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

/// Active embedded cue at the engine's current playback clock.
pub fn subtitle_now() -> Option<String> {
    let mut buf = [0u8; 1024];
    let rc = unsafe {
        nuvio_player_get_subtitle_now(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int)
    };
    if rc != 1 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if end == 0 {
        None
    } else {
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

/// Optional Rust-side sidecar SRT path: parse with `subtitles::parse_srt`, then
/// look up the active cue at the engine clock (`time_us`) without touching C.
pub fn external_cue_at(cues: &[subtitles::SubtitleCue], time_us: i64) -> Option<&str> {
    if time_us < 0 {
        return None;
    }
    let pos_ms = (time_us / 1000) as u64;
    subtitles::active_cue(cues, pos_ms).map(|c| c.text.as_str())
}
