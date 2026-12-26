//! The commands of the user interface for reading and changing the library.
//!
//! The event `library-changed` tells the frontend to read the albums and tracks again.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use amp_core::{
    search::{Query, Searchable},
    selection,
    track_name::{track_name, NameParts},
    AlbumTrackId, TrackId,
};
use amp_library::{
    backup::prepare_import,
    files::FileState,
    import::{default_folder, has_old_data, import, ImportReport},
    tags::{read_tags, AudioInfo, FileTags},
    AlbumTrack, QueueKind, TrackDetails, TrackInfo,
};
use amp_player::Command;
use serde::Serialize;
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

use crate::{
    config::{get_app_config, get_config_path, set_app_config, NameConfig},
    player::{self, PlayerService},
};

type Tracks = Arc<Vec<(AlbumTrackId, Searchable)>>;

/// The search information of the album that was searched last, so that it isn't read for each letter.
#[derive(Default)]
pub struct SearchCache(Mutex<Option<(i64, Tracks)>>);

#[derive(Serialize)]
pub struct SavedQueueRow {
    id: i64,
    name: String,
    /// UTC.
    created_at: String,
    track_count: i64,
}

#[derive(Serialize)]
pub struct SavedQueueItemRow {
    track_id: i64,
    name: String,
    state: FileState,
    /// Only the tracks that are in the album can be played.
    in_album: bool,
}

/// The information in the library and in the file.
#[derive(Serialize)]
pub struct TrackDetailsRow {
    #[serde(flatten)]
    details: TrackDetails,
    /// `None` if the file can't be read.
    file: Option<FileDetails>,
    file_error: Option<String>,
}

#[derive(Serialize)]
pub struct FileDetails {
    tags: FileTags,
    audio: AudioInfo,
    /// In bytes.
    size: u64,
    /// The tags of a read-only file can't be changed.
    read_only: bool,
}

#[derive(Serialize)]
pub struct NamePreview {
    names: Vec<String>,
    /// Names in braces that don't mean anything.
    unknown: Vec<String>,
}

#[derive(Serialize)]
pub struct AlbumRow {
    id: i64,
    name: String,
    track_count: i64,
}

/// A row of the track list. It is small, because all tracks of the album are sent at once.
#[derive(Serialize)]
pub struct TrackRow {
    id: i64,
    track_id: i64,
    name: String,
    rating: Option<u32>,
    state: FileState,
}

/// Tells the frontend that the tracks have changed.
pub async fn changed(app: &AppHandle) {
    *app.state::<SearchCache>().0.lock().await = None;
    let _ = app.emit("library-changed", ());
}

#[tauri::command]
pub async fn albums(service: State<'_, PlayerService>) -> Result<Vec<AlbumRow>, String> {
    let library = service.running().await?.library;
    let albums = library.albums().await.map_err(|e| e.to_string())?;
    let row = |album: amp_library::Album| AlbumRow {
        id: album.id,
        name: album.name,
        track_count: album.track_count,
    };
    Ok(albums.into_iter().map(row).collect())
}

fn name_parts(track: &AlbumTrack) -> NameParts<'_> {
    NameParts {
        artist: track.artist.as_deref(),
        album: track.album.as_deref(),
        track_number: track.track_number.as_deref(),
        title: track.title.as_deref(),
        year: track.year.as_deref(),
        custom_name: track.custom_name.as_deref(),
        path: &track.path,
    }
}

