//! Option menus presented over a page or the player: player options, quality list, card context
//! menu, account and confirmations. A panel slides in on the right; BACK dismisses it.

use super::common;
use crate::host::{AppFx, Arg, MenuKind, SettingsPage, TwHost};
use crate::store::{Favorite, FeedKey, PlayKind, Section, Target};
use crate::ui::{self, Row, VList};
use plx_machine::machine::{
    Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent,
};
use plx_ui::frame::Budget;
use plx_ui::screen::{At, AxisMask, Dir, DrawFrame, EdgeRule, ElemKind, Focusable, GroupKind, GroupSpec, Placed, RenderStrategy, Screen, Seat, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const G: GroupId = GroupId(1);
const BASE: u32 = 0x5000_0000;
const PANEL: Rect = Rect::new(1280.0, 0.0, 640.0, 1080.0);

struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

#[derive(Clone)]
enum Act {
    None,
    Dismiss,
    OpenMenu(MenuKind),
    Quality(Option<u32>),
    Chat(bool),
    TogglePauseChat,
    WriteChat,
    OpenChatOptions,
    TogglePip,
    CyclePipCorner,
    CyclePipSize,
    SaveLivePosition,
    CycleSpeed,
    CycleSleep,
    ReloadPlay,
    ToggleFavorite(Favorite),
    OpenChannel(String),
    Share(String, String),
    RemoveHistory { kind: String, id: String },
    SignIn,
    ConfirmSignOut,
    SignOut,
    ConfirmClearHistory,
    DoClearHistory,
    OpenSettings(SettingsPage),
}

struct MRow {
    row: Row,
    act: Act,
}

fn row(label: impl Into<String>, act: Act) -> MRow {
    MRow { row: Row::new(label), act }
}

fn row_val(label: impl Into<String>, value: impl Into<String>, act: Act) -> MRow {
    MRow { row: Row::new(label).value(value), act }
}

fn row_raw(label: String, value: Option<String>, act: Act) -> MRow {
    let mut r = Row::new(label).raw();
    if let Some(v) = value {
        r = r.value(v);
    }
    MRow { row: r, act }
}

fn target_channel(t: &Target) -> Option<(String, String, String)> {
    // (login, display, avatar url if known)
    match t {
        Target::Live { login, channel_name, .. } => Some((login.clone(), channel_name.clone(), String::new())),
        Target::Vod { channel, channel_name, .. } | Target::Clip { channel, channel_name, .. } => {
            Some((channel.clone(), channel_name.clone(), String::new()))
        }
        Target::Channel { login, display } => Some((login.clone(), display.clone(), String::new())),
        Target::Category { .. } => None,
    }
}

fn target_url(t: &Target) -> Option<String> {
    match t {
        Target::Live { login, .. } | Target::Channel { login, .. } => Some(format!("https://www.twitch.tv/{login}")),
        Target::Vod { id, .. } => Some(format!("https://www.twitch.tv/videos/{id}")),
        Target::Clip { slug, .. } => Some(format!("https://clips.twitch.tv/{slug}")),
        Target::Category { name, .. } => Some(format!("https://www.twitch.tv/directory/game/{}", name.replace(' ', "%20"))),
    }
}

fn is_history_key(key: &FeedKey) -> bool {
    key == &FeedKey::Section(Section::History)
}

fn card_history_id(t: &Target) -> Option<(String, String)> {
    match t {
        Target::Live { login, .. } => Some(("live".into(), login.clone())),
        Target::Vod { id, .. } => Some(("vod".into(), id.clone())),
        Target::Clip { slug, .. } => Some(("clip".into(), slug.clone())),
        _ => None,
    }
}

fn sleep_value(store: &crate::store::Store, now_ms: u32) -> String {
    match store.sleep_until {
        None => crate::i18n::tr("No timer").to_string(),
        Some(until) => {
            let mins = (until.wrapping_sub(now_ms) as i64 / 60_000).max(1);
            format!("{mins} min")
        }
    }
}

fn sleep_cycle(store: &crate::store::Store, now_ms: u32) -> u32 {
    let rem = store.sleep_until.map(|u| (u.wrapping_sub(now_ms) as i64 / 60_000).max(1));
    match rem {
        None => 30,
        Some(m) if m <= 31 => 60,
        Some(m) if m <= 61 => 90,
        _ => 0,
    }
}

pub struct MenuScreen {
    entry: EntryId,
    kind: MenuKind,
    list: VList,
    state: State,
}

impl MenuScreen {
    pub fn new(entry: EntryId, kind: MenuKind) -> Self {
        let state = format!("menu:{kind:?}");
        MenuScreen {
            entry,
            kind: kind.clone(),
            list: VList { entry, group: G, base: BASE, rect: Rect::new(1312.0, 126.0, 576.0, 900.0), row_h: 68.0, text_size: 30 },
            state: State(state),
        }
    }

    fn title(&self, cx: &Cx<'_, TwHost>) -> String {
        match &self.kind {
            MenuKind::PlayerOptions => crate::i18n::tr("Player options").to_string(),
            MenuKind::Quality => crate::i18n::tr("Quality").to_string(),
            MenuKind::Card(key, elem) => cx
                .views
                .store
                .card(key, *elem)
                .map(|c| c.title.clone())
                .unwrap_or_else(|| crate::i18n::tr("Options").to_string()),
            MenuKind::Channel(_) => crate::i18n::tr("Channel").to_string(),
            MenuKind::Account => crate::i18n::tr("Account").to_string(),
            MenuKind::ConfirmSignOut => crate::i18n::tr("Sign out?").to_string(),
            MenuKind::ConfirmClearHistory => crate::i18n::tr("Clear watch history").to_string(),
        }
    }

    fn rows(&self, cx: &Cx<'_, TwHost>) -> Vec<MRow> {
        let s = &cx.views.store.settings;
        let pv = cx.views.player;
        match &self.kind {
            MenuKind::PlayerOptions => {
                let mut v = Vec::new();
                v.push(row_val("Quality", pv.quality.clone(), Act::OpenMenu(MenuKind::Quality)));
                if pv.chat_available {
                    v.push(row_val("Chat", crate::i18n::tr(if cx.views.store.chat.open { "On" } else { "Off" }), Act::Chat(!cx.views.store.chat.open)));
                    v.push(row_val("Pause chat", crate::i18n::tr(if cx.views.store.chat.paused { "On" } else { "Off" }), Act::TogglePauseChat));
                    v.push(row("Chat settings", Act::OpenChatOptions));
                }
                if pv.chat_available && pv.live && cx.views.store.chat.open && cx.views.store.signed_in {
                    v.push(row("Write in chat…", Act::WriteChat));
                }
                if pv.live {
                    v.push(row("Save position for the VOD", Act::SaveLivePosition));
                } else if pv.target.is_some() {
                    let sp = if (pv.speed - pv.speed.round()).abs() < 0.01 { format!("{}x", pv.speed.round() as i32) } else { format!("{}x", pv.speed) };
                    v.push(row_val("Playback speed", sp, Act::CycleSpeed));
                }
                v.push(row_val("Sleep timer", sleep_value(cx.views.store, cx.views.now_ms), Act::CycleSleep));
                v.push(row("Reload", Act::ReloadPlay));
                v.push(row_val(
                    "Picture-in-picture while browsing",
                    crate::i18n::tr(if s.pip_enabled { "On" } else { "Off" }),
                    Act::TogglePip,
                ));
                v.push(row_val(
                    "Picture-in-picture corner",
                    crate::i18n::tr(["Bottom right", "Bottom left", "Top right", "Top left"][s.pip_corner.min(3) as usize]),
                    Act::CyclePipCorner,
                ));
                v.push(row_val(
                    "Picture-in-picture size",
                    crate::i18n::tr(["Small", "Medium", "Large"][s.pip_size.min(2) as usize]),
                    Act::CyclePipSize,
                ));
                if let Some(t) = &pv.target {
                    if t.kind == PlayKind::Live {
                        v.push(row_val("Category", if pv.game.is_empty() { "\u{2014}".into() } else { pv.game.clone() }, Act::None));
                    }
                }
                v
            }
            MenuKind::Quality => {
                let mut v = vec![row_val("Auto", if pv.live { pv.quality.clone() } else { String::new() }, Act::Quality(None))];
                let mut seen = std::collections::HashSet::new();
                let mut sorted: Vec<(String, u32)> = pv.qualities.clone();
                sorted.sort_by(|a, b| b.1.cmp(&a.1));
                let mut lv = Vec::new();
                for (name, h) in sorted {
                    if h == 0 || !seen.insert(h) {
                        continue;
                    }
                    let mut r = row_val(crate::work::quality_label(&name), format!("{h}p"), Act::Quality(Some(h)));
                    if pv.quality_pick == Some(h) {
                        r.row = r.row.active(true);
                    }
                    lv.push(r);
                }
                // Place the current label as the value of Auto when playing a live variant.
                v[0].row.active = pv.quality_pick.is_none();
                v.extend(lv);
                v
            }
            MenuKind::Card(key, elem) => {
                let mut v = Vec::new();
                if let Some(card) = cx.views.store.card(key, *elem) {
                    if let Some((login, display, avatar)) = target_channel(&card.target) {
                        let avatar = if matches!(card.target, Target::Channel { .. }) { card.thumb.clone() } else { avatar };
                        let fav = Favorite { login: login.clone(), display, avatar };
                        let on = cx.views.store.is_favorite(&login);
                        v.push(row(if on { "Remove from Favorites" } else { "Add to Favorites" }, Act::ToggleFavorite(fav)));
                        if !matches!(card.target, Target::Channel { .. }) {
                            v.push(row("Open channel", Act::OpenChannel(login)));
                        }
                    }
                    if let Some(url) = target_url(&card.target) {
                        v.push(row("Share", Act::Share(url, card.title.clone())));
                    }
                    if is_history_key(key) {
                        if let Some((kind, id)) = card_history_id(&card.target) {
                            v.push(row("Remove from history", Act::RemoveHistory { kind, id }));
                        }
                    }
                }
                if v.is_empty() {
                    v.push(row("Close", Act::Dismiss));
                }
                v
            }
            MenuKind::Channel(_) => vec![row("Close", Act::Dismiss)],
            MenuKind::Account => {
                let mut v = Vec::new();
                if cx.views.store.signed_in {
                    let who = cx.views.store.account.clone().unwrap_or_default();
                    v.push(row_raw(crate::i18n::trf("Signed in as {}", &[&who]), None, Act::None));
                    v.push(row("Settings", Act::OpenSettings(SettingsPage::Account)));
                    v.push(row("Sign out", Act::ConfirmSignOut));
                } else {
                    v.push(row("Sign in to Twitch", Act::SignIn));
                    v.push(row("Settings", Act::OpenSettings(SettingsPage::Account)));
                }
                let _ = s;
                v
            }
            MenuKind::ConfirmSignOut => vec![row("Confirm", Act::SignOut), row("Cancel", Act::Dismiss)],
            MenuKind::ConfirmClearHistory => vec![row("Confirm", Act::DoClearHistory), row("Cancel", Act::Dismiss)],
        }
    }

    fn run(&mut self, act: Act, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        let dismiss = |fx: &mut Effects<'_, TwHost>, entry| fx.push(Fx::Nav(NavOp::Dismiss(entry)));
        match act {
            Act::None => {}
            Act::Dismiss => dismiss(fx, self.entry),
            Act::OpenMenu(k) => fx.push(Fx::Nav(NavOp::Replace(Arg::Menu(k)))),
            Act::Quality(q) => {
                fx.push(Fx::App(AppFx::SetQuality(q)));
                dismiss(fx, self.entry);
            }
            Act::Chat(on) => {
                if cx.views.store.chat.open != on {
                    fx.push(Fx::App(AppFx::ToggleChat));
                }
                dismiss(fx, self.entry);
            }
            Act::TogglePauseChat => {
                // Stay in the menu so the On/Off value updates in place.
                fx.push(Fx::App(AppFx::ToggleChatPause));
            }
            Act::WriteChat => {
                fx.push(Fx::Nav(NavOp::Replace(Arg::ChatInput)));
            }
            Act::OpenChatOptions => {
                dismiss(fx, self.entry);
                if !cx.views.store.chat.open {
                    fx.push(Fx::App(AppFx::ToggleChat));
                }
                fx.push(Fx::App(AppFx::SetChatOptions(true)));
            }
            Act::TogglePip => {
                let on = cx.views.store.settings.pip_enabled;
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut crate::settings::Settings| s.pip_enabled = !on))));
            }
            Act::CyclePipCorner => {
                let cur = cx.views.store.settings.pip_corner;
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut crate::settings::Settings| s.pip_corner = (cur + 1) % 4))));
            }
            Act::CyclePipSize => {
                let cur = cx.views.store.settings.pip_size;
                fx.push(Fx::App(AppFx::EditSettings(Box::new(move |s: &mut crate::settings::Settings| s.pip_size = (cur + 1) % 3))));
            }
            Act::SaveLivePosition => {
                fx.push(Fx::App(AppFx::SaveLiveBookmark));
                dismiss(fx, self.entry);
            }
            Act::CycleSpeed => {
                fx.push(Fx::App(AppFx::CycleSpeed));
            }
            Act::CycleSleep => {
                let next = sleep_cycle(cx.views.store, cx.views.now_ms);
                fx.push(Fx::App(AppFx::SetSleep(next)));
            }
            Act::ReloadPlay => {
                fx.push(Fx::App(AppFx::ReloadPlay));
                dismiss(fx, self.entry);
            }
            Act::ToggleFavorite(fav) => {
                if cx.views.store.is_favorite(&fav.login) {
                    fx.push(Fx::App(AppFx::RemoveFavorite(fav.login)));
                } else {
                    fx.push(Fx::App(AppFx::ToggleFavorite(fav)));
                }
                dismiss(fx, self.entry);
            }
            Act::OpenChannel(login) => {
                dismiss(fx, self.entry);
                fx.push(Fx::Nav(NavOp::Push(Arg::Feed(FeedKey::Channel(login)))));
            }
            Act::Share(url, title) => fx.push(Fx::Nav(NavOp::Replace(Arg::Share(url, title)))),
            Act::RemoveHistory { kind, id } => {
                fx.push(Fx::App(AppFx::RemoveHistory { kind, id }));
                dismiss(fx, self.entry);
            }
            Act::SignIn => {
                dismiss(fx, self.entry);
                fx.push(Fx::Nav(NavOp::Push(Arg::SignIn)));
            }
            Act::ConfirmSignOut => fx.push(Fx::Nav(NavOp::Replace(Arg::Menu(MenuKind::ConfirmSignOut)))),
            Act::SignOut => {
                fx.push(Fx::App(AppFx::SignOut));
                dismiss(fx, self.entry);
            }
            Act::ConfirmClearHistory => fx.push(Fx::Nav(NavOp::Replace(Arg::Menu(MenuKind::ConfirmClearHistory)))),
            Act::DoClearHistory => {
                fx.push(Fx::App(AppFx::ClearHistory));
                dismiss(fx, self.entry);
            }
            Act::OpenSettings(p) => {
                dismiss(fx, self.entry);
                fx.push(Fx::Nav(NavOp::Push(Arg::Settings(p))));
            }
        }
    }
}

