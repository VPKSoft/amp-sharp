//! Changing the tags of several files at once.

use std::{path::Path, sync::Arc};

use amp_core::TrackId;
use serde::{Deserialize, Serialize};

use crate::{
    blocking,
    scan::{in_threads, Monitor},
    tags::{read_file_tags, read_tags, FileTags},
    Library, Result,
};

/// The tags that several tracks can share. What `None` means depends on the use: the files have
/// different values, or the tag isn't changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedTags {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub original_artist: Option<String>,
    pub conductor: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track_total: Option<String>,
    pub comment: Option<String>,
    pub copyright: Option<String>,
}

impl SharedTags {
    /// Each tag with its value in a file.
    fn with<'a>(
        &'a mut self,
        tags: &'a mut FileTags,
    ) -> [(&'a mut Option<String>, &'a mut String); 10] {
        [
            (&mut self.artist, &mut tags.artist),
            (&mut self.album, &mut tags.album),
            (&mut self.album_artist, &mut tags.album_artist),
            (&mut self.original_artist, &mut tags.original_artist),
            (&mut self.conductor, &mut tags.conductor),
            (&mut self.genre, &mut tags.genre),
            (&mut self.year, &mut tags.year),
            (&mut self.track_total, &mut tags.track_total),
            (&mut self.comment, &mut tags.comment),
            (&mut self.copyright, &mut tags.copyright),
        ]
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SharedTagsReport {
    /// The values that are the same in all files. `None` if they differ.
    pub tags: SharedTags,
    /// Files whose tags can't be read. They aren't compared.
    pub unreadable: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TagChangeReport {
    pub changed: usize,
    /// Files that already had these tags.
    pub unchanged: usize,
    /// Files that couldn't be changed, with the reasons.
    pub failed: Vec<String>,
    /// The rest of the files weren't changed.
    pub cancelled: bool,
}

impl Library {
    /// The tags that all of the files have. Returns `None` if this is cancelled.
    pub async fn shared_tags(
        &self,
        ids: &[TrackId],
        monitor: Arc<Monitor>,
    ) -> Result<Option<SharedTagsReport>> {
        let mut paths = Vec::with_capacity(ids.len());
        for id in ids {
            paths.push(self.track_path(*id).await?);
        }
        let worker = monitor.clone();
        let files = blocking(move || {
            in_threads(&paths, &worker, |path| {
                read_file_tags(Path::new(path)).map_err(|_| path.to_string())
            })
        })
        .await;
        if monitor.is_cancelled() {
            return Ok(None);
        }

        let mut report = SharedTagsReport::default();
        let mut first = true;
        for file in files {
            let mut tags = match file {
                Ok(tags) => tags,
                Err(path) => {
                    report.unreadable.push(path);
                    continue;
                }
            };
            for (shared, value) in report.tags.with(&mut tags) {
                if first {
                    *shared = Some(std::mem::take(value));
                } else if shared.as_ref() != Some(value) {
                    *shared = None;
                }
            }
            first = false;
        }
        Ok(Some(report))
    }

    /// Writes the given tags to the files and updates the library. The other tags stay. Cancelling
    /// keeps the files that already were changed.
    pub async fn change_tags(
        &self,
        ids: &[TrackId],
        mut changes: SharedTags,
        monitor: Arc<Monitor>,
    ) -> Result<TagChangeReport> {
        let mut report = TagChangeReport::default();
        for (index, id) in ids.iter().enumerate() {
            if monitor.is_cancelled() {
                report.cancelled = true;
                break;
            }
            match self.change_tags_of(*id, &mut changes).await {
                Ok(true) => report.changed += 1,
                Ok(false) => report.unchanged += 1,
                // The reason has the path of the file.
                Err(error) => report.failed.push(error.to_string()),
            }
            monitor.progress(index + 1, Some(ids.len()));
        }
        Ok(report)
    }

    /// Returns `false` if the file already had the tags.
    async fn change_tags_of(&self, id: TrackId, changes: &mut SharedTags) -> Result<bool> {
        let path = self.track_path(id).await?;
        let (old, _) = read_tags(Path::new(&path)).await?;
        let mut new = old.clone();
        for (change, value) in changes.with(&mut new) {
            if let Some(change) = change {
                *value = change.trim().to_string();
            }
        }
        if new == old {
            return Ok(false);
        }
        self.set_file_tags(id, &new).await?;
        Ok(true)
    }

    async fn track_path(&self, id: TrackId) -> Result<String> {
        let path = sqlx::query_scalar("SELECT path FROM track WHERE id = ?")
            .bind(id.0)
            .fetch_one(self.pool())
            .await?;
        Ok(path)
    }
}
