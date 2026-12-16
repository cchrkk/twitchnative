//! On-screen keyboard for writing a live chat message: a text field with the draft, a QWERTY
//! keyboard with punctuation, shift, backspace and Space / Clear / Cancel / Send buttons. Works
//! with the remote D-pad and the Magic Remote pointer on every TV and on the simulator.

use super::common;
use crate::host::{AppFx, TwHost};
use crate::ui;
use plx_machine::machine::{
    Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent,
};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const KEY_BASE: u32 = 0x6200_0000;
const G: GroupId = GroupId(1);
const MAX_CHARS: usize = 500;
const UNIT_W: f32 = 118.0;
const GAP: f32 = 12.0;
const KEY_H: f32 = 64.0;
const ROW_GAP: f32 = 10.0;
const KEY_Y0: f32 = 272.0;
const FIELD: Rect = Rect::new(186.0, 160.0, 1548.0, 82.0);
const PANEL: Rect = Rect::new(140.0, 70.0, 1640.0, 930.0);
const FULL: Rect = Rect::new(0.0, 0.0, 1920.0, 1080.0);

#[derive(Clone, Copy, PartialEq)]
enum KeyAct {
    Char(char),
    Shift,
    Backspace,
    Clear,
    Space,
    Send,
    Cancel,
}

#[derive(Clone)]
struct KeyView {
    label: String,
    act: KeyAct,
    rect: Rect,
}

#[derive(Default)]
struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

pub struct ChatInputScreen {
    entry: EntryId,
    text: String,
    shift: bool,
    state: State,
}

fn row_width(units: &[(f32, String, KeyAct)]) -> f32 {
    units.iter().map(|(u, _, _)| *u * UNIT_W + (*u - 1.0) * GAP).sum::<f32>() + GAP * (units.len().saturating_sub(1) as f32)
}

impl ChatInputScreen {
    pub fn new(entry: EntryId) -> Self {
        ChatInputScreen { entry, text: String::new(), shift: false, state: State::default() }
    }

    fn sync_state(&mut self) {
        self.state = State(format!("chatinput:{}:{}", self.text, self.shift as u8));
    }

    fn keys(&self) -> Vec<KeyView> {
        let upper = |s: &str| -> Vec<(f32, String, KeyAct)> {
            s.chars()
                .map(|c| {
                    let label = if self.shift { c.to_ascii_uppercase().to_string() } else { c.to_string() };
                    (1.0, label, KeyAct::Char(c))
                })
                .collect()
        };
        let mut rows: Vec<(f32, Vec<(f32, String, KeyAct)>)> = Vec::new();
        rows.push((KEY_Y0, upper("qwertyuiop")));
        rows.push((KEY_Y0 + 1.0 * (KEY_H + ROW_GAP), upper("asdfghjkl")));
        let mut r3 = vec![
            (1.0, if self.shift { "ABC".to_string() } else { "Abc".to_string() }, KeyAct::Shift),
        ];
        r3.extend(upper("zxcvbnm"));
        r3.push((1.0, crate::i18n::tr("Del").to_string(), KeyAct::Backspace));
        rows.push((KEY_Y0 + 2.0 * (KEY_H + ROW_GAP), r3));
        let digits = "1234567890!?";
        rows.push((
            KEY_Y0 + 3.0 * (KEY_H + ROW_GAP),
            digits.chars().map(|c| (1.0, c.to_string(), KeyAct::Char(c))).collect(),
        ));
        let sym1 = ".,'\"-_/@#():";
        rows.push((
            KEY_Y0 + 4.0 * (KEY_H + ROW_GAP),
            sym1.chars().map(|c| (1.0, c.to_string(), KeyAct::Char(c))).collect(),
        ));
        let sym2 = ";&%+=*[]^~`$";
        rows.push((
            KEY_Y0 + 5.0 * (KEY_H + ROW_GAP),
            sym2.chars().map(|c| (1.0, c.to_string(), KeyAct::Char(c))).collect(),
        ));
        let action_y = KEY_Y0 + 6.0 * (KEY_H + ROW_GAP) + 6.0;
        rows.push((
            action_y,
            vec![
                (4.0, crate::i18n::tr("Space").to_string(), KeyAct::Space),
                (2.0, crate::i18n::tr("Clear").to_string(), KeyAct::Clear),
                (2.0, crate::i18n::tr("Cancel").to_string(), KeyAct::Cancel),
                (2.0, crate::i18n::tr("Send").to_string(), KeyAct::Send),
            ],
        ));
        let mut out = Vec::new();
        for (y, keys) in rows {
            let total = row_width(&keys);
            let mut x = 960.0 - total / 2.0;
            for (units, label, act) in keys {
                let w = units * UNIT_W + (units - 1.0) * GAP;
                out.push(KeyView { label, act, rect: Rect::new(x, y, w, KEY_H) });
                x += w + GAP;
            }
        }
        out
    }

