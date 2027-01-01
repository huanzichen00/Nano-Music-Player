# Nano Music Player

The iOS development version shares the desktop iPod interface and Rust services.
Signed device builds and basic playback are verified; lifecycle acceptance is
tracked in the [UI QA report](docs/IOS_UI_QA.md). See the [development plan](docs/IOS_DEVELOPMENT_PLAN.md),
[build instructions](ios/README.md) and [computer import tool](docs/COMPUTER_TRANSFER.md).
On the desktop, **File → Sync to iPhone…** opens a USB device manager for
previewing and merging music, playlists, lyrics and listening data into the phone.
See [iPhone sync](docs/IPHONE_SYNC.md) for scope and phone-edit preservation rules.

English | [简体中文](README.zh-CN.md)

A Rust/Slint desktop music player inspired by the seventh-generation iPod nano. Device Mode fits the window to a narrow bezel and Home button; Screen Mode shows the display alone. Music playback, library browsing, keyboard navigation and synchronized lyrics work together through one action dispatcher.

See the [0.1.1 integration record](docs/RELEASE_0_1_1.md) for included branches,
merge compatibility changes and verification results.

## Download

Prebuilt packages are available in [GitHub Releases](https://github.com/huanzichen00/Nano-Music-Player/releases/tag/v0.1.3):

| Platform | Package | Installation |
| --- | --- | --- |
| macOS Apple Silicon | [ZIP](https://github.com/huanzichen00/Nano-Music-Player/releases/download/v0.1.3/Nano-Music-Player-0.1.3-macos-arm64.zip) | Extract and move Nano Music Player.app to Applications |
| Windows x86-64 | [ZIP](https://github.com/huanzichen00/Nano-Music-Player/releases/download/v0.1.3/Nano-Music-Player-0.1.3-windows-x86_64.zip) | Extract the complete folder and run `nano-music-player.exe` |
| Linux x86-64 | [tar.gz](https://github.com/huanzichen00/Nano-Music-Player/releases/download/v0.1.3/Nano-Music-Player-0.1.3-linux-x86_64.tar.gz) | Extract and run `./nano-music-player`; built on Ubuntu 22.04 |

The release includes `SHA256SUMS`, installation notes and runtime requirements. macOS releases are ad-hoc signed and not notarized; Windows releases are unsigned. Windows/Linux native builds and download checksums have been verified, while physical audio output, desktop integration and gestures still need manual testing on those platforms.

## Run

Requires Rust 1.92 or newer and a working system audio output.

```sh
cargo run
# Use a separate library and configuration directory:
cargo run -- --config-dir ./local-config
```

On macOS, `scripts/package-macos.sh` builds `target/Nano Music Player.app`. Add `--debug` for a quicker development build. The UI images are embedded in the executable. The release workflow applies an ad-hoc signature; Developer ID signing and notarization are not configured.

Use **File → Import Music Folder** or **Cmd/Ctrl + O** to import folders recursively. Importing reads your music and keeps a metadata cache in SQLite; it does not rewrite song files. Audio remains at its original location; SQLite contains paths, metadata, artwork and lyrics. There is no configured library cap; practical limits are disk space and RAM. MP3, M4A, FLAC and WAV are supported. M4A playback uses Symphonia's AAC/ALAC decoders; AAC M4A is covered by an actual fixture test. Unsupported or damaged files are reported and skipped.

On macOS, File, Playback, View and Help are native menus at the top of the screen. Slint’s Winit/Muda integration handles them; software-rendered test snapshots show fallback menus inside the window.

## NetEase Music (desktop development build)

Open **NetEase Music** on the first Home page or under **Music**. Select **Search songs**, enter a song or artist, and press Return or click the search row. For personal playlists, choose **Scan to sign in**, scan and confirm in the NetEase Cloud Music phone app, then open **My playlists**. On macOS, the helper saves sign-in credentials in Keychain and checks them when you first open NetEase Music. **Sign out** removes them. Without Keychain storage, login lasts for the current session. The player uses no Musicfox account files or settings.

Sign in to browse **Liked Songs**, **Daily songs**, **Daily playlists** and your NetEase **Recently Played** history. Select a song in **Personal FM** to start a queue that fetches more songs as you approach the end. You can also request more from Play Queue.

**Sync playback history** on the NetEase home page is on by default when signed in. After one second of listening, the player sends a start event to NetEase. When a song ends, you skip, or you quit normally, it reports the song ID, end reason and listening time rounded to the nearest second. On macOS, reports include the playback source when available, using the song’s album when no source is known. The macOS helper posts one desktop event per upload to NetEase’s clientlog3 service with the event time, duration, available bitrate, Nano and macOS versions, and the NetEase session and device identifiers for that host. Uploads stay in memory and require a matching filename in the server receipt. Other desktop builds use Web events without playlist or album metadata. Pauses and skipped time do not count. Guest sessions and local files are excluded. Switching sync off discards unsent session data. Switching it back on takes effect with the next track. Successful start and end replies invalidate the cached Recently Played list. The local playback log records the report phase and outcome without song or account identifiers. When Recently Played loads, Nano checks up to 32 recent plays against cloud song IDs and playback timestamps in memory. The log records only counts of new matches and outstanding plays. A match does not identify which device played the song. Failed reports are not retried. NetEase determines what appears in Recently Played and listening rankings.

When signed in, use the first row on an artist or album page to save it or remove it from your collection. Browse **Saved artists** and **Saved albums** on the NetEase home page.

Clear the search field to see recent searches. Select a term to reuse it or click **×** to remove it. This device remembers up to 20 terms separately for the local library and for NetEase songs, artists, albums and playlists.

**Manage playlists** lists editable playlists you own. New playlists default to private. Click **Visibility** to switch between private and public. From **Add to playlist**, choose **New cloud playlist** and confirm **Create and add song** to include the selected track. Open an existing playlist here to rename it or confirm permanent deletion. These changes affect your NetEase account.

Use **Search playlists** for public playlists. **Discover music** opens charts, popular playlists by category, popular artists and new releases by region. These pages work without signing in. Open a result to browse it, then select a song to play.

Choose **Search artists** or **Search albums** to explore the catalog. An artist page lists popular songs and albums with release dates and track counts. Open an album and select a track to start playback there. Going back restores the previous results and selection.

Press **D** on a selected or playing track, or click **ⓘ** beside a song. Open the artist to browse albums and popular songs, or open the album for its track list. Songs with several credited artists offer a choice. Use **J / K** to select, **Enter** to open and **D** or **Esc** to close. Browsing keeps the current song playing.

Selecting a song snapshots the loaded results as a queue and opens the existing Now Playing view. Track List shows that queue. Pause, skip, seek, shuffle and repeat work as usual. New searches leave the queue intact. For longer lists, use Load more before choosing a song.

After switching to local music or reopening the player, select **Resume last queue** on the NetEase home page to restore the queue, shuffle order and playback position. A normal quit saves the most recent queue’s track metadata, account ID and playback state locally. Only the same account can see its saved queue. Guest queues appear only when signed out. Signing out deletes the record. Playback requires a fresh request and never starts automatically on launch.

Press **A** on a NetEase song or in Now Playing, or choose **Song actions** in the **D** details dialog. Sign in to like or unlike a song, or select **Add to playlist** to choose a playlist you created. When browsing one of your own playlists, choose **Remove from playlist** and confirm to remove a track. The menu also offers similar songs and a link to copy. With a NetEase queue active, **Add to queue** plays your picks in the order you add them, before the remaining playlist. **Play next** moves a new pick ahead of all other requests. Your picks stay together even in shuffle mode. On the queue page, you can remove any entry other than the playing one.

Choose **Song comments** in the song actions menu to read recent comments. Select **Popular comments** at the top for the popular feed. Open a comment to read the full text and any quoted reply. Scroll with the wheel or **J / K**. Comments are read-only.

Lyrics open automatically. Press **Y** to hide or show them. By default, the line under the original shows a translation when available, otherwise romaji. Click **Trans.** (**T**) or **Romaji** (**Shift + R**) under the seek bar to switch. Select the active option again for originals only. **T** and **Shift + R** also work in Landscape Lyrics (**Q**). This choice lasts for the NetEase session and leaves local playback settings unchanged.

NetEase supplies the translations and romanization. Language and availability vary by song. Each line follows the original timestamp and unmatched lines show only the original. Switching views works without DeepSeek and never starts a generation request.

The [Musicfox NetEase SDK](https://github.com/go-musicfox/netease-music) requests standard quality and accepts only songs authorized for full playback. Each song buffers to a temporary file before playback. Switching sources or quitting normally removes the file. Online tracks stay out of the local library, local play counts and iPhone sync. Availability depends on the network, account permissions and upstream API changes.

With **Settings → Playback → Gapless Playback** enabled, the desktop player buffers one upcoming NetEase song while the current one plays. If the file is ready, playback continues on the same audio output. A slow connection or an unavailable song can still cause a pause. Repeat One reuses the current file.

The macOS packaging script uses Go 1.22 or later to build and bundle `nano-netease`. The packaged app runs without Go or Musicfox installed. For `cargo run`, first run `scripts/build-netease.sh --debug` to put the helper beside the player. Omit `--debug` for `cargo run --release`.

## Keyboard and mouse

| Category | Shortcut | Behavior |
| --- | --- | --- |
| Playback | Space | Play / pause |
| Playback | [ / ] | Previous / next track, also 【 / 】 |
| Playback | - / = | Decrease / increase volume by 5%, hold to repeat |
| Music | X / Shift + X | Seek back 1 / 5 seconds, hold to repeat |
| Music | V / Shift + V | Seek forward 5 / 10 seconds, hold to repeat |
| Playback | Cmd/Ctrl + Right / Left | Next / previous track |
| Playback | Cmd/Ctrl + Up / Down | Volume; holding the keys repeats |
| Playback | M / S | Mute / shuffle; S opens/closes subtitles during video playback |
| Playback | R | Cycle repeat |
| Playback | Shift + R | Show / hide cached romaji on Now Playing; generate it when missing or outdated |
| Playback | N | Now Playing |
| Playback | Y | Toggle lyrics on Now Playing |
| Playback | T | Show / hide translation on Now Playing; generate a missing translation when enabling |
| Playback | P | Open / close Practice Mode (desktop) |
| Playback | Cmd/Ctrl + Alt/Option + M | Mark the current song position |
| Playback | Cmd/Ctrl + Alt/Option + Left / Right | Practice from the previous / next marker |
| Playback | Cmd/Ctrl + Alt/Option + R | Restart the current practice section |
| Navigation | Up / Down or K / J | Move visible selection |
| Navigation | L / Enter | Open or activate selection in lists; Enter opens Home icons |
| Navigation | H / Escape / Backspace | Back in lists, restoring the previous selection |
| Navigation | Shift + H | Physical Home button |
| Navigation | B | Open / close Device Information |
| Navigation | D | Open / close Track Details for the selected or playing song; automatically read long text horizontally |
| Navigation | F, then A–Z | Jump to the first matching list entry and scroll it into view |
| Navigation | Left / Right | Home grid/pages; back/activate in lists; seek on Now Playing, including when volume is selected |
| Application | Q | Toggle Landscape Lyrics (desktop) |
| Application | Cmd/Ctrl + O / F | Import folder / search library |
| Application | Cmd/Ctrl + Comma | Settings |
| Application | Cmd/Ctrl + 1 / 2 | Device Mode / Screen Mode |
| Application | Cmd/Ctrl + Plus / Minus | Zoom; Cmd/Ctrl + Equals also zooms in |

On desktop, hold a Home icon for about 0.35 seconds until it lifts, then drop it on another icon to swap them. Pause at the left or right edge to change pages. Drop on empty space to cancel. The layout is saved automatically.

**Home** (the round bezel button, or Shift + H outside text entry) returns to the Home screen through in-app dialogs. In Genius, **H / Left / Escape** closes the preview and **L / Right / Enter** creates or retries the playlist, then plays a ready result. Configured navigation bindings apply there too. Home hides an unfinished playlist draft; **New Playlist** resumes it. A save already started finishes in the background.

On desktop, **B** toggles the device-information panel. **D** opens a rounded Track Details dialog for the selected song, or the playing song when no song row is selected. Its title, artist and album begin at the start of the full text; long fields then scroll smoothly to the end and back, while short or empty fields stay still. The displayed song stays pinned when playback changes. Escape or Backspace closes the dialog before navigating the underlying page; Home closes it and returns Home. B/D respect text editing, other dialogs and custom bindings.

In desktop text fields such as search, playlist names and feed URLs, type **`jk` within 250 ms** to leave editing without changing the text. Type slowly or paste for a literal `jk`. Password fields are exempt. Press `i` to edit search again or `h` to go back. Other app shortcuts pause during editing. Search retains its Enter and Escape behavior.

On a regular screen, type `:help` and press Enter. Choose **Default navigation**, **Commands**, **Playback & lyrics**, **Search & editing** or **Practice Mode** with `j` / `k`, then press `l` or Enter. You can also click a section. Inside a section, scroll with `j` / `k` or jump to the top or bottom with Home / End. Press `h` or Escape to go back one level, or use `:q` to close the manual.

Try `:home`, `:search`, `:now`, `:toggle` (play / pause), `:prev`, `:next`, `:mute`, `:lyrics` or `:keys`. Escape cancels command entry. Use `:black` for black mode and `:light` for classic colors. The choice persists across restarts. Playback remains accessible across screens and during background scanning. **Help → Keyboard Shortcuts** displays the currently loaded bindings, grouped into the three categories above.

- Both `:search Live Mix` and the local search box accept space-separated terms in any order. Each term must match the same song’s title, artist, album or genre. For example, `Summer Alice` finds “Summer” by Alice. Matching ignores case and full-width versus half-width differences. The field keeps your original text. Press `jk` quickly to navigate the list.
- `:volume 35` or `:volume 35%` sets the volume to 35% and unmutes playback. The range is 0–100.
- `:seek 1:20.5` jumps to 80.5 seconds. Use `:seek +10` or `:seek -5` for relative jumps.
- Add `on` or `off` to `:mute`, `:shuffle` or `:seamless`. Use `:repeat off`, `:repeat all` or `:repeat one` to set a repeat mode. Omit the argument to toggle or cycle as before.

For those four playback commands, `:font` and `:practice`, press Tab or Shift+Tab to cycle through matching arguments. You can also click a suggestion. Press Enter to run the command. For example, type `:practice de`, press Tab to complete `delay`, then enter the number of seconds. Pressing Tab again keeps the number you typed.

Use `:seamless` to toggle gapless playback for local music and NetEase. The setting persists across restarts. Use `:repeat` to cycle repeat modes, `:queue` to open the NetEase queue or current local album, and `:details` to view song details. Type `:device` or press the default shortcut `B` to check battery levels for your Mac and supported headphones.

On macOS, **Option + R** is a native global shortcut that restores and focuses the running player from other applications. **Option + Shift + R** hides the player while playback continues; Option + R brings it back. These work independently of AeroSpace and the in-app keymap. See [macOS integration](docs/MACOS_INTEGRATION.md#focus-with-option--r).

Added desktop tools—including AI Services, shortcut dialogs, playlist editing, Genius, podcast subscription, subtitles and computer-side iPhone sync—share rounded surfaces and blue actions. See the [desktop UI previews and verification](docs/DESKTOP_UI.md). The classic iPod screens and iPhone interface keep their existing appearance.

Available lyrics appear by default over the artwork in a translucent, left-aligned panel. Click the cover or lyrics to toggle this overlay together with the seek bar, repeat, shuffle and album track-list controls. Artwork fits the available region without cropping, including portrait and landscape images. Transport and volume remain available at the bottom. Lists and lyrics accept mouse-wheel, trackpad and pointer scrolling, with [rubber-band resistance and spring-back](docs/OVERSCROLL.md) at their boundaries. Horizontal scrolling changes Home pages; the page-dot area also supports a mouse drag. Drag the bezel to move the window. Resize its edges or use zoom shortcuts; the display keeps its aspect ratio. Device Mode has a rounded transparent outer silhouette. **Settings → Appearance → Keep on Top** (also in the native View menu) starts enabled and persists your choice. macOS three-finger dragging is controlled by the system's trackpad settings.

On macOS, **Settings → Appearance → Song Cover Wallpaper** follows the current music artwork. It defaults off and persists your choice. The cover is centered intact over a blurred version of itself that retains 75% of its brightness. Pausing keeps it visible; missing artwork, stopped/failed playback, videos and podcasts restore the previous wallpaper. Turning the option off or quitting normally also restores it, while respecting manual wallpaper changes. Rendering runs locally in the background without network or Automation permission. Original URLs and display options are saved to `wallpaper/originals.archive` in the configuration directory before changes, allowing recovery on the next launch after an interrupted session.

Apple's [NSWorkspace wallpaper API](https://developer.apple.com/documentation/appkit/nsworkspace/setdesktopimageurl(_:for:options:)) applies to the current desktop of connected displays; this feature does not traverse every Space. Return to the desktop where you enabled it before disabling or quitting. Dynamic wallpaper restoration uses the image URL and options returned by macOS; animation state is not guaranteed. Ultrawide and portrait displays fit the complete generated wallpaper, with dark borders when needed.

## Games

Open **Games** on the second Home page. Tap a game or use Up / Down and Return. Esc goes back. Each game keeps its best score in the current profile’s `game-scores.json`.

- **Vinyl Breaker**. Move the paddle with the mouse, a finger or the arrow keys. Tap or press Space to serve and P to pause. Catch drops to widen the paddle, split the record or pierce bricks. Missing covers turn into colored records.
- **Music Quiz**. Import at least four different song titles. Easy plays ten seconds, Hard plays three with same-artist choices, and Rediscover draws from older favorites. Audio questions pause playback and resume it on completion or exit. Cover art needs four distinct album covers and lets music continue. Answer up to ten questions with 1–4. Tap a star or press F to rate a result five stars. Selecting its title starts a new queue with that track.
- **Rhythm Rider**. Join a local song or a buffered NetEase track at its current position. Lyrics scroll under the input ring, with the current character highlighted. Rider uses supplied word cues first, estimates character timing within timed lines, and distributes untimed lines across the track as a rough guide. When a note reaches the white ring, tap or press Space for gold, or hold through the blue tail for a high jump. The chart estimates a common pulse from nearby bass, midrange and treble attacks, following tempo changes while keeping jumps on recorded onsets. The white ring pulses only on jumps. Standard is the default. Each jump has at most one optional star, even in choruses and FEVER. You can keep your combo with just taps and holds. Pause with P and select Dense or press M to try star runs, double jumps and dives. Both densities use the same jump times, scoring and timing windows and include relays, stars and timed releases. Four consecutive hits earn 100 extra points, or 200 if all four are Perfect. Timed jumps build a combo and earn points. Tap again as each optional star reaches the ring. Each star adds 75 points. Each Perfect or star fills one segment of the meter. Five segments double the next five wall scores. P pauses or resumes playback and the game together. After a track change, the next round follows the new song automatically. With no song loaded, tap to start 60 seconds of silent practice.
  The signed hit error shows early (−) or late (+) presses. Pause with P and use the arrows or on-screen buttons to move notes by 10 ms at a time, up to ±250 ms for this app session. Positive values delay notes. Playback and lyrics stay in sync. The pause panel shows the median timing error for up to 12 recent manual hits. After at least eight hits with a consistent bias, press S to apply the suggested offset. Press R to reset the offset to zero. Accuracy counts Perfect as full credit, Good as half and misses as zero.
  Some blue holds end in a green diamond. Release as it reaches the ring to earn 50 extra points, doubled during a streak bonus. The diamond follows an accent or a stable half-beat. Missing it costs no combo if you clear the wall. You can still tap the next pink star.
  A sustained increase in energy and repeated beats over at least three seconds can trigger faster star runs in Dense mode. This estimates energetic passages such as choruses. Jump times and playback speed stay fixed.
  In Dense mode, tap again on purple rings to double jump across steps and floating platforms. Tap the red down arrow, swipe down or press ↓ to dive. These aerial cues count as stars. Skipping them preserves your combo.
  Five filled segments trigger FEVER. Look for a rainbow trail between the next five walls and faster runs in Dense mode. Only runs still offscreen can change. A firework burst marks the end.
  **Auto demo**. Tap Auto in the title bar or press A to let Rider play the current chart. The green AUTO button hands control back. The demo follows playback, seeks and track changes, keeps your density and timing offset, and ignores gameplay taps. With no song selected it starts silent practice. Any round that used Auto is excluded from personal bests. Leaving Rider turns Auto off.

## Notes (desktop)

Open Notes on the second Home page. Each note is a UTF-8 text file under `Notes/` in the current profile.

- Move with `j` / `k`, jump to the first or last item with `g` / `G`, open with `l` or Enter, and go up with `h`.
- Press `a` to create a file (`.txt` is added automatically) or end the name with `/` for a folder. Use `r` to rename or `d` then `y` to move an item to `Notes/.Trash/`.
- Ctrl+A/E go to the start/end of a line, Ctrl+B/F move one character, and Ctrl+P/N move up/down a line. Tab and Shift+Tab indent and outdent the current or selected lines by four spaces.
- Ctrl+S saves. Esc saves and returns to the directory. Press Ctrl+G then Enter to discard unsaved edits, or Esc to cancel the prompt. Colons are ordinary text.

## Practice Mode (desktop)

Open the panel with `:practice`. Press Tab or Shift+Tab after `:practice` to cycle through arguments. The panel also accepts `:` commands.

- Use `:practice on` or `:practice off` to set the mode. `:practice close` closes the panel and cancels the countdown.
- Set a five-second countdown with `:practice delay 5` and a two-second lead-in with `:practice lead 2`.
- Save the current position with `:mark Chorus A` or omit the name for automatic numbering. Use `:practice prev` or `:practice next` to start at an adjacent point.
- Use `:practice start` to begin, `:practice restart` to repeat the section, or `:practice cancel` to cancel the countdown.

Open **Playback → Practice Mode**, or choose **Practice** at the top right of the music Now Playing screen. Enable practice, set **Start delay** from 0 to 30 seconds (default 3) and **Lead-in** from 0 to 10 seconds (default 0), then press **Space** or choose **Start practice**. The song stays paused while audio is prepared and the countdown runs. Lead-in starts playback before the selected position so you can hear the preceding music; it is separate from the silent countdown. In practice mode, Space starts the countdown directly over the current screen without opening the practice panel; during playback it pauses, and during a countdown it cancels. Outside practice mode, pause/resume continues immediately.

Use **Mark position** to save the current position, or **New point** to enter a name and time such as `01:02.500`. Points are sorted by time. Click a point to jump there and start a new countdown, or choose **Locate only** to move there and remain paused. **Edit point** changes its name/time; **Delete** removes it. **Restart section** returns to the current section's starting point, with the configured lead-in and countdown. Points are stored per song file path in `practice.json` alongside the saved delay settings and survive restarts.

While practice is enabled, selecting another song starts its preparation countdown and reaching the end of a song stops playback. **Cancel** or Space cancels a pending countdown. Closing the panel, disabling practice, changing songs or switching to video/podcasts cancels the old pending start. The shortcuts above can be changed in **Settings → Keyboard Shortcuts**; existing custom bindings keep precedence. Practice Mode is available only on desktop.

## Landscape Lyrics (desktop)

Choose **View → Landscape Lyrics** for a rounded wide window with album artwork on the left and lyrics on the right, beneath a compact song-title and artist header. Synchronized lyrics scroll automatically with playback. Drag the artwork to move the window, and resize its edges to change the display size. **Escape** exits and restores the previous player window; the View menu also toggles this display.

Playback and the queue continue unchanged when entering or leaving this view. **Space** retains the existing play/pause and practice-countdown behavior, including starting or cancelling the countdown when practice is enabled. **Q** toggles Landscape Lyrics and **P** opens or closes Practice Mode; both can be changed in **Settings → Keyboard Shortcuts**. This desktop view is temporary and does not reopen automatically after restarting the app.

## Podcasts (desktop)

Open **Home → Podcasts → Add Subscription…**, paste a show's RSS URL, preview it, then subscribe. Show information, artwork and episodes are fetched automatically; audio is downloaded on demand. Public feeds usually need no account or API key.

Shows support manual refresh and unsubscribe. Tap an episode to play, or its information button for its description and download/played-status actions. The native-style lists use unread blue dots and chronological episode order, automatically continuing to the next unplayed/partly played episode. Playback shares the song screen, with position, repeat, 30-second rewind, speed and episode controls revealed by tapping the cover. Unsubscribing retains downloads and listening history.

Podcasts use a separate desktop database/cache and do not enter the music library or iPhone sync. Search and streaming are deferred. Half/normal/double speed currently changes pitch along with playback rate. See [implementation and verification](docs/PODCAST_IMPLEMENTATION.md).

## Lyrics

The import, search and generation options below apply to local tracks. For online songs, see [NetEase Music](#netease-music-desktop-development-build).

In Now Playing, swipe or scroll horizontally to the right across the artwork, lyrics or song details to return to the previous list. The small **Back** control at the top left does the same; H/Escape also works. Playback continues. Vertical movement scrolls lyrics, and dragging the seek/volume sliders keeps their normal behavior. Buttons, icons and sliders use the normal arrow cursor. An optional AeroSpace workspace-follow helper is documented in [macOS integration](docs/MACOS_INTEGRATION.md).

Use **File → Import / Replace Lyrics** or **Settings → Lyrics → Find / Edit Lyrics → choose a song → Lyrics for Track** to associate a `.txt` or `.lrc` file with the selected song (or the playing song outside a song list). Manual imports take precedence and persist their content across restarts and rescans, even if the source lyrics file moves. **Remove Lyrics** suppresses automatic lyrics; **Use Automatic Lyrics** clears that choice and discovers lyrics again from embedded audio tags and nearby lyric files. It does not search online.

Automatic discovery checks a same-name `.lrc` beside the audio first, then `.txt`, then embedded synchronized/plain tags. Extension matching is case-insensitive. Blank sidecars fall back to the next source. TXT remains literal, scrollable text.

LRC supports repeated timestamps, decimal fractions, positive/negative offsets, UTF-8, UTF-16 and GBK sidecars. The current line follows the audio engine's playback position and scrolls into view. Seeking updates the highlight.

**Word highlighting** starts automatically when enhanced LRC or NetEase YRC supplies word timing. Now Playing and presentation mode mark the current word in bright cyan. For example, `[00:01.00]<00:01.00>Night <00:01.50>sky<00:02.00>` highlights “Night” at 1 second, “sky” at 1.5 seconds and clears the word highlight at 2 seconds. For line-only LRC, the desktop portrait player estimates word timing from the line duration and stops highlighting during extended breaks. Estimates may differ from the vocals. Translations and romaji stay aligned by line. Reimport any enhanced LRC you manually imported with an older version to restore its word timing.

Songs without lyrics or artwork still play normally and show an appropriate fallback. Unsupported SYLT timestamp units fall back to plain lyrics.

**Settings → AI Services** accepts a masked API key and model name (default `deepseek-flash`). You can alternatively set `DEEPSEEK_API_KEY` before launching; this takes precedence and is never copied into the credential file. Opening the dialog leaves the key field empty, and saving an empty field retains the saved key. Credentials are kept separately in `deepseek.json` inside the configuration directory, with owner-only file permissions on macOS/Linux. This is a local plaintext file, and both it and temporary credential files are excluded from Git.

Open **Lyrics for Track → Generate Romaji** for a song with Japanese lyrics. This explicit action sends its title, artist and existing Japanese lyric lines to the [DeepSeek API](https://api-docs.deepseek.com/api/create-chat-completion/); DeepSeek account usage applies. Generation runs in the background and adds smaller romaji beneath the original lines without changing lyric text or LRC timestamps. Repeated lines share one reading, and non-Japanese lines stay unchanged. Romaji persists in SQLite and works offline after generation. Editing the source text or line timestamps hides outdated annotations until you regenerate.

On desktop Now Playing (including volume selection), **Shift + R** shows/hides a matching cached romaji annotation. If the annotation is missing or outdated, Shift + R starts the existing background generation flow for the current music track, using its Japanese lyrics and configured DeepSeek credentials. **Japanese Readings** in Settings → Lyrics only saves the display preference and does not request generation. Existing custom bindings take precedence. **Cancel Romaji Generation** discards pending results and stops further batches; an HTTP request already in flight can finish within its 120-second timeout. **Remove Romaji** deletes the annotation while keeping original lyrics. Incomplete or invalid responses never replace a previous annotation. Kanji readings can be ambiguous, so generated readings should be checked. Original lyrics and timestamps remain unchanged.

Open **Music → Genius** or the Genius control on Now Playing to create a playlist based on the selected song. DeepSeek chooses from a frozen snapshot of available local song metadata. The preview retains recommendation order; **Refresh**, **Play** and **Save** use that order and the existing playlist storage. It is a local-library recommendation feature; see [`docs/DEEPSEEK_GENIUS_TRANSLATION_PLAN.md`](docs/DEEPSEEK_GENIUS_TRANSLATION_PLAN.md) for its validation and cancellation rules.

Open **Settings → Lyrics** on the iPod screen. **Translate To** selects English / 简体中文 / 日本語; **Translate Current Song → Translate Lyrics** translates the playing song. The native Playback menu has the same commands. The target language persists independently of the interface language. Original lyrics, translation and optional romaji stay paired by original line and timestamp. A valid cached translation opens offline; **Regenerate Translation** requests a new result. **Show Translation** and plain **T** toggle the same persisted display setting. Turning T on also generates a missing translation, first finding source lyrics online if necessary; Settings' Show Translation only changes the display. Original lyrics stay visible; when On, translation appears underneath each original line and romaji is hidden. When Off, your existing **Shift + R**/romaji preference returns. A translation that finishes later cannot override T-off. **Cancel Translation** and **Remove Translation** manage pending requests and the cache.

When the song has no lyrics, **Translate Lyrics** first searches [LRCLIB](https://lrclib.net/docs) for a matching recording, using DeepSeek discovery as an optional fallback before translating. A plain-text result also allows DeepSeek to look for an existing timed source, checking the recording's studio/live version, album and duration; it never invents timestamps. Finding lyrics needs no DeepSeek key. Matching handles typography, featured credits and album release labels while preserving recording versions and duration checks; conflicting results continue through exact recording lookup and optional discovery before reporting that lyrics could not be verified. Requests are spaced, provider cooldowns are respected, and repeated misses are cached briefly. **Settings → Lyrics → Find / Edit Lyrics** lets you choose any song without playing it, then find lyrics from its dedicated page. **Find Lyrics Online** performs just that lookup and keeps its status visible. Existing synchronized lyrics and manual imports are retained; **F** can retry downloaded plain text and upgrade it when a matching timed source exists. Downloaded lyrics preserve real LRC timestamps, or stay untimed when only plain text is available. Manual imports/removals and changed songs take precedence over pending results. Downloads use the existing local lyrics association and keep the source URL, so they work after restart. Nothing modifies audio files. See [lookup and translation verification](docs/TRANSLATION_SETTINGS.md).

For lyrics and Genius, network requests occur after an explicit action. Lookup sends song metadata to LRCLIB and, only if needed and configured, DeepSeek; translation sends source lyric text to DeepSeek. DeepSeek account usage applies. Cancellation prevents further stages and result application; an HTTP call already in flight remains bounded by its timeout.

## Playlists

Open **Music → Playlists → Add Playlist** or **File → New Playlist…**. The Add Playlist entry participates in J/K navigation above All Songs; press Enter to open it. Optionally enter a name, press Enter to leave the name field, and select songs with checkboxes or **J/K + Space**. Review is available as soon as you select a song; a blank name receives a unique New Playlist N name. Choose Review, arrange the order with Move Up/Move Down or Remove, then Create. Saved playlists appear in Music → Playlists and survive restarts; their playback queue follows your chosen order. Cancel leaves the library and playback unchanged. Saving happens in the background; a failed save retains the draft for retry.

Names must be nonempty, single-line and at most 100 characters; duplicate names are rejected regardless of case. Missing paths remain stored and songs absent from the current library are skipped. Saved playlists support editing songs and their order; deleting an entire saved playlist and iTunes synchronization are not included yet.

## Song ratings

On Now Playing, tap the artwork to reveal controls, then tap the album track-list button. The five bullets above the album songs become stars as you tap or drag to set a rating from zero to five, following the iPod nano guide (page 23). Drag to the left of the first bullet, or press **0**, to clear it; **1–5** sets stars while this strip is visible. Custom shortcuts keep precedence, and text entry retains normal behavior.

The small title above the stars identifies the song being rated. It stays pinned if playback moves to the next song; reopening the track list targets the newly playing song. Ratings save locally in SQLite, survive restarts and metadata rescans, and follow confirmed file rename events. Saving runs in the background, and queued changes finish on close. Failed saves restore the last confirmed rating and show a notice. Audio tags remain unchanged. iTunes synchronization is outside this desktop player's scope.

## Playback, monitoring and smart playlists

**Settings → Playback → Gapless Playback** queues the next eligible song on the same audio sink. Repeat, shuffle, seeking and queue changes invalidate unstarted successors; encoder delay/padding is trimmed where the decoder format provides it. This preserves continuous albums without adding crossfade.

**Settings → Playback** places **Volume Leveling**, **Volume Boost** and **Prevent Distortion** together. Volume Leveling uses ReplayGain tags, with explicit Off, By Song and By Album choices; Volume Boost selects a preamp from −12 to +12 dB. Album mode falls back to track tags when album gain is absent; untagged songs keep their original level. Changes persist and apply to subsequent track loads, including the next gapless successor. User volume remains independent.

On macOS, the player publishes metadata, duration, playback position and optional artwork to Now Playing and accepts play/pause, next/previous and seek commands. Stopping playback or handing audio to video clears music metadata. Physical media-key and Control Center behavior still needs manual hardware verification.

The desktop library uses cached startup followed by a finite background refresh of imported folders. Use **File → Refresh Library** or **Settings → Refresh Library** to discover new files, update metadata and remove confirmed missing entries. Unavailable volumes and incomplete scans preserve cached songs; valid active playback and stable queue slots are retained. Persistent filesystem monitoring has been removed. Imported roots survive restarts and older settings migrate automatically. See [library refresh behavior](docs/LIBRARY_REFRESH.md).

Desktop **Home → second page → Statistics** shows local play counts, a 30-day trend and shortcuts to artist, album and track rankings. Open **NetEase Music** here for weekly and all-time rankings and recent plays from the signed-in account. These lists stay separate from local counts.

**Overview** shows the local counts and a preview of your top artists. **Daily Plays** lists the last 30 days. All Time uses cumulative counts. The local history retains the latest **1,000 qualified plays**, so daily totals and the 7-day and 30-day views may be incomplete. See [desktop listening statistics](docs/DESKTOP_LISTENING_STATISTICS.md) for details.

Desktop album imports and startup library publication automatically enqueue artist-photo lookups. **Statistics → Artist Images** shows progress and retries; unfinished and failed jobs persist across restarts. Verified photos replace artist cover fallbacks in Statistics, with clickable author/license credits. Public MusicBrainz/Wikidata/Commons lookup works without a key; ambiguous names can use configured DeepSeek to select a real candidate, followed by album-ownership verification. This sends artist names and album context to the providers and can consume DeepSeek account usage. See [artist images and queue semantics](docs/ARTIST_IMAGES.md) for persistence, recovery and limitations.

**Music → Playlists** includes Recently Added, Most Played, Recently Played and Never Played. These computed views use available library paths and leave user playlists and Genius intact. Statistics persist in SQLite, with the latest 1,000 qualified plays in listening history. A session counts once after `max(3 seconds, min(30 seconds, half the duration))` of observed listening; unknown durations require 30 seconds. Tracks shorter than three seconds count only on natural completion after observing at least half their duration. Pauses, stalled positions and seeks add no listening time; restarting begins a new session.

## Configuration

Desktop Settings groups Appearance, Playback, Lyrics, Language, Keyboard Shortcuts, AI Services and a direct **Translate Current Song** entry on one page. The translation entry also remains under **Settings → Lyrics**. Each preference has a short explanation; switches show their state, and selection pages mark the saved value. Appearance includes explicit Window Style and Window Size choices. Lyrics keeps display preferences separate from commands for the current song.

The first launch creates `shortcuts.json` (version 9); `settings.json` saves display preferences and interface language. **Settings → Language** selects English (default), 简体中文 or 日本語. **Settings → Appearance → Font** selects Classic, Maple Mono or JetBrains Mono, with bundled licensed fonts and a persisted preference; see [font notes](docs/FONTS.md). Music metadata and lyrics keep their original text. On macOS the default directory is `~/Library/Application Support/Nano.Nano-Music-Player`; Windows and Linux use their native application configuration directories. `--config-dir` overrides this.

Startup shows cached songs and saved manual lyrics before refreshing source files in the background. A slow or blocked file open cannot hide the existing library. Background updates preserve newer imports, lyric edits, and the playing queue.

Videos supports embedded subtitles and matching `.ass`/`.ssa` sidecars. **File → Subtitles…** selects Automatic, Off or a track, imports/replaces a subtitle, or removes its association. Choices persist per video; external files may live in a separate folder. ASS styling and timing are rendered by libmpv/libass. See [subtitle support and verification](docs/SUBTITLES_IMPLEMENTATION_PLAN.md).

Automatic library monitoring is suspended in the playback recovery build, including when older settings enabled it. Manual import and startup source refresh remain available; stored roots and lyrics are retained. This avoids the reproduced macOS file-descriptor exhaustion. See [playback recovery evidence](docs/PLAYBACK_RECOVERY.md).

**Settings → Keyboard Shortcuts** edits bindings in the app. Select an action with J/K, open it with L/Enter, choose **Replace keys** or **Add key**, then press a key combination. **Remove keys** disables that action’s shortcuts, **Default keys** restores its bindings, and **Restore All Defaults** resets the complete keymap. Changes are validated for conflicts, saved atomically, and applied immediately; Escape cancels recording or closes the editor. You can also edit JSON while the app is closed and restart to apply changes. Examples are in [`examples/`](examples/). Shortcut entries contain a semantic action, a key, and exact modifiers. `primary` means Command on macOS and Control elsewhere; `secondary` means Control on macOS and Super elsewhere. Remove a binding to disable it, or add an alias. Duplicate/ambiguous bindings are rejected with a visible message and defaults are used.

Untouched version 1–3 defaults upgrade to the current navigation and F-prefix shortcut. Existing custom chords retain their assignments; version 7 adds B/D only when their actions and chords are free, preserving an explicitly empty version 6 keymap. Version 8 adds practice shortcuts only when their actions and chords are free and preserves empty keymaps. Version 9 moves the old default Practice Mode chord to plain P and adds Q for Landscape Lyrics when free; custom assignments, explicit unassignments and empty keymaps are preserved. Jump to letter can be assigned in Settings. On the desktop Now Playing screen, plain **F** finds missing lyrics online and shows persistent search status. It uses the same lookup as **Find Lyrics Online**, preserves existing synchronized or manually imported lyrics, and does not request translation. Downloaded plain text can be upgraded to a matching timed source. In lists, **F** keeps its letter-jump prefix. Custom F assignments take priority; **Find Lyrics Online** can also be assigned its own shortcut. On Home, H/L move horizontally between icons and pages, J/K move vertically, and Enter opens the selection. In lists, H/L go back/open and J/K move by one row. Arrow keys additionally provide seeking and volume adjustments on Now Playing.

`zoom` ranges from 0.75 to 3.0. A saved `window_width` takes precedence over zoom at startup; `window_height` is used when only height is provided. Remove both dimensions to size the window from `zoom`. Screen Mode preserves 240:432; Device Mode follows the complete hardware ratio 39.6:76.5. The LCD uses one logical coordinate system at every zoom. Resizing persists the resulting dimensions.

## Structure and verification

- `src/input/`: platform key conversion, configurable bindings, centralized context/repeat routing.
- `src/app/`: navigation stack, shared action reducer, controller and settings.
- `src/audio/`: queue/repeat state and a worker owning the audio output, decoder and sink.
- `src/library/`: background scanning, Lofty metadata, SQLite cache and lyrics.
- `ui/`: declarative Slint screens; one root `capture-key-pressed` callback.

```sh
cargo fmt --all -- --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

On macOS, `scripts/check-macos-wallpaper.sh` tests restoration, original display options, manual changes and partial multi-display failures against a fake desktop without changing the real wallpaper. `cargo test --lib wallpaper` covers background rendering, superseded results and playback state changes.

Tests include dispatcher/state regressions, small original MP3/M4A/FLAC/WAV fixtures, embedded lyrics, and headless Slint key/pointer events plus rendered screenshots. GUI test snapshots are written to the system temporary directory. Platform-specific audio output and gestures still benefit from native testing on each target OS.

Settings includes customizable shortcuts, display mode, zoom, per-track lyrics and language. The remaining nonmusic Home icons currently open placeholders. Radio, clock, fitness and photos remain outside this implementation; Playlists includes All Songs and saved user-created lists. Videos imports and plays local files with aspect-preserving frames, transport/seek/volume controls and whole-device landscape rotation. Its list loads cached frame thumbnails for visible rows using FFmpeg in the background; missing/corrupt thumbnails retain a video placeholder. Playback requires a compatible libmpv runtime; import requires ffprobe. See [`docs/VIDEO_IMPLEMENTATION.md`](docs/VIDEO_IMPLEMENTATION.md) for installation, verified formats and platform limits. The player layout follows the provided seventh-generation nano photos and the Apollomaniacs music guide. See [`docs/RESOURCES.md`](docs/RESOURCES.md) for sources, asset provenance and licenses.

Artists, Albums and global Songs sort alphabetically using case-insensitive keys with deterministic tie-breakers. Individual albums retain track-number order. Album and artist rows show representative cover thumbnails.

See [`docs/MACOS_INTEGRATION.md`](docs/MACOS_INTEGRATION.md) for the stable bundle ID and targeted AeroSpace floating rule. The app leaves your window-manager configuration untouched. [`docs/FUTURE_MEDIA.md`](docs/FUTURE_MEDIA.md) records the original video and podcast architecture study; desktop video and podcast playback are now implemented. Implementation phases and verified checks are tracked in [`docs/IMPLEMENTATION_PLAN.md`](docs/IMPLEMENTATION_PLAN.md).

Native macOS Apple Silicon, Windows x86-64 and Linux x86-64 packages are built by GitHub Actions. macOS has additional local runtime verification; Windows/Linux physical audio output, desktop integration and UI behavior remain subject to manual testing.

Saved playlists can be edited from their **Edit** toolbar or **File → Edit Playlist…**. **Add** opens the name/song picker; the red minus then **Delete** removes a row from the draft. Drag the right-hand three-line grip (with edge scrolling), or use **Move Up/Down**, to change order; **Done** saves the existing playlist, and **Cancel** discards changes. Edit, Shuffle and songs share J/K selection; Enter/L opens the selected control. Missing songs remain visible and stored until explicitly removed. Home preserves the draft for reopening through New Playlist. Editing leaves the currently playing queue intact.

**Shuffle** at the top of Songs, album collections and individual album/playlist/genre lists starts a random run scoped to that list. Use J/K and Enter/L to select and activate it. F plus a letter skips the control and jumps to metadata. On desktop, playing a local search result queues only matching songs. Press S to shuffle that queue. Turning Shuffle off restores the list’s original order.

Rightward pointer swipes and horizontal trackpad scrolling return to the parent from library lists. Vertical gestures retain scrolling; small/diagonal motions and text/modal/transition input are guarded.

Home pages use persistent icon trees with a 180 ms ease-out slide for horizontal trackpad input and H/L page changes. Continued momentum at a page boundary does not reset selection or submit more navigation. Turning **Settings → Appearance → Page Animation** off draws the destination immediately; pointer swipes over icons navigate without launching them.
