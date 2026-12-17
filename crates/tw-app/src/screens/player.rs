//! The player: the video plays in the TV's own video plane (an exported window) under this UI
//! plane; this screen draws the HUD, the chat panel and failure / end overlays over it.

use super::common;
use crate::host::{AppFx, Arg, MenuKind, PlayerView, TwHost};
use crate::player::Phase;
use crate::settings::Settings;
use crate::store::{ChatEntry, PlayArg};
use crate::ui;
use plx_machine::machine::{Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, Dir, DrawFrame, Focusable, GroupSpec, Placed, RenderStrategy, Screen, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const HUD_MS: u32 = 5000;

struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ctrl {
    Pause,
    Chat,
    Write,
    Quality,
    Speed,
    Options,
}

fn controls(v: &PlayerView, chat_open: bool, can_write: bool) -> Vec<Ctrl> {
    let mut c = vec![Ctrl::Pause];
    if v.chat_available {
        c.push(Ctrl::Chat);
    }
    if chat_open && can_write {
        c.push(Ctrl::Write);
    }
    c.push(Ctrl::Quality);
    if !v.live {
        c.push(Ctrl::Speed);
    }
    c.push(Ctrl::Options);
    c
}

fn speed_label(rate: f32) -> String {
    if (rate - rate.round()).abs() < 0.01 {
        format!("{}x", rate.round() as i32)
    } else {
        format!("{rate}x")
    }
}

const TICKER_GAP: f32 = 30.0;
const TICKER_SPEED: f32 = 115.0;
const TICKER_RECENT_W: f32 = 1700.0;
const TICKER_RECENT_N: usize = 5;
const TICKER_MAX_ITEMS: usize = 24;
/// Fastest the ticker scrolls when a busy chat piles up a backlog (px/s). The
/// speed grows with the backlog so the queue drains instead of the newest
/// messages waiting far off the right edge while the bar sits empty.
const TICKER_MAX_SPEED: f32 = 950.0;

/// Current scroll speed: the base speed plus a share of the backlog still off
/// the right edge, so a flood of messages drains in a few seconds (decaying
/// backlog) instead of minutes, without dropping any message.
fn ticker_speed(items: &std::collections::VecDeque<TickerItem>) -> f32 {
    let pending = items.back().map(|b| (b.x + b.width - 1920.0).max(0.0)).unwrap_or(0.0);
    (TICKER_SPEED + pending / 8.0).min(TICKER_MAX_SPEED)
}

struct TickerItem {
    width: f32,
    x: f32,
    pieces: Vec<(f32, f32, Piece)>,
}

struct TickerCache {
    sig: u64,
    initialized: bool,
    /// Key of the last chat entry already queued in the ticker. Tracked by identity,
    /// not by index: the chat history is capped and drains from the front, so an
    /// index would drift and reset the whole ticker on every new message.
    last_key: String,
    items: std::collections::VecDeque<TickerItem>,
    last_ms: u32,
}

impl Default for TickerCache {
    fn default() -> Self {
        TickerCache { sig: 0, initialized: false, last_key: String::new(), items: Default::default(), last_ms: 0 }
    }
}

fn ticker_entry_key(entry: &ChatEntry) -> String {
    match entry {
        ChatEntry::Msg { id, login, name, ts_ms, .. } => {
            if !id.is_empty() {
                format!("i:{id}")
            } else {
                format!("m:{login}:{name}:{ts_ms}")
            }
        }
        ChatEntry::Info(t) => format!("t:{t}"),
    }
}

fn ticker_item(entry: &ChatEntry, s: &Settings, m: &dyn plx_machine::machine::Measure, own: &str) -> TickerItem {
    let pe = prepare_entry(entry, s, m, 1.0e9, own);
    let mut pieces = Vec::new();
    let mut x = 0.0f32;
    for pp in pe.pieces {
        if let Piece::Text { s: t, .. } = &pp.piece {
            if t == "\n" {
                continue;
            }
        }
        let w = piece_width(m, &pp.piece);
        pieces.push((x, w, pp.piece));
        x += w;
    }
    TickerItem { width: x, x: 0.0, pieces }
}

fn ticker_sync(cache: &mut TickerCache, chat: &crate::store::ChatView, s: &Settings, m: &dyn plx_machine::machine::Measure, own: &str) {
    let sig = 1
        + ((s.chat_font_size.min(3) as u64) << 1)
        + ((s.chat_emote_size.min(2) as u64) << 4)
        + ((s.chat_timestamps as u64) << 8)
        + ((s.chat_badges as u64) << 9)
        + ((s.chat_emotes as u64) << 10)
        + ((s.chat_deleted_grey as u64) << 11)
        + ((s.chat_hide_moderated as u64) << 12);
    if sig != cache.sig {
        cache.sig = sig;
        cache.initialized = false;
        cache.last_key.clear();
        cache.items.clear();
        cache.last_ms = 0;
    }
    let entries = &chat.entries;
    if entries.is_empty() {
        cache.initialized = false;
        cache.last_key.clear();
        cache.items.clear();
        return;
    }
    if cache.initialized {
        // Queue only the entries after the last one already queued. Searching by key
        // (from the newest end) stays correct when the capped history drains old
        // entries from the front or a single entry is removed by a clear-message.
        match entries.iter().rposition(|e| ticker_entry_key(e) == cache.last_key) {
            Some(idx) => {
                for e in &entries[idx + 1..] {
                    let mut it = ticker_item(e, s, m, own);
                    let tail = cache.items.back().map(|b| b.x + b.width).unwrap_or(0.0);
                    it.x = if cache.items.is_empty() { 1920.0 } else { 1920.0_f32.max(tail + TICKER_GAP) };
                    cache.items.push_back(it);
                }
                if idx + 1 < entries.len() {
                    cache.last_key = ticker_entry_key(entries.last().unwrap());
                }
            }
            None => {
                // The queued history was replaced (new channel/playback): start over.
                cache.initialized = false;
                cache.last_key.clear();
                cache.items.clear();
            }
        }
    }
    if !cache.initialized {
        // Recent messages, laid out as one line ending at the right edge of the screen; it then
        // scrolls left and new messages join from the right edge.
        let mut picks: Vec<TickerItem> = Vec::new();
        let mut total = 0.0f32;
        for i in (0..entries.len()).rev() {
            let it = ticker_item(&entries[i], s, m, own);
            if !picks.is_empty() && (picks.len() >= TICKER_RECENT_N || total + it.width + TICKER_GAP > TICKER_RECENT_W) {
                break;
            }
            total += it.width + TICKER_GAP;
            picks.push(it);
        }
        picks.reverse();
        let content_w: f32 = picks.iter().map(|it| it.width).sum::<f32>() + TICKER_GAP * picks.len().saturating_sub(1) as f32;
        let mut cx = 1920.0 - content_w;
        for mut it in picks {
            it.x = cx;
            cx += it.width + TICKER_GAP;
            cache.items.push_back(it);
        }
        cache.initialized = true;
        cache.last_key = ticker_entry_key(entries.last().unwrap());
    }
    while cache.items.len() > TICKER_MAX_ITEMS {
        // Drop from the back (not yet entered) rather than the front: popping the
        // front used to delete the messages currently on screen, leaving the bar
        // empty until the rest of the queue scrolled in.
        if cache.items.front().is_some_and(|f| f.x + f.width < 0.0) {
            cache.items.pop_front();
        } else {
            cache.items.pop_back();
        }
    }
}

fn ticker_bar_rect(s: &Settings) -> Rect {
    let h = (s.chat_font_px() as f32 * 2.0 + 6.0).clamp(40.0, 86.0);
    Rect::new(0.0, 1080.0 - h, 1920.0, h)
}

pub struct PlayerScreen {
    entry: EntryId,
    arg: PlayArg,
    state: State,
    hud_until: std::cell::Cell<u32>,
    hud_focus: std::cell::Cell<usize>,
    hud_rects: std::cell::RefCell<Vec<(Ctrl, Rect)>>,
    last_phase: std::cell::Cell<u8>,
    /// Set when BACK handed the playback to the mini player; Unmount must not stop it then.
    minimized: std::cell::Cell<bool>,
    ticker: std::cell::RefCell<TickerCache>,
    /// Auto-refresh for live streams: attempts used since playback last worked,
    /// and when the current dead phase was first seen (ms).
    live_retries: std::cell::Cell<u8>,
    live_retry_at: std::cell::Cell<u32>,
    chatopts_focus: std::cell::Cell<usize>,
    chatopts_prev: std::cell::Cell<bool>,
    /// Last pointer click time/position (double-tap detection) and channel-switch OSD.
    last_click_ms: std::cell::Cell<u32>,
    last_click_xy: std::cell::Cell<(f32, f32)>,
    osd_until: std::cell::Cell<u32>,
    osd_dir: std::cell::Cell<i8>,
}

/// Remote colour button: 0 red, 1 green, 2 yellow, 3 blue. WebOS sends wcode 486..489 on the
/// TV; the simulator (and some firmwares) use wcode/sym 403..406.
fn color_index(sym: u32, wcode: u32) -> Option<usize> {
    match wcode {
        486 | 403 => Some(0),
        487 | 404 => Some(1),
        488 | 405 => Some(2),
        489 | 406 => Some(3),
        _ => match sym {
            403 => Some(0),
            404 => Some(1),
            405 => Some(2),
            406 => Some(3),
            _ => None,
        },
    }
}

fn phase_tag(p: &Phase) -> u8 {
    match p {
        Phase::Idle => 0,
        Phase::Loading => 1,
        Phase::Playing => 2,
        Phase::Ended => 3,
        Phase::Failed(_) => 4,
    }
}

impl PlayerScreen {
    pub fn new(entry: EntryId, arg: PlayArg) -> Self {
        PlayerScreen {
            entry,
            state: State(format!("player:{:?}", arg.kind)),
            arg,
            hud_until: std::cell::Cell::new(0),
            hud_focus: std::cell::Cell::new(0),
            hud_rects: std::cell::RefCell::new(Vec::new()),
            last_phase: std::cell::Cell::new(0),
            minimized: std::cell::Cell::new(false),
            ticker: std::cell::RefCell::new(TickerCache::default()),
            live_retries: std::cell::Cell::new(0),
            live_retry_at: std::cell::Cell::new(0),
            chatopts_focus: std::cell::Cell::new(0),
            chatopts_prev: std::cell::Cell::new(false),
            last_click_ms: std::cell::Cell::new(0),
            last_click_xy: std::cell::Cell::new((0.0, 0.0)),
            osd_until: std::cell::Cell::new(0),
            osd_dir: std::cell::Cell::new(0),
        }
    }

    fn show_hud(&self, now: u32) {
        self.hud_until.set(now.wrapping_add(HUD_MS));
        ui::animating();
    }

    fn hud_shown(&self, now: u32) -> bool {
        let until = self.hud_until.get();
        until != 0 && (now.wrapping_sub(until) as i32) < 0
    }

    /// True while the ticker has any item on screen or waiting to enter from the right.
    fn ticker_wants_frames(&self) -> bool {
        self.ticker.borrow().items.iter().any(|it| it.x + it.width > -40.0)
    }

    /// The VOD progress bar hit area (a taller strip around the drawn line) on the HUD.
    fn progress_rect(&self, cx: &Cx<'_, TwHost>, v: &PlayerView, s: &Settings) -> Rect {
        let chat_open = cx.views.store.chat.open && v.chat_available;
        let panel_chat = chat_open && !s.chat_ticker;
        let vr_arr = crate::player::video_rect(panel_chat, s.chat_overlay, s.chat_right, crate::player::chat_width(s));
        let vr = Rect::new(vr_arr[0] as f32, vr_arr[1] as f32, vr_arr[2] as f32, vr_arr[3] as f32);
        let beside = panel_chat && !s.chat_overlay;
        let cw = if panel_chat { crate::player::chat_width(s) } else { 0.0 };
        let (hud_x, hud_w) = if beside {
            (vr.x, vr.w)
        } else if panel_chat && s.chat_right {
            (0.0, 1920.0 - cw)
        } else if panel_chat {
            (cw, 1920.0 - cw)
        } else {
            (0.0, 1920.0)
        };
        Rect::new(hud_x + 46.0, 868.0, hud_w - 92.0, 52.0)
    }

    /// Runs a configured remote colour-button action; `Err(())` when the action leaves the player
    /// (mini player), so the caller returns `Handled::No` to pop the screen.
    fn run_remote_action(&mut self, action: &str, v: &PlayerView, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Result<(), ()> {
        match action {
            "chat" => {
                fx.push(Fx::App(AppFx::ToggleChat));
            }
            "chat side" => fx.push(Fx::App(AppFx::ToggleChatSide)),
            "chat layout" => fx.push(Fx::App(AppFx::CycleChatLayout)),
            "chat settings" => {
                if !cx.views.store.chat.open {
                    fx.push(Fx::App(AppFx::ToggleChat));
                }
                fx.push(Fx::App(AppFx::SetChatOptions(true)));
            }
            "pause chat" => fx.push(Fx::App(AppFx::ToggleChatPause)),
            "write" => {
                if v.live && cx.views.store.signed_in && v.chat_available {
                    fx.push(Fx::Nav(NavOp::Present(Arg::ChatInput)));
                } else {
                    fx.push(Fx::App(AppFx::Toast(crate::i18n::tr("Sign in to write in chat").to_string())));
                }
            }
            "play pause" => fx.push(Fx::App(AppFx::TogglePause)),
            "quality" => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Quality)))),
            "pip" => {
                if cx.views.store.settings.pip_enabled && v.target.is_some() && matches!(v.phase, Phase::Playing | Phase::Loading) {
                    self.minimized.set(true);
                    fx.push(Fx::App(AppFx::EnterPip));
                    return Err(());
                }
                fx.push(Fx::App(AppFx::Toast(crate::i18n::tr("Turn on picture-in-picture while browsing in Settings").to_string())));
            }
            "reload" => fx.push(Fx::App(AppFx::ReloadPlay)),
            _ => {}
        }
        crate::ui::animating();
        Ok(())
    }

    fn activate(&mut self, i: usize, v: &PlayerView, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let chat_open = cx.views.store.chat.open && v.chat_available;
        let can_write = v.live && cx.views.store.signed_in && chat_open;
        let ctrls = controls(v, chat_open, can_write);
        let Some(c) = ctrls.get(i).copied() else { return };
        match c {
            Ctrl::Pause => fx.push(Fx::App(AppFx::TogglePause)),
            Ctrl::Chat => fx.push(Fx::App(AppFx::ToggleChat)),
            Ctrl::Write => fx.push(Fx::Nav(NavOp::Present(Arg::ChatInput))),
            Ctrl::Quality => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Quality)))),
            Ctrl::Speed => fx.push(Fx::App(AppFx::CycleSpeed)),
            Ctrl::Options => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::PlayerOptions)))),
        }
        self.show_hud(cx.views.now_ms);
    }
}

