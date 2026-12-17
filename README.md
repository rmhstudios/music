# rMhusic

A native desktop client for Apple Music, written in Rust. It runs on Linux, macOS and Windows.

![rMhusic showing a playlist (demo library with made-up artists)](docs/screenshot.png)

- **Sign in with your Apple ID** through Apple's own sign-in page, so two-factor authentication, passkeys and Sign in with Apple all work. rMhusic never sees your password.
- **Two-way library sync** with your iCloud Music Library. Songs, albums, artists, playlists and love/dislike ratings are mirrored to a local SQLite database, removals included. Changes you make in rMhusic (add to library, new playlists, adding tracks, ratings) are applied at once and sent to Apple. If you're offline, they are queued and retried.
- **Full-track streaming** of the Apple Music catalog through MusicKit, controlled from the app. Plays are reported to Apple, so they appear in Recently Played and affect recommendations on your other devices.
- **Lossless playback of files you own.** Point rMhusic at your FLAC/ALAC/WAV/AIFF collection. It matches files to library songs by ISRC, or by title, artist and duration. A matched song plays from your file, decoded locally at its native sample rate and bit depth.
- Catalog search, albums, artist top songs, Recently Played, a play queue with shuffle and repeat, and a 30-second preview fallback.

## What is and isn't possible

Read this before you start:

