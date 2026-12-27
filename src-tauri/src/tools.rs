//! Slow tasks: adding music, reading the tags again, copying files, and backups.
//!
//! The progress of a task goes through a channel. Only one task runs at a time.

use std::{
    future::Future,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use amp_core::TrackId;
use amp_library::{
    backup::prepare_restore,
    files::MovedReport,
    scan::{AddReport, CopyReport, Monitor, Progress, UpdateReport},
    SharedTags, SharedTagsReport, TagChangeReport,
};
use amp_player::Command;
use tauri::{ipc::Channel, AppHandle, State};

use crate::{
    library::changed,
    player::{self, PlayerService},
};

/// The task that is running now.
#[derive(Default)]
pub struct CurrentTask(Mutex<Option<Arc<Monitor>>>);

/// Lets the next task run, also if this one fails.
struct Finished<'a>(&'a CurrentTask);

impl Drop for Finished<'_> {
    fn drop(&mut self) {
        *self.0.current() = None;
    }
}

impl CurrentTask {
    fn current(&self) -> MutexGuard<'_, Option<Arc<Monitor>>> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn start(&self, monitor: Arc<Monitor>) -> Result<Finished<'_>, String> {
        let mut current = self.current();
        if current.is_some() {
            return Err("another task is still running".into());
        }
        *current = Some(monitor);
        Ok(Finished(self))
    }

    /// Runs a task that can be cancelled.
    async fn run<T, F>(
        &self,
        channel: Channel<Progress>,
        task: impl FnOnce(Arc<Monitor>) -> F,
    ) -> Result<T, String>
    where
        F: Future<Output = amp_library::Result<T>>,
    {
        let monitor = Monitor::new(move |progress| {
            let _ = channel.send(progress);
        });
        let _finished = self.start(monitor.clone())?;
        task(monitor).await.map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn cancel_task(task: State<'_, CurrentTask>) {
    if let Some(monitor) = task.current().as_ref() {
        monitor.cancel();
    }
}

/// Adds files and folders to the album. The result is `None` if this was cancelled.
#[tauri::command]
pub async fn add_music(
    album_id: i64,
    paths: Vec<PathBuf>,
    progress: Channel<Progress>,
    app: AppHandle,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<Option<AddReport>, String> {
    let running = service.running().await?;
    let add = |monitor| running.library.add_music(album_id, paths, monitor);
    let report = task.run(progress, add).await?;
    if report.is_some() {
        running.handle.send(Command::Reload);
        changed(&app).await;
    }
    Ok(report)
}

/// Reads the tags of the album, or of all tracks, from the files again.
#[tauri::command]
pub async fn update_tags(
    album_id: Option<i64>,
    progress: Channel<Progress>,
    app: AppHandle,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<Option<UpdateReport>, String> {
    let running = service.running().await?;
    let update = |monitor| running.library.update_tags(album_id, monitor);
    let report = task.run(progress, update).await?;
    if report.is_some() {
        changed(&app).await;
    }
    Ok(report)
}

/// Checks the files of the library, and returns the paths of the missing ones.
#[tauri::command]
pub async fn missing_files(
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<Vec<String>, String> {
    let running = service.running().await?;
    let missing = running.library.check_files().await;
    let missing = missing.map_err(|e| e.to_string())?;
    running.handle.send(Command::Reload);
    changed(&app).await;
    Ok(missing)
}

/// Looks for the missing files in a folder. The result is `None` if this was cancelled.
#[tauri::command]
pub async fn find_moved(
    folder: PathBuf,
    progress: Channel<Progress>,
    app: AppHandle,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<Option<MovedReport>, String> {
    let running = service.running().await?;
    let find = |monitor| running.library.find_moved(folder, monitor);
    let report = task.run(progress, find).await?;
    if report.is_some() {
        running.handle.send(Command::Reload);
        changed(&app).await;
    }
    Ok(report)
}

/// The tags that are the same in the files of the tracks. The result is `None` if this was cancelled.
#[tauri::command]
pub async fn shared_tags(
    track_ids: Vec<i64>,
    progress: Channel<Progress>,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<Option<SharedTagsReport>, String> {
    let library = service.running().await?.library;
    let ids: Vec<_> = track_ids.into_iter().map(TrackId).collect();
    let read = |monitor| library.shared_tags(&ids, monitor);
    task.run(progress, read).await
}

/// Writes the same tags to the files of several tracks.
#[tauri::command]
pub async fn change_tags(
    track_ids: Vec<i64>,
    changes: SharedTags,
    progress: Channel<Progress>,
    app: AppHandle,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<TagChangeReport, String> {
    let library = service.running().await?.library;
    let ids: Vec<_> = track_ids.into_iter().map(TrackId).collect();
    let change = |monitor| library.change_tags(&ids, changes, monitor);
    let report = task.run(progress, change).await?;
    changed(&app).await;
    Ok(report)
}

/// Copies the files of a saved queue to a folder.
#[tauri::command]
pub async fn copy_saved_queue(
    id: i64,
    folder: PathBuf,
    progress: Channel<Progress>,
    service: State<'_, PlayerService>,
    task: State<'_, CurrentTask>,
) -> Result<CopyReport, String> {
    let library = service.running().await?.library;
    let copy = |monitor| library.copy_saved_queue(id, folder, monitor);
    task.run(progress, copy).await
}

/// Saves the library and the settings to a zip file. The playback continues.
#[tauri::command]
pub async fn back_up(path: PathBuf, app: AppHandle) -> Result<(), String> {
    player::save_backup(&app, &path).await
}

/// Replaces the library and the settings with a backup. An unusable backup changes nothing.
#[tauri::command]
pub async fn restore_backup(path: PathBuf, app: AppHandle) -> Result<(), String> {
    let files = player::files(&app).await?;
    let replacement = prepare_restore(&path, &files).await;
    player::replace_library(&app, replacement.map_err(|e| e.to_string())?).await
}
