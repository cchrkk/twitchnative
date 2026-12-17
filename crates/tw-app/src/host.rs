//! The app's `machine::Host` and its `Rig`: screen arguments, app effects, worker results, playback
//! and the store the screens read.

use crate::chat::{self, ChatHandle};
use crate::player::{Phase, Player};
use crate::settings::Settings;
use crate::store::*;
use crate::work;
use plx_machine::machine::{
    Addr, Canon, Chrome, Cx, Effects, EntryId, Handled, Host, InputOwner, InstanceId, LogicalState, MachineId, RequestId, ScreenId, TimerId,
};
use plx_machine::present::Present;
use plx_ui::dispatch::{CxParts, Rig, Split};
use plx_ui::frame::Budget;
use plx_ui::screen::{Mounter, ReturnState, Screen, ScreenArg};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const APP_ID: &str = "io.github.cchrkk.twitchnative";

pub struct TwHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Playback,
    Interface,
    Sidebar,
    Chat,
    Remote,
    Account,
    About,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuKind {
    /// The player's options: chat, quality (opens Quality), sleep timer.
    PlayerOptions,
    Quality,
    /// A card's context menu (its feed and element id).
    Card(FeedKey, u32),
    /// The channel page's actions (Follow / Unfollow, Favorite, Share, Refresh).
    Channel(String),
    /// Account row: sign in / sign out.
    Account,
    ConfirmSignOut,
    ConfirmClearHistory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Root,
    Feed(FeedKey),
    Search,
    Player(PlayArg),
    Settings(SettingsPage),
    SignIn,
    ChatInput,
    Menu(MenuKind),
    Share(String, String),
}

impl ScreenArg for Arg {
    fn chrome(&self) -> Chrome {
        Chrome::None
    }
    fn id(&self) -> ScreenId {
        ScreenId(match self {
            Arg::Root => 1,
            Arg::Feed(_) => 2,
            Arg::Search => 3,
            Arg::Player(_) => 4,
            Arg::Settings(_) => 5,
            Arg::SignIn => 6,
            Arg::Menu(_) => 7,
            Arg::Share(..) => 8,
            Arg::ChatInput => 9,
        })
    }
    fn title(&self) -> Option<&str> {
        None
    }
    fn same_instance(&self, other: &Self) -> bool {
        self == other
    }
}

impl LogicalState for Arg {
    fn write(&self, c: &mut Canon) {
        c.u32(self.id().0);
        c.str(&format!("{self:?}"));
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&format!("{self:?}"));
    }
}

/// Sign-in progress shown by the sign-in screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SignIn {
    #[default]
    Idle,
    Starting,
    Code { user_code: String, url: String },
    Done(String),
    Failed(String),
}

