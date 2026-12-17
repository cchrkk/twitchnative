# Changelog

## 0.4.2

- Removed the "LIVE preview · no audio" text badge from the live card preview (only the accent frame remains).
- Version 0.4.2.

## 0.4.1

- Live preview on the focused card now aligns with the card (uses the card painter's screen coordinates); preview badge reads "LIVE preview · no audio" / "Anteprima LIVE · senza audio" when muted.
- Switching the focused card stops the previous preview immediately; while the new channel loads, the card keeps its snapshot thumbnail instead of showing a black box or the old channel's frame; previews stop at once when focus leaves live cards.
- Docked picture-in-picture: while PiP is active on pages and menus the whole UI scales into the free side area and the mini player keeps its reserved corner, so it no longer covers cards or settings.
- Version 0.4.1.

## 0.4.0

### Player
- Customizable picture-in-picture: corner (bottom-right, bottom-left, top-right, top-left) and size (small, medium, large) in Settings > Playback and Player options.
- Live preview on the focused live channel card while browsing, with a **Preview audio** toggle.
- VOD / clip **Playback speed** (0.5x, 0.75x, 1x, 1.25x, 1.5x, 2x) via the HUD **Speed** pill or Player options (`setPlayRate` on TV, readrate in the simulator).
- VOD seeking: Left / Right (±10 s when the HUD is hidden), remote FF / RW (±30 s), click / drag on the progress bar.
- Left / Right channel switching on live streams with an on-screen channel card (toggle in Settings).
- **Save position for the VOD** on live streams; the matching past broadcast resumes from that point.
- Double-tap to play/pause and long-press for BACK (pointer gestures).
- Playback pauses when the app goes to the background and resumes on return.
- Followed-live toasts while the app is open (checked every minute; toggle in Settings).

### Chat
- Continuous **Chat width** (15-50 %) and **Chat panel height** (35-100 %), plus independent **Chat font size** (4 sizes) and **Emote size** (3 sizes).
- Grey deleted / moderated messages (with `/` marker) and **Hide moderator messages** toggle.
- Configurable remote colour buttons in the player (Settings > Remote keys): toggle chat, move chat side, cycle chat layout, chat settings, pause chat, write, play/pause, quality, PiP, reload.

### Browsing and library
- Categories auto-focus their first live stream when opened.
- Home rows show/hide: followed live, live channels, top categories, continue watching.
- Favorites gain a **Past broadcasts** row with the latest 5 archives per favorite channel.
- Live preview on focus, PiP corner/size and the new Home toggles are available in Settings.

### Platform
- In-app updates like ytnative: Settings > About checks GitHub releases and installs the IPK through Homebrew Channel with SHA-256 verification.
- Windows simulator now plays **real video** (VOD, clips and live through the local proxy) via `ffmpeg` at 640x360, video only.
- New release workflow assets: IPK, Homebrew manifest, `repo.json`, `SHA256SUMS`.

## 0.3.0

- Chat pause (Player options), mention highlighting for the signed-in viewer, automatic raid following (toggle in Settings).
- Live streams auto-refresh up to 3 times after a stop/failure.
- Cold-launch deep links (`{"channel":"..."}` / `{"vod":"..."}`).
- Favorite channels sort first in Following rows and carry a gold star on cards.
- Version 0.3.0.

## 0.2.0

- Chat customization (background, opacity, size, side, vertical anchor, height, timestamps, badges, emotes) with a live preview in Settings and an in-player chat settings panel.
- Single-line chat ticker at the bottom scrolling right-to-left, with backlog-aware speed; long unbroken chat words wrap inside the panel.
- Picture-in-picture while browsing; signed-in chat writing via on-screen keyboard; configurable sidebar entries.
- Version 0.2.0.

## 0.1.0

- First release: native LG webOS Twitch client with live streams (ad-free local proxy), past broadcasts, clips, IRC/VOD chat, BTTV/FFZ/7TV emotes, favorites, history, search, following, settings and English/Italian UI.
