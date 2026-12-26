//! Music files on the disk.

use std::{collections::HashMap, path::Path};

use serde::Serialize;
use sqlx::{Row, SqliteConnection};

use crate::{blocking, Library, Result};

/// The formats the player can play.
pub const SUPPORTED_EXTENSIONS: [&str; 8] =
    ["mp3", "ogg", "flac", "wav", "m4a", "aac", "aif", "aiff"];

/// Where a WMA file may have been converted to, the preferred one first.
const CONVERTED_EXTENSIONS: [&str; 4] = ["m4a", "mp3", "flac", "ogg"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    Ok,
    Missing,
    /// The format can't be played.
    Unsupported,
}

impl FileState {
    pub fn check(path: &Path) -> Self {
        if !has_extension(path, &SUPPORTED_EXTENSIONS) {
            Self::Unsupported
        } else if path.is_file() {
            Self::Ok
        } else {
            Self::Missing
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::Unsupported => "unsupported",
        }
    }

    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "ok" => Self::Ok,
            "missing" => Self::Missing,
            _ => Self::Unsupported,
        }
    }
}

pub(crate) fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    extensions.iter().any(|e| e.eq_ignore_ascii_case(extension))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WmaReport {
    /// The track now uses the converted file and keeps its rating, counters and queue positions.
    pub relinked: Vec<(String, String)>,
    /// The converted file was already in the library as its own track, so the WMA track was combined
    /// with it.
    pub combined: Vec<(String, String)>,
    /// No converted file was found.
    pub not_converted: Vec<String>,
}

impl Library {
    /// Looks for the converted files of the WMA tracks. This can be run again at any time.
    pub async fn relink_wma(&self) -> Result<WmaReport> {
        let mut transaction = self.pool().begin().await?;
        let report = relink_wma(&mut transaction).await?;
        transaction.commit().await?;
        Ok(report)
    }

    /// Checks which files exist, and returns the paths of the missing ones.
    pub async fn check_files(&self) -> Result<Vec<String>> {
        // Without a transaction, because checking a large library takes time and the player must be
        // able to save meanwhile.
        check_files(&mut *self.pool().acquire().await?).await
    }
}

pub(crate) async fn relink_wma(connection: &mut SqliteConnection) -> Result<WmaReport> {
    let tracks = tracks(connection).await?;
    // Windows and macOS don't make a difference between upper and lower case in paths.
    let mut known: HashMap<String, (i64, String)> = tracks
        .iter()
        .map(|(id, path, _)| (path.to_lowercase(), (*id, path.clone())))
        .collect();
    let wma: Vec<(i64, String)> = tracks
        .into_iter()
        .filter(|(_, path, _)| has_extension(Path::new(path), &["wma"]))
        .map(|(id, path, _)| (id, path))
        .collect();
    let found = blocking(move || {
        let converted = |path: &str| {
            let files = CONVERTED_EXTENSIONS.map(|e| Path::new(path).with_extension(e));
            let file = files.into_iter().find(|file| file.is_file())?;
            let size = file
                .metadata()
                .ok()
                .and_then(|m| i64::try_from(m.len()).ok());
            Some((file.to_str()?.to_string(), size))
        };
        wma.into_iter()
            .map(|(id, path)| {
                let converted = converted(&path);
                (id, path, converted)
            })
            .collect::<Vec<_>>()
    })
    .await;

    let mut report = WmaReport::default();
    for (id, path, converted) in found {
        let Some((converted, size)) = converted else {
            report.not_converted.push(path);
            continue;
        };
        if let Some((target, existing)) = known.get(&converted.to_lowercase()) {
            combine(connection, id, *target).await?;
            report.combined.push((path, existing.clone()));
            continue;
        }
        sqlx::query(
            "UPDATE track SET path = ?, state = 'ok', file_size = ?, modified_at = datetime('now') WHERE id = ?",
        )
        .bind(&converted)
        .bind(size)
        .bind(id)
        .execute(&mut *connection)
        .await?;
        known.insert(converted.to_lowercase(), (id, converted.clone()));
        report.relinked.push((path, converted));
    }
    Ok(report)
}

/// Moves everything the user has done with a track to another one and deletes the track. The rating,
/// volume and name of the target are kept if it has them.
async fn combine(connection: &mut SqliteConnection, from: i64, to: i64) -> Result<()> {
    for query in [
        "UPDATE track SET
             rating = coalesce(track.rating, old.rating),
             custom_name = coalesce(track.custom_name, old.custom_name),
             lyrics = coalesce(track.lyrics, old.lyrics),
             volume = iif(track.volume = 1, old.volume, track.volume),
             played_by_user = track.played_by_user + old.played_by_user,
             played_by_randomize = track.played_by_randomize + old.played_by_randomize,
             skipped_early = track.skipped_early + old.skipped_early,
             modified_at = datetime('now')
         FROM (SELECT * FROM track WHERE id = ?1) AS old WHERE track.id = ?2",
        // The track takes the place in the albums, queues and saved queues where the target isn't.
        "UPDATE OR IGNORE album_track SET track_id = ?2 WHERE track_id = ?1",
        "UPDATE OR IGNORE queue_item SET album_track_id = target.id
         FROM album_track AS old
         JOIN album_track AS target ON target.album_id = old.album_id AND target.track_id = ?2
         WHERE old.track_id = ?1 AND queue_item.album_track_id = old.id",
        "UPDATE OR IGNORE saved_queue_item SET track_id = ?2 WHERE track_id = ?1",
        "UPDATE OR IGNORE track_image SET track_id = ?2 WHERE track_id = ?1",
        "UPDATE OR IGNORE played_track SET track_id = ?2 WHERE track_id = ?1",
        // This also deletes what wasn't moved. ?2 is there only because both are always given.
        "DELETE FROM track WHERE id = ?1 AND id <> ?2",
    ] {
        sqlx::query(query)
            .bind(from)
            .bind(to)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

pub(crate) async fn check_files(connection: &mut SqliteConnection) -> Result<Vec<String>> {
    let tracks = tracks(connection).await?;
    let checked = blocking(move || {
        tracks
            .into_iter()
            .map(|(id, path, old)| {
                let state = FileState::check(Path::new(&path));
                (id, path, old, state)
            })
            .collect::<Vec<_>>()
    })
    .await;
    let mut missing = Vec::new();
    for (id, path, old, state) in checked {
        if state != old {
            sqlx::query("UPDATE track SET state = ? WHERE id = ?")
                .bind(state.name())
                .bind(id)
                .execute(&mut *connection)
                .await?;
        }
        if state == FileState::Missing {
            missing.push(path);
        }
    }
    Ok(missing)
}

async fn tracks(connection: &mut SqliteConnection) -> Result<Vec<(i64, String, FileState)>> {
    let rows = sqlx::query("SELECT id, path, state FROM track ORDER BY path")
        .fetch_all(connection)
        .await?;
    rows.iter()
        .map(|row| {
            Ok((
                row.try_get(0)?,
                row.try_get(1)?,
                FileState::from_name(row.try_get(2)?),
            ))
        })
        .collect()
}
