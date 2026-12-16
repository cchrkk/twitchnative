//! Settings in two panes: categories on the left, their options on the right. On / off options
//! are switches; options with several values cycle with OK (or Left / Right on a focused row is
//! not needed: OK cycles). Changes are saved at once by the host.

use super::common;
use crate::host::{AppFx, Arg, MenuKind, SettingsPage, TwHost};
use crate::settings::Settings;
use crate::ui::{self, Row, VList};
use plx_machine::machine::{
    Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent,
};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const G_LEFT: GroupId = GroupId(1);
const G_RIGHT: GroupId = GroupId(2);
const LEFT_BASE: u32 = 0x3000_0000;
const RIGHT_BASE: u32 = 0x3100_0000;
const LEFT_RECT: Rect = Rect::new(64.0, 176.0, 470.0, 560.0);
const RIGHT_X: f32 = 676.0;
const RIGHT_TOP: f32 = 176.0;
const RIGHT_ROW_H: f32 = 64.0;
const RIGHT_W: f32 = 1160.0;

const CATS: [(SettingsPage, &str, ui::icon::Kind); 5] = [
    (SettingsPage::Playback, "Playback", ui::icon::Kind::Play),
    (SettingsPage::Interface, "Interface", ui::icon::Kind::Globe),
    (SettingsPage::Chat, "Live chat", ui::icon::Kind::Chat),
    (SettingsPage::Account, "Account", ui::icon::Kind::User),
    (SettingsPage::About, "About", ui::icon::Kind::Info),
];

#[derive(Clone, Copy)]
enum ChoiceKey {
    QualityCap,
    Language,
    Accent,
    CardColumns,
    StartPage,
    ChatRight,
    ChatSize,
    ChatOpacity,
    ChatOverlay,
}

#[derive(Clone, Copy)]
enum ToggleKey {
    AdsNotice,
    ResumeVods,
    TitlesUnder,
    BlackBackground,
    ClockOnPages,
    LeftSidebar,
    FavoritesOnlyLive,
    ChatEnabled,
    ChatOverlay,
    ChatTimestamps,
    ChatBadges,
    ChatEmotes,
}

#[derive(Clone, Copy)]
enum ActionKey {
    SignIn,
    SignOut,
    ClearSearches,
    ClearHistory,
}

#[derive(Clone, Copy)]
enum InfoKey {
    AccountName,
    Version,
}

