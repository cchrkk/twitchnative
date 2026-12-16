# What twitchnative remembers

Everything lives in the app's data folder (on the TV: `/media/developer/io.github.cchrkk.twitchnative-data`, falling back to a writable `data/` beside the app, then `/tmp`). Files are written atomically.

| File | Contents |
|---|---|
| `settings.json` | All settings below. Missing keys take their defaults; unknown values are clamped. |
| `favorites.json` | Favorite channels: `login`, display name, avatar URL. Kept on the TV, no account needed. |
| `history.json` | Local watch history: live channels, past broadcasts and clips, with resume positions for VODs. |
| `token.json` | Twitch sign-in (`token`, `login`), written privately by the device-code flow. No password is ever seen or stored. |
| `search_history` (inside `settings.json`) | Up to 8 recent search queries. |

Remove the folder (or use Settings › Clear watch history / clear search history) to reset.

# How ads are skipped

Live streams are played from a small HTTP server the app runs on `127.0.0.1` (ports 8089–8098, first free). It polls Twitch's HLS master/media playlists through Usher and builds a clean timeline for the TV's own player: when the main player type carries a stitched commercial break it transparently fills it from the backup player types (lower quality for those seconds), and drops Twitch's stitched ad markers and segments. Past broadcasts and clips are fetched from Twitch's media playlists / MP4 URLs (clips use Twitch's signed `pulsar` quality list); still-recording broadcasts go through the same local proxy so they get an end added, and Twitch-muted stretches are skipped automatically.

None of this is guaranteed to keep working forever: Twitch changes its player tokens and ad markers regularly. The player types and usher parameters live in `crates/tw-core/src/config.rs` (same defaults as octane-twitch, measured 2026-11).
