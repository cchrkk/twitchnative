//! Windows simulator playback: no media pipeline and no video plane. A fake clock advances the
//! position so the player HUD, seeking, menus and chat replay can be exercised; nothing is played
//! or decoded. The API mirrors `crate::player::Player` on the TV.

use crate::player::{note_position_ms, Phase};
use std::time::Instant;

/// How long a load takes in the simulator before the picture "plays".
const LOAD_MS: u128 = 600;

pub struct Player {
    pub phase: Phase,
    pub login: String,
    pub video: String,
    pub paused: bool,
    pub position: f64,
    pub duration: f64,
    pub error: String,
    pub live_fatal: Option<String>,
    pub buffering: u32,
    pub reloads: u32,
    pub silent: bool,
    live: bool,
    loaded_at: Option<Instant>,
    base: f64,
    running_since: Option<Instant>,
    quality: String,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Player {
        Player {
            phase: Phase::Idle,
            login: String::new(),
            video: String::new(),
            paused: false,
            position: 0.0,
            duration: 0.0,
            error: String::new(),
            live_fatal: None,
            buffering: 0,
            reloads: 0,
            silent: false,
            live: true,
            loaded_at: None,
            base: 0.0,
            running_since: None,
            quality: "1080p60".into(),
        }
    }

    pub fn keep_screensaver_away(&mut self) {}

    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn is_vod(&self) -> bool {
        !self.live
    }

    pub fn duration_s(&self) -> f64 {
        self.duration
    }

    pub fn position_s(&self) -> f64 {
        self.position
    }

    pub fn qualities(&self) -> (Vec<(String, u32)>, String) {
        (
            vec![("1080p60".into(), 1080), ("936p60".into(), 936), ("720p60".into(), 720), ("480p".into(), 480), ("360p".into(), 360), ("160p".into(), 160)],
            self.quality.clone(),
        )
    }

    pub fn prepare_live(&mut self, login: &str) {
        crate::log(&format!("sim player: live {login}"));
        self.phase = Phase::Loading;
        self.login = login.to_string();
        self.live = true;
        self.video.clear();
        self.error.clear();
        self.live_fatal = None;
        self.paused = false;
        self.position = 0.0;
        self.base = 0.0;
        self.duration = 0.0;
        self.loaded_at = Some(Instant::now());
        self.running_since = None;
        note_position_ms(0);
    }

    pub fn play_url(&mut self, url: &str, hls: bool, start: f64) {
        crate::log(&format!("sim player: {} from {start:.0}s ({})", if hls { "hls" } else { "file" }, tw_core::http::strip_query(url)));
        self.phase = Phase::Loading;
        self.live = false;
        self.video = url.to_string();
        self.error.clear();
        self.live_fatal = None;
        self.paused = false;
        self.position = start;
        self.base = start;
        self.duration = 0.0;
        self.loaded_at = Some(Instant::now());
        self.running_since = None;
    }

    pub fn pause(&mut self) {
        self.sync();
        self.paused = true;
        self.running_since = None;
    }

    pub fn set_silent(&mut self, silent: bool) {
        self.silent = silent;
    }

    pub fn resume(&mut self) {
        if self.paused {
            self.paused = false;
            self.base = self.position;
            self.running_since = Some(Instant::now());
        }
    }

    pub fn toggle_pause(&mut self) {
        if self.paused {
            self.resume();
        } else {
            self.pause();
        }
    }

    pub fn seek(&mut self, to: f64) {
        let to = if self.duration > 0.0 { to.clamp(0.0, (self.duration - 1.0).max(0.0)) } else { to.max(0.0) };
        self.position = to;
        self.base = to;
        self.paused = false;
        self.running_since = Some(Instant::now());
        note_position_ms((to.max(0.0) * 1000.0) as u64);
    }

    pub fn stop(&mut self) {
        self.phase = Phase::Idle;
        self.paused = false;
        self.position = 0.0;
        self.base = 0.0;
        self.duration = 0.0;
        self.login.clear();
        self.video.clear();
        self.loaded_at = None;
        self.running_since = None;
        note_position_ms(0);
    }

    pub fn new_break(&mut self) -> bool {
        false
    }

    fn sync(&mut self) {
        if let Some(t) = self.running_since {
            self.position = self.base + t.elapsed().as_secs_f64();
        }
    }

    pub fn tick(&mut self) {
        if self.phase == Phase::Loading && self.loaded_at.is_some_and(|t| t.elapsed().as_millis() >= LOAD_MS) {
            self.phase = Phase::Playing;
            if !self.paused {
                self.running_since = Some(Instant::now());
            }
        }
        if self.phase == Phase::Playing {
            self.sync();
            if !self.live && self.duration > 0.0 && self.position + 1.0 >= self.duration {
                self.position = self.duration;
                self.phase = Phase::Ended;
                self.running_since = None;
            }
            note_position_ms((self.position.max(0.0) * 1000.0) as u64);
        }
    }
}
