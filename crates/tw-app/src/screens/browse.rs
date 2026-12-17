//! The root screen: a slide-in sidebar of sections (SmartTube / ytnative style) and the selected
//! section's shelves or grid of cards. Focus resting on a sidebar section switches to it; OK (or
//! a click) switches at once and reloads it. BACK opens the sidebar; BACK twice on it leaves the
//! app (the TV's Home on webOS, the simulator logs it).

use super::common;
use crate::host::{AppFx, Arg, MenuKind, Msg, SettingsPage, TwHost};
use crate::store::{FeedKey, Section};
use crate::ui::{self, CardsSrc, Row, VList};
use plx_machine::machine::{Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent};
use plx_ui::card_row::RowStyle;
use plx_ui::cards::{CardEvent, Grid, GridSpec, Kind as SecKind, SectionSpec, Stack, StackEvent, StackPage};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Part, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const ROW_W: f32 = 1768.0;
const LEFT: f32 = 96.0;
const NAV_W: f32 = 390.0;
const NAV_BASE: u32 = 0x4000_0000;
const G_NAV: GroupId = GroupId(1);
const G_GRID: GroupId = GroupId(2);
const SPACER: usize = usize::MAX;
const ROWS_TOP: f32 = 156.0;
const NAV_SETTLE_MS: u32 = 250;
const BACK_TWICE_MS: u32 = 700;

/// Portrait (3:4) shelf row for category cards (game cover art): 6 covers and a peek.
const PORTRAIT_SHELF: RowStyle = RowStyle { w: 250.0, h: 333.0, gap: 28.0, margin_x: LEFT, ..RowStyle::HOME };
/// Portrait grid: 6 covers per row filling the 1768 px content width.
const PORTRAIT_COLS: usize = 6;

fn grid_spec() -> GridSpec {
    GridSpec::new(156.0, 96.0).columns(ui::card_cols(), ui::card_style(ui::card_cols(), ROW_W, 40.0), LEFT)
}

fn grid_spec_for(portrait: bool) -> GridSpec {
    if portrait {
        GridSpec::new(156.0, 96.0).columns(PORTRAIT_COLS, ui::card_style_portrait(PORTRAIT_COLS, ROW_W, 28.0), LEFT)
    } else {
        grid_spec()
    }
}

fn shelf_style() -> &'static RowStyle {
    use std::sync::LazyLock;
    static STYLES: LazyLock<[RowStyle; 3]> = LazyLock::new(|| [3usize, 4, 5].map(|c| RowStyle { margin_x: LEFT, ..ui::card_style(c, ROW_W, 40.0) }));
    &STYLES[ui::card_cols() - 3]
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
        out.push(SectionSpec::new(SPACER, SecKind::Custom { height: ROWS_TOP, focusable: false }, GroupId(90)));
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
            ROWS_TOP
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

#[derive(Clone, Debug, PartialEq)]
enum NavItem {
    NowPlaying,
    Account,
    Search,
    Section(Section),
    Settings,
}

fn nav_items(cx: &Cx<'_, TwHost>) -> Vec<NavItem> {
    let s = &cx.views.store.settings;
    let mut v = Vec::new();
    if cx.views.pip {
        v.push(NavItem::NowPlaying);
    }
    if s.sidebar_account {
        v.push(NavItem::Account);
    }
    if s.sidebar_search {
        v.push(NavItem::Search);
    }
    for sec in Section::ALL {
        if s.section_enabled(*sec) {
            v.push(NavItem::Section(*sec));
        }
    }
    if s.sidebar_settings {
        v.push(NavItem::Settings);
    }
    if v.is_empty() {
        v.push(NavItem::Settings);
    }
    v
}

fn first_enabled_section(cx: &Cx<'_, TwHost>) -> Section {
    Section::ALL
        .iter()
        .copied()
        .find(|s| cx.views.store.settings.section_enabled(*s))
        .unwrap_or(Section::Home)
}

