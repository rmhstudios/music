//! amusic: a native terminal client for Apple Music.

mod bridge;
mod config;
mod local;
mod player;
mod queue;
mod store;
mod sync;
mod tui;

use anyhow::{bail, Context, Result};
use apple_music_api::client::ClientConfig;
use apple_music_api::{AppleMusicClient, SearchType};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::time::Duration;

use crate::config::{Config, Paths};
use crate::store::{SongRow, Store};

#[derive(Parser)]
#[command(name = "amusic", version, about = "Native terminal client for Apple Music", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Open the full-screen player (the default).
    Tui,
    /// Store Apple Developer credentials (MusicKit key or ready-made developer token).
    Setup {
        /// Apple Developer Team ID.
        #[arg(long, requires_all = ["key_id", "key_file"])]
        team_id: Option<String>,
        /// MusicKit key ID.
        #[arg(long)]
        key_id: Option<String>,
        /// Path to the AuthKey_XXXXXXXXXX.p8 file.
        #[arg(long)]
        key_file: Option<PathBuf>,
        /// Use a developer token you already have instead of a key.
        #[arg(long, conflicts_with = "team_id")]
        developer_token: Option<String>,
        /// Force a storefront (two-letter country code).
        #[arg(long)]
        storefront: Option<String>,
        /// Add a folder with your own lossless files.
        #[arg(long = "music-dir")]
        music_dirs: Vec<PathBuf>,
    },
    /// Sign in with your Apple ID (opens Apple's sign-in in your browser).
    Login {
        /// Print the link instead of opening a browser.
        #[arg(long)]
        no_browser: bool,
        /// Seconds to wait for sign-in.
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Forget the Music User Token and the local library mirror.
    Logout,
    /// Show account, library and sync status.
    Status,
    /// Two-way sync with your iCloud Music Library.
    Sync,
    /// Search the Apple Music catalog.
    Search {
        term: Vec<String>,
        #[arg(long, default_value_t = 10)]
        limit: u32,
    },
    /// List library songs from the local mirror.
    Songs {
        /// Only songs whose title, artist or album contains this.
        #[arg(long)]
        filter: Option<String>,
    },
    /// List library playlists from the local mirror.
    Playlists,
    /// Index your own audio files for lossless playback (adds the folders to the config).
    Scan { dirs: Vec<PathBuf> },
    /// Show or clear changes that are waiting to be sent to Apple Music.
    Outbox {
        #[arg(long)]
        clear_failed: bool,
    },
    /// Play local audio files (FLAC, ALAC, WAV, AIFF, MP3…).
    Play { files: Vec<PathBuf> },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::discover()?;
    paths.ensure()?;
    let is_tui = matches!(
        cli.command,
        None | Some(Command::Tui) | Some(Command::Play { .. })
    );
    init_logging(&paths, is_tui);

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(run(cli, paths))
}

fn init_logging(paths: &Paths, to_file: bool) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_env("AMUSIC_LOG").unwrap_or_else(|_| EnvFilter::new("warn"));
    if to_file {
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(paths.log_file())
        {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .try_init();
        }
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .try_init();
    }
}

fn make_client(config: &Config, paths: &Paths) -> Result<AppleMusicClient> {
    let mut cc = ClientConfig::new(config.developer_token()?);
    cc.music_user_token = config::load_user_token(paths);
    cc.storefront = config.storefront.clone();
    cc.language = config.language.clone();
    Ok(AppleMusicClient::new(cc)?)
}

