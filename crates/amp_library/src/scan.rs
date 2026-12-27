//! Adding music to the library and reading the tags again. These can take minutes, so they report
//! their progress and can be cancelled.

use std::{
    collections::HashMap,
    fs::File,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use sqlx::SqliteConnection;
use walkdir::WalkDir;

use crate::{
    blocking,
    files::{has_extension, SUPPORTED_EXTENSIONS},
    tags::{read_for_library, LibraryTags},
    Library, Result,
};

/// Music that the player can't play. These are reported instead of being left out silently.
const UNSUPPORTED_EXTENSIONS: [&str; 7] = ["wma", "opus", "ape", "wv", "mpc", "mka", "dsf"];

/// More threads don't help with a slow disk.
const THREADS: usize = 4;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub done: usize,
    /// `None` while the files are still being searched.
    pub total: Option<usize>,
}

/// Follows a slow task.
pub struct Monitor {
    cancelled: AtomicBool,
    last: Mutex<Option<Instant>>,
    report: Box<dyn Fn(Progress) + Send + Sync>,
}

impl Monitor {
    pub fn new(report: impl Fn(Progress) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            cancelled: AtomicBool::new(false),
            last: Mutex::new(None),
            report: Box::new(report),
        })
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub(crate) fn progress(&self, done: usize, total: Option<usize>) {
        let mut last = self.last.lock().unwrap_or_else(|error| error.into_inner());
        if last.is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL) || Some(done) == total {
            *last = Some(Instant::now());
            (self.report)(Progress { done, total });
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AddReport {
    /// Tracks that weren't in the album before.
    pub added: usize,
    /// Tracks that already were in the album.
    pub existing: usize,
    /// Music files in formats that can't be played. They weren't added.
    pub unsupported: Vec<String>,
    /// The tags of these can't be read. They were added without them.
    pub without_tags: Vec<String>,
    /// Folders and files that can't be read.
    pub unreadable: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UpdateReport {
    pub updated: usize,
    /// The tags of these can't be read. Their information stays as it was.
    pub failed: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Found {
    pub music: Vec<PathBuf>,
    unsupported: Vec<String>,
    unreadable: Vec<String>,
}

struct ReadFile {
    path: String,
    size: Option<i64>,
    tags: Option<LibraryTags>,
}

impl Library {
    /// Adds files, and all music in folders and their subfolders, to the album. The tags are read
    /// only from the files that are new. Returns `None` and changes nothing if this is cancelled.
    pub async fn add_music(
        &self,
        album_id: i64,
        sources: Vec<PathBuf>,
        monitor: Arc<Monitor>,
    ) -> Result<Option<AddReport>> {
        let known: Vec<(String, bool)> = sqlx::query_as("SELECT path, tags_read FROM track")
            .fetch_all(self.pool())
            .await?;
        let mut known: HashMap<String, (String, bool)> = known
            .into_iter()
            .map(|(path, read)| (path_key(&path), (path, read)))
            .collect();

        let worker = monitor.clone();
        let (files, found, without_tags) = blocking(move || {
            let mut found = find_music(&sources, &worker);
            // A known file keeps the path it has in the library, although the letters can differ.
            let mut files = Vec::new();
            let mut unread = Vec::new();
            for path in std::mem::take(&mut found.music) {
                let Some(path) = path.to_str() else {
                    found.unreadable.push(path.to_string_lossy().into_owned());
                    continue;
                };
                match known.remove(&path_key(path)) {
                    Some((path, true)) => files.push(ReadFile {
                        path,
                        size: None,
                        tags: None,
                    }),
                    Some((path, false)) => unread.push(path),
                    None => unread.push(path.to_string()),
                }
            }
            let known_files = files.len();
            files.extend(read_files(unread, &worker));
            let failed = files[known_files..].iter().filter(|f| f.tags.is_none());
            let without_tags: Vec<_> = failed.map(|file| file.path.clone()).collect();
            (files, found, without_tags)
        })
        .await;
        if monitor.is_cancelled() {
            return Ok(None);
        }

        let mut report = AddReport {
            unsupported: found.unsupported,
            unreadable: found.unreadable,
            without_tags,
            ..Default::default()
        };
        let mut transaction = self.pool().begin().await?;
        for file in files {
            sqlx::query("INSERT INTO track (path) VALUES (?) ON CONFLICT DO NOTHING")
                .bind(&file.path)
                .execute(&mut *transaction)
                .await?;
            if let Some(tags) = &file.tags {
                save_tags(&mut transaction, &file, tags).await?;
            }
            // The file was found just now.
            sqlx::query("UPDATE track SET state = 'ok' WHERE path = ? AND state <> 'ok'")
                .bind(&file.path)
                .execute(&mut *transaction)
                .await?;
            let added = sqlx::query(
                "INSERT INTO album_track (album_id, track_id) SELECT ?, id FROM track WHERE path = ?
                 ON CONFLICT DO NOTHING",
            )
            .bind(album_id)
            .bind(&file.path)
            .execute(&mut *transaction)
            .await?
            .rows_affected();
            if added > 0 {
                report.added += 1;
            } else {
                report.existing += 1;
            }
        }
        transaction.commit().await?;
        Ok(Some(report))
    }

    /// Reads the tags again from the files of the album, or of the whole library. Returns `None`
    /// and changes nothing if this is cancelled.
    pub async fn update_tags(
        &self,
        album_id: Option<i64>,
        monitor: Arc<Monitor>,
    ) -> Result<Option<UpdateReport>> {
        let paths: Vec<String> = sqlx::query_scalar(
            "SELECT path FROM track WHERE state = 'ok' AND (?1 IS NULL OR EXISTS (
                 SELECT 1 FROM album_track WHERE track_id = track.id AND album_id = ?1))
             ORDER BY path",
        )
        .bind(album_id)
        .fetch_all(self.pool())
        .await?;
        let worker = monitor.clone();
        let files = blocking(move || read_files(paths, &worker)).await;
        if monitor.is_cancelled() {
            return Ok(None);
        }
        let mut report = UpdateReport::default();
        let mut transaction = self.pool().begin().await?;
        for file in files {
            if let Some(tags) = &file.tags {
                save_tags(&mut transaction, &file, tags).await?;
                report.updated += 1;
            } else {
                report.failed.push(file.path);
            }
        }
        transaction.commit().await?;
        Ok(Some(report))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CopyReport {
    pub copied: usize,
    /// The folder already had files with these names. They weren't replaced.
    pub existing: Vec<String>,
    /// Files that couldn't be copied, with the reasons.
    pub failed: Vec<String>,
}

impl Library {
    /// Copies the files of a saved queue into a folder. Their names start with their positions, so
    /// that other players keep the order. Cancelling keeps the files that already were copied.
    pub async fn copy_saved_queue(
        &self,
        id: i64,
        folder: PathBuf,
        monitor: Arc<Monitor>,
    ) -> Result<CopyReport> {
        let items = self.saved_queue_items(id).await?;
        blocking(move || {
            let mut report = CopyReport::default();
            let digits = items.len().to_string().len().max(2);
            for (index, item) in items.iter().enumerate() {
                if monitor.is_cancelled() {
                    break;
                }
                let source = Path::new(&item.path);
                let name = source.file_name().unwrap_or_default().to_string_lossy();
                let name = format!("{:0digits$} {name}", index + 1);
                match copy_new(source, &folder.join(&name)) {
                    Ok(()) => report.copied += 1,
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                        report.existing.push(name);
                    }
                    Err(error) => report.failed.push(format!("{}: {error}", item.path)),
                }
                monitor.progress(index + 1, Some(items.len()));
            }
            Ok(report)
        })
        .await
    }
}

/// Copies a file only if the target doesn't exist.
fn copy_new(source: &Path, target: &Path) -> std::io::Result<()> {
    let mut from = File::open(source)?;
    let mut to = File::create_new(target)?;
    let copied = std::io::copy(&mut from, &mut to);
    drop(to);
    if copied.is_err() {
        // Half of a file is useless.
        let _ = std::fs::remove_file(target);
    }
    copied.map(|_| ())
}

/// Lyrics that already are in the library stay, because the user can have written them.
async fn save_tags(
    connection: &mut SqliteConnection,
    file: &ReadFile,
    tags: &LibraryTags,
) -> Result<()> {
    sqlx::query(
        "UPDATE track SET title = ?, artist = ?, album = ?, track_number = ?, year = ?,
             lyrics = coalesce(lyrics, ?), tags = ?, tags_read = 1,
             file_size = coalesce(?, file_size), modified_at = datetime('now')
         WHERE path = ?",
    )
    .bind(&tags.title)
    .bind(&tags.artist)
    .bind(&tags.album)
    .bind(&tags.track_number)
    .bind(&tags.year)
    .bind(&tags.lyrics)
    .bind(&tags.others)
    .bind(file.size)
    .bind(&file.path)
    .execute(connection)
    .await?;
    Ok(())
}

/// Windows and macOS don't make a difference between upper and lower case in paths.
pub(crate) fn path_key(path: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

pub(crate) fn find_music(sources: &[PathBuf], monitor: &Monitor) -> Found {
    let mut found = Found::default();
    for source in sources {
        // Links are followed. WalkDir notices if they make an endless loop.
        for entry in WalkDir::new(source).follow_links(true).sort_by_file_name() {
            if monitor.is_cancelled() {
                return found;
            }
            match entry {
                Ok(entry) if entry.file_type().is_file() => {
                    let path = entry.into_path();
                    if has_extension(&path, &SUPPORTED_EXTENSIONS) {
                        found.music.push(path);
                        monitor.progress(found.music.len(), None);
                    } else if has_extension(&path, &UNSUPPORTED_EXTENSIONS) {
                        let path = path.to_string_lossy().into_owned();
                        found.unsupported.push(path);
                    }
                }
                Ok(_) => {}
                Err(error) => found.unreadable.push(error.to_string()),
            }
        }
    }
    found
}

fn read_files(paths: Vec<String>, monitor: &Monitor) -> Vec<ReadFile> {
    in_threads(&paths, monitor, |path| {
        let metadata = Path::new(path).metadata().ok();
        ReadFile {
            path: path.to_string(),
            size: metadata.and_then(|m| i64::try_from(m.len()).ok()),
            tags: read_for_library(Path::new(path)).ok(),
        }
    })
}

/// Reads the files with several threads. The result is in the same order, and incomplete if this is
/// cancelled.
pub(crate) fn in_threads<T: Send>(
    paths: &[String],
    monitor: &Monitor,
    read_file: impl Fn(&str) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let total = Some(paths.len());
    let read = || {
        let mut files = Vec::new();
        while !monitor.is_cancelled() {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = paths.get(index) else {
                break;
            };
            files.push((index, read_file(path)));
            monitor.progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
        }
        files
    };
    let mut files = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(read)).collect();
        let results = threads.into_iter().map(|thread| thread.join());
        results
            .flat_map(|files| files.expect("reading files panicked"))
            .collect::<Vec<_>>()
    });
    files.sort_by_key(|(index, _)| *index);
    files.into_iter().map(|(_, file)| file).collect()
}
