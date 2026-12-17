//! Pieces several screens share: the wordmark, opening cards, empty states, the toast and the clock.

use crate::host::{Arg, MenuKind, TwHost};
use crate::store::{Card, Feed, FeedKey, Target};
use crate::ui;
use plx_machine::machine::{Cx, Effects, FocusKey, Fx, Measure, NavOp, ScreenEvent};
use plx_ui::{Painter, Rect};

/// The app's wordmark: a small accent badge with the chat icon and "twitchnative".
pub fn logo(p: Painter, x: f32, y: f32) {
    ui::fill(p, Rect::new(x, y, 54.0, 38.0), 10.0, ui::accent());
    ui::icon::draw(p, ui::icon::Kind::Chat, Rect::new(x + 12.0, y + 7.0, 30.0, 24.0), ui::WHITE, true);
    ui::text_raw(p, "twitchnative", x + 68.0, y + 1.0, 30, ui::WHITE, ui::ALIGN_LEFT, true);
}

/// Opens a card and, when it is a live stream, remembers the live channels of the same feed so
/// Left / Right can switch between them during playback.
pub fn open_card_queued(card: &Card, feed: Option<&Feed>, fx: &mut Effects<'_, TwHost>) {
    if let Some(arg) = card.play_arg() {
        if arg.kind == crate::store::PlayKind::Live {
            let mut queue: Vec<crate::store::PlayArg> = Vec::new();
            let mut pos = 0usize;
            if let Some(f) = feed {
                for c in &f.cards {
                    if let Some(a) = c.play_arg() {
                        if a.kind == crate::store::PlayKind::Live {
                            if a.channel.eq_ignore_ascii_case(&arg.channel) {
                                pos = queue.len();
                            }
                            queue.push(a);
                        }
                    }
                }
            }
            if queue.is_empty() || !queue.iter().any(|a| a.channel.eq_ignore_ascii_case(&arg.channel)) {
                queue = vec![arg.clone()];
                pos = 0;
            }
            fx.push(Fx::App(crate::host::AppFx::SetChannelQueue(queue, pos)));
        }
    }
    open_card(card, fx);
}

/// What activating a card does: plays a stream / past broadcast / clip or opens its page.
pub fn open_card(card: &Card, fx: &mut Effects<'_, TwHost>) {
    match &card.target {
        Target::Live { .. } | Target::Vod { .. } | Target::Clip { .. } => {
            if let Some(arg) = card.play_arg() {
                fx.push(Fx::Nav(NavOp::Push(Arg::Player(arg))));
            }
        }
        Target::Category { name, .. } => fx.push(Fx::Nav(NavOp::Push(Arg::Feed(crate::store::FeedKey::Category(name.clone()))))),
        Target::Channel { login, .. } => fx.push(Fx::Nav(NavOp::Push(Arg::Feed(crate::store::FeedKey::Channel(login.clone()))))),
    }
}

/// The card's context menu (hold OK).
pub fn card_menu(key: &crate::store::FeedKey, elem: u32, fx: &mut Effects<'_, TwHost>) {
    fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Card(key.clone(), elem)))));
}

/// A spinner while loading, the error reason, the feed's own empty message, or the generic line.
pub fn empty_state(
    p: Painter,
    m: &dyn Measure,
    feed: Option<&Feed>,
    empty: (&str, &str),
    area: Rect,
    now_ms: u32,
) {
    let cx_txt = |s: &str| crate::i18n::tr(s).to_string();
    let loading = feed.is_none_or(|f| f.loading);
    if loading {
        ui::spinner(p, now_ms, area.x + area.w / 2.0, area.y + area.h / 2.0 - 20.0);
        ui::text(p, "Loading…", area.x + area.w / 2.0, area.y + area.h / 2.0 + 40.0, 28, ui::FAINT, ui::ALIGN_CENTER, false);
        return;
    }
    let f = feed.unwrap();
    let (title, sub) = if let Some((t, s)) = &f.message {
        (t.clone(), s.clone())
    } else if let Some(e) = &f.error {
        (cx_txt("Couldn't load this page"), format!("{e}\n{}", cx_txt("Press OK on the section to retry.")))
    } else {
        (cx_txt(empty.0), cx_txt(empty.1))
    };
    let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    ui::text_raw(p, &title, cx, cy - 56.0, 38, ui::DIM, ui::ALIGN_CENTER, false);
    if !sub.is_empty() {
        let lines = ui::wrap_lines(m, &sub, (area.w - 240.0).max(300.0), 26, false, 3);
        for (i, l) in lines.iter().enumerate() {
            ui::text_raw(p, l, cx, cy + 6.0 + i as f32 * 36.0, 26, ui::FAINT, ui::ALIGN_CENTER, false);
        }
    }
}

