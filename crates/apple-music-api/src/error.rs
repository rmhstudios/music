use serde::Deserialize;

pub type Result<T, E = ApiError> = std::result::Result<T, E>;

/// One entry from Apple's `{"errors": [...]}` error envelope.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct AppleErrorDetail {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AppleErrorEnvelope {
    #[serde(default)]
    pub errors: Vec<AppleErrorDetail>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("could not decode Apple Music response: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("developer token error: {0}")]
    Token(#[from] jsonwebtoken::errors::Error),

    #[error("invalid URL: {0}")]
    Url(#[from] url::ParseError),

    #[error("this request needs a Music User Token; sign in first")]
    NotSignedIn,

    #[error("the developer token or Music User Token was rejected (HTTP {status}); sign in again or regenerate the developer token")]
    Unauthorized { status: u16 },

    #[error("rate limited by Apple Music; retry later")]
    RateLimited,

    #[error("Apple Music API error (HTTP {status}): {message}")]
    Api {
        status: u16,
        message: String,
        details: Vec<AppleErrorDetail>,
    },
}

impl ApiError {
    /// `true` when retrying the same request later could succeed
    /// (network failure, rate limit, server error).
    pub fn is_transient(&self) -> bool {
        match self {
            ApiError::Http(_) | ApiError::RateLimited => true,
            ApiError::Api { status, .. } => *status >= 500,
            _ => false,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            ApiError::Unauthorized { status } | ApiError::Api { status, .. } => Some(*status),
            ApiError::RateLimited => Some(429),
            ApiError::Http(e) => e.status().map(|s| s.as_u16()),
            _ => None,
        }
    }

    pub(crate) fn from_response(status: u16, body: &str) -> Self {
        if status == 401 || status == 403 {
            return ApiError::Unauthorized { status };
        }
        if status == 429 {
            return ApiError::RateLimited;
        }
        let details = serde_json::from_str::<AppleErrorEnvelope>(body)
            .map(|e| e.errors)
            .unwrap_or_default();
        let message = details
            .first()
            .map(|d| {
                let title = d.title.clone().unwrap_or_default();
                match &d.detail {
                    Some(detail) if !detail.is_empty() => format!("{title}: {detail}"),
                    _ => title,
                }
            })
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| body.chars().take(200).collect());
        ApiError::Api {
            status,
            message,
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apple_error_envelope() {
        let body = r#"{"errors":[{"id":"X","title":"Resource Not Found","detail":"No song","status":"404","code":"40400"}]}"#;
        match ApiError::from_response(404, body) {
            ApiError::Api {
                status, message, ..
            } => {
                assert_eq!(status, 404);
                assert_eq!(message, "Resource Not Found: No song");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(matches!(
            ApiError::from_response(401, ""),
            ApiError::Unauthorized { status: 401 }
        ));
        assert!(ApiError::from_response(503, "oops").is_transient());
        assert!(!ApiError::from_response(400, "bad").is_transient());
    }
}
