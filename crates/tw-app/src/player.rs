//! Playback: Twitch HLS (live through the local ad-free proxy, past broadcasts and clips from
//! Twitch's media playlists / MP4 files) handed to the TV's own media service (`com.webos.media`)
//! rendering into an SDL exported window. On the Windows simulator the player is a fake clock.

use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Idle,
    Loading,
    Playing,
    Ended,
    Failed(String),
}

impl Phase {
    pub fn is_playing(&self) -> bool {
        *self == Phase::Playing
    }
    pub fn failed(&self) -> Option<&str> {
        match self {
            Phase::Failed(e) => Some(e),
            _ => None,
        }
    }
}

/// Shared playback position (ms) for the VOD chat replay thread to follow.
pub static POSITION_MS: AtomicU64 = AtomicU64::new(0);

pub fn note_position_ms(ms: u64) {
    POSITION_MS.store(ms, Ordering::Relaxed);
}

/// Chat panel width in pixels for the continuous "Chat width" setting.
pub fn chat_width(s: &crate::settings::Settings) -> f32 {
    s.chat_width_px()
}

/// The chat panel rectangle `[x, y, w, h]` on the 1920x1080 canvas: the chosen side, top or bottom
/// and continuous height. Overlay and beside layouts use the same panel box; in beside layout
/// the picture shrinks to the remaining column.
pub fn chat_panel_rect(s: &crate::settings::Settings) -> [f32; 4] {
    let w = chat_width(s);
    let h = (1080.0 * s.chat_panel_height()).round().clamp(320.0, 1080.0);
    let x = if s.chat_right { 1920.0 - w } else { 0.0 };
    let y = if s.chat_top { 0.0 } else { 1080.0 - h };
    [x, y, w, h]
}

/// The chat panel background colour for the "Chat background" setting.
pub fn chat_bg(s: &crate::settings::Settings) -> [f32; 3] {
    match s.chat_bg.as_str() {
        "black" => [0.0, 0.0, 0.0],
        "accent" => {
            let a = crate::ui::accent();
            [a[0] * 0.30, a[1] * 0.30, a[2] * 0.30]
        }
        "blue" => [0.055, 0.10, 0.22],
        "green" => [0.045, 0.17, 0.12],
        "red" => [0.20, 0.05, 0.07],
        _ => [0.045, 0.045, 0.062],
    }
}

/// Where the video picture goes on the 1920x1080 canvas: full screen, or shrunk beside the chat
/// when the chat is open in "beside the video" layout.
pub fn video_rect(chat_open: bool, overlay: bool, chat_right: bool, chat_width_px: f32) -> [i32; 4] {
    if !chat_open || overlay {
        return [0, 0, 1920, 1080];
    }
    let cw = chat_width_px.round() as i32;
    let vw = 1920 - cw;
    let vh = ((vw as f32 * 9.0 / 16.0).round() as i32).clamp(1, 1080);
    let y = (1080 - vh) / 2;
    let x = if chat_right { 0 } else { cw };
    [x, y, vw, vh]
}

#[cfg(windows)]
#[path = "sim/player.rs"]
mod sim_player;
#[cfg(windows)]
pub use sim_player::Player;

#[cfg(not(windows))]
mod tv {
    use super::{note_position_ms, Phase};
    use crate::luna::Luna;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;
    use tw_core::server::Proxy;

    const TAG_OTHER: u64 = 1;
    const TAG_SAVER: u64 = 2;
    const TAG_LOAD_BIT: u64 = 0x4000_0000;
    const TAG_EVENTS_BIT: u64 = 0x8000_0000;
    const TAG_SEQ_MASK: u64 = 0x3FFF_FFFF;
    const POWER: &str = "luna://com.webos.service.tvpower/power/";

