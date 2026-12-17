CREATE TABLE IF NOT EXISTS songs (
    id             TEXT PRIMARY KEY,
    catalog_id     TEXT,
    name           TEXT NOT NULL,
    artist         TEXT NOT NULL,
    album          TEXT NOT NULL,
    duration_ms    INTEGER,
    track_number   INTEGER,
    disc_number    INTEGER,
    genre          TEXT,
    release_date   TEXT,
    date_added     TEXT,
    artwork_url    TEXT,
    isrc           TEXT,
    audio_traits   TEXT NOT NULL DEFAULT '',
    preview_url    TEXT,
    content_rating TEXT,
    json           TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS songs_album ON songs (album);
CREATE INDEX IF NOT EXISTS songs_artist ON songs (artist);
CREATE INDEX IF NOT EXISTS songs_catalog ON songs (catalog_id);

CREATE TABLE IF NOT EXISTS albums (
    id           TEXT PRIMARY KEY,
    catalog_id   TEXT,
    name         TEXT NOT NULL,
    artist       TEXT NOT NULL,
    track_count  INTEGER,
    release_date TEXT,
    date_added   TEXT,
    genre        TEXT,
    artwork_url  TEXT,
    json         TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS artists (
    id   TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS playlists (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    description    TEXT,
    can_edit       INTEGER NOT NULL DEFAULT 0,
    date_added     TEXT,
    last_modified  TEXT,
    artwork_url    TEXT,
    catalog_id     TEXT,
    -- `last_modified` at the time the track list below was fetched
    tracks_version TEXT,
    json           TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    playlist_id TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE ON UPDATE CASCADE,
    position    INTEGER NOT NULL,
    json        TEXT NOT NULL,
    PRIMARY KEY (playlist_id, position)
);

CREATE TABLE IF NOT EXISTS ratings (
    id    TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);

-- Changes made in rmhusic that still have to be sent to Apple.
CREATE TABLE IF NOT EXISTS outbox (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    op         TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    attempts   INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    failed     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS local_files (
    path  TEXT PRIMARY KEY,
    mtime INTEGER NOT NULL,
    json  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS local_matches (
    song_id TEXT PRIMARY KEY,
    path    TEXT NOT NULL REFERENCES local_files (path) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
