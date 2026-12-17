//! A full-width page for a feed: a category's live streams (grid), search results (shelves) or a
//! channel's page (header with Follow / Favorite / Share, then its shelves of streams, past
//! broadcasts and clips).

use super::common;
use crate::host::{AppFx, Arg, Msg, TwHost};
use crate::store::{Card, Favorite, FeedKey, Target};
use crate::ui::{self, CardsSrc};
use plx_machine::machine::{Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent};
use plx_ui::card_row::RowStyle;
use plx_ui::cards::{CardEvent, Grid, GridSpec, Kind as SecKind, SectionSpec, Stack, StackEvent, StackPage};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Part, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const LEFT: f32 = 96.0;
const ROW_W: f32 = 1768.0;
const G: GroupId = GroupId(1);
const G_BTN: GroupId = GroupId(2);
const BTN_BASE: u32 = 0x7900_0000;
const BTN_FOLLOW: u32 = BTN_BASE;
const BTN_FAV: u32 = BTN_BASE + 1;
const BTN_SHARE: u32 = BTN_BASE + 2;
const SPACER: usize = usize::MAX;

fn is_button(e: u32) -> bool {
    (BTN_BASE..BTN_BASE + 3).contains(&e)
}

fn button_rects() -> [(u32, Rect); 3] {
    [
        (BTN_FOLLOW, Rect::new(1044.0, 150.0, 250.0, 54.0)),
        (BTN_FAV, Rect::new(1306.0, 150.0, 330.0, 54.0)),
        (BTN_SHARE, Rect::new(1648.0, 150.0, 164.0, 54.0)),
    ]
}

fn shelf_style() -> &'static RowStyle {
    use std::sync::LazyLock;
    static STYLES: LazyLock<[RowStyle; 3]> = LazyLock::new(|| [3usize, 4, 5].map(|c| RowStyle { margin_x: LEFT, ..ui::card_style(c, ROW_W, 40.0) }));
    &STYLES[ui::card_cols() - 3]
}

/// Portrait (3:4) shelf row for category cards (game cover art).
const PORTRAIT_SHELF: RowStyle = RowStyle { w: 250.0, h: 333.0, gap: 28.0, margin_x: LEFT, ..RowStyle::HOME };
const PORTRAIT_COLS: usize = 6;

fn grid_spec(top: f32) -> GridSpec {
    GridSpec::new(top, 96.0).columns(ui::card_cols(), ui::card_style(ui::card_cols(), ROW_W, 40.0), LEFT)
}

fn grid_spec_for(top: f32, portrait: bool) -> GridSpec {
    if portrait {
        GridSpec::new(top, 96.0).columns(PORTRAIT_COLS, ui::card_style_portrait(PORTRAIT_COLS, ROW_W, 28.0), LEFT)
    } else {
        grid_spec(top)
    }
}

fn is_channel(key: &FeedKey) -> bool {
    matches!(key, FeedKey::Channel(_))
}

fn top_of(key: &FeedKey) -> f32 {
    if is_channel(key) {
        262.0
    } else {
        156.0
    }
}

struct Rows {
    key: FeedKey,
}