    fn set_text(&mut self, text: String, fx: &mut Effects<'_, TwHost>) {
        self.text = text;
        self.sync_state();
        let t = self.text.clone();
        fx.push(Fx::App(AppFx::ChatDraft(t)));
        fx.invalidate(plx_machine::present::Provenance::Input);
    }

    fn push_char(&mut self, c: char, fx: &mut Effects<'_, TwHost>) {
        if self.text.chars().count() >= MAX_CHARS {
            return;
        }
        let mut t = std::mem::take(&mut self.text);
        t.push(c);
        self.set_text(t, fx);
    }

    fn activate(&mut self, act: KeyAct, fx: &mut Effects<'_, TwHost>) {
        match act {
            KeyAct::Char(c) => {
                let c = if self.shift && c.is_ascii_alphabetic() { c.to_ascii_uppercase() } else { c };
                let was_alpha = c.is_ascii_alphabetic();
                self.push_char(c, fx);
                if self.shift && was_alpha {
                    self.shift = false;
                    self.sync_state();
                }
            }
            KeyAct::Shift => {
                self.shift = !self.shift;
                self.sync_state();
                fx.invalidate(plx_machine::present::Provenance::Input);
            }
            KeyAct::Backspace => {
                let mut t = std::mem::take(&mut self.text);
                t.pop();
                self.set_text(t, fx);
            }
            KeyAct::Space => {
                if !self.text.is_empty() && !self.text.ends_with(' ') {
                    self.push_char(' ', fx);
                }
            }
            KeyAct::Clear => {
                if !self.text.is_empty() {
                    self.set_text(String::new(), fx);
                }
            }
            KeyAct::Send => {
                let t = self.text.trim().to_string();
                if t.is_empty() {
                    return;
                }
                fx.push(Fx::App(AppFx::SendChat(t)));
                fx.push(Fx::Nav(NavOp::Dismiss(self.entry)));
                fx.invalidate(plx_machine::present::Provenance::Input);
            }
            KeyAct::Cancel => {
                fx.push(Fx::Nav(NavOp::Dismiss(self.entry)));
                fx.invalidate(plx_machine::present::Provenance::Input);
            }
        }
    }
}

fn nearest_key(keys: &[KeyView], from: Rect, dir: Dir) -> Option<u32> {
    let (cx, cy) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
    let mut best: Option<(f32, usize)> = None;
    for (i, k) in keys.iter().enumerate() {
        if k.rect.x == from.x && k.rect.y == from.y {
            continue;
        }
        let (kx, ky) = (k.rect.x + k.rect.w / 2.0, k.rect.y + k.rect.h / 2.0);
        let ok = match dir {
            Dir::Left => kx < cx - 4.0 && (ky - cy).abs() < 50.0,
            Dir::Right => kx > cx + 4.0 && (ky - cy).abs() < 50.0,
            Dir::Up => ky < cy - 4.0,
            Dir::Down => ky > cy + 4.0,
        };
        if !ok {
            continue;
        }
        let d = ((kx - cx).powi(2) + (ky - cy).powi(2)).sqrt();
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| KEY_BASE + i as u32)
}

impl Machine<TwHost> for ChatInputScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        let keys = self.keys();
        if let Some(a) = super::common::press_commit_as_activate(ev, cx, |e| {
            e.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < keys.len())
        }) {
            return self.step(&a, cx, fx);
        }
        match ev {
            ScreenEvent::Mount => {
                self.text = cx.views.store.chat.draft.chars().take(MAX_CHARS).collect();
                self.sync_state();
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Back, edge: Edge::Down, .. }, .. }) => {
                fx.push(Fx::Nav(NavOp::Dismiss(self.entry)));
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Input(_) => Handled::No,
            ScreenEvent::Activate(e) => {
                if let Some(i) = e.checked_sub(KEY_BASE).map(|i| i as usize).filter(|i| *i < keys.len()) {
                    let act = keys[i].act;
                    self.activate(act, fx);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                Handled::Yes
            }
            ScreenEvent::Async(..) => {
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for ChatInputScreen {
    fn groups(&self, _cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        let keys = self.keys();
        let max_y = keys.iter().map(|k| k.rect.y + k.rect.h).fold(KEY_Y0, f32::max);
        out.push(GroupSpec {
            id: G,
            kind: GroupKind::Column,
            seat: Seat::Remembered,
            reachable: AxisMask::BOTH,
            edge: [EdgeRule::Geometric; 4],
            extent: Rect::new(KEY_BASE_LEFT, KEY_Y0, KEY_AREA_W, max_y - KEY_Y0),
            len: keys.len(),
            elem: ElemKind::Control,
        });
    }
    fn group_of(&self, key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        key.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < self.keys().len()).then_some(G)
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, _cx: &Cx<'_, TwHost>) -> Step<u32> {
        let keys = self.keys();
        let Some(i) = key.elem.checked_sub(KEY_BASE).map(|i| i as usize).filter(|i| *i < keys.len()) else { return Step::Edge };
        match nearest_key(&keys, keys[i].rect, dir) {
            Some(k) => Step::Move(FocusKey { entry: self.entry, elem: k }),
            None => Step::Edge,
        }
    }
    fn place(&self, key: &u32, _cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        let keys = self.keys();
        let i = key.checked_sub(KEY_BASE)? as usize;
        let k = keys.get(i)?;
        Some(Placed { rect: k.rect, rest_rect: k.rect, clip: Rect::new(0.0, 0.0, 1920.0, 1080.0), index: Some(i as u32) })
    }
    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let keys = self.keys();
        if want.elem.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < keys.len()) {
            want
        } else {
            FocusKey { entry: self.entry, elem: KEY_BASE }
        }
    }
    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        FocusKey { entry: self.entry, elem: KEY_BASE }
    }
}