    pub struct Player {
        luna: Luna,
        replies: Receiver<(u64, String)>,
        pub proxy: Proxy,
        app_id: String,
        window_id: Option<String>,
        media_id: Option<String>,
        load_seq: u32,
        sub_tok: Option<std::ffi::c_ulong>,
        generation: u64,
        load_sent: Option<Instant>,
        pub phase: Phase,
        pub login: String,
        pub video: String,
        pub paused: bool,
        pub position: f64,
        pub duration: f64,
        seek_wait: Option<Instant>,
        pub error: String,
        /// A live stream's fatal media event (the pipeline died); the app restarts or ends it.
        pub live_fatal: Option<String>,
        /// A past broadcast / clip (not the live proxy): address and whether it is HLS.
        vod: Option<(String, bool)>,
        start_at: f64,
        seen_time: bool,
        last_pos_at: Option<Instant>,
        pub buffering: u32,
        pub reloads: u32,
        seen_breaks: u64,
        saver_name: String,
        pub silent: bool,
        /// Playback speed for VODs / clips (com.webos.media/setPlayRate).
        pub rate: f32,
    }

    impl Player {
        pub fn new(luna: Luna, replies: Receiver<(u64, String)>, proxy: Proxy, app_id: &str, window_id: Option<String>) -> Player {
            Player {
                luna,
                replies,
                proxy,
                app_id: app_id.to_string(),
                window_id,
                media_id: None,
                load_seq: 0,
                sub_tok: None,
                generation: 0,
                load_sent: None,
                phase: Phase::Idle,
                login: String::new(),
                video: String::new(),
                paused: false,
                position: 0.0,
                duration: 0.0,
                seek_wait: None,
                error: String::new(),
                live_fatal: None,
                vod: None,
                start_at: 0.0,
                seen_time: false,
                last_pos_at: None,
                buffering: 0,
                reloads: 0,
                seen_breaks: 0,
                saver_name: String::new(),
                silent: false,
                rate: 1.0,
            }
        }

