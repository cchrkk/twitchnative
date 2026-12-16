//! The player: the video plays in the TV's own video plane (an exported window) under this UI
//! plane; this screen draws the HUD, the chat panel and failure / end overlays over it.

use super::common;
use crate::host::{AppFx, Arg, MenuKind, Msg, PlayerView, TwHost};
use crate::player::Phase;
use crate::settings::Settings;
use crate::store::{ChatEntry, PlayArg};
use crate::ui;
use plx_machine::machine::{Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, Dir, DrawFrame, Focusable, GroupSpec, Placed, RenderStrategy, Screen, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const G_NONE: GroupId = GroupId(0);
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
    Quality,
    Options,
}

fn controls(v: &PlayerView) -> Vec<Ctrl> {
    let mut c = vec![Ctrl::Pause];
    if v.chat_available {
        c.push(Ctrl::Chat);
    }
    c.push(Ctrl::Quality);
    c.push(Ctrl::Options);
    c
}

pub struct PlayerScreen {
    entry: EntryId,
    arg: PlayArg,
    state: State,
    hud_until: std::cell::Cell<u32>,
    hud_focus: std::cell::Cell<usize>,
    hud_rects: std::cell::RefCell<Vec<(Ctrl, Rect)>>,
    last_phase: std::cell::Cell<u8>,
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

