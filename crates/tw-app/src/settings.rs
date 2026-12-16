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
    /// Open the chat beside the video when the player starts.
    pub chat_enabled: bool,
    /// Chat over the video (true) or beside it, shrinking the picture (false).
    pub chat_overlay: bool,
    /// Chat on the right (true) or left (false).
    pub chat_right: bool,
    /// Chat text size: 0 small, 1 medium, 2 large.
    pub chat_size: u8,
    /// Chat panel background opacity (0..=100).
    pub chat_opacity: u8,
    /// Show HH:MM on chat messages.
    pub chat_timestamps: bool,
    /// Show badges (moderator, subscriber, ...) before chat names.
    pub chat_badges: bool,
    /// Show emote pictures in chat.
    pub chat_emotes: bool,
    /// Favorites shows only channels live now.
    pub favorites_only_live: bool,
    /// Recent search queries, newest first.
    pub search_history: Vec<String>,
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
            chat_enabled: true,
            chat_overlay: true,
            chat_right: true,
            chat_size: 1,
            chat_opacity: 75,
            chat_timestamps: false,
            chat_badges: true,
            chat_emotes: true,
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
        self.chat_size = self.chat_size.min(2);
        self.chat_opacity = self.chat_opacity.min(100);
        self.search_history.truncate(SEARCHES_KEPT);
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
        let mut s: Settings = serde_json::from_str(r#"{"card_columns":99,"quality_cap":900,"language":"xx","chat_opacity":250}"#).unwrap();
        s.sanitize();
        assert_eq!(s.card_columns, 5);
        assert_eq!(s.quality_cap, 720);
        assert_eq!(s.language, "en");
        assert_eq!(s.chat_opacity, 100);
        assert!(s.titles_under && s.chat_enabled);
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
