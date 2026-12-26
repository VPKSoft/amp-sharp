//! Importing the data of the .NET version. The old data is only read.

use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
};

use amp_core::{queue::Queue, AlbumTrackId};
use serde::Serialize;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteRow},
    ConnectOptions, Connection, Row, SqliteConnection,
};

use crate::{
    backup::extract,
    blocking,
    files::{check_files, relink_wma, WmaReport},
    library::{save_queue, QueueKind},
    old_settings::{self, ImportedSettings},
    Error, Library, Result,
};

const DATABASE: &str = "amp_ef_core.sqlite";
const SETTINGS: &str = "settings.json";

/// The newest database versions of the .NET version.
const DATABASE_VERSION: i64 = 4;
const SOFTWARE_VERSION: i64 = 1;

/// The number of rows in the old data and how many of them were imported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    pub source: usize,
    pub imported: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub albums: Count,
    pub tracks: Count,
    pub album_tracks: Count,
    pub images: Count,
    pub queue: Count,
    pub alternate_queue: Count,
    pub stash: Count,
    pub saved_queues: Count,
    pub saved_queue_tracks: Count,
    /// Files that were in the old library more than once. Their information was combined.
    pub merged: Vec<String>,
    /// Files that don't exist now.
    pub missing: Vec<String>,
    pub wma: WmaReport,
}

/// Where the .NET version keeps its data. The folder may not exist.
pub fn default_folder() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
    } else {
        match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            Some(folder) => PathBuf::from(folder),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
        }
    };
    Some(base.join("VPKSoft").join("amp"))
}

/// True if the folder has data that can be imported.
pub fn has_old_data(folder: &Path) -> bool {
    folder.join(DATABASE).is_file()
}

/// Imports the data from the folder or the backup file of the .NET version into an empty library.
/// If anything fails, the library stays empty.
///
/// The settings are `None` if there are none or they can't be read.
pub async fn import(
    library: &Library,
    source: &Path,
) -> Result<(ImportReport, Option<ImportedSettings>)> {
    let temporary = tempfile::tempdir().map_err(|e| Error::File(std::env::temp_dir(), e))?;
    let folder = if source.is_file() {
        let (source, target) = (source.to_path_buf(), temporary.path().join("backup"));
        blocking(move || {
            std::fs::create_dir(&target).map_err(crate::file_error(&target))?;
            let backup = File::open(&source).map_err(crate::file_error(&source))?;
            extract(backup, &[DATABASE, SETTINGS], &target)?;
            Ok::<_, Error>(target)
        })
        .await?
    } else {
        source.to_path_buf()
    };
    if !has_old_data(&folder) {
        return Err(Error::NoOldData(source.to_path_buf()));
    }

    // A copy made by SQLite is consistent even if the old version is running.
    let copy = temporary.path().join("copy.sqlite");
    let mut original = SqliteConnectOptions::new()
        .filename(folder.join(DATABASE))
        .read_only(true)
        .connect()
        .await?;
    let copied = sqlx::query("VACUUM INTO ?")
        .bind(copy.to_string_lossy().into_owned())
        .execute(&mut original)
        .await;
    original.close().await?;
    copied?;

    let mut old = SqliteConnectOptions::new()
        .filename(&copy)
        .read_only(true)
        .connect()
        .await?;
    let report = import_database(library, &mut old).await;
    // Windows can't delete the temporary folder while the file is open.
    old.close().await?;
    let report = report?;

    let settings = std::fs::read_to_string(folder.join(SETTINGS)).ok();
    let settings = settings.and_then(|json| old_settings::parse(&json).ok());
    Ok((report, settings))
}

async fn import_database(library: &Library, old: &mut SqliteConnection) -> Result<ImportReport> {
    check_version(old).await?;
    let mut transaction = library.pool().begin().await?;
    let new = &mut *transaction;
    let rows: i64 =
        sqlx::query_scalar("SELECT (SELECT count(*) FROM album) + (SELECT count(*) FROM track)")
            .fetch_one(&mut *new)
            .await?;
    if rows > 0 {
        return Err(Error::NotEmpty);
    }

    let mut report = ImportReport::default();
    import_albums(old, new, &mut report).await?;
    let tracks = import_tracks(old, new, &mut report).await?;
    let album_tracks = import_album_tracks(old, new, &tracks, &mut report).await?;
    import_stash(old, new, &tracks, &album_tracks, &mut report).await?;
    import_saved_queues(old, new, &tracks, &mut report).await?;
    report.wma = relink_wma(new).await?;
    report.missing = check_files(new).await?;
    transaction.commit().await?;
    Ok(report)
}

