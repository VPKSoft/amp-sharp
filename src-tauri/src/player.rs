//! Connects the player to the user interface.
//!
//! The frontend sends commands with [`player_command`] and shows the state it gets in the events
//! `player-state`, `player-position` and `player-notice`. The frames of the visualizer go through
//! their own channel.

use std::{
    error::Error,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex},
    time::Duration,
};

use amp_library::{
    backup::{self, Files, Replacement},
    Library,
};
use amp_player::{
    engine::Engine, spectrum::Spectrum, start, Command, Handle, Notice, PlaybackSettings, Player,
};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    App, AppHandle, Emitter, Manager, RunEvent, State,
};
use tokio::sync::{mpsc::unbounded_channel, watch};

use crate::{
    command_line,
    config::{get_app_config, get_config_path},
    library,
};

#[derive(Clone)]
pub struct Running {
    pub handle: Handle,
    pub library: Library,
    spectrum: Spectrum,
}

/// The player, or the reason why it couldn't be started. `None` until it is known.
type Startup = Option<Result<Running, String>>;

pub struct PlayerService {
    startup: watch::Sender<Startup>,
    /// What went wrong with the command line options, until the frontend asks for it.
    problems: Mutex<Vec<String>>,
}

impl PlayerService {
    /// Waits until the player has started.
    pub async fn running(&self) -> Result<Running, String> {
        let mut startup = self.startup.subscribe();
        let started = startup.wait_for(Option::is_some).await;
        let started = started.map_err(|_| "the player couldn't be started")?;
        started
            .clone()
            .unwrap_or_else(|| Err("the player isn't running".into()))
    }

    fn problem(&self, problem: impl ToString) {
        let mut problems = self.problems.lock().unwrap_or_else(|e| e.into_inner());
        problems.push(problem.to_string());
    }

    pub fn take_problems(&self) -> Vec<String> {
        std::mem::take(&mut *self.problems.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Where the library and the settings are.
pub async fn files(app: &AppHandle) -> Result<Files, String> {
    let folder = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(Files {
        database: folder.join(backup::DATABASE),
        config: PathBuf::from(get_config_path(app).await),
    })
}

/// Starts the player in the background, so the window doesn't wait for the library.
pub fn set_up(app: &mut App) -> Result<(), Box<dyn Error>> {
    app.manage(PlayerService {
        startup: watch::channel(None).0,
        problems: Mutex::default(),
    });
    let app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let service = app.state::<PlayerService>();
        let options = command_line::options();
        if let Some(source) = &options.restore {
            let restored = match files(&app).await {
                Ok(files) => backup::restore(source, &files)
                    .await
                    .map_err(|error| error.to_string()),
                Err(error) => Err(error),
            };
            if let Err(error) = restored {
                service.problem(error);
            }
        }
        let running = start_player(&app).await.map_err(|error| error.to_string());
        if let (Some(target), Ok(running)) = (&options.backup, &running) {
            let saved = match files(&app).await {
                Ok(files) => backup::back_up(&running.library, &files, target)
                    .await
                    .map_err(|error| error.to_string()),
                Err(error) => Err(error),
            };
            if let Err(error) = saved {
                service.problem(error);
            }
        }
        service.startup.send_replace(Some(running));
    });
    Ok(())
}

/// Another copy of the application was started. It gives its options to this one and closes, because
/// two copies would change the same library.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn on_another_start(app: &AppHandle, arguments: Vec<String>, folder: String) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let options = command_line::options_of_another_start(arguments, folder.as_ref());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let service = app.state::<PlayerService>();
        if options.restore.is_some() {
            service.problem("a backup can't be restored from the command line while amp# is open");
        }
        if let Some(target) = &options.backup {
            if let Err(error) = save_backup(&app, target).await {
                service.problem(error);
            }
        }
        let _ = app.emit("startup-problems", ());
    });
}