/// Effects a screen asks of the app (workers, playback, local data).
pub enum AppFx {
    Load(FeedKey),
    Refresh(FeedKey),
    Suggest(String),
    Toast(String),
    EditSettings(Box<dyn FnOnce(&mut Settings) + Send + 'static>),
    SignInStart,
    SignInCancel,
    SignOut,
    Follow { login: String, channel_name: String, avatar: String, on: bool },
    ToggleFavorite(Favorite),
    RemoveFavorite(String),
    StartPlay(PlayArg),
    StopPlay,
    /// BACK left the player while the video was playing: keep it in the mini player.
    EnterPip,
    TogglePause,
    SeekBy(f64),
    SeekTo(f64),
    SetQuality(Option<u32>),
    ToggleChat,
    /// Freeze the chat: incoming messages are dropped until resumed.
    ToggleChatPause,
    SetSleep(u32),
    ReloadPlay,
    ClearHistory,
    RemoveHistory { kind: String, id: String },
    /// The chat composer's current draft text.
    ChatDraft(String),
    /// Post a live chat message as the signed-in viewer.
    SendChat(String),
    /// Open or close the in-player chat options panel.
    SetChatOptions(bool),
    /// Left/Right on a live stream: switch to the previous/next channel of the opened list.
    SwitchChannel(i32),
    /// Color-button actions in the player.
    ToggleChatSide,
    CycleChatLayout,
    /// Remember the current live position so the matching past broadcast resumes there.
    SaveLiveBookmark,
    /// Set the playback queue (live channels of the row the opened card came from).
    SetChannelQueue(Vec<PlayArg>, usize),
    /// Cycle VOD / clip playback speed.
    CycleSpeed,
}

/// Worker answers delivered to the screen that asked (`ScreenEvent::Async`).
pub enum Msg {
    Feed(FeedKey),
    Suggestions,
    SignIn,
    Acted,
    PlayReady,
}

pub struct PlayerView {
    pub phase: Phase,
    pub paused: bool,
    pub target: Option<PlayArg>,
    pub title: String,
    pub channel: String,
    pub channel_name: String,
    pub game: String,
    pub avatar: String,
    pub live: bool,
    pub clip: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub qualities: Vec<(String, u32)>,
    pub quality: String,
    pub quality_pick: Option<u32>,
    pub error: String,
    pub follow: Option<bool>,
    pub chat_available: bool,
    pub muted: Vec<(f64, f64)>,
    /// VOD / clip playback speed (1.0 = normal).
    pub speed: f32,
}

impl Default for PlayerView {
    fn default() -> Self {
        PlayerView {
            phase: Phase::Idle,
            paused: false,
            target: None,
            title: String::new(),
            channel: String::new(),
            channel_name: String::new(),
            game: String::new(),
            avatar: String::new(),
            live: false,
            clip: false,
            position_ms: 0,
            duration_ms: 0,
            qualities: Vec::new(),
            quality: String::new(),
            quality_pick: None,
            error: String::new(),
            follow: None,
            chat_available: false,
            muted: Vec::new(),
            speed: 1.0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Views<'a> {
    pub store: &'a Store,
    pub player: &'a PlayerView,
    pub signin: &'a SignIn,
    pub now_ms: u32,
    /// A playback is running in the mini player while pages are in front.
    pub pip: bool,
}

impl Host for TwHost {
    type Arg = Arg;
    type Fx = AppFx;
    type Msg = Msg;
    type Elem = u32;
    type Views<'a> = Views<'a>;
    type Init = Init;
    type Memory = ();
}

#[derive(Default)]
pub struct Init;
impl LogicalState for Init {
    fn write(&self, _: &mut Canon) {}
    fn probe(&self, _: &mut String) {}
}

struct Mount;

impl Mounter<TwHost> for Mount {
    fn mount(
        &mut self,
        _id: InstanceId,
        arg: &Arg,
        _ret: &ReturnState<u32, ()>,
        cx: &Cx<'_, TwHost>,
        _fx: &mut Effects<'_, TwHost>,
    ) -> Box<dyn Screen<TwHost>> {
        let entry = match cx.owner {
            InputOwner::Entry(e) => e,
            _ => EntryId(0),
        };
        match arg {
            Arg::Root => {
                // Cold-launch deep link ({"channel":"lirik"} / {"vod":123}): open
                // that stream/VOD straight away instead of the home page.
                for raw in plx_platform::tv::launch::take_all() {
                    if let Some(arg) = crate::store::launch_play_arg(&raw) {
                        return Box::new(crate::screens::player::PlayerScreen::new(entry, arg));
                    }
                }
                Box::new(crate::screens::browse::BrowseScreen::new(entry, cx))
            }
            Arg::Feed(k) => Box::new(crate::screens::feed::FeedScreen::new(entry, k.clone())),
            Arg::Search => Box::new(crate::screens::search::SearchScreen::new(entry)),
            Arg::Player(a) => Box::new(crate::screens::player::PlayerScreen::new(entry, a.clone())),
            Arg::Settings(p) => Box::new(crate::screens::settings::SettingsScreen::new(entry, *p)),
            Arg::SignIn => Box::new(crate::screens::signin::SignInScreen::new(entry)),
            Arg::Menu(k) => Box::new(crate::screens::menu::MenuScreen::new(entry, k.clone())),
            Arg::Share(u, t) => Box::new(crate::screens::share::ShareScreen::new(entry, u.clone(), t.clone())),
            Arg::ChatInput => Box::new(crate::screens::chatinput::ChatInputScreen::new(entry)),
        }
    }
}

type Done = (Addr, Work);
type Job = Box<dyn FnOnce() -> Work + Send + 'static>;

pub enum Work {
    Feed { epoch: u64, key: FeedKey, result: Result<FeedData, String> },
    Suggestions { query: String, list: Vec<tw_core::browse::Suggestion> },
    SignInCode { run: u32, user_code: String, url: String },
    SignInDone { run: u32, login: String },
    SignInFailed { run: u32, error: String },
    Follow { login: String, on: bool, result: Result<bool, String> },
    FollowChecked { login: String, following: Option<bool> },
    PlayResolved { gen: u64, result: Result<work::ResolvedPlay, String> },
    FollowedLive { list: Vec<(String, String, String)> },
}

struct Playback {
    gen: u64,
    arg: PlayArg,
    resolved: Option<work::ResolvedPlay>,
    qpick: Option<u32>,
    quality: String,
    follow: Option<bool>,
    last_history_ms: u32,
    resolving: bool,
    pending_pos: Option<f64>,
    title: String,
    channel_name: String,
    game: String,
    avatar: String,
    muted: Vec<(f64, f64)>,
    skipped_muted: Vec<usize>,
}

impl Playback {
    fn history_kind(&self) -> &'static str {
        match self.arg.kind {
            PlayKind::Live => "live",
            PlayKind::Vod => "vod",
            PlayKind::Clip => "clip",
        }
    }
}

pub struct AppRig {
    mounter: Mount,
    pub store: Store,
    pub player_view: PlayerView,
    pub signin: SignIn,
    pub now_ms: u32,
    measure: plx_gfx::text::TtfMeasure,
    pub player: Player,
    token: Option<String>,
    done: Arc<Mutex<Vec<Done>>>,
    next_req: u32,
    feeds_epoch: u64,
    applied_language: String,
    signin_run: u32,
    signin_cancel: Arc<AtomicBool>,
    playback: Option<Playback>,
    play_gen: u64,
    chat: Option<ChatHandle>,
    /// Playback was minimized into the mini player (BACK from the player with PiP enabled).
    pip: bool,
    /// Screen that started the current playback (worker replies go there); reused
    /// to restart playback on a raid switch from the rig's own tick.
    play_from: Option<MachineId>,
    /// Focused-card live preview playback (login, its card rectangle, hover candidate).
    preview_login: Option<String>,
    preview_rect: Option<plx_ui::Rect>,
    preview_candidate: Option<(String, u32)>,
    preview_silent: bool,
    /// Live channels of the row the current playback came from; Left/Right walks it.
    channel_queue: Vec<PlayArg>,
    channel_pos: usize,
    /// The stream was paused because the app went to the background.
    paused_for_background: bool,
    /// Followed-live notification poll: known live logins, last poll, in-flight flag.
    notify_seen: std::collections::HashSet<String>,
    notify_last_ms: u32,
    notify_busy: bool,
    notify_primed: bool,
}

/// Builds the player for this platform. TV: luna-service + the local HLS proxy + the media service.
/// Simulator: the fake clock player.
fn make_player(token: Option<&str>, settings: &Settings) -> Player {
    #[cfg(not(windows))]
    {
        let (luna, replies) = match crate::luna::Luna::open(APP_ID) {
            Ok(v) => v,
            Err(e) => {
                crate::log(&format!("luna: {e:#}"));
                std::process::exit(1);
            }
        };
        let cfg = tw_core::config::Config::default();
        let log: tw_core::server::Log = Arc::new(|m| crate::log(m));
        let mut proxy = None;
        for port in 8089..8099u16 {
            match tw_core::server::Proxy::start(tw_core::twitch::Twitch::new(cfg.clone(), None), port, settings.quality_cap, log.clone()) {
                Ok(p) => {
                    crate::log(&format!("proxy: 127.0.0.1:{port}"));
                    proxy = Some(p);
                    break;
                }
                Err(e) => crate::log(&format!("proxy port {port}: {e:#}")),
            }
        }
        let proxy = proxy.unwrap_or_else(|| {
            crate::log("proxy: no free port");
            std::process::exit(1);
        });
        proxy.set_auth(token.map(str::to_string));
        let mut p = Player::new(luna, replies, proxy, APP_ID, crate::exported_window_id());
        p.keep_screensaver_away();
        p
    }
    #[cfg(windows)]
    {
        // The simulator also runs the local HLS proxy so live streams (and hover previews) can
        // be decoded by the local ffmpeg and drawn in the window.
        let cfg = tw_core::config::Config::default();
        let log: tw_core::server::Log = Arc::new(|m| crate::log(m));
        let mut proxy = None;
        for port in 8089..8099u16 {
            match tw_core::server::Proxy::start(tw_core::twitch::Twitch::new(cfg.clone(), None), port, settings.quality_cap, log.clone()) {
                Ok(p) => {
                    crate::log(&format!("sim proxy: 127.0.0.1:{port}"));
                    proxy = Some(p);
                    break;
                }
                Err(e) => crate::log(&format!("sim proxy port {port}: {e:#}")),
            }
        }
        match proxy {
            Some(p) => {
                p.set_auth(token.map(str::to_string));
                Player::with_proxy(p)
            }
            None => {
                crate::log("sim proxy: no free port; live streams will not decode");
                Player::new()
            }
        }
    }
}

impl AppRig {
    pub fn new() -> Self {
        let mut settings = Settings::load();
        settings.sanitize();
        crate::i18n::set(&settings.language);
        crate::ui::set_accent(&settings.accent);
        crate::ui::set_card_cols(settings.card_columns);
        crate::ui::set_black_background(settings.black_background);
        crate::ui::set_titles_under(settings.titles_under);
        let mut store = Store::new(settings.clone());
        let token = match tw_core::profile::load(crate::paths::data_dir()) {
            Ok(Some(s)) => {
                store.signed_in = true;
                store.account = Some(s.login.clone());
                Some(s.token)
            }
            Ok(None) => None,
            Err(e) => {
                crate::log(&format!("profile: could not read the saved sign-in: {e}"));
                None
            }
        };
        let player = make_player(token.as_deref(), &settings);
        crate::update::start_auto_check();
        let applied_language = settings.language.clone();
        AppRig {
            mounter: Mount,
            store,
            player_view: PlayerView::default(),
            signin: SignIn::Idle,
            now_ms: 0,
            measure: plx_gfx::text::TtfMeasure,
            player,
            token,
            done: Default::default(),
            next_req: 0,
            feeds_epoch: 0,
            applied_language,
            signin_run: 0,
            signin_cancel: Default::default(),
            playback: None,
            play_gen: 0,
            chat: None,
            pip: false,
            play_from: None,
            preview_login: None,
            preview_rect: None,
            preview_candidate: None,
            preview_silent: true,
            channel_queue: Vec::new(),
            channel_pos: 0,
            paused_for_background: false,
            notify_seen: std::collections::HashSet::new(),
            notify_last_ms: 0,
            notify_busy: false,
            notify_primed: false,
        }
    }

    fn next_addr(&mut self, to: MachineId) -> Addr {
        self.next_req = self.next_req.wrapping_add(1);
        Addr { to, req: RequestId(self.next_req) }
    }

    fn spawn(&mut self, to: MachineId, name: &'static str, job: impl FnOnce() -> Work + Send + 'static) {
        let addr = self.next_addr(to);
        let done = self.done.clone();
        let boxed: Job = Box::new(job);
        let spawned = plx_base::task::spawn(name, move || {
            let r = boxed();
            done.lock().unwrap_or_else(|e| e.into_inner()).push((addr, r));
            plx_machine::present::wake_from_worker();
        });
        if spawned.is_none() {
            crate::log(&format!("{name}: could not start a worker thread"));
        }
    }

    fn clear_feeds(&mut self) {
        self.store.feeds.clear();
        self.feeds_epoch = self.feeds_epoch.wrapping_add(1);
    }

    fn account_changed(&mut self) {
        self.store.account_epoch = self.store.account_epoch.wrapping_add(1);
        self.clear_feeds();
        self.store.follow_state.clear();
        self.notify_seen.clear();
        self.notify_primed = false;
        self.notify_last_ms = 0;
        self.store.suggestions.clear();
        self.store.suggestions_for.clear();
        #[cfg(not(windows))]
        self.player.proxy.set_auth(self.token.clone());
        if let Some(pb) = &mut self.playback {
            pb.follow = None;
        }
        ui_wake();
    }

    fn start_chat(&mut self, pb_kind: PlayKind, video_id: &str, login: &str) {
        if self.chat.is_some() {
            return;
        }
        let account = if self.store.signed_in {
            match (&self.store.account, &self.token) {
                (Some(l), Some(t)) => Some((l.clone(), t.clone())),
                _ => None,
            }
        } else {
            None
        };
        let handle = match pb_kind {
            PlayKind::Live => chat::start_live(login, account, self.token.clone()),
            PlayKind::Vod => chat::start_vod(video_id, login, self.token.clone()),
            PlayKind::Clip => return,
        };
        self.store.chat.status = crate::i18n::tr(if pb_kind == PlayKind::Live { "Connecting…" } else { "" }).to_string();
        self.chat = Some(handle);
    }

    fn stop_chat(&mut self) {
        if let Some(h) = self.chat.take() {
            h.stop();
        }
        self.store.chat.reset();
        self.store.chat.open = false;
        crate::ui::CHAT_OPEN.store(0, Ordering::Relaxed);
    }

