//! The music library of amp#: the database, backups and importing the data of the .NET version.
//!
//! This crate must not depend on Tauri or audio.

use std::path::{Path, PathBuf};

pub mod backup;
mod details;
pub mod files;
pub mod import;
mod library;
pub mod old_settings;
pub mod scan;
mod shared_tags;
pub mod tags;

pub use details::{TrackDetails, TrackInfo};
pub use library::{Album, AlbumTrack, Library, QueueKind, SavedQueue, SavedQueueItem};
pub use shared_tags::{SharedTags, SharedTagsReport, TagChangeReport};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error("the database can't be opened: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("{0}: {1}")]
    File(PathBuf, std::io::Error),
    /// The user has protected the file, so its tags aren't changed.
    #[error("{0} is read-only")]
    ReadOnly(PathBuf),
    /// The tags can't be read or written.
    #[error("{0}: {1}")]
    Tags(PathBuf, String),
    #[error("{0} isn't a usable image")]
    InvalidImage(PathBuf),
    #[error("invalid backup: {0}")]
    InvalidBackup(String),
    #[error("no data of the previous version in {0}")]
    NoOldData(PathBuf),
    #[error("the data is from a version that is too old; start the latest .NET version of amp# once and try again")]
    OldVersion,
    #[error("data can be imported only into an empty library")]
    NotEmpty,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Adds the path to an input or output error.
fn file_error(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    |error| Error::File(path.to_path_buf(), error)
}

/// Runs slow file operations without blocking the other tasks.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    // This fails only if `work` panics.
    tokio::task::spawn_blocking(work)
        .await
        .expect("a file operation panicked")
}
