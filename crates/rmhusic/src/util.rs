//! Small helpers.

/// The lower-case host of an https URL; None for anything else or for URLs
/// with credentials in them.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    Some(
        authority
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase(),
    )
}

/// Is `url` an https page on apple.com or one of its subdomains?
pub fn is_apple_url(url: &str) -> bool {
    https_host(url).is_some_and(|host| host == "apple.com" || host.ends_with(".apple.com"))
}

/// Is `url` a page of Apple Music's web app?
pub fn is_music_page(url: &str) -> bool {
    https_host(url).is_some_and(|h| h == "music.apple.com")
}

/// A link rMhusic can open in its window: an Apple Music page, given as
/// https or as a `music://` link.
pub fn music_link(arg: &str) -> Option<String> {
    let arg = arg.trim();
    let url = match arg.strip_prefix("music://") {
        Some(rest) => format!("https://{rest}"),
        None => arg.to_string(),
    };
    is_music_page(&url).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_apple_hosts_count() {
        assert!(is_apple_url("https://music.apple.com/us/browse"));
        assert!(is_apple_url("https://idmsa.apple.com/appleauth"));
        assert!(is_apple_url("https://apple.com/"));
        assert!(is_apple_url("https://Music.Apple.com:443/"));
        assert!(!is_apple_url("http://music.apple.com/"));
        assert!(!is_apple_url("https://example.com/"));
        assert!(!is_apple_url("https://apple.com.evil.example/"));
        assert!(!is_apple_url("https://evilapple.com/"));
        assert!(!is_apple_url("https://user@evil.example/?x=.apple.com"));
        assert!(!is_apple_url("https://music.apple.com@evil.example/"));
    }

    #[test]
    fn music_links() {
        assert_eq!(
            music_link("music://music.apple.com/us/album/x/1"),
            Some("https://music.apple.com/us/album/x/1".into())
        );
        assert!(music_link("https://music.apple.com/us/browse").is_some());
        assert!(music_link("https://www.apple.com/").is_none());
        assert!(music_link("file:///etc/passwd").is_none());
        assert!(is_music_page("https://music.apple.com/"));
        assert!(!is_music_page("https://idmsa.apple.com/"));
    }
}