const KEY_BASE_LEFT: f32 = 186.0;
const KEY_AREA_W: f32 = 1548.0;

impl Screen<TwHost> for ChatInputScreen {
    fn name(&self) -> &'static str {
        "chatinput"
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
        ui::fill(p, FULL, 0.0, [0.0, 0.0, 0.0, 0.76]);
        ui::fill(p, PANEL, 24.0, [0.065, 0.07, 0.092, 0.985]);
        let acc = ui::accent();
        p.rring(PANEL, 24.0, 1.5, [acc[0], acc[1], acc[2], 0.38]);
        ui::text(p, "Write in chat", PANEL.x + 46.0, PANEL.y + 30.0, 38, ui::WHITE, ui::ALIGN_LEFT, true);
        let count = format!("{} / {}", self.text.chars().count(), MAX_CHARS);
        ui::text_raw(p, &count, PANEL.x + PANEL.w - 46.0, PANEL.y + 40.0, 24, ui::FAINT, ui::ALIGN_RIGHT, false);
        // Text field (the tail of a long message with the cursor after it).
        ui::fill(p, FIELD, 16.0, [1.0, 1.0, 1.0, 0.10]);
        if self.text.is_empty() {
            ui::text_cut(
                p,
                m,
                crate::i18n::tr("Write a message…"),
                FIELD.x + 24.0,
                FIELD.y + 22.0,
                FIELD.w - 48.0,
                32,
                [1.0, 1.0, 1.0, 0.42],
                ui::ALIGN_LEFT,
                false,
            );
        } else {
            let mut shown = self.text.clone();
            let room = FIELD.w - 70.0;
            while ui::text_width(m, &format!("{shown}|"), 32, true) > room && shown.chars().count() > 1 {
                shown.remove(0);
            }
            let w = ui::text_raw(p, &shown, FIELD.x + 24.0, FIELD.y + 20.0, 32, ui::WHITE, ui::ALIGN_LEFT, true);
            ui::text_raw(p, "|", FIELD.x + 26.0 + w, FIELD.y + 20.0, 32, acc, ui::ALIGN_LEFT, true);
        }
        // Keyboard keys.
        let keys = self.keys();
        let focus = cx.focus.current.filter(|k| k.entry == self.entry).map(|k| k.elem);
        for (i, k) in keys.iter().enumerate() {
            let e = KEY_BASE + i as u32;
            let focused = focus == Some(e);
            let active_shift = k.act == KeyAct::Shift && self.shift;
            let (bg, ink) = match k.act {
                KeyAct::Send => {
                    if focused {
                        (ui::WHITE, [0.04, 0.04, 0.06, 1.0])
                    } else {
                        (acc, ui::WHITE)
                    }
                }
                _ if focused => (ui::WHITE, [0.04, 0.04, 0.06, 1.0]),
                _ if active_shift => ([acc[0], acc[1], acc[2], 0.55], ui::WHITE),
                KeyAct::Cancel => ([1.0, 0.25, 0.28, 0.18], ui::WHITE),
                _ => ([1.0, 1.0, 1.0, 0.10], ui::WHITE),
            };
            ui::fill(p, k.rect, 12.0, bg);
            let size = match k.act {
                KeyAct::Char(_) => 28,
                _ => 25,
            };
            ui::text_raw(
                p,
                &k.label,
                k.rect.x + k.rect.w / 2.0,
                k.rect.y + (k.rect.h - size as f32 * 1.28) / 2.0,
                size,
                ink,
                ui::ALIGN_CENTER,
                true,
            );
            ui::stop(f, FocusKey { entry: self.entry, elem: e }, k.rect, FULL);
        }
        ui::text(p, "OK types  \u{00B7}  BACK cancels", PANEL.x + PANEL.w / 2.0, PANEL.y + PANEL.h - 58.0, 24, ui::FAINT, ui::ALIGN_CENTER, false);
        common::toast(p, cx);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
