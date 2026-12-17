//! Loading data from Twitch for the feeds (runs on worker threads; no UI code here).

use crate::settings::Settings;
use crate::store::{
    fmt_clock, viewers_text, Card, ChannelHeader, FeedData, FeedKey, Favorite, PlayKind, Section, Target,
};
use anyhow::{anyhow, Context};
use serde_json::{json, Value};
use tw_core::twitch::{LiveStream, Twitch};

/// A Twitch client, signed in with `token` when given.
pub fn client(token: Option<&str>) -> Twitch {
    let mut tw = Twitch::new(tw_core::config::Config::default(), None);
    tw.auth = token.filter(|t| !t.is_empty()).map(str::to_string);
    tw
}

fn detail(parts: &[&str]) -> String {
    parts.iter().filter(|s| !s.trim().is_empty()).copied().collect::<Vec<_>>().join(" \u{00B7} ")
}

fn preview_url(login: &str) -> String {
    format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{}-640x360.jpg", login.to_lowercase())
}

fn live_card(login: &str, title: &str, channel_name: &str, game: &str, viewers: u64, preview: Option<&str>) -> Card {
    let who = if channel_name.is_empty() { login } else { channel_name };
    let thumb = preview.filter(|u| !u.is_empty()).map(|u| tw_core::vod::sized(u, 640, 360)).unwrap_or_else(|| preview_url(login));
    Card {
        elem: 0,
        target: Target::Live { login: login.to_string(), title: title.to_string(), channel_name: who.to_string(), game: game.to_string(), viewers },
        title: if title.is_empty() { format!("{who} is live") } else { title.to_string() },
        detail: detail(&[who, game, &viewers_text(viewers)]),
        thumb,
        badge: Some(crate::i18n::tr("LIVE").into()),
        live: true,
        progress: None,
        offline: false,
    }
}

fn channel_card(login: &str, display: &str, avatar: &str, detail_text: &str, live: bool) -> Card {
    let name = if display.is_empty() { login } else { display };
    Card {
        elem: 0,
        target: Target::Channel { login: login.to_string(), display: name.to_string() },
        title: name.to_string(),
        detail: detail_text.to_string(),
        thumb: avatar.to_string(),
        badge: live.then(|| crate::i18n::tr("LIVE").into()),
        live,
        progress: None,
        offline: !live,
    }
}

fn category_card(name: &str, display: &str, viewers: u64, box_art: &str) -> Card {
    let title = if display.is_empty() { name } else { display };
    Card {
        elem: 0,
        target: Target::Category { name: name.to_string(), display: title.to_string(), viewers },
        title: title.to_string(),
        detail: viewers_text(viewers),
        // Twitch's box art is 3:4 portrait; ask for the original cover shape, never a 16:9 crop.
        thumb: tw_core::vod::sized(box_art, 285, 380),
        badge: None,
        live: false,
        progress: None,
        offline: false,
    }
}

pub fn video_card(v: &tw_core::vod::Video) -> Card {
    Card {
        elem: 0,
        target: Target::Vod {
            id: v.id.clone(),
            title: v.title.clone(),
            channel: v.channel_login.clone(),
            channel_name: v.channel_name.clone(),
            game: v.game.clone(),
            duration_s: v.length_seconds,
        },
        title: v.title.clone(),
        detail: detail(&[&v.channel_name, &v.game]),
        thumb: tw_core::vod::sized(&v.preview, 480, 270),
        badge: (v.length_seconds > 0).then(|| fmt_clock(v.length_seconds)),
        live: false,
        progress: None,
        offline: false,
    }
}

pub fn clip_card(c: &tw_core::vod::Clip) -> Card {
    Card {
        elem: 0,
        target: Target::Clip {
            slug: c.slug.clone(),
            title: c.title.clone(),
            channel: c.channel_login.clone(),
            channel_name: c.channel_name.clone(),
            game: c.game.clone(),
            duration_s: c.duration_seconds,
        },
        title: c.title.clone(),
        detail: detail(&[&c.channel_name, &c.game]),
        thumb: tw_core::vod::sized(&c.thumbnail, 480, 270),
        badge: (c.duration_seconds > 0).then(|| fmt_clock(c.duration_seconds)),
        live: false,
        progress: None,
        offline: false,
    }
}