impl StackPage<TwHost> for Rows {
    type Key = usize;
    type Cards<'a> = CardsSrc<'a>;
    fn revision(&self, cx: &Cx<'_, TwHost>) -> u64 {
        cx.views.store.feed(&self.key).map_or(0, |f| ((f.shelves.len() as u64) << 32) | f.gen as u64)
    }
    fn sections(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<SectionSpec<usize>>) {
        let top = top_of(&self.key);
        out.push(SectionSpec::new(SPACER, SecKind::Custom { height: top, focusable: false }, GroupId(90)));
        if let Some(f) = cx.views.store.feed(&self.key) {
            for i in 0..f.shelves.len() {
                let category_row = f.shelves[i].range.clone().find_map(|idx| f.cards.get(idx)).is_some_and(ui::is_category_card);
                let style = if category_row { &PORTRAIT_SHELF } else { shelf_style() };
                out.push(SectionSpec::new(i, SecKind::Shelf { style, heading: 56.0 }, GroupId(100 + i as u32)));
            }
        }
    }
    fn fallback(&self, _cx: &Cx<'_, TwHost>, out: &mut Vec<usize>) {
        out.push(0);
    }
    fn cards<'a>(&'a self, cx: &'a Cx<'_, TwHost>, k: usize) -> Option<CardsSrc<'a>> {
        let f = cx.views.store.feed(&self.key)?;
        let r = f.shelves.get(k)?;
        Some(CardsSrc { cards: &f.cards[r.range.clone()], favorites: &cx.views.store.favorites })
    }
    fn reveal_margin(&self, k: usize) -> f32 {
        if k == 0 {
            top_of(&self.key)
        } else {
            plx_ui::consts::MARGIN_Y
        }
    }
    fn shelf_foot(&self, _cx: &Cx<'_, TwHost>, _k: usize) -> f32 {
        plx_ui::consts::UNDER_LABEL_AIR
    }
    fn draw_heading(&self, k: usize, f: &mut DrawFrame<'_, '_, TwHost>, r: Rect, _lift: f32) {
        if let Some(row) = f.cx.views.store.feed(&self.key).and_then(|fd| fd.shelves.get(k)) {
            if !row.title.is_empty() {
                ui::text_raw(f.painter, &row.title, LEFT, r.y + 8.0, 32, ui::WHITE, ui::ALIGN_LEFT, true);
            }
        }
    }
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

pub struct FeedScreen {
    entry: EntryId,
    key: FeedKey,
    grid: Grid,
    stack: Stack<usize>,
    rows: Rows,
    cols: usize,
    portrait: bool,
    state: State,
    focus_req: std::cell::Cell<Option<u32>>,
    last_phase: std::cell::Cell<u8>,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Loading,
    Shelves,
    Grid,
    Empty,
}

fn phase_of(cx: &Cx<'_, TwHost>, key: &FeedKey) -> Phase {
    match cx.views.store.feed(key) {
        None => Phase::Loading,
        Some(f) if f.loading && f.cards.is_empty() => Phase::Loading,
        Some(f) if f.has_shelves() => Phase::Shelves,
        Some(f) if !f.cards.is_empty() => Phase::Grid,
        Some(_) => Phase::Empty,
    }
}

impl FeedScreen {
    pub fn new(entry: EntryId, key: FeedKey) -> Self {
        let top = top_of(&key);
        FeedScreen {
            entry,
            key: key.clone(),
            grid: Grid::new(entry, grid_spec_for(top, false)),
            stack: Stack::new(entry).clipped(Rect::new(0.0, 0.0, 1920.0, 1080.0)),
            rows: Rows { key: key.clone() },
            cols: ui::card_cols(),
            portrait: false,
            state: State(format!("feed:{key:?}")),
            focus_req: std::cell::Cell::new(None),
            last_phase: std::cell::Cell::new(0),
        }
    }

    fn feed<'a>(&self, cx: &'a Cx<'_, TwHost>) -> Option<&'a crate::store::Feed> {
        cx.views.store.feed(&self.key)
    }

    fn src<'a>(&self, cx: &'a Cx<'_, TwHost>) -> CardsSrc<'a> {
        CardsSrc { cards: self.feed(cx).map(|f| f.cards.as_slice()).unwrap_or(&[]), favorites: &cx.views.store.favorites }
    }

    fn channel_login(&self) -> Option<&str> {
        match &self.key {
            FeedKey::Channel(l) => Some(l.as_str()),
            _ => None,
        }
    }

    fn title(&self, cx: &Cx<'_, TwHost>) -> String {
        if let Some(t) = self.feed(cx).and_then(|f| f.title.clone()).filter(|t| !t.is_empty()) {
            return t;
        }
        match &self.key {
            FeedKey::Channel(l) => self.feed(cx).and_then(|f| f.channel.as_ref()).map(|c| c.display_name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| l.clone()),
            FeedKey::Category(n) => n.clone(),
            FeedKey::Search(q) => crate::i18n::trf("Results for \u{201C}{}\u{201D}", &[q]),
            FeedKey::Section(s) => crate::i18n::tr(s.title()).to_string(),
        }
    }

