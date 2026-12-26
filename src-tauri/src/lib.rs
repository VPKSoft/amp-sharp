use config::{get_app_config, get_config_path, set_app_config, AppConfig};

mod config;
mod library;
mod player;
pub mod relaunch;

#[tokio::main]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub async fn run() {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        tauri::Builder::default()
            .plugin(tauri_plugin_os::init())
            .plugin(tauri_plugin_dialog::init())
            .manage(library::SearchCache::default())
            .plugin(tauri_plugin_process::init())
            .plugin(tauri_plugin_shell::init())
            .plugin(tauri_plugin_updater::Builder::default().build())
            .invoke_handler(tauri::generate_handler![
                load_settings,
                save_settings,
                schedule_relaunch_after_update,
                player::player_command,
                player::player_state,
                player::watch_spectrum,
                player::unwatch_spectrum,
                library::albums,
                library::album_tracks,
                library::search_tracks,
                library::rename_track,
                library::remove_tracks,
                library::import_source,
                library::import_library,
            ])
            .setup(player::set_up)
            .build(tauri::generate_context!())
            .expect("error while running tauri application")
            .run(player::on_run_event);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        tauri::Builder::default()
            .plugin(tauri_plugin_process::init())
            .plugin(tauri_plugin_shell::init())
            .plugin(tauri_plugin_updater::Builder::default().build())
            .plugin(tauri_plugin_os::init())
            .plugin(tauri_plugin_dialog::init())
            .manage(library::SearchCache::default())
            // The frontend restores the window state only when the "save window state" setting is enabled,
            // so the plugin must not restore it automatically when the window is created.
            .plugin(
                tauri_plugin_window_state::Builder::default()
                    .skip_initial_state("main")
                    .build(),
            )
            .invoke_handler(tauri::generate_handler![
                load_settings,
                save_settings,
                schedule_relaunch_after_update,
                player::player_command,
                player::player_state,
                player::watch_spectrum,
                player::unwatch_spectrum,
                library::albums,
                library::album_tracks,
                library::search_tracks,
                library::rename_track,
                library::remove_tracks,
                library::import_source,
                library::import_library,
            ])
            .setup(player::set_up)
            .build(tauri::generate_context!())
            .expect("error while running tauri application")
            .run(player::on_run_event);
    }
}

/// Loads the application settings requested by the frontend.
///
/// # Returns
/// Application settings.
#[tauri::command(async)]
async fn load_settings(app_handle: tauri::AppHandle) -> AppConfig {
    let cfg_path = get_config_path(&app_handle).await;
    get_app_config(&cfg_path).await
}

/// Saves the settings passed from the frontend.
///
/// # Arguments
///
/// `config` - the application configuration.
///
/// # Returns
/// `true` if the settings were saved successfully; `false` otherwise.
#[tauri::command(async)]
async fn save_settings(config: AppConfig, app_handle: tauri::AppHandle) -> bool {
    let cfg_path = get_config_path(&app_handle).await;
    let playback = config.playback.clone();
    let saved = set_app_config(&cfg_path, config).await;
    if saved {
        player::apply_settings(&app_handle, playback).await;
    }
    saved
}

/// Starts a watcher that relaunches the application once the update is installed. The frontend
/// calls this right before installing the update, which exits the application on Windows.
#[tauri::command]
fn schedule_relaunch_after_update() -> Result<(), String> {
    relaunch::schedule_after_update()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_old_version_are_taken() {
        let old = amp_library::old_settings::parse(
            r#"{"Locale": "fi-FI", "DisplayAudioVisualization": false,
                "TrackNamingMinimumTitleLength": 9}"#,
        )
        .unwrap();
        let mut config = AppConfig::default();
        config.import(&old);
        assert_eq!(config.names.settings(), old.names);
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["locale"], "fi");
        assert_eq!(json["show_visualizer"], false);
        // A config file without the new settings still loads.
        let config: AppConfig = serde_json::from_str(r#"{"locale": "fi"}"#).unwrap();
        assert_eq!(config.names.settings(), Default::default());
    }
}
