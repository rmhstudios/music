//! Small helpers.

/// Is `url` an https page on apple.com or one of its subdomains?
pub fn is_apple_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "apple.com" || host.ends_with(".apple.com")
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
}
