//! The playback settings in the form they are saved.

use amp_core::{
    order::OrderSettings,
    quiet_hours::{QuietHourSettings, QuietMode},
    selection::{SelectionSettings, Shares},
};
use amp_library::old_settings::ImportedSettings;
use serde::{Deserialize, Serialize};

/// What to do after the last track of the queue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueFinishAction {
    /// Continue with the other tracks of the album.
    #[default]
    Continue,
    Stop,
    /// Continue with the stashed queue.
    PopStash,
    /// Close the application.
    Quit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuietHours {
    pub enabled: bool,
    /// In the form 23:00.
    pub from: String,
    pub to: String,
    /// Pause the playback instead of lowering the volume.
    pub pause: bool,
    /// How many percent the volume is lowered.
    pub volume_percentage: f64,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self {
            enabled: false,
            from: "23:00".into(),
            to: "08:00".into(),
            pause: false,
            volume_percentage: 30.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackSettings {
    /// Use the shares in the random selection. Otherwise all tracks are equally likely.
    pub biased: bool,
    /// Percentages for high-rated, finished, new, and low-rated or skipped tracks. Together 100.
    pub shares: [u32; 4],
    /// The number of last played files that aren't selected, 100 to 500.
    pub memory: usize,
    /// How many percent of the queue gets a new order after each track in stack mode.
    pub stack_random_percentage: u32,
    /// A track is skipped if less than this many percent of it was played.
    pub skipped_percentage: f64,
    /// Stop after this many files in a row that can't be played.
    pub retry_count: u32,
    /// The second one is used if the first one is `PopStash` and the stash is empty.
    pub queue_finish_actions: [QueueFinishAction; 2],
    pub quiet_hours: QuietHours,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        let selection = SelectionSettings::default();
        Self {
            biased: selection.biased,
            shares: selection.shares.values(),
            memory: selection.memory,
            stack_random_percentage: OrderSettings::default().stack_random_percentage,
            skipped_percentage: 65.0,
            retry_count: 20,
            queue_finish_actions: Default::default(),
            quiet_hours: QuietHours::default(),
        }
    }
}

impl From<&ImportedSettings> for PlaybackSettings {
    fn from(old: &ImportedSettings) -> Self {
        let quiet = &old.quiet_hours;
        let default = QuietHours::default();
        Self {
            biased: old.order.selection.biased,
            stack_random_percentage: old.order.stack_random_percentage,
            retry_count: old.retry_count,
            quiet_hours: QuietHours {
                enabled: quiet.enabled,
                from: quiet.from.to_string(),
                to: quiet.to.to_string(),
                pause: matches!(quiet.mode, QuietMode::Pause),
                volume_percentage: match quiet.mode {
                    QuietMode::LowerVolume(percentage) => percentage,
                    QuietMode::Pause => default.volume_percentage,
                },
            },
            ..Self::default()
        }
    }
}

impl PlaybackSettings {
    pub(crate) fn order(&self, shuffle: bool, stack_mode: bool) -> OrderSettings {
        let range = SelectionSettings::MEMORY_RANGE;
        OrderSettings {
            shuffle,
            stack_mode,
            stack_random_percentage: self.stack_random_percentage.min(100),
            selection: SelectionSettings {
                biased: self.biased,
                shares: Shares::new(self.shares),
                memory: self.memory.clamp(*range.start(), *range.end()),
            },
        }
    }

    pub(crate) fn quiet_hours(&self) -> QuietHourSettings {
        let default = QuietHourSettings::default();
        QuietHourSettings {
            enabled: self.quiet_hours.enabled,
            from: self.quiet_hours.from.parse().unwrap_or(default.from),
            to: self.quiet_hours.to.parse().unwrap_or(default.to),
            mode: if self.quiet_hours.pause {
                QuietMode::Pause
            } else {
                QuietMode::LowerVolume(self.quiet_hours.volume_percentage)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_the_old_version_are_used() {
        let old = amp_library::old_settings::parse(
            r#"{"BiasedRandom": false, "StackQueueRandomPercentage": 40, "PlaybackRetryCount": 7,
                "QuietHours": true, "QuietHoursFrom": "22:05", "QuietHoursTo": "7:30",
                "QuietHoursVolumePercentage": 60}"#,
        )
        .unwrap();
        let settings = PlaybackSettings::from(&old);
        assert_eq!(settings.quiet_hours(), old.quiet_hours);
        assert_eq!(settings.quiet_hours.from, "22:05");
        assert_eq!(settings.order(true, false), old.order);
        assert_eq!(settings.retry_count, 7);
    }

    #[test]
    fn missing_and_invalid_values_are_usable() {
        let settings: PlaybackSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, PlaybackSettings::default());
        assert_eq!(settings.order(true, false), OrderSettings::default());
        assert_eq!(settings.quiet_hours(), QuietHourSettings::default());

        let settings: PlaybackSettings = serde_json::from_str(
            r#"{"shares": [1, 1, 0, 0], "memory": 7, "stack_random_percentage": 900,
                "queue_finish_actions": ["pop_stash", "quit"], "quiet_hours": {"from": "x"}}"#,
        )
        .unwrap();
        let order = settings.order(true, true);
        assert_eq!(order.selection.shares.values(), [50, 50, 0, 0]);
        assert_eq!(
            (order.selection.memory, order.stack_random_percentage),
            (100, 100)
        );
        assert_eq!(settings.quiet_hours(), QuietHourSettings::default());
    }
}
