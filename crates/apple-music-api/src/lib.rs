//! Async client for the **official** Apple Music API (`api.music.apple.com`).
//!
//! Authentication uses the two tokens Apple documents for third-party apps:
//!
//! * a **developer token**: an ES256 JWT signed with a MusicKit private key
//!   from an Apple Developer account (see [`token::DeveloperTokenSigner`]), and
//! * a **Music User Token**: issued after the user signs in with their Apple ID
//!   through Apple's own MusicKit authorization page.
//!
//! The crate covers catalog lookup and search, and reading from and writing to the
//! user's iCloud Music Library: songs, albums, artists, playlists, ratings,
//! history and recommendations.

pub mod client;
pub mod error;
pub mod models;
pub mod token;

pub use client::{AppleMusicClient, ClientConfig, LibraryKind, RatingTarget, SearchType};
pub use error::{ApiError, Result};
pub use models::*;
pub use token::DeveloperTokenSigner;
