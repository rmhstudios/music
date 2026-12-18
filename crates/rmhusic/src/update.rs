//! Updates from GitHub Releases.
//!
//! Builds of `main` follow the rolling `nightly` release and tag builds
//! follow tagged releases. An update downloads the archive for this
//! platform, checks it against the release's `SHA256SUMS.txt`, and swaps the
//! new binary in place of the running one; it takes effect at the next
//! launch. Builds made outside CI don't know their commit and don't update.

use crate::settings::Channel;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

const REPO: &str = "rmhstudios/music";

/// `refs/heads/main` or `refs/tags/v1.2.3` for CI builds.
pub fn build_ref() -> Option<&'static str> {
    option_env!("GITHUB_REF")
}

/// The commit this binary was built from, for CI builds of main and tags.
pub fn build_commit() -> Option<&'static str> {
    match build_ref() {
        Some(r) if r.starts_with("refs/heads/") || r.starts_with("refs/tags/") => {
            option_env!("GITHUB_SHA")
        }
        _ => None,
    }
}

/// How this build describes itself, e.g. `0.3.0 (nightly 1a2b3c4)`.
pub fn version_label() -> String {
    let v = env!("CARGO_PKG_VERSION");
    match (build_ref(), build_commit()) {
        (Some(r), _) if r.starts_with("refs/tags/") => v.to_string(),
        (_, Some(sha)) => format!("{v} (nightly {})", short(sha)),
        _ => format!("{v} (development build)"),
    }
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// This platform's release archive, as CI names it.
pub fn asset_name() -> Option<&'static str> {
    let name = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "rmhusic-linux-x64.tar.gz"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "rmhusic-linux-arm64.tar.gz"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "rmhusic-macos-arm64.tar.gz"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "rmhusic-macos-x64.tar.gz"
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "rmhusic-windows-x64.zip"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "rmhusic-windows-arm64.zip"
    } else {
        return None;
    };
    Some(name)
}

const BINARY: &str = if cfg!(windows) {
    "rmhusic.exe"
} else {
    "rmhusic"
};

/// Where the updater is, for the Settings window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Installing {
        version: String,
    },
    /// Installed; restart to use it.
    Installed {
        version: String,
    },
    /// This build can't update itself (built outside CI, or no archive for
    /// this platform).
    Unsupported {
        reason: String,
    },
    Failed {
        error: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    target_commitish: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub label: String,
    archive_url: String,
    sums_url: String,
}

fn agent() -> ureq::Agent {
    crate::net::agent(Duration::from_secs(300))
}

/// (major, minor, patch) from `v1.2.3` or `1.2.3-beta`.
fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((
        it.next()??,
        it.next().flatten().unwrap_or(0),
        it.next().flatten().unwrap_or(0),
    ))
}

/// Is `rel` newer than this build, on `channel`?
fn is_newer(channel: Channel, rel: &GhRelease, commit: &str) -> bool {
    match channel {
        Channel::Stable => match (
            parse_version(&rel.tag_name),
            parse_version(env!("CARGO_PKG_VERSION")),
        ) {
            (Some(r), Some(me)) => r > me,
            _ => false,
        },
        // The nightly release always holds the newest build of main.
        Channel::Nightly => {
            !rel.target_commitish.is_empty() && !rel.target_commitish.eq_ignore_ascii_case(commit)
        }
    }
}

/// Look for a newer release. `Ok(None)` means up to date.
pub fn check(channel: Channel) -> Result<Option<Release>, Status> {
    let Some(commit) = build_commit() else {
        return Err(Status::Unsupported {
            reason: "This is a development build; updates come with the builds on GitHub.".into(),
        });
    };
    let Some(asset) = asset_name() else {
        return Err(Status::Unsupported {
            reason: "There are no builds for this platform.".into(),
        });
    };
    let fail = |e: anyhow::Error| Status::Failed {
        error: format!("{e:#}"),
    };
    let url = match channel {
        Channel::Stable => format!("https://api.github.com/repos/{REPO}/releases/latest"),
        Channel::Nightly => format!("https://api.github.com/repos/{REPO}/releases/tags/nightly"),
    };
    let res = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| fail(e.into()))?;
    if res.status() == 404 {
        // No release on this channel yet.
        return Ok(None);
    }
    if !res.status().is_success() {
        return Err(fail(anyhow!("GitHub answered {}", res.status())));
    }
    let rel: GhRelease = res
        .into_body()
        .read_json()
        .map_err(|e| fail(anyhow!(e).context("reading the release")))?;
    if !is_newer(channel, &rel, commit) {
        return Ok(None);
    }
    let find = |name: &str| {
        rel.assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
    };
    let (Some(archive_url), Some(sums_url)) = (find(asset), find("SHA256SUMS.txt")) else {
        return Err(fail(anyhow!(
            "the release has no {asset} or SHA256SUMS.txt yet"
        )));
    };
    let label = match channel {
        Channel::Stable => rel.tag_name.trim_start_matches('v').to_string(),
        Channel::Nightly => format!("nightly {}", short(&rel.target_commitish)),
    };
    Ok(Some(Release {
        label,
        archive_url,
        sums_url,
    }))
}

