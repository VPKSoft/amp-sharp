-- Times are UTC in the form 2026-12-31 23:59:59.

CREATE TABLE album (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
) STRICT;

CREATE TABLE track (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE CHECK (path <> ''),
    -- ok, missing: the file wasn't found, unsupported: the format can't be played
    state TEXT NOT NULL DEFAULT 'ok' CHECK (state IN ('ok', 'missing', 'unsupported')),
    artist TEXT,
    album TEXT,
    title TEXT,
    track_number TEXT,
    year TEXT,
    lyrics TEXT,
    -- The other tags for searching, a "name: value" pair on each line.
    tags TEXT,
    tags_read INTEGER NOT NULL DEFAULT 0 CHECK (tags_read IN (0, 1)),
    custom_name TEXT,
    -- NULL when the user hasn't rated the track.
    rating INTEGER CHECK (rating BETWEEN 0 AND 1000),
    played_by_user INTEGER NOT NULL DEFAULT 0 CHECK (played_by_user >= 0),
    played_by_randomize INTEGER NOT NULL DEFAULT 0 CHECK (played_by_randomize >= 0),
    skipped_early INTEGER NOT NULL DEFAULT 0 CHECK (skipped_early >= 0),
    volume REAL NOT NULL DEFAULT 1 CHECK (volume >= 0),
    file_size INTEGER,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT
) STRICT;

-- The last played tracks, which the random selection avoids. The highest id is the newest one.
CREATE TABLE played_track (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id INTEGER NOT NULL UNIQUE REFERENCES track (id) ON DELETE CASCADE
) STRICT;

-- In its own table, so that reading the tracks stays fast.
CREATE TABLE track_image (
    track_id INTEGER PRIMARY KEY REFERENCES track (id) ON DELETE CASCADE,
    data BLOB NOT NULL
) STRICT;

CREATE TABLE album_track (
    id INTEGER PRIMARY KEY,
    album_id INTEGER NOT NULL REFERENCES album (id) ON DELETE CASCADE,
    track_id INTEGER NOT NULL REFERENCES track (id) ON DELETE CASCADE,
    UNIQUE (album_id, track_id),
    -- For the foreign key of queue_item.
    UNIQUE (id, album_id)
) STRICT;

CREATE INDEX album_track_track ON album_track (track_id);

-- The queue, the alternate queue and the stashed queue of each album.
CREATE TABLE queue_item (
    album_id INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('main', 'alternate', 'stash')),
    position INTEGER NOT NULL CHECK (position > 0),
    album_track_id INTEGER NOT NULL,
    PRIMARY KEY (album_id, kind, position),
    UNIQUE (album_track_id, kind),
    FOREIGN KEY (album_track_id, album_id) REFERENCES album_track (id, album_id) ON DELETE CASCADE
) STRICT;

CREATE TABLE saved_queue (
    id INTEGER PRIMARY KEY,
    album_id INTEGER NOT NULL REFERENCES album (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
) STRICT;

CREATE INDEX saved_queue_album ON saved_queue (album_id);

-- These have the track instead of the album track, so a saved queue isn't lost when a track is
-- removed from the album and added again.
CREATE TABLE saved_queue_item (
    saved_queue_id INTEGER NOT NULL REFERENCES saved_queue (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position > 0),
    track_id INTEGER NOT NULL REFERENCES track (id) ON DELETE CASCADE,
    PRIMARY KEY (saved_queue_id, position),
    UNIQUE (saved_queue_id, track_id)
) STRICT;

CREATE INDEX saved_queue_item_track ON saved_queue_item (track_id);
