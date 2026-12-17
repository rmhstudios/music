use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use url::Url;

use crate::error::{ApiError, Result};
use crate::models::*;

pub const DEFAULT_BASE_URL: &str = "https://api.music.apple.com";
const MAX_RETRIES: u32 = 4;
/// The largest `limit` Apple accepts on library collection endpoints.
const LIBRARY_PAGE_SIZE: u32 = 100;
/// The most ids Apple accepts in one `ids=` catalog lookup.
const CATALOG_IDS_PER_REQUEST: usize = 300;

#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub developer_token: String,
    pub music_user_token: Option<String>,
    /// Two-letter storefront such as `us`. If unset, it is read from `/v1/me/storefront`.
    pub storefront: Option<String>,
    /// Localization, e.g. `en-US`.
    pub language: Option<String>,
    pub base_url: String,
    pub user_agent: String,
}

impl ClientConfig {
    pub fn new(developer_token: impl Into<String>) -> Self {
        Self {
            developer_token: developer_token.into(),
            music_user_token: None,
            storefront: None,
            language: None,
            base_url: DEFAULT_BASE_URL.to_string(),
            user_agent: concat!("rmhusic/", env!("CARGO_PKG_VERSION")).to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryKind {
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl LibraryKind {
    fn path(self) -> &'static str {
        match self {
            LibraryKind::Songs => "songs",
            LibraryKind::Albums => "albums",
            LibraryKind::Artists => "artists",
            LibraryKind::Playlists => "playlists",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchType {
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl SearchType {
    fn as_str(self) -> &'static str {
        match self {
            SearchType::Songs => "songs",
            SearchType::Albums => "albums",
            SearchType::Artists => "artists",
            SearchType::Playlists => "playlists",
        }
    }
}

/// What a rating applies to. Library and catalog items use different paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatingTarget {
    Song(String),
    LibrarySong(String),
    Album(String),
    LibraryAlbum(String),
    Playlist(String),
    LibraryPlaylist(String),
}

impl RatingTarget {
    fn path(&self) -> (&'static str, &str) {
        match self {
            RatingTarget::Song(id) => ("songs", id),
            RatingTarget::LibrarySong(id) => ("library-songs", id),
            RatingTarget::Album(id) => ("albums", id),
            RatingTarget::LibraryAlbum(id) => ("library-albums", id),
            RatingTarget::Playlist(id) => ("playlists", id),
            RatingTarget::LibraryPlaylist(id) => ("library-playlists", id),
        }
    }

    /// Pick the right target for a song id: library ids start with `i.`.
    pub fn for_song_id(id: &str) -> Self {
        if id.starts_with("i.") {
            RatingTarget::LibrarySong(id.to_string())
        } else {
            RatingTarget::Song(id.to_string())
        }
    }
}

/// A track to put in a library playlist: a catalog song (`songs`) or a
/// library song (`library-songs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRef {
    pub id: String,
    pub kind: String,
}

impl TrackRef {
    pub fn song(id: &str) -> Self {
        let kind = if id.starts_with("i.") {
            "library-songs"
        } else {
            "songs"
        };
        Self {
            id: id.to_string(),
            kind: kind.to_string(),
        }
    }
}

/// Thread-safe, cheaply cloneable Apple Music API client.
#[derive(Clone)]
pub struct AppleMusicClient {
    http: reqwest::Client,
    config: Arc<RwLock<ClientConfig>>,
    base: Url,
}

impl std::fmt::Debug for AppleMusicClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppleMusicClient")
            .field("base", &self.base)
            .finish()
    }
}

impl AppleMusicClient {
    pub fn new(config: ClientConfig) -> Result<Self> {
        let base = Url::parse(&config.base_url)?;
        let http = reqwest::Client::builder()
            .user_agent(config.user_agent.clone())
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            config: Arc::new(RwLock::new(config)),
            base,
        })
    }

    pub fn set_music_user_token(&self, token: Option<String>) {
        self.config.write().unwrap().music_user_token = token;
    }

