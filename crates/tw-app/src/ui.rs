//! Small UI building blocks shared by the screens: text drawing, colours, icons, lists, and the
//! card source plx's Grid / Stack draw.

use crate::host::TwHost;
use crate::store::Card;
use plx_machine::machine::{Cx, EntryId, FocusKey, GroupId};
use plx_ui::card_row::TileLabel;
use plx_ui::cards::CardSource;
use plx_ui::screen::{AxisMask, Dir, EdgeRule, ElemKind, GroupKind, GroupSpec, Placed, Seat, Step};
use plx_ui::widgets::Art;
use plx_ui::{Painter, Rect};
use std::ffi::CString;

pub const ALIGN_LEFT: i32 = 0;
pub const ALIGN_CENTER: i32 = 1;
pub const ALIGN_RIGHT: i32 = 2;

pub const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
pub const DIM: [f32; 4] = [1.0, 1.0, 1.0, 0.66];
pub const FAINT: [f32; 4] = [1.0, 1.0, 1.0, 0.38];
pub const PANEL: [f32; 4] = [0.06, 0.06, 0.08, 0.94];
pub const ROW_FOCUS: [f32; 4] = [1.0, 1.0, 1.0, 0.16];
pub const SCRIM: [f32; 4] = [0.0, 0.0, 0.0, 0.62];

/// Accent colours: Twitch purple is the default, then the usual picks.
const ACCENT_NAMES: [&str; 6] = ["purple", "red", "blue", "green", "orange", "pink"];
const ACCENTS: [[f32; 4]; 6] = [
    [0.569, 0.275, 1.0, 1.0],
    [1.0, 0.16, 0.24, 1.0],
    [0.16, 0.47, 1.0, 1.0],
    [0.12, 0.72, 0.38, 1.0],
    [1.0, 0.55, 0.1, 1.0],
    [1.0, 0.35, 0.66, 1.0],
];
static ACCENT_IDX: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn accent() -> [f32; 4] {
    ACCENTS[ACCENT_IDX.load(std::sync::atomic::Ordering::Relaxed) as usize % ACCENTS.len()]
}

pub fn set_accent(name: &str) {
    let i = ACCENT_NAMES.iter().position(|n| *n == name).unwrap_or(0) as u8;
    ACCENT_IDX.store(i, std::sync::atomic::Ordering::Relaxed);
}

pub fn accent_named(name: &str) -> Option<[f32; 4]> {
    ACCENT_NAMES.iter().position(|n| *n == name).map(|i| ACCENTS[i])
}

static CARD_COLS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(4);

pub fn card_cols() -> usize {
    CARD_COLS.load(std::sync::atomic::Ordering::Relaxed).clamp(3, 5) as usize
}

pub fn set_card_cols(n: u8) {
    CARD_COLS.store(n.clamp(3, 5), std::sync::atomic::Ordering::Relaxed);
}