fn stream_node_card(n: &Value) -> Option<Card> {
    let login = n["broadcaster"]["login"].as_str().filter(|s| !s.is_empty())?;
    let name = n["broadcaster"]["displayName"].as_str().unwrap_or(login);
    let game = n["game"]["displayName"].as_str().or(n["game"]["name"].as_str()).unwrap_or("");
    let title = n["title"].as_str().unwrap_or("");
    let viewers = n["viewersCount"].as_u64().unwrap_or(0);
    let preview = n["previewImageURL"].as_str().filter(|s| !s.is_empty());
    Some(live_card(login, title, name, game, viewers, preview))
}

fn streams_edges(d: &Value, path: &[&str]) -> Vec<Card> {
    let mut v = d;
    for p in path {
        v = &v[*p];
    }
    v.as_array().into_iter().flatten().filter_map(|e| stream_node_card(&e["node"])).collect()
}

/// Top live streams (Home's "Live channels" shelf).
pub fn top_streams(tw: &Twitch, n: u32) -> anyhow::Result<Vec<Card>> {
    let q = "query($n: Int) { streams(first: $n) { edges { node { id title viewersCount previewImageURL(width: 640, height: 360) broadcaster { login displayName } game { name displayName } } } } }";
    let d = tw.gql(q, json!({ "n": n }), true).context("top streams")?;
    Ok(streams_edges(&d, &["streams", "edges"]))
}

/// Live streams in one category.
pub fn category_streams(tw: &Twitch, name: &str, n: u32) -> anyhow::Result<(String, Vec<Card>)> {
    let q = "query($name: String!, $n: Int) { game(name: $name) { displayName streams(first: $n) { edges { node { id title viewersCount previewImageURL(width: 640, height: 360) broadcaster { login displayName } game { name displayName } } } } } }";
    let d = tw.gql(q, json!({ "name": name, "n": n }), true).context("category streams")?;
    let display = d["game"]["displayName"].as_str().unwrap_or(name).to_string();
    Ok((display, streams_edges(&d, &["game", "streams", "edges"])))
}

fn top_categories(tw: &Twitch, n: u32) -> anyhow::Result<Vec<Card>> {
    let cats = tw_core::browse::top_categories(tw, n).context("top categories")?;
    Ok(cats.iter().map(|c| category_card(&c.name, &c.display_name, c.viewers, &c.box_art)).collect())
}

/// Live streams of followed channels, with the account (Helix). Cards carry whatever the Helix
/// stream list gives; previews come from the login.
fn followed_live_cards(tw: &Twitch, n: u32) -> Vec<Card> {
    match tw_core::auth::followed_live(tw, n) {
        Ok(list) => list
            .iter()
            .map(|s: &LiveStream| live_card(&s.login, &s.title, &s.login, &s.game, s.viewers, None))
            .collect(),
        Err(e) => {
            crate::log(&format!("work: followed live: {e:#}"));
            Vec::new()
        }
    }
}

fn home(tw: &Twitch, signed_in: bool, settings: &Settings) -> anyhow::Result<FeedData> {
    let mut shelves: Vec<(String, Vec<Card>)> = Vec::new();
    if signed_in && settings.home_followed {
        let live = followed_live_cards(tw, 24);
        if !live.is_empty() {
            shelves.push((crate::i18n::tr("Followed live").to_string(), live));
        }
    }
    if settings.home_live {
        let top = top_streams(tw, 24)?;
        if !top.is_empty() {
            shelves.push((crate::i18n::tr("Live channels").to_string(), top));
        }
    }
    if settings.home_categories {
        let cats = top_categories(tw, 24)?;
        if !cats.is_empty() {
            shelves.push((crate::i18n::tr("Top categories").to_string(), cats));
        }
    }
    if shelves.is_empty() {
        return Ok(FeedData {
            message: Some((crate::i18n::tr("All Home rows are hidden").into(), crate::i18n::tr("Turn some on in Settings > Interface.").into())),
            ..Default::default()
        });
    }
    Ok(FeedData { shelves, ..Default::default() })
}

