# rMhusic

Apple Music in a fast, native window, written in Rust.

rMhusic is a small native shell around Apple's own web app (music.apple.com). It renders with the web view your operating system already has (WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux), so there's no bundled browser: the app is a ~2.5 MB binary and its window opens in a fraction of a second.

You sign in with your own Apple ID on Apple's sign-in page, exactly as in a browser. rMhusic never sees your password, needs no Apple developer account or token, and doesn't modify Apple's page.

rMhusic is an independent project, not affiliated with or endorsed by Apple. Apple Music requires an Apple Music subscription.

## What it adds over a browser tab

- Its own window that remembers its size and position.
- Sign-in that persists between launches, kept apart from your browser's.
- Links to other sites open in your default browser; the window only shows Apple's sites.
- On macOS, the standard menus and shortcuts: copy and paste, ⌘[ and ⌘] for back and forward, ⌘R to reload, ⇧⌘H to go home, and full screen.

## Playback by platform

Full-length playback uses the DRM built into the system web view. rMhusic doesn't decrypt anything itself.

| Platform | Web view | Full tracks |
|---|---|---|
| macOS | WKWebView (FairPlay) | Expected to work, like Safari |
| Windows | WebView2 (Edge engine) | Not yet confirmed |
| Linux | WebKitGTK | **No.** WebKitGTK has no DRM, so Apple's player can't play full tracks there. Browsing and your library work. |

Apple decides the stream quality it sends to its web player, and the web player doesn't report the codec, so rMhusic can't show it. For lossless, Dolby Atmos, downloads for offline listening and your local music library, use Apple's own Music app (built into macOS, and in the Microsoft Store on Windows).

## Download

Builds for Linux, macOS and Windows (x64 and arm64) are on the [Releases](https://github.com/rmhstudios/music/releases) page:

- **nightly**: rebuilt from `main` on every merge.
- **v0.x.y**: versioned releases, published when a `v*` tag is pushed.

Each release includes `SHA256SUMS.txt`. The builds aren't code-signed yet, so the OS warns the first time:

- **macOS:** after unpacking, run `xattr -dr com.apple.quarantine rmhusic`, or right-click the binary and choose Open.
- **Windows:** in the SmartScreen prompt, choose "More info", then "Run anyway". WebView2 is preinstalled on Windows 10 and 11.
- **Linux:** needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-0` on Debian and Ubuntu, `webkit2gtk4.1` on Fedora).

## Using it

```bash
rmhusic           # open the window
rmhusic reset     # sign out and clear rMhusic's site data and window size
rmhusic paths     # show where rMhusic keeps its files
```

Set `RMHUSIC_HOME` to keep rMhusic's files somewhere else, and `RMHUSIC_LOG=debug` for a more detailed log.

## Building from source

```bash
cargo build --release
```

On Linux, install the WebKitGTK headers first (`libwebkit2gtk-4.1-dev` on Debian and Ubuntu).

## How it works

```text
crates/rmhusic/src
  main.rs    command line and data folder
  shell.rs   the window: tao for the native window, wry for the system web view;
             navigation rules, sign-in popups, saved window state, macOS menus
  util.rs    URL checks (which pages may load in the window)
```

## License

MIT
