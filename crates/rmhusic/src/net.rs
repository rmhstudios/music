//! HTTPS for scrobbling and updates.

use std::time::Duration;

/// A client that trusts the operating system's certificates, so it works
/// behind company proxies that the system already trusts.
pub fn agent(timeout: Duration) -> ureq::Agent {
    // ring is the crypto backend: it builds on every target in CI without
    // extra tools. rustls marks it deprecated only for lacking post-quantum
    // key exchange. Installing it twice is harmless.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(concat!("rMhusic/", env!("CARGO_PKG_VERSION")))
        .tls_config(tls)
        .build()
        .into()
}