/// Saves the library and the settings to a zip file.
pub async fn save_backup(app: &AppHandle, target: &Path) -> Result<(), String> {
    let library = app.state::<PlayerService>().running().await?.library;
    let saved = backup::back_up(&library, &files(app).await?, target).await;
    saved.map_err(|error| error.to_string())
}

/// Takes another library into use. If that fails, the current one continues.
pub async fn replace_library(app: &AppHandle, replacement: Replacement) -> Result<(), String> {
    let service = app.state::<PlayerService>();
    let files = files(app).await?;
    let running = service.running().await?;
    // The commands wait until the player has started again.
    service.startup.send_replace(None);
    running.handle.shut_down().await;
    running.library.close().await;
    let replaced = replacement.finish(&files).map_err(|e| e.to_string());
    let restarted = start_player(app).await.map_err(|error| error.to_string());
    let started = restarted.as_ref().map(|_| ()).map_err(String::clone);
    if let Ok(running) = &restarted {
        let _ = app.emit("player-state", running.handle.state.borrow().clone());
    }
    service.startup.send_replace(Some(restarted));
    let _ = app.emit("player-restarted", ());
    library::changed(app).await;
    replaced.and(started)
}

async fn start_player(app: &AppHandle) -> Result<Running, Box<dyn Error + Send + Sync>> {
    let folder = app.path().app_data_dir()?;
    tokio::fs::create_dir_all(&folder).await?;
    let library = Library::open(&folder.join(amp_library::backup::DATABASE)).await?;
    let settings = get_app_config(&get_config_path(app).await).await.playback;

    let (audio_events, audio_receiver) = unbounded_channel();
    let (notices, mut notice_receiver) = unbounded_channel();
    let engine = Engine::start(audio_events);
    let spectrum = engine.spectrum();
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
    let running = Running {
        handle,
        library,
        spectrum,
    };
    let (checked, app) = (running.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        match checked.library.check_files().await {
            Ok(_) => {
                checked.handle.send(Command::Reload);
                library::changed(&app).await;
            }
            // The library was replaced meanwhile.
            Err(_) if checked.library.is_closed() => {}
            Err(error) => {
                let _ = notices.send(Notice::LibraryError(error.to_string()));
            }
        }
    });
    Ok(running)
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
    let startup = app.state::<PlayerService>().startup.borrow().clone();
    if let Some(Ok(running)) = startup {
        // This is called inside an asynchronous runtime, so the player is waited in another one.
        let (done, wait) = mpsc::channel();
        tauri::async_runtime::spawn(async move {
            running.handle.shut_down().await;
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_secs(3));
    }
}

pub async fn apply_settings(app: &AppHandle, settings: PlaybackSettings) {
    if let Ok(running) = app.state::<PlayerService>().running().await {
        running.handle.send(Command::ApplySettings(settings));
    }
}

/// Runs a command of the player. The result comes as events.
#[tauri::command]
pub async fn player_command(
    command: Command,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    service.running().await?.handle.send(command);
    Ok(())
}

/// The state of the player, for showing it before the first event.
#[tauri::command]
pub async fn player_state(service: State<'_, PlayerService>) -> Result<amp_player::State, String> {
    let handle = service.running().await?.handle;
    let state = handle.state.borrow().clone();
    Ok(state)
}

/// What went wrong with the command line options. Each problem is returned once.
#[tauri::command]
pub async fn startup_problems(service: State<'_, PlayerService>) -> Result<Vec<String>, String> {
    let _ = service.running().await;
    Ok(service.take_problems())
}

/// Starts sending the frames of the visualizer. There is one receiver at a time.
#[tauri::command]
pub async fn watch_spectrum(
    channel: Channel<InvokeResponseBody>,
    service: State<'_, PlayerService>,
) -> Result<(), String> {
    let send = move |frame| {
        let _ = channel.send(InvokeResponseBody::Raw(frame));
    };
    service.running().await?.spectrum.watch(send);
    Ok(())
}

#[tauri::command]
pub async fn unwatch_spectrum(service: State<'_, PlayerService>) -> Result<(), String> {
    service.running().await?.spectrum.unwatch();
    Ok(())
}