static TITLES_UNDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn titles_under() -> bool {
    TITLES_UNDER.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_titles_under(on: bool) {
    TITLES_UNDER.store(on, std::sync::atomic::Ordering::Relaxed);
    plx_ui::card_row::set_label_band_extra(if on { UNDER_EXTRA } else { 0.0 });
}

/// Room every row keeps under its cards for the caption panel (two title lines, one detail line).
const UNDER_EXTRA: f32 = 128.0;
const PANEL_GAP: f32 = 6.0;
const PANEL_H: f32 = 106.0;
const PANEL_PAD: f32 = 14.0;
const PANEL_RAD: f32 = 14.0;
const PANEL_IDLE: [f32; 4] = [1.0, 1.0, 1.0, 0.07];

pub const GROUND: (f32, f32, f32) = (0.063, 0.066, 0.078);

static BLACK_BG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_black_background(on: bool) {
    BLACK_BG.store(on, std::sync::atomic::Ordering::Relaxed);
    plx_gfx::gfx::tokens::set_clear_black(on);
    plx_gfx::gfx::tokens::set_clear_app(GROUND);
}

pub fn bg_rgb() -> (f32, f32, f32) {
    if BLACK_BG.load(std::sync::atomic::Ordering::Relaxed) {
        (0.0, 0.0, 0.0)
    } else {
        GROUND
    }
}

static ANIMATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A time-driven animation needs another frame.
pub fn animating() {
    ANIMATING.store(true, std::sync::atomic::Ordering::Relaxed);
    plx_machine::idle::note_motion();
}

/// Taken by the main loop once per frame: present the next frame too.
pub fn take_animating() -> bool {
    ANIMATING.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Sidebar shown over the content (pointer/wheel edge scroll rules).
static SIDEBAR_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_sidebar_shown(on: bool) {
    SIDEBAR_SHOWN.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn sidebar_shown() -> bool {
    SIDEBAR_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Option menus open (wheel / pointer edges step their rows instead of scrolling a page).
pub static MENUS_OPEN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn menu_open() -> bool {
    MENUS_OPEN.load(std::sync::atomic::Ordering::Relaxed) > 0
}

/// A chat panel is open over the player.
pub static CHAT_OPEN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn chat_open() -> bool {
    CHAT_OPEN.load(std::sync::atomic::Ordering::Relaxed) > 0
}

/// The default mini player rectangle (16:9) on the 1920x1080 canvas: bottom-right corner.
pub const PIP_RECT: Rect = Rect::new(1576.0, 876.0, 320.0, 180.0);

/// The mini player rectangle for the chosen corner (0 bottom-right, 1 bottom-left, 2 top-right,
/// 3 top-left) and size (0 small, 1 medium, 2 large), with a 24 px screen margin.
pub fn pip_rect(corner: u8, size: u8) -> Rect {
    let w = [320.0f32, 480.0, 640.0][size.min(2) as usize];
    let h = (w * 9.0 / 16.0).round();
    let right = matches!(corner.min(3), 0 | 2);
    let top = matches!(corner.min(3), 2 | 3);
    let x = if right { 1920.0 - w - 24.0 } else { 24.0 };
    let y = if top { 24.0 } else { 1080.0 - h - 24.0 };
    Rect::new(x, y, w, h)
}

/// The UI rectangle (physical pixels) left free beside a docked mini player: the whole UI is
/// scaled uniformly into it so nothing is covered by the stream while browsing.
pub fn pip_ui_rect(corner: u8, size: u8) -> Option<(i32, i32, i32, i32)> {
    let pip = pip_rect(corner, size);
    let band = pip.w + 48.0;
    let ui_w = 1920.0 - band;
    if ui_w < 640.0 {
        return None;
    }
    let scale = ui_w / 1920.0;
    let ui_h = (1080.0 * scale).round();
    let right = matches!(corner.min(3), 0 | 2);
    let ui_x = if right { 0.0 } else { band };
    let ui_y = ((1080.0 - ui_h) / 2.0).round();
    Some((ui_x as i32, ui_y as i32, ui_w.round() as i32, ui_h as i32))
}

/// Set by shelf pages (browse / feed) while they show a page-scrolling Stack.
pub static PAGE_SCROLLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn wheel_scrolls_page(screen: Option<&str>) -> bool {
    if menu_open() {
        return false;
    }
    match screen {
        Some("browse") | Some("feed") => PAGE_SCROLLS.load(std::sync::atomic::Ordering::Relaxed),
        _ => false,
    }
}

/// The player's dimming for a panel over the video (`percent` 0..=100).
static PLAYER_DIM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_player_dim(percent: u32) {
    PLAYER_DIM.store(percent.min(100), std::sync::atomic::Ordering::Relaxed);
}

pub fn player_dim() -> f32 {
    PLAYER_DIM.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0
}

/// Draws `s` translated to the current language. Returns the text width.
pub fn text(p: Painter, s: &str, x: f32, y: f32, size: i32, col: [f32; 4], align: i32, bold: bool) -> f32 {
    let t = crate::i18n::tr(s);
    text_raw(p, t, x, y, size, col, align, bold)
}

/// Draws `s` as given (titles, names, chat messages).
pub fn text_raw(p: Painter, s: &str, x: f32, y: f32, size: i32, col: [f32; 4], align: i32, bold: bool) -> f32 {
    let Ok(c) = CString::new(s.replace('\0', "")) else { return 0.0 };
    p.text(c.as_ptr(), x, y, size, col, align, bold as i32)
}

pub fn text_width(m: &dyn plx_machine::machine::Measure, s: &str, size: i32, bold: bool) -> f32 {
    CString::new(s.replace('\0', "")).map_or(0.0, |c| m.width(&c, size, bold))
}

/// `s` on one line of at most `w` px, cut cleanly when it does not fit. Returns the width drawn.
pub fn text_cut(p: Painter, m: &dyn plx_machine::machine::Measure, s: &str, x: f32, y: f32, w: f32, size: i32, col: [f32; 4], align: i32, bold: bool) -> f32 {
    let tw = text_width(m, s, size, bold);
    if tw <= w {
        return text_raw(p, s, x, y, size, col, align, bold);
    }
    // Cut to the characters that fit, with an ellipsis.
    let mut lo = 0usize;
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut hi = chars.len();
    let suffix = "\u{2026}";
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let end = chars.get(mid).map_or(s.len(), |(i, _)| *i);
        if text_width(m, &format!("{}{}", &s[..end], suffix), size, bold) <= w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = chars.get(lo).map_or(s.len(), |(i, _)| *i);
    let cut = if lo == 0 { suffix.to_string() } else { format!("{}{}", &s[..end], suffix) };
    let left = match align {
        ALIGN_CENTER => x - w / 2.0,
        ALIGN_RIGHT => x - w,
        _ => x,
    };
    text_raw(p, &cut, left, y, size, col, ALIGN_LEFT, bold)
}

/// The longest start of `s` (byte length at a character boundary) no wider than `w` px.
pub fn fit_prefix(m: &dyn plx_machine::machine::Measure, s: &str, w: f32, size: i32, bold: bool) -> usize {
    let ends: Vec<usize> = s.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let (mut lo, mut hi) = (0usize, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if text_width(m, &s[..ends[mid - 1]], size, bold) <= w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        0
    } else {
        ends[lo - 1]
    }
}

/// `s` word-wrapped into at most `max` lines of `w` px.
pub fn wrap_lines(m: &dyn plx_machine::machine::Measure, s: &str, w: f32, size: i32, bold: bool, max: usize) -> Vec<String> {
    let width = |t: &str| text_width(m, t, size, bold);
    let mut lines: Vec<String> = Vec::new();
    let mut rest = s.trim();
    while !rest.is_empty() && lines.len() < max {
        if lines.len() + 1 == max || width(rest) <= w {
            lines.push(rest.to_string());
            break;
        }
        let mut line = String::new();
        let mut used = 0;
        for word in rest.split_inclusive(' ') {
            let trial = format!("{line}{word}");
            if !line.is_empty() && width(trial.trim_end()) > w {
                break;
            }
            line = trial;
            used += word.len();
        }
        if line.trim().is_empty() || width(line.trim_end()) > w {
            let n = fit_prefix(m, rest, w, size, bold);
            if n == 0 {
                lines.push(rest.to_string());
                break;
            }
            lines.push(rest[..n].to_string());
            rest = rest[n..].trim_start();
            continue;
        }
        lines.push(line.trim_end().to_string());
        rest = rest[used..].trim_start();
    }
    lines
}

pub fn fill(p: Painter, r: Rect, rad: f32, col: [f32; 4]) {
    p.rect(r, rad, col, col, 0.0);
}

/// Draws an image from our thumbnail source in `r` (rounded by `rad`); false while not loaded yet.
pub fn image(p: Painter, url: &str, r: Rect, rad: f32, px: (i32, i32)) -> bool {
    if url.is_empty() {
        return false;
    }
    let _ = plx_ui::tex::warm_ahead_on(IMG_SRV, url, px.0, px.1, false);
    let (tex, _, _) = plx_ui::tex::resolve_wh_on(IMG_SRV, url, px.0, px.1, false);
    if tex == 0 {
        return false;
    }
    p.tex(tex, r, rad, [1.0, 1.0, 1.0, 1.0]);
    true
}

/// The server id our thumbnail source answers on (it ignores the id).
pub const IMG_SRV: u16 = 0;

/// A ring of dots chasing round (loading), centred on `x, y`.
pub fn spinner(p: Painter, now_ms: u32, x: f32, y: f32) {
    let n = 10;
    let head = (now_ms / 80) as usize % n;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let (dx, dy) = (x + 40.0 * a.sin(), y - 40.0 * a.cos());
        let age = (head + n - i) % n;
        let alpha = 0.15 + 0.8 * (1.0 - age as f32 / n as f32);
        fill(p, Rect::new(dx - 6.0, dy - 6.0, 12.0, 12.0), 6.0, [1.0, 1.0, 1.0, alpha]);
    }
    animating();
}

/// A 16:9 card style that fits `cols` cards (with `gap`) into `width`.
pub fn card_style(cols: usize, width: f32, gap: f32) -> plx_ui::card_row::RowStyle {
    let w = ((width - (cols as f32 - 1.0) * gap) / cols as f32).floor();
    plx_ui::card_row::RowStyle { w, h: (w * 9.0 / 16.0).floor(), gap, ..plx_ui::card_row::RowStyle::HOME }
}

/// A 3:4 portrait card style (game covers / box art) that fits `cols` cards into `width`.
pub fn card_style_portrait(cols: usize, width: f32, gap: f32) -> plx_ui::card_row::RowStyle {
    let w = ((width - (cols as f32 - 1.0) * gap) / cols as f32).floor();
    plx_ui::card_row::RowStyle { w, h: (w * 4.0 / 3.0).floor(), gap, ..plx_ui::card_row::RowStyle::HOME }
}

/// A card that stands for a category (a game's cover art, 3:4) rather than a stream or video (16:9).
pub fn is_category_card(c: &Card) -> bool {
    matches!(c.target, crate::store::Target::Category { .. })
}

/// One pointer stop: hovering focuses it, a click presses it (OK).
pub fn stop(f: &mut plx_ui::screen::DrawFrame<'_, '_, TwHost>, key: FocusKey<u32>, rect: Rect, clip: Rect) {
    use plx_ui::screen::{Activate, Hover, Stop};
    let p = f.painter;
    f.stop(p, Stop { key, rect, rest_rect: rect, clip, hover: Hover::Focus, activate: Activate::Press });
}

/// Faint arrows at the ends of card rows that run on past the screen edge.
pub fn draw_row_arrows(_p: Painter, _left: f32, _right: f32) {}

/// A page header's ground over `r`, so content scrolled under the title is hidden.
pub fn header_band(p: Painter, r: Rect) {
    let c = bg_rgb();
    let bg = [c.0, c.1, c.2, 1.0];
    let fade = 28.0;
    p.rect(Rect::new(r.x, r.y, r.w, (r.h - fade).max(0.0)), 0.0, bg, bg, 0.0);
    p.rect(Rect::new(r.x, r.y + (r.h - fade).max(0.0), r.w, fade), 0.0, bg, [c.0, c.1, c.2, 0.0], 0.0);
}

/// One row of a vertical list.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub active: bool,
    pub icon: Option<icon::Kind>,
    pub swatch: Option<[f32; 4]>,
    /// Label and value are drawn as given (already translated / user content).
    pub raw: bool,
}

impl Row {
    pub fn new(label: impl Into<String>) -> Row {
        Row { label: label.into(), ..Default::default() }
    }
    pub fn value(mut self, v: impl Into<String>) -> Row {
        self.value = Some(v.into());
        self
    }
    pub fn active(mut self, on: bool) -> Row {
        self.active = on;
        self
    }
    pub fn icon(mut self, k: icon::Kind) -> Row {
        self.icon = Some(k);
        self
    }
    pub fn swatch(mut self, c: Option<[f32; 4]>) -> Row {
        self.swatch = c;
        self
    }
    pub fn raw(mut self) -> Row {
        self.raw = true;
        self
    }
}

/// A focusable vertical list. Elements are `base + index`.
#[derive(Clone, Copy, Debug)]
pub struct VList {
    pub entry: EntryId,
    pub group: GroupId,
    pub base: u32,
    pub rect: Rect,
    pub row_h: f32,
    pub text_size: i32,
}

impl VList {
    pub fn rows_visible(&self) -> usize {
        (self.rect.h / self.row_h).floor().max(1.0) as usize
    }
    pub fn elem(&self, i: usize) -> u32 {
        self.base + i as u32
    }
    pub fn index(&self, e: u32, len: usize) -> Option<usize> {
        e.checked_sub(self.base).map(|i| i as usize).filter(|&i| i < len)
    }
    pub fn key(&self, i: usize) -> FocusKey<u32> {
        FocusKey { entry: self.entry, elem: self.elem(i) }
    }
    pub fn top_for(&self, focus: Option<usize>, len: usize) -> usize {
        let vis = self.rows_visible();
        match focus {
            Some(f) if f >= vis => (f + 1 - vis).min(len.saturating_sub(vis)),
            _ => 0,
        }
    }
    pub fn row_rect(&self, i: usize, top: usize) -> Rect {
        Rect::new(self.rect.x, self.rect.y + (i as f32 - top as f32) * self.row_h, self.rect.w, self.row_h - 6.0)
    }
    pub fn spec(&self, len: usize) -> GroupSpec {
        GroupSpec {
            id: self.group,
            kind: GroupKind::Column,
            seat: Seat::Remembered,
            reachable: AxisMask::BOTH,
            edge: [EdgeRule::Geometric; 4],
            extent: self.rect,
            len,
            elem: ElemKind::Control,
        }
    }
    pub fn spec_left_back(&self, len: usize) -> GroupSpec {
        let mut g = self.spec(len);
        g.edge[2] = EdgeRule::Nav(plx_machine::machine::NavOpKind::Back);
        g
    }
    pub fn place(&self, e: u32, len: usize, focus: Option<usize>) -> Option<Placed> {
        let i = self.index(e, len)?;
        let r = self.row_rect(i, self.top_for(focus, len));
        Some(Placed { rect: r, rest_rect: r, clip: self.rect, index: Some(i as u32) })
    }
    pub fn neighbour(&self, key: FocusKey<u32>, dir: Dir, len: usize) -> Step<u32> {
        let Some(i) = self.index(key.elem, len) else { return Step::Edge };
        match dir {
            Dir::Up if i > 0 => Step::Move(self.key(i - 1)),
            Dir::Down if i + 1 < len => Step::Move(self.key(i + 1)),
            _ => Step::Edge,
        }
    }
    pub fn focused(&self, cx: &Cx<'_, TwHost>, len: usize) -> Option<usize> {
        cx.focus.current.filter(|k| k.entry == self.entry).and_then(|k| self.index(k.elem, len))
    }
    pub fn stops(&self, f: &mut plx_ui::screen::DrawFrame<'_, '_, TwHost>, len: usize) {
        let focus = self.focused(f.cx, len);
        let top = self.top_for(focus, len);
        for i in (top..len).take(self.rows_visible()) {
            stop(f, FocusKey { entry: self.entry, elem: self.elem(i) }, self.row_rect(i, top), self.rect);
        }
    }
    /// Draws the visible rows; a label (and value) too long for its row is cut with an ellipsis.
    pub fn draw(&self, p: Painter, m: &dyn plx_machine::machine::Measure, rows: &[Row], focus: Option<usize>) {
        let top = self.top_for(focus, rows.len());
        let vis = self.rows_visible();
        for (i, row) in rows.iter().enumerate().skip(top).take(vis) {
            let r = self.row_rect(i, top);
            let focused = focus == Some(i);
            if focused {
                fill(p, r, 12.0, ROW_FOCUS);
            }
            if row.active {
                fill(p, Rect::new(r.x, r.y + 12.0, 6.0, r.h - 24.0), 3.0, accent());
            }
            let ty = r.y + (r.h - self.text_size as f32 * 1.3) / 2.0;
            let col = if focused || row.active { WHITE } else { DIM };
            let mut lx = r.x + 28.0;
            if let Some(k) = row.icon {
                let s = self.text_size as f32 * 1.15;
                icon::draw(p, k, Rect::new(lx, r.y + (r.h - s) / 2.0, s, s), col, false);
                lx += s + 20.0;
            }
            if let Some(c) = row.swatch {
                let d = self.text_size as f32;
                fill(p, Rect::new(lx - 2.0, r.y + r.h / 2.0 - d / 2.0 - 2.0, d + 4.0, d + 4.0), d / 2.0 + 2.0, [1.0, 1.0, 1.0, 0.5]);
                fill(p, Rect::new(lx, r.y + r.h / 2.0 - d / 2.0, d, d), d / 2.0, c);
                lx += d + 20.0;
            }
            let bold = focused || row.active;
            let tr = |s: &str| if row.raw { s.to_string() } else { crate::i18n::tr(s).to_string() };
            let right = r.x + r.w - 24.0;
            let mut vw = 0.0;
            if let Some(v) = &row.value {
                let v = tr(v);
                vw = text_width(m, &v, self.text_size, false).min((r.w - 56.0) / 2.0);
                text_cut(p, m, &v, right, ty, vw, self.text_size, if focused { WHITE } else { DIM }, ALIGN_RIGHT, false);
            }
            let room = (right - lx - if vw > 0.0 { vw + 24.0 } else { 0.0 }).max(40.0);
            text_cut(p, m, &tr(&row.label), lx, ty, room, self.text_size, col, ALIGN_LEFT, bold);
        }
        if top > 0 {
            text_raw(p, "\u{25B2}", self.rect.x + self.rect.w / 2.0, self.rect.y - 34.0, 22, FAINT, ALIGN_CENTER, false);
        }
        if top + vis < rows.len() {
            text_raw(p, "\u{25BC}", self.rect.x + self.rect.w / 2.0, self.rect.y + self.rect.h, 22, FAINT, ALIGN_CENTER, false);
        }
    }
}

/// The channel login a card belongs to, when it has one.
pub fn card_login(c: &Card) -> Option<&str> {
    match &c.target {
        crate::store::Target::Live { login, .. } | crate::store::Target::Channel { login, .. } => Some(login),
        crate::store::Target::Vod { channel, .. } | crate::store::Target::Clip { channel, .. } => Some(channel),
        crate::store::Target::Category { .. } => None,
    }
}

/// Whether the card's channel is in the viewer's favorites (gold star on the card).
pub fn card_favorite(c: &Card, favorites: &[crate::store::Favorite]) -> bool {
    card_login(c).is_some_and(|l| favorites.iter().any(|f| f.login.eq_ignore_ascii_case(l)))
}

/// Cards of a feed for plx's Grid / Stack.
pub struct CardsSrc<'a> {
    pub cards: &'a [Card],
    pub favorites: &'a [crate::store::Favorite],
}

impl CardSource<TwHost> for CardsSrc<'_> {
    fn len(&self) -> usize {
        self.cards.len()
    }
    fn elem(&self, i: usize) -> u32 {
        self.cards[i].elem
    }
    fn index_of(&self, e: &u32) -> Option<usize> {
        self.cards.iter().position(|c| c.elem == *e)
    }
    fn art(&self, i: usize) -> Art<'_> {
        let c = &self.cards[i];
        if matches!(c.target, crate::store::Target::Channel { .. }) {
            // Channel cards draw their own avatar / initial in `overlay`.
            return Art::Poster(None);
        }
        Art::Thumb { sid: IMG_SRV, key: c.thumb.as_str(), res: (480, 270) }
    }
    fn label(&self, i: usize) -> TileLabel {
        if titles_under() {
            return TileLabel::from_lines([None, None]);
        }
        TileLabel::from_lines([Some(self.cards[i].title.clone()), Some(self.cards[i].detail.clone())])
    }
    fn progress(&self, i: usize) -> Option<f32> {
        self.cards[i].progress.map(|p| p as f32 / 100.0)
    }
    fn more(&self) -> bool {
        false
    }
    fn more_after(&self) -> bool {
        false
    }
    fn overlay(&self, p: Painter, i: usize, tile: &plx_ui::cards::Tile, m: &dyn plx_machine::machine::Measure) {
        let c = &self.cards[i];
        let r = tile.rect;
        if tile.focused {
            if c.live {
                if let crate::store::Target::Live { login, .. } = &c.target {
                    // `tile.rect` is in the parent painter's local space (vertical scroll / screen
                    // transitions shift it): store the screen rect so the hole and video plane align
                    // with the drawn card.
                    let (screen_r, _, _) = p.to_screen(r);
                    crate::preview::note(login, screen_r);
                } else {
                    crate::preview::clear();
                }
            } else {
                crate::preview::clear();
            }
        }
        if matches!(c.target, crate::store::Target::Channel { .. }) {
            self.channel_face(p, c, r, m, tile.focused);
        } else if c.thumb.is_empty() {
            fill(p, r, 18.0, [0.13, 0.14, 0.18, 1.0]);
            let s = (r.h.min(r.w) * 0.30).min(96.0);
            let icon_kind = if is_category_card(c) { icon::Kind::Gamepad } else { icon::Kind::Play };
            icon::draw(p, icon_kind, Rect::new(r.x + (r.w - s) / 2.0, r.y + (r.h - s) / 2.0, s, s), [1.0, 1.0, 1.0, 0.75], icon_kind == icon::Kind::Play);
        }
        if titles_under() {
            let w0 = (r.w - 2.0 * PANEL_PAD).max(40.0);
            let panel = Rect::new(r.x, r.y + r.h + PANEL_GAP, r.w, PANEL_H);
            fill(p, panel, PANEL_RAD, PANEL_IDLE);
            let (x, y) = (panel.x + PANEL_PAD, panel.y + 10.0);
            let lines = wrap_lines(m, &c.title, w0, 23, true, 2);
            let ink = [1.0, 1.0, 1.0, 0.95];
            if let Some(l1) = lines.first() {
                text_cut(p, m, l1, x, y, w0, 23, ink, ALIGN_LEFT, true);
            }
            if let Some(l2) = lines.get(1) {
                text_cut(p, m, l2, x, y + 29.0, w0, 23, ink, ALIGN_LEFT, true);
            }
            text_cut(p, m, &c.detail, x, y + 62.0, w0, 19, DIM, ALIGN_LEFT, false);
        }
        self.badge(p, i, tile);
        if card_favorite(c, self.favorites) {
            // Gold star, top-left: this channel is a favorite.
            icon::draw(p, icon::Kind::Star, Rect::new(r.x + 10.0, r.y + 10.0, 30.0, 30.0), [1.0, 0.84, 0.25, 1.0], true);
        }
    }
}