fn following(tw: &Twitch, signed_in: bool) -> anyhow::Result<FeedData> {
    if !signed_in {
        return Ok(FeedData {
            message: Some((crate::i18n::tr("Sign in to follow channels").into(), crate::i18n::tr("Sign in to see the channels you follow.").into())),
            ..Default::default()
        });
    }
    let all = tw_core::follow::followed_all(tw).context("followed channels")?;
    let mut live: Vec<Card> = Vec::new();
    let mut offline: Vec<Card> = Vec::new();
    for c in &all {
        if c.live {
            live.push(live_card(&c.login, &c.title, &c.display_name, &c.game, c.viewers, None));
        } else {
            offline.push(channel_card(&c.login, &c.display_name, "", &crate::i18n::tr("Offline now"), false).with_avatar(fetch_avatar(tw, &c.login)));
        }
    }
    live.sort_by(|a, b| match (&a.target, &b.target) {
        (Target::Live { viewers: va, .. }, Target::Live { viewers: vb, .. }) => vb.cmp(va),
        _ => std::cmp::Ordering::Equal,
    });
    let mut shelves = Vec::new();
    if !live.is_empty() {
        shelves.push((crate::i18n::tr("Live now").to_string(), live));
    }
    if !offline.is_empty() {
        shelves.push((crate::i18n::tr("Offline channels").to_string(), offline));
    }
    if shelves.is_empty() {
        return Ok(FeedData {
            message: Some((
                crate::i18n::tr("No followed channels yet").into(),
                crate::i18n::tr("Open a channel and press Follow to see it here.").into(),
            )),
            ..Default::default()
        });
    }
    Ok(FeedData { shelves, ..Default::default() })
}

impl Card {
    /// Channel cards carry the avatar in `thumb`; this sets it.
    fn with_avatar(mut self, url: String) -> Card {
        self.thumb = url;
        self
    }
}

/// Avatars for a batch of logins (one GQL ask per 100).
fn fetch_avatar(tw: &Twitch, login: &str) -> String {
    let d = tw.gql("query($l: [String!]) { users(logins: $l) { login profileImageURL(width: 300) } }", json!({ "l": [login] }), true);
    d.ok()
        .and_then(|d| d["users"].as_array().and_then(|a| a.first()).and_then(|u| u["profileImageURL"].as_str()).map(str::to_string))
        .unwrap_or_default()
}

/// Live states of favorite channels by login: login -> live stream info (None when offline or unknown).
fn favorite_states(tw: &Twitch, favorites: &[Favorite]) -> std::collections::HashMap<String, Option<Value>> {
    let mut out = std::collections::HashMap::new();
    for chunk in favorites.chunks(50) {
        let logins: Vec<&str> = chunk.iter().map(|f| f.login.as_str()).collect();
        let q = "query($l: [String!]) { users(logins: $l) { login displayName profileImageURL(width: 300) stream { id title viewersCount previewImageURL(width: 640, height: 360) game { name displayName } } } }";
        match tw.gql(q, json!({ "l": logins }), true) {
            Ok(d) => {
                for u in d["users"].as_array().into_iter().flatten() {
                    if let Some(login) = u["login"].as_str() {
                        let s = u["stream"].clone();
                        out.insert(login.to_lowercase(), (!s.is_null()).then_some(s));
                    }
                }
            }
            Err(e) => crate::log(&format!("work: favorites states: {e:#}")),
        }
    }
    out
}