    fn activate(&mut self, i: usize, v: &PlayerView, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let ctrls = controls(v);
        let Some(c) = ctrls.get(i).copied() else { return };
        match c {
            Ctrl::Pause => fx.push(Fx::App(AppFx::TogglePause)),
            Ctrl::Chat => fx.push(Fx::App(AppFx::ToggleChat)),
            Ctrl::Quality => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Quality)))),
            Ctrl::Options => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::PlayerOptions)))),
        }
        self.show_hud(cx.views.now_ms);
    }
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
                fx.push(Fx::App(AppFx::StopPlay));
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
                // While the HUD is up keep frames coming so the progress bar and the HUD's
                // auto-hide update (chat messages ask for their own frames from the chat thread).
                if self.hud_shown(now) && matches!(v.phase, Phase::Playing) {
                    ui::animating();
                }
                return Handled::Yes;
            }
            _ => {}
        }
        let failed = v.phase.failed().is_some();
        let ended = v.phase == Phase::Ended;
        if let ScreenEvent::Input(InputEvent { kind: InputKind::Key { key, edge, .. }, .. }) = ev {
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
            let ctrls = controls(v);
            match key {
                Key::Back if shown => {
                    self.hud_until.set(now.wrapping_sub(1));
                    fx.invalidate(plx_machine::present::Provenance::Input);
                    ui::animating();
                    return Handled::Yes;
                }
                Key::Back => return Handled::No,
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
        if let ScreenEvent::Input(InputEvent { kind: InputKind::Click { x, y, .. }, .. }) = ev {
            if failed || ended {
                return Handled::Yes;
            }
            if self.hud_shown(now) {
                let ctrls = controls(v);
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
    let off = {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let (t, _) = common::local_clock();
        let _ = t;
        #[cfg(windows)]
        {
            crate::sim::local_offset_secs()
        }
        #[cfg(not(windows))]
        {
            unsafe {
                let t = now as libc::time_t;
                let mut tm: libc::tm = std::mem::zeroed();
                if libc::localtime_r(&t, &mut tm).is_null() {
                    0i64
                } else {
                    tm.tm_gmtoff as i64
                }
            }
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

fn prepare_entry(entry: &ChatEntry, s: &Settings, m: &dyn plx_machine::machine::Measure, max_w: f32) -> PreparedEntry {
    let (size, line_h) = match s.chat_size {
        0 => (21, 27.0),
        2 => (29, 38.0),
        _ => (25, 33.0),
    };
    let mut toks: Vec<(Piece, f32)> = Vec::new();
    match entry {
        ChatEntry::Info(text) => {
            for p in text_tokens(text, [1.0, 0.85, 0.45, 1.0], false, size) {
                toks.push((p, 0.0));
            }
        }
        ChatEntry::Msg { name, color, badges, parts, ts_ms, action, notice, .. } => {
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
                let name_color = [color[0], color[1], color[2], 1.0];
                toks.push((Piece::Text { s: format!("{name}{}", if *action { " " } else { ": " }), color: name_color, bold: true, size }, 0.0));
            }
            let body_color = if *notice { [1.0, 0.84, 0.42, 1.0] } else if *action { [color[0], color[1], color[2], 0.95] } else { [0.94, 0.94, 0.96, 0.96] };
            for part in parts {
                use tw_core::chatmsg::Segment as S;
                match part {
                    S::Text(t) | S::Highlight(t) => {
                        let c = if matches!(part, S::Highlight(_)) { [0.75, 0.62, 1.0, 1.0] } else { body_color };
                        for p in text_tokens(t, c, false, size) {
                            toks.push((p, 0.0));
                        }
                    }
                    S::Link(t) => {
                        for p in text_tokens(t, [0.55, 0.72, 1.0, 1.0], false, size) {
                            toks.push((p, 0.0));
                        }
                    }
                    S::Emote(e) => {
                        if s.chat_emotes {
                            let es = match s.chat_size {
                                0 => 26.0,
                                2 => 38.0,
                                _ => 32.0,
                            };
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
        if let Piece::Text { s, .. } = &p {
            if s == "\n" {
                x = 0.0;
                y += line_h;
                continue;
            }
        }
        let w = piece_width(m, &p);
        if w > max_w && pieces.is_empty() {
            // a single very wide word: draw cut; skip exact handling
        }
        if x + w > max_w && x > 0.0 {
            x = 0.0;
            y += line_h;
        }
        pieces.push(PlacedPiece { x, y, w, piece: p });
        x += w;
    }
    // A space token at a line start looks odd; harmless.
    let height = y + line_h + 4.0;
    PreparedEntry { pieces, height, gap: 6.0 }
}

impl PlayerScreen {
    fn draw_chat(&self, p: plx_ui::Painter, cx: &Cx<'_, TwHost>, m: &dyn plx_machine::machine::Measure, panel: Rect, s: &Settings, overlay: bool) {
        let chat = &cx.views.store.chat;
        let a = if overlay { (s.chat_opacity as f32 / 100.0 * 0.80).clamp(0.15, 0.92) } else { 1.0 };
        ui::fill(p, panel, 0.0, [0.045, 0.045, 0.062, a]);
        let border_x = if s.chat_right { panel.x } else { panel.x + panel.w - 1.0 };
        ui::fill(p, Rect::new(border_x, panel.y, 1.5, panel.h), 0.0, [1.0, 1.0, 1.0, 0.14]);
        // Header.
        let text_a = if overlay { 1.0 } else { 1.0 };
        ui::text_raw(p, "Chat", panel.x + 18.0, panel.y + 18.0, 30, [1.0, 1.0, 1.0, text_a], ui::ALIGN_LEFT, true);
        if !chat.status.is_empty() {
            let st = crate::i18n::tr(&chat.status);
            ui::text_raw(p, st, panel.x + panel.w - 18.0, panel.y + 24.0, 20, [1.0, 1.0, 1.0, 0.45], ui::ALIGN_RIGHT, false);
        }
        ui::fill(p, Rect::new(panel.x + 14.0, panel.y + 62.0, panel.w - 28.0, 1.0), 0.0, [1.0, 1.0, 1.0, 0.12]);
        let area = Rect::new(panel.x + 14.0, panel.y + 70.0, panel.w - 28.0, panel.h - 70.0 - 12.0);
        let max_w = area.w - 6.0;
        // Lay out from the newest message back until the panel is full.
        let mut prepared: Vec<PreparedEntry> = Vec::new();
        let mut total = 0.0;
        for e in chat.entries.iter().rev().take(80) {
            let pe = prepare_entry(e, s, m, max_w);
            let need = pe.height + pe.gap;
            if total + need > area.h && !prepared.is_empty() {
                break;
            }
            total += need;
            prepared.push(pe);
        }
        let mut y = area.y + (area.h - total).max(0.0);
        for pe in prepared.iter().rev() {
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
        let vr_arr = crate::player::video_rect(chat_open, s.chat_overlay, s.chat_right, s.chat_size);
        let vr = Rect::new(vr_arr[0] as f32, vr_arr[1] as f32, vr_arr[2] as f32, vr_arr[3] as f32);
        let beside = chat_open && !s.chat_overlay;
        if beside {
            let bg = [0.052, 0.052, 0.068, 1.0];
            ui::fill(p, Rect::new(0.0, 0.0, 1920.0, vr.y), 0.0, bg);
            ui::fill(p, Rect::new(0.0, vr.y + vr.h, 1920.0, 1080.0 - (vr.y + vr.h)), 0.0, bg);
            ui::fill(p, Rect::new(0.0, vr.y, vr.x, vr.h), 0.0, bg);
            ui::fill(p, Rect::new(vr.x + vr.w, vr.y, 1920.0 - (vr.x + vr.w), vr.h), 0.0, bg);
        }
        // Simulator: no video plane exists, so draw a stand-in where the picture would be.
        #[cfg(windows)]
        {
            ui::fill(p, vr, 0.0, [0.075, 0.085, 0.115, 1.0]);
            if !v.title.is_empty() {
                ui::text_raw(p, &format!("video \u{00B7} {}", crate::store::fmt_clock_ms(v.position_ms)), vr.x + vr.w / 2.0, vr.y + vr.h / 2.0 - 34.0, 26, [1.0, 1.0, 1.0, 0.45], ui::ALIGN_CENTER, false);
                ui::text_cut(p, m, &v.title, vr.x + vr.w / 2.0, vr.y + vr.h / 2.0 + 6.0, vr.w - 120.0, 30, [1.0, 1.0, 1.0, 0.62], ui::ALIGN_CENTER, true);
            }
        }
        // Chat panel.
        if chat_open {
            let cw = crate::player::chat_width(s.chat_size);
            let panel = Rect::new(if s.chat_right { 1920.0 - cw } else { 0.0 }, 0.0, cw, 1080.0);
            self.draw_chat(p, cx, m, panel, s, !beside);
        }
        // Loading: the picture is not up yet (a live stream waits for its first clean segment while
        // the proxy works through Twitch's preroll). A spinner over the picture area says so.
        if matches!(v.phase, Phase::Loading) {
            let (lx, ly, lw, lh) = if beside {
                (vr.x, vr.y, vr.w, vr.h)
            } else if chat_open {
                let cw = crate::player::chat_width(s.chat_size);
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
        let shown = self.hud_shown(now);
        let cw = if chat_open { crate::player::chat_width(s.chat_size) } else { 0.0 };
        let (hud_x, hud_w) = if beside {
            (vr.x, vr.w)
        } else if chat_open && s.chat_right {
            (0.0, 1920.0 - cw)
        } else if chat_open {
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
            let ctrls = controls(v);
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
                    Ctrl::Quality => (ui::icon::Kind::Expand, crate::i18n::trf("Quality: {}", &[&v.quality]), 0.0),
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
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::VideoPlane
    }
}
