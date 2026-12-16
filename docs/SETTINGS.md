# Settings reference

Settings opens from the sidebar (or the Account menu). Categories are on the left, options on the right; **OK** changes the focused option, **Left / Right** moves between the panes, **BACK** returns. Every change is saved at once to `settings.json`.

## Playback

| Option | Values | Default | Notes |
|---|---|---|---|
| Quality ceiling | 1080p, 720p, 480p, 360p, 160p | 1080p | Highest variant used for live streams, past broadcasts and clips. **Auto** in the player's quality menu plays the master playlist; a fixed pick uses the best variant at or below that height. |
| Ads skipped notice | On / Off | On | Shows "Ad break skipped" when the live proxy drops a stitched commercial break. |
| Resume past broadcasts | On / Off | On | Past broadcasts continue from the last saved position (kept in Watch History); the position is stored every 5 s while playing and when leaving the player. |

## Interface

| Option | Values | Default | Notes |
|---|---|---|---|
| Language | English, Italiano | English | Interface language (menus, settings, player HUD, chat labels). |
| Accent colour | Purple, Red, Blue, Green, Orange, Pink | Purple | Accent used for badges, focus bars, switches, LIVE indicators and the logo. |
| Card size | 3 / 4 / 5 per row | 4 per row | Columns for 16:9 cards (streams, videos, history, following). Category covers always use the portrait 6-column grid/row. |
| Titles under thumbnails | On / Off | On | Show the title and channel/category/viewers panel under every thumbnail (SmartTube style). Off shows them only under the focused card. |
| OLED black background | On / Off | Off | True black page ground instead of dark slate. |
| Clock on pages | On / Off | Off | Time and date in the top-right corner of list pages. |
| Open sidebar from the left edge | On / Off | On | Left on the leftmost card opens the sidebar; when off only BACK opens it. |
| Start page | Home, Following, Favorites, History, Browse | Home | Section shown at launch. |
| Only live favorites | On / Off | Off | Favorites shows only the channels live now (hides the "All favorites" row). |

## Live chat

| Option | Values | Default | Notes |
|---|---|---|---|
| Show chat by default | On / Off | On | Open the chat panel when a live stream or past broadcast starts. Clips have no chat. |
| Chat layout | Over the video, Beside the video | Over the video | *Over* draws a semi-transparent panel over the picture's side; *Beside* shrinks the video plane to 16:9 and gives the chat an opaque column. |
| Chat position | Right, Left | Right | Side of the screen (or video) the chat occupies. |
| Chat size | Small, Medium, Large | Medium | Chat panel width: 360, 450 or 560 px. |
| Chat background opacity | 100 %, 85 %, 70 %, 55 %, 40 % | 70 % | Background opacity when the chat overlays the video; irrelevant in *Beside* layout (opaque). |
| Timestamps in chat | On / Off | Off | Local HH:MM before each message (live: send time; VOD: replay timestamp). |
| Badges in chat | On / Off | On | Twitch badges (moderator, subscriber, Prime, ...) before names. |
| Emotes in chat | On / Off | On | Twitch, BTTV, FFZ and 7TV emote pictures; Off shows emote names as text. |

## Account & about

- **Account** — when signed in: your login and **Sign out**; when signed out: **Sign in to Twitch**. Signing in opens Twitch's device-code page (`www.twitch.tv/activate`) with a code and QR code. The token is stored only on the TV.
- **About** — version and actions **Clear search history** and **Clear watch history**.

## Player options (from the HUD's Options button)

| Row | Values | Notes |
|---|---|---|
| Quality | Auto, or any offered variant | For live: rebuilds the proxy session with the chosen height (Auto = the setting's ceiling). For VODs/clips: restarts the same position at the chosen variant. |
| Chat | On / Off | Same as the HUD's Chat button. |
| Sleep timer | No timer, 30, 60, 90 min (cycles) | Pauses playback when it runs out. |
| Reload | action | Restarts the live session or rescans a VOD/clip from its stored address (re-resolves after an error). |
| Category | info | The live channel's game/category, when live. |