fn favorites_feed(tw: &Twitch, favorites: &[Favorite], settings: &Settings) -> anyhow::Result<FeedData> {
    if favorites.is_empty() {
        return Ok(FeedData {
            message: Some((
                crate::i18n::tr("No favorites yet").into(),
                crate::i18n::tr("Hold OK on a channel card and choose Add to Favorites.").into(),
            )),
            ..Default::default()
        });
    }
    let states = favorite_states(tw, favorites);
    let mut live: Vec<Card> = Vec::new();
    let mut all: Vec<Card> = Vec::new();
    for f in favorites {
        let st = states.get(&f.login.to_lowercase()).and_then(|s| s.as_ref());
        let avatar = f.avatar.clone();
        match st {
            Some(s) => {
                let game = s["game"]["displayName"].as_str().or(s["game"]["name"].as_str()).unwrap_or("");
                let viewers = s["viewersCount"].as_u64().unwrap_or(0);
                let preview = s["previewImageURL"].as_str();
                let title = s["title"].as_str().unwrap_or("");
                live.push(live_card(&f.login, title, &f.display, game, viewers, preview));
                let mut c = channel_card(&f.login, &f.display, "", &detail(&[game, &viewers_text(viewers)]), true);
                if let Some(p) = preview {
                    c.thumb = tw_core::vod::sized(p, 640, 360);
                } else if !avatar.is_empty() {
                    c.thumb = avatar;
                }
                all.push(c);
            }
            None => {
                if !settings.favorites_only_live {
                    all.push(channel_card(&f.login, &f.display, "", &crate::i18n::tr("Offline"), false).with_avatar(avatar));
                }
            }
        }
    }
    let mut shelves = Vec::new();
    if !live.is_empty() {
        shelves.push((crate::i18n::tr("Live now").to_string(), live));
    }
    if !all.is_empty() {
        shelves.push((crate::i18n::tr("All favorites").to_string(), all));
    }
    // Latest past broadcasts of favorite channels (up to 5 each).
    let mut past: Vec<Card> = Vec::new();
    for f in favorites {
        if let Ok(list) = tw_core::vod::videos(tw, &f.login, Some(tw_core::vod::VideoKind::Archive), 5) {
            for v in list {
                past.push(video_card(&v));
            }
        }
        if past.len() >= 60 {
            break;
        }
    }
    if !past.is_empty() {
        shelves.push((crate::i18n::tr("Past broadcasts").to_string(), past));
    }
    if shelves.is_empty() {
        return Ok(FeedData {
            message: Some((crate::i18n::tr("No favorites live now").into(), crate::i18n::tr("Check back later, or turn off Only live favorites in Settings.").into())),
            ..Default::default()
        });
    }
    Ok(FeedData { shelves, ..Default::default() })
}

fn channel(tw: &Twitch, login: &str) -> anyhow::Result<FeedData> {
    let info = tw_core::browse::channel(tw, login).context("channel")?;
    let videos = tw_core::vod::channel_videos(tw, login).context("channel videos")?;
    let mut shelves: Vec<(String, Vec<Card>)> = Vec::new();
    if let Some(live) = &info.live {
        shelves.push((
            crate::i18n::tr("Live now").to_string(),
            vec![live_card(&info.login, &live.title, &info.display_name, &live.game, live.viewers, None)],
        ));
    }
    for s in &videos.shelves {
        let cards: Vec<Card> = s
            .items
            .iter()
            .map(|it| match it {
                tw_core::vod::ShelfItem::Video(v) => video_card(v),
                tw_core::vod::ShelfItem::Clip(c) => clip_card(c),
            })
            .collect();
        if !cards.is_empty() {
            shelves.push((s.title.clone(), cards));
        }
    }
    let header = ChannelHeader {
        login: info.login.clone(),
        display_name: info.display_name.clone(),
        avatar: info.avatar.clone(),
        followers: info.followers,
        live: info.live.is_some(),
        followed: info.followed,
        game: info.live.as_ref().map(|l| l.game.clone()).unwrap_or_default(),
        title: info.live.as_ref().map(|l| l.title.clone()).unwrap_or_default(),
        viewers: info.live.as_ref().map(|l| l.viewers).unwrap_or(0),
    };
    let message = if shelves.is_empty() {
        Some((crate::i18n::tr("Nothing here yet").into(), crate::i18n::tr("This channel has no live stream, past broadcasts or clips.").into()))
    } else {
        None
    };
    Ok(FeedData { title: Some(info.display_name), channel: Some(header), shelves, message, ..Default::default() })
}

