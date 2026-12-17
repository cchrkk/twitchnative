//! The app's view state: feeds, favorites, watch history, chat messages and the selected settings.

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

pub const FAVORITES_FILE: &str = "favorites.json";
pub const HISTORY_FILE: &str = "history.json";
pub const HISTORY_KEPT: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Section {
    Home,
    Following,
    Favorites,
    History,
    Browse,
}

impl Section {
    pub const ALL: &'static [Section] = &[Section::Home, Section::Following, Section::Favorites, Section::History, Section::Browse];

    pub fn key(self) -> &'static str {
        match self {
            Section::Home => "home",
            Section::Following => "following",
            Section::Favorites => "favorites",
            Section::History => "history",
            Section::Browse => "browse",
        }
    }

    pub fn from_key(k: &str) -> Option<Section> {
        Section::ALL.iter().copied().find(|s| s.key() == k)
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Home => "Home",
            Section::Following => "Following",
            Section::Favorites => "Favorites",
            Section::History => "History",
            Section::Browse => "Browse",
        }
    }

    /// Sections that need a signed-in Twitch account for their content.
    pub fn needs_account(self) -> bool {
        matches!(self, Section::Following)
    }
}

/// A page whose content comes from a feed in the store.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FeedKey {
    Section(Section),
    Category(String),
    Channel(String),
    Search(String),
}

/// What activating a card does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Live { login: String, title: String, channel_name: String, game: String, viewers: u64 },
    Vod { id: String, title: String, channel: String, channel_name: String, game: String, duration_s: u64 },
    Clip { slug: String, title: String, channel: String, channel_name: String, game: String, duration_s: u64 },
    Category { name: String, display: String, viewers: u64 },
    Channel { login: String, display: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub elem: u32,
    pub target: Target,
    pub title: String,
    pub detail: String,
    pub thumb: String,
    pub badge: Option<String>,
    pub live: bool,
    pub progress: Option<u8>,
    /// Channel card shown dimmed (not live / offline).
    pub offline: bool,
}

/// A player request: what to play and the metadata the HUD shows at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayArg {
    pub kind: PlayKind,
    pub id: String,
    pub channel: String,
    pub channel_name: String,
    pub title: String,
    pub game: String,
    pub avatar: String,
    /// Thumbnail to keep in the history card.
    pub thumb: String,
    pub duration_s: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayKind {
    Live,
    Vod,
    Clip,
}

/// A string value for `key` in a raw launch-parameters JSON payload, without a
/// full JSON parse (the payload is the system launch envelope around `parameters`).
fn launch_str_param<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let at = raw.find(&pat)? + pat.len();
    let rest = raw[at..].trim_start().strip_prefix(':')?.trim_start();
    let inner = rest.strip_prefix('"')?;
    let end = inner.find('"')?;
    Some(&inner[..end])
}

/// A numeric value for `key` (quoted or bare) in a raw launch-parameters payload.
fn launch_num_param(raw: &str, key: &str) -> Option<String> {
    if let Some(v) = launch_str_param(raw, key) {
        return (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())).then(|| v.to_string());
    }
    let pat = format!("\"{key}\"");
    let at = raw.find(&pat)? + pat.len();
    let rest = raw[at..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then_some(digits)
}