async fn check_version(old: &mut SqliteConnection) -> Result<()> {
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_master
         WHERE type = 'table' AND name IN ('VersionInfo', 'SoftwareMigrationVersion')",
    )
    .fetch_one(&mut *old)
    .await?;
    if tables < 2 {
        return Err(Error::OldVersion);
    }
    let (database, software): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT (SELECT max(Version) FROM VersionInfo), (SELECT max(Version) FROM SoftwareMigrationVersion)",
    )
    .fetch_one(old)
    .await?;
    if database < Some(DATABASE_VERSION) || software < Some(SOFTWARE_VERSION) {
        return Err(Error::OldVersion);
    }
    Ok(())
}

async fn import_albums(
    old: &mut SqliteConnection,
    new: &mut SqliteConnection,
    report: &mut ImportReport,
) -> Result<()> {
    let rows = sqlx::query(
        "SELECT Id, AlbumName, replace(substr(CreatedAtUtc, 1, 19), 'T', ' ') FROM Album ORDER BY Id",
    )
    .fetch_all(old)
    .await?;
    report.albums.source = rows.len();
    for row in rows {
        sqlx::query("INSERT INTO album (id, name, created_at) VALUES (?, ?, ?)")
            .bind(row.try_get::<i64, _>(0)?)
            .bind(row.try_get::<String, _>(1)?)
            .bind(row.try_get::<String, _>(2)?)
            .execute(&mut *new)
            .await?;
        report.albums.imported += 1;
    }
    Ok(())
}

struct OldTrack {
    id: i64,
    path: String,
    /// Artist, album, title, track number, year, lyrics, tags and the name given by the user.
    texts: [Option<String>; 8],
    rating: Option<i64>,
    /// Played by the user, played by randomization and skipped early.
    counts: [i64; 3],
    volume: f64,
    file_size: Option<i64>,
    tags_read: bool,
    created_at: String,
    modified_at: Option<String>,
    image: Option<Vec<u8>>,
}

impl OldTrack {
    fn read(row: &SqliteRow) -> Result<Self> {
        let mut texts = <[Option<String>; 8]>::default();
        for (index, text) in texts.iter_mut().enumerate() {
            *text = row.try_get(format!("text{index}").as_str())?;
        }
        let path: PathBuf = [row.try_get::<String, _>("folder")?, row.try_get("file")?]
            .iter()
            .collect();
        Ok(Self {
            id: row.try_get("Id")?,
            path: path.to_string_lossy().into_owned(),
            texts,
            rating: row.try_get("rating")?,
            counts: [
                row.try_get("by_user")?,
                row.try_get("by_randomize")?,
                row.try_get("skipped")?,
            ],
            volume: row.try_get("volume")?,
            file_size: row.try_get("file_size")?,
            tags_read: row.try_get("tags_read")?,
            created_at: row.try_get("created")?,
            modified_at: row.try_get("modified")?,
            image: row.try_get("image")?,
        })
    }

    /// Adds the information of another track with the same file.
    fn merge(&mut self, other: Self) {
        for (text, other) in self.texts.iter_mut().zip(other.texts) {
            *text = text.take().or(other);
        }
        // The newer rating wins.
        self.rating = other.rating.or(self.rating);
        for (count, other) in self.counts.iter_mut().zip(other.counts) {
            *count += other;
        }
        if other.volume != 1.0 {
            self.volume = other.volume;
        }
        self.file_size = self.file_size.or(other.file_size);
        self.tags_read |= other.tags_read;
        self.image = self.image.take().or(other.image);
    }
}

