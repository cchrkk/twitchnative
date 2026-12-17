//! Live preview of the focused live-channel card while browsing. Card drawing notes the focused
//! live card's login and rectangle here; the host starts a muted (or audible) preview playback of
//! that channel on its video plane and the UI punches a transparent hole where the card sits.

use plx_ui::Rect;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Focused {
    login: String,
    rect: Rect,
    at: Instant,
}

static FOCUSED: Mutex<Option<Focused>> = Mutex::new(None);

/// Called by the card overlay for the focused live card.
pub fn note(login: &str, rect: Rect) {
    if let Ok(mut g) = FOCUSED.lock() {
        *g = Some(Focused { login: login.to_string(), rect, at: Instant::now() });
    }
}

/// Called when focus lands on anything that is not a live card (category, VOD, sidebar): the
/// preview must stop at once instead of lingering on the previously focused channel.
pub fn clear() {
    if let Ok(mut g) = FOCUSED.lock() {
        *g = None;
    }
}

/// The focused live card, while it is fresh (the card is still drawn each frame).
pub fn current() -> Option<(String, Rect)> {
    let g = FOCUSED.lock().ok()?;
    let f = g.as_ref()?;
    (f.at.elapsed() < Duration::from_millis(500)).then(|| (f.login.clone(), f.rect))
}