        /// Keeps LG's screensaver away while a picture runs (the power service asks the app first).
        pub fn keep_screensaver_away(&mut self) {
            self.saver_name = self.app_id.clone();
            let p = format!(r#"{{"subscribe":true,"clientName":"{}"}}"#, self.saver_name);
            if let Err(e) = Luna::helper_call(&format!("{POWER}registerScreenSaverRequest"), &p, TAG_SAVER, true) {
                crate::log(&format!("screensaver: {e}"));
            }
        }

        fn saver_asked(&mut self, payload: &str) {
            let Some(ts) = tw_core::screensaver::active_timestamp(payload) else { return };
            let watching = matches!(self.phase, Phase::Playing | Phase::Loading) && !self.paused;
            let p = format!(r#"{{"clientName":"{}","ack":{},"timestamp":{ts}}}"#, self.saver_name, !watching);
            if let Err(e) = Luna::helper_call(&format!("{POWER}responseScreenSaverRequest"), &p, TAG_OTHER, false) {
                crate::log(&format!("screensaver: {e}"));
            }
        }

        pub fn active(&self) -> bool {
            self.phase != Phase::Idle
        }

        /// Live preview: the pipeline is playing and its first picture is ready to be shown.
        pub fn preview_ready(&self) -> bool {
            matches!(self.phase, Phase::Playing)
        }

        pub fn is_vod(&self) -> bool {
            self.vod.is_some()
        }

        pub fn duration_s(&self) -> f64 {
            self.duration
        }

        pub fn position_s(&self) -> f64 {
            self.position
        }

        pub fn qualities(&self) -> (Vec<(String, u32)>, String) {
            self.proxy.qualities()
        }

        fn next_seq(&mut self) -> u32 {
            self.load_seq = self.load_seq.wrapping_add(1) & (TAG_SEQ_MASK as u32);
            if self.load_seq == 0 {
                self.load_seq = 1;
            }
            self.load_seq
        }

        fn unload(&mut self) {
            self.next_seq();
            if let Some(mid) = self.media_id.take() {
                let _ = self.luna.call("luna://com.webos.media/unload", &format!(r#"{{"mediaId":"{mid}"}}"#), TAG_OTHER);
            }
            if let Some(tok) = self.sub_tok.take() {
                self.luna.cancel(tok);
            }
        }

        fn load(&mut self) {
            let seq = self.next_seq();
            self.load_sent = Some(Instant::now());
            let win = self.window_id.as_deref().map(|w| format!(r#","windowId":"{w}""#)).unwrap_or_default();
            let (uri, hls) = match &self.vod {
                Some((u, h)) => (u.clone(), *h),
                None => (format!("{}?r={seq}", self.proxy.master_url()), true),
            };
            let tr = if hls { r#""mediaTransportType":"HLS","# } else { "" };
            let load = format!(
                r#"{{"uri":{},"type":"media","payload":{{{tr}"option":{{"appId":"{}"{win},"useSeekableRanges":true,"bufferControl":{{"userBufferCtrl":false}}}}}}}}"#,
                serde_json::Value::String(uri),
                self.app_id
            );
            crate::log(&format!("player: load seq={seq} hls={hls}"));
            if let Err(e) = self.luna.call("luna://com.webos.media/load", &load, TAG_LOAD_BIT | seq as u64) {
                crate::log(&format!("player: {e:#}"));
                self.error = "This video could not be played.".into();
                self.phase = Phase::Failed(self.error.clone());
            }
        }

        fn simple(&self, method: &str) {
            if let Some(mid) = &self.media_id {
                let _ = self.luna.call(&format!("luna://com.webos.media/{method}"), &format!(r#"{{"mediaId":"{mid}"}}"#), TAG_OTHER);
            }
        }

        /// Starts a live channel: the proxy switches its session and the master playlist is loaded
        /// once the proxy has segments (`tick`).
        pub fn prepare_live(&mut self, login: &str) {
            self.unload();
            self.vod = None;
            self.login = login.to_string();
            self.video.clear();
            self.error.clear();
            self.phase = Phase::Loading;
            self.paused = false;
            self.seek_wait = None;
            self.position = 0.0;
            self.duration = 0.0;
            self.buffering = 0;
            self.seen_time = false;
            self.last_pos_at = None;
            self.live_fatal = None;
            self.reloads = 0;
            self.seen_breaks = 0;
            self.generation = self.proxy.switch(login);
            self.rate = 1.0;
            crate::log(&format!("player: live {login}"));
        }

        /// Plays a past broadcast (HLS) or a clip (HLS or MP4) from `start` seconds.
        pub fn play_url(&mut self, url: &str, hls: bool, start: f64) {
            self.unload();
            self.vod = Some((url.to_string(), hls));
            self.start_at = start;
            self.position = start;
            self.duration = 0.0;
            self.paused = false;
            self.seek_wait = None;
            self.error.clear();
            self.live_fatal = None;
            self.buffering = 0;
            self.seen_time = false;
            self.last_pos_at = None;
            self.phase = Phase::Loading;
            self.load_sent = None;
            self.rate = 1.0;
            crate::log(&format!("player: {} from {start:.0}s", if hls { "hls" } else { "file" }));
            self.load();
        }

        pub fn pause(&mut self) {
            if !self.paused {
                self.paused = true;
                self.simple("pause");
            }
        }

        /// Mutes or unmutes the loaded pipeline (volume 0 / 100), including after a reload.
        pub fn set_silent(&mut self, silent: bool) {
            self.silent = silent;
            if let Some(mid) = &self.media_id {
                let vol = if silent { 0 } else { 100 };
                let _ = self.luna.call("luna://com.webos.media/setVolume", &format!(r#"{{"mediaId":"{mid}","volume":{vol}}}"#), TAG_OTHER);
            }
        }

        /// VOD / clip playback speed (1x normal, 0.25..=2.0); live streams stay at 1x.
        pub fn set_rate(&mut self, rate: f32) {
            let rate = rate.clamp(0.25, 2.0);
            self.rate = rate;
            if let Some(mid) = &self.media_id {
                let _ = self.luna.call(
                    "luna://com.webos.media/setPlayRate",
                    &format!(r#"{{"mediaId":"{mid}","playRate":{rate},"audioOutput":true}}"#),
                    TAG_OTHER,
                );
            }
        }

        pub fn resume(&mut self) {
            if self.paused {
                self.paused = false;
                self.simple("play");
            }
        }

        pub fn toggle_pause(&mut self) {
            if self.paused {
                self.resume();
            } else {
                self.pause();
            }
        }

        /// Jumps to `to` seconds (past broadcasts and clips).
        pub fn seek(&mut self, to: f64) {
            let to = if self.duration > 0.0 { to.clamp(0.0, (self.duration - 1.0).max(0.0)) } else { to.max(0.0) };
            self.position = to;
            self.seek_wait = Some(Instant::now());
            if let Some(mid) = &self.media_id {
                let _ = self.luna.call("luna://com.webos.media/seek", &format!(r#"{{"mediaId":"{mid}","position":{}}}"#, (to * 1000.0) as u64), TAG_OTHER);
                self.paused = false;
                let _ = self.luna.call("luna://com.webos.media/play", &format!(r#"{{"mediaId":"{mid}"}}"#), TAG_OTHER);
            } else {
                self.start_at = to;
            }
        }

        pub fn stop(&mut self) {
            self.unload();
            if self.vod.take().is_none() {
                self.proxy.stop();
            }
            self.phase = Phase::Idle;
            self.paused = false;
            self.position = 0.0;
            self.duration = 0.0;
            self.login.clear();
            self.video.clear();
        }

        /// True once per new skipped commercial break.
        pub fn new_break(&mut self) -> bool {
            let b = self.proxy.breaks();
            if b > self.seen_breaks {
                self.seen_breaks = b;
                return true;
            }
            false
        }

        pub fn tick(&mut self) {
            if self.vod.is_none() && matches!(self.phase, Phase::Loading | Phase::Playing) && self.proxy.offline() {
                crate::log(&format!("player: stream ended: {}", self.login));
                self.unload();
                self.proxy.stop();
                self.phase = Phase::Ended;
            }
            if self.vod.is_none() && self.phase == Phase::Loading && !self.proxy.offline() {
                if let Some(e) = self.proxy.error() {
                    crate::log(&format!("player: live failed: {e}"));
                    self.error = e;
                    self.unload();
                    self.proxy.stop();
                    self.phase = Phase::Failed(self.error.clone());
                    return;
                }
            }
            let gen = self.proxy.generation();
            if self.vod.is_none() && self.phase == Phase::Loading && gen != self.generation && self.media_id.is_none() {
                self.generation = gen;
                self.load();
            }
            while let Ok((tag, payload)) = self.replies.try_recv() {
                if tag == crate::update::TAG_REPLY {
                    crate::update::handle_reply(&payload);
                    continue;
                }
                match tag {
                    tag if tag & TAG_LOAD_BIT != 0 => {
                        let seq = (tag & TAG_SEQ_MASK) as u32;
                        let v: serde_json::Value = serde_json::from_str(&payload).unwrap_or_default();
                        match v["mediaId"].as_str() {
                            Some(mid) if seq == self.load_seq && self.phase == Phase::Loading && self.media_id.is_none() => {
                                self.media_id = Some(mid.to_string());
                                self.sub_tok = self
                                    .luna
                                    .call("luna://com.webos.media/subscribe", &format!(r#"{{"mediaId":"{mid}","subscribe":true}}"#), TAG_EVENTS_BIT | seq as u64)
                                    .ok();
                                let _ = self.luna.call("luna://com.webos.media/notifyForeground", &format!(r#"{{"connectionId":"{mid}"}}"#), TAG_OTHER);
                                if self.silent {
                                    let _ = self.luna.call("luna://com.webos.media/setVolume", &format!(r#"{{"mediaId":"{mid}","volume":0}}"#), TAG_OTHER);
                                }
                                if (self.rate - 1.0).abs() > 0.001 {
                                    let r = self.rate;
                                    let _ = self.luna.call(
                                        "luna://com.webos.media/setPlayRate",
                                        &format!(r#"{{"mediaId":"{mid}","playRate":{r},"audioOutput":true}}"#),
                                        TAG_OTHER,
                                    );
                                }
                                let (method, extra) = if self.paused { ("pause", "") } else { ("play", "") };
                                let _ = self.luna.call(&format!("luna://com.webos.media/{method}"), &format!(r#"{{"mediaId":"{mid}"{extra}}}"#), TAG_OTHER);
                                if self.vod.is_some() && self.start_at > 1.0 {
                                    let at = self.start_at;
                                    self.seek(at);
                                }
                            }
                            Some(mid) => {
                                let _ = self.luna.call("luna://com.webos.media/unload", &format!(r#"{{"mediaId":"{mid}"}}"#), TAG_OTHER);
                            }
                            None => {
                                crate::log(&format!("player: load refused: {}", sanitize_luna_log(&payload)));
                                if seq == self.load_seq && self.phase == Phase::Loading {
                                    self.error = "This video could not be played.".into();
                                    self.phase = Phase::Failed(self.error.clone());
                                }
                            }
                        }
                    }
                    tag if tag & TAG_EVENTS_BIT != 0 => {
                        let seq = (tag & TAG_SEQ_MASK) as u32;
                        if seq != self.load_seq {
                            continue;
                        }
                        let v: serde_json::Value = serde_json::from_str(&payload).unwrap_or_default();
                        if v["mediaId"].as_str().is_some_and(|m| Some(m) != self.media_id.as_deref()) {
                            continue;
                        }
                        if let Some(vi) = v.get("videoInfo") {
                            self.video = format!("{}x{}@{}", vi["width"], vi["height"], vi["frameRate"]);
                        }
                        if v.get("playing").is_some() && self.phase == Phase::Loading {
                            self.phase = Phase::Playing;
                            crate::log(&format!("player: playing after {:?} ms", self.load_sent.map(|t| t.elapsed().as_millis())));
                        }
                        if v.get("bufferingStart").is_some() {
                            self.buffering += 1;
                        }
                        if v.get("error").is_some() {
                            crate::log(&format!("player: event {}", sanitize_luna_log(&payload)));
                        }
                        if self.vod.is_some() {
                            self.vod_event(&payload);
                        } else {
                            if let Some(ms) = tw_core::watchdog::parse_json_num(&payload, "\"currentTime\":") {
                                let s = ms / 1000.0;
                                if !self.seen_time || (s - self.position).abs() > 0.01 {
                                    self.seen_time = true;
                                    self.position = s;
                                    self.last_pos_at = Some(Instant::now());
                                }
                            }
                            use tw_core::watchdog::{classify_live_event, LiveMediaEvent};
                            match classify_live_event(&payload) {
                                LiveMediaEvent::PipelineDied(msg) | LiveMediaEvent::FatalError(msg) => {
                                    let clean = sanitize_luna_log(&msg);
                                    crate::log(&format!("player: live error: {clean}"));
                                    self.live_fatal = Some(clean);
                                }
                                LiveMediaEvent::Ended => {
                                    crate::log("player: live endOfStream");
                                    self.live_fatal = Some("endOfStream".into());
                                }
                                _ => {}
                            }
                        }
                        note_position_ms((self.position.max(0.0) * 1000.0) as u64);
                    }
                    TAG_SAVER => self.saver_asked(&payload),
                    _ => {
                        if payload.contains("\"returnValue\":false") && !payload.contains("\"No Error\"") {
                            crate::log(&format!("player: call failed: {}", sanitize_luna_log(&payload)));
                        }
                    }
                }
            }
        }

        fn vod_event(&mut self, p: &str) {
            let waiting = self.seek_wait.is_some_and(|t| t.elapsed().as_secs() < 8);
            if p.contains("seekDone") {
                self.seek_wait = None;
            }
            if let Some(v) = tw_core::watchdog::parse_json_num(p, "\"currentTime\":") {
                if !waiting {
                    self.position = v / 1000.0;
                }
            }
            if let Some(d) = tw_core::watchdog::parse_json_num(p, "\"duration\":") {
                if d > 0.0 {
                    self.duration = d / 1000.0;
                }
            }
            if p.contains("endOfStream") {
                crate::log("player: video ended");
                self.unload();
                self.phase = Phase::Ended;
            }
            if p.contains("errorText") && !p.contains("\"No Error\"") && self.phase == Phase::Loading {
                crate::log(&format!("player: video error: {}", sanitize_luna_log(p).chars().take(300).collect::<String>()));
                self.error = "This video could not be played.".into();
                self.unload();
                self.phase = Phase::Failed(self.error.clone());
            }
        }
    }

    /// Strips query strings from any HTTP(S) URLs embedded in Luna payloads before logging.
    fn sanitize_luna_log(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(i) = rest.find("http://").or_else(|| rest.find("https://")) {
            out.push_str(&rest[..i]);
            let url_part = &rest[i..];
            let end = url_part.find(|c: char| c.is_whitespace() || matches!(c, '"' | '}' | '\\')).unwrap_or(url_part.len());
            let url = &url_part[..end];
            out.push_str(tw_core::http::strip_query(url));
            rest = &url_part[end..];
        }
        out.push_str(rest);
        out
    }
}

#[cfg(not(windows))]
pub use tv::Player;

#[cfg(windows)]
#[allow(unused_imports)]
use sim_player as _;