/// Returns the new id for each old id.
async fn import_tracks(
    old: &mut SqliteConnection,
    new: &mut SqliteConnection,
    report: &mut ImportReport,
) -> Result<HashMap<i64, i64>> {
    // 500 is the default rating of the old version, so it isn't a rating unless the user gave it.
    let rows = sqlx::query(
        "SELECT Id, FilePath AS folder, coalesce(FileName, '') AS file,
             nullif(Artist, '') AS text0, nullif(Album, '') AS text1, nullif(Title, '') AS text2,
             nullif(Track, '') AS text3, nullif(Year, '') AS text4, nullif(Lyrics, '') AS text5,
             nullif(TagFindString, '') AS text6, nullif(trim(OverrideName), '') AS text7,
             CASE WHEN RatingSpecified OR Rating <> 500 THEN min(max(Rating, 0), 1000) END AS rating,
             max(coalesce(PlayedByUser, 0), 0) AS by_user,
             max(coalesce(PlayedByRandomize, 0), 0) AS by_randomize,
             max(coalesce(SkippedEarlyCount, 0), 0) AS skipped,
             CAST(max(PlaybackVolume, 0) AS REAL) AS volume,
             FileSizeBytes AS file_size, coalesce(TagRead, 0) <> 0 AS tags_read,
             replace(substr(CreatedAtUtc, 1, 19), 'T', ' ') AS created,
             replace(substr(ModifiedAtUtc, 1, 19), 'T', ' ') AS modified,
             CASE WHEN length(TrackImageData) > 0 THEN TrackImageData END AS image
         FROM AudioTrack ORDER BY Id",
    )
    .fetch_all(old)
    .await?;
    report.tracks.source = rows.len();

    let mut ids = HashMap::new();
    let mut tracks: Vec<OldTrack> = Vec::new();
    let mut by_path: HashMap<String, usize> = HashMap::new();
    for row in &rows {
        let track = OldTrack::read(row)?;
        report.images.source += usize::from(track.image.is_some());
        if row.try_get::<&str, _>("file")?.is_empty() {
            continue;
        }
        if let Some(index) = by_path.get(&track.path) {
            let first = &mut tracks[*index];
            ids.insert(track.id, first.id);
            report.merged.push(track.path.clone());
            first.merge(track);
        } else {
            ids.insert(track.id, track.id);
            by_path.insert(track.path.clone(), tracks.len());
            tracks.push(track);
        }
    }

    for track in tracks {
        let mut query = sqlx::query(
            "INSERT INTO track (id, path, artist, album, title, track_number, year, lyrics, tags,
                 custom_name, rating, played_by_user, played_by_randomize, skipped_early, volume,
                 file_size, tags_read, created_at, modified_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(track.id)
        .bind(track.path);
        for text in track.texts {
            query = query.bind(text);
        }
        query = query.bind(track.rating);
        for count in track.counts {
            query = query.bind(count);
        }
        query
            .bind(track.volume)
            .bind(track.file_size)
            .bind(track.tags_read)
            .bind(track.created_at)
            .bind(track.modified_at)
            .execute(&mut *new)
            .await?;
        report.tracks.imported += 1;
        if let Some(image) = track.image {
            sqlx::query("INSERT INTO track_image (track_id, data) VALUES (?, ?)")
                .bind(track.id)
                .bind(image)
                .execute(&mut *new)
                .await?;
            report.images.imported += 1;
        }
    }
    Ok(ids)
}

/// Imports the tracks of the albums and both queues. Returns the id for each album and track.
async fn import_album_tracks(
    old: &mut SqliteConnection,
    new: &mut SqliteConnection,
    tracks: &HashMap<i64, i64>,
    report: &mut ImportReport,
) -> Result<HashMap<(i64, i64), i64>> {
    let rows: Vec<(i64, i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT Id, AlbumId, AudioTrackId, QueueIndex, QueueIndexAlternate FROM AlbumTrack ORDER BY Id",
    )
    .fetch_all(old)
    .await?;
    report.album_tracks.source = rows.len();

    let mut ids = HashMap::new();
    let mut queue = QueueImport::default();
    let mut alternate = QueueImport::default();
    for (id, album, track, position, alternate_position) in rows {
        report.queue.source += usize::from(position > 0);
        report.alternate_queue.source += usize::from(alternate_position > 0);
        let Some(track) = tracks.get(&track) else {
            continue;
        };
        // The same file can be in the album twice only if its tracks were merged.
        let id = match ids.get(&(album, *track)) {
            Some(id) => *id,
            None => {
                sqlx::query("INSERT INTO album_track (id, album_id, track_id) VALUES (?, ?, ?)")
                    .bind(id)
                    .bind(album)
                    .bind(track)
                    .execute(&mut *new)
                    .await?;
                report.album_tracks.imported += 1;
                ids.insert((album, *track), id);
                id
            }
        };
        queue.add(album, id, position);
        alternate.add(album, id, alternate_position);
    }
    report.queue.imported = queue.save(new, QueueKind::Main).await?;
    report.alternate_queue.imported = alternate.save(new, QueueKind::Alternate).await?;
    Ok(ids)
}

async fn import_stash(
    old: &mut SqliteConnection,
    new: &mut SqliteConnection,
    tracks: &HashMap<i64, i64>,
    album_tracks: &HashMap<(i64, i64), i64>,
    report: &mut ImportReport,
) -> Result<()> {
    let rows: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT AlbumId, AudioTrackId, QueueIndex FROM QueueStash")
            .fetch_all(old)
            .await?;
    report.stash.source = rows.len();
    let mut stash = QueueImport::default();
    for (album, track, position) in rows {
        // Tracks that are no longer in the album can't be played from its queue.
        let id = tracks
            .get(&track)
            .and_then(|track| album_tracks.get(&(album, *track)));
        if let Some(id) = id {
            stash.add(album, *id, position);
        }
    }
    report.stash.imported = stash.save(new, QueueKind::Stash).await?;
    Ok(())
}

/// Queue positions by album.
#[derive(Default)]
struct QueueImport(HashMap<i64, Vec<(AlbumTrackId, i64)>>);

impl QueueImport {
    fn add(&mut self, album: i64, id: i64, position: i64) {
        self.0
            .entry(album)
            .or_default()
            .push((AlbumTrackId(id), position));
    }

    /// Returns the number of the queued tracks.
    async fn save(self, new: &mut SqliteConnection, kind: QueueKind) -> Result<usize> {
        let mut count = 0;
        for (album, positions) in self.0 {
            let queue = Queue::from_positions(positions);
            count += queue.len();
            save_queue(new, album, kind, &queue).await?;
        }
        Ok(count)
    }
}

async fn import_saved_queues(
    old: &mut SqliteConnection,
    new: &mut SqliteConnection,
    tracks: &HashMap<i64, i64>,
    report: &mut ImportReport,
) -> Result<()> {
    let queues: Vec<(i64, i64, String, String)> = sqlx::query_as(
        "SELECT Id, AlbumId, SnapshotName, replace(substr(SnapshotDate, 1, 19), 'T', ' ')
         FROM QueueSnapshot ORDER BY Id",
    )
    .fetch_all(&mut *old)
    .await?;
    report.saved_queues.source = queues.len();
    for (id, album, name, created_at) in queues {
        sqlx::query("INSERT INTO saved_queue (id, album_id, name, created_at) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(album)
            .bind(name)
            .bind(created_at)
            .execute(&mut *new)
            .await?;
        report.saved_queues.imported += 1;
    }

    let items: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT QueueSnapshotId, AudioTrackId FROM QueueTrack ORDER BY QueueSnapshotId, QueueIndex, Id",
    )
    .fetch_all(old)
    .await?;
    report.saved_queue_tracks.source = items.len();
    let mut positions: HashMap<i64, i64> = HashMap::new();
    for (queue, track) in items {
        let Some(track) = tracks.get(&track) else {
            continue;
        };
        let position = positions.entry(queue).or_insert(1);
        let added = sqlx::query(
            "INSERT INTO saved_queue_item (saved_queue_id, position, track_id) VALUES (?, ?, ?)
             ON CONFLICT (saved_queue_id, track_id) DO NOTHING",
        )
        .bind(queue)
        .bind(*position)
        .bind(track)
        .execute(&mut *new)
        .await?
        .rows_affected();
        if added > 0 {
            *position += 1;
            report.saved_queue_tracks.imported += 1;
        }
    }
    Ok(())
}
