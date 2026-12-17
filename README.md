# twitchnative

Native Twitch client for LG webOS TVs, written in Rust with OpenGL ES 2.0 — no browser, no WebView, no Android runtime.

The interface is the [ytnative](https://github.com/danzig666/ytnative) / plx-native native UI (slide-in sidebar, shelves of cards, two-pane settings, SmartTube-style player HUD), the Twitch backend comes from [octane-twitch](https://github.com/andreswhr/octane-twitch)'s `ot-core` (Twitch GQL/Usher, ad-free live timeline, local HLS proxy, IRC chat), and the feature set follows [SmartTwitchTV](https://github.com/fgl27/SmartTwitchTV).

> Unofficial project. Not affiliated with, endorsed by, or sponsored by Twitch or Amazon. Use at your own risk.

[![CI](https://github.com/cchrkk/twitchnative/actions/workflows/ci.yml/badge.svg)](https://github.com/cchrkk/twitchnative/actions/workflows/ci.yml)

## Screenshots

Screenshots marked **TV** were captured from an LG OLED TV running the app; the others come from the Windows simulator, which runs the same UI code.

|  |  |
|---|---|
| ![Home on the TV: live channels and portrait game covers](docs/screenshots/home.jpg) | ![Browse: the top categories as game covers](docs/screenshots/browse.jpg) |
| **Home (TV)** — live channels and the top categories as proper 3:4 game covers | **Browse** — top categories as a portrait grid |
| ![A channel page with Follow, Add to Favorites, Share and its shelves](docs/screenshots/channel.jpg) | ![Search with the on-screen keyboard and live suggestions](docs/screenshots/search.jpg) |
| **Channel page** — Follow / Add to Favorites / Share, live now, Featured Clips and Recent broadcasts | **Search** — on-screen keyboard, live suggestions and recent searches |
| ![A live stream playing on the TV with HUD and chat overlay](docs/screenshots/player-hud.jpg) | ![A live stream playing on the TV with the chat panel](docs/screenshots/player-full.jpg) |
| **Player (TV)** — HUD over the live picture: pause, chat, quality, options | **Live stream + chat (TV)** — Twitch/7TV/BTTV/FFZ emotes, badges and colours over the video |
| ![Settings in two panes](docs/screenshots/settings.jpg) | ![Sign in to Twitch with device code and QR](docs/screenshots/signin.jpg) |
| **Settings** — categories on the left, options on the right | **Sign in** — Twitch device code (`twitch.tv/activate`) and QR code |
| ![Live chat settings with the live ticker preview](docs/screenshots/settings-chat-preview.jpg) | ![Chat settings over the playing video with the single-line ticker](docs/screenshots/player-chat-settings.jpg) |
| **Live chat settings** — live preview of layout, position, size, colour and single-line ticker | **Chat settings while watching** — change chat live from Player options; panel sits opposite the chat |
| ![On-screen chat composer keyboard](docs/screenshots/chat-composer.jpg) | ![Picture-in-picture while browsing Home](docs/screenshots/pip.jpg) |
| **Write in chat** — on-screen keyboard composer when signed in | **Picture-in-picture** — the stream keeps playing in the bottom-right corner while browsing |
| ![Sidebar entries settings](docs/screenshots/settings-sidebar.jpg) | ![Chat left, top, large, accent background](docs/screenshots/player-chat-custom.jpg) |
| **Sidebar settings** — show or hide each sidebar entry | **Chat customization** — left, top, large, 55 %, accent background |
| ![Settings › Live chat with the single-line ticker preview](docs/screenshots/settings-chat-preview.jpg) | ![Chat settings over the playing video](docs/screenshots/player-chat-settings.jpg) |
| **Live chat settings** — live preview updates on every change (ticker layout shown) | **Chat settings in the player** — adjust layout, ticker, size, position, colours while the stream and chat stay live |
| ![On-screen keyboard for writing a chat message](docs/screenshots/chat-composer.jpg) | ![Picture-in-picture over Home](docs/screenshots/pip.jpg) |
| **Write in chat** — on-screen composer, posts as the signed-in viewer | **Picture-in-picture** — keeps playing while you browse the menus |
| ![Sidebar entries settings](docs/screenshots/settings-sidebar.jpg) | ![Custom chat panel layout](docs/screenshots/player-chat-custom.jpg) |
| **Sidebar** — show or hide each sidebar entry | **Custom chat** — left/top, accent background, large, 55 % height |

## Features

**Browsing**

- **Home**: followed channels live (when signed in), the most watched live channels, and the top categories as 3:4 cover art; a *Continue watching* row for unfinished past broadcasts.
- **Sidebar** (slides in with BACK or from the left edge): Account, Search, Home, Following, Favorites, History, Browse and Settings. Moving through sections switches them; the sidebar closes into the content. Any entry can be hidden in **Settings › Sidebar** (at least one content section stays visible); while a stream plays in PiP a **Now playing** row opens the player again.
- **Following** (signed in): live followed channels first, then the offline ones. Favorite channels sort to the front of each row and carry a gold star on their cards everywhere.
- **Browse**: the top Twitch categories as a portrait cover grid; a category opens its live channels.
- **Channel page**: avatar, followers, live status, **Follow / Unfollow**, **Add / Remove Favorites**, **Share** (QR code), then the live stream, Featured Clips, Past broadcasts and clips.
- **Favorites** (kept on the TV): live favorites first, all favorites below (portrait avatar cards with LIVE/Offline badges), then a **Past broadcasts** row with the latest 5 archives of each favorite channel. Hold OK on a card to add/remove a favorite or open its channel; the card menu is also where you share or hide items from History.
- **History** (kept on the TV): everything you watched with resume points; past broadcasts remember where you stopped and appear in *Continue watching* on Home.
- **Search**: an on-screen keyboard, live Twitch search suggestions (channels, categories and terms), recent searches, and result shelves for live channels, channels, categories and videos.

**Player**

- Live streams through the local **ad-free HLS proxy** (Twitch GQL/Usher, main + backup player types, stitched commercial breaks removed), past broadcasts (HLS from Twitch, muted stretches marked and skipped automatically, resume position) and clips.
- HUD in SmartTube / ytnative style: channel avatar, LIVE badge, category, title, progress bar with muted markers (VODs), and focused pill controls — **Pause**, **Chat**, **Write** (signed in), **Quality** (Auto or each available variant, up to the quality ceiling), **Options** (quality, chat on/off, chat settings, write in chat, sleep timer, reload, PiP while browsing, category).
- Quality picker for live, VODs and clips; D-pad and Magic Remote pointer clicks both work on the HUD.
- **Picture-in-picture while browsing** (on by default; Settings › Playback or Player options): BACK from the player keeps the video and audio playing in a 16:9 window in the chosen corner (bottom-right, bottom-left, top-right, top-left) and size (small, medium, large), configurable in Settings › Playback and Player options. While it plays, the whole UI scales down into the free space beside the PiP video so pages and menus are never covered. The window has pause/play, expand and close buttons (pointer), and **Now playing** in the sidebar reopens it with the remote; starting another stream replaces it.
- **Live preview on focus** (Settings › Playback): focusing a live channel card while browsing plays a muted preview in the card; turn on **Preview audio** to hear it. The preview pauses/stops when the app goes to the background (and playback resumes when it returns).
- **Gestures**: double-tap the picture to toggle play/pause; press and hold the pointer to send BACK (hide HUD / mini player / leave).
- **Channel switching**: Left / Right on a live stream moves to the previous/next channel of the row it was opened from (toggle in Settings › Playback) with an on-screen card of the new channel.
- **Save position for the VOD** (Player options on a live stream): remembers the live offset; when the matching past broadcast is opened later it resumes from that point.
- **VOD / clip playback controls**: seek ±10 s with Left / Right when the HUD is hidden, ±30 s with the remote FF / RW keys, or click / drag the progress bar while the HUD is visible. **Playback speed** (0.5×, 0.75×, 1×, 1.25×, 1.5×, 2×) cycles from the HUD's **Speed** pill on past broadcasts/clips or Player options › Playback speed (`com.webos.media/setPlayRate`).
- Sleep timer (30 / 60 / 90 min), reload, error and stream-ended overlays with OK to retry/replay. Live streams that stop or fail auto-reload up to 3 times (3 s apart) until playback resumes.
- Shortcuts: OK shows the HUD, Left / Right seek ±10 s on VODs and move between controls on the HUD, Up / Down toggle the HUD, BACK hides the HUD or (PiP enabled) minimizes the player; BACK at the root exits.

**Live chat**

- Live Twitch IRC chat (WebSocket) and synchronized **VOD chat replay**, read as a guest or with your account.
- Twitch, BetterTTV, FrankerFaceZ and 7TV emotes, Twitch badges, generated user colours, sub/resub/raid notices, clear-msg handling.
- Three layouts, all previewed live:
  - **Over the video**: a semi-transparent panel over the side of the picture (SmartTwitchTV style).
  - **Beside the video**: the picture shrinks to 16:9 next to an opaque panel.
  - **Single line at the bottom**: a one-line chat ticker across the bottom of the picture that scrolls from right to left, with emote pictures, badges, colours and timestamps; new messages join from the right edge. In a busy chat the scroll speeds up with the backlog (up to ~950 px/s) so the bar never sits empty and no message is dropped.
- Customization: left/right side, top/bottom anchor, panel height (Full / 75 % / 55 % / 40 %), size (Small / Medium / Large — panel width and text/emote size, ticker height), background colour (Dark / Black / Accent / Blue / Green / Red), background opacity, timestamps, badges and emotes. Side, vertical anchor and panel height apply to the panel layouts; the ticker always sits at the bottom and uses size, background, opacity, timestamps, badges and emotes.
- **Live preview in Settings › Live chat**: a miniature video + chat preview updates on every change, showing layout, position, size, height, colour, opacity and the sample messages.
- **Chat settings over the live player** (Player options › Chat settings): the same options in a panel on the opposite side of the chat, so you can change them while watching and see the real chat/picture update immediately; OK changes the focused row, Left / Right adjusts it, BACK closes the panel.
- **Write in chat when signed in**: on live streams, move to the **Write** pill on the HUD (or open Player options, or click the chat input bar / ticker) to open an on-screen keyboard composer with letters, digits, punctuation, shift, backspace, clear and send; Enter/Send posts the message to Twitch and shows it locally. Read-only hints for guests and VOD replays; failed sends keep your draft and show a toast.
- Unread chat pill when the chat is hidden and new messages arrive.
- **Pause chat** (Player options): freezes the chat; messages arriving while paused are dropped until you resume. Messages mentioning you (`@yourname`, signed in) are highlighted with an accent bar and accent-coloured name. Raids switch playback to the raiding channel automatically (Settings › Live chat › Follow raids, on by default).
- **Chat sizing**: continuous **Chat width** (15–50 %) and **Chat panel height** (35–100 %) plus separate **font size** (Small / Medium / Large / Extra large) and **emote size** (Small / Medium / Large), adjustable in Settings › Live chat and live in the in-player chat settings panel (Left / Right moves one step).
- **Deleted / moderated messages**: removed messages stay in grey (slash marker on the name) or disappear with **Grey deleted messages** off; **Hide moderator messages** hides moderator / broadcaster messages.
- **Remote colour buttons in the player** (Settings › Remote keys): Red, Green, Yellow and Blue can be assigned to Toggle chat, Move chat side, Cycle chat layout, Chat settings, Pause chat, Write in chat, Play / Pause, Quality, Picture-in-picture, Reload or None (defaults: chat / side / layout / chat settings).

**Account & settings**

- **Sign in to Twitch** with the device-code flow (`www.twitch.tv/activate`, works with a phone QR scan). The token is kept only on the TV (`token.json` in the app's data folder). Follow/unfollow, the followed live row, followed channels and subscribers-only live streams use the signed-in account; the chat runs with your account when signed in.
- **Settings** in the ytnative two-pane layout: Playback (quality ceiling 1080p/720p/480p/360p/160p, ads-skipped notice, resume past broadcasts, picture-in-picture on/off + corner + size, live preview on focus + preview audio, followed-live notifications, channel switch with Left / Right), Interface (English / Italiano, accent colour, cards per row, titles under thumbnails, OLED black background, clock on pages, left-edge sidebar, start page, only-live-favorites, Home rows show/hide), Sidebar (show/hide Account, Search, Home, Following, Favorites, History, Browse, Settings), Live chat (default on/off, layout over/beside/single-line ticker, horizontal and vertical position, continuous width and height, font size, emote size, background colour, opacity, timestamps, badges, emotes, grey deleted messages, hide moderator messages, follow raids — with the live preview), Remote keys (colour button actions), Account & about (sign in/out, version, update check/install, clear search/watch history).
- **Followed-live notifications**: while the app is open, followed channels going live show a toast (polled every minute when signed in; toggle in Settings › Playback).
- **Home rows**: Followed live, Live channels, Top categories and Continue watching can each be hidden from Settings › Interface.
- Everything persists in a JSON data folder: `settings.json`, `favorites.json`, `history.json`, `token.json`.

**Platform**

- Native webOS app: SDL2 + GLES2 UI plane, SDL exported window + `com.webos.media` for hardware-decoded HLS (H.264/HEVC/AV1, up to 4K on compatible TVs), Magic Remote pointer & wheel, screensaver kept away while a picture plays, colour-accented UI and an app icon. Backgrounding the app pauses the stream and resumes it on return.
- **In-app updates** (like ytnative): Settings › About checks GitHub releases (automatic check daily at start) and, when Homebrew Channel is installed, downloads and installs the new IPK with its SHA-256 check.
- Windows simulator (`cargo xtask sim`) with real Twitch data, scriptable remote keys/screenshots and **real video**: the resolved VOD/clip or live stream (through the local proxy) is decoded by `ffmpeg` at 640×360 and drawn behind the same UI (player, PiP and hover previews). Video only, no audio.

**Not in this version yet:** TV-native keyboard for the chat composer (it uses the in-app on-screen keyboard), sending messages in past-broadcast chat replays (read-only), live rewind into the broadcast recording, channel points claiming, stream requests, clips download, more UI languages than English and Italian. A live stream with a long Twitch preroll can sit on the "Starting stream… Skipping ads…" spinner until a clean segment path appears.

## Install

### Homebrew Channel (recommended)

On a TV with the [webOS Homebrew Channel](https://github.com/webosbrew/webos-homebrew-channel) (rooted or Developer Mode):

1. Open the Homebrew Channel → **Settings › Add repository**
2. Enter:

```
https://github.com/cchrkk/twitchnative/releases/latest/download/repo.json
```

3. Open **twitchnative** in the list and install it. Updates can be installed from the Homebrew Channel afterwards.

### The `.ipk` by hand

Download the `.ipk` from [Releases](https://github.com/cchrkk/twitchnative/releases/latest) and install it with:

```
ares-install --device <tv> io.github.cchrkk.twitchnative_<version>_arm.ipk
```

or via webOS Dev Manager. The app id is `io.github.cchrkk.twitchnative`.

Tested on an **LG OLED C6** (webOS 2026, ARM). webOS 5 and newer should work (it uses the same SDL2/GLES2 + `com.webos.media` + exported window path as ytnative/octane-twitch); older webOS versions are untested.

## Build

Requirements: Rust (see `rust-toolchain.toml`), the ARMv7 target, Python 3 with `ziglang==0.13.0` for the TV cross-link, and the Windows simulator libraries.

```
rustup target add armv7-unknown-linux-gnueabi
python -m pip install ziglang==0.13.0

cargo test -p tw-core                       # Twitch backend unit tests (offline)
cargo test -p twitchnative-app --features sim
cargo xtask build                           # cross-build for the TV (release) + DT_NEEDED check
cargo xtask ipk                             # package target/ipk/io.github.cchrkk.twitchnative_<ver>_arm.ipk
cargo xtask install                         # install on the TV over SSH
cargo xtask deploy                          # push just the binary into the installed app (fast loop)
```

TV access uses `TWITCHNATIVE_TV=<tv-ip>` (or `.tv-host`) and an SSH key at `~/.ssh/id_lgtv_twitchnative` (override with `TWITCHNATIVE_TV_KEY`). Useful commands: `cargo xtask run [params-json]`, `cargo xtask key <tokens...>`, `cargo xtask shot [file] [DISPLAY|VIDEO|GRAPHIC]`, `cargo xtask logs [n]` (runtime log: `/tmp/io.github.cchrkk.twitchnative/plxnative-events.log`), `cargo xtask close`.

### Windows simulator

```
powershell -ExecutionPolicy Bypass -File tools/fetch-sim-deps.ps1   # once: SDL2 + SDL2_ttf
cargo xtask sim --detach                                            # 1920x1080 window, data in %LOCALAPPDATA%\twitchnative
cargo xtask sim-key ok down down right wait:500
cargo xtask sim-shot home
```

The simulator runs the same screens, real Twitch requests and real chat. When `ffmpeg` is on `PATH`, VODs, clips and live streams (through the simulator's local HLS proxy) decode into the window at 640×360 (upscaled, video only) so player, PiP, hover previews, seeking and playback speed can be tried on the desktop. It is also where the screenshots marked "simulator" come from.

### Project layout

```
crates/tw-core   Twitch client: GQL/Usher, device auth, Helix follows, HLS parsing, ad-free live timeline,
                 local HLS proxy, VOD/clip playback resolution, IRC/VOD chat, emotes/badges, favorites/history helpers
crates/tw-app    The webOS app: plx-native UI shell (from ytnative), screens, playback, chat threads, simulator
vendor/plx       Vendored plx-native UI core (GPL-3.0-or-later) from ytnative
xtask            Build, IPK, install/deploy/run/keys/screenshots, simulator, crash symbolizer, release manifest
art/             Icon artwork and its generator
docs/            Screenshots, settings reference (docs/SETTINGS.md) and design notes (docs/DESIGN.md)
```

### Credits and licence

GPL-3.0. This project builds directly on:

- **[ytnative](https://github.com/danzig666/ytnative)** by Danzig666 — the plx-native UI shell, screens structure, simulator, xtask pipeline and visual language (GPL-3.0). twitchnative is a fork of its app shell with a Twitch backend.
- **[plx-native](https://github.com/GLinnik21/plx-native)** by Gleb Linnik and contributors — vendored UI core: retained views, focus engine, GLES2 renderer, text shaping (GPL-3.0-or-later).
- **[octane-twitch](https://github.com/andreswhr/octane-twitch)** by andreswhr — the `ot-core` Twitch backend (renamed `tw-core` here): GQL/Usher client, ad-free live timeline and local proxy, VOD/clip resolution, VOD chat replay, IRC chat client, emotes/badges, `com.webos.media` playback approach (GPL-3.0-only).
- **[SmartTwitchTV](https://github.com/fgl27/SmartTwitchTV)** by fgl27 — feature reference (chat, favorites, history, settings, player features) (GPL-3.0).
- **[Twemoji](https://github.com/jdecked/twemoji)** (CC-BY 4.0), **Inter** (OFL 1.1), DejaVu and Roboto fonts (see `crates/tw-app/pkg`).

Twitch is a trademark of Twitch Interactive, Inc. This is an independent, unofficial client. Using unofficial clients may go against Twitch's Terms of Service; use at your own risk.