    /// Effective follow state of the channel on screen.
    fn followed(&self, cx: &Cx<'_, TwHost>) -> Option<bool> {
        let login = self.channel_login()?;
        cx.views.store.follow_state.get(&login.to_lowercase()).copied().or_else(|| self.feed(cx).and_then(|f| f.channel.as_ref()).and_then(|c| c.followed))
    }

    fn relayout(&mut self, portrait: bool) {
        let top = top_of(&self.key);
        self.portrait = portrait;
        self.grid = Grid::new(self.entry, grid_spec_for(top, portrait));
        self.stack = Stack::new(self.entry).clipped(Rect::new(0.0, 0.0, 1920.0, 1080.0));
        self.rows = Rows { key: self.key.clone() };
        self.cols = ui::card_cols();
    }

    fn press_button(&mut self, e: u32, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let Some(login) = self.channel_login().map(str::to_string) else { return };
        let (display, avatar) = self
            .feed(cx)
            .and_then(|f| f.channel.as_ref())
            .map(|c| (c.display_name.clone(), c.avatar.clone()))
            .unwrap_or_else(|| (login.clone(), String::new()));
        match e {
            BTN_FOLLOW => {
                if !cx.views.store.signed_in {
                    fx.push(Fx::Nav(NavOp::Push(Arg::SignIn)));
                    return;
                }
                let on = !self.followed(cx).unwrap_or(false);
                fx.push(Fx::App(AppFx::Follow { login, channel_name: display, avatar, on }));
            }
            BTN_FAV => {
                let fav = Favorite { login: login.clone(), display: display.clone(), avatar: avatar.clone() };
                if cx.views.store.is_favorite(&login) {
                    fx.push(Fx::App(AppFx::RemoveFavorite(login)));
                } else {
                    fx.push(Fx::App(AppFx::ToggleFavorite(fav)));
                }
            }
            BTN_SHARE => fx.push(Fx::Nav(NavOp::Present(Arg::Share(format!("https://www.twitch.tv/{login}"), display)))),
            _ => {}
        }
    }
}