#[derive(Clone, Copy)]
enum Opt {
    Toggle(&'static str, ToggleKey),
    Choice(&'static str, ChoiceKey),
    Action(&'static str, ActionKey),
    Info(&'static str, InfoKey),
}

const QUALITY_CAPS: [u32; 5] = [1080, 720, 480, 360, 160];
const ACCENTS: [&str; 6] = ["purple", "red", "blue", "green", "orange", "pink"];
const START_PAGES: [&str; 5] = ["home", "following", "favorites", "history", "browse"];
const START_TITLES: [&str; 5] = ["Home", "Following", "Favorites", "History", "Browse"];
const OPACITIES: [u8; 5] = [100, 85, 70, 55, 40];
const COLUMNS: [u8; 3] = [3, 4, 5];

fn toggle_get(s: &Settings, k: ToggleKey) -> bool {
    match k {
        ToggleKey::AdsNotice => s.ads_notice,
        ToggleKey::ResumeVods => s.resume_vods,
        ToggleKey::TitlesUnder => s.titles_under,
        ToggleKey::BlackBackground => s.black_background,
        ToggleKey::ClockOnPages => s.clock_on_pages,
        ToggleKey::LeftSidebar => s.left_opens_sidebar,
        ToggleKey::FavoritesOnlyLive => s.favorites_only_live,
        ToggleKey::ChatEnabled => s.chat_enabled,
        ToggleKey::ChatOverlay => s.chat_overlay,
        ToggleKey::ChatTimestamps => s.chat_timestamps,
        ToggleKey::ChatBadges => s.chat_badges,
        ToggleKey::ChatEmotes => s.chat_emotes,
    }
}

fn toggle_set(s: &mut Settings, k: ToggleKey, v: bool) {
    match k {
        ToggleKey::AdsNotice => s.ads_notice = v,
        ToggleKey::ResumeVods => s.resume_vods = v,
        ToggleKey::TitlesUnder => s.titles_under = v,
        ToggleKey::BlackBackground => s.black_background = v,
        ToggleKey::ClockOnPages => s.clock_on_pages = v,
        ToggleKey::LeftSidebar => s.left_opens_sidebar = v,
        ToggleKey::FavoritesOnlyLive => s.favorites_only_live = v,
        ToggleKey::ChatEnabled => s.chat_enabled = v,
        ToggleKey::ChatOverlay => s.chat_overlay = v,
        ToggleKey::ChatTimestamps => s.chat_timestamps = v,
        ToggleKey::ChatBadges => s.chat_badges = v,
        ToggleKey::ChatEmotes => s.chat_emotes = v,
    }
}

fn cycle<T: Copy + PartialEq>(list: &[T], cur: T, dir: i32) -> T {
    let i = list.iter().position(|x| *x == cur).unwrap_or(0) as i32;
    list[((i + dir).rem_euclid(list.len() as i32)) as usize]
}

fn choice_value(s: &Settings, k: ChoiceKey) -> String {
    match k {
        ChoiceKey::QualityCap => format!("{}p", s.quality_cap),
        ChoiceKey::Language => crate::i18n::language_name(&s.language).to_string(),
        ChoiceKey::Accent => crate::i18n::tr(accent_title(&s.accent)).to_string(),
        ChoiceKey::CardColumns => crate::i18n::tr(match s.card_columns {
            3 => "3 per row",
            5 => "5 per row",
            _ => "4 per row",
        })
        .to_string(),
        ChoiceKey::StartPage => {
            let i = START_PAGES.iter().position(|p| *p == s.start_page).unwrap_or(0);
            crate::i18n::tr(START_TITLES[i]).to_string()
        }
        ChoiceKey::ChatRight => crate::i18n::tr(if s.chat_right { "Right" } else { "Left" }).to_string(),
        ChoiceKey::ChatSize => crate::i18n::tr(["Small", "Medium", "Large"][s.chat_size.min(2) as usize]).to_string(),
        ChoiceKey::ChatOpacity => format!("{}%", s.chat_opacity),
        ChoiceKey::ChatOverlay => crate::i18n::tr(if s.chat_overlay { "Over the video" } else { "Beside the video" }).to_string(),
    }
}

fn accent_title(name: &str) -> &'static str {
    match name {
        "purple" => "Purple",
        "red" => "Red",
        "blue" => "Blue",
        "green" => "Green",
        "orange" => "Orange",
        _ => "Pink",
    }
}

fn choice_cycle(s: &mut Settings, k: ChoiceKey) {
    match k {
        ChoiceKey::QualityCap => s.quality_cap = cycle(&QUALITY_CAPS, s.quality_cap, 1),
        ChoiceKey::Language => {
            let codes: Vec<&str> = crate::i18n::LANGUAGES.iter().map(|(c, _)| *c).collect();
            let cur = s.language.as_str();
            let next = cycle(&codes, cur, 1);
            s.language = next.to_string();
        }
        ChoiceKey::Accent => {
            let cur = ACCENTS.iter().position(|a| *a == s.accent).unwrap_or(0);
            s.accent = ACCENTS[(cur + 1) % ACCENTS.len()].to_string();
        }
        ChoiceKey::CardColumns => s.card_columns = cycle(&COLUMNS, s.card_columns, 1),
        ChoiceKey::StartPage => {
            let i = START_PAGES.iter().position(|p| *p == s.start_page).unwrap_or(0);
            s.start_page = START_PAGES[(i + 1) % START_PAGES.len()].to_string();
        }
        ChoiceKey::ChatRight => s.chat_right = !s.chat_right,
        ChoiceKey::ChatSize => s.chat_size = (s.chat_size + 1) % 3,
        ChoiceKey::ChatOpacity => s.chat_opacity = cycle(&OPACITIES, s.chat_opacity, 1),
        ChoiceKey::ChatOverlay => s.chat_overlay = !s.chat_overlay,
    }
}

fn rows_for(page: SettingsPage, cx: &Cx<'_, TwHost>) -> Vec<Opt> {
    use ChoiceKey as C;
    use InfoKey as I;
    use ToggleKey as T;
    match page {
        SettingsPage::Playback => vec![
            Opt::Choice("Quality", C::QualityCap),
            Opt::Toggle("Ads skipped notice", T::AdsNotice),
            Opt::Toggle("Resume past broadcasts", T::ResumeVods),
        ],
        SettingsPage::Interface => vec![
            Opt::Choice("Language", C::Language),
            Opt::Choice("Accent colour", C::Accent),
            Opt::Choice("Card size", C::CardColumns),
            Opt::Toggle("Titles under thumbnails", T::TitlesUnder),
            Opt::Toggle("OLED black background", T::BlackBackground),
            Opt::Toggle("Clock on pages", T::ClockOnPages),
            Opt::Toggle("Open sidebar from the left edge", T::LeftSidebar),
            Opt::Choice("Start page", C::StartPage),
            Opt::Toggle("Only live favorites", T::FavoritesOnlyLive),
        ],
        SettingsPage::Chat => vec![
            Opt::Toggle("Show chat by default", T::ChatEnabled),
            Opt::Choice("Chat layout", C::ChatOverlay),
            Opt::Choice("Chat position", C::ChatRight),
            Opt::Choice("Chat size", C::ChatSize),
            Opt::Choice("Chat background opacity", C::ChatOpacity),
            Opt::Toggle("Timestamps in chat", T::ChatTimestamps),
            Opt::Toggle("Badges in chat", T::ChatBadges),
            Opt::Toggle("Emotes in chat", T::ChatEmotes),
        ],
        SettingsPage::Account => {
            if cx.views.store.signed_in {
                vec![Opt::Info("Account", I::AccountName), Opt::Action("Sign out", ActionKey::SignOut)]
            } else {
                vec![Opt::Action("Sign in to Twitch", ActionKey::SignIn)]
            }
        }
        SettingsPage::About => {
            let _ = I::Version;
            vec![
                Opt::Info("Version", I::Version),
                Opt::Action("Clear search history", ActionKey::ClearSearches),
                Opt::Action("Clear watch history", ActionKey::ClearHistory),
            ]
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

pub struct SettingsScreen {
    entry: EntryId,
    page: SettingsPage,
    left: VList,
    state: State,
    focus_req: std::cell::Cell<Option<u32>>,
}

impl SettingsScreen {
    pub fn new(entry: EntryId, page: SettingsPage) -> Self {
        let page = if CATS.iter().any(|c| c.0 == page) { page } else { SettingsPage::Playback };
        let left = VList { entry, group: G_LEFT, base: LEFT_BASE, rect: LEFT_RECT, row_h: 74.0, text_size: 30 };
        let idx = CATS.iter().position(|c| c.0 == page).unwrap_or(0) as u32;
        let state = State(format!("settings:{page:?}"));
        SettingsScreen { entry, page, left, state, focus_req: std::cell::Cell::new(Some(LEFT_BASE + idx)) }
    }

    fn cat_index(&self) -> usize {
        CATS.iter().position(|c| c.0 == self.page).unwrap_or(0)
    }

    fn right_rect(i: usize) -> Rect {
        Rect::new(RIGHT_X, RIGHT_TOP + i as f32 * RIGHT_ROW_H, RIGHT_W, RIGHT_ROW_H - 6.0)
    }

    fn focus(&self, elem: u32, fx: &mut Effects<'_, TwHost>) {
        self.focus_req.set(Some(elem));
        fx.invalidate(plx_machine::present::Provenance::Input);
    }

    fn run_option(&mut self, page: SettingsPage, i: usize, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let rows = rows_for(page, cx);
        let Some(opt) = rows.get(i).copied() else { return };
        match opt {
            Opt::Toggle(_, k) => {
                let now = toggle_get(&cx.views.store.settings, k);
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut Settings| toggle_set(s, k, !now)))));
            }
            Opt::Choice(_, k) => {
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut Settings| choice_cycle(s, k)))));
            }
            Opt::Action(_, a) => match a {
                ActionKey::SignIn => fx.push(Fx::Nav(NavOp::Push(Arg::SignIn))),
                ActionKey::SignOut => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::ConfirmSignOut)))),
                ActionKey::ClearSearches => {
                    fx.push(Fx::App(AppFx::EditSettings(Box::new(|s: &mut Settings| {
                        s.search_history.clear();
                        s.save();
                    }))));
                    fx.push(Fx::App(AppFx::Toast(crate::i18n::tr("Search history cleared").to_string())));
                }
                ActionKey::ClearHistory => fx.push(Fx::Nav(NavOp::Present(Arg::Menu(MenuKind::ConfirmClearHistory)))),
            },
            Opt::Info(..) => {}
        }
        let _ = i;
    }
}

