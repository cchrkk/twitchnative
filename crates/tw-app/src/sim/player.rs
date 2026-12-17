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
    proxy: Option<tw_core::server::Proxy>,
    dec: crate::sim::video::SimVideo,
    live_gen: u64,
    live_started: bool,
    pub rate: f32,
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
            proxy: None,
            dec: crate::sim::video::SimVideo::new(),
            live_gen: 0,
            live_started: false,
            rate: 1.0,
        }
    }

    pub fn with_proxy(proxy: tw_core::server::Proxy) -> Player {
        let mut p = Player::new();
        p.proxy = Some(proxy);
        p
    }

    pub fn proxy_set_max_height(&mut self, h: u32) {
        if let Some(p) = &self.proxy {
            p.set_max_height(h);
        }
    }

    pub fn keep_screensaver_away(&mut self) {}

    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Live preview: the fake clock is playing and ffmpeg has produced a frame.
    pub fn preview_ready(&self) -> bool {
        matches!(self.phase, Phase::Playing) && self.dec.has_frame()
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
        self.dec.stop();
        self.live_started = false;
        self.rate = 1.0;
        if let Some(p) = &self.proxy {
            self.live_gen = p.switch(login);
        }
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
        self.rate = 1.0;
        self.video = url.to_string();
        self.dec.play(url, start, false, self.rate);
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
        self.dec.pause();
    }

    pub fn set_silent(&mut self, silent: bool) {
        self.silent = silent;
    }

    /// VOD playback speed (sim: paced ffmpeg + faster fake clock); live streams stay at 1x.
    pub fn set_rate(&mut self, rate: f32) {
        let rate = rate.clamp(0.25, 2.0);
        if (self.rate - rate).abs() < 0.001 {
            return;
        }
        self.sync();
        self.rate = rate;
        self.base = self.position;
        self.running_since = if self.paused { None } else { Some(Instant::now()) };
        if !self.live && !self.video.is_empty() && !self.paused && matches!(self.phase, Phase::Playing | Phase::Loading) {
            self.dec.play(&self.video, self.position, false, self.rate);
        }
    }

    pub fn resume(&mut self) {
        if self.paused {
            self.paused = false;
            self.base = self.position;
            self.running_since = Some(Instant::now());
            if self.live {
                if self.live_started {
                    if let Some(p) = &self.proxy {
                        self.dec.play(&p.master_url(), 0.0, true, 1.0);
                    }
                }
            } else if !self.video.is_empty() {
                self.dec.play(&self.video, self.position, false, self.rate);
            }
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
        if !self.live && !self.video.is_empty() {
            self.dec.play(&self.video, to, false, self.rate);
        }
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
        self.dec.stop();
        if let Some(p) = &self.proxy {
            p.stop();
        }
        self.live_started = false;
        self.loaded_at = None;
        self.running_since = None;
        note_position_ms(0);
    }

    pub fn draw_video(&mut self, r: plx_ui::Rect) {
        if self.paused || !matches!(self.phase, Phase::Playing | Phase::Loading) {
            return;
        }
        self.dec.draw(r);
    }

    pub fn new_break(&mut self) -> bool {
        false
    }

    fn sync(&mut self) {
        if let Some(t) = self.running_since {
            self.position = self.base + t.elapsed().as_secs_f64() * if self.live { 1.0 } else { self.rate as f64 };
        }
    }

    pub fn tick(&mut self) {
        if self.live && self.phase == Phase::Loading {
            let mut start_url = None;
            let mut failed = None;
            let mut offline = false;
            if let Some(p) = &self.proxy {
                if p.offline() {
                    offline = true;
                } else if let Some(e) = p.error() {
                    failed = Some(e);
                } else if !self.live_started && p.generation() != self.live_gen {
                    self.live_gen = p.generation();
                    start_url = Some(p.master_url());
                    self.live_started = true;
                }
            }
            if offline {
                self.phase = Phase::Ended;
                return;
            }
            if let Some(e) = failed {
                self.error = e;
                self.phase = Phase::Failed(self.error.clone());
                return;
            }
            if let Some(url) = start_url {
                self.dec.play(&url, 0.0, true, 1.0);
                self.loaded_at = Some(Instant::now());
            }
        }
        let ready = self.loaded_at.is_some_and(|t| t.elapsed().as_millis() >= LOAD_MS);
        let live_ok = !self.live || self.live_started || self.proxy.is_none();
        if self.phase == Phase::Loading && ready && live_ok {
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