impl Machine<TwHost> for MenuScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        match ev {
            ScreenEvent::Mount => {
                ui::MENUS_OPEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return Handled::Yes;
            }
            ScreenEvent::Unmount => {
                ui::MENUS_OPEN.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                return Handled::Yes;
            }
            ScreenEvent::Async(..) => {
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                return Handled::Yes;
            }
            _ => {}
        }
        let n = self.rows(cx).len();
        if let Some(a) = common::press_commit_as_activate(ev, cx, |e| self.list.index(e, n).is_some()) {
            return self.step(&a, cx, fx);
        }
        match ev {
            ScreenEvent::Activate(e) => {
                if let Some(i) = self.list.index(*e, n) {
                    let act = self.rows(cx)[i].act.clone();
                    self.run(act, cx, fx);
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Back, edge: Edge::Down, .. }, .. }) => {
                fx.push(Fx::Nav(NavOp::Dismiss(self.entry)));
                fx.invalidate(plx_machine::present::Provenance::Input);
                Handled::Yes
            }
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for MenuScreen {
    fn groups(&self, cx: &Cx<'_, TwHost>, out: &mut Vec<GroupSpec>) {
        let n = self.rows(cx).len();
        if n > 0 {
            out.push(self.list.spec_left_back(n));
        }
    }
    fn group_of(&self, key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        self.list.index(*key, usize::MAX).map(|_| G)
    }
    fn neighbour(&self, key: FocusKey<u32>, dir: Dir, cx: &Cx<'_, TwHost>) -> Step<u32> {
        self.list.neighbour(key, dir, self.rows(cx).len())
    }
    fn place(&self, key: &u32, cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        let n = self.rows(cx).len();
        self.list.place(*key, n, self.list.focused(cx, n))
    }
    fn reconcile(&self, want: FocusKey<u32>, cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        let n = self.rows(cx).len();
        if self.list.index(want.elem, n).is_some() || n == 0 {
            want
        } else {
            self.list.key(0)
        }
    }
    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        self.list.key(0)
    }
}