impl Machine<TwHost> for SettingsScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        let n_right = rows_for(self.page, cx).len();
        if let Some(a) = common::press_commit_as_activate(ev, cx, |e| {
            self.left.index(e, CATS.len()).is_some() || e.checked_sub(RIGHT_BASE).is_some_and(|i| (i as usize) < n_right)
        }) {
            return self.step(&a, cx, fx);
        }
        match ev {
            ScreenEvent::Async(..) => {
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            ScreenEvent::FocusMoved { to, .. } if to.entry == self.entry => {
                if let Some(i) = self.left.index(to.elem, CATS.len()) {
                    let page = CATS[i].0;
                    if page != self.page {
                        self.page = page;
                        self.state = State(format!("settings:{page:?}"));
                        fx.invalidate(plx_machine::present::Provenance::Input);
                    }
                }
                Handled::Yes
            }
            ScreenEvent::Activate(e) if self.left.index(*e, CATS.len()).is_some() => {
                let i = self.left.index(*e, CATS.len()).unwrap();
                self.page = CATS[i].0;
                self.state = State(format!("settings:{:?}", self.page));
                let has_right = !rows_for(self.page, cx).is_empty();
                if has_right {
                    self.focus(RIGHT_BASE, fx);
                } else {
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                Handled::Yes
            }
            ScreenEvent::Activate(e) if e.checked_sub(RIGHT_BASE).is_some_and(|i| (i as usize) < n_right) => {
                let i = (*e - RIGHT_BASE) as usize;
                self.run_option(self.page, i, cx, fx);
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Back, edge: Edge::Down, .. }, .. }) => {
                let in_right = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem >= RIGHT_BASE);
                if in_right {
                    self.focus(LEFT_BASE + self.cat_index() as u32, fx);
                    Handled::Yes
                } else {
                    Handled::No
                }
            }
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for SettingsScreen {
    fn groups(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        out.push(self.left.spec(CATS.len()));
        let n = rows_for(self.page, cx).len();
        if n > 0 {
            out.push(GroupSpec {
                id: G_RIGHT,
                kind: GroupKind::Column,
                seat: Seat::Remembered,
                reachable: AxisMask::BOTH,
                edge: [EdgeRule::Geometric; 4],
                extent: Rect::new(RIGHT_X, RIGHT_TOP, RIGHT_W, n as f32 * RIGHT_ROW_H),
                len: n,
                elem: ElemKind::Control,
            });
        }
    }
    fn group_of(&self, key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        if *key >= RIGHT_BASE {
            Some(G_RIGHT)
        } else if self.left.index(*key, CATS.len()).is_some() {
            Some(G_LEFT)
        } else {
            None
        }
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, cx: &Cx<'_, TwHost>) -> Step<u32> {
        let n = rows_for(self.page, cx).len();
        if let Some(i) = self.left.index(key.elem, CATS.len()) {
            return match dir {
                Dir::Up if i > 0 => Step::Move(self.left.key(i - 1)),
                Dir::Down if i + 1 < CATS.len() => Step::Move(self.left.key(i + 1)),
                Dir::Right if n > 0 => Step::Move(FocusKey { entry: self.entry, elem: RIGHT_BASE }),
                _ => Step::Edge,
            };
        }
        let Some(i) = key.elem.checked_sub(RIGHT_BASE).map(|i| i as usize).filter(|i| *i < n) else { return Step::Edge };
        match dir {
            Dir::Up if i > 0 => Step::Move(FocusKey { entry: self.entry, elem: RIGHT_BASE + i as u32 - 1 }),
            Dir::Down if i + 1 < n => Step::Move(FocusKey { entry: self.entry, elem: RIGHT_BASE + i as u32 + 1 }),
            Dir::Left => Step::Move(self.left.key(self.cat_index())),
            _ => Step::Edge,
        }
    }
    fn place(&self, key: &u32, cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        if self.left.index(*key, CATS.len()).is_some() {
            return self.left.place(*key, CATS.len(), self.left.focused(cx, CATS.len()));
        }
        let i = key.checked_sub(RIGHT_BASE)? as usize;
        let n = rows_for(self.page, cx).len();
        if i >= n {
            return None;
        }
        let r = Self::right_rect(i);
        Some(Placed { rect: r, rest_rect: r, clip: Rect::new(0.0, 0.0, 1920.0, 1080.0), index: Some(i as u32) })
    }
    fn reconcile(&self, want: FocusKey<u32>, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let want = match self.focus_req.take() {
            Some(e) => FocusKey { entry: self.entry, elem: e },
            None => want,
        };
        let n = rows_for(self.page, cx).len();
        let valid_left = self.left.index(want.elem, CATS.len()).is_some();
        let valid_right = want.elem.checked_sub(RIGHT_BASE).is_some_and(|i| (i as usize) < n);
        if valid_left || valid_right {
            return want;
        }
        let left_key = self.left.key(self.cat_index());
        if n > 0 && want.elem >= RIGHT_BASE {
            FocusKey { entry: self.entry, elem: RIGHT_BASE }
        } else {
            left_key
        }
    }
    fn seat(&self, g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        if g == G_RIGHT {
            FocusKey { entry: self.entry, elem: RIGHT_BASE }
        } else {
            self.left.key(self.cat_index())
        }
    }
}