impl CardsSrc<'_> {
    /// A channel card: a dark ground with the channel's round avatar (or its initial) centred.
    fn channel_face(&self, p: Painter, c: &Card, r: Rect, m: &dyn plx_machine::machine::Measure, focused: bool) {
        let bg = if c.offline { [0.10, 0.10, 0.13, 1.0] } else { [0.16, 0.10, 0.28, 1.0] };
        fill(p, r, 18.0, bg);
        if c.live {
            let mut a = accent();
            a[3] = 0.35;
            fill(p, Rect::new(r.x, r.y + r.h * 0.55, r.w, r.h * 0.45), 18.0, a);
        }
        let d = (r.h * 0.48).min(96.0);
        let cr = Rect::new(r.x + (r.w - d) / 2.0, r.y + (r.h - d) / 2.0, d, d);
        if !image(p, &c.thumb, cr, d / 2.0, (300, 300)) {
            let mut a = accent();
            if c.offline {
                a = [0.35, 0.35, 0.42, 1.0];
            }
            fill(p, cr, d / 2.0, a);
            let initial: String = c.title.chars().find(|ch| ch.is_alphanumeric()).map(|ch| ch.to_uppercase().collect()).unwrap_or_else(|| "?".into());
            let size = (d * 0.48) as i32;
            text_raw(p, &initial, cr.x + cr.w / 2.0, cr.y + (cr.h - size as f32 * 1.25) / 2.0, size, WHITE, ALIGN_CENTER, true);
            let _ = m;
        }
        if focused {
            p.rring(r, 18.0, 3.0, [1.0, 1.0, 1.0, 0.85]);
        }
    }

    /// The LIVE / duration badge in the bottom-right corner of the thumbnail, and an OFFLINE one.
    fn badge(&self, p: Painter, i: usize, tile: &plx_ui::cards::Tile) {
        let c = &self.cards[i];
        let r = tile.rect;
        if let Some(b) = &c.badge {
            let w = 13.0 * b.chars().count() as f32 + 24.0;
            let badge = Rect::new(r.x + r.w - w - 10.0, r.y + r.h - 42.0, w, 32.0);
            fill(p, badge, 6.0, if c.live { accent() } else { [0.0, 0.0, 0.0, 0.80] });
            text_raw(p, b, badge.x + w / 2.0, badge.y + 4.0, 20, WHITE, ALIGN_CENTER, true);
        } else if c.offline {
            let label = crate::i18n::tr("Offline");
            let w = 12.0 * label.chars().count() as f32 + 24.0;
            let badge = Rect::new(r.x + 10.0, r.y + r.h - 42.0, w, 32.0);
            fill(p, badge, 6.0, [0.0, 0.0, 0.0, 0.72]);
            text(p, label, badge.x + w / 2.0, badge.y + 4.0, 20, DIM, ALIGN_CENTER, true);
        }
    }
}

