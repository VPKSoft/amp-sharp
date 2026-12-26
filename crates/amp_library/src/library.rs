//! Reading and changing the database.

use std::path::Path;

use amp_core::{
    memory::Memory, queue::Queue, search::Searchable, selection::Candidate, AlbumTrackId, TrackId,
};
use jiff::civil::Date;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    Row, SqliteConnection, SqlitePool,
};

use crate::{blocking, files::FileState, Result};

#[derive(Debug, Clone)]
pub struct Library {
    pool: SqlitePool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
}

/// A track of an album for the track list. Images and lyrics are read separately.
#[derive(Debug, Clone, PartialEq)]
pub struct AlbumTrack {
    pub id: AlbumTrackId,
    pub track_id: TrackId,
    pub path: String,
    pub state: FileState,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track_number: Option<String>,
    pub year: Option<String>,
    pub custom_name: Option<String>,
    pub rating: Option<u32>,
    pub played_by_user: u32,
    pub played_by_randomize: u32,
    pub skipped_early: u32,
    pub volume: f64,
}

impl AlbumTrack {
    /// The information for choosing the next track.
    pub fn candidate(&self) -> Candidate {
        Candidate {
            id: self.id,
            track_id: self.track_id,
            rating: self.rating,
            // A skipped track was counted as played when it started.
            finished: (self.played_by_user.saturating_add(self.played_by_randomize))
                .saturating_sub(self.skipped_early),
            skipped: self.skipped_early,
            playable: self.state == FileState::Ok,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    Main,
    Alternate,
    /// The queue that was put aside.
    Stash,
}

impl QueueKind {
    fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Alternate => "alternate",
            Self::Stash => "stash",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedQueue {
    pub id: i64,
    pub name: String,
    pub created_at: String,
    pub track_count: i64,
}

/// A track of a saved queue.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedQueueItem {
    pub track_id: TrackId,
    pub path: String,
    pub state: FileState,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track_number: Option<String>,
    pub year: Option<String>,
    pub custom_name: Option<String>,
    /// Only the tracks that are in the album can be played.
    pub in_album: bool,
}

/// The day when the file was created, in local time.
fn created_date(path: &Path) -> Option<Date> {
    let metadata = path.metadata().ok()?;
    // Some file systems don't have the time of creation.
    let created = metadata.created().or_else(|_| metadata.modified()).ok()?;
    Some(jiff::ZonedDateTime::try_from(created).ok()?.date())
}

impl Library {
    /// Opens the database, creates it if it doesn't exist, and updates it to the current version.
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        if let Err(error) = sqlx::migrate!().run(&pool).await {
            pool.close().await;
            return Err(error.into());
        }
        Ok(Self { pool })
    }

    /// Closes the database. Its file can be replaced after this.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    pub fn is_closed(&self) -> bool {
        self.pool.is_closed()
    }

    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Writes a consistent copy of the database, also when it is in use.
    pub async fn copy_to(&self, path: &Path) -> Result<()> {
        sqlx::query("VACUUM INTO ?")
            .bind(path.to_string_lossy().into_owned())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // Albums

    pub async fn albums(&self) -> Result<Vec<Album>> {
        let rows = sqlx::query(
            "SELECT id, name, (SELECT count(*) FROM album_track WHERE album_id = album.id)
             FROM album ORDER BY name, id",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(Album {
                    id: row.try_get(0)?,
                    name: row.try_get(1)?,
                    track_count: row.try_get(2)?,
                })
            })
            .collect()
    }

    pub async fn create_album(&self, name: &str) -> Result<i64> {
        let result = sqlx::query("INSERT INTO album (name) VALUES (?)")
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(result.last_insert_rowid())
    }

    pub async fn rename_album(&self, id: i64, name: &str) -> Result<()> {
        sqlx::query("UPDATE album SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Deletes the album with its queues. The tracks stay in the library.
    pub async fn delete_album(&self, id: i64) -> Result<()> {
        sqlx::query("DELETE FROM album WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // Tracks

    pub async fn album_tracks(&self, album_id: i64) -> Result<Vec<AlbumTrack>> {
        let rows = sqlx::query(
            "SELECT album_track.id AS id, track_id, path, state, artist, album, title,
                 track_number, year, custom_name, rating, played_by_user, played_by_randomize,
                 skipped_early, volume
             FROM album_track JOIN track ON track.id = track_id
             WHERE album_id = ? ORDER BY path",
        )
        .bind(album_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(AlbumTrack {
                    id: AlbumTrackId(row.try_get("id")?),
                    track_id: TrackId(row.try_get("track_id")?),
                    path: row.try_get("path")?,
                    state: FileState::from_name(row.try_get("state")?),
                    artist: row.try_get("artist")?,
                    album: row.try_get("album")?,
                    title: row.try_get("title")?,
                    track_number: row.try_get("track_number")?,
                    year: row.try_get("year")?,
                    custom_name: row.try_get("custom_name")?,
                    rating: row.try_get("rating")?,
                    played_by_user: row.try_get("played_by_user")?,
                    played_by_randomize: row.try_get("played_by_randomize")?,
                    skipped_early: row.try_get("skipped_early")?,
                    volume: row.try_get("volume")?,
                })
            })
            .collect()
    }

    /// Adds files to the library and to the album. Files that already are there are left as they
    /// are. Returns the number of tracks added to the album.
    pub async fn add_files(&self, album_id: i64, paths: &[String]) -> Result<u64> {
        let mut transaction = self.pool.begin().await?;
        let mut added = 0;
        for path in paths {
            sqlx::query("INSERT INTO track (path, state) VALUES (?, ?) ON CONFLICT DO NOTHING")
                .bind(path)
                .bind(FileState::check(Path::new(path)).name())
                .execute(&mut *transaction)
                .await?;
            let result = sqlx::query(
                "INSERT INTO album_track (album_id, track_id) SELECT ?, id FROM track WHERE path = ?
                 ON CONFLICT DO NOTHING",
            )
            .bind(album_id)
            .bind(path)
            .execute(&mut *transaction)
            .await?;
            added += result.rows_affected();
        }
        transaction.commit().await?;
        Ok(added)
    }

    /// Removes tracks from their album. They stay in the library with their rating and counters.
    pub async fn remove_from_album(&self, ids: &[AlbumTrackId]) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        for id in ids {
            sqlx::query("DELETE FROM album_track WHERE id = ?")
                .bind(id.0)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// The information that the search covers for each track of the album.
    pub async fn searchable_tracks(
        &self,
        album_id: i64,
    ) -> Result<Vec<(AlbumTrackId, Searchable)>> {
        let rows = sqlx::query(
            "SELECT album_track.id AS id, path, artist, album, title, track_number, custom_name,
                 lyrics, year, tags
             FROM album_track JOIN track ON track.id = track_id WHERE album_id = ?",
        )
        .bind(album_id)
        .fetch_all(&self.pool)
        .await?;
        // The dates are read from the files.
        blocking(move || {
            rows.iter()
                .map(|row| {
                    let mut fields = [None; 7];
                    for (index, field) in fields.iter_mut().enumerate() {
                        *field = row.try_get::<Option<&str>, _>(index + 1)?;
                    }
                    let track = Searchable::new(
                        fields,
                        row.try_get("year")?,
                        row.try_get("tags")?,
                        created_date(Path::new(row.try_get::<&str, _>("path")?)),
                    );
                    Ok((AlbumTrackId(row.try_get("id")?), track))
                })
                .collect()
        })
        .await
    }

    /// Sets the rating of the tracks, 0 to 1000, or `None` to remove it.
    pub async fn set_rating(&self, ids: &[TrackId], rating: Option<u32>) -> Result<()> {
        let rating = rating.map(|rating| rating.min(1000));
        let mut transaction = self.pool.begin().await?;
        for id in ids {
            sqlx::query("UPDATE track SET rating = ?, modified_at = datetime('now') WHERE id = ?")
                .bind(rating)
                .bind(id.0)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Sets the volume of the tracks, where 1 is the original one.
    pub async fn set_volume(&self, ids: &[TrackId], volume: f64) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        for id in ids {
            sqlx::query("UPDATE track SET volume = ?, modified_at = datetime('now') WHERE id = ?")
                .bind(volume.max(0.0))
                .bind(id.0)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Gives the track a name of its own, or removes it.
    pub async fn rename_track(&self, id: TrackId, name: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE track SET custom_name = ?, modified_at = datetime('now') WHERE id = ?")
            .bind(name.map(str::trim).filter(|name| !name.is_empty()))
            .bind(id.0)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn count_played_by_user(&self, id: TrackId) -> Result<()> {
        self.count(
            "UPDATE track SET played_by_user = played_by_user + 1 WHERE id = ?",
            id,
        )
        .await
    }

    pub async fn count_played_by_randomize(&self, id: TrackId) -> Result<()> {
        self.count(
            "UPDATE track SET played_by_randomize = played_by_randomize + 1 WHERE id = ?",
            id,
        )
        .await
    }

    pub async fn count_skipped_early(&self, id: TrackId) -> Result<()> {
        self.count(
            "UPDATE track SET skipped_early = skipped_early + 1 WHERE id = ?",
            id,
        )
        .await
    }

    async fn count(&self, query: &'static str, id: TrackId) -> Result<()> {
        sqlx::query(query).bind(id.0).execute(&self.pool).await?;
        Ok(())
    }

    /// The last played tracks of all albums.
    pub async fn memory(&self) -> Result<Memory> {
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT track_id FROM played_track ORDER BY id DESC")
                .fetch_all(&self.pool)
                .await?;
        Ok(Memory::new(ids.into_iter().map(TrackId)))
    }

    /// Saves that the track was played, so that it is avoided also after a restart.
    pub async fn remember(&self, id: TrackId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query("REPLACE INTO played_track (track_id) VALUES (?)")
            .bind(id.0)
            .execute(&mut *transaction)
            .await?;
        sqlx::query(
            "DELETE FROM played_track
             WHERE id NOT IN (SELECT id FROM played_track ORDER BY id DESC LIMIT ?)",
        )
        .bind(Memory::CAPACITY as i64)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn image(&self, id: TrackId) -> Result<Option<Vec<u8>>> {
        Ok(
            sqlx::query_scalar("SELECT data FROM track_image WHERE track_id = ?")
                .bind(id.0)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    // Queues

    pub async fn queue(&self, album_id: i64, kind: QueueKind) -> Result<Queue> {
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT album_track_id, position FROM queue_item WHERE album_id = ? AND kind = ?",
        )
        .bind(album_id)
        .bind(kind.name())
        .fetch_all(&self.pool)
        .await?;
        Ok(Queue::from_positions(
            rows.into_iter().map(|(id, p)| (AlbumTrackId(id), p)),
        ))
    }

    /// Saves the given queues of the album. Either all of them are saved or none.
    pub async fn save_queues(&self, album_id: i64, queues: &[(QueueKind, &Queue)]) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        for (kind, queue) in queues {
            save_queue(&mut transaction, album_id, *kind, queue).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn saved_queues(&self, album_id: i64) -> Result<Vec<SavedQueue>> {
        let rows = sqlx::query(
            "SELECT id, name, created_at,
                 (SELECT count(*) FROM saved_queue_item WHERE saved_queue_id = saved_queue.id)
             FROM saved_queue WHERE album_id = ? ORDER BY created_at, id",
        )
        .bind(album_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SavedQueue {
                    id: row.try_get(0)?,
                    name: row.try_get(1)?,
                    created_at: row.try_get(2)?,
                    track_count: row.try_get(3)?,
                })
            })
            .collect()
    }

    /// Saves the queue with a name to use it again later.
    pub async fn create_saved_queue(
        &self,
        album_id: i64,
        name: &str,
        queue: &Queue,
    ) -> Result<i64> {
        let mut transaction = self.pool.begin().await?;
        let id = sqlx::query("INSERT INTO saved_queue (album_id, name) VALUES (?, ?)")
            .bind(album_id)
            .bind(name)
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        for (track, position) in queue.positions() {
            sqlx::query(
                "INSERT INTO saved_queue_item (saved_queue_id, position, track_id)
                 SELECT ?, ?, track_id FROM album_track WHERE id = ? AND album_id = ?",
            )
            .bind(id)
            .bind(position)
            .bind(track.0)
            .bind(album_id)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(id)
    }

    /// The tracks of a saved queue in order. Those no longer in the album are left out.
    pub async fn saved_queue_tracks(&self, id: i64) -> Result<Vec<AlbumTrackId>> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT album_track.id FROM saved_queue_item
             JOIN saved_queue ON saved_queue.id = saved_queue_id
             JOIN album_track ON album_track.track_id = saved_queue_item.track_id
                 AND album_track.album_id = saved_queue.album_id
             WHERE saved_queue_id = ? ORDER BY position",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().map(AlbumTrackId).collect())
    }

    /// All tracks of a saved queue in order, also those no longer in the album.
    pub async fn saved_queue_items(&self, id: i64) -> Result<Vec<SavedQueueItem>> {
        let rows = sqlx::query(
            "SELECT track_id, path, state, artist, album, title, track_number, year, custom_name,
                 EXISTS (SELECT 1 FROM album_track JOIN saved_queue USING (album_id)
                     WHERE saved_queue.id = saved_queue_id
                     AND album_track.track_id = saved_queue_item.track_id) AS in_album
             FROM saved_queue_item JOIN track ON track.id = track_id
             WHERE saved_queue_id = ? ORDER BY position",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SavedQueueItem {
                    track_id: TrackId(row.try_get("track_id")?),
                    path: row.try_get("path")?,
                    state: FileState::from_name(row.try_get("state")?),
                    artist: row.try_get("artist")?,
                    album: row.try_get("album")?,
                    title: row.try_get("title")?,
                    track_number: row.try_get("track_number")?,
                    year: row.try_get("year")?,
                    custom_name: row.try_get("custom_name")?,
                    in_album: row.try_get("in_album")?,
                })
            })
            .collect()
    }

    pub async fn rename_saved_queue(&self, id: i64, name: &str) -> Result<()> {
        sqlx::query("UPDATE saved_queue SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Replaces the tracks of a saved queue.
    pub async fn change_saved_queue(&self, id: i64, tracks: &[TrackId]) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query("DELETE FROM saved_queue_item WHERE saved_queue_id = ?")
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        for (track, position) in tracks.iter().zip(1_i64..) {
            sqlx::query(
                "INSERT INTO saved_queue_item (saved_queue_id, position, track_id)
                 VALUES (?, ?, ?)",
            )
            .bind(id)
            .bind(position)
            .bind(track.0)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn delete_saved_queue(&self, id: i64) -> Result<()> {
        sqlx::query("DELETE FROM saved_queue WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

pub(crate) async fn save_queue(
    connection: &mut SqliteConnection,
    album_id: i64,
    kind: QueueKind,
    queue: &Queue,
) -> Result<()> {
    sqlx::query("DELETE FROM queue_item WHERE album_id = ? AND kind = ?")
        .bind(album_id)
        .bind(kind.name())
        .execute(&mut *connection)
        .await?;
    for (id, position) in queue.positions() {
        sqlx::query(
            "INSERT INTO queue_item (album_id, kind, position, album_track_id) VALUES (?, ?, ?, ?)",
        )
        .bind(album_id)
        .bind(kind.name())
        .bind(position)
        .bind(id.0)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}
