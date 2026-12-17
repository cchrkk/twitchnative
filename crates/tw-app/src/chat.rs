//! Chat workers: Twitch IRC (live) and the VOD comment replay, each on its own thread feeding an
//! inbox the app drains every frame.

use crate::store::{ChatEntry, TwBadge};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Inbound {
    Status(&'static str),
    Entry(ChatEntry),
    Clear(String),
    Reset,
    /// A live message the viewer sent was posted to Twitch (shown locally).
    Sent(String),
    /// A message could not be posted (not connected as the viewer, socket error).
    SendFailed(String),
}

/// A running chat session; dropped/stopped by the app when the player closes or chat is hidden.
pub struct ChatHandle {
    pub kind: ChatKind,
    stop: Arc<AtomicBool>,
    inbox: Arc<Mutex<Vec<Inbound>>>,
    outbox: Arc<Mutex<Vec<String>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatKind {
    Live,
    Vod,
}

impl ChatHandle {
    /// Takes everything the thread queued since the last call.
    pub fn pump(&self) -> Vec<Inbound> {
        std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Queues a message for the live chat worker. `false` when this is not a live chat session.
    pub fn send(&self, text: &str) -> bool {
        if self.kind != ChatKind::Live {
            return false;
        }
        match self.outbox.lock() {
            Ok(mut q) => {
                q.push(text.to_string());
                true
            }
            Err(_) => false,
        }
    }
}

fn push(inbox: &Arc<Mutex<Vec<Inbound>>>, e: Inbound) {
    if let Ok(mut g) = inbox.lock() {
        g.push(e);
    }
    crate::ui::animating();
    plx_machine::present::wake_from_worker();
}

fn hex_color(s: &str, default: [f32; 3]) -> [f32; 3] {
    let t = s.trim().trim_start_matches('#');
    if t.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (u8::from_str_radix(&t[0..2], 16), u8::from_str_radix(&t[2..4], 16), u8::from_str_radix(&t[4..6], 16)) {
            // Lighten very dark colours so they read on the dark panel.
            let l = |v: u8| (v as f32 / 255.0).max(0.55);
            return [l(r), l(g), l(b)];
        }
    }
    default
}

fn badges_for(msg: &tw_core::chatmsg::ChatMessage, map: &HashMap<String, String>) -> Vec<TwBadge> {
    msg.badges
        .iter()
        .map(|b| {
            let key = b.key();
            TwBadge {
                set_id: b.set_id.clone(),
                version: b.version.clone(),
                url: map.get(&key).cloned().unwrap_or_default(),
                title: key,
            }
        })
        .collect()
}

/// Animated Twitch emotes come as GIF, which the TV's image decoder does not read: use the static
/// PNG of the same emote. Other hosts' GIFs are left as they are (they draw a placeholder box).
fn clean_parts(parts: &[tw_core::chatmsg::Segment]) -> Vec<tw_core::chatmsg::Segment> {
    use tw_core::chatmsg::Segment as S;
    parts
        .iter()
        .map(|p| match p {
            S::Emote(e) => {
                let mut e = e.clone();
                if e.url.contains("static-cdn.jtvnw.net/emoticons") {
                    e.url = e.url.replace("/default/", "/static/");
                    e.animated = false;
                }
                S::Emote(e)
            }
            other => other.clone(),
        })
        .collect()
}

fn entry_of(msg: &tw_core::chatmsg::ChatMessage, badges: &HashMap<String, String>, now_ms: u64) -> ChatEntry {
    ChatEntry::Msg {
        id: msg.id.clone(),
        login: msg.login.clone(),
        name: msg.shown_name.clone(),
        color: hex_color(&msg.color, [0.92, 0.92, 0.95]),
        badges: badges_for(msg, badges),
        parts: clean_parts(&msg.parts),
        ts_ms: msg.tmi_sent_ts.unwrap_or(now_ms),
        action: msg.is_action,
        notice: false,
        deleted: false,
    }
}

fn notice_of(n: &tw_core::chatmsg::UserNotice, now_ms: u64) -> ChatEntry {
    let parts = if !n.notice_parts.is_empty() {
        clean_parts(&n.notice_parts)
    } else if !n.parts.is_empty() {
        clean_parts(&n.parts)
    } else {
        vec![tw_core::chatmsg::Segment::Text(n.system_msg.clone())]
    };
    ChatEntry::Msg {
        id: n.id.clone(),
        login: n.login.clone(),
        name: n.shown_name.clone(),
        color: [1.0, 0.80, 0.30],
        badges: Vec::new(),
        parts,
        ts_ms: n.tmi_sent_ts.unwrap_or(now_ms),
        action: false,
        notice: true,
        deleted: false,
    }
}

fn now_unix_ms() -> u64 {
    crate::store::now_unix_ms()
}

/// Live chat over Twitch IRC (WebSocket), as a guest or with the signed-in account.
pub fn start_live(login: &str, account: Option<(String, String)>, token: Option<String>) -> ChatHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let inbox = Arc::new(Mutex::new(Vec::new()));
    let outbox = Arc::new(Mutex::new(Vec::new()));
    let (s, i, o) = (stop.clone(), inbox.clone(), outbox.clone());
    let login = login.to_lowercase();
    let spawned = plx_base::task::spawn("chat-live", move || {
        let tw = crate::work::client(token.as_deref());
        let channel_id = tw_core::emotes::channel_id(&tw, &login).unwrap_or_default();
        let third = if channel_id.is_empty() { HashMap::new() } else { tw_core::emotes::load(&tw, &channel_id) };
        let badges = tw_core::emotes::badges(&tw, &login);
        push(&i, Inbound::Status("Connecting…"));
        let mut client = tw_core::chat::ChatClient::new(&login, account);
        while !s.load(Ordering::Relaxed) {
            let pending: Vec<String> = std::mem::take(&mut *o.lock().unwrap_or_else(|e| e.into_inner()));
            for text in pending {
                match client.send(&text) {
                    Ok(()) => push(&i, Inbound::Sent(text)),
                    Err(e) => {
                        crate::log(&format!("chat: send failed: {e:#}"));
                        push(&i, Inbound::SendFailed(text));
                    }
                }
            }
            for ev in client.poll(&third) {
                use tw_core::chat::ClientEvent as CE;
                match ev {
                    CE::Connected => push(&i, Inbound::Status("Connected")),
                    CE::Disconnected(_) => push(&i, Inbound::Status("Reconnecting…")),
                    CE::Event(e) => match e {
                        tw_core::chatmsg::ChatEvent::Message(m) => push(&i, Inbound::Entry(entry_of(&m, &badges, now_unix_ms()))),
                        tw_core::chatmsg::ChatEvent::UserNotice(n) => push(&i, Inbound::Entry(notice_of(&n, now_unix_ms()))),
                        tw_core::chatmsg::ChatEvent::ClearMsg(c) => push(&i, Inbound::Clear(c.target_msg_id)),
                        tw_core::chatmsg::ChatEvent::ClearChat(c) => {
                            if c.target_login.is_none() {
                                push(&i, Inbound::Reset);
                            } else if let Some(l) = &c.target_login {
                                push(&i, Inbound::Clear(format!("user:{l}")));
                            }
                        }
                        _ => {}
                    },
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    if spawned.is_none() {
        crate::log("chat: could not start the live chat worker");
    }
    ChatHandle { kind: ChatKind::Live, stop, inbox, outbox }
}

/// VOD chat replay, driven by the shared playback position (`crate::player::POSITION_MS`).
pub fn start_vod(video_id: &str, login: &str, token: Option<String>) -> ChatHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let inbox = Arc::new(Mutex::new(Vec::new()));
    let outbox = Arc::new(Mutex::new(Vec::new()));
    let (s, i) = (stop.clone(), inbox.clone());
    let (video_id, login) = (video_id.to_string(), login.to_string());
    let spawned = plx_base::task::spawn("chat-vod", move || {
        let tw = crate::work::client(token.as_deref());
        let channel_id = tw_core::emotes::channel_id(&tw, &login).unwrap_or_default();
        let third = if channel_id.is_empty() { HashMap::new() } else { tw_core::emotes::load(&tw, &channel_id) };
        let badges = tw_core::emotes::badges(&tw, &login);
        let mut replay = tw_core::vodchat::ChatReplay::new(false);
        let t0 = Instant::now();
        push(&i, Inbound::Status(""));
        while !s.load(Ordering::Relaxed) {
            let now = t0.elapsed().as_millis() as u64;
            let pos_s = crate::player::POSITION_MS.load(Ordering::Relaxed) as f64 / 1000.0;
            let step = replay.tick(pos_s, now);
            if step.reset {
                push(&i, Inbound::Reset);
            }
            for c in step.due {
                push(&i, Inbound::Entry(entry_of(&c.message, &badges, now_unix_ms())));
            }
            if let Some(f) = step.fetch {
                let pos_now = crate::player::POSITION_MS.load(Ordering::Relaxed) as f64 / 1000.0;
                let now2 = t0.elapsed().as_millis() as u64;
                match tw_core::vodchat::video_comments(&tw, &video_id, &login, &f.from, &third) {
                    Ok(page) => {
                        let due = replay.on_page(f.run, page, f.start_from, pos_now);
                        for c in due {
                            push(&i, Inbound::Entry(entry_of(&c.message, &badges, now_unix_ms())));
                        }
                    }
                    Err(e) => {
                        crate::log(&format!("chat-vod: comments: {e:#}"));
                        replay.on_error(f.run, now2);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    });
    if spawned.is_none() {
        crate::log("chat: could not start the VOD chat worker");
    }
    ChatHandle { kind: ChatKind::Vod, stop, inbox, outbox }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_lightened_for_dark_panels() {
        let c = hex_color("#010203", [1.0, 0.0, 0.0]);
        assert!(c[0] >= 0.55 && c[1] >= 0.55 && c[2] >= 0.55);
        assert_eq!(hex_color("bad", [0.1, 0.2, 0.3]), [0.1, 0.2, 0.3]);
        assert_eq!(hex_color("#FF4500", [0.0; 3])[0], 1.0);
    }
}
