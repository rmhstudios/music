//! One rMhusic at a time. Opening it again brings the running window to the
//! front, and `rmhusic <link>` opens the link in it.
//!
//! The first instance holds a lock file and listens on a local port; later
//! ones find the port and a random token next to the lock, pass their
//! request on, and exit.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

/// What another launch asks the running instance to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Show,
    Open(String),
}

impl Request {
    fn encode(&self) -> String {
        match self {
            Request::Show => "show".into(),
            Request::Open(u) => format!("open {u}"),
        }
    }

    fn decode(line: &str) -> Option<Self> {
        let line = line.trim();
        if line == "show" {
            Some(Request::Show)
        } else {
            line.strip_prefix("open ")
                .map(|u| Request::Open(u.to_string()))
        }
    }
}

/// Held for as long as this is the running instance.
pub struct Guard {
    _lock: File,
}

pub enum Outcome {
    /// This is the only instance; keep the guard alive.
    First(Guard),
    /// Another instance took the request.
    Handed,
}

fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Two independently seeded std hashers: unpredictable enough to keep
    // other local programs from posing as a second launch.
    let mut out = String::new();
    for _ in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Become the running instance, or hand `req` to the one that is.
/// `on_request` runs on a background thread for each later launch. With
/// `wait` (a restart after an update), wait for the old instance to exit.
pub fn acquire(
    data_dir: &Path,
    req: Request,
    wait: bool,
    on_request: impl Fn(Request) + Send + 'static,
) -> Result<Outcome> {
    let lock_path = data_dir.join("instance.lock");
    let info_path = data_dir.join("instance");
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("couldn't open {}", lock_path.display()))?;
    let mut tries = if wait { 50 } else { 0 };
    let mut result = lock.try_lock();
    while tries > 0 && matches!(result, Err(std::fs::TryLockError::WouldBlock)) {
        std::thread::sleep(Duration::from_millis(200));
        tries -= 1;
        result = lock.try_lock();
    }
    match result {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            hand_over(&info_path, &req).context("rMhusic is already open but didn't answer")?;
            return Ok(Outcome::Handed);
        }
        Err(std::fs::TryLockError::Error(e)) => {
            // Locks unsupported here (some network drives): run anyway.
            tracing::warn!("couldn't lock {}: {e}", lock_path.display());
            return Ok(Outcome::First(Guard { _lock: lock }));
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").context("couldn't listen locally")?;
    let port = listener.local_addr()?.port();
    let secret = token();
    write_private(&info_path, &format!("{port} {secret}\n"))?;
    std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(r) = read_request(stream, &secret) {
                    on_request(r);
                }
            }
        })?;
    Ok(Outcome::First(Guard { _lock: lock }))
}

fn read_request(stream: TcpStream, secret: &str) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut lines = BufReader::new(stream.take(4096)).lines();
    let given = lines.next()?.ok()?;
    if given.trim() != secret {
        return None;
    }
    Request::decode(&lines.next()?.ok()?)
}

fn hand_over(info_path: &Path, req: &Request) -> Result<()> {
    let info = std::fs::read_to_string(info_path)?;
    let mut parts = info.split_whitespace();
    let port: u16 = parts.next().context("no port")?.parse()?;
    let secret = parts.next().context("no token")?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    s.write_all(format!("{secret}\n{}\n", req.encode()).as_bytes())?;
    Ok(())
}

fn write_private(path: &Path, contents: &str) -> Result<()> {
    std::fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn second_launch_hands_its_request_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let first = acquire(dir.path(), Request::Show, false, move |r| {
            tx.lock().unwrap().send(r).unwrap();
        })
        .unwrap();
        assert!(matches!(first, Outcome::First(_)));

        let url = "https://music.apple.com/us/album/x/1".to_string();
        let second = acquire(dir.path(), Request::Open(url.clone()), false, |_| {}).unwrap();
        assert!(matches!(second, Outcome::Handed));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Request::Open(url)
        );
        drop(first);
    }

    #[test]
    fn requests_round_trip() {
        for r in [Request::Show, Request::Open("music://x".into())] {
            assert_eq!(Request::decode(&r.encode()), Some(r));
        }
        assert_eq!(Request::decode("eval 1"), None);
    }
}
