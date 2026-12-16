//! Search: an on-screen keyboard, the query line and live suggestions (or recent searches when
//! the line is empty). OK on a key types it; OK on a suggestion searches for it (or opens the
//! channel / category it names).

use super::common;
use crate::host::{AppFx, Arg, Msg, TwHost};
use crate::store::FeedKey;
use crate::ui::{self, Row, VList};
use plx_machine::machine::{Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const KEY_BASE: u32 = 0x6000_0000;
const LIST_BASE: u32 = 0x6100_0000;
const G_KEYS: GroupId = GroupId(1);
const G_LIST: GroupId = GroupId(2);
const X0: f32 = 96.0;
const Y0: f32 = 250.0;
const KEY_W: f32 = 92.0;
const KEY_H: f32 = 76.0;
const GAP: f32 = 12.0;
const LIST_X: f32 = 1276.0;
const LIST_Y: f32 = 250.0;
const LIST_W: f32 = 564.0;
const LIST_ROW: f32 = 72.0;

#[derive(Clone, Copy, PartialEq)]
enum KeyAct {
    Char(char),
    Space,
    Backspace,
    Clear,
    Search,
}

#[derive(Clone)]
struct KeyView {
    label: String,
    act: KeyAct,
    rect: Rect,
    wide: bool,
}

fn key_views() -> Vec<KeyView> {
    let mut v = Vec::new();
    let rows: [&[&str]; 4] = [
        &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
        &["a", "s", "d", "f", "g", "h", "j", "k", "l"],
        &["z", "x", "c", "v", "b", "n", "m"],
        &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    ];
    for (row, keys) in rows.iter().enumerate() {
        let off = if row == 1 { 23.0 } else { 0.0 };
        for (col, k) in keys.iter().enumerate() {
            let ch = k.chars().next().unwrap();
            v.push(KeyView {
                label: k.to_string(),
                act: KeyAct::Char(ch),
                rect: Rect::new(X0 + off + col as f32 * (KEY_W + GAP), Y0 + row as f32 * (KEY_H + GAP), KEY_W, KEY_H),
                wide: false,
            });
        }
    }
    // Row 2's tail: Backspace (2 keys wide).
    let r2y = Y0 + 2.0 * (KEY_H + GAP);
    v.push(KeyView {
        label: crate::i18n::tr("Del").to_string(),
        act: KeyAct::Backspace,
        rect: Rect::new(X0 + 7.0 * (KEY_W + GAP), r2y, KEY_W * 2.0 + GAP, KEY_H),
        wide: true,
    });
    // Bottom row: Space, Clear, Search.
    let r4y = Y0 + 4.0 * (KEY_H + GAP);
    let mut x = X0;
    let space_w = 4.5 * KEY_W + 3.5 * GAP;
    v.push(KeyView { label: crate::i18n::tr("Space").to_string(), act: KeyAct::Space, rect: Rect::new(x, r4y, space_w, KEY_H), wide: true });
    x += space_w + GAP;
    let clear_w = 2.0 * KEY_W + GAP;
    v.push(KeyView { label: crate::i18n::tr("Clear").to_string(), act: KeyAct::Clear, rect: Rect::new(x, r4y, clear_w, KEY_H), wide: true });
    x += clear_w + GAP;
    let search_w = 2.6 * KEY_W + 1.6 * GAP;
    v.push(KeyView { label: crate::i18n::tr("Search").to_string(), act: KeyAct::Search, rect: Rect::new(x, r4y, search_w, KEY_H), wide: true });
    v
}

#[derive(Clone)]
enum ListAct {
    Search(String),
    Channel(String),
    Category(String),
}

fn list_items(screen_query: &str, cx: &Cx<'_, TwHost>) -> Vec<(String, ListAct, ui::icon::Kind)> {
    let q = screen_query.trim();
    let store = cx.views.store;
    let mut out = Vec::new();
    if q.is_empty() {
        for s in &store.settings.search_history {
            out.push((s.clone(), ListAct::Search(s.clone()), ui::icon::Kind::Clock));
        }
    } else if store.suggestions_for == q {
        for s in &store.suggestions {
            use tw_core::browse::SuggestKind as K;
            let (act, icon) = match s.kind {
                K::Channel { .. } => (ListAct::Channel(s.text.clone()), ui::icon::Kind::User),
                K::Category => (ListAct::Category(s.text.clone()), ui::icon::Kind::Gamepad),
                K::Term => (ListAct::Search(s.text.clone()), ui::icon::Kind::Search),
            };
            out.push((s.text.clone(), act, icon));
        }
    }
    out
}

struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

pub struct SearchScreen {
    entry: EntryId,
    query: String,
    state: State,
    focus_req: std::cell::Cell<Option<u32>>,
}

impl SearchScreen {
    pub fn new(entry: EntryId) -> Self {
        SearchScreen { entry, query: String::new(), state: State("search".into()), focus_req: std::cell::Cell::new(None) }
    }

    fn run_search(&mut self, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            return;
        }
        let q2 = q.clone();
        fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut crate::settings::Settings| s.remember_search(&q2)))));
        fx.push(Fx::Nav(NavOp::Push(Arg::Feed(FeedKey::Search(q)))));
        let _ = cx;
    }

    fn type_query(&mut self, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let _ = cx;
        fx.push(Fx::App(AppFx::Suggest(self.query.clone())));
        if self.query.trim().is_empty() {
            // Clearing the line: recent searches come back (the store drops old suggestions when the
            // empty query is suggested).
        }
        fx.invalidate(plx_machine::present::Provenance::Input);
    }
}

