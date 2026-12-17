# Settings reference

Settings opens from the sidebar (or the Account menu). Categories are on the left, options on the right; **OK** changes the focused option, **Left / Right** moves between the panes, **BACK** returns. Every change is saved at once to `settings.json`.

## Playback

| Option | Values | Default | Notes |
|---|---|---|---|
| Quality ceiling | 1080p, 720p, 480p, 360p, 160p | 1080p | Highest variant used for live streams, past broadcasts and clips. **Auto** in the player's quality menu plays the master playlist; a fixed pick uses the best variant at or below that height. |
| Ads skipped notice | On / Off | On | Shows "Ad break skipped" when the live proxy drops a stitched commercial break. |
| Resume past broadcasts | On / Off | On | Past broadcasts continue from the last saved position (kept in Watch History); the position is stored every 5 s while playing and when leaving the player. |
| Picture-in-picture while browsing | On / Off | On | BACK from the player keeps the video and audio playing in a small 16:9 window while you browse pages and menus. Its pause/play, expand and close buttons take pointer clicks; **Now playing** in the sidebar reopens the player from the remote. Starting another stream replaces it. |
| Picture-in-picture corner | Bottom right, Bottom left, Top right, Top left | Bottom right | Corner of the mini player. |
| Picture-in-picture size | Small, Medium, Large | Small | Mini player size (320×180, 480×270, 640×360). |
| Autoplay previews | On / Off | On | Focused live channel cards play a live preview while browsing (muted by default); also works in the simulator. |
| Preview audio | On / Off | Off | Play the hover preview's audio. |
| Followed live notifications | On / Off | On | While the app is open and signed in, followed channels going live show a toast (checked every minute). |
| Switch channel with Left / Right | On / Off | On | On a live stream, Left / Right switches to the previous / next channel of the row it was opened from, with an on-screen card. |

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
| Start page | Home, Following, Favorites, History, Browse | Home | Section shown at launch. If that section is hidden in Sidebar settings, the first visible one is used. |
| Only live favorites | On / Off | Off | Favorites shows only the channels live now (hides the "All favorites" row). |
| Home: followed live | On / Off | On | Show the followed channels live shelf on Home. |
| Home: live channels | On / Off | On | Show the top live channels shelf on Home. |
| Home: top categories | On / Off | On | Show the top categories shelf on Home. |
| Home: continue watching | On / Off | On | Show unfinished past broadcasts first on Home. |

## Sidebar

One toggle per sidebar entry: **Account**, **Search**, **Home**, **Following**, **Favorites**, **History**, **Browse**, **Settings** (all On by default). Hidden entries are skipped by the sidebar and its focus navigation. At least one content section (Home / Following / Favorites / History / Browse) always stays enabled; a hidden current section falls back to the first enabled one.

## Live chat

The Live chat page keeps its options in a compact column on the left and a **live preview** on the right; the preview redraws on every change (layout, side, vertical anchor, size, height, background, opacity, timestamps, badges, emotes) with sample messages and badges/emotes.

| Option | Values | Default | Notes |
|---|---|---|---|
| Show chat by default | On / Off | On | Open the chat when a live stream or past broadcast starts. Clips have no chat. |
| Chat layout | Over the video, Beside the video, Single line at the bottom | Over the video | *Over*: semi-transparent panel over the picture's side. *Beside*: the picture shrinks to 16:9 beside an opaque panel. *Single line at the bottom*: a one-line ticker across the bottom of the picture that scrolls from right to left; new messages join from the right edge. |
| Chat position | Right, Left | Right | Side of the screen (or video) the chat panel occupies. Panel layouts only. |
| Chat vertical position | Bottom, Top | Bottom | Vertical anchor of the chat panel. Panel layouts only. |
| Chat background | Dark, Black, Accent, Blue, Green, Red | Dark | Background colour of the chat panel or ticker strip. *Accent* follows the Interface accent colour. |
| Chat background opacity | 100 %, 85 %, 70 %, 55 %, 40 % | 75 % | Opacity while the chat overlays the video (panel or ticker); the *Beside* layout panel is opaque. |
| Timestamps in chat | On / Off | Off | Local HH:MM before each message (ticker too). |
| Badges in chat | On / Off | On | Twitch badges (moderator, subscriber, Prime, ...) before names (ticker too). |
| Emotes in chat | On / Off | On | Twitch, BTTV, FFZ and 7TV emote pictures; Off shows emote names as text (ticker too). |
| Chat width | 15 % – 50 % | 23 % | Continuous panel width (Left / Right moves 1 % in the in-player panel and Settings). |
| Chat panel height | 35 % – 100 % | 100 % | Continuous panel height (in-player panel steps 2 %). |
| Chat font size | Small / Medium / Large / Extra large | Medium | Text size independent from the emote size. |
| Emote size | Small / Medium / Large | Medium | Emote picture size independent from the text size. |
| Grey deleted messages | On / Off | On | Deleted / moderated messages stay in grey (slash marker on the name); Off removes them. |
| Hide moderator messages | On / Off | Off | Hides messages from moderators and the broadcaster. |
| Follow raids | On / Off | On | When a raid arrives, playback switches to the raiding channel automatically. |

