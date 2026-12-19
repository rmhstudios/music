# rMhusic

Apple Music in a fast, native window, written in Rust.

rMhusic is a small native shell around Apple's own web app (music.apple.com). It renders with the web view your operating system already has (WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux), so there's no bundled browser: the app is a single binary of a few megabytes and its window opens in a fraction of a second.

You sign in with your own Apple ID on Apple's sign-in page, exactly as in a browser. rMhusic never sees your password and needs no Apple developer account or token.

rMhusic is an independent project, not affiliated with or endorsed by Apple. Apple Music requires an Apple Music subscription.

## The rMhusic view

rMhusic draws its own minimal interface over Apple's page. Apple's page keeps running underneath and does the actual playing, but while the rMhusic view is showing it isn't drawn at all, so it costs no layout or painting.

Everything you browse has an rMhusic page of its own:

- **Listen:** Home (recently played, made for you, heavy rotation), New, Radio and Charts by genre.
- **Search** Apple Music or just your library, with recent searches.
- **Library:** recently added, albums, artists, songs, playlists and music videos, with filter and sort. The sidebar lists your playlists.
- **Albums, artists, playlists and curators**, with notes, track lists and the related shelves (more by the artist, appears on, similar artists, and so on), plus every "See all" list.
- **Now playing** tinted by the cover, **synced lyrics** (click a line to jump to it), and **Up next**, where you can jump to any song, remove songs and switch Autoplay.
- **Actions** on any song, album, playlist or artist, from its **…** button or a right-click: play, shuffle, play next, play later, add to or remove from your library, add to a playlist, new playlist, love, suggest less, start a station, go to album or artist, copy link.
- Shuffle, repeat, volume and seeking in the player bar.

Two things stay in Apple's own page: signing in, and watching music videos.

**Where the music data comes from.** The rMhusic view asks the music player that Apple's page has already loaded for catalog, library and editorial data, the same requests Apple's page makes when you browse it. The page signs those requests itself; rMhusic never reads or stores your sign-in or any token, and nothing is sent anywhere else.

Keys:

- **Ctrl K** (⌘K on macOS): the command palette. Search Apple Music, play, skip, go to any page, open the mini player, set a sleep timer.
- **Ctrl F** (⌘F): search. **Alt ←/→** (⌘[ and ⌘]): back and forward. **Space**: play or pause.

**Apple view** in the sidebar shows Apple's page itself, and the **rMhusic view** button at the top right brings the interface back. Light and dark themes, or follow the system. To always see Apple's page instead, switch the rMhusic view off in Settings.

### Mini player

A small window with the cover, controls and progress that can stay on top of other windows. Open it from the palette, the tray, or **Ctrl Shift M** (⇧⌘M on macOS). Space plays and pauses, ← and → skip, Esc closes it.

## Settings

Open Settings with **Ctrl ,** (⌘, on macOS), from the palette or from the tray. Every integration below is **off by default**: nothing connects anywhere until you switch it on.