    fn toggle_chat(&mut self) {
        let Some(pb) = &self.playback else { return };
        if pb.arg.kind == PlayKind::Clip {
            return;
        }
        let open = !self.store.chat.open;
        if open {
            self.store.chat.open = true;
            self.store.chat.available = true;
            self.store.chat.read_only = !self.store.signed_in;
            self.store.chat.unread = 0;
            let (kind, id, channel) = (pb.arg.kind, pb.arg.id.clone(), pb.arg.channel.clone());
            let video_id = if kind == PlayKind::Vod { id } else { String::new() };
            self.start_chat(kind, &video_id, &channel);
        } else {
            if let Some(h) = self.chat.take() {
                h.stop();
            }
            self.store.chat.open = false;
            self.store.chat.status.clear();
        }
        self.store.chat.version = self.store.chat.version.wrapping_add(1);
        crate::ui::CHAT_OPEN.store(open as i32, Ordering::Relaxed);
        crate::ui::animating();
    }

    fn toggle_chat_pause(&mut self) {
        self.store.chat.paused = !self.store.chat.paused;
        self.store.chat.version = self.store.chat.version.wrapping_add(1);
        crate::ui::animating();
    }

    fn save_play_position(&mut self) {
        let Some(pb) = &self.playback else { return };
        if pb.arg.kind == PlayKind::Live {
            return;
        }
        let ms = (self.player.position_s().max(0.0) * 1000.0) as u64;
        if ms > 0 {
            let kind = pb.history_kind();
            let id = pb.arg.id.clone();
            self.store.update_history_position(kind, &id, ms);
        }
    }

    pub fn pip_active(&self) -> bool {
        self.pip && self.playback.is_some()
    }

    pub fn pip_rect(&self) -> plx_ui::Rect {
        let s = &self.store.settings;
        crate::ui::pip_rect(s.pip_corner, s.pip_size)
    }

    pub fn preview_active(&self) -> bool {
        self.preview_login.is_some() && self.playback.is_none() && !self.pip
    }

    pub fn preview_rect(&self) -> Option<plx_ui::Rect> {
        self.preview_active().then_some(self.preview_rect).flatten()
    }

    /// Where the simulator draws decoded video this frame (mini player, hover preview or player).
    #[cfg(windows)]
    pub fn sim_video_rect(&self, top_name: Option<&str>) -> Option<plx_ui::Rect> {
        if self.pip_active() {
            return Some(self.pip_rect());
        }
        if let Some(r) = self.preview_rect() {
            return Some(r);
        }
        if top_name == Some("player") && self.playback.is_some() {
            let s = &self.store.settings;
            let chat_on = self.store.chat.open && !s.chat_ticker;
            let vr = crate::player::video_rect(chat_on, s.chat_overlay, s.chat_right, crate::player::chat_width(s));
            return Some(plx_ui::Rect::new(vr[0] as f32, vr[1] as f32, vr[2] as f32, vr[3] as f32));
        }
        None
    }

    pub fn preview_login_label(&self) -> String {
        self.preview_login.clone().unwrap_or_default()
    }

    pub fn preview_audio_on(&self) -> bool {
        !self.preview_silent
    }

    fn stop_preview(&mut self) {
        self.preview_candidate = None;
        self.preview_rect = None;
        if self.preview_login.take().is_some() && self.playback.is_none() && !self.pip {
            self.player.stop();
            crate::ui::animating();
        }
    }

    /// App went to the background: pause the stream so audio/video do not keep running unseen.
    pub fn on_background(&mut self) {
        self.stop_preview();
        if self.playback.is_some() && matches!(self.player.phase, Phase::Playing | Phase::Loading) && !self.player.paused {
            self.player.pause();
            self.paused_for_background = true;
            ui_wake();
        }
        if self.preview_login.is_none() && self.playback.is_some() {
            self.paused_for_background = true;
        }
    }

    /// App is in front again: resume a playback that was paused for the background.
    pub fn on_foreground(&mut self) {
        if self.paused_for_background {
            self.paused_for_background = false;
            if self.playback.is_some() && self.player.paused {
                self.player.resume();
                ui_wake();
            }
        }
    }

    pub fn measure(&self) -> &dyn plx_machine::machine::Measure {
        &self.measure
    }

    fn update_preview(&mut self, now_ms: u32) {
        let enabled = self.store.settings.preview_on_focus && self.playback.is_none() && !self.pip && !self.store.chat_options_open;
        let cur = if enabled { crate::preview::current() } else { None };
        match cur {
            Some((login, rect)) => {
                if self.preview_login.as_deref() == Some(login.as_str()) {
                    // The focused channel is the one being previewed. Only expose the hole and
                    // video plane once its own picture is playing; while loading (or if it failed)
                    // the card stays on its snapshot thumbnail instead of a black or stale frame.
                    self.preview_rect = if self.player.preview_ready() { Some(rect) } else { None };
                    let silent = !self.store.settings.preview_audio;
                    if self.preview_silent != silent {
                        self.preview_silent = silent;
                        self.player.set_silent(silent);
                    }
                    self.preview_candidate = None;
                    crate::ui::animating();
                    return;
                }
                // Focus moved to a different channel (or this is a new preview): stop the old
                // playback at once so its last frame can never show over the new card, then
                // debounce the new one.
                self.preview_rect = None;
                if self.preview_login.take().is_some() {
                    self.player.stop();
                    self.preview_candidate = None;
                }
                if self.preview_candidate.as_ref().is_some_and(|(l, _)| l == &login) {
                    let since = self.preview_candidate.as_ref().map_or(now_ms, |c| c.1);
                    if now_ms.wrapping_sub(since) >= 350 {
                        self.preview_candidate = None;
                        self.preview_silent = !self.store.settings.preview_audio;
                        self.player.set_silent(self.preview_silent);
                        #[cfg(not(windows))]
                        self.player.proxy.set_max_height(480);
                        self.player.prepare_live(&login);
                        self.preview_login = Some(login);
                        crate::ui::animating();
                    }
                } else {
                    self.preview_candidate = Some((login, now_ms));
                }
            }
            None => {
                if self.preview_candidate.is_some() || self.preview_login.is_some() || self.preview_rect.is_some() {
                    self.preview_candidate = None;
                    self.preview_rect = None;
                    if self.preview_login.take().is_some() && self.playback.is_none() && !self.pip {
                        self.player.stop();
                        crate::ui::animating();
                    }
                }
            }
        }
        if self.preview_candidate.is_some() || self.preview_login.is_some() {
            // Keep frames coming while hovering/playing so the focused card keeps noting itself
            // and the preview stops promptly when focus moves elsewhere.
            crate::ui::animating();
        }
    }

    /// Left/Right on a live stream: previous/next channel of the row it was opened from.
    pub fn switch_channel(&mut self, delta: i32) {
        if self.channel_queue.len() < 2 {
            self.store.toast(crate::i18n::tr("No other channels in this row").to_string(), self.now_ms);
            return;
        }
        let cur = self.playback.as_ref().map(|pb| pb.arg.channel.to_lowercase());
        let pos = self
            .channel_queue
            .iter()
            .position(|a| Some(a.channel.to_lowercase()) == cur)
            .unwrap_or_else(|| self.channel_pos.min(self.channel_queue.len() - 1));
        let nxt = (pos as i32 + delta).rem_euclid(self.channel_queue.len() as i32) as usize;
        self.channel_pos = nxt;
        let arg = self.channel_queue[nxt].clone();
        if let Some(from) = self.play_from {
            self.start_play(from, arg);
            crate::ui::animating();
        }
    }

    /// VOD / clip speed presets in cycle order.
    pub const SPEEDS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

    pub fn cycle_speed(&mut self) {
        let Some(pb) = &self.playback else { return };
        if pb.arg.kind == PlayKind::Live {
            self.store.toast(crate::i18n::tr("Speed is for past broadcasts and clips only").to_string(), self.now_ms);
            return;
        }
        let cur = self.player.rate;
        let i = Self::SPEEDS.iter().position(|r| (r - cur).abs() < 0.01).unwrap_or(2);
        let next = Self::SPEEDS[(i + 1) % Self::SPEEDS.len()];
        self.player.set_rate(next);
        let label = if (next - next.round()).abs() < 0.01 { format!("{}x", next.round() as i32) } else { format!("{next}x") };
        self.store.toast(crate::i18n::trf("Speed: {}", &[&label]), self.now_ms);
        ui_wake();
    }

    pub fn toggle_chat_side(&mut self) {
        let r = !self.store.settings.chat_right;
        self.store.settings.chat_right = r;
        self.store.settings.save();
        crate::ui::animating();
    }

