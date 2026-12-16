//! Live chat settings drawn inside the player: the same chat customization as Settings › Live
//! chat, in a panel on the opposite side of the chat so every change is visible on the playing
//! picture and chat at once. Geometry and drawing are shared helpers here; PlayerScreen handles
//! the keys and pointer while this panel is open.

use super::settings::{self, ChoiceKey, Opt};
use crate::host::{AppFx, SettingsPage, TwHost};
use crate::settings::Settings;
use crate::ui;
use plx_machine::machine::{Cx, Effects, Fx};
use plx_ui::{Painter, Rect};

pub const ROW_COUNT: usize = 10;
const PANEL_W: f32 = 640.0;
const PANEL_H: f32 = 880.0;
const PANEL_Y: f32 = 90.0;
const ROWS_TOP: f32 = 104.0;
const ROW_H: f32 = 64.0;
const ROW_BOX: f32 = 58.0;

/// The panel sits on the side opposite the chat, so the chat stays visible while it changes.
pub fn panel_rect(chat_right: bool) -> Rect {
    let x = if chat_right { 40.0 } else { 1920.0 - 40.0 - PANEL_W };
    Rect::new(x, PANEL_Y, PANEL_W, PANEL_H)
}

pub fn row_rect(chat_right: bool, i: usize) -> Rect {
    let p = panel_rect(chat_right);
    Rect::new(p.x + 20.0, p.y + ROWS_TOP + i as f32 * ROW_H, p.w - 40.0, ROW_BOX)
}

/// Which row (if any) is under a screen point.
pub fn row_at(chat_right: bool, x: f32, y: f32) -> Option<usize> {
    (0..ROW_COUNT).find(|i| {
        let r = row_rect(chat_right, *i);
        x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    })
}

fn options(cx: &Cx<'_, TwHost>) -> Vec<Opt> {
    settings::rows_for(SettingsPage::Chat, cx).into_iter().skip(1).collect()
}

/// Change row `i` (0 = Chat layout … 9 = Emotes in chat) by one step; this saves the setting at
/// once, and the running player picks it up on the next frame.
pub fn apply(i: usize, dir: i32, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
    let opts = options(cx);
    let Some(opt) = opts.get(i).copied() else { return };
    let settings = &cx.views.store.settings;
    match opt {
        Opt::Toggle(_, k) => {
            let on = settings::toggle_get(settings, k);
            fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut Settings| {
                settings::toggle_set(s, k, !on);
            }))));
        }
        Opt::Choice(_, k) => {
            if dir >= 0 {
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut Settings| {
                    settings::choice_cycle(s, k);
                }))));
            } else {
                // Cycle backwards: forward is the only direction the Settings screen uses.
                let back = match k {
                    ChoiceKey::ChatOverlay => 2,
                    ChoiceKey::ChatSize => 2,
                    ChoiceKey::ChatHeight => 3,
                    ChoiceKey::ChatBg => 5,
                    ChoiceKey::ChatOpacity => 4,
                    _ => 1,
                };
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut Settings| {
                    for _ in 0..back {
                        settings::choice_cycle(s, k);
                    }
                }))));
            }
        }
        _ => {}
    }
    fx.invalidate(plx_machine::present::Provenance::Input);
}

/// Draws the panel (no scrim): the live player, its chat panel or ticker stay visible around it.
pub fn draw(p: Painter, m: &dyn plx_machine::machine::Measure, cx: &Cx<'_, TwHost>, focus: usize) {
    let s = &cx.views.store.settings;
    let opts = options(cx);
    let panel = panel_rect(s.chat_right);
    let acc = ui::accent();
    ui::fill(p, panel, 24.0, [0.062, 0.066, 0.084, 0.965]);
    p.rring(panel, 24.0, 1.6, [acc[0], acc[1], acc[2], 0.42]);
    ui::text(p, "Chat settings", panel.x + 28.0, panel.y + 24.0, 34, ui::WHITE, ui::ALIGN_LEFT, true);
    ui::text(
        p,
        "Changes apply live",
        panel.x + 28.0,
        panel.y + 68.0,
        22,
        [acc[0] * 0.7 + 0.3, acc[1] * 0.7 + 0.42, acc[2] * 0.7 + 0.3, 0.95],
        ui::ALIGN_LEFT,
        false,
    );
    ui::fill(p, Rect::new(panel.x + 24.0, panel.y + 100.0, panel.w - 48.0, 1.0), 0.0, [1.0, 1.0, 1.0, 0.14]);
    for (i, opt) in opts.iter().enumerate() {
        if i >= ROW_COUNT {
            break;
        }
        let r = row_rect(s.chat_right, i);
        let focused = i == focus.min(ROW_COUNT - 1);
        if focused {
            ui::fill(p, r, 12.0, ui::ROW_FOCUS);
        }
        let (label, is_toggle) = match opt {
            Opt::Toggle(l, _) => (*l, true),
            Opt::Choice(l, _) => (*l, false),
            _ => continue,
        };
        let inactive = s.chat_ticker
            && matches!(opt, Opt::Choice(_, k) if matches!(k, ChoiceKey::ChatRight | ChoiceKey::ChatTop | ChoiceKey::ChatHeight));
        let ink = if focused {
            ui::WHITE
        } else if inactive {
            [1.0, 1.0, 1.0, 0.28]
        } else {
            ui::DIM
        };
        let ty = r.y + (r.h - 25.0 * 1.3) / 2.0;
        if is_toggle {
            let room = r.w - 18.0 - 82.0;
            ui::text_cut(p, m, crate::i18n::tr(label), r.x + 18.0, ty, room, 25, ink, ui::ALIGN_LEFT, focused);
            let on = match opt {
                Opt::Toggle(_, k) => settings::toggle_get(s, *k),
                _ => false,
            };
            let sw = Rect::new(r.x + r.w - 22.0 - 52.0, r.y + (r.h - 28.0) / 2.0, 52.0, 28.0);
            ui::fill(p, sw, 14.0, if on { ui::accent() } else { [1.0, 1.0, 1.0, 0.20] });
            let kx = if on { sw.x + sw.w - 4.0 - 20.0 } else { sw.x + 4.0 };
            ui::fill(p, Rect::new(kx, sw.y + 4.0, 20.0, 20.0), 10.0, if on { ui::WHITE } else { [0.85, 0.85, 0.88, 1.0] });
        } else {
            let value = match opt {
                Opt::Choice(_, k) => settings::choice_value(s, *k),
                _ => String::new(),
            };
            let vink = if focused {
                ui::WHITE
            } else if inactive {
                [1.0, 1.0, 1.0, 0.28]
            } else {
                ui::DIM
            };
            ui::text_cut(p, m, crate::i18n::tr(label), r.x + 18.0, ty, r.w - 18.0 - 284.0, 25, ink, ui::ALIGN_LEFT, focused);
            ui::text_cut(p, m, &value, r.x + r.w - 44.0, ty + 2.0, 232.0, 20, vink, ui::ALIGN_RIGHT, false);
            ui::text_raw(
                p,
                "\u{203A}",
                r.x + r.w - 26.0,
                ty - 2.0,
                28,
                if inactive { [1.0, 1.0, 1.0, 0.22] } else { ui::FAINT },
                ui::ALIGN_LEFT,
                false,
            );
        }
    }
    ui::text(
        p,
        "OK changes  \u{00B7}  Left / Right adjusts  \u{00B7}  BACK closes",
        panel.x + panel.w / 2.0,
        panel.y + panel.h - 42.0,
        23,
        ui::FAINT,
        ui::ALIGN_CENTER,
        false,
    );
}