/// The tracks of the album, ordered by their shown names.
#[tauri::command]
pub async fn album_tracks(
    album_id: i64,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<Vec<TrackRow>, String> {
    let library = service.running().await?.library;
    let config = get_app_config(&get_config_path(&app).await).await;
    let names = config.names.settings();
    let tracks = library.album_tracks(album_id).await;
    let tracks = tracks.map_err(|e| e.to_string())?;
    let mut rows: Vec<TrackRow> = tracks
        .iter()
        .map(|track| TrackRow {
            id: track.id.0,
            track_id: track.track_id.0,
            name: track_name(&name_parts(track), &names),
            rating: track.rating,
            state: track.state,
        })
        .collect();
    rows.sort_by_cached_key(|row| row.name.to_lowercase());
    Ok(rows)
}

/// The tracks that match the search text, in no particular order.
#[tauri::command]
pub async fn search_tracks(
    album_id: i64,
    text: String,
    service: State<'_, PlayerService>,
    cache: State<'_, SearchCache>,
) -> Result<Vec<i64>, String> {
    let library = service.running().await?.library;
    let tracks = {
        let mut cache = cache.0.lock().await;
        match cache.as_ref().filter(|(id, _)| *id == album_id) {
            Some((_, tracks)) => tracks.clone(),
            None => {
                let tracks = library.searchable_tracks(album_id).await;
                let tracks = Arc::new(tracks.map_err(|e| e.to_string())?);
                *cache = Some((album_id, tracks.clone()));
                tracks
            }
        }
    };
    let query = Query::parse(&text);
    let found = tracks.iter().filter(|(_, track)| query.matches(track));
    Ok(found.map(|(id, _)| id.0).collect())
}

/// Gives the track a name of its own. An empty name removes it.
#[tauri::command]
pub async fn rename_track(
    track_id: i64,
    name: String,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let renamed = library.rename_track(TrackId(track_id), Some(&name)).await;
    renamed.map_err(|e| e.to_string())?;
    changed(&app).await;
    Ok(())
}

/// Removes tracks from their album. The files aren't touched.
#[tauri::command]
pub async fn remove_tracks(
    ids: Vec<AlbumTrackId>,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let running = service.running().await?;
    let removed = running.library.remove_from_album(&ids).await;
    removed.map_err(|e| e.to_string())?;
    running.handle.send(Command::Reload);
    changed(&app).await;
    Ok(())
}

/// The folder of the .NET version if it has data.
#[tauri::command]
pub async fn import_source() -> Option<PathBuf> {
    default_folder().filter(|folder| has_old_data(folder))
}

/// Imports the library and the settings of the .NET version from its folder or backup. A library
/// that already has albums is replaced.
#[tauri::command]
pub async fn import_library(
    source: String,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<ImportReport, String> {
    let mut running = service.running().await?;
    let source = Path::new(&source);
    let albums = running.library.albums().await.map_err(|e| e.to_string())?;
    let (report, settings) = if albums.is_empty() {
        let imported = import(&running.library, source).await;
        imported.map_err(|e| e.to_string())?
    } else {
        let files = player::files(&app).await?;
        let prepared = prepare_import(source, &files).await;
        let (replacement, report, settings) = prepared.map_err(|e| e.to_string())?;
        player::replace_library(&app, replacement).await?;
        running = service.running().await?;
        (report, settings)
    };
    running.handle.send(Command::Reload);
    if let Some(settings) = settings {
        let path = get_config_path(&app).await;
        let mut config = get_app_config(&path).await;
        config.import(&settings);
        let playback = config.playback.clone();
        running.handle.send(Command::ApplySettings(playback));
        running.handle.send(Command::SetVolume(settings.volume));
        running
            .handle
            .send(Command::SelectAlbum(settings.selected_album));
        if !set_app_config(&path, config).await {
            return Err("the library was imported, but its settings couldn't be saved".into());
        }
    }
    changed(&app).await;
    Ok(report)
}

// Albums

/// Returns the id of the new album.
#[tauri::command]
pub async fn create_album(
    name: String,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<i64, String> {
    let running = service.running().await?;
    let created = running.library.create_album(&checked_name(&name)?).await;
    let id = created.map_err(|e| e.to_string())?;
    running.handle.send(Command::Reload);
    changed(&app).await;
    Ok(id)
}

#[tauri::command]
pub async fn rename_album(
    id: i64,
    name: String,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let renamed = library.rename_album(id, &checked_name(&name)?).await;
    renamed.map_err(|e| e.to_string())?;
    changed(&app).await;
    Ok(())
}

/// Deletes the album with its queues. The tracks stay in the library, and the files aren't touched.
#[tauri::command]
pub async fn delete_album(
    id: i64,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let running = service.running().await?;
    let albums = running.library.albums().await.map_err(|e| e.to_string())?;
    if albums.len() < 2 {
        return Err("the last album can't be deleted".into());
    }
    let deleted = running.library.delete_album(id).await;
    deleted.map_err(|e| e.to_string())?;
    running.handle.send(Command::Reload);
    changed(&app).await;
    Ok(())
}

fn checked_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("the name is empty".into());
    }
    Ok(name.to_string())
}

// Track information

#[tauri::command]
pub async fn track_details(
    track_id: i64,
    service: State<'_, PlayerService>,
) -> Result<TrackDetailsRow, String> {
    let library = service.running().await?.library;
    let details = library.track_details(TrackId(track_id)).await;
    let details = details.map_err(|e| e.to_string())?;
    let path = Path::new(&details.path);
    let metadata = tokio::fs::metadata(path).await.ok();
    let size = metadata.as_ref().map_or(0, |m| m.len());
    let read_only = metadata.is_some_and(|m| m.permissions().readonly());
    let (file, file_error) = match read_tags(path).await {
        Ok((tags, audio)) => (
            Some(FileDetails {
                tags,
                audio,
                size,
                read_only,
            }),
            None,
        ),
        Err(error) => (None, Some(error.to_string())),
    };
    Ok(TrackDetailsRow {
        details,
        file,
        file_error,
    })
}

/// Changes the information in the library. The file isn't changed.
#[tauri::command]
pub async fn set_track_info(
    track_id: i64,
    info: TrackInfo,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let saved = library.set_track_info(TrackId(track_id), &info).await;
    saved.map_err(|e| e.to_string())?;
    changed(&app).await;
    Ok(())
}

/// Changes the tags in the file and the information in the library.
#[tauri::command]
pub async fn set_file_tags(
    track_id: i64,
    tags: FileTags,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let saved = library.set_file_tags(TrackId(track_id), &tags).await;
    saved.map_err(|e| e.to_string())?;
    changed(&app).await;
    Ok(())
}

/// The bytes of the image, or nothing if the track doesn't have one.
#[tauri::command]
pub async fn track_image(
    track_id: i64,
    service: State<'_, PlayerService>,
) -> Result<Response, String> {
    let library = service.running().await?.library;
    // A file whose tags can't be read doesn't have an image to show either.
    let image = library.track_image(TrackId(track_id)).await;
    Ok(Response::new(image.ok().flatten().unwrap_or_default()))
}

/// Shows another image for the track, or the one in the file if the path is `None`.
#[tauri::command]
pub async fn set_track_image(
    track_id: i64,
    path: Option<PathBuf>,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let saved = library.set_track_image(TrackId(track_id), path.as_deref());
    saved.await.map_err(|e| e.to_string())?;
    let _ = app.emit("track-image-changed", track_id);
    Ok(())
}

// Saved queues

#[tauri::command]
pub async fn saved_queues(
    album_id: i64,
    service: State<'_, PlayerService>,
) -> Result<Vec<SavedQueueRow>, String> {
    let library = service.running().await?.library;
    let queues = library.saved_queues(album_id).await;
    let row = |queue: amp_library::SavedQueue| SavedQueueRow {
        id: queue.id,
        name: queue.name,
        created_at: queue.created_at,
        track_count: queue.track_count,
    };
    Ok(queues
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(row)
        .collect())
}

#[tauri::command]
pub async fn saved_queue_items(
    id: i64,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<Vec<SavedQueueItemRow>, String> {
    let library = service.running().await?.library;
    let config = get_app_config(&get_config_path(&app).await).await;
    let names = config.names.settings();
    let items = library.saved_queue_items(id).await;
    let row = |item: &amp_library::SavedQueueItem| SavedQueueItemRow {
        track_id: item.track_id.0,
        name: track_name(
            &NameParts {
                artist: item.artist.as_deref(),
                album: item.album.as_deref(),
                track_number: item.track_number.as_deref(),
                title: item.title.as_deref(),
                year: item.year.as_deref(),
                custom_name: item.custom_name.as_deref(),
                path: &item.path,
            },
            &names,
        ),
        state: item.state,
        in_album: item.in_album,
    };
    Ok(items.map_err(|e| e.to_string())?.iter().map(row).collect())
}

/// Saves the queue or the alternate queue of the album with a name.
#[tauri::command]
pub async fn create_saved_queue(
    album_id: i64,
    kind: QueueKind,
    name: String,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let name = checked_name(&name)?;
    // The player saves every change of the queues.
    let queue = library.queue(album_id, kind).await;
    let queue = queue.map_err(|e| e.to_string())?;
    if queue.is_empty() {
        return Err("the queue is empty".into());
    }
    let saved = library.create_saved_queue(album_id, &name, &queue).await;
    saved.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn rename_saved_queue(
    id: i64,
    name: String,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let renamed = library.rename_saved_queue(id, &checked_name(&name)?).await;
    renamed.map_err(|e| e.to_string())
}

/// Replaces the tracks of a saved queue.
#[tauri::command]
pub async fn change_saved_queue(
    id: i64,
    track_ids: Vec<TrackId>,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let library = service.running().await?.library;
    let changed = library.change_saved_queue(id, &track_ids).await;
    changed.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_saved_queue(id: i64, service: State<'_, PlayerService>) -> Result<(), String> {
    let library = service.running().await?.library;
    let deleted = library.delete_saved_queue(id).await;
    deleted.map_err(|e| e.to_string())
}

// Information for the preferences

async fn current_tracks(service: &PlayerService) -> Result<Vec<AlbumTrack>, String> {
    let running = service.running().await?;
    let album = running.handle.state.borrow().album_id;
    match album {
        Some(id) => {
            let tracks = running.library.album_tracks(id).await;
            tracks.map_err(|e| e.to_string())
        }
        None => Ok(Vec::new()),
    }
}

/// How many playable tracks of the current album are in each group of the random selection, in the
/// order of the shares.
#[tauri::command]
pub async fn group_sizes(service: State<'_, PlayerService>) -> Result<[usize; 4], String> {
    let tracks = current_tracks(&service).await?;
    let candidates: Vec<_> = tracks.iter().map(AlbumTrack::candidate).collect();
    Ok(selection::group_sizes(&candidates))
}

/// The names of some tracks of the current album with other settings.
#[tauri::command]
pub async fn preview_names(
    names: NameConfig,
    service: State<'_, PlayerService>,
) -> Result<NamePreview, String> {
    let tracks = current_tracks(&service).await?;
    let settings = names.settings();
    // Tracks from different parts of the album are more useful than those of one folder.
    let step = (tracks.len() / PREVIEW_COUNT).max(1);
    let shown = tracks.iter().step_by(step).take(PREVIEW_COUNT);
    Ok(NamePreview {
        names: shown
            .map(|track| track_name(&name_parts(track), &settings))
            .collect(),
        unknown: settings.template.unknown_names().to_vec(),
    })
}

const PREVIEW_COUNT: usize = 5;