/// Line icons (shapes after Lucide, ISC licence), drawn through plx's SVG mask renderer and tinted.
pub mod icon {
    use plx_ui::{Painter, Rect};
    const HEAD: &str = r##"<svg viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">"##;
    const PLAY: &str = r##"<path d="M6 3l14 9-14 9z"/>"##;
    const PAUSE: &str = r##"<path d="M6 4h4v16H6z"/><path d="M14 4h4v16h-4z"/>"##;
    const CHAT: &str = r##"<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/>"##;
    const GEAR: &str = r##"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"##;
    const HOME: &str = r##"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"##;
    const USERS: &str = r##"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>"##;
    const HISTORY: &str = r##"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>"##;
    const STAR: &str = r##"<path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z"/>"##;
    const TRENDING: &str = r##"<path d="M22 7 13.5 15.5 8.5 10.5 2 17"/><path d="M16 7h6v6"/>"##;
    const SEARCH: &str = r##"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"##;
    const USER: &str = r##"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"##;
    const LIVE: &str = r##"<path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9"/><path d="M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"/><circle cx="12" cy="12" r="2"/><path d="M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"/><path d="M19.1 4.9C23 8.8 23 15.1 19.1 19"/>"##;
    const CLOCK: &str = r##"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"##;
    const INFO: &str = r##"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"##;
    const LIST: &str = r##"<path d="M3 6h.01"/><path d="M3 12h.01"/><path d="M3 18h.01"/><path d="M8 6h13"/><path d="M8 12h13"/><path d="M8 18h13"/>"##;
    const GAMEPAD: &str = r##"<path d="M6 12h4"/><path d="M8 10v4"/><path d="M15 13h.01"/><path d="M18 11h.01"/><path d="M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"/>"##;
    const CHEVRON: &str = r##"<path d="m9 18 6-6-6-6"/>"##;
    const CLOSE: &str = r##"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"##;
    const EXPAND: &str = r##"<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>"##;
    const REFRESH: &str = r##"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M3 21v-5h5"/>"##;
    const GLOBE: &str = r##"<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>"##;
    const HEART: &str = r##"<path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/>"##;
    const SEND: &str = r##"<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/>"##;

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Kind {
        Play,
        Pause,
        Chat,
        Gear,
        Home,
        Users,
        History,
        Star,
        Heart,
        Trending,
        Search,
        User,
        Live,
        Clock,
        Info,
        List,
        Gamepad,
        Chevron,
        Close,
        Expand,
        Refresh,
        Globe,
        Send,
    }