/// Deep link from launch parameters: `{"channel":"lirik"}` (or `stream`/`login`)
/// opens that live channel, `{"vod":1199379108}` (or `vodId`) opens that VOD.
pub fn launch_play_arg(raw: &str) -> Option<PlayArg> {
    for key in ["channel", "stream", "login"] {
        if let Some(login) = launch_str_param(raw, key) {
            let login = login.trim().to_lowercase();
            if !login.is_empty()
                && login.len() <= 25
                && login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Some(PlayArg {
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
    for key in ["vod", "vodId", "vod_id", "videoId"] {
        if let Some(id) = launch_num_param(raw, key) {
            return Some(PlayArg {
                kind: PlayKind::Vod,
                id,
                channel: String::new(),
                channel_name: String::new(),
                title: String::new(),
                game: String::new(),
                avatar: String::new(),
                thumb: String::new(),
                duration_s: 0,
            });
        }
    }
    None
}

impl Card {
    pub fn play_arg(&self) -> Option<PlayArg> {
        match &self.target {
            Target::Live { login, title, channel_name, game, viewers } => Some(PlayArg {
                kind: PlayKind::Live,
                id: login.clone(),
                channel: login.clone(),
                channel_name: channel_name.clone(),
                title: title.clone(),
                game: game.clone(),
                avatar: String::new(),
                thumb: self.thumb.clone(),
                duration_s: 0,
            }),
            Target::Vod { id, title, channel, channel_name, game, duration_s } => Some(PlayArg {
                kind: PlayKind::Vod,
                id: id.clone(),
                channel: channel.clone(),
                channel_name: channel_name.clone(),
                title: title.clone(),
                game: game.clone(),
                avatar: String::new(),
                thumb: self.thumb.clone(),
                duration_s: *duration_s,
            }),
            Target::Clip { slug, title, channel, channel_name, game, duration_s } => Some(PlayArg {
                kind: PlayKind::Clip,
                id: slug.clone(),
                channel: channel.clone(),
                channel_name: channel_name.clone(),
                title: title.clone(),
                game: game.clone(),
                avatar: String::new(),
                thumb: self.thumb.clone(),
                duration_s: *duration_s,
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub title: String,
    pub range: Range<usize>,
}

/// A channel page's header.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelHeader {
    pub login: String,
    pub display_name: String,
    pub avatar: String,
    pub followers: u64,
    pub live: bool,
    pub followed: Option<bool>,
    pub game: String,
    pub title: String,
    pub viewers: u64,
}

/// One loaded page: a grid of cards (no shelves) or titled shelves of cards.
#[derive(Clone, Debug, Default)]
pub struct Feed {
    pub title: Option<String>,
    pub channel: Option<ChannelHeader>,
    pub cards: Vec<Card>,
    pub shelves: Vec<Shelf>,
    pub loading: bool,
    pub error: Option<String>,
    /// A friendly empty-state message (headline, line under it) overriding the generic one.
    pub message: Option<(String, String)>,
    pub gen: u32,
}

impl Feed {
    pub fn has_shelves(&self) -> bool {
        !self.shelves.is_empty()
    }
}

/// A page as the worker loaded it.
#[derive(Clone, Debug, Default)]
pub struct FeedData {
    pub title: Option<String>,
    pub channel: Option<ChannelHeader>,
    pub shelves: Vec<(String, Vec<Card>)>,
    /// A plain grid of cards (no shelf headings) even though shelves carry the cards.
    pub grid: bool,
    pub message: Option<(String, String)>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Favorite {
    pub login: String,
    pub display: String,
    #[serde(default)]
    pub avatar: String,
}

/// A live position saved for the past broadcast of that stream (the archive's resume point).
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct LiveBookmark {
    pub login: String,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub thumb: String,
    /// When the live broadcast started (unix ms), from Twitch's stream createdAt.
    #[serde(default)]
    pub stream_started_ms: u64,
    /// Offset into the broadcast (unix now - stream started) to resume the VOD at.
    #[serde(default)]
    pub position_ms: u64,
    /// The recording video id announced by Twitch while live, when known.
    #[serde(default)]
    pub archive_id: Option<String>,
    #[serde(default)]
    pub saved_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    /// `live`, `vod` or `clip`.
    pub kind: String,
    pub id: String,
    pub title: String,
    pub channel: String,
    pub channel_name: String,
    pub game: String,
    #[serde(default)]
    pub thumb: String,
    #[serde(default)]
    pub duration_s: u64,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub updated_at: u64,
}

impl HistoryEntry {
    pub fn key(&self) -> (String, String) {
        (self.kind.clone(), self.id.clone())
    }

    pub fn progress_pct(&self) -> Option<u8> {
        if self.kind == "live" || self.duration_s == 0 {
            return None;
        }
        let total = self.duration_s * 1000;
        if self.position_ms < 10_000 || self.position_ms + 30_000 >= total {
            return None;
        }
        Some(((self.position_ms.min(total) * 100 / total) as u8).clamp(1, 100))
    }
}

/// One line in the chat panel.
#[derive(Clone, Debug)]
pub enum ChatEntry {
    Msg {
        id: String,
        login: String,
        name: String,
        color: [f32; 3],
        badges: Vec<TwBadge>,
        parts: Vec<tw_core::chatmsg::Segment>,
        ts_ms: u64,
        action: bool,
        /// System notice (sub, resub, raid, ...): drawn in a highlight colour.
        notice: bool,
        /// Removed by a moderator (CLEARMSG / clear chat for a user): drawn grey when kept.
        deleted: bool,
    },
    Info(String),
}

#[derive(Clone, Debug)]
pub struct TwBadge {
    pub set_id: String,
    pub version: String,
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub struct ChatView {
    pub open: bool,
    pub available: bool,
    /// `""` hidden, or a status key: "Connecting…", "Connected", "Reconnecting…".
    pub status: String,
    pub entries: Vec<ChatEntry>,
    pub unread: u32,
    /// Bumped on every change (the panel redraws on it).
    pub version: u32,
    pub read_only: bool,
    /// Message being composed in the chat input bar / keyboard overlay.
    pub draft: String,
    /// Chat paused from the player options: incoming messages are dropped (not
    /// queued) until resumed, like S0undTV's pause chat.
    pub paused: bool,
}

/// The raiding channel's login from a raid notice entry ("420 raiders from
/// viewer10 have joined!"), if this entry is one.
pub fn raid_target_login(entry: &ChatEntry) -> Option<String> {
    let ChatEntry::Msg { notice, parts, .. } = entry else { return None };
    if !notice {
        return None;
    }
    let mut text = String::new();
    for p in parts {
        match p {
            tw_core::chatmsg::Segment::Text(t) | tw_core::chatmsg::Segment::Highlight(t) | tw_core::chatmsg::Segment::Link(t) => text.push_str(t),
            tw_core::chatmsg::Segment::Emote(e) => text.push_str(&e.name),
        }
    }
    let from = text.find("raiders from ")? + "raiders from ".len();
    let rest = &text[from..];
    let end = rest.find(" have joined")?;
    let login = rest[..end].trim().to_lowercase();
    if !login.is_empty() && login.len() <= 25 && login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        Some(login)
    } else {
        None
    }
}

impl ChatView {
    pub fn push(&mut self, e: ChatEntry) {
        if let ChatEntry::Msg { id, .. } = &e {
            if !id.is_empty() {
                self.entries.retain(|x| !matches!(x, ChatEntry::Msg { id: i, .. } if i == id));
            }
        }
        self.entries.push(e);
        if self.entries.len() > 250 {
            let cut = self.entries.len() - 250;
            self.entries.drain(..cut);
        }
        self.version = self.version.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.version = self.version.wrapping_add(1);
    }

    pub fn reset(&mut self) {
        *self = ChatView { open: self.open, ..Default::default() };
    }
}

/// One of the four colour buttons' actions (red, green, yellow, blue).
pub const COLOR_ACTIONS: [&str; 8] = ["none", "search", "chat", "favorites", "settings", "play pause", "screen off", "history"];

pub struct Store {
    pub settings: Settings,
    pub signed_in: bool,
    pub account: Option<String>,
    pub feeds: HashMap<FeedKey, Feed>,
    pub suggestions: Vec<tw_core::browse::Suggestion>,
    /// The query the suggestions are for.
    pub suggestions_for: String,
    pub favorites: Vec<Favorite>,
    pub history: Vec<HistoryEntry>,
    /// Live positions saved to resume their past broadcast later.
    pub live_bookmarks: Vec<LiveBookmark>,
    /// Follow state learned from channel pages and Follow presses: login -> followed.
    pub follow_state: HashMap<String, bool>,
    /// The many-unfollowed toggle? (reserved)
    pub toast: Option<(String, u32)>,
    pub chat: ChatView,
    /// The in-player chat options panel is open over the playing picture.
    pub chat_options_open: bool,
    pub favorites_rev: u32,
    pub history_rev: u32,
    pub next_elem: u32,
    /// Version bumped when the account changes (stale worker answers are dropped).
    pub account_epoch: u64,
    /// Sleep timer deadline in app time (ms), when set.
    pub sleep_until: Option<u32>,
}

impl Store {
    pub fn new(settings: Settings) -> Store {
        let mut s = Store {
            settings,
            signed_in: false,
            account: None,
            feeds: HashMap::new(),
            suggestions: Vec::new(),
            suggestions_for: String::new(),
            favorites: Vec::new(),
            history: Vec::new(),
            live_bookmarks: Vec::new(),
            follow_state: HashMap::new(),
            toast: None,
            chat: ChatView::default(),
            chat_options_open: false,
            favorites_rev: 0,
            history_rev: 0,
            next_elem: 1,
            account_epoch: 0,
            sleep_until: None,
        };
        s.favorites = crate::paths::read_json(FAVORITES_FILE).unwrap_or_default();
        s.history = crate::paths::read_json(HISTORY_FILE).unwrap_or_default();
        s.history.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        s.live_bookmarks = crate::paths::read_json("live-bookmarks.json").unwrap_or_default();
        s
    }

    pub fn feed(&self, key: &FeedKey) -> Option<&Feed> {
        self.feeds.get(key)
    }

    pub fn mark_loading(&mut self, key: &FeedKey) {
        let f = self.feeds.entry(key.clone()).or_default();
        f.loading = true;
        f.error = None;
    }

    pub fn fail(&mut self, key: &FeedKey, err: String) {
        let f = self.feeds.entry(key.clone()).or_default();
        f.loading = false;
        f.error = Some(err);
        f.gen = f.gen.wrapping_add(1);
    }

    /// Replaces a feed with freshly loaded data, assigning stable element ids and filling known
    /// resume progress into past-broadcast cards.
    pub fn apply_feed(&mut self, key: &FeedKey, data: FeedData) {
        let mut cards: Vec<Card> = Vec::new();
        let mut shelves: Vec<Shelf> = Vec::new();
        for (title, mut cs) in data.shelves {
            if cs.is_empty() {
                continue;
            }
            for c in cs.iter_mut() {
                self.prepare_card(c);
            }
            let start = cards.len();
            cards.extend(cs);
            if !data.grid {
                shelves.push(Shelf { title, range: start..cards.len() });
            }
        }
        let prev_gen = self.feeds.get(key).map_or(0, |f| f.gen);
        self.feeds.insert(
            key.clone(),
            Feed { title: data.title, channel: data.channel, cards, shelves, loading: false, error: None, message: data.message, gen: prev_gen.wrapping_add(1) },
        );
    }

    /// Gives a card its element id and fills the local resume progress of a past broadcast / clip.
    pub fn prepare_card(&mut self, c: &mut Card) {
        if c.elem == 0 {
            self.next_elem = self.next_elem.wrapping_add(1).max(1);
            c.elem = self.next_elem;
        }
        if let Target::Vod { id, .. } | Target::Clip { slug: id, .. } = &c.target {
            let kind = if matches!(c.target, Target::Clip { .. }) { "clip" } else { "vod" };
            if let Some(h) = self.history.iter().find(|h| h.kind == kind && &h.id == id) {
                if c.progress.is_none() {
                    c.progress = h.progress_pct();
                }
            }
        }
    }

    /// Cards of "Continue watching" (for Home's first shelf).
    pub fn continue_cards(&mut self) -> Vec<Card> {
        let entries: Vec<HistoryEntry> = self.continue_watching().into_iter().cloned().collect();
        let mut cards: Vec<Card> = entries
            .into_iter()
            .filter_map(|h| {
                if h.kind != "vod" {
                    return None;
                }
                let pct = h.progress_pct();
                let mut c = Card {
                    elem: 0,
                    target: Target::Vod {
                        id: h.id.clone(),
                        title: h.title.clone(),
                        channel: h.channel.clone(),
                        channel_name: h.channel_name.clone(),
                        game: h.game.clone(),
                        duration_s: h.duration_s,
                    },
                    title: if h.title.is_empty() { h.channel_name.clone() } else { h.title.clone() },
                    detail: format!("{} \u{00B7} {}", h.channel_name, h.game),
                    thumb: h.thumb.clone(),
                    badge: (h.duration_s > 0).then(|| fmt_clock(h.duration_s)),
                    live: false,
                    progress: pct,
                    offline: false,
                };
                self.prepare_card(&mut c);
                Some(c)
            })
            .collect();
        cards.truncate(12);
        cards
    }

    pub fn card(&self, feed: &FeedKey, elem: u32) -> Option<&Card> {
        self.feeds.get(feed)?.cards.iter().find(|c| c.elem == elem)
    }

    pub fn toast(&mut self, msg: impl Into<String>, now_ms: u32) {
        self.toast = Some((msg.into(), now_ms.wrapping_add(3200)));
    }

    pub fn expire_toast(&mut self, now_ms: u32) {
        if let Some((_, until)) = &self.toast {
            if now_ms.wrapping_sub(*until) < 0x8000_0000 && now_ms != *until {
                // now is past `until` (wrapping-safe compare)
                if (now_ms.wrapping_sub(*until) as i32) > 0 {
                    self.toast = None;
                }
            }
        }
    }

    pub fn is_favorite(&self, login: &str) -> bool {
        self.favorites.iter().any(|f| f.login.eq_ignore_ascii_case(login))
    }

    /// Adds or removes a favorite locally (returns true when it is a favorite now).
    pub fn toggle_favorite(&mut self, fav: Favorite) -> bool {
        let i = self.favorites.iter().position(|f| f.login.eq_ignore_ascii_case(&fav.login));
        let add = i.is_none();
        if let Some(i) = i {
            self.favorites.remove(i);
        } else if self.favorites.len() < 1000 {
            self.favorites.push(fav);
        }
        self.save_favorites();
        add
    }

    pub fn remove_favorite(&mut self, login: &str) {
        self.favorites.retain(|f| !f.login.eq_ignore_ascii_case(login));
        self.save_favorites();
    }

    pub fn save_favorites(&mut self) {
        self.favorites_rev = self.favorites_rev.wrapping_add(1);
        crate::paths::write_json(FAVORITES_FILE, &self.favorites);
    }

    pub fn save_live_bookmark(&mut self, b: LiveBookmark) {
        self.live_bookmarks.retain(|x| !x.login.eq_ignore_ascii_case(&b.login));
        self.live_bookmarks.insert(0, b);
        self.live_bookmarks.truncate(40);
        crate::paths::write_json("live-bookmarks.json", &self.live_bookmarks);
    }

    /// A bookmark matching the past broadcast just opened (same channel and recording id or
    /// broadcast start within a few minutes). Removed once consumed.
    pub fn take_live_bookmark(&mut self, login: &str, vod_id: &str, vod_started_ms: u64) -> Option<LiveBookmark> {
        let i = self.live_bookmarks.iter().position(|b| {
            b.login.eq_ignore_ascii_case(login)
                && (b.archive_id.as_deref() == Some(vod_id)
                    || (b.stream_started_ms > 0 && vod_started_ms > 0 && b.stream_started_ms.abs_diff(vod_started_ms) <= 15 * 60 * 1000))
        })?;
        let b = self.live_bookmarks.remove(i);
        crate::paths::write_json("live-bookmarks.json", &self.live_bookmarks);
        Some(b)
    }

    /// Notes what played/was watched locally; past broadcasts keep their position.
    pub fn record_history(&mut self, mut entry: HistoryEntry) {
        entry.updated_at = now_unix_ms();
        let i = self.history.iter().position(|h| h.key() == entry.key());
        if let Some(i) = i {
            let old = self.history.remove(i);
            if entry.position_ms == 0 {
                entry.position_ms = old.position_ms;
            }
            if entry.thumb.is_empty() {
                entry.thumb = old.thumb;
            }
            if entry.title.is_empty() {
                entry.title = old.title;
            }
        }
        self.history.insert(0, entry);
        self.history.truncate(HISTORY_KEPT);
        self.save_history();
    }

    pub fn update_history_position(&mut self, kind: &str, id: &str, position_ms: u64) {
        let Some(h) = self.history.iter_mut().find(|h| h.kind == kind && h.id == id) else { return };
        h.position_ms = position_ms;
        self.save_history();
    }

    pub fn forget_history(&mut self, kind: &str, id: &str) {
        self.history.retain(|h| !(h.kind == kind && h.id == id));
        self.save_history();
    }

    pub fn save_history(&mut self) {
        self.history_rev = self.history_rev.wrapping_add(1);
        crate::paths::write_json(HISTORY_FILE, &self.history);
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save_history();
    }

    /// Past broadcasts to resume, newest first.
    pub fn continue_watching(&self) -> Vec<&HistoryEntry> {
        self.history.iter().filter(|h| h.progress_pct().is_some()).take(12).collect()
    }

    pub fn feed_cards_for_history(&self, key: &FeedKey) -> Vec<Card> {
        if key != &FeedKey::Section(Section::History) {
            return Vec::new();
        }
        self.history
            .iter()
            .take(48)
            .map(|h| {
                let (target, live) = match h.kind.as_str() {
                    "live" => (
                        Target::Live {
                            login: h.channel.clone(),
                            title: h.title.clone(),
                            channel_name: h.channel_name.clone(),
                            game: h.game.clone(),
                            viewers: 0,
                        },
                        true,
                    ),
                    "clip" => (
                        Target::Clip {
                            slug: h.id.clone(),
                            title: h.title.clone(),
                            channel: h.channel.clone(),
                            channel_name: h.channel_name.clone(),
                            game: h.game.clone(),
                            duration_s: h.duration_s,
                        },
                        false,
                    ),
                    _ => (
                        Target::Vod {
                            id: h.id.clone(),
                            title: h.title.clone(),
                            channel: h.channel.clone(),
                            channel_name: h.channel_name.clone(),
                            game: h.game.clone(),
                            duration_s: h.duration_s,
                        },
                        false,
                    ),
                };
                Card {
                    elem: 0,
                    target,
                    title: if h.title.is_empty() { h.channel_name.clone() } else { h.title.clone() },
                    detail: if h.kind == "live" {
                        format!("{} · {}", h.channel_name, if h.game.is_empty() { "Offline".into() } else { h.game.clone() })
                    } else {
                        format!("{} · {}", h.channel_name, if h.game.is_empty() { h.kind.clone() } else { h.game.clone() })
                    },
                    thumb: h.thumb.clone(),
                    badge: if h.kind == "live" {
                        Some(crate::i18n::tr("LIVE").into())
                    } else if h.duration_s > 0 {
                        Some(fmt_clock(h.duration_s))
                    } else {
                        None
                    },
                    live,
                    progress: h.progress_pct(),
                    offline: false,
                }
            })
            .collect()
    }
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// 1,234,567 style count with thousands separators.
pub fn full_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 1234 -> "1.2K", 1234567 -> "1.2M" (viewers shorthand).
pub fn short_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{}K", n / 1000)
    } else if n >= 1000 {
        format!("{:.1}K", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

pub fn viewers_text(n: u64) -> String {
    format!("{} {}", short_count(n), crate::i18n::tr("viewers"))
}

/// 3:40:15 / 7:05 clock.
pub fn fmt_clock(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, (seconds / 60) % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// Milliseconds as 3:40:15 / 7:05.
pub fn fmt_clock_ms(ms: u64) -> String {
    fmt_clock(ms / 1000)
}

/// "2 h ago" style age from a Unix timestamp in milliseconds.
pub fn ago_ms(updated_ms: u64, now_ms: u64) -> String {
    let secs = now_ms.saturating_sub(updated_ms) / 1000;
    if secs < 60 {
        "just now".into()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_clock() {
        assert_eq!(full_count(1234567), "1,234,567");
        assert_eq!(short_count(999), "999");
        assert_eq!(short_count(1500), "1.5K");
        assert_eq!(short_count(12345), "12K");
        assert_eq!(short_count(2_500_000), "2.5M");
        assert_eq!(fmt_clock(65), "1:05");
        assert_eq!(fmt_clock(3725), "1:02:05");
    }

    #[test]
    fn history_progress_only_mid_video() {
        let mk = |pos, dur| HistoryEntry {
            kind: "vod".into(),
            id: "1".into(),
            title: "t".into(),
            channel: "c".into(),
            channel_name: "C".into(),
            game: "G".into(),
            thumb: String::new(),
            duration_s: dur,
            position_ms: pos,
            updated_at: 0,
        };
        assert_eq!(mk(5_000, 3600).progress_pct(), None);
        assert_eq!(mk(3_600_000, 3600).progress_pct(), None, "near the end counts as watched");
        assert_eq!(mk(1_800_000, 3600).progress_pct(), Some(50));
    }

    #[test]
    fn applying_feed_assigns_unique_elems_and_progress() {
        let mut dir = std::env::temp_dir().join(format!("twn-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::paths::set_data_dir(dir.clone());
        let mut st = Store::new(Settings::default());
        st.record_history(HistoryEntry {
            kind: "vod".into(),
            id: "v1".into(),
            title: "Title".into(),
            channel: "c".into(),
            channel_name: "C".into(),
            game: "G".into(),
            thumb: String::new(),
            duration_s: 1000,
            position_ms: 500_000,
            updated_at: 0,
        });
        let mk_card = || Card {
            elem: 0,
            target: Target::Vod { id: "v1".into(), title: "Title".into(), channel: "c".into(), channel_name: "C".into(), game: "G".into(), duration_s: 1000 },
            title: "Title".into(),
            detail: "C · G".into(),
            thumb: String::new(),
            badge: None,
            live: false,
            progress: None,
            offline: false,
        };
        let key = FeedKey::Section(Section::History);
        st.apply_feed(&key, FeedData { shelves: vec![("Row".into(), vec![mk_card(), mk_card()])], ..Default::default() });
        let f = st.feed(&key).unwrap();
        assert_eq!(f.cards.len(), 2);
        assert_ne!(f.cards[0].elem, f.cards[1].elem);
        assert_eq!(f.cards[0].progress, Some(50));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_params_open_a_channel_or_vod() {
        let live = launch_play_arg(r#"{"event":"launch","parameters":{"channel":"Lirik"}}"#).unwrap();
        assert_eq!(live.kind, PlayKind::Live);
        assert_eq!(live.channel, "lirik");

        let vod = launch_play_arg(r#"{"parameters":{"vodId":1199379108}}"#).unwrap();
        assert_eq!(vod.kind, PlayKind::Vod);
        assert_eq!(vod.id, "1199379108");

        let vod2 = launch_play_arg(r#"{"parameters":{"vod":"42"}}"#).unwrap();
        assert_eq!(vod2.id, "42");

        assert!(launch_play_arg(r#"{"event":"launch","parameters":{}}"#).is_none());
        assert!(launch_play_arg(r#"{"parameters":{"channel":"not a login!"}}"#).is_none());
        assert!(launch_play_arg("").is_none());
    }

    #[test]
    fn raid_notice_gives_the_target_login() {
        let raid = ChatEntry::Msg {
            id: "1".into(),
            login: "viewer10".into(),
            name: "viewer10".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text("420 raiders from Viewer10 have joined!".into())],
            ts_ms: 0,
            action: false,
            notice: true,deleted: false,
        };
        assert_eq!(raid_target_login(&raid).as_deref(), Some("viewer10"));

        let plain = ChatEntry::Msg {
            id: "1".into(),
            login: "viewer10".into(),
            name: "viewer10".into(),
            color: [1.0, 1.0, 1.0],
            badges: Vec::new(),
            parts: vec![tw_core::chatmsg::Segment::Text("420 raiders from Viewer10 have joined!".into())],
            ts_ms: 0,
            action: false,
            notice: false,deleted: false,
        };
        assert_eq!(raid_target_login(&plain), None, "only notices can be raids");
        assert_eq!(raid_target_login(&ChatEntry::Info("x".into())), None);
    }
}