fn search(tw: &Twitch, query: &str) -> anyhow::Result<FeedData> {
    let r = tw_core::browse::search(tw, query).context("search")?;
    let mut shelves: Vec<(String, Vec<Card>)> = Vec::new();
    // Channels that are live now (from the channel hits and the related live list).
    let mut live: Vec<Card> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for h in &r.channels {
        if let Some(s) = &h.live {
            if seen.insert(h.login.to_lowercase()) {
                live.push(live_card(&h.login, &s.title, &h.login, &s.game, s.viewers, None));
            }
        }
    }
    for s in &r.related {
        if seen.insert(s.login.to_lowercase()) {
            live.push(live_card(&s.login, &s.title, &s.login, &s.game, s.viewers, None));
        }
    }
    if !live.is_empty() {
        shelves.push((crate::i18n::tr("Live now").to_string(), live));
    }
    let channels: Vec<Card> = r
        .channels
        .iter()
        .map(|c| {
            let live_now = c.live.is_some();
            let detail_text = match &c.live {
                Some(s) => detail(&[crate::i18n::tr("LIVE"), &s.game, &viewers_text(s.viewers)]),
                None => detail(&[crate::i18n::tr("Channel")]),
            };
            channel_card(&c.login, &c.login, &c.avatar, &detail_text, live_now)
        })
        .collect();
    if !channels.is_empty() {
        shelves.push((crate::i18n::tr("Channels").to_string(), channels));
    }
    let cats: Vec<Card> = r.categories.iter().map(|c| category_card(&c.name, &c.display_name, c.viewers, &c.box_art)).collect();
    if !cats.is_empty() {
        shelves.push((crate::i18n::tr("Categories").to_string(), cats));
    }
    let videos: Vec<Card> = r.videos.iter().map(video_card).collect();
    if !videos.is_empty() {
        shelves.push((crate::i18n::tr("Videos").to_string(), videos));
    }
    let message = if shelves.is_empty() {
        Some((crate::i18n::tr("No results").into(), crate::i18n::tr("Try another search.").into()))
    } else {
        None
    };
    Ok(FeedData { shelves, message, ..Default::default() })
}

/// Loads one feed page (everything except the local History section, built from the store).
pub fn load_feed(key: &FeedKey, token: Option<&str>, settings: &Settings, favorites: &[Favorite]) -> anyhow::Result<FeedData> {
    let tw = client(token);
    let signed_in = tw.auth.is_some();
    match key {
        FeedKey::Section(Section::Home) => home(&tw, signed_in, settings),
        FeedKey::Section(Section::Following) => following(&tw, signed_in),
        FeedKey::Section(Section::Favorites) => favorites_feed(&tw, favorites, settings),
        FeedKey::Section(Section::Browse) => {
            let cats = top_categories(&tw, 36)?;
            Ok(FeedData { shelves: vec![(String::new(), cats)], grid: true, ..Default::default() })
        }
        FeedKey::Section(Section::History) => Ok(FeedData::default()),
        FeedKey::Category(name) => {
            let (display, cards) = category_streams(&tw, name, 40)?;
            if cards.is_empty() {
                return Ok(FeedData {
                    title: Some(display),
                    grid: true,
                    message: Some((crate::i18n::tr("No live channels here right now").into(), crate::i18n::tr("Try another category.").into())),
                    ..Default::default()
                });
            }
            Ok(FeedData { title: Some(display.clone()), shelves: vec![(display, cards)], grid: true, ..Default::default() })
        }
        FeedKey::Channel(login) => channel(&tw, login),
        FeedKey::Search(query) => search(&tw, query),
    }
}

/// Search suggestions for a typed fragment.
pub fn suggestions(text: &str, token: Option<&str>) -> Vec<tw_core::browse::Suggestion> {
    let t = text.trim();
    if t.is_empty() {
        return Vec::new();
    }
    tw_core::browse::suggest(&client(token), t).unwrap_or_default()
}

/// What the player needs to start: the selected quality's URL and the variants on offer.
#[derive(Clone, Debug)]
pub struct ResolvedPlay {
    pub kind: PlayKind,
    /// Live: the channel login to switch the proxy to. VOD/clip: the first URL to play.
    pub login: String,
    pub url: String,
    /// Direct VOD master (Auto) and variants (name, height, media URL).
    pub master_url: String,
    pub variants: Vec<(String, u32, String)>,
    /// The past broadcast still records (served through the local proxy with an end added).
    pub recording: bool,
    /// Stretches Twitch muted for copyrighted audio: (start s, end s).
    pub muted: Vec<(f64, f64)>,
    pub title: String,
    pub channel: String,
    pub channel_name: String,
    pub game: String,
    pub avatar: String,
    pub duration_s: u64,
    pub live: bool,
    pub mature: bool,
    /// Live: when the broadcast started (unix ms) and its announced archive id.
    pub live_started_ms: u64,
    pub archive_id: Option<String>,
    /// VOD: when the past broadcast started (unix ms), for matching live bookmarks.
    pub vod_started_ms: u64,
}