| | |
|---|---|
| **Lossless streaming from Apple** | **Not guaranteed.** Full tracks stream through Apple's own web player (MusicKit JS), and Apple decides the quality it sends. rMhusic never decrypts anything itself: playback uses the DRM the platform already ships (FairPlay in macOS's web view, PlayReady in Windows' WebView2, Widevine in Chromium browsers). Apple's apps on Apple hardware are the only place lossless is certain. MusicKit doesn't report the codec of a stream, so rMhusic can't show which one you're getting. For guaranteed lossless, play your own copies (CD rips, or FLAC/ALAC bought from Qobuz, Bandcamp, HDtracks…), which rMhusic matches to your library. |
| **App-specific passwords** | They don't work with Apple Music. They exist only for mail, calendar and contacts protocols (IMAP, CalDAV, CardDAV). Apple Music sign-in for third-party apps goes through MusicKit, which rMhusic uses. |
| **"1:1" sync** | The library, playlists and their track order, and ratings are mirrored exactly. Apple's public API **can't delete** library items, **remove tracks** from playlists, or **rename** playlists. Make those changes on another device; rMhusic picks them up on the next sync. Plays of local files aren't reported to Apple. |
| **Developer account** | Apple requires every third-party Apple Music app to have a developer token, which needs a paid [Apple Developer Program](https://developer.apple.com/programs/) membership. Listeners need an active Apple Music subscription. |

## Download

Builds for Linux, macOS and Windows (x64 and arm64) are on the [Releases](https://github.com/rmhstudios/music/releases) page:

- **nightly**: rebuilt from `main` on every merge.
- **v0.x.y**: versioned releases, published when a `v*` tag is pushed.

Each release includes `SHA256SUMS.txt`. The builds are not code-signed yet, so the OS will warn the first time:

- **macOS:** after unpacking, run `xattr -dr com.apple.quarantine rmhusic`, or right-click the binary and choose Open.
- **Windows:** in the SmartScreen prompt, choose "More info", then "Run anyway".
- **Linux:** install `libasound2` and `libxkbcommon-x11` if your distribution doesn't already have them.

## Setup

1. **Create a MusicKit key.** In your Apple Developer account, go to *Certificates, Identifiers & Profiles → Identifiers*. Register a **Media ID** with MusicKit enabled. Then go to *Keys*, create a key with **Media Services (MusicKit)** enabled, and download `AuthKey_XXXXXXXXXX.p8`. Note the Key ID and your Team ID.

2. **Build:**

   ```bash
   cargo build --release
   ```

   On Linux, install the ALSA headers first (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora). At runtime the app needs a desktop session (X11 or Wayland) with OpenGL and `libxkbcommon`, which every desktop already has. Prebuilt binaries for Linux, macOS and Windows (x64 and arm64) are attached to each CI run.

3. **Configure:**

   ```bash
   rmhusic setup --team-id ABCDE12345 --key-id XYZ9876543 --key-file ~/keys/AuthKey_XYZ9876543.p8 --music-dir ~/Music
   ```

   rmhusic signs a fresh developer token from the key each time it starts. If you already have a token, use `--developer-token <JWT>` instead.

4. **Sign in:**

   ```bash
   rmhusic login
   ```

   This opens a local page (`http://localhost:47823`) running Apple's MusicKit JS. Click **Sign in to Apple Music**, then finish Apple's sign-in in the popup.

5. **Sync and listen:**

   ```bash
   rmhusic sync
   rmhusic scan          # index your lossless files
   rmhusic               # open the app
   ```

   Or skip the command line: open `rmhusic`, enter the key details on the welcome screen, and click **Sign In** on Home.

   On **macOS and Windows**, sign-in and streaming happen in rMhusic's own small **player window**, which uses the system web view (no browser tab, nothing extra installed). Once you're signed in it opens minimized by itself; keep it open. On **Linux**, the system web view has no DRM, so a **browser tab** plays that role instead. Without the player window or tab, catalog tracks fall back to 30-second previews. Your own files play either way.

## Using the app

- **Sidebar**: search, Home, Recently Played, your library (Recently Added, Artists, Albums, Songs, Lossless Files) and your playlists. Use **+** to create a playlist.
- **Double-click** a song to play it with the songs around it. **Right-click** a song for Play Next, Add to Up Next, Add to Library, Add to Playlist, Love, Suggest Less, Go to Album and Go to Artist.
- **Album and playlist pages** have Play and Shuffle buttons. Hover an album cover and click its play badge to start it right away.
- **Search** covers the whole Apple Music catalog, or switch to *Your Library*.
- **Playback bar**: shuffle, previous, play/pause, next, repeat (all / one), a seek bar you can click or drag, love, volume, and **Up Next**, which opens the queue panel.
- The **gear** (top right) opens Settings: account, appearance (System / Light / Dark), music folders, lossless preference, sync interval and the player (window or browser tab).

| Shortcut | |
|---|---|
| `Space` | play / pause |
| `←` `→` | seek 10 s |
| `Ctrl/⌘ ←` `Ctrl/⌘ →` | previous / next |
| `Ctrl/⌘ ↑` `Ctrl/⌘ ↓` | volume |
| `Ctrl/⌘ F` | search |
| `Esc` | back |

The quality column shows Apple's audio traits (Lossless, Hi-Res). It shows a green `FLAC 24/96`-style badge when one of your own lossless files will be played instead. The playback bar always says what you're actually hearing.

## Other commands

```text
rmhusic status            account, token expiry, library counts, outbox
rmhusic search <term>     catalog search
rmhusic songs [--filter]  list library songs (tab-separated)
rmhusic playlists         list playlists
rmhusic outbox            changes waiting to be sent (--clear-failed)
rmhusic play <files>      open the app and play local files
rmhusic logout            forget the sign-in and the local mirror
```

## Configuration

`config.toml` lives in the platform config directory (`~/.config/rmhusic` on Linux, `~/Library/Application Support/dev.rmhstudios.rmhusic` on macOS, `%APPDATA%\rmhstudios\rmhusic` on Windows). Set `RMHUSIC_HOME` to use another directory.

| Key | Default | |
|---|---|---|
| `storefront` | your account's | two-letter country code |
| `language` | storefront default | e.g. `en-GB` |
| `bridge_port` | `47823` | port of the local player page |
| `builtin_player` | `true` | macOS/Windows: play in rMhusic's player window instead of a browser tab |
| `music_dirs` | `[]` | folders scanned for your own files |
| `prefer_local_lossless` | `true` | play a matched lossless file instead of streaming |
| `auto_sync_minutes` | `15` | background sync interval (0 = off) |
| `sync_ratings` | `true` | mirror love/dislike |
| `appearance` | `system` | `system`, `light` or `dark` (also in Settings) |

The Music User Token is stored next to the database in a file only you can read (mode 0600). `rmhusic logout` deletes it. To revoke access entirely, remove the app from your Apple ID's sign-in settings.

## How it works

```text
crates/apple-music-api   async client for api.music.apple.com: developer-token signing (ES256),
                         catalog, library, playlists, ratings, history; pagination and retries
crates/rmhusic
  config.rs   settings, token storage
  store.rs    SQLite mirror + outbox + local file index
  sync.rs     push outbox → pull and mirror library (playlist tracks only when lastModifiedDate changes)
  bridge.rs   localhost server + MusicKit JS page: sign-in and full-track playback over WebSocket
              (random per-session key, Origin check)
  local.rs    file scanning (lofty) and ISRC/metadata matching
  webplayer.rs  player window (macOS/Windows): the system web view runs the bridge page in a child process
  player.rs   queue actor choosing local file → MusicKit stream → preview for each track; rodio/Symphonia output
  gui/        native interface (egui/eframe): pages, song tables, drawn icons, theme
  assets/fonts/  Inter typeface, embedded in the binary
```

## Credits

The interface is set in [Inter](https://rsms.me/inter/) by Rasmus Andersson, used under the SIL Open Font License 1.1 (`crates/rmhusic/assets/fonts/Inter-LICENSE.txt`).
