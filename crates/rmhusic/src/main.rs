//! rMhusic: Apple Music in a fast, native window.
//!
//! The window is a small Rust shell (tao + wry) around Apple's own web app,
//! rendered by the operating system's web view, with rMhusic's own interface
//! drawn over it. See `shell.rs`.

// On Windows, build as a GUI app so opening rMhusic doesn't also open a
// console window. The CLI subcommands still print: see `attach_console`.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod actions;
mod discord;
mod instance;
mod media;
mod net;
mod player;
mod scrobble;
mod settings;
mod shell;
mod tray;
mod update;
mod util;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rmhusic",
    version,
    about = "rMhusic: Apple Music in a native window. Run with no arguments to open it.",
    long_about = None
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// An Apple Music link to open (https://music.apple.com/… or music://…).
    link: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Sign out and clear the window's site data and saved size.
    Reset,
    /// Show where rMhusic keeps its files.
    Paths,
    /// Install the newest build from GitHub Releases.
    Update,
}

/// Where rMhusic keeps its files. `RMHUSIC_HOME` overrides the location.
#[derive(Debug, Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn discover() -> Result<Self> {
        if let Ok(home) = std::env::var("RMHUSIC_HOME") {
            return Ok(Self {
                data_dir: PathBuf::from(home),
            });
        }
        let dirs = directories::ProjectDirs::from("dev", "rmhstudios", "rmhusic")
            .context("could not determine a home directory")?;
        Ok(Self {
            data_dir: dirs.data_dir().to_path_buf(),
        })
    }

    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join("rmhusic.log")
    }
}

fn main() -> Result<()> {
    attach_console();
    let cli = Cli::parse();
    let paths = Paths::discover()?;
    std::fs::create_dir_all(&paths.data_dir)
        .with_context(|| format!("couldn't create {}", paths.data_dir.display()))?;
    match cli.command {
        None => {
            init_logging(&paths);
            let link = match cli.link {
                Some(l) => Some(
                    util::music_link(&l)
                        .with_context(|| format!("{l} isn't an Apple Music link"))?,
                ),
                None => None,
            };
            shell::run(&paths, link)
        }
        Some(Command::Reset) => {
            shell::reset(&paths)?;
            println!("Signed out and cleared rMhusic's site data.");
            Ok(())
        }
        Some(Command::Paths) => {
            println!("Data:     {}", paths.data_dir.display());
            println!(
                "Settings: {}",
                paths.data_dir.join("settings.json").display()
            );
            println!("Log:      {}", paths.log_file().display());
            Ok(())
        }
        Some(Command::Update) => {
            let s = settings::Settings::load(&paths.data_dir.join("settings.json"));
            update::run_cli(s.updates.channel, &paths.data_dir)
        }
    }
}

/// A GUI-subsystem app starts with no console, so when run from a terminal
/// (`rmhusic paths`, `rmhusic --help`, an error), write to that terminal's
/// console. Opened from Explorer or a shortcut there is none, and this does
/// nothing. Output that is already redirected (to a file or a pipe) keeps
/// its handles.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: a plain Win32 call with no pointers; failure (no parent
    // console) is expected and harmless.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

/// Log warnings to a file next to the data (`RMHUSIC_LOG=debug` for more).
fn init_logging(paths: &Paths) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_env("RMHUSIC_LOG").unwrap_or_else(|_| EnvFilter::new("warn"));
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
}