/// Parses a Twitch ISO timestamp ("2026-12-16T18:00:00Z") into unix milliseconds.
pub fn parse_iso_ms(s: &str) -> u64 {
    let b = s.as_bytes();
    if b.len() < 19 {
        return 0;
    }
    let num = |a: usize, n: usize| s.get(a..a + n).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let (y, mo, d, h, mi, se) = (num(0, 4), num(5, 2), num(8, 2), num(11, 2), num(14, 2), num(17, 2));
    if y < 1970 || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return 0;
    }
    // Days from civil (Howard Hinnant's algorithm), then seconds.
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let secs = days * 86400 + h * 3600 + mi * 60 + se;
    if secs < 0 { 0 } else { (secs as u64) * 1000 }
}

/// Resolves a play request (live stream quality comes from the proxy; VOD/clip URLs from GQL).
pub fn resolve_play(arg: &crate::store::PlayArg, token: Option<&str>) -> anyhow::Result<ResolvedPlay> {
    let tw = client(token);
    let mut out = ResolvedPlay {
        kind: arg.kind,
        login: arg.channel.to_lowercase(),
        url: String::new(),
        master_url: String::new(),
        variants: Vec::new(),
        recording: false,
        muted: Vec::new(),
        title: arg.title.clone(),
        channel: arg.channel.to_lowercase(),
        channel_name: arg.channel_name.clone(),
        game: arg.game.clone(),
        avatar: arg.avatar.clone(),
        duration_s: arg.duration_s,
        live: arg.kind == PlayKind::Live,
        mature: false,
        live_started_ms: 0,
        archive_id: None,
        vod_started_ms: 0,
    };
    match arg.kind {
        PlayKind::Live => {
            // Fresh title / game / offline state from Twitch.
            match tw_core::vod::live_info(&tw, &arg.channel) {
                Ok(Some(l)) => {
                    out.title = l.title.clone();
                    out.game = l.game.clone();
                    out.live_started_ms = parse_iso_ms(&l.started_at);
                    out.archive_id = l.archive.as_ref().map(|a| a.id.clone());
                }
                Ok(None) => return Err(anyhow!("{} is offline", arg.channel_name)),
                Err(e) => crate::log(&format!("play: live info {}: {e:#}", arg.channel)),
            }
            if let Ok(info) = tw_core::browse::channel(&tw, &arg.channel) {
                if info.display_name != arg.channel_name {
                    out.channel_name = info.display_name.clone();
                }
                if out.avatar.is_empty() {
                    out.avatar = info.avatar.clone();
                }
            }
            if out.channel_name.is_empty() {
                out.channel_name = arg.channel.clone();
            }
        }
        PlayKind::Vod => {
            let (master_url, master) = match tw_core::vodplay::vod_master(&tw, &arg.id) {
                Ok(v) => v,
                Err((e, failure)) => return Err(anyhow!("{}: {e:#} ({failure:?})", crate::i18n::tr("This video could not be played."))),
            };
            let vs = tw_core::hls::parse_master(&master, &master_url);
            out.master_url = master_url.clone();
            out.variants = vs.iter().filter(|v| v.height > 0).map(|v| (v.name.clone(), v.height, v.uri.clone())).collect();
            if let Ok(v) = tw_core::vod::video(&tw, &arg.id) {
                if out.title.is_empty() {
                    out.title = v.title.clone();
                }
                if out.channel_name.is_empty() {
                    out.channel_name = v.channel_name.clone();
                }
                if out.game.is_empty() {
                    out.game = v.game.clone();
                }
                if out.duration_s == 0 {
                    out.duration_s = v.length_seconds;
                }
                out.mature = v.mature;
                out.vod_started_ms = parse_iso_ms(&v.published_at);
            }
            // The best media playlist tells us the broadcast's length, muted ranges and whether it still records.
            if let Some(v) = tw_core::hls::pick(&vs, 1080) {
                if let Ok(text) = tw.get(&v.uri) {
                    out.muted = tw_core::hls::muted_ranges(&text);
                    out.recording = !text.contains("#EXT-X-ENDLIST");
                    if let Some(d) = media_duration(&text) {
                        if out.duration_s == 0 {
                            out.duration_s = d as u64;
                        }
                    }
                }
            }
        }
        PlayKind::Clip => {
            let c = tw_core::vodplay::clip_playback(&tw, &arg.id).with_context(|| "clip")?;
            if !c.title.is_empty() {
                out.title = c.title.clone();
            }
            if c.duration_seconds > 0 {
                out.duration_s = c.duration_seconds;
            }
            out.variants = c
                .files
                .iter()
                .map(|f| {
                    let label = tw_core::vodplay::quality_name(f.height, f.fps);
                    (label, f.height, f.signed_url.clone())
                })
                .collect();
        }
    }
    Ok(out)
}

