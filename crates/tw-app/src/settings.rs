//! User settings, saved to `settings.json` in the data folder. Unknown or missing keys fall back to
//! the defaults below, so an older file keeps working after an update.

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "settings.json";
/// Maximum search queries remembered (newest first).
pub const SEARCHES_KEPT: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Interface language code (`en`, `it`).
    pub language: String,
    /// Sidebar section opened at start (`home`, `following`, `favorites`, `history`, `browse`).
    pub start_page: String,
    /// Accent colour name (`purple`, `red`, `blue`, `green`, `orange`, `pink`).
    pub accent: String,
    /// Cards per row (3, 4, 5) on grid pages and shelves.
    pub card_columns: u8,
    /// Title and channel / category / viewers under every thumbnail (SmartTube style).
    pub titles_under: bool,
    /// True black page background (OLED).
    pub black_background: bool,
    /// Clock (time and date) in the top-right of list pages.
    pub clock_on_pages: bool,
    /// Left from the leftmost card opens the sidebar.
    pub left_opens_sidebar: bool,
    /// Highest stream / video quality to pick (height in pixels: 1080, 720, 480, 360, 160).
    pub quality_cap: u32,
    /// Show a short notice when a commercial break is skipped.
    pub ads_notice: bool,
    /// Resume past broadcasts (VODs) where they were left.
    pub resume_vods: bool,
    /// Keep the video playing in a mini player when leaving the player (BACK) to browse.
    pub pip_enabled: bool,
    /// Open the chat beside the video when the player starts.
    pub chat_enabled: bool,
    /// Chat over the video (true) or beside it, shrinking the picture (false).
    pub chat_overlay: bool,
    /// A single scrolling line along the bottom of the video instead of a chat panel.
    pub chat_ticker: bool,
    /// Chat on the right (true) or left (false).
    pub chat_right: bool,
    /// Chat panel at the top (true) or bottom (false) of its side.
    pub chat_top: bool,
    /// Chat text / width size: 0 small, 1 medium, 2 large.
    pub chat_size: u8,
    /// Chat panel height: 0 full, 1 75 %, 2 55 %, 3 40 %.
    pub chat_height: u8,
    /// Chat panel background (`dark`, `black`, `accent`, `blue`, `green`, `red`).
    pub chat_bg: String,
    /// Chat panel background opacity (0..=100).
    pub chat_opacity: u8,
    /// Show HH:MM on chat messages.
    pub chat_timestamps: bool,
    /// Show badges (moderator, subscriber, ...) before chat names.
    pub chat_badges: bool,
    /// Show emote pictures in chat.
    pub chat_emotes: bool,
    /// Switch to the raiding channel automatically when a raid arrives.
    pub raid_follow: bool,
    /// Sidebar entries shown (all eight by default).
    pub sidebar_account: bool,
    pub sidebar_search: bool,
    pub sidebar_home: bool,
    pub sidebar_following: bool,
    pub sidebar_favorites: bool,
    pub sidebar_history: bool,
    pub sidebar_browse: bool,
    pub sidebar_settings: bool,
    /// Favorites shows only channels live now.
    pub favorites_only_live: bool,
    /// Recent search queries, newest first.
    pub search_history: Vec<String>,
}

/// Chat background choices, in Settings cycle order.
pub const CHAT_BACKGROUNDS: [&str; 6] = ["dark", "black", "accent", "blue", "green", "red"];
/// Chat panel height choices as a share of 1080 px.
pub const CHAT_HEIGHTS: [f32; 4] = [1.0, 0.78, 0.58, 0.42];
/// Chat background labels (English source strings; translated in the UI).
pub fn chat_bg_title(name: &str) -> &'static str {
    match name {
        "black" => "Black",
        "accent" => "Accent",
        "blue" => "Blue",
        "green" => "Green",
        "red" => "Red",
        _ => "Dark",
    }
}

/// One sidebar entry the viewer can show or hide in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SidebarSlot {
    Account,
    Search,
    Home,
    Following,
    Favorites,
    History,
    Browse,
    Settings,
}

pub const SIDEBAR_SLOTS: [SidebarSlot; 8] = [
    SidebarSlot::Account,
    SidebarSlot::Search,
    SidebarSlot::Home,
    SidebarSlot::Following,
    SidebarSlot::Favorites,
    SidebarSlot::History,
    SidebarSlot::Browse,
    SidebarSlot::Settings,
];