fn icon_of(s: Section) -> ui::icon::Kind {
    use ui::icon::Kind as K;
    match s {
        Section::Home => K::Home,
        Section::Following => K::Users,
        Section::Favorites => K::Star,
        Section::History => K::History,
        Section::Browse => K::Trending,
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

pub struct BrowseScreen {
    entry: EntryId,
    nav: VList,
    grid: Grid,
    stack: Stack<usize>,
    rows: Rows,
    section: Section,
    nav_t: f32,
    nav_ms: u32,
    nav_open: std::cell::Cell<bool>,
    focus_req: std::cell::Cell<Option<u32>>,
    content_last: std::cell::Cell<u32>,
    back_at: u32,
    nav_settle: std::cell::Cell<Option<(u32, u32)>>,
    nav_close_at: std::cell::Cell<Option<u32>>,
    cols: usize,
    portrait: bool,
    state: State,
}

impl BrowseScreen {
    pub fn new(entry: EntryId, cx: &Cx<'_, TwHost>) -> Self {
        let section = Section::from_key(&cx.views.store.settings.start_page)
            .filter(|s| cx.views.store.settings.section_enabled(*s))
            .unwrap_or_else(|| first_enabled_section(cx));
        let nav = VList { entry, group: G_NAV, base: NAV_BASE, rect: Rect::new(24.0, 160.0, 340.0, 860.0), row_h: 66.0, text_size: 29 };
        let key = FeedKey::Section(section);
        let portrait = section == Section::Browse;
        BrowseScreen {
            entry,
            nav,
            grid: Grid::new(entry, grid_spec_for(portrait)),
            stack: Stack::new(entry).clipped(Rect::new(0.0, 0.0, 1920.0, 1080.0)),
            rows: Rows { key },
            section,
            nav_t: 0.0,
            nav_ms: 0,
            nav_open: std::cell::Cell::new(false),
            focus_req: std::cell::Cell::new(None),
            content_last: std::cell::Cell::new(0),
            back_at: 0,
            nav_settle: std::cell::Cell::new(None),
            nav_close_at: std::cell::Cell::new(None),
            cols: ui::card_cols(),
            portrait,
            state: State(format!("browse:{}", section.key())),
        }
    }

    fn key(&self) -> FeedKey {
        FeedKey::Section(self.section)
    }

    fn rows_mode(&self, cx: &Cx<'_, TwHost>) -> bool {
        cx.views.store.feed(&self.key()).is_some_and(|f| f.has_shelves())
    }

    fn src<'a>(&self, cx: &'a Cx<'_, TwHost>) -> CardsSrc<'a> {
        CardsSrc { cards: cx.views.store.feed(&self.key()).map(|f| f.cards.as_slice()).unwrap_or(&[]), favorites: &cx.views.store.favorites }
    }

    fn relayout(&mut self) {
        self.portrait = self.section == Section::Browse;
        self.grid = Grid::new(self.entry, grid_spec_for(self.portrait));
        self.stack = Stack::new(self.entry).clipped(Rect::new(0.0, 0.0, 1920.0, 1080.0));
        self.rows = Rows { key: self.key() };
        self.cols = ui::card_cols();
        self.content_last.set(0);
    }

    fn section_index(&self, cx: &Cx<'_, TwHost>) -> usize {
        let items = nav_items(cx);
        items
            .iter()
            .position(|i| matches!(i, NavItem::Section(s) if *s == self.section))
            .unwrap_or_else(|| items.iter().position(|i| matches!(i, NavItem::Section(_))).unwrap_or(0))
    }

    fn ensure_section(&mut self, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        if !cx.views.store.settings.section_enabled(self.section) {
            let first = first_enabled_section(cx);
            if first != self.section {
                self.switch(first, cx, fx, false);
            }
        }
    }

    fn switch(&mut self, section: Section, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>, reload: bool) {
        if section == self.section && !reload {
            return;
        }
        let changed = section != self.section;
        self.section = section;
        if changed {
            self.state = State(format!("browse:{}", section.key()));
            self.relayout();
            self.focus_req.set(None);
        }
        let key = self.key();
        let needs = reload || cx.views.store.feed(&key).is_none_or(|f| f.error.is_some() && f.cards.is_empty());
        if needs {
            fx.push(Fx::App(if reload { AppFx::Refresh(key) } else { AppFx::Load(key) }));
        }
        fx.invalidate(plx_machine::present::Provenance::Input);
    }

    fn activate_nav(&mut self, item: &NavItem, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let now = cx.views.now_ms;
        match item {
            NavItem::NowPlaying => {
                let arg = cx.views.player.target.clone();
                self.nav_open.set(false);
                self.nav_settle.set(None);
                if let Some(a) = arg {
                    fx.push(Fx::Nav(NavOp::Push(Arg::Player(a))));
                }
            }
            NavItem::Section(s) => {
                self.switch(*s, cx, fx, true);
                self.nav_settle.set(None);
                let _ = now;
            }
            NavItem::Search => {
                self.nav_open.set(false);
                self.nav_settle.set(None);
                fx.push(Fx::Nav(NavOp::Push(Arg::Search)));
            }
            NavItem::Settings => {
                self.nav_open.set(false);
                self.nav_settle.set(None);
                fx.push(Fx::Nav(NavOp::Push(Arg::Settings(SettingsPage::Playback))));
            }
            NavItem::Account => {
                self.nav_open.set(false);
                self.nav_settle.set(None);
                fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Account))));
            }
        }
    }

    fn open_sidebar(&self, cx: &Cx<'_, TwHost>) {
        self.nav_open.set(true);
        self.nav_settle.set(None);
        self.nav_close_at.set(None);
        self.focus_req.set(Some(NAV_BASE + self.section_index(cx) as u32));
        crate::ui::animating();
    }

    fn close_sidebar(&self, cx: &Cx<'_, TwHost>) {
        self.nav_open.set(false);
        self.nav_settle.set(None);
        self.nav_close_at.set(None);
        let cards = self.src(cx);
        let last = self.content_last.get();
        let elem = if cards.cards.iter().any(|c| c.elem == last) { last } else { cards.cards.first().map_or(0, |c| c.elem) };
        if elem != 0 {
            self.focus_req.set(Some(elem));
        }
        crate::ui::animating();
    }

    fn on_nav_focus(&mut self, elem: u32, now: u32) {
        self.nav_settle.set(Some((elem, now.wrapping_add(NAV_SETTLE_MS))));
        self.nav_close_at.set(None);
    }

    fn step_settle(&mut self, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let now = cx.views.now_ms;
        if let Some((elem, due)) = self.nav_settle.get() {
            if (now.wrapping_sub(due) as i32) >= 0 {
                self.nav_settle.set(None);
                let items = nav_items(cx);
                if let Some(i) = self.nav.index(elem, items.len()) {
                    let on = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem == elem);
                    if on && self.nav_open.get() {
                        if let NavItem::Section(s) = items[i] {
                            if s != self.section {
                                self.switch(s, cx, fx, false);
                            }
                        }
                    }
                }
            }
        }
        if let Some(due) = self.nav_close_at.get() {
            if (now.wrapping_sub(due) as i32) >= 0 && self.nav_open.get() {
                self.close_sidebar(cx);
                fx.invalidate(plx_machine::present::Provenance::Input);
            }
        }
    }
}

