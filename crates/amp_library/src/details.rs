//! The information of a single track.

use std::path::Path;

use amp_core::TrackId;
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::{
    blocking, file_error,
    files::FileState,
    tags::{read_for_library, read_picture, read_tags, write_tags, FileTags, LibraryTags},
    Error, Library, Result,
};

/// Larger files are hardly cover images.
const MAX_IMAGE_SIZE: u64 = 20 * 1024 * 1024;

/// What the library shows about a track. The user can change these without changing the file. A
/// missing value is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_number: String,
    pub year: String,
    pub lyrics: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackDetails {
    pub path: String,
    pub state: FileState,
    pub info: TrackInfo,
    pub rating: Option<u32>,
    pub played_by_user: u32,
    pub played_by_randomize: u32,
    pub skipped_early: u32,
    /// UTC.
    pub created_at: String,
    /// The user has chosen an image that is shown instead of the one in the file.
    pub has_image: bool,
}

impl Library {
    pub async fn track_details(&self, id: TrackId) -> Result<TrackDetails> {
        let row = sqlx::query(
            "SELECT path, state, title, artist, album, track_number, year, lyrics, rating,
                 played_by_user, played_by_randomize, skipped_early, created_at,
                 EXISTS (SELECT 1 FROM track_image WHERE track_id = track.id) AS has_image
             FROM track WHERE id = ?",
        )
        .bind(id.0)
        .fetch_one(self.pool())
        .await?;
        let text = |name: &str| -> Result<String> {
            Ok(row.try_get::<Option<String>, _>(name)?.unwrap_or_default())
        };
        Ok(TrackDetails {
            path: row.try_get("path")?,
            state: FileState::from_name(row.try_get("state")?),
            info: TrackInfo {
                title: text("title")?,
                artist: text("artist")?,
                album: text("album")?,
                track_number: text("track_number")?,
                year: text("year")?,
                lyrics: text("lyrics")?,
            },
            rating: row.try_get("rating")?,
            played_by_user: row.try_get("played_by_user")?,
            played_by_randomize: row.try_get("played_by_randomize")?,
            skipped_early: row.try_get("skipped_early")?,
            created_at: row.try_get("created_at")?,
            has_image: row.try_get("has_image")?,
        })
    }

    pub async fn set_track_info(&self, id: TrackId, info: &TrackInfo) -> Result<()> {
        sqlx::query(
            "UPDATE track SET title = nullif(trim(?), ''), artist = nullif(trim(?), ''),
                 album = nullif(trim(?), ''), track_number = nullif(trim(?), ''),
                 year = nullif(trim(?), ''), lyrics = nullif(trim(?), ''),
                 modified_at = datetime('now')
             WHERE id = ?",
        )
        .bind(&info.title)
        .bind(&info.artist)
        .bind(&info.album)
        .bind(&info.track_number)
        .bind(&info.year)
        .bind(&info.lyrics)
        .bind(id.0)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Writes the tags to the file and updates the library. What the user has written only to the
    /// library stays.
    pub async fn set_file_tags(&self, id: TrackId, tags: &FileTags) -> Result<()> {
        let details = self.track_details(id).await?;
        let path = Path::new(&details.path);
        let old = LibraryTags::new(&read_tags(path).await?.0, String::new());
        write_tags(path, tags).await?;

        let file = path.to_path_buf();
        let (new, size) = blocking(move || {
            let size = file.metadata().map(|metadata| metadata.len());
            (read_for_library(&file), size)
        })
        .await;
        let new = new?;
        let mut info = details.info;
        for (value, old, new) in [
            (&mut info.title, old.title, new.title),
            (&mut info.artist, old.artist, new.artist),
            (&mut info.album, old.album, new.album),
            (&mut info.track_number, old.track_number, new.track_number),
            (&mut info.year, old.year, new.year),
            (&mut info.lyrics, old.lyrics, new.lyrics),
        ] {
            if value.is_empty() || *value == old.unwrap_or_default() {
                *value = new.unwrap_or_default();
            }
        }
        self.set_track_info(id, &info).await?;
        sqlx::query("UPDATE track SET tags = ?, tags_read = 1, file_size = ? WHERE id = ?")
            .bind(new.others)
            .bind(size.ok().and_then(|size| i64::try_from(size).ok()))
            .bind(id.0)
            .execute(self.pool())
            .await?;
        Ok(())
    }

    /// The image the user has chosen, or the one in the file.
    pub async fn track_image(&self, id: TrackId) -> Result<Option<Vec<u8>>> {
        let own = sqlx::query_scalar("SELECT data FROM track_image WHERE track_id = ?")
            .bind(id.0)
            .fetch_optional(self.pool())
            .await?;
        if own.is_some() {
            return Ok(own);
        }
        let path: Option<String> =
            sqlx::query_scalar("SELECT path FROM track WHERE id = ? AND state = 'ok'")
                .bind(id.0)
                .fetch_optional(self.pool())
                .await?;
        match path {
            Some(path) => read_picture(Path::new(&path)).await,
            None => Ok(None),
        }
    }

    /// Sets the image of the track from a file. `None` removes it. The music file isn't changed.
    pub async fn set_track_image(&self, id: TrackId, image: Option<&Path>) -> Result<()> {
        let Some(path) = image else {
            sqlx::query("DELETE FROM track_image WHERE track_id = ?")
                .bind(id.0)
                .execute(self.pool())
                .await?;
            return Ok(());
        };
        let file = path.to_path_buf();
        let data = blocking(move || {
            let size = file.metadata().map_err(file_error(&file))?.len();
            if size > MAX_IMAGE_SIZE {
                return Err(Error::InvalidImage(file));
            }
            let data = std::fs::read(&file).map_err(file_error(&file))?;
            if is_image(&data) {
                Ok(data)
            } else {
                Err(Error::InvalidImage(file))
            }
        })
        .await?;
        sqlx::query("INSERT OR REPLACE INTO track_image (track_id, data) VALUES (?, ?)")
            .bind(id.0)
            .bind(data)
            .execute(self.pool())
            .await?;
        Ok(())
    }
}

/// The formats that every WebView can show.
fn is_image(data: &[u8]) -> bool {
    let starts = [&b"\xff\xd8\xff"[..], b"\x89PNG\r\n\x1a\n", b"GIF8", b"BM"];
    starts.iter().any(|start| data.starts_with(start))
        || (data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"))
}
