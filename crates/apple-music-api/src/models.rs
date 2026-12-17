//! Resource models for the Apple Music API.
//!
//! Catalog and library resources share most attribute names, so one attribute
//! struct per kind covers both; fields that only one side has are `Option`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A JSON:API style resource object: `{ id, type, href, attributes, relationships }`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource<A> {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default = "Option::default")]
    pub attributes: Option<A>,
    #[serde(default)]
    pub relationships: Option<HashMap<String, Relationship>>,
}

impl<A> Resource<A> {
    /// The first resource in the `catalog` relationship (present on library
    /// items fetched with `include=catalog`).
    pub fn catalog_relationship(&self) -> Option<&Resource<serde_json::Value>> {
        self.relationships.as_ref()?.get("catalog")?.data.first()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Relationship {
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub data: Vec<Resource<serde_json::Value>>,
}

/// A page of resources: `{ data: [...], next: "/v1/...?offset=100", meta: { total } }`.
#[derive(Debug, Clone, Deserialize)]
pub struct Page<A> {
    #[serde(default = "Vec::new")]
    pub data: Vec<Resource<A>>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub meta: Option<PageMeta>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PageMeta {
    #[serde(default)]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Artwork {
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default, rename = "bgColor")]
    pub bg_color: Option<String>,
}

impl Artwork {
    /// Fill the `{w}x{h}` template Apple uses in artwork URLs.
    pub fn url_for(&self, width: u32, height: u32) -> String {
        self.url
            .replace("{w}", &width.to_string())
            .replace("{h}", &height.to_string())
            .replace("{f}", "jpg")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayParams {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub is_library: Option<bool>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub global_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Preview {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SongAttributes {
    pub name: String,
    #[serde(default)]
    pub artist_name: String,
    #[serde(default)]
    pub album_name: Option<String>,
    #[serde(default)]
    pub duration_in_millis: Option<u64>,
    #[serde(default)]
    pub track_number: Option<u32>,
    #[serde(default)]
    pub disc_number: Option<u32>,
    #[serde(default)]
    pub genre_names: Vec<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    /// Library only: when the song was added to the user's library.
    #[serde(default)]
    pub date_added: Option<String>,
    #[serde(default)]
    pub artwork: Option<Artwork>,
    #[serde(default)]
    pub play_params: Option<PlayParams>,
    #[serde(default)]
    pub has_lyrics: Option<bool>,
    #[serde(default)]
    pub content_rating: Option<String>,
    /// Catalog only.
    #[serde(default)]
    pub isrc: Option<String>,
    /// Catalog only: e.g. `lossless`, `hi-res-lossless`, `atmos`, `spatial`, `lossy-stereo`.
    #[serde(default)]
    pub audio_traits: Vec<String>,
    /// Catalog only: 30-second AAC previews.
    #[serde(default)]
    pub previews: Vec<Preview>,
    #[serde(default)]
    pub composer_name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AlbumAttributes {
    pub name: String,
    #[serde(default)]
    pub artist_name: String,
    #[serde(default)]
    pub track_count: Option<u32>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub date_added: Option<String>,
    #[serde(default)]
    pub genre_names: Vec<String>,
    #[serde(default)]
    pub artwork: Option<Artwork>,
    #[serde(default)]
    pub play_params: Option<PlayParams>,
    #[serde(default)]
    pub audio_traits: Vec<String>,
    #[serde(default)]
    pub record_label: Option<String>,
    #[serde(default)]
    pub copyright: Option<String>,
    #[serde(default)]
    pub is_compilation: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistAttributes {
    pub name: String,
    #[serde(default)]
    pub genre_names: Vec<String>,
    #[serde(default)]
    pub artwork: Option<Artwork>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DescriptionText {
    #[serde(default)]
    pub standard: Option<String>,
    #[serde(default)]
    pub short: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistAttributes {
    pub name: String,
    #[serde(default)]
    pub description: Option<DescriptionText>,
    /// Library only: whether the user may add tracks to it.
    #[serde(default)]
    pub can_edit: Option<bool>,
    #[serde(default)]
    pub is_public: Option<bool>,
    #[serde(default)]
    pub has_catalog: Option<bool>,
    #[serde(default)]
    pub date_added: Option<String>,
    /// Library and catalog: last time the playlist's contents changed.
    #[serde(default)]
    pub last_modified_date: Option<String>,
    #[serde(default)]
    pub curator_name: Option<String>,
    #[serde(default)]
    pub artwork: Option<Artwork>,
    #[serde(default)]
    pub play_params: Option<PlayParams>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StorefrontAttributes {
    pub name: String,
    #[serde(default)]
    pub default_language_tag: Option<String>,
    #[serde(default)]
    pub supported_language_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RatingAttributes {
    /// `1` = love, `-1` = dislike.
    pub value: i8,
}

/// Recommendations wrap their content in a `contents` relationship.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationAttributes {
    #[serde(default)]
    pub title: Option<DescriptionText>,
    #[serde(default)]
    pub is_group_recommendation: Option<bool>,
    #[serde(default)]
    pub kind: Option<String>,
}

/// Mixed-type resources (search results, recently played, heavy rotation) where
/// we only need the common fields.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnyAttributes {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub artist_name: Option<String>,
    #[serde(default)]
    pub album_name: Option<String>,
    #[serde(default)]
    pub curator_name: Option<String>,
    #[serde(default)]
    pub duration_in_millis: Option<u64>,
    #[serde(default)]
    pub artwork: Option<Artwork>,
    #[serde(default)]
    pub play_params: Option<PlayParams>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SearchResults {
    #[serde(default)]
    pub songs: Option<Page<SongAttributes>>,
    #[serde(default)]
    pub albums: Option<Page<AlbumAttributes>>,
    #[serde(default)]
    pub artists: Option<Page<ArtistAttributes>>,
    #[serde(default)]
    pub playlists: Option<Page<PlaylistAttributes>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(crate) struct SearchEnvelope {
    #[serde(default)]
    pub results: SearchResults,
}

pub type Song = Resource<SongAttributes>;
pub type Album = Resource<AlbumAttributes>;
pub type Artist = Resource<ArtistAttributes>;
pub type Playlist = Resource<PlaylistAttributes>;

impl Song {
    pub fn name(&self) -> &str {
        self.attributes
            .as_ref()
            .map(|a| a.name.as_str())
            .unwrap_or("")
    }

    /// The catalog id: from `playParams.catalogId` for library songs, or the
    /// id itself for catalog songs.
    pub fn catalog_id(&self) -> Option<String> {
        if !self.kind.starts_with("library-") {
            return Some(self.id.clone());
        }
        let attrs = self.attributes.as_ref()?;
        attrs
            .play_params
            .as_ref()
            .and_then(|p| p.catalog_id.clone())
            .or_else(|| self.catalog_relationship().map(|c| c.id.clone()))
    }

    /// Catalog attributes (ISRC, audio traits, previews) for a library song
    /// fetched with `include=catalog`, merged over the library attributes.
    pub fn catalog_attributes(&self) -> Option<SongAttributes> {
        let rel = self.catalog_relationship()?;
        serde_json::from_value(rel.attributes.clone()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_library_song_page_with_catalog_include() {
        let json = r#"{
          "next": "/v1/me/library/songs?offset=100",
          "meta": {"total": 1234},
          "data": [{
            "id": "i.abc123",
            "type": "library-songs",
            "href": "/v1/me/library/songs/i.abc123",
            "attributes": {
              "name": "Song A", "artistName": "Artist", "albumName": "Album",
              "durationInMillis": 201000, "trackNumber": 3, "discNumber": 1,
              "genreNames": ["Pop"], "dateAdded": "2024-01-02T03:04:05Z",
              "artwork": {"url": "https://x/{w}x{h}bb.jpg", "width": 1000, "height": 1000},
              "playParams": {"id": "i.abc123", "kind": "song", "isLibrary": true, "catalogId": "1440000001"},
              "hasLyrics": true
            },
            "relationships": {"catalog": {"href": "/x", "data": [{
              "id": "1440000001", "type": "songs",
              "attributes": {"name": "Song A", "artistName": "Artist", "isrc": "USABC1234567",
                "audioTraits": ["lossless", "lossy-stereo"],
                "previews": [{"url": "https://audio/preview.m4a"}]}
            }]}}
          }]
        }"#;
        let page: Page<SongAttributes> = serde_json::from_str(json).unwrap();
        assert_eq!(page.meta.unwrap().total, Some(1234));
        let song = &page.data[0];
        assert_eq!(song.name(), "Song A");
        assert_eq!(song.catalog_id().as_deref(), Some("1440000001"));
        let cat = song.catalog_attributes().unwrap();
        assert_eq!(cat.isrc.as_deref(), Some("USABC1234567"));
        assert!(cat.audio_traits.iter().any(|t| t == "lossless"));
        let art = song.attributes.as_ref().unwrap().artwork.as_ref().unwrap();
        assert_eq!(art.url_for(300, 300), "https://x/300x300bb.jpg");
    }

    #[test]
    fn decodes_search_envelope() {
        let json = r#"{"results":{"songs":{"href":"/x","data":[{"id":"1","type":"songs","attributes":{"name":"N","artistName":"A"}}]},
                      "albums":{"data":[{"id":"2","type":"albums","attributes":{"name":"Al","artistName":"A","trackCount":10}}]}}}"#;
        let env: SearchEnvelope = serde_json::from_str(json).unwrap();
        assert_eq!(env.results.songs.unwrap().data[0].id, "1");
        assert_eq!(
            env.results.albums.unwrap().data[0]
                .attributes
                .as_ref()
                .unwrap()
                .track_count,
            Some(10)
        );
        assert!(env.results.artists.is_none());
    }

    #[test]
    fn tolerates_resources_without_attributes() {
        let json = r#"{"data":[{"id":"p.1","type":"library-playlists"}]}"#;
        let page: Page<PlaylistAttributes> = serde_json::from_str(json).unwrap();
        assert!(page.data[0].attributes.is_none());
    }
}