impl SidebarSlot {
    pub fn label(self) -> &'static str {
        match self {
            SidebarSlot::Account => "Account",
            SidebarSlot::Search => "Search",
            SidebarSlot::Home => "Home",
            SidebarSlot::Following => "Following",
            SidebarSlot::Favorites => "Favorites",
            SidebarSlot::History => "History",
            SidebarSlot::Browse => "Browse",
            SidebarSlot::Settings => "Settings",
        }
    }

    pub fn get(self, s: &Settings) -> bool {
        match self {
            SidebarSlot::Account => s.sidebar_account,
            SidebarSlot::Search => s.sidebar_search,
            SidebarSlot::Home => s.sidebar_home,
            SidebarSlot::Following => s.sidebar_following,
            SidebarSlot::Favorites => s.sidebar_favorites,
            SidebarSlot::History => s.sidebar_history,
            SidebarSlot::Browse => s.sidebar_browse,
            SidebarSlot::Settings => s.sidebar_settings,
        }
    }

    pub fn set(self, s: &mut Settings, v: bool) {
        match self {
            SidebarSlot::Account => s.sidebar_account = v,
            SidebarSlot::Search => s.sidebar_search = v,
            SidebarSlot::Home => s.sidebar_home = v,
            SidebarSlot::Following => s.sidebar_following = v,
            SidebarSlot::Favorites => s.sidebar_favorites = v,
            SidebarSlot::History => s.sidebar_history = v,
            SidebarSlot::Browse => s.sidebar_browse = v,
            SidebarSlot::Settings => s.sidebar_settings = v,
        }
    }

    pub fn for_section(s: crate::store::Section) -> SidebarSlot {
        use crate::store::Section as S;
        match s {
            S::Home => SidebarSlot::Home,
            S::Following => SidebarSlot::Following,
            S::Favorites => SidebarSlot::Favorites,
            S::History => SidebarSlot::History,
            S::Browse => SidebarSlot::Browse,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "en".into(),
            start_page: "home".into(),
            accent: "purple".into(),
            card_columns: 4,
            titles_under: true,
            black_background: false,
            clock_on_pages: false,
            left_opens_sidebar: true,
            quality_cap: 1080,
            ads_notice: true,
            resume_vods: true,
            pip_enabled: true,
            chat_enabled: true,
            chat_overlay: true,
            chat_ticker: false,
            chat_right: true,
            chat_top: false,
            chat_size: 1,
            chat_height: 0,
            chat_bg: "dark".into(),
            chat_opacity: 75,
            chat_timestamps: false,
            chat_badges: true,
            chat_emotes: true,
            raid_follow: true,
            sidebar_account: true,
            sidebar_search: true,
            sidebar_home: true,
            sidebar_following: true,
            sidebar_favorites: true,
            sidebar_history: true,
            sidebar_browse: true,
            sidebar_settings: true,
            favorites_only_live: false,
            search_history: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s: Settings = crate::paths::read_json(FILE_NAME).unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self) {
        crate::paths::write_json(FILE_NAME, self);
    }

    pub fn sanitize(&mut self) {
        if !crate::i18n::LANGUAGES.iter().any(|(c, _)| *c == self.language) {
            self.language = "en".into();
        }
        if !["home", "following", "favorites", "history", "browse"].contains(&self.start_page.as_str()) {
            self.start_page = "home".into();
        }
        if !["purple", "red", "blue", "green", "orange", "pink"].contains(&self.accent.as_str()) {
            self.accent = "purple".into();
        }
        self.card_columns = self.card_columns.clamp(3, 5);
        self.quality_cap = match self.quality_cap {
            h if h >= 1080 => 1080,
            h if h >= 720 => 720,
            h if h >= 480 => 480,
            h if h >= 360 => 360,
            _ => 160,
        };
        if self.chat_ticker {
            self.chat_overlay = true;
        }
        if !CHAT_BACKGROUNDS.contains(&self.chat_bg.as_str()) {
            self.chat_bg = "dark".into();
        }
        self.chat_size = self.chat_size.min(2);
        self.chat_height = self.chat_height.min((CHAT_HEIGHTS.len() - 1) as u8);
        self.chat_opacity = self.chat_opacity.min(100);
        // At least one content section has to stay in the sidebar, or the app would have no page.
        if !(self.sidebar_home || self.sidebar_following || self.sidebar_favorites || self.sidebar_history || self.sidebar_browse) {
            self.sidebar_home = true;
        }
        self.search_history.truncate(SEARCHES_KEPT);
    }

    pub fn section_enabled(&self, section: crate::store::Section) -> bool {
        SidebarSlot::for_section(section).get(self)
    }

    pub fn chat_panel_height(&self) -> f32 {
        CHAT_HEIGHTS[self.chat_height.min((CHAT_HEIGHTS.len() - 1) as u8) as usize]
    }

    pub fn chat_columns(&self) -> usize {
        match self.chat_size {
            0 => 1,
            2 => 3,
            _ => 2,
        }
    }

    pub fn remember_search(&mut self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.search_history.retain(|s| !s.eq_ignore_ascii_case(q));
        self.search_history.insert(0, q.to_string());
        self.search_history.truncate(SEARCHES_KEPT);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_survive_sanitize() {
        let mut s = Settings::default();
        let before = serde_json::to_value(&s).unwrap();
        s.sanitize();
        assert_eq!(before, serde_json::to_value(&s).unwrap());
    }

    #[test]
    fn partial_json_keeps_defaults_and_clamps() {
        let mut s: Settings = serde_json::from_str(
            r#"{"card_columns":99,"quality_cap":900,"language":"xx","chat_opacity":250,"chat_bg":"neon","chat_height":9,"sidebar_account":false,"sidebar_search":false,"sidebar_home":false,"sidebar_following":false,"sidebar_favorites":false,"sidebar_history":false,"sidebar_browse":false,"sidebar_settings":false}"#,
        )
        .unwrap();
        s.sanitize();
        assert_eq!(s.card_columns, 5);
        assert_eq!(s.quality_cap, 720);
        assert_eq!(s.language, "en");
        assert_eq!(s.chat_opacity, 100);
        assert_eq!(s.chat_bg, "dark");
        assert_eq!(s.chat_height, 3);
        assert!(s.titles_under && s.chat_enabled && s.pip_enabled);
        assert!(s.sidebar_home, "at least one content section stays in the sidebar");
        assert!(!s.sidebar_account && !s.sidebar_settings);
    }

    #[test]
    fn search_history_is_newest_first_and_unique() {
        let mut s = Settings::default();
        for q in ["a", "b", "a", "c", "d", "e", "f", "g", "h", "i"] {
            s.remember_search(q);
        }
        // remember_search saves to the data dir, which in tests is "."
        let _ = std::fs::remove_file("settings.json");
        assert_eq!(s.search_history[0], "i");
        assert_eq!(s.search_history.iter().filter(|q| *q == "a").count(), 1);
        assert_eq!(s.search_history.len(), SEARCHES_KEPT);
    }
}
