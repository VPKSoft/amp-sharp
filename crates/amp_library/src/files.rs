//! Music files on the disk.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Serialize;
use sqlx::{Row, SqliteConnection};

use crate::{
    blocking,
    scan::{find_music, path_key, Monitor},
    Library, Result,
};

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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MovedReport {
    /// The track now uses the found file and keeps everything the user has done with it.
    pub found: Vec<(String, String)>,
    /// The found file was already in the library as its own track, so the tracks were combined.
    pub combined: Vec<(String, String)>,
    /// Several files or tracks match equally well, so nothing was changed.
    pub ambiguous: Vec<String>,
    pub not_found: Vec<String>,
}

impl Library {
    /// Looks for the files of the missing tracks in a folder and its subfolders. Returns `None` and
    /// changes nothing if this is cancelled.
    pub async fn find_moved(
        &self,
        folder: PathBuf,
        monitor: Arc<Monitor>,
    ) -> Result<Option<MovedReport>> {
        // Files may have been moved or returned after the application was started.
        self.check_files().await?;
        let rows: Vec<(i64, String, Option<i64>, String)> =
            sqlx::query_as("SELECT id, path, file_size, state FROM track ORDER BY path")
                .fetch_all(self.pool())
                .await?;
        let mut existing = HashMap::new();
        let mut missing = Vec::new();
        for (id, path, size, state) in rows {
            if FileState::from_name(&state) == FileState::Missing {
                missing.push(MissingFile { id, path, size });
            } else {
                existing.insert(path_key(&path), (id, path));
            }
        }
        let worker = monitor.clone();
        let (missing, files) = blocking(move || {
            let names = missing.iter().map(|file| file_name(&file.path));
            let names: HashSet<String> = names.collect();
            let mut files: HashMap<String, Vec<FoundFile>> = HashMap::new();
            for path in find_music(&[folder], &worker).music {
                let Some(path) = path.to_str().map(String::from) else {
                    continue;
                };
                let name = file_name(&path);
                if names.contains(&name) {
                    let size = Path::new(&path).metadata().ok();
                    let size = size.and_then(|m| i64::try_from(m.len()).ok());
                    files
                        .entry(name)
                        .or_default()
                        .push(FoundFile { path, size });
                }
            }
            (missing, files)
        })
        .await;
        if monitor.is_cancelled() {
            return Ok(None);
        }

        let mut report = MovedReport::default();
        let mut transaction = self.pool().begin().await?;
        for (track, file) in missing.iter().zip(choose_files(&missing, &files)) {
            let (file, same_size) = match file {
                Choice::File(file, same_size) => (file, same_size),
                Choice::Ambiguous => {
                    report.ambiguous.push(track.path.clone());
                    continue;
                }
                Choice::None => {
                    report.not_found.push(track.path.clone());
                    continue;
                }
            };
            if let Some((target, path)) = existing.get(&path_key(&file.path)) {
                // Combining can't be undone, so the files must be the same.
                if same_size {
                    combine(&mut transaction, track.id, *target).await?;
                    report.combined.push((track.path.clone(), path.clone()));
                } else {
                    report.not_found.push(track.path.clone());
                }
                continue;
            }
            set_path(&mut transaction, track.id, &file.path, file.size).await?;
            report.found.push((track.path.clone(), file.path.clone()));
        }
        transaction.commit().await?;
        Ok(Some(report))
    }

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

struct MissingFile {
    id: i64,
    path: String,
    size: Option<i64>,
}

struct FoundFile {
    path: String,
    size: Option<i64>,
}

enum Choice<'a> {
    /// The file, and whether its size is the same as before.
    File(&'a FoundFile, bool),
    Ambiguous,
    None,
}

/// How well a file matches: is the size the same, and how many names from the end of the paths are.
type Score = (bool, usize);

/// Without the same size, this many names must match: the file and two folders.
const SAME_NAMES: usize = 3;

/// Chooses the best file for each missing track. It must be better than the others, and only one
/// track can have it.
fn choose_files<'a>(
    missing: &[MissingFile],
    files: &'a HashMap<String, Vec<FoundFile>>,
) -> Vec<Choice<'a>> {
    let best: Vec<Option<(Score, Vec<&FoundFile>)>> = missing
        .iter()
        .map(|track| {
            let scored = files.get(&file_name(&track.path))?.iter().map(|file| {
                let same_size = track.size.is_some() && track.size == file.size;
                ((same_size, same_names(&track.path, &file.path)), file)
            });
            let scored = scored.filter(|((size, names), _)| *size || *names >= SAME_NAMES);
            let scored: Vec<_> = scored.collect();
            let best = scored.iter().map(|(score, _)| *score).max()?;
            let files = scored.iter().filter(|(score, _)| *score == best);
            Some((best, files.map(|(_, file)| *file).collect()))
        })
        .collect();

    let mut scores: HashMap<&str, Vec<Score>> = HashMap::new();
    for (score, files) in best.iter().flatten() {
        for file in files {
            scores.entry(&file.path).or_default().push(*score);
        }
    }
    best.iter()
        .map(|best| match best {
            None => Choice::None,
            Some((score, files)) => match files[..] {
                [file] => {
                    let others = &scores[file.path.as_str()];
                    if others.iter().any(|other| other > score) {
                        Choice::None
                    } else if others.iter().filter(|other| *other == score).count() > 1 {
                        Choice::Ambiguous
                    } else {
                        Choice::File(file, score.0)
                    }
                }
                _ => Choice::Ambiguous,
            },
        })
        .collect()
}

/// The names of the folders and the file from the end of the path.
fn names_from_end(path: &str) -> impl Iterator<Item = String> + '_ {
    let separators = if cfg!(windows) {
        &['/', '\\'][..]
    } else {
        &['/']
    };
    path.rsplit(separators).map(path_key)
}

fn file_name(path: &str) -> String {
    names_from_end(path).next().unwrap_or_default()
}

fn same_names(a: &str, b: &str) -> usize {
    let pairs = names_from_end(a).zip(names_from_end(b));
    pairs.take_while(|(a, b)| a == b).count()
}

async fn set_path(
    connection: &mut SqliteConnection,
    id: i64,
    path: &str,
    size: Option<i64>,
) -> Result<()> {
    sqlx::query(
        "UPDATE track SET path = ?, state = 'ok', file_size = ?, modified_at = datetime('now') WHERE id = ?",
    )
    .bind(path)
    .bind(size)
    .bind(id)
    .execute(connection)
    .await?;
    Ok(())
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
        set_path(connection, id, &converted, size).await?;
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
