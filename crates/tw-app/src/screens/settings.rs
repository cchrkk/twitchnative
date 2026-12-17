//! Settings in two panes: categories on the left, their options on the right. On / off options
//! are switches; options with several values cycle with OK (or Left / Right on a focused row is
//! not needed: OK cycles). Changes are saved at once by the host.

use super::common;
use crate::host::{AppFx, Arg, MenuKind, SettingsPage, TwHost};
use crate::settings::{Settings, SidebarSlot, CHAT_BACKGROUNDS, SIDEBAR_SLOTS};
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
/// The Live chat page narrows the option rows to make room for a live chat preview on the right.
const CHAT_X: f32 = 580.0;
const CHAT_W: f32 = 580.0;
const CHAT_PREVIEW: Rect = Rect::new(1190.0, 280.0, 690.0, 388.125);

const CATS: [(SettingsPage, &str, ui::icon::Kind); 7] = [
    (SettingsPage::Playback, "Playback", ui::icon::Kind::Play),
    (SettingsPage::Interface, "Interface", ui::icon::Kind::Globe),
    (SettingsPage::Sidebar, "Sidebar", ui::icon::Kind::List),
    (SettingsPage::Chat, "Live chat", ui::icon::Kind::Chat),
    (SettingsPage::Remote, "Remote keys", ui::icon::Kind::Gamepad),
    (SettingsPage::Account, "Account", ui::icon::Kind::User),
    (SettingsPage::About, "About", ui::icon::Kind::Info),
];

#[derive(Clone, Copy)]
pub(crate) enum ChoiceKey {
    QualityCap,
    Language,
    Accent,
    CardColumns,
    StartPage,
    ChatRight,
    ChatTop,
    ChatOverlay,
    ChatSize,
    ChatHeight,
    ChatWidthPct,
    ChatHeightPct,
    ChatFontSize,
    ChatEmoteSize,
    ChatBg,
    ChatOpacity,
    PipCorner,
    PipSize,
    ColorRed,
    ColorGreen,
    ColorYellow,
    ColorBlue,
}

#[derive(Clone, Copy)]
pub(crate) enum ToggleKey {
    AdsNotice,
    ResumeVods,
    Pip,
    TitlesUnder,
    BlackBackground,
    ClockOnPages,
    LeftSidebar,
    FavoritesOnlyLive,
    ChatEnabled,
    ChatTimestamps,
    ChatBadges,
    ChatEmotes,
    ChatDeletedGrey,
    ChatHideModerated,
    RaidFollow,
    PreviewOnFocus,
    PreviewAudio,
    NotifyFollowed,
    HomeFollowed,
    HomeLive,
    HomeCategories,
    HomeContinue,
    ChannelSwitch,
    Sidebar(SidebarSlot),
}

#[derive(Clone, Copy)]
pub(crate) enum ActionKey {
    SignIn,
    SignOut,
    ClearSearches,
    ClearHistory,
    CheckUpdate,
    InstallUpdate,
}

#[derive(Clone, Copy)]
pub(crate) enum InfoKey {
    AccountName,
    Version,
    Update,
}