impl Screen<TwHost> for MenuScreen {
    fn name(&self) -> &'static str {
        "menu"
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
        // Scrim over the page, then the panel.
        ui::fill(p, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, [0.0, 0.0, 0.0, 0.36]);
        ui::fill(p, PANEL, 0.0, [0.075, 0.075, 0.095, 0.985]);
        ui::fill(p, Rect::new(PANEL.x, 0.0, 4.0, 1080.0), 0.0, ui::accent());
        let title = self.title(cx);
        ui::text_cut(p, f.measure, &title, PANEL.x + 36.0, 42.0, PANEL.w - 72.0, 40, ui::WHITE, ui::ALIGN_LEFT, true);
        ui::fill(p, Rect::new(PANEL.x + 36.0, 104.0, PANEL.w - 72.0, 2.0), 1.0, [1.0, 1.0, 1.0, 0.12]);
        let rows: Vec<MRow> = self.rows(cx);
        let n = rows.len();
        if n == 0 {
            ui::text(p, "Nothing here", PANEL.x + PANEL.w / 2.0, 300.0, 28, ui::FAINT, ui::ALIGN_CENTER, false);
            return;
        }
        let focus = self.list.focused(cx, n);
        let top = self.list.top_for(focus, n);
        let vis = self.list.rows_visible();
        for i in 0..n {
            let Some(placed) = self.list.place(self.list.elem(i), n, focus) else { continue };
            let r = placed.rect;
            if r.y + r.h < PANEL.y || r.y > PANEL.y + PANEL.h {
                continue;
            }
            if i < top || i >= top + vis {
                continue;
            }
            ui::stop(f, self.list.key(i), r, self.list.rect);
        }
        let list_rows: Vec<Row> = rows.into_iter().map(|r| r.row).collect();
        self.list.draw(p, f.measure, &list_rows, focus);
        ui::text(p, "OK selects  \u{00B7}  BACK closes", PANEL.x + PANEL.w / 2.0, 1036.0, 22, ui::FAINT, ui::ALIGN_CENTER, false);
    }
    fn redraw_focused(&self, _f: &mut DrawFrame<'_, '_, TwHost>, _focus: Option<FocusKey<u32>>) {}
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