/// The expected SHA-256 of `name` from a `sha256sum` listing.
fn expected_sum(listing: &str, name: &str) -> Option<String> {
    listing.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        let file = file.rsplit('/').next().unwrap_or(file);
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Download, verify and install `rel` over the running binary.
pub fn install(rel: &Release, data_dir: &Path) -> Result<()> {
    let asset = asset_name().context("no build for this platform")?;
    let agent = agent();
    let sums = agent
        .get(&rel.sums_url)
        .call()?
        .into_body()
        .read_to_string()
        .context("downloading SHA256SUMS.txt")?;
    let want = expected_sum(&sums, asset).with_context(|| format!("no checksum for {asset}"))?;
    let archive = agent
        .get(&rel.archive_url)
        .call()?
        .into_body()
        .with_config()
        .limit(300 * 1024 * 1024)
        .read_to_vec()
        .context("downloading the update")?;
    let got = sha256_hex(&archive);
    if got != want {
        bail!("the download doesn't match its checksum (expected {want}, got {got})");
    }
    let binary = extract(&archive).context("unpacking the update")?;
    let dir = data_dir.join("update");
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(BINARY);
    std::fs::write(&tmp, &binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    let result = self_replace::self_replace(&tmp).context("replacing rMhusic's binary");
    let _ = std::fs::remove_file(&tmp);
    result
}

#[cfg(not(windows))]
fn extract(archive: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if entry.header().entry_type().is_file() && path.file_name().is_some_and(|n| n == BINARY) {
            let mut out = Vec::new();
            entry.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("no {BINARY} in the archive")
}

#[cfg(windows)]
fn extract(archive: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let is_binary = f.is_file()
            && f.enclosed_name()
                .is_some_and(|p| p.file_name().is_some_and(|n| n == BINARY));
        if is_binary {
            let mut out = Vec::new();
            f.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("no {BINARY} in the archive")
}

/// `rmhusic update`: check and install from the terminal.
pub fn run_cli(channel: Channel, data_dir: &Path) -> Result<()> {
    println!("rMhusic {}", version_label());
    match check(channel) {
        Ok(None) => println!("Up to date."),
        Ok(Some(rel)) => {
            println!("Installing {}…", rel.label);
            install(&rel, data_dir)?;
            println!(
                "Installed {}. It starts the next time you open rMhusic.",
                rel.label
            );
        }
        Err(Status::Unsupported { reason }) => println!("{reason}"),
        Err(Status::Failed { error }) => bail!("{error}"),
        Err(other) => bail!("{other:?}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.4"), Some((0, 4, 0)));
        assert_eq!(parse_version("2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_version("nightly"), None);
        let rel = |tag: &str, sha: &str| GhRelease {
            tag_name: tag.into(),
            target_commitish: sha.into(),
            assets: vec![],
        };
        assert!(is_newer(Channel::Stable, &rel("v999.0.0", ""), "x"));
        assert!(!is_newer(Channel::Stable, &rel("v0.0.1", ""), "x"));
        assert!(!is_newer(Channel::Stable, &rel("nightly", "abc"), "x"));
        assert!(is_newer(Channel::Nightly, &rel("nightly", "abc"), "def"));
        assert!(!is_newer(Channel::Nightly, &rel("nightly", "ABC"), "abc"));
    }

    #[test]
    fn reads_checksums_like_sha256sum_writes_them() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let listing = format!(
            "{a}  rmhusic-linux-x64.tar.gz\n{b} *dist/rmhusic-windows-x64.zip\nnot a line\n"
        );
        assert_eq!(expected_sum(&listing, "rmhusic-linux-x64.tar.gz"), Some(a));
        assert_eq!(
            expected_sum(&listing, "rmhusic-windows-x64.zip"),
            Some("b".repeat(64))
        );
        assert_eq!(expected_sum(&listing, "rmhusic-macos-x64.tar.gz"), None);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_binary_in_a_release_archive() {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, data) in [
            ("rmhusic-linux-x64/README.md", &b"readme"[..]),
            ("rmhusic-linux-x64/rmhusic", &b"binary"[..]),
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            tar.append_data(&mut h, path, data).unwrap();
        }
        let raw = tar.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &raw).unwrap();
        let archive = gz.finish().unwrap();
        assert_eq!(extract(&archive).unwrap(), b"binary");
    }
}
