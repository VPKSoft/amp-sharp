//! The commands of the user interface for reading and changing the library.
//!
//! The event `library-changed` tells the frontend to read the albums and tracks again.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use amp_core::{
    search::{Query, Searchable},
    track_name::{track_name, NameParts},
    AlbumTrackId, TrackId,
};
use amp_library::{
    files::FileState,
    import::{default_folder, has_old_data, import, ImportReport},
};
use amp_player::Command;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

use crate::{
    config::{get_app_config, get_config_path, set_app_config},
    player::PlayerService,
};

type Tracks = Arc<Vec<(AlbumTrackId, Searchable)>>;

/// The search information of the album that was searched last, so that it isn't read for each letter.
#[derive(Default)]
pub struct SearchCache(Mutex<Option<(i64, Tracks)>>);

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
            name: track_name(
                &NameParts {
                    artist: track.artist.as_deref(),
                    album: track.album.as_deref(),
                    track_number: track.track_number.as_deref(),
                    title: track.title.as_deref(),
                    year: track.year.as_deref(),
                    custom_name: track.custom_name.as_deref(),
                    path: &track.path,
                },
                &names,
            ),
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

/// Imports the library and the settings of the .NET version from its folder or backup.
#[tauri::command]
pub async fn import_library(
    source: String,
    app: AppHandle,
    service: State<'_, PlayerService>,
) -> Result<ImportReport, String> {
    let running = service.running().await?;
    let imported = import(&running.library, Path::new(&source)).await;
    let (report, settings) = imported.map_err(|e| e.to_string())?;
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
