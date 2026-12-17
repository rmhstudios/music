//! Developer token generation.
//!
//! Apple Music developer tokens are ES256 JWTs signed with a MusicKit private key
//! (`AuthKey_XXXXXXXXXX.p8`) created under *Certificates, Identifiers & Profiles → Keys*
//! in an Apple Developer account. Apple allows a lifetime of up to 6 months.

use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde::Serialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::Result;

/// The longest lifetime Apple accepts for a developer token (15,777,000 seconds).
pub const MAX_TOKEN_LIFETIME: Duration = Duration::from_secs(15_777_000);

#[derive(Debug, Serialize)]
struct Claims<'a> {
    iss: &'a str,
    iat: u64,
    exp: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<&'a [String]>,
}

/// Signs developer tokens from a MusicKit private key.
#[derive(Clone)]
pub struct DeveloperTokenSigner {
    team_id: String,
    key_id: String,
    key: EncodingKey,
    origins: Option<Vec<String>>,
}

impl std::fmt::Debug for DeveloperTokenSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeveloperTokenSigner")
            .field("team_id", &self.team_id)
            .field("key_id", &self.key_id)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl DeveloperTokenSigner {
    /// `p8_pem` is the content of the `.p8` file Apple lets you download once.
    pub fn new(
        team_id: impl Into<String>,
        key_id: impl Into<String>,
        p8_pem: &[u8],
    ) -> Result<Self> {
        Ok(Self {
            team_id: team_id.into(),
            key_id: key_id.into(),
            key: EncodingKey::from_ec_pem(p8_pem)?,
            origins: None,
        })
    }

    /// Restrict the token to these web origins (optional; useful for the MusicKit JS bridge).
    pub fn with_origins(mut self, origins: Vec<String>) -> Self {
        self.origins = if origins.is_empty() {
            None
        } else {
            Some(origins)
        };
        self
    }

    pub fn sign(&self, lifetime: Duration) -> Result<String> {
        let lifetime = lifetime.min(MAX_TOKEN_LIFETIME);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut header = Header::new(Algorithm::ES256);
        header.kid = Some(self.key_id.clone());
        let claims = Claims {
            iss: &self.team_id,
            iat: now,
            exp: now + lifetime.as_secs(),
            origin: self.origins.as_deref(),
        };
        Ok(encode(&header, &claims, &self.key)?)
    }
}

/// Seconds until a JWT expires, read from its `exp` claim without verifying it.
/// Returns `None` if the token can't be parsed.
pub fn seconds_until_expiry(jwt: &str) -> Option<i64> {
    use jsonwebtoken::{decode, DecodingKey, Validation};
    #[derive(serde::Deserialize)]
    struct Exp {
        exp: i64,
    }
    let mut validation = Validation::new(Algorithm::ES256);
    validation.insecure_disable_signature_validation();
    validation.validate_exp = false;
    validation.required_spec_claims.clear();
    let data = decode::<Exp>(jwt, &DecodingKey::from_secret(&[]), &validation).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(data.claims.exp - now)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Throwaway P-256 key generated only for this test.
    const TEST_KEY: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgnlER+/GV8UMvLxE8
g9H06K9rFmfXpBNW6DBkAxDkwtWhRANCAAT5Cu/jM2FYbSKk/bXfl0kFbhwGr2iB
8+oK9lRLg/Q7tW7dd0rjdEHEHUIs2ybcbWlN9kCHglfI3nWvY//bF1od
-----END PRIVATE KEY-----";

    #[test]
    fn signs_es256_token_with_kid_and_expiry() {
        let signer =
            DeveloperTokenSigner::new("TEAM123456", "KEY1234567", TEST_KEY.as_bytes()).unwrap();
        let jwt = signer.sign(Duration::from_secs(3600)).unwrap();
        let header = jsonwebtoken::decode_header(&jwt).unwrap();
        assert_eq!(header.alg, Algorithm::ES256);
        assert_eq!(header.kid.as_deref(), Some("KEY1234567"));
        let left = seconds_until_expiry(&jwt).unwrap();
        assert!((3590..=3600).contains(&left), "{left}");
    }

    #[test]
    fn caps_lifetime_at_apple_maximum() {
        let signer = DeveloperTokenSigner::new("T", "K", TEST_KEY.as_bytes()).unwrap();
        let jwt = signer.sign(Duration::from_secs(365 * 86_400)).unwrap();
        assert!(seconds_until_expiry(&jwt).unwrap() <= MAX_TOKEN_LIFETIME.as_secs() as i64);
    }
}