/// A transient message at the bottom of the screen.
pub fn toast(p: Painter, cx: &Cx<'_, TwHost>) {
    let Some((msg, until)) = &cx.views.store.toast else { return };
    let now = cx.views.now_ms;
    if (now.wrapping_sub(*until) as i32) >= 0 {
        return;
    }
    let tw = text_w(msg, 28, true) + 72.0;
    let w = tw.min(1600.0);
    let r = Rect::new((1920.0 - w) / 2.0, 960.0, w, 68.0);
    ui::fill(p, r, 34.0, [0.08, 0.08, 0.1, 0.95]);
    p.rring(r, 34.0, 1.5, [1.0, 1.0, 1.0, 0.16]);
    let shown = if text_w(msg, 28, true) <= w - 56.0 {
        msg.clone()
    } else {
        let mut s: String = msg.chars().take(((w - 56.0) / 15.0) as usize).collect();
        s.push('\u{2026}');
        s
    };
    ui::text_raw(p, &shown, 960.0, r.y + 16.0, 28, ui::WHITE, ui::ALIGN_CENTER, true);
}

fn text_w(s: &str, size: i32, bold: bool) -> f32 {
    // A rough width without a Measure: used only to size the toast pill.
    let _ = (size, bold);
    s.chars().count() as f32 * 15.5
}

/// Local time "HH:MM" and date "DD/MM/YYYY" for the pages clock.
pub fn local_clock() -> (String, String) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        #[cfg(windows)]
        let off = crate::sim::local_offset_secs();
        #[cfg(not(windows))]
        let off: i64 = unsafe {
            let t = secs as libc::time_t;
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() {
                0
            } else {
                tm.tm_gmtoff as i64
            }
        };
    let local = secs + off;
    let days = local.div_euclid(86400);
    let sod = local.rem_euclid(86400);
    let (h, mi) = (sod / 3600, (sod % 3600) / 60);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (format!("{h:02}:{mi:02}"), format!("{d:02}/{m:02}/{y}"))
}

/// The clock block drawn in the top-right of list pages.
pub fn clock_block(p: Painter, cx: &Cx<'_, TwHost>, right_x: f32, top: f32) {
    if !cx.views.store.settings.clock_on_pages {
        return;
    }
    let (time, date) = local_clock();
    ui::text_raw(p, &time, right_x, top, 40, ui::WHITE, ui::ALIGN_RIGHT, true);
    ui::text_raw(p, &date, right_x, top + 46.0, 22, ui::DIM, ui::ALIGN_RIGHT, false);
}

/// Draws a card's channel avatar circle (or its initial) and returns whether the image was drawn.
pub fn avatar(p: Painter, url: &str, name: &str, r: Rect) {
    if !ui::image(p, url, r, r.w / 2.0, (300, 300)) {
        ui::fill(p, r, r.w / 2.0, ui::accent());
        let initial: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
        let size = (r.h * 0.46) as i32;
        ui::text_raw(p, &initial, r.x + r.w / 2.0, r.y + (r.h - size as f32 * 1.25) / 2.0, size, ui::WHITE, ui::ALIGN_CENTER, true);
    }
}

/// The next grid cell in reading order after `key`'s card (Right at the end of a row).
pub fn next_row_start(cards: &[Card], key: FocusKey<u32>) -> Option<FocusKey<u32>> {
    let i = cards.iter().position(|c| c.elem == key.elem)?;
    cards.get(i + 1).map(|c| FocusKey { entry: key.entry, elem: c.elem })
}

/// OK on a `Control` element (sidebar rows, lists, keyboard keys) arms a press and its release
/// arrives as `PressCommit`; screens are written against `Activate`, so this turns a commit on
/// one of `mine`'s elements into `Activate` of the focused element.
pub fn press_commit_as_activate(
    ev: &ScreenEvent<TwHost>,
    cx: &Cx<'_, TwHost>,
    mine: impl Fn(u32) -> bool,
) -> Option<ScreenEvent<TwHost>> {
    match ev {
        ScreenEvent::PressCommit(_) => {
            cx.focus.current.map(|k| k.elem).filter(|e| mine(*e)).map(ScreenEvent::Activate)
        }
        _ => None,
    }
}