### Changing chat settings while watching

Player options › **Chat settings** opens the same options (except "Show chat by default") as a panel on the opposite side of the chat, without stopping playback. **OK** changes or cycles the focused row, **Left / Right** cycles it the other way / changes it too, **Up / Down** moves between rows, **BACK** closes the panel. Every change applies immediately to the real chat, background picture (including shrinking the video plane for *Beside*) and ticker. Rows that do not apply to the ticker layout (Chat position, Chat vertical position, Chat panel height) are dimmed while *Single line at the bottom* is selected. Opening it with the chat hidden turns the chat on.

### Writing in chat

When signed in on a live stream, the HUD shows a **Write** pill and the chat input bar (or the ticker strip) is clickable. Either opens the on-screen keyboard composer (`ChatInputScreen`): letters, digits, punctuation, Shift/ABC, Space, Del, Clear, Cancel and Send. Send/Enter posts through the signed-in IRC connection and shows the message locally; failed sends restore the draft and show "Couldn't send the message". Guests see "Sign in to write in chat"; past-broadcast chat replays are read-only.

## Remote keys

Four options assign the remote's colour buttons inside the player: **Red button**, **Green button**, **Yellow button**, **Blue button**. Values cycle through: None, Toggle chat, Move chat side, Cycle chat layout, Chat settings, Pause chat, Write in chat, Play / Pause, Quality, Picture-in-picture, Reload. Defaults: Red = Toggle chat, Green = Move chat side, Yellow = Cycle chat layout, Blue = Chat settings.

## Account & about

- **Account** — when signed in: your login and **Sign out**; when signed out: **Sign in to Twitch**. Signing in opens Twitch's device-code page (`www.twitch.tv/activate`) with a code and QR code. The token is stored only on the TV.
- **About** — version, **Update** status, **Check for updates** (and **Install the update** when a newer release is found; installed through Homebrew Channel with its SHA-256 check), plus **Clear search history** and **Clear watch history**.

## Player options (from the HUD's Options button)

| Row | Values | Notes |
|---|---|---|
| Quality | Auto, or any offered variant | For live: rebuilds the proxy session with the chosen height (Auto = the setting's ceiling). For VODs/clips: restarts the same position at the chosen variant. |
| Chat | On / Off | Same as the HUD's Chat button. |
| Chat settings | panel | Opens the in-player chat customization panel (see above). |
| Pause chat | On / Off | Freezes chat; incoming messages are dropped until resumed. |
| Write in chat… | composer | When live, chat open and signed in; opens the on-screen keyboard. |
| Save position for the VOD | action | Live only: remembers the live offset so the matching past broadcast resumes there later. |
| Playback speed | 0.5×, 0.75×, 1×, 1.25×, 1.5×, 2× | VODs/clips only; also the HUD **Speed** pill. |
| Sleep timer | No timer, 30, 60, 90 min (cycles) | Pauses playback when it runs out. |
| Reload | action | Restarts the live session or rescans a VOD/clip from its stored address (re-resolves after an error). |
| Picture-in-picture while browsing | On / Off | Toggle for minimizing on BACK (also in Settings › Playback). |
| Picture-in-picture corner | Bottom right, Bottom left, Top right, Top left | Corner of the mini player. |
| Picture-in-picture size | Small, Medium, Large | Mini player size. |
| Category | info | The live channel's game/category, when live. |

Player gestures: double-tap (pointer) toggles play/pause; pressing and holding the pointer sends BACK (hides HUD, minimizes to PiP or leaves). VOD seeking: Left / Right when the HUD is hidden (±10 s), remote FF / RW (±30 s), or clicking/dragging the progress bar while the HUD is shown.