    pub fn cycle_chat_layout(&mut self) {
        let s = &mut self.store.settings;
        let cur = if s.chat_ticker { 2 } else if s.chat_overlay { 0 } else { 1 };
        let nxt = (cur + 1) % 3;
        s.chat_overlay = nxt != 1;
        s.chat_ticker = nxt == 2;
        s.save();
        crate::ui::animating();
    }

    /// Remembers the current live offset so the matching past broadcast resumes there later.
    pub fn save_live_bookmark(&mut self) {
        let Some(pb) = &self.playback else { return };
        if pb.arg.kind != PlayKind::Live {
            self.store.toast(crate::i18n::tr("Only available on live streams").to_string(), self.now_ms);
            return;
        }
        let Some(r) = &pb.resolved else {
            self.store.toast(crate::i18n::tr("Still loading the stream, try again").to_string(), self.now_ms);
            return;
        };
        let now = crate::store::now_unix_ms();
        if r.live_started_ms == 0 {
            self.store.toast(crate::i18n::tr("Couldn't read the stream start").to_string(), self.now_ms);
            return;
        }
        let b = crate::store::LiveBookmark {
            login: pb.arg.channel.to_lowercase(),
            channel_name: pb.channel_name.clone(),
            title: pb.title.clone(),
            game: pb.game.clone(),
            avatar: pb.avatar.clone(),
            thumb: pb.arg.thumb.clone(),
            stream_started_ms: r.live_started_ms,
            position_ms: now.saturating_sub(r.live_started_ms),
            archive_id: r.archive_id.clone(),
            saved_at_ms: now,
        };
        self.store.save_live_bookmark(b);
        self.store.toast(crate::i18n::tr("Position saved: the VOD will resume from here").to_string(), self.now_ms);
    }

    /// The playback argument of the mini player, when a video is minimized.
    pub fn pip_arg(&self) -> Option<PlayArg> {
        self.pip.then(|| self.playback.as_ref().map(|pb| pb.arg.clone())).flatten()
    }

    /// Closes the mini player and stops its playback (the plane returns to full screen / idle).
    pub fn close_pip(&mut self) {
        if self.pip {
            self.stop_play();
            ui_wake();
        }
    }

    pub fn pip_toggle_pause(&mut self) {
        if self.playback.is_none() {
            return;
        }
        if matches!(self.player.phase, Phase::Playing) {
            self.player.toggle_pause();
            ui_wake();
        }
    }

    fn stop_play(&mut self) {
        self.save_play_position();
        self.stop_chat();
        self.preview_login = None;
        self.preview_candidate = None;
        self.preview_rect = None;
        self.paused_for_background = false;
        self.player.stop();
        self.playback = None;
        self.pip = false;
        self.store.chat_options_open = false;
        self.player_view = PlayerView::default();
    }

    fn start_play(&mut self, from: MachineId, arg: PlayArg) {
        // Coming back from the mini player: the same playback simply goes full screen again.
        if self.pip && self.playback.as_ref().is_some_and(|pb| pb.arg == arg) {
            self.pip = false;
            self.store.chat.open = self.store.chat.open && self.chat.is_some();
            crate::ui::animating();
            crate::ui::CHAT_OPEN.store(self.store.chat.open as i32, Ordering::Relaxed);
            return;
        }
        self.stop_play();
        self.play_gen = self.play_gen.wrapping_add(1);
        let gen = self.play_gen;
        let history_kind = match arg.kind {
            PlayKind::Live => "live",
            PlayKind::Vod => "vod",
            PlayKind::Clip => "clip",
        };
        let _ = history_kind;
        let title = arg.title.clone();
        let channel_name = if arg.channel_name.is_empty() { arg.channel.clone() } else { arg.channel_name.clone() };
        let game = arg.game.clone();
        let avatar = arg.avatar.clone();
        let follow = self.store.follow_state.get(&arg.channel.to_lowercase()).copied();
        self.playback = Some(Playback {
            gen,
            arg: arg.clone(),
            resolved: None,
            qpick: None,
            quality: String::new(),
            follow,
            last_history_ms: self.now_ms,
            resolving: true,
            pending_pos: None,
            title,
            channel_name,
            game,
            avatar,
            muted: Vec::new(),
            skipped_muted: Vec::new(),
        });
        self.store.chat = ChatView { open: false, available: arg.kind != PlayKind::Clip, read_only: !self.store.signed_in, ..Default::default() };
        let token = self.token.clone();
        let arg2 = arg.clone();
        self.spawn(from, "resolve", move || Work::PlayResolved { gen, result: work::resolve_play(&arg2, token.as_deref()).map_err(|e| format!("{e:#}")) });
    }

