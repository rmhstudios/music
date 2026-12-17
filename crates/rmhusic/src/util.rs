//! Small formatting helpers.

pub fn fmt_ms(ms: Option<u64>) -> String {
    ms.map(|m| fmt_secs(m as f64 / 1000.0)).unwrap_or_default()
}

pub fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// "1 hr 12 min" / "42 min" for a list of songs.
pub fn fmt_total(ms: u64) -> String {
    let min = ms / 60_000;
    if min >= 60 {
        format!("{} hr {} min", min / 60, min % 60)
    } else {
        format!("{min} min")
    }
}

pub fn year(date: Option<&str>) -> String {
    date.map(|d| d.chars().take(4).collect())
        .unwrap_or_default()
}

/// Fill Apple's `{w}x{h}` artwork template.
pub fn artwork_url(template: &str, px: u32) -> String {
    template
        .replace("{w}", &px.to_string())
        .replace("{h}", &px.to_string())
        .replace("{f}", "jpg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(fmt_secs(0.0), "0:00");
        assert_eq!(fmt_secs(201.7), "3:21");
        assert_eq!(fmt_secs(3725.0), "1:02:05");
        assert_eq!(fmt_ms(None), "");
        assert_eq!(fmt_total(4_320_000), "1 hr 12 min");
        assert_eq!(fmt_total(600_000), "10 min");
        assert_eq!(year(Some("2011-05-03")), "2011");
        assert_eq!(
            artwork_url("https://a/{w}x{h}bb.{f}", 400),
            "https://a/400x400bb.jpg"
        );
    }
}