#[derive(Clone, Copy)]
pub(crate) enum Opt {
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

pub(crate) fn toggle_get(s: &Settings, k: ToggleKey) -> bool {
    match k {
        ToggleKey::AdsNotice => s.ads_notice,
        ToggleKey::ResumeVods => s.resume_vods,
        ToggleKey::Pip => s.pip_enabled,
        ToggleKey::TitlesUnder => s.titles_under,
        ToggleKey::BlackBackground => s.black_background,
        ToggleKey::ClockOnPages => s.clock_on_pages,
        ToggleKey::LeftSidebar => s.left_opens_sidebar,
        ToggleKey::FavoritesOnlyLive => s.favorites_only_live,
        ToggleKey::ChatEnabled => s.chat_enabled,
        ToggleKey::ChatTimestamps => s.chat_timestamps,
        ToggleKey::ChatBadges => s.chat_badges,
        ToggleKey::ChatEmotes => s.chat_emotes,
        ToggleKey::ChatDeletedGrey => s.chat_deleted_grey,
        ToggleKey::ChatHideModerated => s.chat_hide_moderated,
        ToggleKey::RaidFollow => s.raid_follow,
        ToggleKey::PreviewOnFocus => s.preview_on_focus,
        ToggleKey::PreviewAudio => s.preview_audio,
        ToggleKey::NotifyFollowed => s.notify_followed,
        ToggleKey::HomeFollowed => s.home_followed,
        ToggleKey::HomeLive => s.home_live,
        ToggleKey::HomeCategories => s.home_categories,
        ToggleKey::HomeContinue => s.home_continue,
        ToggleKey::ChannelSwitch => s.channel_switch,
        ToggleKey::Sidebar(slot) => slot.get(s),
    }
}

pub(crate) fn toggle_set(s: &mut Settings, k: ToggleKey, v: bool) {
    match k {
        ToggleKey::AdsNotice => s.ads_notice = v,
        ToggleKey::ResumeVods => s.resume_vods = v,
        ToggleKey::Pip => s.pip_enabled = v,
        ToggleKey::TitlesUnder => s.titles_under = v,
        ToggleKey::BlackBackground => s.black_background = v,
        ToggleKey::ClockOnPages => s.clock_on_pages = v,
        ToggleKey::LeftSidebar => s.left_opens_sidebar = v,
        ToggleKey::FavoritesOnlyLive => s.favorites_only_live = v,
        ToggleKey::ChatEnabled => s.chat_enabled = v,
        ToggleKey::ChatTimestamps => s.chat_timestamps = v,
        ToggleKey::ChatBadges => s.chat_badges = v,
        ToggleKey::ChatEmotes => s.chat_emotes = v,
        ToggleKey::ChatDeletedGrey => s.chat_deleted_grey = v,
        ToggleKey::ChatHideModerated => s.chat_hide_moderated = v,
        ToggleKey::RaidFollow => s.raid_follow = v,
        ToggleKey::PreviewOnFocus => s.preview_on_focus = v,
        ToggleKey::PreviewAudio => s.preview_audio = v,
        ToggleKey::NotifyFollowed => s.notify_followed = v,
        ToggleKey::HomeFollowed => s.home_followed = v,
        ToggleKey::HomeLive => s.home_live = v,
        ToggleKey::HomeCategories => s.home_categories = v,
        ToggleKey::HomeContinue => s.home_continue = v,
        ToggleKey::ChannelSwitch => s.channel_switch = v,
        ToggleKey::Sidebar(slot) => slot.set(s, v),
    }
}

fn cycle<T: Copy + PartialEq>(list: &[T], cur: T, dir: i32) -> T {
    let i = list.iter().position(|x| *x == cur).unwrap_or(0) as i32;
    list[((i + dir).rem_euclid(list.len() as i32)) as usize]
}

pub(crate) fn choice_value(s: &Settings, k: ChoiceKey) -> String {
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
        ChoiceKey::ChatTop => crate::i18n::tr(if s.chat_top { "Top" } else { "Bottom" }).to_string(),
        ChoiceKey::ChatSize => crate::i18n::tr(["Small", "Medium", "Large"][s.chat_size.min(2) as usize]).to_string(),
        ChoiceKey::ChatHeight => match s.chat_height.min(3) {
            0 => crate::i18n::tr("Full").to_string(),
            n => format!("{} %", [100, 75, 55, 40][n as usize]),
        },
        ChoiceKey::ChatWidthPct => format!("{} %", s.chat_width_pct),
        ChoiceKey::ChatHeightPct => format!("{} %", s.chat_height_pct),
        ChoiceKey::ChatFontSize => crate::i18n::tr(["Small", "Medium", "Large", "Extra large"][s.chat_font_size.min(3) as usize]).to_string(),
        ChoiceKey::ChatEmoteSize => crate::i18n::tr(["Small", "Medium", "Large"][s.chat_emote_size.min(2) as usize]).to_string(),
        ChoiceKey::ChatBg => crate::i18n::tr(crate::settings::chat_bg_title(&s.chat_bg)).to_string(),
        ChoiceKey::ChatOpacity => format!("{}%", s.chat_opacity),
        ChoiceKey::ChatOverlay => {
            if s.chat_ticker {
                crate::i18n::tr("Single line at the bottom").to_string()
            } else {
                crate::i18n::tr(if s.chat_overlay { "Over the video" } else { "Beside the video" }).to_string()
            }
        }
        ChoiceKey::PipCorner => crate::i18n::tr(["Bottom right", "Bottom left", "Top right", "Top left"][s.pip_corner.min(3) as usize]).to_string(),
        ChoiceKey::PipSize => crate::i18n::tr(["Small", "Medium", "Large"][s.pip_size.min(2) as usize]).to_string(),
        ChoiceKey::ColorRed => crate::settings::remote_action_title(&s.color_red).to_string(),
        ChoiceKey::ColorGreen => crate::settings::remote_action_title(&s.color_green).to_string(),
        ChoiceKey::ColorYellow => crate::settings::remote_action_title(&s.color_yellow).to_string(),
        ChoiceKey::ColorBlue => crate::settings::remote_action_title(&s.color_blue).to_string(),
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

/// Changes a choice by `dir` (+1 forward, -1 backward). Size sliders move one point at a time.
pub(crate) fn choice_step(s: &mut Settings, k: ChoiceKey, dir: i32) {
    let d = if dir >= 0 { 1 } else { -1 };
    match k {
        ChoiceKey::QualityCap => s.quality_cap = cycle(&QUALITY_CAPS, s.quality_cap, d),
        ChoiceKey::Language => {
            let codes: Vec<&str> = crate::i18n::LANGUAGES.iter().map(|(c, _)| *c).collect();
            let cur = s.language.as_str();
            let next = cycle(&codes, cur, d);
            s.language = next.to_string();
        }
        ChoiceKey::Accent => {
            let cur = ACCENTS.iter().position(|a| *a == s.accent).unwrap_or(0) as i32;
            let i = (cur + d).rem_euclid(ACCENTS.len() as i32) as usize;
            s.accent = ACCENTS[i].to_string();
        }
        ChoiceKey::CardColumns => s.card_columns = cycle(&COLUMNS, s.card_columns, d),
        ChoiceKey::StartPage => {
            let i = START_PAGES.iter().position(|p| *p == s.start_page).unwrap_or(0) as i32;
            s.start_page = START_PAGES[((i + d).rem_euclid(START_PAGES.len() as i32)) as usize].to_string();
        }
        ChoiceKey::ChatRight => s.chat_right = !s.chat_right,
        ChoiceKey::ChatTop => s.chat_top = !s.chat_top,
        ChoiceKey::ChatSize => s.chat_size = ((s.chat_size as i32 + d).rem_euclid(3)) as u8,
        ChoiceKey::ChatHeight => s.chat_height = ((s.chat_height as i32 + d).rem_euclid(4)) as u8,
        ChoiceKey::ChatWidthPct => {
            let next = s.chat_width_pct as i32 + d;
            s.chat_width_pct = next.clamp(15, 50) as u8;
        }
        ChoiceKey::ChatHeightPct => {
            let next = s.chat_height_pct as i32 + d * 2;
            s.chat_height_pct = next.clamp(35, 100) as u8;
        }
        ChoiceKey::ChatFontSize => s.chat_font_size = ((s.chat_font_size as i32 + d).rem_euclid(4)) as u8,
        ChoiceKey::ChatEmoteSize => s.chat_emote_size = ((s.chat_emote_size as i32 + d).rem_euclid(3)) as u8,
        ChoiceKey::ChatBg => {
            let cur = CHAT_BACKGROUNDS.iter().position(|b| *b == s.chat_bg).unwrap_or(0) as i32;
            s.chat_bg = CHAT_BACKGROUNDS[((cur + d).rem_euclid(CHAT_BACKGROUNDS.len() as i32)) as usize].to_string();
        }
        ChoiceKey::ChatOpacity => s.chat_opacity = cycle(&OPACITIES, s.chat_opacity, d),
        ChoiceKey::ChatOverlay => {
            // 0 over -> 1 beside -> 2 ticker, and backwards.
            let cur = if s.chat_ticker { 2 } else if s.chat_overlay { 0 } else { 1 };
            let nxt = (cur + d).rem_euclid(3);
            s.chat_overlay = nxt != 1;
            s.chat_ticker = nxt == 2;
        }
        ChoiceKey::PipCorner => s.pip_corner = ((s.pip_corner as i32 + d).rem_euclid(4)) as u8,
        ChoiceKey::PipSize => s.pip_size = ((s.pip_size as i32 + d).rem_euclid(3)) as u8,
        ChoiceKey::ColorRed => s.color_red = cycle(&crate::settings::REMOTE_ACTIONS, s.color_red.as_str(), d).to_string(),
        ChoiceKey::ColorGreen => s.color_green = cycle(&crate::settings::REMOTE_ACTIONS, s.color_green.as_str(), d).to_string(),
        ChoiceKey::ColorYellow => s.color_yellow = cycle(&crate::settings::REMOTE_ACTIONS, s.color_yellow.as_str(), d).to_string(),
        ChoiceKey::ColorBlue => s.color_blue = cycle(&crate::settings::REMOTE_ACTIONS, s.color_blue.as_str(), d).to_string(),
    }
}

pub(crate) fn choice_cycle(s: &mut Settings, k: ChoiceKey) {
    choice_step(s, k, 1);
}

pub(crate) fn rows_for(page: SettingsPage, cx: &Cx<'_, TwHost>) -> Vec<Opt> {
    use ChoiceKey as C;
    use InfoKey as I;
    use ToggleKey as T;
    match page {
        SettingsPage::Playback => vec![
            Opt::Choice("Quality", C::QualityCap),
            Opt::Toggle("Ads skipped notice", T::AdsNotice),
            Opt::Toggle("Resume past broadcasts", T::ResumeVods),
            Opt::Toggle("Picture-in-picture while browsing", T::Pip),
            Opt::Choice("Picture-in-picture corner", C::PipCorner),
            Opt::Choice("Picture-in-picture size", C::PipSize),
            Opt::Toggle("Autoplay previews", T::PreviewOnFocus),
            Opt::Toggle("Preview audio", T::PreviewAudio),
            Opt::Toggle("Followed live notifications", T::NotifyFollowed),
            Opt::Toggle("Switch channel with Left / Right", T::ChannelSwitch),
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
            Opt::Toggle("Home: followed live", T::HomeFollowed),
            Opt::Toggle("Home: live channels", T::HomeLive),
            Opt::Toggle("Home: top categories", T::HomeCategories),
            Opt::Toggle("Home: continue watching", T::HomeContinue),
        ],
        SettingsPage::Remote => vec![
            Opt::Choice("Red button", C::ColorRed),
            Opt::Choice("Green button", C::ColorGreen),
            Opt::Choice("Yellow button", C::ColorYellow),
            Opt::Choice("Blue button", C::ColorBlue),
        ],
        SettingsPage::Sidebar => SIDEBAR_SLOTS
            .iter()
            .map(|slot| Opt::Toggle(slot.label(), T::Sidebar(*slot)))
            .collect(),
        SettingsPage::Chat => vec![
            Opt::Toggle("Show chat by default", T::ChatEnabled),
            Opt::Choice("Chat layout", C::ChatOverlay),
            Opt::Choice("Chat position", C::ChatRight),
            Opt::Choice("Chat vertical position", C::ChatTop),
            Opt::Choice("Chat width", C::ChatWidthPct),
            Opt::Choice("Chat panel height", C::ChatHeightPct),
            Opt::Choice("Chat font size", C::ChatFontSize),
            Opt::Choice("Emote size", C::ChatEmoteSize),
            Opt::Choice("Chat background", C::ChatBg),
            Opt::Choice("Chat background opacity", C::ChatOpacity),
            Opt::Toggle("Timestamps in chat", T::ChatTimestamps),
            Opt::Toggle("Badges in chat", T::ChatBadges),
            Opt::Toggle("Emotes in chat", T::ChatEmotes),
            Opt::Toggle("Grey deleted messages", T::ChatDeletedGrey),
            Opt::Toggle("Hide moderator messages", T::ChatHideModerated),
            Opt::Toggle("Follow raids", T::RaidFollow),
        ],
        SettingsPage::Account => {
            if cx.views.store.signed_in {
                vec![Opt::Info("Account", I::AccountName), Opt::Action("Sign out", ActionKey::SignOut)]
            } else {
                vec![Opt::Action("Sign in to Twitch", ActionKey::SignIn)]
            }
        }
        SettingsPage::About => {
            let mut v = vec![
                Opt::Info("Version", I::Version),
                Opt::Info("Update", I::Update),
                Opt::Action("Check for updates", ActionKey::CheckUpdate),
            ];
            if crate::update::found() {
                v.push(Opt::Action("Install the update (closes the app)", ActionKey::InstallUpdate));
            }
            v.push(Opt::Action("Clear search history", ActionKey::ClearSearches));
            v.push(Opt::Action("Clear watch history", ActionKey::ClearHistory));
            v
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

    fn right_geom(page: SettingsPage, n: usize) -> (f32, f32, f32, f32) {
        let row_h = if n > 12 { ((1000.0 - RIGHT_TOP) / n as f32).clamp(38.0, RIGHT_ROW_H) } else { RIGHT_ROW_H };
        if page == SettingsPage::Chat {
            (CHAT_X, RIGHT_TOP, CHAT_W, row_h)
        } else {
            (RIGHT_X, RIGHT_TOP, RIGHT_W, row_h)
        }
    }

    fn right_rect(page: SettingsPage, i: usize, n: usize) -> Rect {
        let (x, top, w, row_h) = Self::right_geom(page, n);
        Rect::new(x, top + i as f32 * row_h, w, row_h - 6.0)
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
                ActionKey::CheckUpdate => crate::update::check_now(),
                ActionKey::InstallUpdate => crate::update::install(),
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

enum PreviewTok {
    Text(String, [f32; 4], bool, i32),
    Badge([f32; 4]),
    Emote,
}

#[allow(clippy::too_many_arguments)]
fn draw_preview_msg(
    p: plx_ui::Painter,
    m: &dyn plx_machine::machine::Measure,
    s: &Settings,
    area: Rect,
    y: &mut f32,
    name: &str,
    color: [f32; 4],
    text: &str,
    badge: Option<[f32; 4]>,
    emote: bool,
) {
    let mut toks = Vec::new();
    if s.chat_timestamps {
        toks.push(PreviewTok::Text("14:32 ".into(), [1.0, 1.0, 1.0, 0.42], false, 11));
    }
    if s.chat_badges {
        if let Some(c) = badge {
            toks.push(PreviewTok::Badge(c));
        }
    }
    toks.push(PreviewTok::Text(format!("{name}: "), color, true, 14));
    for w in text.split_whitespace() {
        toks.push(PreviewTok::Text(format!("{w} "), [0.94, 0.94, 0.96, 0.96], false, 14));
    }
    if emote {
        if s.chat_emotes {
            toks.push(PreviewTok::Emote);
        } else {
            toks.push(PreviewTok::Text("Kappa ".into(), [0.94, 0.94, 0.96, 0.96], false, 14));
        }
    }
    // Split any text token wider than the preview panel at character boundaries, so a
    // long unbroken word wraps inside the preview instead of running off its edge.
    if area.w > 0.0 {
        let mut expanded: Vec<PreviewTok> = Vec::new();
        for tok in toks {
            match tok {
                PreviewTok::Text(t, col, bold, size) => {
                    let mut rest = t.as_str();
                    while ui::text_width(m, rest, size, bold) > area.w {
                        let mut n = ui::fit_prefix(m, rest, area.w, size, bold);
                        if n == 0 {
                            n = rest.chars().next().map_or(rest.len(), |c| c.len_utf8());
                        }
                        expanded.push(PreviewTok::Text(rest[..n].to_string(), col, bold, size));
                        rest = &rest[n..];
                    }
                    if !rest.is_empty() {
                        expanded.push(PreviewTok::Text(rest.to_string(), col, bold, size));
                    }
                }
                other => expanded.push(other),
            }
        }
        toks = expanded;
    }
    let line_h = 17.0;
    if *y + line_h > area.y + area.h {
        return;
    }
    let mut x = area.x;
    for tok in toks {
        let w = match &tok {
            PreviewTok::Text(t, _, bold, size) => ui::text_width(m, t, *size, *bold),
            PreviewTok::Badge(_) => 13.0,
            PreviewTok::Emote => 16.0,
        };
        if x + w > area.x + area.w && x > area.x {
            x = area.x;
            *y += line_h;
            if *y + line_h > area.y + area.h {
                break;
            }
        }
        match tok {
            PreviewTok::Text(t, col, bold, size) => {
                ui::text_raw(p, &t, x, *y, size, col, ui::ALIGN_LEFT, bold);
            }
            PreviewTok::Badge(col) => {
                ui::fill(p, Rect::new(x, *y + 2.0, 11.0, 11.0), 3.0, col);
            }
            PreviewTok::Emote => {
                let r = Rect::new(x, *y + 1.0, 14.0, 14.0);
                ui::fill(p, r, 4.0, [1.0, 0.62, 0.18, 1.0]);
                ui::text_raw(p, ":D", x + 1.0, *y, 10, ui::WHITE, ui::ALIGN_LEFT, true);
            }
        }
        x += w;
    }
    *y += line_h;
}

fn preview_video(p: plx_ui::Painter, video: Rect, rad: f32) {
    ui::fill(p, video, rad, [0.105, 0.155, 0.255, 1.0]);
    if video.w > 80.0 && video.h > 50.0 {
        let sun = (video.h * 0.22).min(58.0);
        ui::fill(p, Rect::new(video.x + video.w * 0.40, video.y + video.h * 0.16, sun, sun), sun / 2.0, [1.0, 0.78, 0.36, 0.90]);
        ui::fill(p, Rect::new(video.x, video.y + video.h * 0.64, video.w, video.h * 0.36), 0.0, [0.05, 0.105, 0.13, 0.95]);
        ui::fill(
            p,
            Rect::new(video.x + video.w * 0.08, video.y + video.h * 0.48, video.w * 0.36, video.h * 0.30),
            10.0,
            [0.15, 0.24, 0.35, 0.95],
        );
        ui::fill(
            p,
            Rect::new(video.x + video.w * 0.46, video.y + video.h * 0.54, video.w * 0.30, video.h * 0.24),
            10.0,
            [0.20, 0.30, 0.40, 0.95],
        );
    }
    ui::text_raw(p, "video", video.x + video.w / 2.0, video.y + video.h / 2.0 - 10.0, 16, [1.0, 1.0, 1.0, 0.28], ui::ALIGN_CENTER, false);
}

fn preview_ticker_line(p: plx_ui::Painter, m: &dyn plx_machine::machine::Measure, s: &Settings, bar: Rect, size: i32) {
    let ty = bar.y + (bar.h - size as f32 * 1.3) / 2.0;
    let right = bar.x + bar.w - 12.0;
    let mut x = bar.x + 12.0;
    let mut toks: Vec<(String, [f32; 4], bool)> = Vec::new();
    if s.chat_timestamps {
        toks.push(("14:32 ".into(), [1.0, 1.0, 1.0, 0.42], false));
    }
    if s.chat_badges {
        toks.push(("\u{25CF} ".into(), [0.25, 0.85, 0.45, 1.0], false));
    }
    toks.push(("ModUser: ".into(), [0.55, 0.95, 1.0, 1.0], true));
    toks.push((format!("{}  \u{2022}  ", crate::i18n::tr("Nice stream!")), [0.94, 0.94, 0.96, 0.96], false));
    toks.push(("Viewer: ".into(), [0.78, 0.65, 1.0, 1.0], true));
    toks.push(("hello ".into(), [0.94, 0.94, 0.96, 0.96], false));
    if s.chat_emotes {
        toks.push(("\u{2605} ".into(), [1.0, 0.62, 0.18, 1.0], true));
    } else {
        toks.push(("Kappa ".into(), [0.94, 0.94, 0.96, 0.96], false));
    }
    toks.push(("  \u{2022}  ".into(), [1.0, 1.0, 1.0, 0.40], false));
    toks.push(("Chatter: ".into(), [1.0, 0.64, 0.52, 1.0], true));
    toks.push((crate::i18n::tr("This is how chat looks.").into(), [0.94, 0.94, 0.96, 0.96], false));
    for (t, col, bold) in toks {
        let w = ui::text_width(m, &t, size, bold);
        if x + w > right {
            let room = (right - x).max(0.0);
            if room > 12.0 {
                ui::text_cut(p, m, &t, x, ty, room, size, col, ui::ALIGN_LEFT, bold);
            }
            break;
        }
        ui::text_raw(p, &t, x, ty, size, col, ui::ALIGN_LEFT, bold);
        x += w;
    }
}

/// A live miniature of the player's chat panel in Settings: the chosen layout, side, vertical
/// anchor, size, height, background and opacity are drawn with sample messages so every change
/// is visible at once.
fn draw_chat_preview(p: plx_ui::Painter, m: &dyn plx_machine::machine::Measure, s: &Settings, canvas: Rect) {
    ui::text(p, "Live preview", canvas.x, canvas.y - 44.0, 28, ui::WHITE, ui::ALIGN_LEFT, true);
    let size_label = crate::i18n::tr(["Small", "Medium", "Large", "Extra large"][s.chat_font_size.min(3) as usize]);
    let summary = if s.chat_ticker {
        let layout = crate::i18n::tr("Single line at the bottom");
        format!("{layout}  \u{00B7}  {size_label}")
    } else {
        let layout = crate::i18n::tr(if s.chat_overlay { "Over the video" } else { "Beside the video" });
        let side = crate::i18n::tr(if s.chat_right { "Right" } else { "Left" });
        let vert = crate::i18n::tr(if s.chat_top { "Top" } else { "Bottom" });
        format!("{layout}  \u{00B7}  {side}  \u{00B7}  {vert}  \u{00B7}  {size_label}")
    };
    if s.chat_ticker {
        ui::fill(p, canvas, 16.0, [0.055, 0.08, 0.14, 1.0]);
        preview_video(p, canvas, 16.0);
        let bh = (canvas.h * 0.105).clamp(28.0, 42.0);
        let bar = Rect::new(canvas.x, canvas.y + canvas.h - bh, canvas.w, bh);
        let bg = crate::player::chat_bg(s);
        let a = (s.chat_opacity as f32 / 100.0 * 0.85).clamp(0.20, 0.94);
        ui::fill(p, bar, 0.0, [bg[0], bg[1], bg[2], a]);
        ui::fill(p, Rect::new(bar.x, bar.y, bar.w, 1.0), 0.0, [1.0, 1.0, 1.0, 0.18]);
        let font = [11, 13, 15, 17][s.chat_font_size.min(3) as usize];
        preview_ticker_line(p, m, s, bar, font);
        p.rring(canvas, 16.0, 1.5, [1.0, 1.0, 1.0, 0.16]);
        ui::text_cut(p, m, &summary, canvas.x + canvas.w / 2.0, canvas.y + canvas.h + 18.0, canvas.w, 21, ui::DIM, ui::ALIGN_CENTER, false);
        let hint = crate::i18n::tr("Changes are shown live.");
        ui::text_cut(p, m, hint, canvas.x + canvas.w / 2.0, canvas.y + canvas.h + 50.0, canvas.w, 20, ui::FAINT, ui::ALIGN_CENTER, false);
        return;
    }
    let pw = (crate::player::chat_width(s) * 0.40).round();
    let ph = (canvas.h * s.chat_panel_height()).round().clamp(140.0, canvas.h);
    let px = if s.chat_right { canvas.x + canvas.w - pw } else { canvas.x };
    let py = if s.chat_top { canvas.y } else { canvas.y + canvas.h - ph };
    let panel = Rect::new(px, py, pw, ph);

    let outer = if s.chat_overlay { [0.055, 0.08, 0.14, 1.0] } else { [0.03, 0.032, 0.042, 1.0] };
    ui::fill(p, canvas, 16.0, outer);
    let video = if s.chat_overlay {
        canvas
    } else {
        let vw = canvas.w - pw;
        let vh = (vw * 9.0 / 16.0).round();
        Rect::new(if s.chat_right { canvas.x } else { canvas.x + pw }, canvas.y + (canvas.h - vh) / 2.0, vw, vh)
    };
    preview_video(p, video, if s.chat_overlay { 16.0 } else { 6.0 });

    let a = if s.chat_overlay { (s.chat_opacity as f32 / 100.0 * 0.80).clamp(0.15, 0.92) } else { 1.0 };
    let bg = crate::player::chat_bg(s);
    let rad = if ph >= canvas.h - 1.0 { 0.0 } else { 12.0 };
    ui::fill(p, panel, rad, [bg[0], bg[1], bg[2], a]);
    p.rring(panel, rad, 1.2, [1.0, 1.0, 1.0, 0.16]);
    ui::text_raw(p, "Chat", panel.x + 10.0, panel.y + 8.0, 19, ui::WHITE, ui::ALIGN_LEFT, true);
    let st = crate::i18n::tr("Connected");
    ui::text_raw(p, st, panel.x + panel.w - 10.0, panel.y + 11.0, 12, [1.0, 1.0, 1.0, 0.48], ui::ALIGN_RIGHT, false);
    ui::fill(p, Rect::new(panel.x + 8.0, panel.y + 34.0, panel.w - 16.0, 1.0), 0.0, [1.0, 1.0, 1.0, 0.14]);

    let input = Rect::new(panel.x + 8.0, panel.y + panel.h - 36.0, panel.w - 16.0, 28.0);
    ui::fill(p, input, 10.0, [1.0, 1.0, 1.0, 0.10]);
    let acc = ui::accent();
    if input.w > 110.0 {
        let sd = (input.h - 8.0).min(20.0);
        let sr = Rect::new(input.x + input.w - 6.0 - sd, input.y + (input.h - sd) / 2.0, sd, sd);
        ui::fill(p, sr, sd / 2.0, [acc[0], acc[1], acc[2], 0.95]);
        ui::icon::draw(p, ui::icon::Kind::Send, Rect::new(sr.x + 4.0, sr.y + 4.0, sd - 8.0, sd - 8.0), ui::WHITE, true);
    }
    let hint = crate::i18n::tr("Write a message…");
    let hint_size = if input.w < 150.0 { 10 } else { 13 };
    let hint_w = (input.w - 46.0).max(20.0);
    ui::text_cut(p, m, hint, input.x + 8.0, input.y + 6.0, hint_w, hint_size, [1.0, 1.0, 1.0, 0.46], ui::ALIGN_LEFT, false);

    let area = Rect::new(panel.x + 8.0, panel.y + 40.0, panel.w - 16.0, (input.y - 6.0) - (panel.y + 40.0));
    if area.h > 18.0 && area.w > 60.0 {
        let mut y = area.y;
        draw_preview_msg(
            p,
            m,
            s,
            area,
            &mut y,
            "ModUser",
            [0.55, 0.95, 1.0, 1.0],
            &crate::i18n::tr("Nice stream!"),
            Some([0.25, 0.85, 0.45, 1.0]),
            false,
        );
        draw_preview_msg(p, m, s, area, &mut y, "Viewer", [0.78, 0.65, 1.0, 1.0], "hello", None, true);
        draw_preview_msg(
            p,
            m,
            s,
            area,
            &mut y,
            "Chatter",
            [1.0, 0.64, 0.52, 1.0],
            &crate::i18n::tr("This is how chat looks."),
            Some([1.0, 0.55, 0.2, 1.0]),
            false,
        );
    }
    p.rring(canvas, 16.0, 1.5, [1.0, 1.0, 1.0, 0.16]);

    let layout = crate::i18n::tr(if s.chat_overlay { "Over the video" } else { "Beside the video" });
    let side = crate::i18n::tr(if s.chat_right { "Right" } else { "Left" });
    let vert = crate::i18n::tr(if s.chat_top { "Top" } else { "Bottom" });
    let size = crate::i18n::tr(["Small", "Medium", "Large", "Extra large"][s.chat_font_size.min(3) as usize]);
    let summary = format!("{layout}  \u{00B7}  {side}  \u{00B7}  {vert}  \u{00B7}  {size}");
    ui::text_cut(p, m, &summary, canvas.x + canvas.w / 2.0, canvas.y + canvas.h + 18.0, canvas.w, 21, ui::DIM, ui::ALIGN_CENTER, false);
    let hint = crate::i18n::tr("Changes are shown live.");
    ui::text_cut(p, m, hint, canvas.x + canvas.w / 2.0, canvas.y + canvas.h + 50.0, canvas.w, 20, ui::FAINT, ui::ALIGN_CENTER, false);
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
                extent: {
                    let (x, top, w, row_h) = Self::right_geom(self.page, n);
                    Rect::new(x, top, w, n as f32 * row_h)
                },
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
        let r = Self::right_rect(self.page, i, n);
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
        // Right pane: options. On the Live chat page the column is narrower so the live chat
        // preview beside it shows each change at once.
        let opts = rows_for(self.page, cx);
        let s = &cx.views.store.settings;
        let compact = self.page == SettingsPage::Chat;
        for (i, opt) in opts.iter().enumerate() {
            let r = Self::right_rect(self.page, i, opts.len());
            let elem = RIGHT_BASE + i as u32;
            let focused = cx.focus.current.is_some_and(|k| k.entry == self.entry && k.elem == elem);
            if focused {
                ui::fill(p, r, 12.0, ui::ROW_FOCUS);
            }
            let label_size = if compact { 24 } else if r.h < 52.0 { 22 } else { 28 };
            let ty = r.y + (r.h - label_size as f32 * 1.3) / 2.0;
            let ink = if focused { ui::WHITE } else { ui::DIM };
            let label = match opt {
                Opt::Toggle(l, _) | Opt::Choice(l, _) | Opt::Action(l, _) | Opt::Info(l, _) => *l,
            };
            let label_draw = if label == "Quality" { "Quality ceiling" } else { label };
            let label_room = if compact { r.w - 30.0 - 250.0 } else { 560.0 };
            ui::text_cut(p, m, crate::i18n::tr(label_draw), r.x + if compact { 20.0 } else { 26.0 }, ty, label_room, label_size, ink, ui::ALIGN_LEFT, focused);
            match opt {
                Opt::Toggle(_, k) => {
                    let on = toggle_get(s, *k);
                    let sw = if compact {
                        Rect::new(r.x + r.w - 22.0 - 52.0, r.y + (r.h - 28.0) / 2.0, 52.0, 28.0)
                    } else {
                        Rect::new(r.x + r.w - 26.0 - 64.0, r.y + (r.h - 34.0) / 2.0, 64.0, 34.0)
                    };
                    ui::fill(p, sw, sw.h / 2.0, if on { ui::accent() } else { [1.0, 1.0, 1.0, 0.20] });
                    let kd = sw.h - 8.0;
                    let kx = if on { sw.x + sw.w - 4.0 - kd } else { sw.x + 4.0 };
                    ui::fill(p, Rect::new(kx, sw.y + 4.0, kd, kd), kd / 2.0, if on { ui::WHITE } else { [0.85, 0.85, 0.88, 1.0] });
                }
                Opt::Choice(_, k) => {
                    let v = choice_value(s, *k);
                    if compact {
                        ui::text_cut(
                            p,
                            m,
                            &v,
                            r.x + r.w - 38.0,
                            ty + 2.0,
                            220.0,
                            19,
                            if focused { ui::WHITE } else { ui::DIM },
                            ui::ALIGN_RIGHT,
                            false,
                        );
                        ui::text_raw(p, "\u{203A}", r.x + r.w - 24.0, ty - 1.0, 26, ui::FAINT, ui::ALIGN_LEFT, false);
                    } else {
                        ui::text_cut(p, m, &v, r.x + r.w - 58.0, ty, 420.0, 26, if focused { ui::WHITE } else { ui::DIM }, ui::ALIGN_RIGHT, false);
                        ui::text_raw(p, "\u{203A}", r.x + r.w - 34.0, ty - 2.0, 32, ui::FAINT, ui::ALIGN_LEFT, false);
                    }
                }
                Opt::Action(..) => {
                    ui::text_raw(p, "\u{203A}", r.x + r.w - 34.0, ty - 2.0, 32, ui::FAINT, ui::ALIGN_LEFT, false);
                }
                Opt::Info(_, k) => {
                    let v = match k {
                        InfoKey::AccountName => cx.views.store.account.clone().unwrap_or_default(),
                        InfoKey::Version => format!("twitchnative {}", env!("CARGO_PKG_VERSION")),
                        InfoKey::Update => crate::update::status_text(),
                    };
                    ui::text_cut(p, m, &v, r.x + r.w - 26.0, ty + 1.0, 430.0, 25, ui::FAINT, ui::ALIGN_RIGHT, false);
                }
            }
            ui::stop(f, FocusKey { entry: self.entry, elem }, r, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        }
        if compact {
            draw_chat_preview(p, m, s, CHAT_PREVIEW);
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
