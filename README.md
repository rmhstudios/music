# amusic

A native Apple Music client written in Rust, with a terminal UI.

- **Sign in with your Apple ID** through Apple's own sign-in page, so two-factor authentication, passkeys and Sign in with Apple all work. amusic never sees your password.
- **Two-way library sync** with your iCloud Music Library. Songs, albums, artists, playlists and love/dislike ratings are mirrored to a local SQLite database, removals included. Changes you make in amusic (add to library, new playlists, adding tracks, ratings) are applied at once and sent to Apple. If you're offline, they are queued and retried.
- **Full-track streaming** of the Apple Music catalog through MusicKit, controlled from the terminal. Plays are reported to Apple, so they appear in Recently Played and affect recommendations on your other devices.
- **Lossless playback of files you own.** Point amusic at your FLAC/ALAC/WAV/AIFF collection. It matches files to library songs by ISRC, or by title, artist and duration. A matched song plays from your file, decoded locally at its native sample rate and bit depth.
- Catalog search, albums, artist top songs, Recently Played, a play queue with shuffle and repeat, and a 30-second preview fallback.

## What is and isn't possible

Read this before you start:

| | |
|---|---|
| **Lossless streaming from Apple** | **Not supported.** Apple's lossless and hi-res streams are encrypted with FairPlay DRM, and Apple only plays them in its own apps on Apple hardware. Third-party apps can't get them without breaking that DRM, which amusic doesn't do. Streams through MusicKit are AAC 256 kbps. For true lossless, play your own copies (CD rips, or FLAC/ALAC bought from Qobuz, Bandcamp, HDtracks…). amusic labels each track with the quality you're actually hearing. |
| **App-specific passwords** | They don't work with Apple Music. They exist only for mail, calendar and contacts protocols (IMAP, CalDAV, CardDAV). Apple Music sign-in for third-party apps goes through MusicKit, which amusic uses. |
| **"1:1" sync** | The library, playlists and their track order, and ratings are mirrored exactly. Apple's public API **can't delete** library items, **remove tracks** from playlists, or **rename** playlists. Make those changes on another device; amusic picks them up on the next sync. Plays of local files aren't reported to Apple. |
| **Developer account** | Apple requires every third-party Apple Music app to have a developer token, which needs a paid [Apple Developer Program](https://developer.apple.com/programs/) membership. Listeners need an active Apple Music subscription. |

## Setup

1. **Create a MusicKit key.** In your Apple Developer account, go to *Certificates, Identifiers & Profiles → Identifiers*. Register a **Media ID** with MusicKit enabled. Then go to *Keys*, create a key with **Media Services (MusicKit)** enabled, and download `AuthKey_XXXXXXXXXX.p8`. Note the Key ID and your Team ID.

2. **Build:**

   ```bash
   cargo build --release
   ```

   On Linux, install the ALSA headers first (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora). Prebuilt binaries for Linux, macOS and Windows (x64 and arm64) are attached to each CI run.

3. **Configure:**

   ```bash
   amusic setup --team-id ABCDE12345 --key-id XYZ9876543 --key-file ~/keys/AuthKey_XYZ9876543.p8 --music-dir ~/Music
   ```

   amusic signs a fresh developer token from the key each time it starts. If you already have a token, use `--developer-token <JWT>` instead.

4. **Sign in:**

   ```bash
   amusic login
   ```

   This opens a local page (`http://localhost:47823`) running Apple's MusicKit JS. Click **Sign in to Apple Music**, then finish Apple's sign-in in the popup.

5. **Sync and listen:**

   ```bash
   amusic sync
   amusic scan          # index your lossless files
   amusic               # full-screen player
   ```

   In the player, press `o` to open the browser player tab. Leave it open: it's the streaming engine. Without it, catalog tracks fall back to 30-second previews. Your own files play without it.

## Using the player

| Keys | |
|---|---|
| `1`–`8`, `Tab` | Songs, Albums, Artists, Playlists, Search, Recently Played, Local Lossless, Up Next |
| `j`/`k`, `Enter`, `Esc` | move, play/open, back |
| `/` | filter the list; in Search, query the Apple Music catalog |
| `space` `n` `b` `[` `]` `-` `=` | play/pause, next, previous, seek, volume |
| `z` `r` `e` `E` `x` | shuffle, repeat, add to Up Next, play next, stop |
| `a` `p` `N` `l` `D` | add to library, add to playlist, new playlist, love, dislike |
| `S` `o` `?` | sync now, open browser player, help |

The quality column shows Apple's audio traits (Lossless, Hi-Res, Atmos) for catalog tracks. It shows a green `FLAC 24/96`-style label when one of your files will be played instead.

## Other commands

```text
amusic status            account, token expiry, library counts, outbox
amusic search <term>     catalog search
amusic songs [--filter]  list library songs (tab-separated)
amusic playlists         list playlists
amusic outbox            changes waiting to be sent (--clear-failed)
amusic play <files>      play local files
amusic logout            forget the sign-in and the local mirror
```

## Configuration

`config.toml` lives in the platform config directory (`~/.config/amusic` on Linux, `~/Library/Application Support/dev.rmhstudios.amusic` on macOS, `%APPDATA%\rmhstudios\amusic` on Windows). Set `AMUSIC_HOME` to use another directory.

| Key | Default | |
|---|---|---|
| `storefront` | your account's | two-letter country code |
| `language` | storefront default | e.g. `en-GB` |
| `bridge_port` | `47823` | port of the local browser player |
| `music_dirs` | `[]` | folders scanned for your own files |
| `prefer_local_lossless` | `true` | play a matched lossless file instead of streaming |
| `auto_sync_minutes` | `15` | background sync interval (0 = off) |
| `sync_ratings` | `true` | mirror love/dislike |

The Music User Token is stored next to the database in a file only you can read (mode 0600). `amusic logout` deletes it. To revoke access entirely, remove the app from your Apple ID's sign-in settings.

## How it works

```text
crates/apple-music-api   async client for api.music.apple.com: developer-token signing (ES256),
                         catalog, library, playlists, ratings, history; pagination and retries
crates/amusic
  config.rs   settings, token storage
  store.rs    SQLite mirror + outbox + local file index
  sync.rs     push outbox → pull and mirror library (playlist tracks only when lastModifiedDate changes)
  bridge.rs   localhost server + MusicKit JS page: sign-in and full-track playback over WebSocket
              (random per-session key, Origin check)
  local.rs    file scanning (lofty) and ISRC/metadata matching
  player.rs   queue actor choosing local file → MusicKit stream → preview for each track; rodio/Symphonia output
  tui.rs      ratatui interface
```
