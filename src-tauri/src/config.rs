use std::path::PathBuf;

use amp_core::track_name::{NameSettings, Template};
use amp_library::old_settings::ImportedSettings;
use amp_player::PlaybackSettings;
use serde_derive::{Deserialize, Serialize};
use tauri::Manager;
use tokio::fs;

/// How the names of the tracks are formed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NameConfig {
    /// For example `{artist} - {title}`.
    template: String,
    /// Shorter names are replaced with the file name.
    minimum_length: usize,
    /// Names without letters are replaced with the file name.
    require_letters: bool,
}

impl From<&NameSettings> for NameConfig {
    fn from(settings: &NameSettings) -> Self {
        Self {
            template: settings.template.source().to_string(),
            minimum_length: settings.minimum_length,
            require_letters: settings.require_letters,
        }
    }
}

impl Default for NameConfig {
    fn default() -> Self {
        Self::from(&NameSettings::default())
    }
}

impl NameConfig {
    pub fn settings(&self) -> NameSettings {
        NameSettings {
            template: Template::parse(&self.template),
            minimum_length: self.minimum_length,
            require_letters: self.require_letters,
        }
    }
}

/// The software settings.
///
/// Missing fields are filled from [`AppConfig::default`], so config files written by an
/// older version (before a field was added) still load instead of failing.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// The current application locale used by the i18next library
    locale: String,
    /// A value indicating whether the plugin-window-state should be used to remember the previous window state.
    save_window_state: bool,
    /// A value indicating whether to use dark mode with the application.
    dark_mode: bool,
    /// The settings of the player.
    pub playback: PlaybackSettings,
    /// How the names of the tracks are formed.
    pub names: NameConfig,
    /// A value indicating whether to show the visualizer.
    show_visualizer: bool,
    /// A value indicating whether to show the cover image of the playing track.
    show_image: bool,
    /// A value indicating whether to show the ratings in the track list.
    show_rating: bool,
    /// The columns of the track list from left to right.
    columns: Vec<String>,
    /// A value indicating whether a load error occurred.
    error: bool,
    /// An error message if one occurred.
    error_message: String,
}

// The default value for the application configuration.
impl ::std::default::Default for AppConfig {
    fn default() -> Self {
        Self {
            locale: "en".to_string(),
            save_window_state: true,
            error: false,
            error_message: "".to_string(),
            dark_mode: false,
            playback: PlaybackSettings::default(),
            names: NameConfig::default(),
            show_visualizer: true,
            show_image: true,
            show_rating: true,
            columns: ["name", "rating", "queue", "alternate"]
                .map(String::from)
                .to_vec(),
        }
    }
}

impl AppConfig {
    /// Takes the settings of the .NET version.
    pub fn import(&mut self, old: &ImportedSettings) {
        // The old locales can have a region, such as fi-FI.
        let language = old.locale.split('-').next().unwrap_or_default();
        if ["en", "fi"].contains(&language) {
            self.locale = language.to_string();
        }
        self.playback = PlaybackSettings::from(old);
        self.names = NameConfig::from(&old.names);
        self.show_visualizer = old.show_visualizer;
    }

    /// Creates a new AppConfig with the given error message and config path.
    /// # Arguments
    ///
    /// * `emsg` - The error message
    /// * `cfg_path` - The config path
    ///
    /// # Returns
    /// An AppConfig value
    pub fn error(emsg: &str, cfg_path: &str) -> Self {
        Self {
            error_message: format!("{}: '{}'", emsg, cfg_path),
            error: true,
            ..Self::default()
        }
    }
}

/// Gets the application config from a file or default if one doesn't exist.
/// # Arguments
/// * `app_handle` - The tauri application handle
///
/// # Returns
/// An AppConfig value
pub async fn get_app_config(cfg_path: &str) -> AppConfig {
    if !PathBuf::from(cfg_path).exists() {
        let success = set_app_config(cfg_path, AppConfig::default()).await;
        if !success {
            return AppConfig::error("Failed to save default config", cfg_path);
        }
    }

    match fs::read(cfg_path).await {
        // The vector to string
        Ok(v) => match String::from_utf8(v) {
            Ok(v) => match serde_json::from_str(v.as_str()) {
                Ok(config) => config,
                Err(e) => AppConfig::error(&e.to_string(), cfg_path),
            },
            Err(e) => AppConfig::error(&e.to_string(), cfg_path),
        },
        Err(e) => AppConfig::error(&e.to_string(), cfg_path),
    }
}

/// Saves the application config to a settings file using confy. The file format is TOML.
/// # Arguments
///
/// * `app_handle` - The tauri application handle
/// * `config` - the application configuration value.
///
/// # Returns
/// `true` if the config was successfully saved; `false` otherwise.
pub async fn set_app_config(cfg_path: &str, mut config: AppConfig) -> bool {
    // The error fields describe a load result; never persist them.
    config.error = false;
    config.error_message = String::new();

    match serde_json::to_string(&config) {
        Ok(v) => fs::write(cfg_path, v).await.is_ok(),
        Err(_) => false,
    }
}

/// Gets the application config path.
///
/// # Arguments
///
/// * `app_handle` - The tauri application handle
///
/// # Returns
/// The application config path
pub async fn get_config_path(app_handle: &tauri::AppHandle) -> String {
    let binding = match app_handle.path().app_config_dir() {
        Ok(mut v) => {
            if !v.exists() {
                // A failure surfaces later when the config file is read or written.
                let _ = fs::create_dir_all(&v).await;
            }
            v.push("config.json");
            v
        }
        Err(_) => {
            return "".to_string();
        }
    };

    let app_data_dir = match binding.to_str() {
        Some(v) => v,
        None => {
            return "".to_string();
        }
    };

    app_data_dir.to_string()
}
