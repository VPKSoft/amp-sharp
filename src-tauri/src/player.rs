//! Connects the player to the user interface.
//!
//! The frontend sends commands with [`player_command`] and shows the state it gets in the events
//! `player-state`, `player-position` and `player-notice`.

use std::{error::Error, sync::mpsc, time::Duration};

use amp_library::Library;
use amp_player::{engine::Engine, start, Command, Handle, Notice, PlaybackSettings, Player};
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::{mpsc::unbounded_channel, watch};

use crate::config::{get_app_config, get_config_path};

/// The player, or the reason why it couldn't be started. `None` until it is known.
type Startup = Option<Result<Handle, String>>;

pub struct PlayerService(watch::Receiver<Startup>);

impl PlayerService {
    /// Waits until the player has started.
    async fn handle(&self) -> Result<Handle, String> {
        let mut startup = self.0.clone();
        let started = startup.wait_for(Option::is_some).await;
        let started = started.map_err(|_| "the player couldn't be started")?;
        started
            .clone()
            .unwrap_or_else(|| Err("the player isn't running".into()))
    }
}

/// Starts the player in the background, so the window doesn't wait for the library.
pub fn set_up(app: &mut App) -> Result<(), Box<dyn Error>> {
    let (sender, receiver) = watch::channel(None);
    app.manage(PlayerService(receiver));
    let app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let handle = start_player(&app).await.map_err(|error| error.to_string());
        let _ = sender.send(Some(handle));
    });
    Ok(())
}

async fn start_player(app: &AppHandle) -> Result<Handle, Box<dyn Error + Send + Sync>> {
    let folder = app.path().app_data_dir()?;
    tokio::fs::create_dir_all(&folder).await?;
    let library = Library::open(&folder.join(amp_library::backup::DATABASE)).await?;
    let settings = get_app_config(&get_config_path(app).await).await.playback;

    let (audio_events, audio_receiver) = unbounded_channel();
    let (notices, mut notice_receiver) = unbounded_channel();
    let engine = Engine::start(audio_events);
    let state_path = folder.join("state.json");
    let player = Player::new(
        library.clone(),
        engine,
        settings,
        state_path,
        notices.clone(),
    )
    .await?;
    let handle = start(player, audio_receiver);

    forward(app, "player-state", handle.state.clone());
    forward(app, "player-position", handle.position.clone());
    let notice_app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(notice) = notice_receiver.recv().await {
            let _ = notice_app.emit("player-notice", &notice);
            if notice == Notice::Quit {
                notice_app.exit(0);
            }
        }
    });

    // Files can have been removed or returned while the application was closed.
    let checked = handle.clone();
    tauri::async_runtime::spawn(async move {
        match library.check_files().await {
            Ok(_) => checked.send(Command::Reload),
            Err(error) => {
                let _ = notices.send(Notice::LibraryError(error.to_string()));
            }
        }
    });
    Ok(handle)
}

/// Sends every change to the frontend.
fn forward<T: serde::Serialize + Clone + Send + Sync + 'static>(
    app: &AppHandle,
    event: &'static str,
    mut values: watch::Receiver<T>,
) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while values.changed().await.is_ok() {
            let value = values.borrow_and_update().clone();
            let _ = app.emit(event, value);
        }
    });
}

/// Saves the state of the player before the application closes.
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    if !matches!(event, RunEvent::Exit) {
        return;
    }
    let startup = app.state::<PlayerService>().0.borrow().clone();
    if let Some(Ok(handle)) = startup {
        // This is called inside an asynchronous runtime, so the player is waited in another one.
        let (done, wait) = mpsc::channel();
        tauri::async_runtime::spawn(async move {
            handle.shut_down().await;
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_secs(3));
    }
}

pub async fn apply_settings(app: &AppHandle, settings: PlaybackSettings) {
    if let Ok(handle) = app.state::<PlayerService>().handle().await {
        handle.send(Command::ApplySettings(settings));
    }
}

/// Runs a command of the player. The result comes as events.
#[tauri::command]
pub async fn player_command(
    command: Command,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    service.handle().await?.send(command);
    Ok(())
}

/// The state of the player, for showing it before the first event.
#[tauri::command]
pub async fn player_state(service: State<'_, PlayerService>) -> Result<amp_player::State, String> {
    let handle = service.handle().await?;
    let state = handle.state.borrow().clone();
    Ok(state)
}