impl Machine<TwHost> for BrowseScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        let items = nav_items(cx);
        if let Some(a) = super::common::press_commit_as_activate(ev, cx, |e| e >= NAV_BASE) {
            return self.step(&a, cx, fx);
        }
        let _ = match ev {
            ScreenEvent::Mount => {
                let key = self.key();
                if cx.views.store.feed(&key).is_none() {
                    fx.push(Fx::App(AppFx::Load(key)));
                }
                Handled::Yes
            }
            ScreenEvent::Cover => Handled::Yes,
            ScreenEvent::Uncover => {
                self.ensure_section(cx, fx);
                if self.cols != ui::card_cols() || self.portrait != (self.section == Section::Browse) {
                    self.cols = ui::card_cols();
                    self.relayout();
                }
                let key = self.key();
                if cx.views.store.feed(&key).is_none() {
                    fx.push(Fx::App(AppFx::Load(key)));
                }
                fx.invalidate(plx_machine::present::Provenance::Nav);
                Handled::Yes
            }
            ScreenEvent::Async(_, Msg::Feed(key)) => {
                if *key == self.key() {
                    let has_cards = cx.views.store.feed(key).is_some_and(|f| !f.cards.is_empty());
                    let on_hidden_nav = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= NAV_BASE);
                    if has_cards && on_hidden_nav && !self.nav_open.get() {
                        if let Some(c) = self.src(cx).cards.first() {
                            self.focus_req.set(Some(c.elem));
                        }
                    }
                    fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                }
                Handled::Yes
            }
            ScreenEvent::Tick(_) => {
                self.ensure_section(cx, fx);
                self.step_settle(cx, fx);
                Handled::Yes
            }
            ScreenEvent::FocusMoved { to, by, .. } if to.entry == self.entry => {
                if to.elem >= NAV_BASE {
                    if *by == plx_machine::machine::By::Dir && self.nav_open.get() {
                        self.on_nav_focus(to.elem, cx.views.now_ms);
                    }
                } else {
                    self.content_last.set(to.elem);
                    self.nav_settle.set(None);
                    self.nav_close_at.set(None);
                    // Focus moved into the content (Right from the sidebar, a click): the sidebar
                    // slides back out.
                    if self.nav_open.get() {
                        self.nav_open.set(false);
                        crate::ui::animating();
                    }
                }
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Back, edge: Edge::Down, .. }, .. }) => {
                let now = cx.views.now_ms;
                let on_nav = self.nav_open.get() && cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= NAV_BASE);
                if on_nav {
                    if self.back_at != 0 && now.wrapping_sub(self.back_at) < BACK_TWICE_MS {
                        self.back_at = 0;
                        return Handled::No; // leave: the TV's Home / the simulator's log
                    }
                    self.back_at = now;
                    self.nav_close_at.set(Some(now.wrapping_add(BACK_TWICE_MS)));
                    return Handled::Yes;
                }
                if !self.nav_open.get() {
                    self.open_sidebar(cx);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                Handled::Yes
            }
            ScreenEvent::Activate(e) if *e >= NAV_BASE => {
                if let Some(i) = self.nav.index(*e, items.len()) {
                    let item = items[i].clone();
                    self.activate_nav(&item, cx, fx);
                    if let NavItem::Section(_) = item {
                        // focus stays on the sidebar row; Right enters the new section
                    }
                }
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::PressHold(_) if cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= NAV_BASE) => {
                let e = cx.focus.current.unwrap().elem;
                match self.nav.index(e, items.len()).map(|i| &items[i]) {
                    Some(NavItem::Account) => {
                        fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::Account))));
                        Handled::Yes
                    }
                    _ => Handled::No,
                }
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Click { x, .. }, .. }) if self.nav_open.get() && *x > NAV_W => {
                self.close_sidebar(cx);
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            _ => Handled::No,
        };
        if cx.views.store.feed(&self.key()).is_some_and(|f| f.error.is_some() && f.cards.is_empty()) {
            if let ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Ok, edge: Edge::Down, .. }, .. }) = ev {
                if !self.nav_open.get() {
                    fx.push(Fx::App(AppFx::Refresh(self.key())));
                    return Handled::Yes;
                }
            }
        }
        if self.rows_mode(cx) {
            let view_ev = self.stack.on(&self.rows, ev, cx, fx);
            match view_ev {
                Some(StackEvent::Card(_, CardEvent::Activate(e))) => {
                    let feed = cx.views.store.feed(&self.key());
                    if let Some(card) = feed.and_then(|f| f.cards.iter().find(|c| c.elem == e)) {
                        common::open_card_queued(card, feed, fx);
                    }
                    return Handled::Yes;
                }
                Some(StackEvent::Card(_, CardEvent::Hold(e))) => {
                    common::card_menu(&self.key(), e, fx);
                    return Handled::Yes;
                }
                _ => {}
            }
            return match ev {
                ScreenEvent::Input(_) => Handled::No,
                _ => Handled::Yes,
            };
        }
        let src = self.src(cx);
        if src.cards.is_empty() && self.grid.scroll() != 0.0 {
            self.grid.restore_scroll(0.0);
        }
        match self.grid.on(ev, cx, &src, fx) {
            Some(CardEvent::Activate(e)) => {
                let feed = cx.views.store.feed(&self.key());
                if let Some(card) = src.cards.iter().find(|c| c.elem == e) {
                    common::open_card_queued(card, feed, fx);
                }
                return Handled::Yes;
            }
            Some(CardEvent::Hold(e)) => {
                common::card_menu(&self.key(), e, fx);
                return Handled::Yes;
            }
            _ => {}
        }
        match ev {
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for BrowseScreen {
    fn groups(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        let items = nav_items(cx);
        let mut nav = self.nav.spec(items.len());
        nav.reachable = AxisMask::HORIZONTAL;
        nav.edge = [EdgeRule::Stop; 4];
        nav.elem = ElemKind::Card;
        out.push(nav);
        if self.rows_mode(cx) {
            self.stack.view(&self.rows).groups(cx, out);
        } else {
            out.push(self.grid.group_spec(G_GRID, self.src(cx).cards.len()));
        }
    }
    fn group_of(&self, key: &u32, cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        if *key >= NAV_BASE {
            return Some(G_NAV);
        }
        if self.rows_mode(cx) {
            return self.stack.view(&self.rows).group_of(key, cx);
        }
        Some(G_GRID)
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, cx: &Cx<'_, TwHost>) -> Step<u32> {
        let items = nav_items(cx);
        let has_cards = !self.src(cx).cards.is_empty();
        if key.elem >= NAV_BASE {
            if !self.nav_open.get() {
                // Focus parked on the hidden sidebar while the page is empty.
                return Step::Edge;
            }
            if dir == Dir::Right && has_cards {
                let last = self.content_last.get();
                let src = self.src(cx);
                let elem = if src.cards.iter().any(|c| c.elem == last) { last } else { src.cards[0].elem };
                return Step::Move(FocusKey { entry: self.entry, elem });
            }
            if dir == Dir::Left {
                return Step::Edge;
            }
            return self.nav.neighbour(key, dir, items.len());
        }
        if !has_cards {
            return Step::Edge;
        }
        let src = self.src(cx);
        let step = if self.rows_mode(cx) {
            self.stack.view(&self.rows).neighbour(key, dir, cx)
        } else {
            match self.grid.neighbour(&src, key, dir) {
                Step::Edge if dir == Dir::Right => common::next_row_start(src.cards, key).map_or(Step::Edge, Step::Move),
                s => s,
            }
        };
        match step {
            Step::Edge if dir == Dir::Left => {
                if cx.views.store.settings.left_opens_sidebar {
                    self.nav_open.set(true);
                    self.nav_close_at.set(None);
                    Step::Move(self.nav.key(self.section_index(cx)))
                } else {
                    Step::Edge
                }
            }
            s => s,
        }
    }
    fn place(&self, key: &u32, cx: &Cx<'_, TwHost>, at: At) -> Option<Placed> {
        if *key >= NAV_BASE {
            let n = nav_items(cx).len();
            return self.nav.place(*key, n, self.nav.focused(cx, n));
        }
        if self.rows_mode(cx) {
            return self.stack.view(&self.rows).place(key, cx, at);
        }
        self.grid.place(cx, &self.src(cx), key, at)
    }
    fn reconcile(&self, want: FocusKey<u32>, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let want = match self.focus_req.take() {
            Some(e) => FocusKey { entry: self.entry, elem: e },
            None => want,
        };
        let src = self.src(cx);
        let items = nav_items(cx);
        if want.elem >= NAV_BASE {
            if self.nav_open.get() {
                if self.nav.index(want.elem, items.len()).is_some() {
                    return want;
                }
            } else if !src.cards.is_empty() {
                // Focus parked on the hidden sidebar once content exists: into the cards.
                return FocusKey { entry: self.entry, elem: src.cards[0].elem };
            } else {
                return want;
            }
        }
        if self.rows_mode(cx) && want.elem < NAV_BASE {
            return self.stack.view(&self.rows).reconcile(want, cx);
        }
        if src.cards.iter().any(|c| c.elem == want.elem) {
            return want;
        }
        match src.cards.first() {
            Some(c) => FocusKey { entry: self.entry, elem: c.elem },
            None => self.nav.key(self.section_index(cx)),
        }
    }
    fn seat(&self, g: GroupId, from: Placed, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        if self.rows_mode(cx) && g != G_NAV {
            return self.stack.view(&self.rows).seat(g, from, cx);
        }
        let src = self.src(cx);
        if g == G_GRID {
            if let Some(k) = self.grid.seat(&src, from) {
                return k;
            }
        }
        match src.cards.first() {
            Some(c) if g == G_GRID => FocusKey { entry: self.entry, elem: c.elem },
            _ => self.nav.key(self.section_index(cx)),
        }
    }
}

impl Screen<TwHost> for BrowseScreen {
    fn name(&self) -> &'static str {
        "browse"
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
        let feed = cx.views.store.feed(&self.key());
        let src = self.src(cx);
        let rows_mode = feed.is_some_and(|fd| fd.has_shelves());
        ui::PAGE_SCROLLS.store(rows_mode && !(self.nav_open.get() && cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= NAV_BASE)), std::sync::atomic::Ordering::Relaxed);
        let stops_before = f.stops().len();
        if rows_mode {
            let mut view = self.stack.view(&self.rows);
            Part::draw(&mut view, f, Rect::new(0.0, 0.0, 1920.0, 1080.0));
            ui::draw_row_arrows(p, LEFT, 1920.0 - LEFT + 40.0);
            view.record_stops(f);
        } else if src.cards.is_empty() {
            let empty = match self.section {
                Section::Following => ("Sign in to follow channels", "Sign in to see the channels you follow."),
                Section::Favorites => ("No favorites yet", "Hold OK on a channel card and choose Add to Favorites."),
                Section::History => ("Nothing watched yet", "What you watch shows up here, with resume positions."),
                _ => ("Nothing here yet", ""),
            };
            common::empty_state(p, f.measure, feed, empty, Rect::new(LEFT, 190.0, 1920.0 - 2.0 * LEFT, 760.0), cx.views.now_ms);
        } else {
            self.grid.draw(f, p, &src);
            self.grid.record_stops(f, p, &src);
        }
        // Page title + clock.
        ui::header_band(p, Rect::new(0.0, 0.0, 1920.0, 120.0));
        ui::text(p, self.section.title(), LEFT, 34.0, 44, ui::WHITE, ui::ALIGN_LEFT, true);
        common::clock_block(p, cx, 1824.0, 22.0);
        if self.nav_open.get() && cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= NAV_BASE) {
            f.drop_stops_since(stops_before);
        }
        // Sidebar slide.
        let now = cx.views.now_ms;
        let dt = now.wrapping_sub(self.nav_ms).min(100) as f32;
        self.nav_ms = now;
        let target = if self.nav_open.get() { 1.0 } else { 0.0 };
        self.nav_t += (target - self.nav_t) * (1.0 - (-dt / 60.0).exp());
        if (target - self.nav_t).abs() < 0.004 {
            self.nav_t = target;
        } else {
            ui::animating();
        }
        let t = self.nav_t;
        ui::set_sidebar_shown(t > 0.0);
        if t > 0.0 {
            ui::fill(p, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, [0.0, 0.0, 0.0, 0.45 * t]);
            let p2 = p.translate(-NAV_W * (1.0 - t), 0.0);
            let bg = ui::bg_rgb();
            let bg = if bg == (0.0, 0.0, 0.0) { (0.07, 0.07, 0.085) } else { bg };
            ui::fill(p2, Rect::new(0.0, 0.0, NAV_W, 1080.0), 0.0, [bg.0 * 1.25, bg.1 * 1.25, bg.2 * 1.25, 1.0]);
            common::logo(p2, 48.0, 52.0);
            let items = nav_items(cx);
            let rows: Vec<Row> = items
                .iter()
                .map(|i| match i {
                    NavItem::NowPlaying => Row::new(crate::i18n::tr("Now playing")).icon(ui::icon::Kind::Play),
                    NavItem::Section(s) => Row::new(s.title()).active(*s == self.section).icon(icon_of(*s)),
                    NavItem::Search => Row::new("Search").icon(ui::icon::Kind::Search),
                    NavItem::Settings => Row::new("Settings").icon(ui::icon::Kind::Gear),
                    NavItem::Account => {
                        let r = if cx.views.store.signed_in {
                            match &cx.views.store.account {
                                Some(a) if !a.trim().is_empty() => Row::new(a.clone()).raw(),
                                _ => Row::new("Account"),
                            }
                        } else {
                            Row::new("Sign in")
                        };
                        r.icon(ui::icon::Kind::User)
                    }
                })
                .collect();
            self.nav.draw(p2, f.measure, &rows, self.nav.focused(cx, items.len()));
            if t > 0.9 {
                // Pointer stops for the sidebar rows must be in screen space: shift only the hit rects.
                let focus = self.nav.focused(cx, items.len());
                let top = self.nav.top_for(focus, items.len());
                let shift = -NAV_W * (1.0 - t);
                for i in (top..items.len()).take(self.nav.rows_visible()) {
                    let mut r = self.nav.row_rect(i, top);
                    r.x += shift;
                    ui::stop(f, self.nav.key(i), r, Rect::new((NAV_W + shift).max(0.0) - NAV_W, 0.0, NAV_W, 1080.0));
                }
            }
        }
        common::toast(p, cx);
    }
    fn redraw_focused(&self, f: &mut DrawFrame<'_, '_, TwHost>, focus: Option<FocusKey<u32>>) {
        if self.rows_mode(f.cx) {
            self.stack.view(&self.rows).redraw_focused(f, focus);
            return;
        }
        let src = self.src(f.cx);
        self.grid.redraw_focused(f, f.painter, &src, focus);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