| Setting | What it does |
|---|---|
| Media keys and now playing | Play/pause/next keys, and the system's now-playing panel (Control Center on macOS, the media overlay on Windows, MPRIS on Linux). |
| Discord | Shows what you're listening to as your Discord status. Needs the Discord desktop app and an Application ID: create an application in the [Discord Developer Portal](https://discord.com/developers/applications), name it what your status should say you're listening to, and paste its Application ID. |
| Last.fm | Scrobbles to Last.fm. Create an [API account](https://www.last.fm/api/account/create), paste its API key and shared secret, then press Connect and approve rMhusic in your browser. |
| ListenBrainz | Scrobbles to ListenBrainz with your [user token](https://listenbrainz.org/settings/). |
| Global shortcuts | Play/pause, next, previous, mini player and show window, working while rMhusic is in the background. None are set: click a shortcut and press the keys you want (Backspace clears it, Esc cancels). |
| Tray icon | An icon in the menu bar or system tray with controls and a sleep timer. Optionally, closing the window keeps rMhusic running there. |
| Open at login | Starts rMhusic when you log in. |
| Updates | Checks for updates every few hours and installs them in the background; the new version runs the next time you open rMhusic. You can switch checks off, or install only when you choose. |

A song is scrobbled once you've listened to half of it or four minutes of it, whichever comes first. Songs under 30 seconds aren't scrobbled.

On Linux:

- The tray icon needs `libayatana-appindicator3` (`libayatana-appindicator3-1` on Debian and Ubuntu).
- Global shortcuts work on X11 only; Wayland doesn't let apps register them.

### Other conveniences

- **Sleep timer**: 15, 30 or 60 minutes, from the palette, the tray or the Controls menu on macOS. Playback pauses when it runs out.
- **Zoom**: Ctrl = and Ctrl - (⌘ on macOS), and Ctrl 0 to reset. rMhusic remembers the zoom level.
- **Apple Music links**: `rmhusic https://music.apple.com/...` (or a `music://` link) opens it in rMhusic. If rMhusic is already running, the link opens in that window instead of a second copy.

## Playback by platform

Full-length playback uses the DRM built into the system web view. rMhusic doesn't decrypt anything itself.

| Platform | Web view | Full tracks |
|---|---|---|
| macOS | WKWebView (FairPlay) | Expected to work, like Safari |
| Windows | WebView2 (Edge engine) | Not yet confirmed |
| Linux | WebKitGTK | **No.** WebKitGTK has no DRM, so Apple's player can't play full tracks there. Browsing and your library work. |

Apple decides the stream quality it sends to its web player, and the web player doesn't report the codec, so rMhusic can't show it. For lossless, Dolby Atmos, downloads for offline listening and your local music library, use Apple's own Music app (built into macOS, and in the Microsoft Store on Windows).

## Download

Builds for Linux, macOS and Windows (x64 and arm64) are on the [Releases](https://github.com/rmhstudios/music/releases) page. Every merge to `main` is published as a new version, and rMhusic updates itself to the latest one (you can turn that off in Settings).

Each release bumps the patch number of the one before (0.2.0, 0.2.1, …). To start a new minor or major series, set the version in `Cargo.toml` (for example to `0.3.0`): the next release uses it, and later ones count on from there.

Each release includes `SHA256SUMS.txt`, and rMhusic checks every update against it before installing. The builds aren't code-signed yet, so the OS warns the first time:

- **macOS:** after unpacking, run `xattr -dr com.apple.quarantine rmhusic`, or right-click the binary and choose Open.
- **Windows:** in the SmartScreen prompt, choose "More info", then "Run anyway". WebView2 is preinstalled on Windows 10 and 11.
- **Linux:** needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-0` on Debian and Ubuntu, `webkit2gtk4.1` on Fedora).

## Command line

```bash
rmhusic                 # open the window
rmhusic <link>          # open an Apple Music link
rmhusic update          # check for an update and install it
rmhusic reset           # sign out, clear site data and window size (keeps your settings)
rmhusic paths           # show where rMhusic keeps its files
```

Set `RMHUSIC_HOME` to keep rMhusic's files somewhere else, and `RMHUSIC_LOG=debug` for a more detailed log.

Settings live in `settings.json` in the data folder (`rmhusic paths` shows where). It holds your Last.fm session and ListenBrainz token, so on macOS and Linux only your user account can read it.

## Building from source

```bash
cargo build --release
```

On Linux, install the WebKitGTK headers first (`libwebkit2gtk-4.1-dev` on Debian and Ubuntu).

A build made on your own machine is a development build and doesn't update itself. Release builds from GitHub Actions know their version and commit.

To work on the rMhusic view without signing in, run a debug build with `RMHUSIC_DEMO=1`. It adds a pretend library (invented albums, artists, playlists and lyrics) and a stand-in player, while Apple Music's catalog, New, Radio and Charts still come from the real page. Release builds ignore it.

## How it works

```text
crates/rmhusic/src
  main.rs       command line and data folder
  shell.rs      windows (tao) and web views (wry): the main window, Settings and
                the mini player; navigation rules, sign-in popups, macOS menus
  bridge.js     runs in Apple's page: reads the player's state, presses its controls
  overlay/      the rMhusic view, drawn in a shadow DOM over Apple's page
    core.js     icons, navigation, palette, dialogs
    data.js     asks the page's player for music data
    play.js     playing, queueing, shuffle, repeat, volume
    menu.js     item menus and the playlist dialogs
    views.js    Home, New, Radio, Charts, Search, Library, album, artist, playlist
    now.js      Now playing, lyrics, Up next, the player bar
    boot.js     the layout, routing and keyboard
    style.css   its look
  demo.js       pretend library and player for RMHUSIC_DEMO (debug builds only)
  ui/           the Settings and mini player pages
  player.rs     messages between the page and the app
  media.rs      media keys and the OS now-playing panel (souvlaki)
  discord.rs    Discord status
  scrobble.rs   Last.fm and ListenBrainz
  tray.rs       tray icon and menu
  update.rs     update checks and installs from GitHub Releases
  instance.rs   one running copy; later launches hand their link to it
  settings.rs   settings.json
  util.rs       URL checks (which pages may load in the window)
```

## License

MIT