fn chat_input_rect(panel: Rect) -> Rect {
    Rect::new(panel.x + 14.0, panel.y + panel.h - 74.0, panel.w - 28.0, 60.0)
}

fn chat_send_rect(panel: Rect) -> Rect {
    let r = chat_input_rect(panel);
    Rect::new(r.x + r.w - 52.0, r.y + 8.0, 44.0, 44.0)
}

impl Machine<TwHost> for PlayerScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        let now = cx.views.now_ms;
        let v = cx.views.player;
        match ev {
            ScreenEvent::Mount => {
                fx.push(Fx::App(AppFx::StartPlay(self.arg.clone())));
                self.hud_until.set(now.wrapping_add(HUD_MS));
                self.last_phase.set(phase_tag(&v.phase));
                crate::ui::animating();
                return Handled::Yes;
            }
            ScreenEvent::Unmount => {
                if !self.minimized.get() {
                    fx.push(Fx::App(AppFx::StopPlay));
                }
                return Handled::Yes;
            }
            ScreenEvent::Async(..) => {
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                return Handled::Yes;
            }
            ScreenEvent::Tick(_) => {
                let tag = phase_tag(&v.phase);
                let mut changed = false;
                if tag != self.last_phase.get() {
                    self.last_phase.set(tag);
                    changed = true;
                }
                // Show the error / end overlay at once when playback fails or ends.
                if changed {
                    fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                }
                // Auto-refresh a live stream that stopped or failed: restart the
                // same playback (the current target, which a raid may have changed)
                // a few times, a few seconds apart, until it plays again or the
                // attempts run out. Successful playback resets the counter.
                if matches!(v.phase, Phase::Playing) {
                    self.live_retries.set(0);
                }
                let dead = matches!(v.phase, Phase::Failed(_) | Phase::Ended);
                if dead && changed {
                    self.live_retry_at.set(now);
                }
                if dead && self.live_retries.get() < 3 {
                    // Keep ticks coming so the retry below can fire on time.
                    ui::animating();
                }
                if (now.wrapping_sub(self.osd_until.get()) as i32) < 0 {
                    ui::animating();
                }
                if dead
                    && matches!(self.arg.kind, crate::store::PlayKind::Live)
                    && self.live_retries.get() < 3
                    && now.wrapping_sub(self.live_retry_at.get()) >= 3000
                {
                    self.live_retries.set(self.live_retries.get() + 1);
                    self.live_retry_at.set(now);
                    let arg = v.target.clone().unwrap_or_else(|| self.arg.clone());
                    fx.push(Fx::App(AppFx::StartPlay(arg)));
                    ui::animating();
                }
                // While the HUD is up keep frames coming so the progress bar and the HUD's
                // auto-hide update; chat messages ask for their own frames from the chat thread,
                // and the single-line ticker scrolls continuously.
                if self.hud_shown(now) && matches!(v.phase, Phase::Playing) {
                    ui::animating();
                }
                if cx.views.store.settings.chat_ticker
                    && cx.views.store.chat.open
                    && v.chat_available
                    && matches!(v.phase, Phase::Playing | Phase::Idle)
                    && self.ticker_wants_frames()
                {
                    ui::animating();
                }
                return Handled::Yes;
            }
            _ => {}
        }
        // The in-player chat options panel: keys and pointer drive the panel, the live player and
        // chat keep drawing and updating underneath it.
        if cx.views.store.chat_options_open && v.chat_available {
            if !self.chatopts_prev.replace(true) {
                self.chatopts_focus.set(0);
            }
            let focus = self.chatopts_focus.get().min(crate::screens::chatoptions::ROW_COUNT - 1);
            match ev {
                ScreenEvent::Input(InputEvent { kind: InputKind::Key { key, edge: Edge::Down, .. }, .. }) => {
                    match key {
                        Key::Up => self.chatopts_focus.set(focus.saturating_sub(1)),
                        Key::Down => self.chatopts_focus.set((focus + 1).min(crate::screens::chatoptions::ROW_COUNT - 1)),
                        Key::Left => crate::screens::chatoptions::apply(focus, -1, cx, fx),
                        Key::Right | Key::Ok => crate::screens::chatoptions::apply(focus, 1, cx, fx),
                        Key::Back => {
                            self.chatopts_prev.set(false);
                            fx.push(Fx::App(AppFx::SetChatOptions(false)));
                        }
                        _ => {}
                    }
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                ScreenEvent::Input(InputEvent { kind: InputKind::Click { x, y, .. }, .. }) => {
                    if let Some(i) = crate::screens::chatoptions::row_at(cx.views.store.settings.chat_right, *x, *y) {
                        self.chatopts_focus.set(i);
                        crate::screens::chatoptions::apply(i, 1, cx, fx);
                    }
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                ScreenEvent::Input(_) => return Handled::Yes,
                _ => {}
            }
        } else {
            self.chatopts_prev.set(false);
        }
        let failed = v.phase.failed().is_some();
        let ended = v.phase == Phase::Ended;
        if let ScreenEvent::Input(InputEvent { kind: InputKind::Key { key, sym, wcode, edge, .. }, .. }) = ev {
            // Remote colour buttons: configurable actions in the player.
            if *edge == Edge::Down {
                if let Some(i) = color_index(*sym, *wcode) {
                    let s = &cx.views.store.settings;
                    let action = match i {
                        0 => s.color_red.as_str(),
                        1 => s.color_green.as_str(),
                        2 => s.color_yellow.as_str(),
                        _ => s.color_blue.as_str(),
                    };
                    if action != "none" {
                        if self.run_remote_action(action, v, cx, fx).is_err() {
                            return Handled::No;
                        }
                        fx.invalidate(plx_machine::present::Provenance::Input);
                    }
                    return Handled::Yes;
                }
            }
            // Media transport keys: play/pause, rewind and fast-forward (VOD ±30 s).
            if *edge == Edge::Down && matches!(key, Key::Other) {
                let code = if *wcode != 0 { *wcode } else { *sym };
                match code {
                    451 if !v.live => {
                        fx.push(Fx::App(AppFx::SeekBy(30.0)));
                        self.show_hud(now);
                        fx.invalidate(plx_machine::present::Provenance::Input);
                        return Handled::Yes;
                    }
                    452 if !v.live => {
                        fx.push(Fx::App(AppFx::SeekBy(-30.0)));
                        self.show_hud(now);
                        fx.invalidate(plx_machine::present::Provenance::Input);
                        return Handled::Yes;
                    }
                    72 | 415 | 261 | 450 | 19 | 402 => {
                        fx.push(Fx::App(AppFx::TogglePause));
                        self.show_hud(now);
                        fx.invalidate(plx_machine::present::Provenance::Input);
                        return Handled::Yes;
                    }
                    _ => {}
                }
            }
            // Media / navigation keys only act on their press (and arrow repeats for seeking in the HUD).
            if *edge != Edge::Down && !(*edge == Edge::Repeat && matches!(key, Key::Left | Key::Right)) {
                return Handled::Yes;
            }
            if failed {
                match key {
                    Key::Ok => {
                        fx.push(Fx::App(AppFx::ReloadPlay));
                        self.show_hud(now);
                        return Handled::Yes;
                    }
                    Key::Back => return Handled::No,
                    _ => return Handled::Yes,
                }
            }
            if ended {
                match key {
                    Key::Ok => {
                        if v.live {
                            fx.push(Fx::App(AppFx::ReloadPlay));
                        } else {
                            fx.push(Fx::App(AppFx::SeekTo(0.0)));
                        }
                        self.show_hud(now);
                        return Handled::Yes;
                    }
                    Key::Back => return Handled::No,
                    _ => return Handled::Yes,
                }
            }
            let shown = self.hud_shown(now);
            let chat_open = cx.views.store.chat.open && v.chat_available;
            let can_write = v.live && cx.views.store.signed_in && chat_open;
            let ctrls = controls(v, chat_open, can_write);
            match key {
                Key::Back if shown => {
                    self.hud_until.set(now.wrapping_sub(1));
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    ui::animating();
                    return Handled::Yes;
                }
                Key::Back => {
                    // Leaving the player with PiP enabled hands the playing video to the mini
                    // player (the dispatcher pops the screen; Unmount keeps the playback).
                    if cx.views.store.settings.pip_enabled
                        && v.target.is_some()
                        && matches!(v.phase, Phase::Playing | Phase::Loading)
                    {
                        self.minimized.set(true);
                        fx.push(Fx::App(AppFx::EnterPip));
                        fx.invalidate(plx_machine::present::Provenance::Input);
                    }
                    return Handled::No;
                }
                Key::Ok if shown => {
                    let i = self.hud_focus.get().min(ctrls.len().saturating_sub(1));
                    self.activate(i, v, cx, fx);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                Key::Ok => {
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                Key::Left | Key::Right if shown => {
                    let n = ctrls.len().max(1) as i32;
                    let cur = self.hud_focus.get().min(n as usize - 1) as i32;
                    let next = (cur + if *key == Key::Left { -1 } else { 1 }).rem_euclid(n);
                    self.hud_focus.set(next as usize);
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                Key::Left | Key::Right if !v.live => {
                    let delta = if *key == Key::Left { -10.0 } else { 10.0 };
                    fx.push(Fx::App(AppFx::SeekBy(delta)));
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                Key::Left | Key::Right if v.live => {
                    if cx.views.store.settings.channel_switch {
                        let dir = if *key == Key::Left { -1 } else { 1 };
                        fx.push(Fx::App(AppFx::SwitchChannel(dir)));
                        self.osd_dir.set(dir as i8);
                        self.osd_until.set(now.wrapping_add(2500));
                        ui::animating();
                        fx.invalidate(plx_machine::present::Provenance::Input);
                    }
                    self.show_hud(now);
                    return Handled::Yes;
                }
                Key::Up | Key::Down if shown => {
                    self.hud_until.set(now.wrapping_sub(1));
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                Key::Up | Key::Down => {
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                _ => return Handled::Yes,
            }
        }
        // Scrubbing a past broadcast: drag along the progress bar.
        if let ScreenEvent::Input(InputEvent { kind: InputKind::Drag { x, y, .. }, .. }) = ev {
            if !v.live && v.duration_ms > 0 && self.hud_shown(now) && !failed && !ended {
                let bar = self.progress_rect(cx, v, &cx.views.store.settings);
                if *y >= bar.y && *y <= bar.y + bar.h {
                    let frac = ((*x - bar.x) / bar.w).clamp(0.0, 1.0);
                    let dur = v.duration_ms as f64 / 1000.0;
                    fx.push(Fx::App(AppFx::SeekTo(frac as f64 * dur)));
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                return Handled::Yes;
            }
        }
        if let ScreenEvent::Input(InputEvent { kind: InputKind::Click { x, y, .. }, .. }) = ev {
            if failed || ended {
                return Handled::Yes;
            }
            // Double tap on the picture / player toggles play / pause (gesture).
            let (px, py) = self.last_click_xy.get();
            let prev = self.last_click_ms.get();
            if prev != 0 && now.wrapping_sub(prev) <= 380 && (*x - px).abs() < 70.0 && (*y - py).abs() < 70.0 {
                self.last_click_ms.set(0);
                fx.push(Fx::App(AppFx::TogglePause));
                self.show_hud(now);
                fx.invalidate(plx_machine::present::Provenance::Input);
                return Handled::Yes;
            }
            self.last_click_ms.set(now);
            self.last_click_xy.set((*x, *y));
            // Click on the VOD progress bar seeks to that position.
            if !v.live && v.duration_ms > 0 && self.hud_shown(now) {
                let bar = self.progress_rect(cx, v, &cx.views.store.settings);
                if *x >= bar.x && *x <= bar.x + bar.w && *y >= bar.y && *y <= bar.y + bar.h {
                    let frac = ((*x - bar.x) / bar.w).clamp(0.0, 1.0);
                    let dur = v.duration_ms as f64 / 1000.0;
                    fx.push(Fx::App(AppFx::SeekTo(frac as f64 * dur)));
                    self.show_hud(now);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
            }
            let chat_open = cx.views.store.chat.open && v.chat_available;
            let can_write = v.live && cx.views.store.signed_in;
            let st = &cx.views.store.settings;
            // The single-line ticker opens the keyboard when clicked (if the viewer can write).
            if chat_open && st.chat_ticker {
                let bar = ticker_bar_rect(st);
                if *x >= bar.x && *x <= bar.x + bar.w && *y >= bar.y && *y <= bar.y + bar.h {
                    if can_write {
                        fx.push(Fx::Nav(NavOp::Present(Arg::ChatInput)));
                    } else if v.live {
                        fx.push(Fx::App(AppFx::Toast(crate::i18n::tr("Sign in to write in chat").to_string())));
                    }
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
            }
            // The chat input bar opens the on-screen keyboard (and its Send button posts at once).
            if chat_open && !st.chat_ticker {
                let pa = crate::player::chat_panel_rect(st);
                let panel = Rect::new(pa[0], pa[1], pa[2], pa[3]);
                let input = chat_input_rect(panel);
                if *x >= input.x && *x <= input.x + input.w && *y >= input.y && *y <= input.y + input.h {
                    if can_write {
                        let send = chat_send_rect(panel);
                        if cx.views.store.chat.draft.trim().is_empty() {
                            fx.push(Fx::Nav(NavOp::Present(Arg::ChatInput)));
                        } else if *x >= send.x && *x <= send.x + send.w && *y >= send.y && *y <= send.y + send.h {
                            fx.push(Fx::App(AppFx::SendChat(cx.views.store.chat.draft.clone())));
                        } else {
                            fx.push(Fx::Nav(NavOp::Present(Arg::ChatInput)));
                        }
                    } else if v.live {
                        fx.push(Fx::App(AppFx::Toast(crate::i18n::tr("Sign in to write in chat").to_string())));
                    }
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
            }
            if self.hud_shown(now) {
                let ctrls = controls(v, chat_open, can_write && chat_open);
                let hit = self.hud_rects.borrow().iter().find(|(_, r)| *x >= r.x && *x <= r.x + r.w && *y >= r.y && *y <= r.y + r.h).map(|(c, _)| *c);
                if let Some(i) = hit.and_then(|c| ctrls.iter().position(|x| *x == c)) {
                    self.activate(i, v, cx, fx);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    return Handled::Yes;
                }
                // A click on the picture itself puts the HUD away.
                self.hud_until.set(now.wrapping_sub(1));
                ui::animating();
                fx.invalidate(plx_machine::present::Provenance::Input);
                return Handled::Yes;
            }
            self.show_hud(now);
            fx.invalidate(plx_machine::present::Provenance::Input);
            return Handled::Yes;
        }
        if matches!(ev, ScreenEvent::Input(_)) {
            // Pointer hover does nothing here; BACK was handled above (or pops the page).
            return Handled::No;
        }
        Handled::Yes
    }
}

impl Focusable<TwHost> for PlayerScreen {
    fn groups(&self, _cx: &Cx<'_, TwHost>, _out: &mut Vec<GroupSpec>) {}
    fn group_of(&self, _key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        None
    }
    fn neighbour(&self, _key: FocusKey<u32>, _dir: Dir, _cx: &Cx<'_, TwHost>) -> Step<u32> {
        Step::Edge
    }
    fn place(&self, _key: &u32, _cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        None
    }
    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        want
    }
    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        FocusKey { entry: self.entry, elem: 0 }
    }
}

fn fmt_time_local(ts_ms: u64) -> String {
    let secs = (ts_ms / 1000) as i64;
    #[cfg(windows)]
    let off = crate::sim::local_offset_secs();
    #[cfg(not(windows))]
    let off: i64 = unsafe {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let t = now as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            0
        } else {
            tm.tm_gmtoff as i64
        }
    };
    let local = secs + off;
    let sod = local.rem_euclid(86400);
    format!("{:02}:{:02}", sod / 3600, (sod % 3600) / 60)
}

/// One piece of a laid-out chat line.
enum Piece {
    Text { s: String, color: [f32; 4], bold: bool, size: i32 },
    Image { url: String, size: f32, rad: f32 },
}

struct PlacedPiece {
    x: f32,
    y: f32,
    w: f32,
    piece: Piece,
}

struct PreparedEntry {
    pieces: Vec<PlacedPiece>,
    height: f32,
    gap: f32,
    /// The message mentions the signed-in viewer (@name): drawn with an accent bar.
    highlight: bool,
}

fn text_tokens(text: &str, color: [f32; 4], bold: bool, size: i32) -> Vec<Piece> {
    let mut v = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch == '\n' {
            if !cur.is_empty() {
                v.push(Piece::Text { s: std::mem::take(&mut cur), color, bold, size });
            }
            v.push(Piece::Text { s: "\n".into(), color, bold, size });
        } else if ch == ' ' {
            cur.push(' ');
            v.push(Piece::Text { s: std::mem::take(&mut cur), color, bold, size });
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        v.push(Piece::Text { s: cur, color, bold, size });
    }
    v
}

fn piece_width(m: &dyn plx_machine::machine::Measure, p: &Piece) -> f32 {
    match p {
        Piece::Text { s, size, bold, .. } => {
            if s == "\n" {
                0.0
            } else {
                ui::text_width(m, s, *size, *bold)
            }
        }
        Piece::Image { size, .. } => *size + 2.0,
    }
}

fn prepare_entry(entry: &ChatEntry, s: &Settings, m: &dyn plx_machine::machine::Measure, max_w: f32, own: &str) -> PreparedEntry {
    let size = s.chat_font_px();
    let line_h = (size as f32 * 1.32).round();
    let mut toks: Vec<(Piece, f32)> = Vec::new();
    let mut highlight = false;
    match entry {
        ChatEntry::Info(text) => {
            for p in text_tokens(text, [1.0, 0.85, 0.45, 1.0], false, size) {
                toks.push((p, 0.0));
            }
        }
        ChatEntry::Msg { name, color, badges, parts, ts_ms, action, notice, deleted, .. } => {
            // Deleted / moderated messages kept in the list: grey and subdued. The
            // renderer has no italic face, so "italic" is approximated by the grey,
            // low-alpha ink and a leading slash marker on the name.
            let del = *deleted;
            // A message mentioning the signed-in viewer gets the accent treatment.
            if !own.is_empty() && !*notice && !*action {
                let needle = format!("@{}", own.to_lowercase());
                highlight = parts.iter().any(|p| match p {
                    tw_core::chatmsg::Segment::Text(t) | tw_core::chatmsg::Segment::Highlight(t) | tw_core::chatmsg::Segment::Link(t) => t.to_lowercase().contains(&needle),
                    tw_core::chatmsg::Segment::Emote(_) => false,
                });
            }
            if s.chat_timestamps {
                toks.push((Piece::Text { s: format!("{} ", fmt_time_local(*ts_ms)), color: [1.0, 1.0, 1.0, 0.40], bold: false, size: size - 4 }, 0.0));
            }
            if !*notice {
                if s.chat_badges {
                    for b in badges {
                        if !b.url.is_empty() {
                            toks.push((Piece::Image { url: b.url.clone(), size: (size as f32 * 0.95).max(18.0), rad: 3.0 }, 0.0));
                        }
                    }
                }
                let name_color = if del { [0.55, 0.55, 0.60, 0.78] } else if highlight { ui::accent() } else { [color[0], color[1], color[2], 1.0] };
                let shown_name = if del { format!("/{name}") } else { name.to_string() };
                toks.push((Piece::Text { s: format!("{shown_name}{}", if *action { " " } else { ": " }), color: name_color, bold: !del, size }, 0.0));
            }
            let body_color = if del {
                [0.55, 0.55, 0.60, 0.82]
            } else if *notice {
                [1.0, 0.84, 0.42, 1.0]
            } else if *action {
                [color[0], color[1], color[2], 0.95]
            } else {
                [0.94, 0.94, 0.96, 0.96]
            };
            for part in parts {
                use tw_core::chatmsg::Segment as S;
                match part {
                    S::Text(t) | S::Highlight(t) => {
                        let c = if del {
                            body_color
                        } else if matches!(part, S::Highlight(_)) {
                            [0.75, 0.62, 1.0, 1.0]
                        } else {
                            body_color
                        };
                        for p in text_tokens(t, c, false, size) {
                            toks.push((p, 0.0));
                        }
                    }
                    S::Link(t) => {
                        for p in text_tokens(t, if del { body_color } else { [0.55, 0.72, 1.0, 1.0] }, false, size) {
                            toks.push((p, 0.0));
                        }
                    }
                    S::Emote(e) => {
                        if s.chat_emotes {
                            let es = s.chat_emote_px();
                            toks.push((Piece::Image { url: e.url.clone(), size: es, rad: 0.0 }, 0.0));
                        } else {
                            toks.push((Piece::Text { s: e.name.clone(), color: body_color, bold: false, size }, 0.0));
                        }
                    }
                }
            }
            // trailing space of the name token / badges.
            if !*notice {
                toks.push((Piece::Text { s: " ".into(), color: body_color, bold: false, size }, 0.0));
            }
        }
    }
    let mut pieces: Vec<PlacedPiece> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for (p, _) in toks {
        match p {
            Piece::Text { s, color, bold, size } => {
                if s == "\n" {
                    x = 0.0;
                    y += line_h;
                    continue;
                }
                // Lay the token out, splitting it at character boundaries whenever it does
                // not fit in the room left on the current line. This covers pastas without
                // spaces ("STROGOKING2026STROGOKING2026\u{2026}") as well as ordinary long
                // messages: a word that fits on a fresh line moves there whole, a word
                // wider than the panel is broken across as many lines as it needs.
                let mut rest = s.as_str();
                while !rest.is_empty() {
                    let room = max_w - x;
                    let rw = ui::text_width(m, rest, size, bold);
                    if rw <= room {
                        pieces.push(PlacedPiece {
                            x,
                            y,
                            w: rw,
                            piece: Piece::Text { s: rest.to_string(), color, bold, size },
                        });
                        x += rw;
                        break;
                    }
                    if x > 0.0 && rw <= max_w {
                        x = 0.0;
                        y += line_h;
                        continue;
                    }
                    let mut n = if room > 0.0 { ui::fit_prefix(m, rest, room, size, bold) } else { 0 };
                    if n == 0 {
                        if x > 0.0 {
                            x = 0.0;
                            y += line_h;
                            continue;
                        }
                        n = rest.chars().next().map_or(rest.len(), |c| c.len_utf8());
                    }
                    let head_w = ui::text_width(m, &rest[..n], size, bold);
                    let (head, tail) = rest.split_at(n);
                    pieces.push(PlacedPiece {
                        x,
                        y,
                        w: head_w,
                        piece: Piece::Text { s: head.to_string(), color, bold, size },
                    });
                    x += head_w;
                    rest = tail;
                    if !rest.is_empty() {
                        x = 0.0;
                        y += line_h;
                    }
                }
            }
            other => {
                let w = piece_width(m, &other);
                if x + w > max_w && x > 0.0 {
                    x = 0.0;
                    y += line_h;
                }
                pieces.push(PlacedPiece { x, y, w, piece: other });
                x += w;
            }
        }
    }
    // A space token at a line start looks odd; harmless.
    let height = y + line_h + 4.0;
    PreparedEntry { pieces, height, gap: 6.0, highlight }
}

impl PlayerScreen {
    /// The single-line chat ticker: recent messages joined with bullets, scrolling right to left
    /// along a translucent bar at the bottom of the picture.
    fn draw_ticker(&self, p: plx_ui::Painter, cx: &Cx<'_, TwHost>, m: &dyn plx_machine::machine::Measure, s: &Settings) {
        let chat = &cx.views.store.chat;
        let bar = ticker_bar_rect(s);
        let bg = crate::player::chat_bg(s);
        let a = (s.chat_opacity as f32 / 100.0 * 0.85).clamp(0.20, 0.94);
        ui::fill(p, bar, 0.0, [bg[0], bg[1], bg[2], a]);
        ui::fill(p, Rect::new(0.0, bar.y, 1920.0, 1.5), 0.0, [1.0, 1.0, 1.0, 0.18]);
        let now = cx.views.now_ms;
        let mut cache = self.ticker.borrow_mut();
        let own = cx.views.store.account.clone().unwrap_or_default();
        ticker_sync(&mut cache, chat, s, m, &own);
        let dt = if cache.last_ms == 0 { 0.0 } else { now.wrapping_sub(cache.last_ms).min(100) as f32 / 1000.0 };
        cache.last_ms = now;
        if dt > 0.0 {
            // Faster when a busy chat has piled up a backlog off the right edge, so
            // the queue drains in seconds and the bar never sits empty waiting for
            // messages that are already queued far away.
            let speed = ticker_speed(&cache.items);
            for it in cache.items.iter_mut() {
                it.x -= dt * speed;
            }
        }
        while cache.items.front().is_some_and(|it| it.x + it.width < -40.0) {
            cache.items.pop_front();
        }
        if cache.items.is_empty() {
            let msg = if chat.entries.is_empty() {
                if chat.status.is_empty() {
                    crate::i18n::tr("No messages yet")
                } else {
                    crate::i18n::tr(&chat.status)
                }
            } else {
                crate::i18n::tr("Chat")
            };
            ui::text_raw(p, msg, 24.0, bar.y + (bar.h - 24.0 * 1.3) / 2.0, 24, [1.0, 1.0, 1.0, 0.45], ui::ALIGN_LEFT, false);
            return;
        }
        let n = cache.items.len();
        for (i, it) in cache.items.iter().enumerate() {
            if it.x + it.width < -20.0 || it.x > 1940.0 {
                continue;
            }
            for (px, w, piece) in &it.pieces {
                let x = it.x + *px;
                if x + *w < -20.0 || x > 1940.0 {
                    continue;
                }
                match piece {
                    Piece::Text { s: t, color, bold, size } => {
                        if t != "\n" {
                            let py = bar.y + (bar.h - *size as f32 * 1.30) / 2.0;
                            ui::text_raw(p, t, x, py, *size, *color, ui::ALIGN_LEFT, *bold);
                        }
                    }
                    Piece::Image { url, size, rad } => {
                        let r = Rect::new(x, bar.y + (bar.h - *size) / 2.0, *size, *size);
                        if !ui::image(p, url, r, *rad, (72, 72)) {
                            ui::fill(p, r, *rad, [1.0, 1.0, 1.0, 0.10]);
                        }
                    }
                }
            }
            // A dot between consecutive messages.
            if i + 1 < n {
                let dx = it.x + it.width + TICKER_GAP / 2.0 - 3.0;
                if dx > -10.0 && dx < 1930.0 {
                    ui::fill(p, Rect::new(dx, bar.y + bar.h / 2.0 - 3.0, 6.0, 6.0), 3.0, [1.0, 1.0, 1.0, 0.32]);
                }
            }
        }
    }

    fn draw_chat(&self, p: plx_ui::Painter, cx: &Cx<'_, TwHost>, m: &dyn plx_machine::machine::Measure, panel: Rect, s: &Settings, overlay: bool) {
        let chat = &cx.views.store.chat;
        let a = if overlay { (s.chat_opacity as f32 / 100.0 * 0.80).clamp(0.15, 0.92) } else { 1.0 };
        let bg = crate::player::chat_bg(s);
        let rad = if panel.h >= 1079.0 { 0.0 } else { 18.0 };
        ui::fill(p, panel, rad, [bg[0], bg[1], bg[2], a]);
        p.rring(panel, rad, 1.4, [1.0, 1.0, 1.0, 0.14]);
        // Header.
        ui::text_raw(p, "Chat", panel.x + 18.0, panel.y + 18.0, 30, [1.0, 1.0, 1.0, 1.0], ui::ALIGN_LEFT, true);
        if chat.paused {
            ui::text_raw(p, crate::i18n::tr("Paused"), panel.x + panel.w - 18.0, panel.y + 24.0, 20, [1.0, 0.84, 0.25, 1.0], ui::ALIGN_RIGHT, false);
        } else if !chat.status.is_empty() {
            let st = crate::i18n::tr(&chat.status);
            ui::text_raw(p, st, panel.x + panel.w - 18.0, panel.y + 24.0, 20, [1.0, 1.0, 1.0, 0.45], ui::ALIGN_RIGHT, false);
        }
        ui::fill(p, Rect::new(panel.x + 14.0, panel.y + 62.0, panel.w - 28.0, 1.0), 0.0, [1.0, 1.0, 1.0, 0.12]);
        let live = cx.views.player.live;
        let can_write = live && cx.views.store.signed_in;
        let input = chat_input_rect(panel);
        let area = Rect::new(panel.x + 14.0, panel.y + 70.0, panel.w - 28.0, (panel.h - 70.0 - 86.0).max(60.0));
        let max_w = area.w - 6.0;
        let own = cx.views.store.account.clone().unwrap_or_default();
        // Lay out from the newest message back until the panel is full.
        let mut prepared: Vec<PreparedEntry> = Vec::new();
        let mut total = 0.0;
        for e in chat.entries.iter().rev().take(80) {
            let pe = prepare_entry(e, s, m, max_w, &own);
            let need = pe.height + pe.gap;
            if total + need > area.h && !prepared.is_empty() {
                break;
            }
            total += need;
            prepared.push(pe);
        }
        let mut y = area.y + (area.h - total).max(0.0);
        for pe in prepared.iter().rev() {
            if pe.highlight {
                // Mention of the signed-in viewer: accent bar on the left edge.
                let mut acc = ui::accent();
                acc[3] = 0.9;
                ui::fill(p, Rect::new(area.x - 9.0, y + 2.0, 4.0, (pe.height - 6.0).max(6.0)), 2.0, acc);
            }
            for pp in &pe.pieces {
                let px = area.x + pp.x;
                let py = y + pp.y;
                match &pp.piece {
                    Piece::Text { s: t, color, bold, size } => {
                        if t != "\n" {
                            ui::text_raw(p, t, px, py + 2.0, *size, *color, ui::ALIGN_LEFT, *bold);
                        }
                    }
                    Piece::Image { url, size, rad } => {
                        let r = Rect::new(px, py + 3.0, *size, *size);
                        if !ui::image(p, url, r, *rad, (72, 72)) {
                            // Not loaded yet (or missing): a faint placeholder square.
                            ui::fill(p, r, *rad, [1.0, 1.0, 1.0, 0.06]);
                        }
                    }
                }
            }
            y += pe.height + pe.gap;
        }
        if chat.entries.is_empty() {
            let msg = if chat.status.is_empty() { crate::i18n::tr("No messages yet") } else { crate::i18n::tr(&chat.status) };
            ui::text_raw(p, msg, area.x + area.w / 2.0, area.y + area.h / 2.0, 24, [1.0, 1.0, 1.0, 0.4], ui::ALIGN_CENTER, false);
        }
        // Input bar: writes to live chat when signed in; read-only hints otherwise.
        ui::fill(p, input, 14.0, [1.0, 1.0, 1.0, 0.10]);
        let acc = ui::accent();
        if can_write {
            p.rring(input, 14.0, 1.2, [acc[0], acc[1], acc[2], 0.38]);
            let send = chat_send_rect(panel);
            let room = send.x - input.x - 16.0;
            if chat.draft.is_empty() {
                ui::text_cut(p, m, crate::i18n::tr("Write a message…"), input.x + 14.0, input.y + 13.0, room, 25, [1.0, 1.0, 1.0, 0.42], ui::ALIGN_LEFT, false);
            } else {
                ui::text_cut(p, m, &chat.draft, input.x + 14.0, input.y + 11.0, room, 27, ui::WHITE, ui::ALIGN_LEFT, false);
            }
            let fill = if chat.draft.trim().is_empty() { [1.0, 1.0, 1.0, 0.12] } else { ui::accent() };
            ui::fill(p, send, 22.0, fill);
            ui::icon::draw(p, ui::icon::Kind::Send, Rect::new(send.x + 11.0, send.y + 11.0, 22.0, 22.0), if chat.draft.trim().is_empty() { [1.0, 1.0, 1.0, 0.45] } else { ui::WHITE }, true);
        } else {
            let hint = if live {
                crate::i18n::tr("Sign in to write in chat")
            } else {
                crate::i18n::tr("Chat replay is read-only")
            };
            ui::text_cut(p, m, hint, input.x + 14.0, input.y + 15.0, input.w - 28.0, 23, [1.0, 1.0, 1.0, 0.42], ui::ALIGN_LEFT, false);
        }
    }
}

impl Screen<TwHost> for PlayerScreen {
    fn name(&self) -> &'static str {
        "player"
    }
    fn state(&self) -> &dyn LogicalState {
        &self.state
    }
    fn crumb(&self, _cx: &Cx<'_, TwHost>) -> Option<Cow<'_, str>> {
        None
    }
    fn prepare(&mut self, _b: &mut Budget, _cx: &Cx<'_, TwHost>) {}
    fn draw(&mut self, f: &mut DrawFrame<'_, '_, TwHost>) {
        let p = f.painter;
        let cx = f.cx;
        let m = f.measure;
        let now = cx.views.now_ms;
        let v = cx.views.player;
        let s = &cx.views.store.settings;
        let chat_open = cx.views.store.chat.open && v.chat_available;
        let panel_chat = chat_open && !s.chat_ticker;
        let vr_arr = crate::player::video_rect(panel_chat, s.chat_overlay, s.chat_right, crate::player::chat_width(s));
        let vr = Rect::new(vr_arr[0] as f32, vr_arr[1] as f32, vr_arr[2] as f32, vr_arr[3] as f32);
        let beside = panel_chat && !s.chat_overlay;
        if beside {
            let bg = [0.052, 0.052, 0.068, 1.0];
            ui::fill(p, Rect::new(0.0, 0.0, 1920.0, vr.y), 0.0, bg);
            ui::fill(p, Rect::new(0.0, vr.y + vr.h, 1920.0, 1080.0 - (vr.y + vr.h)), 0.0, bg);
            ui::fill(p, Rect::new(0.0, vr.y, vr.x, vr.h), 0.0, bg);
            ui::fill(p, Rect::new(vr.x + vr.w, vr.y, 1920.0 - (vr.x + vr.w), vr.h), 0.0, bg);
        }
        // Simulator: the decoded video was drawn behind this UI plane before the screen.
        // Chat panel: the chosen side, vertical anchor and height. The ticker draws along the bottom.
        if panel_chat {
            let pa = crate::player::chat_panel_rect(s);
            let panel = Rect::new(pa[0], pa[1], pa[2], pa[3]);
            self.draw_chat(p, cx, m, panel, s, !beside);
        }
        // Loading: the picture is not up yet (a live stream waits for its first clean segment while
        // the proxy works through Twitch's preroll). A spinner over the picture area says so.
        if matches!(v.phase, Phase::Loading) {
            let (lx, ly, lw, lh) = if beside {
                (vr.x, vr.y, vr.w, vr.h)
            } else if panel_chat {
                let cw = crate::player::chat_width(s);
                if s.chat_right {
                    (0.0, 0.0, 1920.0 - cw, 1080.0)
                } else {
                    (cw, 0.0, 1920.0 - cw, 1080.0)
                }
            } else {
                (0.0, 0.0, 1920.0, 1080.0)
            };
            ui::fill(p, Rect::new(lx, ly, lw, lh), 0.0, [0.045, 0.045, 0.06, 1.0]);
            let (cx0, cy0) = (lx + lw / 2.0, ly + lh / 2.0);
            ui::spinner(p, now, cx0, cy0 - 30.0);
            ui::text(p, if v.live { "Starting stream…" } else { "Loading…" }, cx0, cy0 + 44.0, 30, ui::DIM, ui::ALIGN_CENTER, false);
            if v.live {
                ui::text(p, "Skipping ads…", cx0, cy0 + 88.0, 24, ui::FAINT, ui::ALIGN_CENTER, false);
            }
            return;
        }
        let failed = v.phase.failed();
        let ended = v.phase == Phase::Ended;
        if let Some(err) = failed {
            ui::fill(p, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, [0.0, 0.0, 0.0, 0.86]);
            ui::text(p, "This video could not be played.", 960.0, 400.0, 46, ui::WHITE, ui::ALIGN_CENTER, true);
            let lines = ui::wrap_lines(m, err, 1300.0, 26, false, 3);
            for (i, l) in lines.iter().enumerate() {
                ui::text_raw(p, l, 960.0, 476.0 + i as f32 * 36.0, 26, ui::FAINT, ui::ALIGN_CENTER, false);
            }
            ui::text(p, "Press OK to reload. BACK returns.", 960.0, 640.0, 28, ui::DIM, ui::ALIGN_CENTER, false);
            return;
        }
        if ended {
            ui::fill(p, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, [0.0, 0.0, 0.0, 0.7]);
            if v.live {
                ui::text(p, "Stream ended", 960.0, 440.0, 46, ui::WHITE, ui::ALIGN_CENTER, true);
                ui::text(p, "Press OK to try again. BACK returns.", 960.0, 526.0, 28, ui::DIM, ui::ALIGN_CENTER, false);
            } else {
                ui::text(p, "Video ended", 960.0, 440.0, 46, ui::WHITE, ui::ALIGN_CENTER, true);
                ui::text(p, "Press OK to replay. BACK returns.", 960.0, 526.0, 28, ui::DIM, ui::ALIGN_CENTER, false);
            }
            return;
        }
        // HUD. Its horizontal span is the picture's: the whole screen without chat, left of the
        // chat panel when the chat overlays the right side (or right of it on the left), and the
        // 16:9 picture itself when the chat sits beside it.
        let chatopts = cx.views.store.chat_options_open && v.chat_available;
        let shown = self.hud_shown(now) && !chatopts;
        let cw = if panel_chat { crate::player::chat_width(s) } else { 0.0 };
        let (hud_x, hud_w) = if beside {
            (vr.x, vr.w)
        } else if panel_chat && s.chat_right {
            (0.0, 1920.0 - cw)
        } else if panel_chat {
            (cw, 1920.0 - cw)
        } else {
            (0.0, 1920.0)
        };
        if shown && !beside {
            // Top and bottom scrims over the picture.
            p.rect(Rect::new(hud_x, 0.0, hud_w, 170.0), 0.0, [0.0, 0.0, 0.0, 0.72], [0.0, 0.0, 0.0, 0.0], 0.0);
            p.rect(Rect::new(hud_x, 1080.0 - 210.0, hud_w, 210.0), 0.0, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.82], 0.0);
        }
        if shown {
            let x0 = hud_x;
            let right = hud_x + hud_w;
            // Top info: avatar, channel, LIVE badge, title, category.
            common::avatar(p, &v.avatar, &v.channel_name, Rect::new(x0 + 48.0, 30.0, 58.0, 58.0));
            let name = if v.channel_name.is_empty() { v.channel.clone() } else { v.channel_name.clone() };
            let name_room = (hud_w * 0.42).clamp(220.0, 420.0);
            let nw = ui::text_cut(p, m, &name, x0 + 122.0, 30.0, name_room, 30, ui::WHITE, ui::ALIGN_LEFT, true);
            let mut tx = x0 + 122.0 + nw.min(name_room) + 18.0;
            if v.live {
                let bw = 78.0;
                ui::fill(p, Rect::new(tx, 32.0, bw, 32.0), 8.0, ui::accent());
                ui::text_raw(p, crate::i18n::tr("LIVE"), tx + bw / 2.0, 36.0, 23, ui::WHITE, ui::ALIGN_CENTER, true);
                tx += bw + 16.0;
            }
            let sub = if v.live { v.game.clone() } else { String::new() };
            if !sub.is_empty() && right - tx > 120.0 {
                ui::text_cut(p, m, &sub, tx, 34.0, right - tx - 40.0, 25, [1.0, 1.0, 1.0, 0.78], ui::ALIGN_LEFT, false);
            }
            let title = if v.title.is_empty() { v.channel.clone() } else { v.title.clone() };
            ui::text_cut(p, m, &title, x0 + 122.0, 76.0, right - x0 - 122.0 - 40.0, 28, [1.0, 1.0, 1.0, 0.92], ui::ALIGN_LEFT, false);
            // Progress line (VOD / clip) or LIVE line.
            if !v.live && v.duration_ms > 0 {
                let dur = v.duration_ms as f64 / 1000.0;
                let pos = (v.position_ms as f64 / 1000.0).clamp(0.0, dur);
                let bar = Rect::new(x0 + 56.0, 900.0, hud_w - 112.0, 6.0);
                ui::fill(p, bar, 3.0, [1.0, 1.0, 1.0, 0.28]);
                // Muted stretches as warm markers.
                for (a, b) in &v.muted {
                    let bx0 = bar.x + bar.w * (*a / dur).clamp(0.0, 1.0) as f32;
                    let bx1 = bar.x + bar.w * (*b / dur).clamp(0.0, 1.0) as f32;
                    if bx1 > bx0 {
                        ui::fill(p, Rect::new(bx0, bar.y, bx1 - bx0, bar.h), 3.0, [1.0, 0.62, 0.1, 0.8]);
                    }
                }
                let fill_w = bar.w * (pos / dur) as f32;
                ui::fill(p, Rect::new(bar.x, bar.y, fill_w.max(4.0), bar.h), 3.0, ui::accent());
                let kx = bar.x + fill_w;
                let kd = 18.0;
                ui::fill(p, Rect::new(kx - kd / 2.0, bar.y + bar.h / 2.0 - kd / 2.0, kd, kd), kd / 2.0, ui::WHITE);
                ui::text_raw(p, &format!("{} / {}", crate::store::fmt_clock(pos as u64), crate::store::fmt_clock(dur as u64)), x0 + 56.0, 870.0, 24, [1.0, 1.0, 1.0, 0.85], ui::ALIGN_LEFT, false);
            } else if v.live {
                // A thin accent live line along the bottom.
                ui::fill(p, Rect::new(x0 + 56.0, 900.0, hud_w - 112.0, 4.0), 2.0, [1.0, 1.0, 1.0, 0.16]);
                ui::fill(p, Rect::new(x0 + 56.0, 900.0, 140.0, 4.0), 2.0, ui::accent());
                ui::text(p, "LIVE", x0 + 56.0, 866.0, 24, ui::accent(), ui::ALIGN_LEFT, true);
            }
            // Controls row.
            let can_write = v.live && cx.views.store.signed_in;
            let ctrls = controls(v, chat_open, can_write);
            let focus = self.hud_focus.get().min(ctrls.len().saturating_sub(1));
            let mut x = x0 + 56.0;
            let y = 930.0;
            let h = 58.0;
            let mut rects: Vec<(Ctrl, Rect)> = Vec::new();
            for (i, c) in ctrls.iter().enumerate() {
                let (icon, label, fixed_w) = match c {
                    Ctrl::Pause => {
                        if v.paused || v.phase == Phase::Loading {
                            (ui::icon::Kind::Play, crate::i18n::tr("Play").to_string(), 0.0)
                        } else {
                            (ui::icon::Kind::Pause, crate::i18n::tr("Pause").to_string(), 0.0)
                        }
                    }
                    Ctrl::Chat => {
                        let base = crate::i18n::tr(if cx.views.store.chat.open { "Hide chat" } else { "Chat" }).to_string();
                        let unread = cx.views.store.chat.unread;
                        let label = if !cx.views.store.chat.open && unread > 0 { format!("{base} \u{00B7} {unread}") } else { base };
                        (ui::icon::Kind::Chat, label, 0.0)
                    }
                    Ctrl::Write => (ui::icon::Kind::Send, crate::i18n::tr("Write").to_string(), 0.0),
                    Ctrl::Quality => (ui::icon::Kind::Expand, crate::i18n::trf("Quality: {}", &[&v.quality]), 0.0),
                    Ctrl::Speed => (ui::icon::Kind::Play, crate::i18n::trf("Speed: {}", &[&speed_label(v.speed)]), 0.0),
                    Ctrl::Options => (ui::icon::Kind::Gear, crate::i18n::tr("Options").to_string(), 0.0),
                };
                let tw = ui::text_width(m, &label, 26, true);
                let w = if fixed_w > 0.0 { fixed_w } else { tw + 92.0 };
                let r = Rect::new(x, y, w, h);
                let hot = i == focus;
                rects.push((*c, r));
                ui::fill(p, r, h / 2.0, if hot { ui::WHITE } else { [0.0, 0.0, 0.0, 0.58] });
                if !hot {
                    p.rring(r, h / 2.0, 1.2, [1.0, 1.0, 1.0, 0.18]);
                }
                let ink = if hot { [0.05, 0.05, 0.07, 1.0] } else { ui::WHITE };
                ui::icon::draw(p, icon, Rect::new(r.x + 24.0, r.y + 16.0, 26.0, 26.0), ink, matches!(c, Ctrl::Pause | Ctrl::Chat));
                ui::text_raw(p, &label, r.x + 62.0, r.y + 13.0, 26, ink, ui::ALIGN_LEFT, true);
                x += w + 18.0;
            }
            *self.hud_rects.borrow_mut() = rects;
            if !chat_open {
                ui::text(p, "OK selects  \u{00B7}  BACK closes", right - 56.0, 1000.0, 21, [1.0, 1.0, 1.0, 0.42], ui::ALIGN_RIGHT, false);
            }
        } else {
            // HUD hidden: a small unread chat pill when messages arrived with the chat closed.
            if !chat_open && v.chat_available && cx.views.store.chat.unread > 0 {
                let label = format!("{} \u{00B7} {}", crate::i18n::tr("Chat"), cx.views.store.chat.unread);
                let w = ui::text_width(m, &label, 24, true) + 70.0;
                let r = Rect::new(1920.0 - w - 40.0, 36.0, w, 46.0);
                ui::fill(p, r, 23.0, [0.0, 0.0, 0.0, 0.72]);
                ui::icon::draw(p, ui::icon::Kind::Chat, Rect::new(r.x + 16.0, r.y + 11.0, 24.0, 24.0), ui::WHITE, true);
                ui::text_raw(p, &label, r.x + 48.0, r.y + 9.0, 24, ui::WHITE, ui::ALIGN_LEFT, true);
            }
        }
        if chat_open && s.chat_ticker {
            self.draw_ticker(p, cx, m, s);
        }
        // Channel switch OSD card (next / previous channel preview while on a live stream).
        if (now.wrapping_sub(self.osd_until.get()) as i32) < 0 && !chatopts {
            let dir = self.osd_dir.get();
            let card = Rect::new(48.0, 760.0, 560.0, 168.0);
            ui::fill(p, card, 18.0, [0.06, 0.065, 0.085, 0.92]);
            let acc = ui::accent();
            p.rring(card, 18.0, 2.0, [acc[0], acc[1], acc[2], 0.95]);
            let name = if v.channel_name.is_empty() { v.channel.clone() } else { v.channel_name.clone() };
            let label = crate::i18n::tr(if dir < 0 { "Previous channel" } else { "Next channel" });
            ui::text_raw(p, label, card.x + 22.0, card.y + 16.0, 20, acc, ui::ALIGN_LEFT, true);
            common::avatar(p, &v.avatar, &name, Rect::new(card.x + 22.0, card.y + 50.0, 84.0, 84.0));
            ui::text_cut(p, m, &name, card.x + 122.0, card.y + 48.0, card.w - 142.0, 30, ui::WHITE, ui::ALIGN_LEFT, true);
            let title = if v.title.is_empty() { v.game.clone() } else { v.title.clone() };
            ui::text_cut(p, m, &title, card.x + 122.0, card.y + 92.0, card.w - 142.0, 22, ui::DIM, ui::ALIGN_LEFT, false);
            if !v.game.is_empty() {
                ui::text_cut(p, m, &v.game, card.x + 122.0, card.y + 124.0, card.w - 142.0, 20, ui::FAINT, ui::ALIGN_LEFT, false);
            }
        }
        if chatopts {
            crate::screens::chatoptions::draw(p, m, cx, self.chatopts_focus.get());
        }
        common::toast(p, cx);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::VideoPlane
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plx_machine::machine::Measure;
    use std::ffi::CStr;

    /// Fixed-width stand-in: 0.5 px per point of size per character.
    struct Fixed;
    impl Measure for Fixed {
        fn width(&self, s: &CStr, sz: i32, _bold: bool) -> f32 {
            s.to_string_lossy().chars().count() as f32 * sz as f32 * 0.5
        }
        fn cap_h(&self, sz: i32) -> f32 {
            sz as f32 * 0.75
        }
        fn line_h(&self, sz: i32) -> f32 {
            sz as f32 * 1.2
        }
    }

    #[test]
    fn an_unbroken_long_word_wraps_inside_the_chat_panel() {
        let s = Settings::default();
        let entry = ChatEntry::Msg {
            id: "1".into(),
            login: "viewer".into(),
            name: "viewer".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text("STROGOKING2026STROGOKING2026STROGOKING2026".repeat(4))],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        let max_w = 150.0;
        let pe = prepare_entry(&entry, &s, &Fixed, max_w, "");
        assert!(pe.pieces.len() > 3, "long word must be split into several pieces");
        for p in &pe.pieces {
            assert!(p.w <= max_w + 0.01, "piece wider than the panel: {}", p.w);
            assert!(p.x + p.w <= max_w + 0.01, "piece runs past the panel edge: {} + {}", p.x, p.w);
        }
        assert!(pe.height > 40.0, "the message must occupy several lines");
    }

    #[test]
    fn a_long_word_in_the_middle_of_a_message_also_wraps() {
        let s = Settings::default();
        let pasta = "STROGOKING2026".repeat(12);
        let entry = ChatEntry::Msg {
            id: "2".into(),
            login: "viewer".into(),
            name: "viewer".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text(format!("hello {pasta} tail words"))],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        let max_w = 150.0;
        let pe = prepare_entry(&entry, &s, &Fixed, max_w, "");
        for p in &pe.pieces {
            assert!(p.x + p.w <= max_w + 0.01, "piece runs past the panel edge: {} + {}", p.x, p.w);
        }
        // Nothing is lost: every character of the body survives somewhere in the layout.
        let joined: String = pe
            .pieces
            .iter()
            .filter_map(|p| match &p.piece {
                Piece::Text { s, .. } => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert!(joined.contains(&pasta), "the long word must be laid out in full");
        assert!(joined.contains("tail words"), "words after the long word must survive");
        assert!(pe.height > 60.0, "the message must occupy several lines");
    }

    #[test]
    fn ticker_appends_without_resetting_when_the_history_drains() {
        let s = Settings::default();
        let msg = |id: u32| ChatEntry::Msg {
            id: id.to_string(),
            login: "viewer".into(),
            name: "viewer".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text(format!("m{id}"))],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        let mut chat = crate::store::ChatView::default();
        // Past the 250-entry cap: every push drains the oldest entry from the front.
        for i in 0..260 {
            chat.push(msg(i));
        }
        let mut cache = TickerCache::default();
        ticker_sync(&mut cache, &chat, &s, &Fixed, "");
        let n = cache.items.len();
        let first_x = cache.items.front().unwrap().x;
        assert!(n >= 2, "ticker should start with the recent messages queued");

        chat.push(msg(260));
        ticker_sync(&mut cache, &chat, &s, &Fixed, "");
        assert_eq!(cache.items.len(), n + 1, "the new message must append, not reset the ticker");
        assert_eq!(cache.items.front().unwrap().x, first_x, "queued messages must not jump position");

        chat.push(msg(261));
        ticker_sync(&mut cache, &chat, &s, &Fixed, "");
        assert_eq!(cache.items.len(), n + 2);
        assert_eq!(cache.items.front().unwrap().x, first_x);
    }

    #[test]
    fn ticker_speeds_up_with_backlog_and_drops_nothing() {
        let s = Settings::default();
        let msg = |id: u32| ChatEntry::Msg {
            id: id.to_string(),
            login: "viewer".into(),
            name: "viewer".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text(format!("m{id}"))],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        let mut chat = crate::store::ChatView::default();
        chat.push(msg(1));
        let mut cache = TickerCache::default();
        ticker_sync(&mut cache, &chat, &s, &Fixed, "");
        assert_eq!(ticker_speed(&cache.items), TICKER_SPEED, "no backlog: base speed");

        // One message on screen, one far beyond the right edge (busy-chat backlog).
        cache.items.front_mut().unwrap().x = 1000.0;
        cache.items.push_back(TickerItem { width: 500.0, x: 6000.0, pieces: Vec::new() });
        let fast = ticker_speed(&cache.items);
        assert!(fast > TICKER_SPEED * 4.0, "backlog must speed the ticker up, got {fast}");
        assert!(fast <= TICKER_MAX_SPEED);

        chat.push(msg(2));
        ticker_sync(&mut cache, &chat, &s, &Fixed, "");
        assert_eq!(cache.items.front().unwrap().x, 1000.0, "the visible message must stay");
        assert_eq!(cache.items.len(), 3, "nothing is dropped: the new message queues behind");
        assert_eq!(cache.items.back().unwrap().x, 6000.0 + 500.0 + TICKER_GAP);
    }

    #[test]
    fn a_message_mentioning_me_is_highlighted() {
        let s = Settings::default();
        let mk = |text: &str| ChatEntry::Msg {
            id: "1".into(),
            login: "someone".into(),
            name: "someone".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text(text.into())],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        let pe = prepare_entry(&mk("hey @Viewer look at this"), &s, &Fixed, 400.0, "viewer");
        assert!(pe.highlight, "@mention of the signed-in viewer must highlight");
        let pe = prepare_entry(&mk("hey @someone else"), &s, &Fixed, 400.0, "viewer");
        assert!(!pe.highlight, "mentions of others must not highlight");
        let pe = prepare_entry(&mk("hey @Viewer"), &s, &Fixed, 400.0, "");
        assert!(!pe.highlight, "signed out: nothing to highlight");
    }
}