async fn run(cli: Cli, paths: Paths) -> Result<()> {
    let mut config = Config::load(&paths)?;
    match cli.command.unwrap_or(Command::Tui) {
        Command::Setup {
            team_id,
            key_id,
            key_file,
            developer_token,
            storefront,
            music_dirs,
        } => {
            if let (Some(t), Some(k), Some(f)) = (team_id, key_id, key_file) {
                let f = std::fs::canonicalize(&f)
                    .with_context(|| format!("{} not found", f.display()))?;
                config.team_id = Some(t);
                config.key_id = Some(k);
                config.key_path = Some(f);
                config.developer_token = None;
            } else if let Some(tok) = developer_token {
                config.developer_token = Some(tok.trim().to_string());
                config.team_id = None;
                config.key_id = None;
                config.key_path = None;
            }
            if storefront.is_some() {
                config.storefront = storefront;
            }
            for d in music_dirs {
                let d = std::fs::canonicalize(&d).unwrap_or(d);
                if !config.music_dirs.contains(&d) {
                    config.music_dirs.push(d);
                }
            }
            config.developer_token().context("credentials don't work")?;
            config.save(&paths)?;
            println!("Saved {}", paths.config_file().display());
            println!("Developer token OK. Next: `amusic login`, or just `amusic` and press o.");
        }

        Command::Login {
            no_browser,
            timeout,
        } => {
            let dev = config.developer_token()?;
            let bridge = bridge::Bridge::start(config.bridge_port, dev).await?;
            println!("Sign in with your Apple ID at:\n\n  {}\n", bridge.url());
            if !no_browser && config.open_browser && bridge.open_in_browser().is_err() {
                println!("(Couldn't open a browser automatically; copy the link above.)");
            }
            println!("Waiting for sign-in… (Ctrl-C to cancel)");
            let (token, storefront) = bridge.wait_for_token(Duration::from_secs(timeout)).await?;
            config::save_user_token(&paths, &token)?;
            let client = make_client(&config, &paths)?;
            let sf = match client.me_storefront().await {
                Ok(sf) => format!("{} ({})", sf.attributes.map(|a| a.name).unwrap_or_default(), sf.id),
                Err(e) => bail!("signed in, but Apple Music rejected the token: {e}. Is there an active Apple Music subscription on this account?"),
            };
            println!(
                "Signed in. Storefront: {sf}{}",
                storefront.map(|s| format!(" [{s}]")).unwrap_or_default()
            );
            println!("Run `amusic sync` to mirror your library, or start `amusic`.");
        }

        Command::Logout => {
            config::clear_user_token(&paths)?;
            Store::open(&paths.database())?.wipe_library()?;
            println!("Signed out and cleared the local library mirror. Local file index kept.");
            println!("To revoke access entirely: Apple ID settings → Sign-In & Security → apps using your Apple ID.");
        }

        Command::Status => {
            let store = Store::open(&paths.database())?;
            let (s, a, ar, p) = store.counts()?;
            println!("config:      {}", paths.config_file().display());
            println!(
                "developer:   {}",
                if config.has_developer_credentials() {
                    match config.developer_token() {
                        Ok(t) => match apple_music_api::token::seconds_until_expiry(&t) {
                            Some(left) => format!("ok (token valid {} more days)", left / 86_400),
                            None => "ok".into(),
                        },
                        Err(e) => format!("error: {e}"),
                    }
                } else {
                    "not configured: run `amusic setup`".into()
                }
            );
            println!(
                "account:     {}",
                if config::load_user_token(&paths).is_some() {
                    "signed in"
                } else {
                    "signed out: run `amusic login`"
                }
            );
            println!("library:     {s} songs, {a} albums, {ar} artists, {p} playlists");
            println!(
                "last sync:   {}",
                store.meta("last_sync")?.unwrap_or_else(|| "never".into())
            );
            let pending = store.outbox(true)?;
            println!(
                "outbox:      {} pending, {} rejected",
                pending.iter().filter(|e| !e.failed).count(),
                pending.iter().filter(|e| e.failed).count()
            );
            let local = store.local_files()?;
            println!(
                "local files: {} indexed ({} lossless), {} library songs matched",
                local.len(),
                local.iter().filter(|f| f.lossless).count(),
                store.local_matches()?.len()
            );
        }

        Command::Sync => {
            let client = make_client(&config, &paths)?;
            if !client.is_signed_in() {
                bail!("not signed in: run `amusic login`");
            }
            let store = Store::open(&paths.database())?;
            let progress = |m: &str| eprintln!("  {m}");
            let report = sync::sync(
                &client,
                &store,
                &sync::SyncOptions {
                    ratings: config.sync_ratings,
                },
                &progress,
            )
            .await?;
            local::rematch(&store)?;
            println!("{report}");
            for f in &report.push_failures {
                println!("  rejected: {f}");
            }
        }

        Command::Search { term, limit } => {
            let client = make_client(&config, &paths)?;
            let term = term.join(" ");
            if term.is_empty() {
                bail!("give a search term");
            }
            let r = client
                .search(
                    &term,
                    &[
                        SearchType::Songs,
                        SearchType::Albums,
                        SearchType::Artists,
                        SearchType::Playlists,
                    ],
                    limit,
                )
                .await?;
            if let Some(p) = r.songs {
                println!("Songs");
                for s in p.data.iter().map(SongRow::from_resource) {
                    println!(
                        "  {:<12} {} — {} [{}] {}",
                        s.id,
                        s.name,
                        s.artist,
                        tui::fmt_ms(s.duration_ms),
                        s.quality_badge()
                    );
                }
            }
            if let Some(p) = r.albums {
                println!("Albums");
                for a in p.data.iter().map(store::AlbumRow::from_resource) {
                    println!("  {:<12} {} — {}", a.id, a.name, a.artist);
                }
            }
            if let Some(p) = r.artists {
                println!("Artists");
                for a in &p.data {
                    println!(
                        "  {:<12} {}",
                        a.id,
                        a.attributes.as_ref().map(|x| x.name.as_str()).unwrap_or("")
                    );
                }
            }
            if let Some(p) = r.playlists {
                println!("Playlists");
                for pl in &p.data {
                    println!(
                        "  {:<24} {}",
                        pl.id,
                        pl.attributes
                            .as_ref()
                            .map(|x| x.name.as_str())
                            .unwrap_or("")
                    );
                }
            }
        }

        Command::Songs { filter } => {
            let store = Store::open(&paths.database())?;
            let f = filter.map(|f| f.to_lowercase());
            for s in store.songs()? {
                if let Some(f) = &f {
                    if ![&s.name, &s.artist, &s.album]
                        .iter()
                        .any(|x| x.to_lowercase().contains(f))
                    {
                        continue;
                    }
                }
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    s.id,
                    s.name,
                    s.artist,
                    s.album,
                    s.quality_badge()
                );
            }
        }

        Command::Playlists => {
            let store = Store::open(&paths.database())?;
            for p in store.playlists()? {
                let n = store.playlist_tracks(&p.id)?.len();
                println!(
                    "{}\t{}\t{} tracks{}",
                    p.id,
                    p.name,
                    n,
                    if p.can_edit { "" } else { "\tread-only" }
                );
            }
        }

        Command::Scan { dirs } => {
            for d in dirs {
                let d = std::fs::canonicalize(&d)
                    .with_context(|| format!("{} not found", d.display()))?;
                if !config.music_dirs.contains(&d) {
                    config.music_dirs.push(d);
                }
            }
            config.save(&paths)?;
            if config.music_dirs.is_empty() {
                bail!("no music folders: `amusic scan ~/Music`");
            }
            let store = Store::open(&paths.database())?;
            let report = local::scan(&store, &config.music_dirs, &|n, p| {
                eprint!("\r  {n} files… {}\x1b[K", p.display())
            })?;
            eprintln!("\r\x1b[K");
            println!("{report}");
        }

        Command::Outbox { clear_failed } => {
            let store = Store::open(&paths.database())?;
            if clear_failed {
                println!(
                    "Removed {} rejected change(s).",
                    store.clear_failed_outbox()?
                );
            }
            for e in store.outbox(true)? {
                let state = if e.failed { "rejected" } else { "pending" };
                println!(
                    "#{} [{state}] {}{}",
                    e.id,
                    e.op.describe(),
                    e.last_error.map(|m| format!(": {m}")).unwrap_or_default()
                );
            }
        }

        Command::Play { files } => {
            if files.is_empty() {
                bail!("give one or more audio files");
            }
            let store = Store::open(&paths.database())?;
            let http = reqwest::Client::new();
            let player = player::spawn(
                None,
                http,
                player::PlayerOptions {
                    prefer_local_lossless: true,
                },
            );
            let mut items = Vec::new();
            for f in files {
                let lf = local::probe(&f).with_context(|| format!("reading {}", f.display()))?;
                items.push(player::QueueItem {
                    song: SongRow {
                        id: format!("file:{}", f.display()),
                        name: lf.title.clone(),
                        artist: lf.artist.clone(),
                        album: lf.album.clone(),
                        duration_ms: lf.duration_ms,
                        ..Default::default()
                    },
                    local: Some(lf),
                });
            }
            player.send(player::PlayerCmd::PlayQueue { items, start: 0 });
            tui::run(tui::Ctx {
                client: AppleMusicClient::new(ClientConfig::new(
                    config.developer_token().unwrap_or_default(),
                ))?,
                paths,
                config,
                store,
                bridge: None,
                player,
            })
            .await?;
        }

        Command::Tui => {
            let store = Store::open(&paths.database())?;
            let (client, bridge) = if config.has_developer_credentials() {
                let client = make_client(&config, &paths)?;
                let bridge = bridge::Bridge::start(config.bridge_port, config.developer_token()?)
                    .await
                    .ok();
                if let Some(b) = &bridge {
                    if !client.is_signed_in() && config.open_browser {
                        let _ = b.open_in_browser();
                    }
                }
                (client, bridge)
            } else {
                eprintln!(
                    "No Apple Music developer credentials yet: run `amusic setup` (see README)."
                );
                eprintln!("Starting in local-files-only mode…");
                std::thread::sleep(Duration::from_secs(2));
                (AppleMusicClient::new(ClientConfig::new(""))?, None)
            };
            let player = player::spawn(
                bridge.clone(),
                client.http().clone(),
                player::PlayerOptions {
                    prefer_local_lossless: config.prefer_local_lossless,
                },
            );
            tui::run(tui::Ctx {
                paths,
                config,
                store,
                client,
                bridge,
                player,
            })
            .await?;
        }
    }
    Ok(())
}