impl Machine<TwHost> for FeedScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        // Buttons and clicks on them.
        if let Some(a) = super::common::press_commit_as_activate(ev, cx, is_button) {
            return self.step(&a, cx, fx);
        }
        let _ = match ev {
            ScreenEvent::Mount => {
                let needs = cx.views.store.feed(&self.key).is_none_or(|f| f.error.is_some() && f.cards.is_empty());
                if needs {
                    fx.push(Fx::App(AppFx::Load(self.key.clone())));
                }
                Handled::Yes
            }
            ScreenEvent::Activate(e) if is_button(*e) => {
                self.press_button(*e, cx, fx);
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Async(..) => {
                // When a category/grid finishes loading, put focus on its first stream.
                if let Some(f) = self.feed(cx) {
                    if let Some(c) = f.cards.first() {
                        let cur_ok = cx.focus.current.is_some_and(|k| k.entry == self.entry && f.cards.iter().any(|x| x.elem == k.elem));
                        if !cur_ok {
                            self.focus_req.set(Some(c.elem));
                            fx.invalidate(plx_machine::present::Provenance::Input);
                        }
                    }
                }
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Ok, edge: Edge::Down, .. }, .. }) if self.feed(cx).is_some_and(|f| f.error.is_some() && f.cards.is_empty()) => {
                fx.push(Fx::App(AppFx::Refresh(self.key.clone())));
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            _ => Handled::No,
        };
        let phase = phase_of(cx, &self.key);
        let portrait = self.feed(cx).and_then(|f| f.cards.first()).is_some_and(ui::is_category_card) && phase != Phase::Shelves;
        if (self.cols != ui::card_cols() || self.portrait != portrait) && phase != Phase::Loading {
            self.relayout(portrait);
        }
        self.last_phase.set(phase as u8);
        if phase == Phase::Shelves {
            match self.stack.on(&self.rows, ev, cx, fx) {
                Some(StackEvent::Card(_, CardEvent::Activate(e))) => {
                    let feed = self.feed(cx);
                    if let Some(card) = feed.and_then(|f| f.cards.iter().find(|c| c.elem == e)) {
                        common::open_card_queued(card, feed, fx);
                    }
                    return Handled::Yes;
                }
                Some(StackEvent::Card(_, CardEvent::Hold(e))) => {
                    common::card_menu(&self.key, e, fx);
                    return Handled::Yes;
                }
                _ => {}
            }
            return match ev {
                ScreenEvent::Input(_) => Handled::No,
                _ => Handled::Yes,
            };
        }
        if phase == Phase::Grid {
            let src = self.src(cx);
            match self.grid.on(ev, cx, &src, fx) {
                Some(CardEvent::Activate(e)) => {
                    let feed = self.feed(cx);
                    if let Some(card) = feed.and_then(|f| f.cards.iter().find(|c| c.elem == e)) {
                        common::open_card_queued(card, feed, fx);
                    }
                    return Handled::Yes;
                }
                Some(CardEvent::Hold(e)) => {
                    common::card_menu(&self.key, e, fx);
                    return Handled::Yes;
                }
                _ => {}
            }
        }
        match ev {
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for FeedScreen {
    fn groups(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        if self.channel_login().is_some() {
            let rects = button_rects();
            let x0 = rects[0].1.x;
            let x1 = rects[2].1.x + rects[2].1.w;
            out.push(GroupSpec {
                id: G_BTN,
                kind: GroupKind::Row { wrap: false },
                seat: Seat::First,
                reachable: AxisMask::BOTH,
                edge: [EdgeRule::Geometric; 4],
                extent: Rect::new(x0, 150.0, x1 - x0, 54.0),
                len: 3,
                elem: ElemKind::Control,
            });
        }
        match phase_of(cx, &self.key) {
            Phase::Shelves => self.stack.view(&self.rows).groups(cx, out),
            // Keep one placeholder seat while the grid is loading so focus has somewhere to sit
            // and reconcile can land on the first stream as soon as the cards arrive.
            _ => out.push(self.grid.group_spec(G, self.src(cx).cards.len().max(1))),
        }
    }
    fn group_of(&self, key: &u32, cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        if self.channel_login().is_some() && is_button(*key) {
            return Some(G_BTN);
        }
        if phase_of(cx, &self.key) == Phase::Shelves {
            return self.stack.view(&self.rows).group_of(key, cx);
        }
        Some(G)
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, cx: &Cx<'_, TwHost>) -> Step<u32> {
        if self.channel_login().is_some() && is_button(key.elem) {
            let rects = button_rects();
            let i = rects.iter().position(|(e, _)| *e == key.elem).unwrap_or(0);
            let to = |e: u32| Step::Move(FocusKey { entry: self.entry, elem: e });
            return match dir {
                Dir::Left if i > 0 => to(rects[i - 1].0),
                Dir::Right if i + 1 < rects.len() => to(rects[i + 1].0),
                Dir::Down => match self.first_card(cx) {
                    Some(c) => Step::Move(FocusKey { entry: self.entry, elem: c }),
                    None => Step::Edge,
                },
                _ => Step::Edge,
            };
        }
        if phase_of(cx, &self.key) == Phase::Shelves {
            return match self.stack.view(&self.rows).neighbour(key, dir, cx) {
                Step::Edge if dir == Dir::Up && self.channel_login().is_some() => Step::Move(FocusKey { entry: self.entry, elem: BTN_FOLLOW }),
                s => s,
            };
        }
        let src = self.src(cx);
        match self.grid.neighbour(&src, key, dir) {
            Step::Edge if dir == Dir::Up && self.channel_login().is_some() => Step::Move(FocusKey { entry: self.entry, elem: BTN_FOLLOW }),
            Step::Edge if dir == Dir::Right => super::common::next_row_start(src.cards, key).map_or(Step::Edge, Step::Move),
            s => s,
        }
    }
    fn place(&self, key: &u32, cx: &Cx<'_, TwHost>, at: At) -> Option<Placed> {
        if let Some((i, (_, r))) = button_rects().iter().enumerate().find(|(_, (e, _))| e == key) {
            return Some(Placed { rect: *r, rest_rect: *r, clip: Rect::new(0.0, 0.0, 1920.0, 1080.0), index: Some(i as u32) });
        }
        if phase_of(cx, &self.key) == Phase::Shelves {
            return self.stack.view(&self.rows).place(key, cx, at);
        }
        self.grid.place(cx, &self.src(cx), key, at)
    }
    fn reconcile(&self, want: FocusKey<u32>, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let want = match self.focus_req.take() {
            Some(e) => FocusKey { entry: self.entry, elem: e },
            None => want,
        };
        let _ = want;
        let src = self.src(cx);
        let has_buttons = self.channel_login().is_some();
        if has_buttons && is_button(want.elem) {
            return want;
        }
        if phase_of(cx, &self.key) == Phase::Shelves {
            return self.stack.view(&self.rows).reconcile(want, cx);
        }
        if src.cards.iter().any(|c| c.elem == want.elem) {
            want
        } else {
            match src.cards.first() {
                Some(c) => FocusKey { entry: self.entry, elem: c.elem },
                None if has_buttons => FocusKey { entry: self.entry, elem: BTN_FOLLOW },
                None => FocusKey { entry: self.entry, elem: 0 },
            }
        }
    }
    fn seat(&self, g: GroupId, from: Placed, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        if g == G_BTN {
            return FocusKey { entry: self.entry, elem: BTN_FOLLOW };
        }
        if phase_of(cx, &self.key) == Phase::Shelves {
            return self.stack.view(&self.rows).seat(g, from, cx);
        }
        let src = self.src(cx);
        self.grid.seat(&src, from).unwrap_or(FocusKey { entry: self.entry, elem: src.cards.first().map_or(0, |c| c.elem) })
    }
}

impl FeedScreen {
    fn first_card(&self, cx: &Cx<'_, TwHost>) -> Option<u32> {
        self.feed(cx).and_then(|f| f.cards.first()).map(|c| c.elem)
    }
}

impl Screen<TwHost> for FeedScreen {
    fn name(&self) -> &'static str {
        "feed"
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
        let phase = phase_of(cx, &self.key);
        let channel = self.channel_login().is_some();
        // Feed pages with shelves scroll as a Stack on wheel / pointer edges.
        ui::PAGE_SCROLLS.store(phase_of(cx, &self.key) == Phase::Shelves, std::sync::atomic::Ordering::Relaxed);
        let stops_before = f.stops().len();
        match phase {
            Phase::Loading | Phase::Empty => {
                common::empty_state(p, f.measure, self.feed(cx), ("Nothing here yet", ""), Rect::new(LEFT, 260.0, 1920.0 - 2.0 * LEFT, 700.0), cx.views.now_ms);
            }
            Phase::Shelves => {
                let mut view = self.stack.view(&self.rows);
                Part::draw(&mut view, f, Rect::new(0.0, 0.0, 1920.0, 1080.0));
                ui::draw_row_arrows(p, LEFT, 1920.0 - LEFT + 40.0);
                view.record_stops(f);
            }
            Phase::Grid => {
                let src = self.src(cx);
                self.grid.draw(f, p, &src);
                self.grid.record_stops(f, p, &src);
            }
        }
        // Header band and title / channel header over the scrolled content.
        if channel {
            ui::header_band(p, Rect::new(0.0, 0.0, 1920.0, 256.0));
            let header = self.feed(cx).and_then(|fd| fd.channel.clone());
            let login = self.channel_login().unwrap_or_default();
            let (display, avatar, followers, live, game, title, viewers) = match &header {
                Some(h) => (h.display_name.clone(), h.avatar.clone(), h.followers, h.live, h.game.clone(), h.title.clone(), h.viewers),
                None => (login.to_string(), String::new(), 0, false, String::new(), String::new(), 0),
            };
            common::avatar(p, &avatar, &display, Rect::new(LEFT, 132.0, 104.0, 104.0));
            ui::text_cut(p, f.measure, &display, LEFT + 132.0, 118.0, 780.0, 42, ui::WHITE, ui::ALIGN_LEFT, true);
            let mut info = format!("{} {}", crate::store::full_count(followers), crate::i18n::tr("Followers"));
            if live {
                info.push_str(&format!("  \u{00B7}  {}  \u{00B7}  {}", crate::i18n::tr("LIVE"), crate::store::viewers_text(viewers)));
            } else {
                info.push_str(&format!("  \u{00B7}  {}", crate::i18n::tr("Offline now")));
            }
            ui::text_raw(p, &info, LEFT + 132.0, 172.0, 26, ui::DIM, ui::ALIGN_LEFT, false);
            if live && !title.is_empty() {
                let line = if game.is_empty() { title.clone() } else { format!("{title} \u{00B7} {game}") };
                ui::text_cut(p, f.measure, &line, LEFT + 132.0, 208.0, 900.0, 24, ui::FAINT, ui::ALIGN_LEFT, false);
            }
            // Buttons.
            for (e, r) in button_rects() {
                let focused = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem == e);
                let (label, icon, filled, bg) = match e {
                    BTN_FOLLOW => {
                        let on = cx.views.store.signed_in && self.followed(cx).unwrap_or(false);
                        let label: String = crate::i18n::tr(if on { "Following" } else { "Follow" }).to_string();
                        (label, if on { ui::icon::Kind::Users } else { ui::icon::Kind::Users }, on, if focused { ui::WHITE } else if on { [1.0, 1.0, 1.0, 0.16] } else { ui::accent() })
                    }
                    BTN_FAV => {
                        let on = cx.views.store.is_favorite(&login);
                        let label: String = crate::i18n::tr(if on { "Remove from Favorites" } else { "Add to Favorites" }).to_string();
                        (label, ui::icon::Kind::Star, on, if focused { ui::WHITE } else { [1.0, 1.0, 1.0, 0.14] })
                    }
                    _ => (crate::i18n::tr("Share").to_string(), ui::icon::Kind::Send, false, if focused { ui::WHITE } else { [1.0, 1.0, 1.0, 0.14] }),
                };
                ui::fill(p, r, 27.0, bg);
                let ink = if focused { [0.0, 0.0, 0.0, 1.0] } else { ui::WHITE };
                let tw = ui::text_width(f.measure, &label, 26, true);
                let x = r.x + (r.w - tw - 38.0) / 2.0;
                ui::icon::draw(p, icon, Rect::new(x, r.y + 14.0, 26.0, 26.0), ink, filled);
                ui::text_raw(p, &label, x + 38.0, r.y + 11.0, 26, ink, ui::ALIGN_LEFT, true);
                ui::stop(f, FocusKey { entry: self.entry, elem: e }, r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
            }
            common::clock_block(p, cx, 1824.0, 22.0);
        } else {
            let band_h = (top_of(&self.key) - 6.0).max(100.0);
            ui::header_band(p, Rect::new(0.0, 0.0, 1920.0, band_h));
            let mut right = 1824.0;
            if cx.views.store.settings.clock_on_pages {
                common::clock_block(p, cx, 1824.0, 22.0);
                right -= 190.0;
            }
            let title = self.title(cx);
            ui::text_cut(p, f.measure, &title, LEFT, 64.0, (right - LEFT - 20.0).max(300.0), 46, ui::WHITE, ui::ALIGN_LEFT, true);
        }
        if cx.views.store.toast.is_some() {
            f.drop_stops_since(stops_before);
        }
        common::toast(p, cx);
    }
    fn redraw_focused(&self, f: &mut DrawFrame<'_, '_, TwHost>, focus: Option<FocusKey<u32>>) {
        if phase_of(f.cx, &self.key) == Phase::Grid {
            let src = self.src(f.cx);
            self.grid.redraw_focused(f, f.painter, &src, focus);
        }
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