    fn svg(k: Kind, filled: bool) -> &'static str {
        use std::sync::OnceLock;
        static S: OnceLock<Vec<String>> = OnceLock::new();
        let all = S.get_or_init(|| {
            let mut v = Vec::new();
            for body in [PLAY, PAUSE, CHAT, GEAR, HOME, USERS, HISTORY, STAR, HEART, TRENDING, SEARCH, USER, LIVE, CLOCK, INFO, LIST, GAMEPAD, CHEVRON, CLOSE, EXPAND, REFRESH, GLOBE, SEND] {
                v.push(format!("{HEAD}{body}</svg>"));
                v.push(format!("{}{body}</svg>", HEAD.replace(r##"fill="none""##, r##"fill="#ffffff""##)));
            }
            v
        });
        let i = match k {
            Kind::Play => 0,
            Kind::Pause => 2,
            Kind::Chat => 4,
            Kind::Gear => 6,
            Kind::Home => 8,
            Kind::Users => 10,
            Kind::History => 12,
            Kind::Star => 14,
            Kind::Heart => 16,
            Kind::Trending => 18,
            Kind::Search => 20,
            Kind::User => 22,
            Kind::Live => 24,
            Kind::Clock => 26,
            Kind::Info => 28,
            Kind::List => 30,
            Kind::Gamepad => 32,
            Kind::Chevron => 34,
            Kind::Close => 36,
            Kind::Expand => 38,
            Kind::Refresh => 40,
            Kind::Globe => 42,
            Kind::Send => 44,
        };
        &all[i + filled as usize]
    }

    /// Draws icon `k` in the square `r`, `filled` for an active state.
    pub fn draw(p: Painter, k: Kind, r: Rect, tint: [f32; 4], filled: bool) {
        plx_ui::icons::draw_svg(p, plx_ui::icons::Svg::new(svg(k, filled)), r, tint);
    }
}