    pub fn set_developer_token(&self, token: String) {
        self.config.write().unwrap().developer_token = token;
    }

    pub fn is_signed_in(&self) -> bool {
        self.config.read().unwrap().music_user_token.is_some()
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    // ---------------------------------------------------------------------
    // Transport
    // ---------------------------------------------------------------------

    fn url(&self, path_and_query: &str) -> Result<Url> {
        Ok(self.base.join(path_and_query)?)
    }

    fn build_url(&self, path: &str, query: &[(&str, String)]) -> Result<Url> {
        let mut url = self.url(path)?;
        let lang = self.config.read().unwrap().language.clone();
        {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
            if let Some(l) = lang {
                pairs.append_pair("l", &l);
            }
        }
        if url.query() == Some("") {
            url.set_query(None);
        }
        Ok(url)
    }

    async fn send(
        &self,
        method: Method,
        url: Url,
        body: Option<serde_json::Value>,
        needs_user: bool,
    ) -> Result<(StatusCode, String)> {
        let (dev, user) = {
            let c = self.config.read().unwrap();
            (c.developer_token.clone(), c.music_user_token.clone())
        };
        if needs_user && user.is_none() {
            return Err(ApiError::NotSignedIn);
        }

        let mut attempt = 0;
        loop {
            let mut req = self
                .http
                .request(method.clone(), url.clone())
                .bearer_auth(&dev);
            if let Some(u) = &user {
                req = req.header("Music-User-Token", u);
            }
            if let Some(b) = &body {
                req = req.json(b);
            }

            let outcome = req.send().await;
            let retry_after = match outcome {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = resp
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok());
                    let text = resp.text().await?;
                    if status.is_success() {
                        return Ok((status, text));
                    }
                    let err = ApiError::from_response(status.as_u16(), &text);
                    if !err.is_transient() || attempt >= MAX_RETRIES {
                        return Err(err);
                    }
                    retry_after
                }
                Err(e) => {
                    if attempt >= MAX_RETRIES
                        || !(e.is_timeout() || e.is_connect() || e.is_request())
                    {
                        return Err(e.into());
                    }
                    None
                }
            };
            let backoff = retry_after
                .map(Duration::from_secs)
                .unwrap_or_else(|| Duration::from_millis(500 * 2u64.pow(attempt)));
            tracing::debug!(%url, attempt, ?backoff, "retrying Apple Music request");
            tokio::time::sleep(backoff.min(Duration::from_secs(30))).await;
            attempt += 1;
        }
    }

    async fn get_json<T: DeserializeOwned>(&self, url: Url, needs_user: bool) -> Result<T> {
        let (_, text) = self.send(Method::GET, url, None, needs_user).await?;
        Ok(serde_json::from_str(&text)?)
    }

    /// GET a path with query parameters and decode the JSON response.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T> {
        let needs_user = path.starts_with("/v1/me");
        let url = self.build_url(path, query)?;
        self.get_json(url, needs_user).await
    }

    /// Follow `next` links until the collection is exhausted.
    /// `progress(fetched, total)` is called after each page.
    pub async fn paginate<A: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
        mut progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Resource<A>>> {
        let needs_user = path.starts_with("/v1/me");
        let mut url = self.build_url(path, query)?;
        let mut out = Vec::new();
        let lang = self.config.read().unwrap().language.clone();
        loop {
            let page: Page<A> = self.get_json(url.clone(), needs_user).await?;
            let total = page.meta.as_ref().and_then(|m| m.total);
            out.extend(page.data);
            progress(out.len(), total);
            match page.next {
                Some(next) if !next.is_empty() => {
                    // `next` drops some of our parameters (include, l), so carry them over.
                    let mut next_url = self.url(&next)?;
                    let existing: Vec<String> = next_url
                        .query_pairs()
                        .map(|(k, _)| k.into_owned())
                        .collect();
                    {
                        let mut pairs = next_url.query_pairs_mut();
                        for (k, v) in query {
                            if !existing.iter().any(|e| e == k) {
                                pairs.append_pair(k, v);
                            }
                        }
                        if let Some(l) = &lang {
                            if !existing.iter().any(|e| e == "l") {
                                pairs.append_pair("l", l);
                            }
                        }
                    }
                    if next_url == url {
                        break; // defensive: never loop forever on a bad `next`
                    }
                    url = next_url;
                }
                _ => break,
            }
        }
        Ok(out)
    }

    async fn write(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<String> {
        let url = self.build_url(path, query)?;
        let (_, text) = self.send(method, url, body, true).await?;
        Ok(text)
    }

    // ---------------------------------------------------------------------
    // Account
    // ---------------------------------------------------------------------

    /// The storefront to use for catalog requests. Uses the configured value,
    /// else the signed-in user's storefront (cached), else `us`.
    pub async fn storefront(&self) -> Result<String> {
        if let Some(sf) = self.config.read().unwrap().storefront.clone() {
            return Ok(sf);
        }
        let sf = if self.is_signed_in() {
            self.me_storefront().await?.id
        } else {
            "us".to_string()
        };
        self.config.write().unwrap().storefront = Some(sf.clone());
        Ok(sf)
    }

    pub async fn me_storefront(&self) -> Result<Resource<StorefrontAttributes>> {
        let page: Page<StorefrontAttributes> = self.get("/v1/me/storefront", &[]).await?;
        page.data.into_iter().next().ok_or(ApiError::Api {
            status: 200,
            message: "empty storefront response".into(),
            details: vec![],
        })
    }

    // ---------------------------------------------------------------------
    // Catalog
    // ---------------------------------------------------------------------

    pub async fn search(
        &self,
        term: &str,
        types: &[SearchType],
        limit: u32,
    ) -> Result<SearchResults> {
        let sf = self.storefront().await?;
        let types = types
            .iter()
            .map(|t| t.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let env: SearchEnvelope = self
            .get(
                &format!("/v1/catalog/{sf}/search"),
                &[
                    ("term", term.to_string()),
                    ("types", types),
                    ("limit", limit.clamp(1, 25).to_string()),
                ],
            )
            .await?;
        Ok(env.results)
    }

    /// Look up catalog songs by id (any number; batched by 300).
    pub async fn catalog_songs(&self, ids: &[String]) -> Result<Vec<Song>> {
        let sf = self.storefront().await?;
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(CATALOG_IDS_PER_REQUEST) {
            let page: Page<SongAttributes> = self
                .get(
                    &format!("/v1/catalog/{sf}/songs"),
                    &[("ids", chunk.join(","))],
                )
                .await?;
            out.extend(page.data);
        }
        Ok(out)
    }

    pub async fn catalog_album(&self, id: &str) -> Result<Album> {
        let sf = self.storefront().await?;
        let page: Page<AlbumAttributes> = self
            .get(&format!("/v1/catalog/{sf}/albums/{id}"), &[])
            .await?;
        first(page)
    }

    pub async fn catalog_album_tracks(&self, id: &str) -> Result<Vec<Song>> {
        let sf = self.storefront().await?;
        self.paginate(
            &format!("/v1/catalog/{sf}/albums/{id}/tracks"),
            &[("limit", "300".into())],
            |_, _| {},
        )
        .await
    }

    pub async fn catalog_playlist_tracks(&self, id: &str) -> Result<Vec<Song>> {
        let sf = self.storefront().await?;
        self.paginate(
            &format!("/v1/catalog/{sf}/playlists/{id}/tracks"),
            &[("limit", "300".into())],
            |_, _| {},
        )
        .await
    }

    pub async fn catalog_artist_top_songs(&self, id: &str) -> Result<Vec<Song>> {
        let sf = self.storefront().await?;
        let page: Page<SongAttributes> = self
            .get(
                &format!("/v1/catalog/{sf}/artists/{id}/view/top-songs"),
                &[("limit", "20".into())],
            )
            .await?;
        Ok(page.data)
    }

    pub async fn catalog_artist_albums(&self, id: &str) -> Result<Vec<Album>> {
        let sf = self.storefront().await?;
        self.paginate(
            &format!("/v1/catalog/{sf}/artists/{id}/albums"),
            &[("limit", "100".into())],
            |_, _| {},
        )
        .await
    }

    // ---------------------------------------------------------------------
    // Library (read)
    // ---------------------------------------------------------------------

    /// Every resource of one kind in the user's library.
    /// With `include_catalog`, each item carries its catalog twin
    /// (ISRC, audio traits such as `lossless`, previews).
    pub async fn library_all<A: DeserializeOwned>(
        &self,
        kind: LibraryKind,
        include_catalog: bool,
        progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Resource<A>>> {
        let mut query = vec![("limit", LIBRARY_PAGE_SIZE.to_string())];
        if include_catalog {
            query.push(("include", "catalog".to_string()));
        }
        self.paginate(&format!("/v1/me/library/{}", kind.path()), &query, progress)
            .await
    }

    pub async fn library_songs(
        &self,
        progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Song>> {
        self.library_all(LibraryKind::Songs, true, progress).await
    }

    pub async fn library_albums(
        &self,
        progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Album>> {
        self.library_all(LibraryKind::Albums, false, progress).await
    }

    pub async fn library_artists(
        &self,
        progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Artist>> {
        self.library_all(LibraryKind::Artists, false, progress)
            .await
    }

    pub async fn library_playlists(
        &self,
        progress: impl FnMut(usize, Option<u64>),
    ) -> Result<Vec<Playlist>> {
        self.library_all(LibraryKind::Playlists, false, progress)
            .await
    }

    /// Tracks of a library playlist, in order. Apple answers 404 for an empty
    /// playlist, which this treats as an empty list.
    pub async fn library_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Song>> {
        let res = self
            .paginate(
                &format!("/v1/me/library/playlists/{playlist_id}/tracks"),
                &[
                    ("limit", LIBRARY_PAGE_SIZE.to_string()),
                    ("include", "catalog".into()),
                ],
                |_, _| {},
            )
            .await;
        match res {
            Err(ApiError::Api { status: 404, .. }) => Ok(Vec::new()),
            other => other,
        }
    }

    pub async fn library_album_tracks(&self, album_id: &str) -> Result<Vec<Song>> {
        self.paginate(
            &format!("/v1/me/library/albums/{album_id}/tracks"),
            &[("limit", LIBRARY_PAGE_SIZE.to_string())],
            |_, _| {},
        )
        .await
    }

    pub async fn recently_added(&self, limit: u32) -> Result<Vec<Resource<AnyAttributes>>> {
        let page: Page<AnyAttributes> = self
            .get(
                "/v1/me/library/recently-added",
                &[("limit", limit.clamp(1, 25).to_string())],
            )
            .await?;
        Ok(page.data)
    }

    // ---------------------------------------------------------------------
    // Library (write)
    // ---------------------------------------------------------------------

    /// Add catalog items to the library (`POST /v1/me/library?ids[songs]=…`).
    pub async fn add_to_library(
        &self,
        songs: &[String],
        albums: &[String],
        playlists: &[String],
    ) -> Result<()> {
        let mut query = Vec::new();
        if !songs.is_empty() {
            query.push(("ids[songs]", songs.join(",")));
        }
        if !albums.is_empty() {
            query.push(("ids[albums]", albums.join(",")));
        }
        if !playlists.is_empty() {
            query.push(("ids[playlists]", playlists.join(",")));
        }
        if query.is_empty() {
            return Ok(());
        }
        self.write(Method::POST, "/v1/me/library", &query, None)
            .await?;
        Ok(())
    }

    pub async fn create_library_playlist(
        &self,
        name: &str,
        description: Option<&str>,
        tracks: &[TrackRef],
    ) -> Result<Playlist> {
        let mut body = json!({ "attributes": { "name": name } });
        if let Some(d) = description {
            body["attributes"]["description"] = json!(d);
        }
        if !tracks.is_empty() {
            body["relationships"] = json!({ "tracks": { "data": track_data(tracks) } });
        }
        let text = self
            .write(Method::POST, "/v1/me/library/playlists", &[], Some(body))
            .await?;
        let page: Page<PlaylistAttributes> = serde_json::from_str(&text)?;
        first(page)
    }

    pub async fn add_tracks_to_library_playlist(
        &self,
        playlist_id: &str,
        tracks: &[TrackRef],
    ) -> Result<()> {
        if tracks.is_empty() {
            return Ok(());
        }
        self.write(
            Method::POST,
            &format!("/v1/me/library/playlists/{playlist_id}/tracks"),
            &[],
            Some(json!({ "data": track_data(tracks) })),
        )
        .await?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Ratings
    // ---------------------------------------------------------------------

    /// `Some(1)` = loved, `Some(-1)` = disliked, `None` = no rating.
    pub async fn rating(&self, target: &RatingTarget) -> Result<Option<i8>> {
        let (kind, id) = target.path();
        let res: Result<Page<RatingAttributes>> =
            self.get(&format!("/v1/me/ratings/{kind}/{id}"), &[]).await;
        match res {
            Ok(page) => Ok(page
                .data
                .first()
                .and_then(|r| r.attributes.as_ref())
                .map(|a| a.value)),
            Err(ApiError::Api { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Ratings for many items of one kind (`songs`, `library-songs`, …),
    /// batched 100 ids per request. Items without a rating are absent.
    pub async fn ratings_for(
        &self,
        kind: &str,
        ids: &[String],
    ) -> Result<std::collections::HashMap<String, i8>> {
        let mut out = std::collections::HashMap::new();
        for chunk in ids.chunks(100) {
            let res: Result<Page<RatingAttributes>> = self
                .get(
                    &format!("/v1/me/ratings/{kind}"),
                    &[("ids", chunk.join(","))],
                )
                .await;
            match res {
                Ok(page) => {
                    for r in page.data {
                        if let Some(a) = r.attributes {
                            out.insert(r.id, a.value);
                        }
                    }
                }
                Err(ApiError::Api { status: 404, .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    pub async fn set_rating(&self, target: &RatingTarget, value: i8) -> Result<()> {
        let (kind, id) = target.path();
        self.write(
            Method::PUT,
            &format!("/v1/me/ratings/{kind}/{id}"),
            &[],
            Some(json!({ "type": "rating", "attributes": { "value": value.signum() } })),
        )
        .await?;
        Ok(())
    }

    pub async fn clear_rating(&self, target: &RatingTarget) -> Result<()> {
        let (kind, id) = target.path();
        match self
            .write(
                Method::DELETE,
                &format!("/v1/me/ratings/{kind}/{id}"),
                &[],
                None,
            )
            .await
        {
            Ok(_) | Err(ApiError::Api { status: 404, .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }

    // ---------------------------------------------------------------------
    // History & personalization
    // ---------------------------------------------------------------------

    pub async fn recently_played_tracks(&self, limit: u32) -> Result<Vec<Song>> {
        let page: Page<SongAttributes> = self
            .get(
                "/v1/me/recent/played/tracks",
                &[("limit", limit.clamp(1, 30).to_string())],
            )
            .await?;
        Ok(page.data)
    }

    pub async fn recently_played(&self) -> Result<Vec<Resource<AnyAttributes>>> {
        let page: Page<AnyAttributes> = self
            .get("/v1/me/recent/played", &[("limit", "10".into())])
            .await?;
        Ok(page.data)
    }

    pub async fn heavy_rotation(&self) -> Result<Vec<Resource<AnyAttributes>>> {
        let page: Page<AnyAttributes> = self
            .get("/v1/me/history/heavy-rotation", &[("limit", "10".into())])
            .await?;
        Ok(page.data)
    }

    pub async fn recommendations(&self) -> Result<Vec<Resource<RecommendationAttributes>>> {
        let page: Page<RecommendationAttributes> = self.get("/v1/me/recommendations", &[]).await?;
        Ok(page.data)
    }
}

fn track_data(tracks: &[TrackRef]) -> Vec<serde_json::Value> {
    tracks
        .iter()
        .map(|t| json!({ "id": t.id, "type": t.kind }))
        .collect()
}

fn first<A>(page: Page<A>) -> Result<Resource<A>> {
    page.data.into_iter().next().ok_or(ApiError::Api {
        status: 404,
        message: "resource not found".into(),
        details: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Minimal HTTP/1.1 server: calls `handler(request_line, headers)` and
    /// writes its (status, body) back.
    async fn mock_server<F>(handler: F) -> String
    where
        F: Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let handler = handler.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16 * 1024];
                    let n = sock.read(&mut buf).await.unwrap();
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let (head, _) = req.split_once("\r\n\r\n").unwrap_or((&req, ""));
                    let (line, headers) = head.split_once("\r\n").unwrap_or((head, ""));
                    let (status, body) = handler(line, headers);
                    let resp = format!(
                        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nretry-after: 0\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    sock.write_all(resp.as_bytes()).await.unwrap();
                });
            }
        });
        format!("http://{addr}")
    }

    fn client(base: String) -> AppleMusicClient {
        let mut cfg = ClientConfig::new("DEV");
        cfg.music_user_token = Some("USER".into());
        cfg.storefront = Some("us".into());
        cfg.base_url = base;
        AppleMusicClient::new(cfg).unwrap()
    }

    #[tokio::test]
    async fn paginates_library_and_sends_both_tokens() {
        let base = mock_server(|line, headers| {
            let h = headers.to_ascii_lowercase();
            assert!(h.contains("authorization: bearer dev"), "{headers}");
            assert!(h.contains("music-user-token: user"), "{headers}");
            if line.contains("offset=100") {
                assert!(line.contains("include=catalog"), "include must survive pagination: {line}");
                (200, r#"{"data":[{"id":"i.2","type":"library-songs","attributes":{"name":"B"}}]}"#.into())
            } else {
                (200, r#"{"next":"/v1/me/library/songs?offset=100","meta":{"total":2},"data":[{"id":"i.1","type":"library-songs","attributes":{"name":"A"}}]}"#.into())
            }
        })
        .await;
        let c = client(base);
        let mut calls = Vec::new();
        let songs = c.library_songs(|n, t| calls.push((n, t))).await.unwrap();
        assert_eq!(
            songs.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["i.1", "i.2"]
        );
        assert_eq!(calls, vec![(1, Some(2)), (2, None)]);
    }

    #[tokio::test]
    async fn retries_transient_errors() {
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let base = mock_server(move |_, _| {
            if h.fetch_add(1, Ordering::SeqCst) < 2 {
                (503, "{}".into())
            } else {
                (200, r#"{"data":[{"id":"us","type":"storefronts","attributes":{"name":"United States"}}]}"#.into())
            }
        })
        .await;
        let sf = client(base).me_storefront().await.unwrap();
        assert_eq!(sf.id, "us");
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn empty_playlist_404_is_empty_list() {
        let base = mock_server(|_, _| {
            (
                404,
                r#"{"errors":[{"title":"Not Found","status":"404"}]}"#.into(),
            )
        })
        .await;
        assert!(client(base)
            .library_playlist_tracks("p.1")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn library_calls_require_user_token() {
        let mut cfg = ClientConfig::new("DEV");
        cfg.base_url = "http://127.0.0.1:9".into();
        let c = AppleMusicClient::new(cfg).unwrap();
        assert!(matches!(
            c.library_songs(|_, _| {}).await,
            Err(ApiError::NotSignedIn)
        ));
    }

    #[test]
    fn track_refs_pick_library_or_catalog_type() {
        assert_eq!(TrackRef::song("i.x").kind, "library-songs");
        assert_eq!(TrackRef::song("123").kind, "songs");
        assert_eq!(
            RatingTarget::for_song_id("i.x"),
            RatingTarget::LibrarySong("i.x".into())
        );
    }
}