    fn on_play_resolved(&mut self, gen: u64, result: Result<work::ResolvedPlay, String>, addr: Addr, out: &mut Vec<(Addr, Msg)>) {
        if self.playback.as_ref().is_none_or(|pb| pb.gen != gen) {
            return;
        }
        match result {
            Ok(r) => {
                let (arg_kind0, arg_id0, arg_channel0) = self.playback.as_ref().map(|pb| (pb.arg.kind, pb.arg.id.clone(), pb.arg.channel.clone())).unwrap_or((PlayKind::Live, String::new(), String::new()));
                let bookmark = if arg_kind0 == PlayKind::Vod && self.store.settings.resume_vods {
                    self.store.take_live_bookmark(&arg_channel0, &arg_id0, r.vod_started_ms)
                } else {
                    None
                };
                let pb = self.playback.as_mut().unwrap();
                pb.resolving = false;
                if !r.title.is_empty() {
                    pb.title = r.title.clone();
                }
                if !r.channel_name.is_empty() {
                    pb.channel_name = r.channel_name.clone();
                }
                if !r.game.is_empty() {
                    pb.game = r.game.clone();
                }
                if !r.avatar.is_empty() {
                    pb.avatar = r.avatar.clone();
                }
                pb.muted = r.muted.clone();
                pb.resolved = Some(r.clone());
                let cap = self.store.settings.quality_cap;
                let kind = pb.arg.kind;
                let arg_id = pb.arg.id.clone();
                let arg_channel = pb.arg.channel.clone();
                let pending = pb.pending_pos.take();
                let qpick = pb.qpick;
                match kind {
                    PlayKind::Live => {
                        #[cfg(not(windows))]
                        self.player.proxy.set_max_height(cap);
                        self.player.prepare_live(&r.login);
                        let pb = self.playback.as_mut().unwrap();
                        pb.quality = crate::i18n::tr("Auto").to_string();
                    }
                    PlayKind::Vod => {
                        let resume = if self.store.settings.resume_vods && pending.is_none() {
                            self.store
                                .history
                                .iter()
                                .find(|h| h.kind == "vod" && h.id == arg_id)
                                .map(|h| h.position_ms as f64 / 1000.0)
                                .filter(|p| *p > 10.0 && r.duration_s > 0 && *p + 30.0 < r.duration_s as f64)
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        // A saved live position for this broadcast wins over the old history point.
                        let saved_live = bookmark.as_ref().map(|b| b.position_ms as f64 / 1000.0).filter(|p| *p > 10.0 && (r.duration_s == 0 || *p + 30.0 < r.duration_s as f64));
                        let used_bookmark = pending.is_none() && saved_live.is_some();
                        let start = pending.unwrap_or_else(|| saved_live.unwrap_or(resume));
                        if used_bookmark {
                            self.store.toast(crate::i18n::tr("Resumed from the saved live position").to_string(), self.now_ms);
                        }
                        let (url, label) = work::pick_vod_url(&r, cap, qpick);
                        let url = self.vod_url_for(&r, &url, qpick, cap);
                        self.player.play_url(&url, true, start);
                        let pb = self.playback.as_mut().unwrap();
                        pb.quality = label;
                    }
                    PlayKind::Clip => {
                        let (url, label) = work::pick_clip_url(&r, cap, qpick);
                        let start = pending.unwrap_or(0.0);
                        if url.is_empty() {
                            self.player.phase = Phase::Failed(crate::i18n::tr("This video could not be played.").into());
                        } else {
                            self.player.play_url(&url, false, start);
                        }
                        let pb = self.playback.as_mut().unwrap();
                        pb.quality = label;
                    }
                }
                // History entry for what is starting.
                let pb = self.playback.as_ref().unwrap();
                let (kind_s, id, title, channel, channel_name, game, thumb, dur) = (
                    pb.history_kind(),
                    pb.arg.id.clone(),
                    pb.title.clone(),
                    pb.arg.channel.clone(),
                    pb.channel_name.clone(),
                    pb.game.clone(),
                    pb.arg.thumb.clone(),
                    if kind == PlayKind::Live { 0 } else { r.duration_s.max(pb.arg.duration_s) },
                );
                self.store.record_history(HistoryEntry {
                    kind: kind_s.into(),
                    id,
                    title,
                    channel,
                    channel_name,
                    game,
                    thumb,
                    duration_s: dur,
                    position_ms: 0,
                    updated_at: 0,
                });
                // Chat opens with the player when enabled.
                if self.store.settings.chat_enabled && kind != PlayKind::Clip {
                    self.store.chat.open = true;
                    self.store.chat.available = true;
                    self.store.chat.read_only = !self.store.signed_in;
                    let video_id = if kind == PlayKind::Vod { arg_id.clone() } else { String::new() };
                    self.start_chat(kind, &video_id, &arg_channel);
                    crate::ui::CHAT_OPEN.store(1, Ordering::Relaxed);
                }
                // Follow state of the channel, when signed in and not known yet.
                let login = arg_channel.to_lowercase();
                if self.store.signed_in && !self.store.follow_state.contains_key(&login) {
                    let token = self.token.clone();
                    let login2 = login.clone();
                    self.spawn(addr.to, "follow", move || {
                        let tw = work::client(token.as_deref());
                        Work::FollowChecked { login: login2, following: tw_core::follow::is_following(&tw, &login).ok() }
                    });
                }
                out.push((addr, Msg::PlayReady));
                crate::ui::animating();
            }
            Err(e) => {
                crate::log(&format!("play: {e}"));
                if let Some(pb) = self.playback.as_mut() {
                    pb.resolving = false;
                }
                self.player.phase = Phase::Failed(e);
                out.push((addr, Msg::PlayReady));
                crate::ui::animating();
            }
        }
    }

    /// The playlist address to hand the player for a past broadcast. A broadcast still recording
    /// (or one picked at a fixed quality) goes through the proxy so it gets an end added / our own
    /// quality choice; finished broadcasts play Twitch's master directly for Auto.
    fn vod_url_for(&self, r: &work::ResolvedPlay, picked: &str, qpick: Option<u32>, cap: u32) -> String {
        #[cfg(windows)]
        {
            let _ = self;
            return picked.to_string();
        }
        #[cfg(not(windows))]
        {
            let _ = self;
            if !r.recording {
                return picked.to_string();
            }
            // Auto: the best media playlist under the ceiling; fixed: the picked variant.
            let src = if qpick.is_none() {
                r.variants.iter().filter(|v| v.1 <= cap && v.1 > 0).max_by_key(|v| v.1).or_else(|| r.variants.first()).map(|v| v.2.clone()).unwrap_or_else(|| picked.to_string())
            } else {
                picked.to_string()
            };
            self.player.proxy.vod_url(&src)
        }
    }

    fn set_quality(&mut self, qpick: Option<u32>) {
        let Some(pb) = &mut self.playback else { return };
        if pb.resolved.is_none() {
            return;
        }
        pb.qpick = qpick;
        let r = pb.resolved.clone().unwrap();
        let kind = pb.arg.kind;
        let label = match kind {
            PlayKind::Live => {
                let cap = qpick.unwrap_or(self.store.settings.quality_cap);
                #[cfg(not(windows))]
                self.player.proxy.set_max_height(cap);
                self.player.prepare_live(&r.login);
                crate::i18n::tr("Auto").to_string()
            }
            PlayKind::Vod => {
                let pos = self.player.position_s();
                let (url, label) = work::pick_vod_url(&r, self.store.settings.quality_cap, qpick);
                let url = self.vod_url_for(&r, &url, qpick, self.store.settings.quality_cap);
                self.player.play_url(&url, true, pos);
                label
            }
            PlayKind::Clip => {
                let pos = self.player.position_s();
                let (url, label) = work::pick_clip_url(&r, self.store.settings.quality_cap, qpick);
                if !url.is_empty() {
                    self.player.play_url(&url, false, pos);
                }
                label
            }
        };
        if let Some(pb) = self.playback.as_mut() {
            pb.quality = label.clone();
        }
        let msg = crate::i18n::trf("Quality: {}", &[&label]);
        self.store.toast(msg, self.now_ms);
    }

    fn reload_play(&mut self, from: Option<MachineId>) {
        let Some(pb) = &self.playback else { return };
        let kind = pb.arg.kind;
        let arg = pb.arg.clone();
        if pb.resolved.is_none() {
            // Resolve again (the first try failed): bump the generation and ask the worker again.
            self.play_gen = self.play_gen.wrapping_add(1);
            let gen = self.play_gen;
            if let Some(pb) = self.playback.as_mut() {
                pb.gen = gen;
                pb.resolving = true;
            }
            self.player.stop();
            let token = self.token.clone();
            if let Some(to) = from {
                self.spawn(to, "resolve", move || Work::PlayResolved { gen, result: work::resolve_play(&arg, token.as_deref()).map_err(|e| format!("{e:#}")) });
            }
            crate::ui::animating();
            return;
        }
        let pos = self.player.position_s();
        self.player.stop();
        if let Some(pb) = self.playback.as_mut() {
            pb.resolving = true;
            pb.pending_pos = Some(pos);
        }
        self.player.phase = Phase::Loading;
        match kind {
            PlayKind::Live => {
                // Re-run the resolve path so the proxy session restarts cleanly.
                self.play_gen = self.play_gen.wrapping_add(1);
                let gen = self.play_gen;
                if let Some(pb) = self.playback.as_mut() {
                    pb.gen = gen;
                    pb.resolved = None;
                }
                let token = self.token.clone();
                if let Some(to) = from {
                    self.spawn(to, "resolve", move || Work::PlayResolved { gen, result: work::resolve_play(&arg, token.as_deref()).map_err(|e| format!("{e:#}")) });
                }
            }
            _ => {
                // Replay the already resolved address from the current position.
                let r = self.playback.as_ref().and_then(|p| p.resolved.clone());
                if let Some(r) = r {
                    let q = self.playback.as_ref().and_then(|p| p.qpick);
                    match kind {
                        PlayKind::Vod => {
                            let (url, _label) = work::pick_vod_url(&r, self.store.settings.quality_cap, q);
                            let url = self.vod_url_for(&r, &url, q, self.store.settings.quality_cap);
                            self.player.play_url(&url, true, pos);
                        }
                        PlayKind::Clip => {
                            let (url, _label) = work::pick_clip_url(&r, self.store.settings.quality_cap, q);
                            if !url.is_empty() {
                                self.player.play_url(&url, false, pos);
                            }
                        }
                        PlayKind::Live => {}
                    }
                    if let Some(pb) = self.playback.as_mut() {
                        pb.resolving = false;
                    }
                }
            }
        }
        crate::ui::animating();
    }

    pub fn drain(&mut self, now_ms: u32) -> Vec<(Addr, Msg)> {
        self.now_ms = now_ms;
        // Apply settings that drive drawing.
        crate::ui::set_accent(&self.store.settings.accent);
        crate::ui::set_card_cols(self.store.settings.card_columns);
        crate::ui::set_black_background(self.store.settings.black_background);
        if crate::ui::titles_under() != self.store.settings.titles_under {
            crate::ui::set_titles_under(self.store.settings.titles_under);
        }
        if self.store.settings.language != self.applied_language {
            self.applied_language = self.store.settings.language.clone();
            crate::i18n::set(&self.applied_language);
            self.clear_feeds();
            self.store.suggestions.clear();
            self.store.suggestions_for.clear();
            crate::ui::animating();
        }
        self.store.expire_toast(now_ms);

        // Sleep timer.
        if let Some(due) = self.store.sleep_until {
            if (now_ms.wrapping_sub(due) as i32) >= 0 {
                self.store.sleep_until = None;
                if self.player.active() && !self.player.paused {
                    self.player.pause();
                    self.store.toast(crate::i18n::tr("Sleep timer: paused"), now_ms);
                }
            }
        }

        // Focused-card live preview (only while nothing else plays).
        self.update_preview(now_ms);
        if crate::update::take_prompt() {
            let msg = crate::update::status_text();
            self.store.toast(msg, now_ms);
        }
        // Followed channels going live while the app is open: poll every 60 s.
        if self.store.settings.notify_followed
            && self.store.signed_in
            && self.token.is_some()
            && !self.notify_busy
            && (self.notify_last_ms == 0 || now_ms.wrapping_sub(self.notify_last_ms) >= 60_000)
        {
            self.notify_last_ms = now_ms;
            self.notify_busy = true;
            let token = self.token.clone();
            self.spawn(MachineId::Nav, "followed-live", move || {
                let tw = work::client(token.as_deref());
                let list = tw_core::auth::followed_live(&tw, 100)
                    .map(|v| v.into_iter().map(|s| (s.login, s.title, s.game)).collect())
                    .unwrap_or_default();
                Work::FollowedLive { list }
            });
        }
        // Playback housekeeping.
        self.player.tick();
        if self.playback.is_some() && self.player.new_break() && self.store.settings.ads_notice {
            self.store.toast(crate::i18n::tr("Ad break skipped"), now_ms);
        }
        if let Some(msg) = self.player.live_fatal.take() {
            crate::log(&format!("play: live fatal: {msg}"));
            self.player.stop();
            self.player.phase = Phase::Failed(crate::i18n::tr("Stream ended").to_string());
        }
        if let Some(pb) = &mut self.playback {
            let pos_s = self.player.position_s();
            // Auto-skip stretches Twitch muted for copyrighted audio.
            if pb.arg.kind == PlayKind::Vod && !pb.muted.is_empty() && self.player.phase == Phase::Playing && !self.player.paused {
                let mut skip_to = None;
                for (i, (a, b)) in pb.muted.iter().enumerate() {
                    if !pb.skipped_muted.contains(&i) && pos_s >= a + 0.3 && pos_s < b - 0.5 {
                        skip_to = Some((*b + 0.2, i));
                        break;
                    }
                }
                if let Some((to, i)) = skip_to {
                    pb.skipped_muted.push(i);
                    let end = self.player.duration_s();
                    let to = if end > 1.0 { to.min(end - 0.5) } else { to };
                    self.player.seek(to);
                    self.store.toast(crate::i18n::tr("Muted part skipped"), now_ms);
                }
            }
            // Keep the resume position of past broadcasts every few seconds.
            if pb.arg.kind != PlayKind::Live && matches!(self.player.phase, Phase::Playing) && now_ms.wrapping_sub(pb.last_history_ms) >= 5000 {
                pb.last_history_ms = now_ms;
                let ms = (self.player.position_s().max(0.0) * 1000.0) as u64;
                if ms > 0 {
                    let kind = pb.history_kind();
                    let id = pb.arg.id.clone();
                    self.store.update_history_position(kind, &id, ms);
                }
            }
        }
        if let Some(pb) = &self.playback {
            crate::player::note_position_ms((self.player.position_s().max(0.0) * 1000.0) as u64);
            let _ = pb;
        } else {
            crate::player::note_position_ms(0);
        }
        #[cfg(not(windows))]
        {
            let s = &self.store.settings;
            let r = if self.pip && self.playback.is_some() {
                let p = self.pip_rect();
                [p.x as i32, p.y as i32, p.w as i32, p.h as i32]
            } else if let Some(p) = self.preview_rect() {
                [p.x as i32, p.y as i32, p.w as i32, p.h as i32]
            } else if self.playback.is_some() {
                let chat_on = self.store.chat.open && !s.chat_ticker;
                crate::player::video_rect(chat_on, s.chat_overlay, s.chat_right, crate::player::chat_width(s))
            } else {
                [0, 0, 1920, 1080]
            };
            crate::plane::set(r[0], r[1], r[2], r[3]);
        }

        // Chat worker inbox.
        let mut chat_changed = false;
        if let Some(h) = &self.chat {
            for ev in h.pump() {
                chat_changed = true;
                match ev {
                    chat::Inbound::Status(s) => self.store.chat.status = s.to_string(),
                    chat::Inbound::Entry(e) => {
                        // Paused chat drops incoming messages outright (they are not
                        // queued for later), until the viewer resumes it.
                        if self.store.chat.paused {
                            continue;
                        }
                        // Hide moderator / broadcaster messages when requested.
                        let moderated = matches!(&e, ChatEntry::Msg { badges, .. } if badges.iter().any(|b| b.set_id == "moderator" || b.set_id == "broadcaster" || b.title == "moderator" || b.title == "broadcaster"));
                        if moderated && self.store.settings.chat_hide_moderated {
                            continue;
                        }
                        let raid = if self.store.settings.raid_follow { crate::store::raid_target_login(&e) } else { None };
                        if !self.store.chat.open {
                            self.store.chat.unread = self.store.chat.unread.saturating_add(1);
                        }
                        self.store.chat.push(e);
                        // Follow the raid: switch playback to the raiding channel.
                        if let Some(login) = raid {
                            let current = self.playback.as_ref().map(|pb| (pb.arg.kind, pb.arg.channel.to_lowercase()));
                            if let (Some((PlayKind::Live, cur)), Some(from)) = (current, self.play_from) {
                                if cur != login {
                                    self.store.toast(crate::i18n::trf("Raid from {}", &[&login]), self.now_ms);
                                    self.start_play(from, PlayArg {
                                        kind: PlayKind::Live,
                                        id: login.clone(),
                                        channel: login.clone(),
                                        channel_name: login,
                                        title: String::new(),
                                        game: String::new(),
                                        avatar: String::new(),
                                        thumb: String::new(),
                                        duration_s: 0,
                                    });
                                }
                            }
                        }
                    }
                    chat::Inbound::Clear(id) => {
                        let grey = self.store.settings.chat_deleted_grey;
                        let mut mark = |e: &mut ChatEntry, hit: bool| {
                            if let ChatEntry::Msg { deleted, .. } = e {
                                if hit {
                                    *deleted = true;
                                }
                            }
                        };
                        if let Some(login) = id.strip_prefix("user:") {
                            let l = login.to_lowercase();
                            if grey {
                                for e in self.store.chat.entries.iter_mut() {
                                    let hit = matches!(e, ChatEntry::Msg { login, .. } if login.to_lowercase() == l);
                                    mark(e, hit);
                                }
                            } else {
                                self.store.chat.entries.retain(|e| !matches!(e, ChatEntry::Msg { login, .. } if login.to_lowercase() == l));
                            }
                        } else if grey {
                            for e in self.store.chat.entries.iter_mut() {
                                let hit = matches!(e, ChatEntry::Msg { id: i, .. } if i == &id);
                                mark(e, hit);
                            }
                        } else {
                            self.store.chat.entries.retain(|e| !matches!(e, ChatEntry::Msg { id: i, .. } if i == &id));
                        }
                        self.store.chat.version = self.store.chat.version.wrapping_add(1);
                    }
                    chat::Inbound::Reset => {
                        self.store.chat.reset();
                    }
                    chat::Inbound::Sent(text) => {
                        let who = self.store.account.clone().unwrap_or_else(|| "you".to_string());
                        let parts = vec![tw_core::chatmsg::Segment::Text(text)];
                        self.store.chat.push(ChatEntry::Msg {
                            id: String::new(),
                            login: who.clone(),
                            name: who,
                            color: [0.74, 0.62, 1.0],
                            badges: Vec::new(),
                            parts,
                            ts_ms: crate::store::now_unix_ms(),
                            action: false,
                            notice: false,
                            deleted: false,
                        });
                    }
                    chat::Inbound::SendFailed(text) => {
                        if self.store.chat.draft.is_empty() {
                            self.store.chat.draft = text;
                        }
                        self.store.toast(crate::i18n::tr("Couldn't send the message").to_string(), self.now_ms);
                    }
                }
            }
        }
        if chat_changed {
            crate::ui::animating();
        }

        // Worker results.
        let finished = std::mem::take(&mut *self.done.lock().unwrap_or_else(|e| e.into_inner()));
        let mut out: Vec<(Addr, Msg)> = Vec::new();
        for (addr, work) in finished {
            match work {
                Work::Feed { epoch, key, result } => {
                    if epoch != self.feeds_epoch {
                        continue;
                    }
                    match result {
                        Ok(mut data) => {
                            if key == FeedKey::Section(Section::Home) && self.store.settings.home_continue {
                                let cont = self.store.continue_cards();
                                if !cont.is_empty() {
                                    data.shelves.insert(0, (crate::i18n::tr("Continue watching").to_string(), cont));
                                }
                            }
                            if key == FeedKey::Section(Section::Following) {
                                // Favorite channels first in every Following row (stable).
                                for shelf in data.shelves.iter_mut() {
                                    shelf.1.sort_by_key(|c| !crate::ui::card_favorite(c, &self.store.favorites));
                                }
                            }
                            self.store.apply_feed(&key, data);
                        }
                        Err(e) => {
                            crate::log(&format!("feed {key:?}: {e}"));
                            self.store.fail(&key, e);
                        }
                    }
                    out.push((addr, Msg::Feed(key)));
                }
                Work::Suggestions { query, list } => {
                    if self.store.suggestions_for == query {
                        self.store.suggestions = list;
                        out.push((addr, Msg::Suggestions));
                    }
                }
                Work::SignInCode { run, user_code, url } => {
                    if run == self.signin_run {
                        self.signin = SignIn::Code { user_code, url };
                        out.push((addr, Msg::SignIn));
                    }
                }
                Work::SignInDone { run, login } => {
                    if run == self.signin_run {
                        self.signin = SignIn::Done(login.clone());
                        self.store.signed_in = true;
                        self.store.account = Some(login.clone());
                        self.token = tw_core::profile::load(crate::paths::data_dir()).ok().flatten().map(|s| s.token);
                        self.account_changed();
                        self.store.toast(crate::i18n::trf("Signed in as {}", &[&login]), now_ms);
                        out.push((addr, Msg::SignIn));
                    }
                }
                Work::SignInFailed { run, error } => {
                    if run == self.signin_run {
                        crate::log(&format!("sign-in: {error}"));
                        self.signin = SignIn::Failed(error);
                        out.push((addr, Msg::SignIn));
                    }
                }
                Work::Follow { login, on, result } => {
                    let ok = matches!(result, Ok(true));
                    if !ok {
                        if let Err(e) = &result {
                            crate::log(&format!("follow {login}: {e}"));
                        }
                        // Revert the optimistic state.
                        self.store.follow_state.insert(login.clone(), !on);
                        if let Some(pb) = &mut self.playback {
                            if pb.arg.channel.eq_ignore_ascii_case(&login) {
                                pb.follow = Some(!on);
                            }
                        }
                        self.store.toast(crate::i18n::tr("Couldn't update the follow"), now_ms);
                    } else {
                        if let Some(pb) = &mut self.playback {
                            if pb.arg.channel.eq_ignore_ascii_case(&login) {
                                pb.follow = Some(on);
                            }
                        }
                        self.store.toast(crate::i18n::tr(if on { "Now following" } else { "Unfollowed" }), now_ms);
                    }
                    // Channel pages refresh when next opened; the Following feed reloads too.
                    self.store.feeds.retain(|k, _| !matches!(k, FeedKey::Channel(l) if l.eq_ignore_ascii_case(&login)) && *k != FeedKey::Section(Section::Following));
                    out.push((addr, Msg::Acted));
                }
                Work::FollowChecked { login, following } => {
                    if let Some(b) = following {
                        self.store.follow_state.insert(login.to_lowercase(), b);
                        if let Some(pb) = &mut self.playback {
                            if pb.arg.channel.eq_ignore_ascii_case(&login) {
                                pb.follow = Some(b);
                            }
                        }
                    }
                }
                Work::FollowedLive { list } => {
                    self.notify_busy = false;
                    let now_set: std::collections::HashSet<String> = list.iter().map(|(l, _, _)| l.to_lowercase()).collect();
                    if !self.notify_primed {
                        self.notify_primed = true;
                    } else {
                        for (login, title, game) in &list {
                            if !self.notify_seen.contains(&login.to_lowercase()) {
                                let name = if title.is_empty() { login.clone() } else { title.clone() };
                                let msg = if game.is_empty() { format!("{login} is live: {name}") } else { format!("{login} is live: {name} · {game}") };
                                self.store.toast(msg, now_ms);
                                crate::ui::animating();
                            }
                        }
                    }
                    self.notify_seen = now_set;
                }
                Work::PlayResolved { gen, result } => self.on_play_resolved(gen, result, addr, &mut out),
            }
        }

        // Publish the player view for the screens.
        self.player_view = self.build_player_view(now_ms);
        out
    }

    fn build_player_view(&self, _now_ms: u32) -> PlayerView {
        let Some(pb) = &self.playback else { return PlayerView::default() };
        let raw_phase = self.player.phase.clone();
        let phase = match raw_phase {
            Phase::Idle if pb.resolving => Phase::Loading,
            p => p,
        };
        let pos_s = self.player.position_s();
        let live = pb.arg.kind == PlayKind::Live;
        let dur_s = if live {
            0.0
        } else if self.player.duration_s() > 1.0 {
            self.player.duration_s()
        } else {
            pb.arg.duration_s as f64
        };
        let (mut qualities, live_quality) = if live { self.player.qualities() } else { (Vec::new(), String::new()) };
        if !live {
            if let Some(r) = &pb.resolved {
                qualities = r.variants.iter().map(|(n, h, _)| (n.clone(), *h)).collect();
                qualities.sort_by(|a, b| b.1.cmp(&a.1));
            }
        }
        let mut quality = pb.quality.clone();
        if live && pb.qpick.is_none() && !live_quality.is_empty() {
            quality = crate::work::quality_label(&live_quality);
        }
        let error = match &phase {
            Phase::Failed(e) => e.clone(),
            _ => self.player.error.clone(),
        };
        PlayerView {
            phase,
            paused: self.player.paused,
            target: Some(pb.arg.clone()),
            title: pb.title.clone(),
            channel: pb.arg.channel.clone(),
            channel_name: pb.channel_name.clone(),
            game: pb.game.clone(),
            avatar: pb.avatar.clone(),
            live,
            clip: pb.arg.kind == PlayKind::Clip,
            position_ms: (pos_s.max(0.0) * 1000.0) as u64,
            duration_ms: (dur_s.max(0.0) * 1000.0) as u64,
            qualities,
            quality,
            quality_pick: pb.qpick,
            error,
            follow: pb.follow,
            chat_available: pb.arg.kind != PlayKind::Clip,
            muted: pb.muted.clone(),
            speed: if live { 1.0 } else { self.player.rate },
        }
    }

    /// A worker job that loads a feed for `key`.
    fn spawn_feed(&mut self, from: MachineId, key: FeedKey, refresh: bool) {
        if key == FeedKey::Section(Section::History) {
            // History is local: build it from the store right here.
            let cards = self.store.feed_cards_for_history(&key);
            let mut data = FeedData::default();
            if !cards.is_empty() {
                data.shelves.push((String::new(), cards));
                data.grid = true;
            } else {
                data.message = Some((crate::i18n::tr("Nothing watched yet").into(), crate::i18n::tr("What you watch shows up here, with resume positions.").into()));
            }
            self.store.apply_feed(&key, data);
            return;
        }
        if refresh {
            self.store.feeds.remove(&key);
        } else if let Some(f) = self.store.feed(&key) {
            if f.loading || (f.error.is_none() && (f.loading || f.gen > 0 || !f.cards.is_empty() || f.message.is_some())) {
                if !f.loading && f.gen > 0 {
                    return;
                }
                if f.loading {
                    return;
                }
            }
        }
        self.store.mark_loading(&key);
        let epoch = self.feeds_epoch;
        let token = self.token.clone();
        let settings = self.store.settings.clone();
        let favorites = self.store.favorites.clone();
        let key2 = key.clone();
        self.spawn(from, "feed", move || {
            let result = work::load_feed(&key2, token.as_deref(), &settings, &favorites).map_err(|e| format!("{e:#}"));
            Work::Feed { epoch, key: key2, result }
        });
    }
}

fn ui_wake() {
    crate::ui::animating();
}

impl Rig<TwHost> for AppRig {
    fn split(&mut self) -> Split<'_, TwHost> {
        Split {
            mounter: &mut self.mounter,
            views: Views { store: &self.store, player: &self.player_view, signin: &self.signin, now_ms: self.now_ms, pip: self.pip && self.playback.is_some() },
            measure: &self.measure,
        }
    }