/// Total duration of a media playlist (sum of its EXTINF lines), in seconds.
fn media_duration(text: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut any = false;
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("#EXTINF:") {
            if let Some(d) = v.split(',').next().and_then(|x| x.trim().parse::<f64>().ok()) {
                total += d;
                any = true;
            }
        }
    }
    any.then_some(total)
}

/// Twitch's name for the original 1080p60 variant ("chunked") shown as "Source" in the UI.
pub fn quality_label(name: &str) -> String {
    if name.eq_ignore_ascii_case("chunked") {
        crate::i18n::tr("Source").to_string()
    } else {
        name.to_string()
    }
}

/// The URL to start `ResolvedPlay` with for quality cap `cap` (0: best / Auto).
pub fn pick_vod_url(r: &ResolvedPlay, cap: u32, qpick: Option<u32>) -> (String, String) {
    // Returns (url, label). Auto (qpick None): the master, the TV does adaptive selection.
    match qpick {
        Some(h) => match r.variants.iter().filter(|v| v.1 <= h && v.1 > 0).max_by_key(|v| v.1) {
            Some((name, _, url)) => (url.clone(), quality_label(name)),
            None => (r.master_url.clone(), crate::i18n::tr("Auto").to_string()),
        },
        None => {
            if r.master_url.is_empty() {
                if let Some(v) = r.variants.iter().find(|v| cap == 0 || v.1 <= cap).or_else(|| r.variants.first()) {
                    return (v.2.clone(), quality_label(&v.0));
                }
            }
            (r.master_url.clone(), crate::i18n::tr("Auto").to_string())
        }
    }
}

/// The best clip URL for the quality cap.
pub fn pick_clip_url(r: &ResolvedPlay, cap: u32, qpick: Option<u32>) -> (String, String) {
    let max = qpick.unwrap_or(cap.max(160));
    let v = r.variants.iter().filter(|v| v.1 <= max && v.1 > 0).max_by_key(|v| v.1).or_else(|| r.variants.first());
    match v {
        Some((name, _, url)) => (url.clone(), quality_label(name)),
        None => (String::new(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_card_detail_and_preview() {
        let node: Value = serde_json::from_str(r#"{"title":"T","viewersCount":1234,"broadcaster":{"login":"Foo","displayName":"FooBar"},"game":{"displayName":"Chess"},"previewImageURL":"https://x/{width}x{height}.jpg"}"#).unwrap();
        let c = stream_node_card(&node).unwrap();
        assert_eq!(c.title, "T");
        assert!(c.thumb.ends_with("640x360.jpg"));
        assert!(c.detail.contains("FooBar") && c.detail.contains("Chess"));
        assert!(c.live && c.badge.is_some());
    }

    #[test]
    fn media_duration_sums_extinf() {
        let t = "#EXTM3U\n#EXTINF:4.000,\na.ts\n#EXTINF:6.5,\nb.ts\n";
        assert_eq!(media_duration(t), Some(10.5));
        assert_eq!(media_duration("#EXTM3U\n"), None);
    }

    #[test]
    fn pick_vod_url_respects_quality() {
        let r = ResolvedPlay {
            kind: PlayKind::Vod,
            login: "c".into(),
            url: String::new(),
            master_url: "https://m/master.m3u8".into(),
            variants: vec![("1080p60".into(), 1080, "https://1080".into()), ("720p60".into(), 720, "https://720".into()), ("480p30".into(), 480, "https://480".into())],
            recording: false,
            muted: vec![],
            title: String::new(),
            channel: "c".into(),
            channel_name: "C".into(),
            game: String::new(),
            avatar: String::new(),
            duration_s: 0,
            live: false,
            mature: false,
            live_started_ms: 0,
            archive_id: None,
            vod_started_ms: 0,
        };
        assert_eq!(pick_vod_url(&r, 720, None).0, "https://m/master.m3u8", "Auto plays the master");
        assert_eq!(pick_vod_url(&r, 720, Some(720)).0, "https://720");
        assert_eq!(pick_vod_url(&r, 720, Some(900)).0, "https://720", "best not above the pick");
    }
}
