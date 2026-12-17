//! Settings file, data paths and the stored Music User Token.

use anyhow::{bail, Context, Result};
use apple_music_api::DeveloperTokenSigner;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Developer tokens we sign ourselves are valid for this long.
const SIGNED_TOKEN_LIFETIME: Duration = Duration::from_secs(30 * 86_400);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Apple Developer Team ID (10 characters).
    pub team_id: Option<String>,
    /// Key ID of a MusicKit private key.
    pub key_id: Option<String>,
    /// Path to the `AuthKey_XXXXXXXXXX.p8` file.
    pub key_path: Option<PathBuf>,
    /// A ready-made developer token, used when no key is configured.
    pub developer_token: Option<String>,
    /// Force a storefront (e.g. `gb`); default is the account's own.
    pub storefront: Option<String>,
    /// Localization for catalog metadata, e.g. `en-US`.
    pub language: Option<String>,
    /// Port of the local MusicKit bridge (sign-in and full-track streaming).
    pub bridge_port: u16,
    /// Folders scanned for your own lossless files (FLAC, ALAC, WAV, AIFF).
    pub music_dirs: Vec<PathBuf>,
    /// Play a matching local lossless file instead of streaming when one exists.
    pub prefer_local_lossless: bool,
    /// Background library sync interval in minutes (0 = off).
    pub auto_sync_minutes: u64,
    /// Also mirror love/dislike ratings during sync.
    pub sync_ratings: bool,
    /// Open the bridge page in the default browser automatically.
    pub open_browser: bool,
    /// On macOS and Windows, play through rMhusic's own player window
    /// (the system web view) instead of a browser tab.
    pub builtin_player: bool,
    /// Window appearance: follow the system, or force light or dark.
    pub appearance: Appearance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            team_id: None,
            key_id: None,
            key_path: None,
            developer_token: None,
            storefront: None,
            language: None,
            bridge_port: 47823,
            music_dirs: Vec::new(),
            prefer_local_lossless: true,
            auto_sync_minutes: 15,
            sync_ratings: true,
            open_browser: true,
            builtin_player: true,
            appearance: Appearance::System,
        }
    }
}

/// Where rmhusic keeps its files. `RMHUSIC_HOME` overrides both directories.
#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn discover() -> Result<Self> {
        if let Ok(home) = std::env::var("RMHUSIC_HOME") {
            let p = PathBuf::from(home);
            return Ok(Self {
                config_dir: p.clone(),
                data_dir: p,
            });
        }
        let dirs = directories::ProjectDirs::from("dev", "rmhstudios", "rmhusic")
            .context("could not determine a home directory")?;
        Ok(Self {
            config_dir: dirs.config_dir().to_path_buf(),
            data_dir: dirs.data_dir().to_path_buf(),
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn database(&self) -> PathBuf {
        self.data_dir.join("library.sqlite3")
    }

    pub fn user_token_file(&self) -> PathBuf {
        self.data_dir.join("music-user-token")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join("rmhusic.log")
    }

    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.config_dir)?;
        std::fs::create_dir_all(&self.data_dir)?;
        Ok(())
    }
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        let file = paths.config_file();
        if !file.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        toml::from_str(&text).with_context(|| format!("parsing {}", file.display()))
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        paths.ensure()?;
        let text = toml::to_string_pretty(self)?;
        write_private(&paths.config_file(), text.as_bytes())
    }

    pub fn has_developer_credentials(&self) -> bool {
        std::env::var("RMHUSIC_DEVELOPER_TOKEN").is_ok()
            || self.developer_token.is_some()
            || (self.team_id.is_some() && self.key_id.is_some() && self.key_path.is_some())
    }

    /// A developer token: the `RMHUSIC_DEVELOPER_TOKEN` variable, a token signed
    /// from the configured MusicKit key, or the stored ready-made token.
    pub fn developer_token(&self) -> Result<String> {
        if let Ok(t) = std::env::var("RMHUSIC_DEVELOPER_TOKEN") {
            return Ok(t);
        }
        if let (Some(team), Some(key_id), Some(path)) =
            (&self.team_id, &self.key_id, &self.key_path)
        {
            let pem = std::fs::read(path)
                .with_context(|| format!("reading MusicKit key {}", path.display()))?;
            let signer =
                DeveloperTokenSigner::new(team, key_id, &pem).context("loading MusicKit key")?;
            return Ok(signer.sign(SIGNED_TOKEN_LIFETIME)?);
        }
        if let Some(t) = &self.developer_token {
            if let Some(left) = apple_music_api::token::seconds_until_expiry(t) {
                if left <= 0 {
                    bail!("the configured developer token has expired; run `rmhusic setup` again");
                }
            }
            return Ok(t.clone());
        }
        bail!("no Apple Music developer credentials yet; run `rmhusic setup` first (see README)")
    }
}

pub fn load_user_token(paths: &Paths) -> Option<String> {
    std::fs::read_to_string(paths.user_token_file())
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

pub fn save_user_token(paths: &Paths, token: &str) -> Result<()> {
    paths.ensure()?;
    write_private(&paths.user_token_file(), token.as_bytes())
}

pub fn clear_user_token(paths: &Paths) -> Result<()> {
    match std::fs::remove_file(paths.user_token_file()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Write a file readable only by the current user.
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        use std::io::Write;
        let mut f = opts
            .open(&tmp)
            .with_context(|| format!("writing {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_and_token_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_dir: dir.path().join("c"),
            data_dir: dir.path().join("d"),
        };
        let cfg = Config {
            team_id: Some("TEAM".into()),
            music_dirs: vec!["/music".into()],
            ..Config::default()
        };
        cfg.save(&paths).unwrap();
        let back = Config::load(&paths).unwrap();
        assert_eq!(back.team_id.as_deref(), Some("TEAM"));
        assert_eq!(back.bridge_port, 47823);
        assert_eq!(back.appearance, Appearance::System);
        let cfg: Config = toml::from_str("appearance = \"light\"").unwrap();
        assert_eq!(cfg.appearance, Appearance::Light);

        save_user_token(&paths, "tok\n").unwrap();
        assert_eq!(load_user_token(&paths).as_deref(), Some("tok"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(paths.user_token_file())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        clear_user_token(&paths).unwrap();
        assert!(load_user_token(&paths).is_none());
    }
}