impl Machine<TwHost> for SearchScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        let keys = key_views();
        let items = list_items(&self.query, cx);
        if let Some(a) = common::press_commit_as_activate(ev, cx, |e| {
            e.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < keys.len()) || e.checked_sub(LIST_BASE).is_some_and(|i| (i as usize) < items.len())
        }) {
            return self.step(&a, cx, fx);
        }
        match ev {
            ScreenEvent::Async(_, Msg::Suggestions) => {
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            ScreenEvent::Activate(e) if e.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < keys.len()) => {
                let act = keys[(*e - KEY_BASE) as usize].act;
                match act {
                    KeyAct::Char(c) => {
                        if self.query.chars().count() < 80 {
                            self.query.push(c);
                        }
                        self.type_query(cx, fx);
                    }
                    KeyAct::Space => {
                        if !self.query.is_empty() && !self.query.ends_with(' ') {
                            self.query.push(' ');
                        }
                        self.type_query(cx, fx);
                    }
                    KeyAct::Backspace => {
                        self.query.pop();
                        self.type_query(cx, fx);
                    }
                    KeyAct::Clear => {
                        self.query.clear();
                        self.type_query(cx, fx);
                    }
                    KeyAct::Search => self.run_search(cx, fx),
                }
                Handled::Yes
            }
            ScreenEvent::Activate(e) if e.checked_sub(LIST_BASE).is_some_and(|i| (i as usize) < items.len()) => {
                let (_, act, _) = items[(*e - LIST_BASE) as usize].clone();
                match act {
                    ListAct::Search(text) => {
                        self.query = text;
                        self.run_search(cx, fx);
                    }
                    ListAct::Channel(login) => fx.push(Fx::Nav(NavOp::Push(Arg::Feed(FeedKey::Channel(login))))),
                    ListAct::Category(name) => fx.push(Fx::Nav(NavOp::Push(Arg::Feed(FeedKey::Category(name))))),
                }
                Handled::Yes
            }
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

/// Moves focus from a key rect toward `dir` to the nearest key in that direction.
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

impl Focusable<TwHost> for SearchScreen {
    fn groups(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        let keys = key_views();
        if let (Some(first), Some(last)) = (keys.first(), keys.last()) {
            out.push(GroupSpec {
                id: G_KEYS,
                kind: GroupKind::Column,
                seat: Seat::Remembered,
                reachable: AxisMask::BOTH,
                edge: [EdgeRule::Geometric; 4],
                extent: Rect::new(X0, Y0, 1050.0, last.rect.y + last.rect.h - Y0),
                len: keys.len(),
                elem: ElemKind::Control,
            });
            let _ = first;
        }
        let items = list_items(&self.query, cx);
        if !items.is_empty() {
            out.push(GroupSpec {
                id: G_LIST,
                kind: GroupKind::Column,
                seat: Seat::Remembered,
                reachable: AxisMask::BOTH,
                edge: [EdgeRule::Geometric; 4],
                extent: Rect::new(LIST_X, LIST_Y, LIST_W, items.len() as f32 * LIST_ROW),
                len: items.len(),
                elem: ElemKind::Control,
            });
        }
    }
    fn group_of(&self, key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        if *key >= LIST_BASE {
            Some(G_LIST)
        } else if *key >= KEY_BASE {
            Some(G_KEYS)
        } else {
            None
        }
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, cx: &Cx<'_, TwHost>) -> Step<u32> {
        let keys = key_views();
        let items = list_items(&self.query, cx);
        if let Some(i) = key.elem.checked_sub(KEY_BASE).map(|i| i as usize).filter(|i| *i < keys.len()) {
            if let Some(k) = nearest_key(&keys, keys[i].rect, dir) {
                return Step::Move(FocusKey { entry: self.entry, elem: k });
            }
            if dir == Dir::Right && !items.is_empty() {
                return Step::Move(FocusKey { entry: self.entry, elem: LIST_BASE });
            }
            if dir == Dir::Down && i < keys.len() - 3 {
                // Fall through to the action row's nearest key above (handled by nearest_key); none.
                return Step::Edge;
            }
            return Step::Edge;
        }
        if let Some(i) = key.elem.checked_sub(LIST_BASE).map(|i| i as usize).filter(|i| *i < items.len()) {
            return match dir {
                Dir::Up if i > 0 => Step::Move(FocusKey { entry: self.entry, elem: LIST_BASE + i as u32 - 1 }),
                Dir::Down if i + 1 < items.len() => Step::Move(FocusKey { entry: self.entry, elem: LIST_BASE + i as u32 + 1 }),
                Dir::Left => {
                    // Back to the keyboard's Search key (the last one).
                    Step::Move(FocusKey { entry: self.entry, elem: KEY_BASE + keys.len() as u32 - 1 })
                }
                _ => Step::Edge,
            };
        }
        Step::Edge
    }
    fn place(&self, key: &u32, cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        let keys = key_views();
        if let Some(i) = key.checked_sub(KEY_BASE).map(|i| i as usize).filter(|i| *i < keys.len()) {
            let r = keys[i].rect;
            return Some(Placed { rect: r, rest_rect: r, clip: Rect::new(0.0, 0.0, 1920.0, 1080.0), index: Some(i as u32) });
        }
        let i = key.checked_sub(LIST_BASE)? as usize;
        let items = list_items(&self.query, cx);
        if i >= items.len() {
            return None;
        }
        let r = Rect::new(LIST_X, LIST_Y + i as f32 * LIST_ROW, LIST_W, LIST_ROW - 6.0);
        Some(Placed { rect: r, rest_rect: r, clip: Rect::new(0.0, 0.0, 1920.0, 1080.0), index: Some(i as u32) })
    }
    fn reconcile(&self, want: FocusKey<u32>, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let want = match self.focus_req.take() {
            Some(e) => FocusKey { entry: self.entry, elem: e },
            None => want,
        };
        let keys = key_views();
        let items = list_items(&self.query, cx);
        let valid_keys = want.elem.checked_sub(KEY_BASE).is_some_and(|i| (i as usize) < keys.len());
        let valid_list = want.elem.checked_sub(LIST_BASE).is_some_and(|i| (i as usize) < items.len());
        if valid_keys || valid_list {
            want
        } else {
            FocusKey { entry: self.entry, elem: KEY_BASE }
        }
    }
    fn seat(&self, g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        if g == G_LIST {
            FocusKey { entry: self.entry, elem: LIST_BASE }
        } else {
            FocusKey { entry: self.entry, elem: KEY_BASE }
        }
    }
}

impl Screen<TwHost> for SearchScreen {
    fn name(&self) -> &'static str {
        "search"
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
        ui::header_band(p, Rect::new(0.0, 0.0, 1920.0, 120.0));
        ui::text(p, "Search", 96.0, 34.0, 44, ui::WHITE, ui::ALIGN_LEFT, true);
        common::clock_block(p, cx, 1824.0, 22.0);
        // Query field.
        let field = Rect::new(X0, 132.0, 1090.0, 84.0);
        ui::fill(p, field, 16.0, [1.0, 1.0, 1.0, 0.10]);
        if self.query.is_empty() {
            ui::text(p, "Type a channel, game or video", field.x + 26.0, field.y + 20.0, 32, ui::FAINT, ui::ALIGN_LEFT, false);
        } else {
            let room = field.w - 52.0;
            // Show the tail of a long query; the cursor goes after it.
            let mut shown = self.query.clone();
            while ui::text_width(m, &format!("{shown}|"), 34, true) > room && shown.chars().count() > 1 {
                shown.remove(0);
            }
            let w = ui::text_raw(p, &shown, field.x + 26.0, field.y + 18.0, 34, ui::WHITE, ui::ALIGN_LEFT, true);
            ui::text_raw(p, "|", field.x + 28.0 + w, field.y + 18.0, 34, ui::accent(), ui::ALIGN_LEFT, true);
        }
        // Keyboard.
        let keys = key_views();
        let focus = cx.focus.current.filter(|k| k.entry == self.entry).map(|k| k.elem);
        for (i, k) in keys.iter().enumerate() {
            let e = KEY_BASE + i as u32;
            let focused = focus == Some(e);
            let r = k.rect;
            let (bg, ink) = match k.act {
                KeyAct::Search => {
                    if focused {
                        (ui::WHITE, [0.0, 0.0, 0.0, 1.0])
                    } else {
                        (ui::accent(), ui::WHITE)
                    }
                }
                _ => {
                    if focused {
                        (ui::WHITE, [0.0, 0.0, 0.0, 1.0])
                    } else {
                        ([1.0, 1.0, 1.0, 0.11], ui::WHITE)
                    }
                }
            };
            ui::fill(p, r, 12.0, bg);
            let size = if k.wide { 26 } else { 32 };
            ui::text_raw(p, &k.label, r.x + r.w / 2.0, r.y + (r.h - size as f32 * 1.28) / 2.0, size, ink, ui::ALIGN_CENTER, true);
            ui::stop(f, FocusKey { entry: self.entry, elem: e }, r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        }
        // Suggestions / recent searches.
        let items = list_items(&self.query, cx);
        let heading = if self.query.trim().is_empty() { crate::i18n::tr("Recent searches") } else { crate::i18n::tr("Suggestions") };
        if !items.is_empty() {
            ui::text_raw(p, heading, LIST_X, LIST_Y - 46.0, 28, ui::DIM, ui::ALIGN_LEFT, true);
            for (i, (text, act, icon)) in items.iter().take(10).enumerate() {
                let e = LIST_BASE + i as u32;
                let r = Rect::new(LIST_X, LIST_Y + i as f32 * LIST_ROW, LIST_W, LIST_ROW - 6.0);
                let focused = focus == Some(e);
                if focused {
                    ui::fill(p, r, 12.0, ui::ROW_FOCUS);
                }
                let ink = if focused { ui::WHITE } else { ui::DIM };
                let ic = match act {
                    ListAct::Channel(_) => *icon,
                    ListAct::Category(_) => *icon,
                    ListAct::Search(_) => *icon,
                };
                ui::icon::draw(p, ic, Rect::new(r.x + 18.0, r.y + 16.0, 28.0, 28.0), if focused { ui::accent() } else { ui::DIM }, false);
                ui::text_cut(p, m, text, r.x + 62.0, r.y + 14.0, r.w - 84.0, 30, ink, ui::ALIGN_LEFT, focused);
                ui::stop(f, FocusKey { entry: self.entry, elem: e }, r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
            }
        } else if !self.query.trim().is_empty() && cx.views.store.suggestions_for != self.query.trim() {
            ui::spinner(p, cx.views.now_ms, LIST_X + 60.0, LIST_Y + 60.0);
        }
        let _ = Row::new("");
        let _ = VList { entry: self.entry, group: G_LIST, base: LIST_BASE, rect: Rect::new(LIST_X, LIST_Y, LIST_W, 700.0), row_h: LIST_ROW, text_size: 30 };
        ui::text(p, "OK selects  \u{00B7}  BACK returns", 96.0, 1018.0, 24, ui::FAINT, ui::ALIGN_LEFT, false);
        common::toast(p, cx);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