impl Screen<TwHost> for SettingsScreen {
    fn name(&self) -> &'static str {
        "settings"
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
        ui::header_band(p, Rect::new(0.0, 0.0, 1920.0, 130.0));
        ui::text(p, "Settings", 96.0, 46.0, 46, ui::WHITE, ui::ALIGN_LEFT, true);
        common::clock_block(p, cx, 1824.0, 22.0);
        // Left pane: categories.
        let left_rows: Vec<Row> = CATS
            .iter()
            .map(|(pg, label, icon)| Row::new(crate::i18n::tr(label)).icon(*icon).active(*pg == self.page).raw())
            .collect();
        self.left.draw(p, m, &left_rows, self.left.focused(cx, CATS.len()));
        self.left.stops(f, CATS.len());
        // Right pane: options.
        let opts = rows_for(self.page, cx);
        let s = &cx.views.store.settings;
        for (i, opt) in opts.iter().enumerate() {
            let r = Self::right_rect(i);
            let elem = RIGHT_BASE + i as u32;
            let focused = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem == elem);
            if focused {
                ui::fill(p, r, 12.0, ui::ROW_FOCUS);
            }
            let ty = r.y + (r.h - 28.0 * 1.3) / 2.0;
            let ink = if focused { ui::WHITE } else { ui::DIM };
            let (label, kind) = match opt {
                Opt::Toggle(l, _) => (*l, 0),
                Opt::Choice(l, _) => (*l, 1),
                Opt::Action(l, _) => (*l, 2),
                Opt::Info(l, _) => (*l, 3),
            };
            let label_draw = if label == "Quality" { "Quality ceiling" } else { label };
            ui::text_cut(p, m, crate::i18n::tr(label_draw), r.x + 26.0, ty, 560.0, 28, ink, ui::ALIGN_LEFT, focused);
            match opt {
                Opt::Toggle(_, k) => {
                    let on = toggle_get(s, *k);
                    let sw = Rect::new(r.x + r.w - 26.0 - 64.0, r.y + (r.h - 34.0) / 2.0, 64.0, 34.0);
                    ui::fill(p, sw, 17.0, if on { ui::accent() } else { [1.0, 1.0, 1.0, 0.20] });
                    let kx = if on { sw.x + sw.w - 30.0 } else { sw.x + 4.0 };
                    ui::fill(p, Rect::new(kx, sw.y + 4.0, 26.0, 26.0), 13.0, if on { ui::WHITE } else { [0.85, 0.85, 0.88, 1.0] });
                }
                Opt::Choice(_, k) => {
                    let v = choice_value(s, *k);
                    ui::text_cut(p, m, &v, r.x + r.w - 58.0, ty, 420.0, 26, if focused { ui::WHITE } else { ui::DIM }, ui::ALIGN_RIGHT, false);
                    ui::text_raw(p, "\u{203A}", r.x + r.w - 34.0, ty - 2.0, 32, ui::FAINT, ui::ALIGN_LEFT, false);
                }
                Opt::Action(..) => {
                    ui::text_raw(p, "\u{203A}", r.x + r.w - 34.0, ty - 2.0, 32, ui::FAINT, ui::ALIGN_LEFT, false);
                }
                Opt::Info(_, k) => {
                    let v = match k {
                        InfoKey::AccountName => cx.views.store.account.clone().unwrap_or_default(),
                        InfoKey::Version => format!("twitchnative {}", env!("CARGO_PKG_VERSION")),
                    };
                    ui::text_cut(p, m, &v, r.x + r.w - 26.0, ty + 1.0, 430.0, 25, ui::FAINT, ui::ALIGN_RIGHT, false);
                }
            }
            ui::stop(f, FocusKey { entry: self.entry, elem }, r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        }
        if self.page == SettingsPage::About {
            let note = crate::i18n::tr("twitchnative is an unofficial Twitch client for LG webOS TVs. Not affiliated with Twitch or Amazon. GPL-3.0, built on plx-native and tw-core.");
            let lines = ui::wrap_lines(m, note, 1100.0, 24, false, 3);
            for (i, l) in lines.iter().enumerate() {
                ui::text_raw(p, l, RIGHT_X, 520.0 + i as f32 * 34.0, 24, ui::FAINT, ui::ALIGN_LEFT, false);
            }
        }
        ui::text(p, "Left / Right moves between the panes  \u{00B7}  OK changes an option  \u{00B7}  BACK returns", 96.0, 1018.0, 24, ui::FAINT, ui::ALIGN_LEFT, false);
        common::toast(p, cx);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