    fn deliver(&mut self, _to: MachineId, _msg: &Msg, _p: &CxParts<u32>, _fx: &mut Effects<'_, TwHost>) -> Handled {
        Handled::No
    }

    fn timer(&mut self, _o: MachineId, _id: TimerId, _p: &CxParts<u32>, _fx: &mut Effects<'_, TwHost>) {}

    fn app_fx(&mut self, from: MachineId, fx: AppFx, _p: &CxParts<u32>, out: &mut Effects<'_, TwHost>) {
        match fx {
            AppFx::Load(key) => self.spawn_feed(from, key, false),
            AppFx::Refresh(key) => self.spawn_feed(from, key, true),
            AppFx::Suggest(query) => {
                let q = query.trim().to_string();
                if q.is_empty() {
                    self.store.suggestions.clear();
                    self.store.suggestions_for.clear();
                    return;
                }
                if self.store.suggestions_for == q {
                    return;
                }
                self.store.suggestions_for = q.clone();
                let token = self.token.clone();
                self.spawn(from, "suggest", move || Work::Suggestions { query: q.clone(), list: work::suggestions(&q, token.as_deref()) });
            }
            AppFx::Toast(m) => self.store.toast(m, self.now_ms),
            AppFx::EditSettings(f) => {
                let lang_before = self.store.settings.language.clone();
                let fav_only_before = self.store.settings.favorites_only_live;
                f(&mut self.store.settings);
                self.store.settings.sanitize();
                self.store.settings.save();
                if self.store.settings.language != lang_before {
                    // Handled in drain (clears the cached feeds translated in the old language).
                }
                if self.store.settings.favorites_only_live != fav_only_before {
                    self.store.feeds.remove(&FeedKey::Section(Section::Favorites));
                }
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::SignInStart => {
                self.signin_cancel.store(true, Ordering::SeqCst);
                self.signin_cancel = Arc::new(AtomicBool::new(false));
                self.signin_run = self.signin_run.wrapping_add(1);
                let run = self.signin_run;
                self.signin = SignIn::Starting;
                let addr = self.next_addr(from);
                let done = self.done.clone();
                let cancel = self.signin_cancel.clone();
                let spawned = plx_base::task::spawn("signin", move || sign_in_worker(addr, done, cancel, run));
                if spawned.is_none() {
                    crate::log("signin: could not start the worker thread");
                }
            }
            AppFx::SignInCancel => self.signin_cancel.store(true, Ordering::SeqCst),
            AppFx::SignOut => {
                if let Some(pb) = &self.playback {
                    if self.store.signed_in && pb.arg.kind != PlayKind::Live {
                        // keep watching; nothing else to do
                    }
                }
                let _ = tw_core::profile::clear(crate::paths::data_dir());
                self.token = None;
                self.store.signed_in = false;
                self.store.account = None;
                self.account_changed();
                self.store.toast(crate::i18n::tr("Signed out."), self.now_ms);
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::Follow { login, channel_name, avatar, on } => {
                if !self.store.signed_in {
                    self.store.toast(crate::i18n::tr("Sign in to follow channels and save favorites."), self.now_ms);
                    return;
                }
                let l = login.to_lowercase();
                self.store.follow_state.insert(l.clone(), on);
                for f in self.store.feeds.values_mut() {
                    if let Some(ch) = &mut f.channel {
                        if ch.login.eq_ignore_ascii_case(&l) {
                            ch.followed = Some(on);
                        }
                    }
                }
                if let Some(pb) = &mut self.playback {
                    if pb.arg.channel.eq_ignore_ascii_case(&l) {
                        pb.follow = Some(on);
                    }
                }
                // Favorites carry the display name, avatar.
                let _ = (&channel_name, &avatar);
                let token = self.token.clone();
                let login2 = l.clone();
                self.spawn(from, "follow", move || {
                    let tw = work::client(token.as_deref());
                    let r = if on { tw_core::follow::follow_channel(&tw, &login2) } else { tw_core::follow::unfollow_channel(&tw, &login2) }.map_err(|e| format!("{e:#}"));
                    Work::Follow { login: login2, on, result: r }
                });
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::ToggleFavorite(fav) => {
                let add = self.store.toggle_favorite(fav);
                self.store.toast(crate::i18n::tr(if add { "Added to Favorites" } else { "Removed from Favorites" }), self.now_ms);
                self.store.feeds.remove(&FeedKey::Section(Section::Favorites));
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::RemoveFavorite(login) => {
                self.store.remove_favorite(&login);
                self.store.toast(crate::i18n::tr("Removed from Favorites"), self.now_ms);
                self.store.feeds.remove(&FeedKey::Section(Section::Favorites));
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::StartPlay(arg) => {
                self.play_from = Some(from);
                self.start_play(from, arg)
            }
            AppFx::StopPlay => self.stop_play(),
            AppFx::EnterPip => {
                if self.playback.is_some() {
                    self.pip = true;
                    crate::ui::animating();
                }
            }
            AppFx::TogglePause => {
                if self.playback.as_ref().is_some_and(|pb| pb.resolving) {
                    return;
                }
                if self.player.phase == Phase::Ended {
                    self.reload_play(Some(from));
                } else if self.player.active() {
                    self.player.toggle_pause();
                }
            }
            AppFx::SeekBy(delta) => {
                if self.playback.as_ref().is_some_and(|pb| pb.arg.kind != PlayKind::Live) && self.player.active() {
                    let to = (self.player.position_s() + delta).max(0.0);
                    self.player.seek(to);
                    self.store.chat.version = self.store.chat.version.wrapping_add(1);
                }
            }
            AppFx::SeekTo(secs) => {
                if self.playback.as_ref().is_some_and(|pb| pb.arg.kind != PlayKind::Live) && self.player.active() {
                    self.player.seek(secs);
                }
            }
            AppFx::SetQuality(q) => self.set_quality(q),
            AppFx::ToggleChat => self.toggle_chat(),
            AppFx::ToggleChatPause => self.toggle_chat_pause(),
            AppFx::SetSleep(mins) => {
                if mins == 0 {
                    self.store.sleep_until = None;
                    self.store.toast(crate::i18n::tr("No timer"), self.now_ms);
                } else {
                    self.store.sleep_until = Some(self.now_ms.wrapping_add(mins.saturating_mul(60_000)));
                    self.store.toast(crate::i18n::trf("Sleep timer: {} min", &[&mins.to_string()]), self.now_ms);
                }
            }
            AppFx::ReloadPlay => self.reload_play(Some(from)),
            AppFx::ClearHistory => {
                self.store.clear_history();
                self.store.feeds.remove(&FeedKey::Section(Section::History));
                self.store.toast(crate::i18n::tr("Watch history cleared"), self.now_ms);
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::RemoveHistory { kind, id } => {
                self.store.forget_history(&kind, &id);
                self.store.feeds.remove(&FeedKey::Section(Section::History));
                self.store.toast(crate::i18n::tr("Removed from history"), self.now_ms);
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::ChatDraft(text) => {
                self.store.chat.draft = text.chars().take(500).collect();
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::SetChatOptions(open) => {
                self.store.chat_options_open = open && self.playback.is_some();
                crate::ui::animating();
                out.invalidate(plx_machine::present::Provenance::Input);
            }
            AppFx::SwitchChannel(d) => self.switch_channel(d),
            AppFx::ToggleChatSide => self.toggle_chat_side(),
            AppFx::CycleChatLayout => self.cycle_chat_layout(),
            AppFx::CycleSpeed => self.cycle_speed(),
            AppFx::SaveLiveBookmark => self.save_live_bookmark(),
            AppFx::SetChannelQueue(queue, pos) => {
                self.channel_queue = queue;
                self.channel_pos = pos;
            }
            AppFx::SendChat(text) => {
                let text: String = text.trim().chars().take(500).collect();
                if text.is_empty() {
                    return;
                }
                let live = self.playback.as_ref().is_some_and(|pb| pb.arg.kind == PlayKind::Live);
                let sent = if self.store.signed_in && live && self.store.chat.open {
                    self.chat.as_ref().is_some_and(|h| h.send(&text))
                } else {
                    false
                };
                if sent {
                    self.store.chat.draft.clear();
                    crate::ui::animating();
                } else {
                    self.store.toast(crate::i18n::tr("Couldn't send the message").to_string(), self.now_ms);
                }
                out.invalidate(plx_machine::present::Provenance::Input);
            }
        }
    }

    fn log(&mut self, line: &str) {
        plx_base::eventlog::log(line);
    }

    fn prepare(&mut self, b: &mut Budget, present: &mut Present) {
        crate::images::prepare(b, present);
    }

    fn ls2_pump(&mut self) {
        crate::wl::ls2_pump();
    }

    fn opaque_route(&mut self, _video_plane_bound: bool) {}

    fn clear_opaque_region(&mut self) {
        crate::wl::clear_opaque_region();
    }

    fn now_us(&self) -> u64 {
        crate::now_us()
    }

    fn back_at_root(&mut self) {
        plx_platform::tv::home::go_home();
    }
}

/// The sign-in worker: device code -> shown by the sign-in screen -> poll until the viewer approves.
fn sign_in_worker(addr: Addr, done: Arc<Mutex<Vec<Done>>>, cancel: Arc<AtomicBool>, run: u32) {
    let post = |w: Work| {
        done.lock().unwrap_or_else(|e| e.into_inner()).push((addr, w));
        plx_machine::present::wake_from_worker();
    };
    let tw = work::client(None);
    let code = match tw_core::auth::device_start(&tw) {
        Ok(c) => c,
        Err(e) => {
            post(Work::SignInFailed { run, error: format!("{e:#}") });
            return;
        }
    };
    post(Work::SignInCode { run, user_code: code.user_code.clone(), url: code.verification_uri.clone() });
    let mut slow = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(if slow { 8 } else { code.interval.max(3) }));
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        match tw_core::auth::device_poll(&tw, &code.device_code) {
            Ok(tw_core::auth::Poll::Pending) => slow = false,
            Ok(tw_core::auth::Poll::SlowDown) => slow = true,
            Ok(tw_core::auth::Poll::Token(token)) => {
                let tw2 = work::client(Some(&token));
                match tw_core::auth::current_user(&tw2) {
                    Ok(login) => {
                        if let Err(e) = tw_core::profile::save(crate::paths::data_dir(), &token, &login) {
                            post(Work::SignInFailed { run, error: format!("saving the sign-in: {e}") });
                        } else {
                            post(Work::SignInDone { run, login });
                        }
                    }
                    Err(e) => post(Work::SignInFailed { run, error: format!("{e:#}") }),
                }
                return;
            }
            Err(e) => {
                post(Work::SignInFailed { run, error: format!("{e:#}") });
                return;
            }
        }
    }
}
