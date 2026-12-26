//! Reading the `settings.json` of the .NET version.

use amp_core::{
    order::OrderSettings,
    quiet_hours::{QuietHourSettings, QuietMode},
    selection::SelectionSettings,
    track_name::NameSettings,
};
use serde::Deserialize;

/// The old settings that the new version also has. The randomization and the track names work in
/// another way now, so the old randomization values and name formulas are replaced with the new
/// defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSettings {
    pub order: OrderSettings,
    pub quiet_hours: QuietHourSettings,
    pub names: NameSettings,
    pub volume: f64,
    pub locale: String,
    pub selected_album: i64,
    pub retry_count: u32,
    pub show_visualizer: bool,
    pub check_updates: bool,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct OldSettings {
    biased_random: bool,
    stack_queue_random_percentage: u32,
    quiet_hours: bool,
    quiet_hours_from: String,
    quiet_hours_to: String,
    quiet_hours_pause: bool,
    quiet_hours_volume_percentage: f64,
    master_volume: f64,
    locale: String,
    selected_album: i64,
    playback_retry_count: u32,
    track_naming_fallback_to_file_name_when_no_letters: bool,
    track_naming_minimum_title_length: usize,
    display_audio_visualization: bool,
    auto_check_updates: bool,
}

/// The defaults of the old version.
impl Default for OldSettings {
    fn default() -> Self {
        Self {
            biased_random: true,
            stack_queue_random_percentage: 30,
            quiet_hours: false,
            quiet_hours_from: "23:00".into(),
            quiet_hours_to: "08:00".into(),
            quiet_hours_pause: false,
            quiet_hours_volume_percentage: 30.0,
            master_volume: 0.15,
            locale: "en".into(),
            selected_album: 1,
            playback_retry_count: 20,
            track_naming_fallback_to_file_name_when_no_letters: true,
            track_naming_minimum_title_length: 5,
            display_audio_visualization: true,
            auto_check_updates: false,
        }
    }
}

pub fn parse(json: &str) -> serde_json::Result<ImportedSettings> {
    // The file can start with a byte order mark.
    let old: OldSettings = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
    let quiet_default = QuietHourSettings::default();
    Ok(ImportedSettings {
        order: OrderSettings {
            stack_random_percentage: old.stack_queue_random_percentage.min(100),
            selection: SelectionSettings {
                biased: old.biased_random,
                ..Default::default()
            },
            ..Default::default()
        },
        quiet_hours: QuietHourSettings {
            enabled: old.quiet_hours,
            from: old.quiet_hours_from.parse().unwrap_or(quiet_default.from),
            to: old.quiet_hours_to.parse().unwrap_or(quiet_default.to),
            mode: if old.quiet_hours_pause {
                QuietMode::Pause
            } else {
                QuietMode::LowerVolume(old.quiet_hours_volume_percentage)
            },
        },
        names: NameSettings {
            minimum_length: old.track_naming_minimum_title_length,
            require_letters: old.track_naming_fallback_to_file_name_when_no_letters,
            ..Default::default()
        },
        volume: old.master_volume.clamp(0.0, 1.0),
        locale: old.locale,
        selected_album: old.selected_album,
        retry_count: old.playback_retry_count,
        show_visualizer: old.display_audio_visualization,
        check_updates: old.auto_check_updates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_converted() {
        let settings = parse(
            "\u{feff}{\"BiasedRandom\": false, \"BiasedRating\": 80.0, \"QuietHours\": true,
             \"QuietHoursFrom\": \"22:30\", \"QuietHoursTo\": \"wrong\", \"MasterVolume\": 0.4,
             \"TrackNameFormula\": \"    {@F}\", \"SelectedAlbum\": 26, \"Tolerance\": 10.0}",
        )
        .unwrap();
        assert!(!settings.order.selection.biased);
        assert!(settings.quiet_hours.enabled);
        assert_eq!(settings.quiet_hours.from, "22:30".parse().unwrap());
        assert_eq!(settings.quiet_hours.to, "08:00".parse().unwrap());
        assert_eq!(settings.quiet_hours.mode, QuietMode::LowerVolume(30.0));
        // The old formula isn't used.
        assert_eq!(settings.names, NameSettings::default());
        assert_eq!((settings.volume, settings.selected_album), (0.4, 26));
    }

    #[test]
    fn empty_and_invalid_files() {
        assert_eq!(parse("{}").unwrap().order, OrderSettings::default());
        assert!(parse("").is_err());
        assert!(parse("[1").is_err());
    }
}
