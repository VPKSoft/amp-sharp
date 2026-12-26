//! Pausing the playback or lowering the volume at certain times of the day.

use std::{fmt, str::FromStr};

/// A time of day in minutes after midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    pub fn new(hour: u16, minute: u16) -> Option<Self> {
        (hour < 24 && minute < 60).then_some(Self(hour * 60 + minute))
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// Reads a time in the form `23:00`.
impl FromStr for TimeOfDay {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let number = |text: &str| {
            let valid = (1..=2).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
            valid.then(|| text.parse().ok()).flatten()
        };
        text.trim()
            .split_once(':')
            .and_then(|(hour, minute)| Self::new(number(hour)?, number(minute)?))
            .ok_or_else(|| format!("invalid time: {text}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuietMode {
    Pause,
    /// Lowers the volume by this many percent.
    LowerVolume(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuietHourSettings {
    pub enabled: bool,
    /// The first quiet minute.
    pub from: TimeOfDay,
    /// The first minute that isn't quiet. When this is before `from`, the quiet hours last over
    /// midnight. When they are the same, there are no quiet hours.
    pub to: TimeOfDay,
    pub mode: QuietMode,
}

impl Default for QuietHourSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            from: TimeOfDay(23 * 60),
            to: TimeOfDay(8 * 60),
            mode: QuietMode::LowerVolume(30.0),
        }
    }
}

impl QuietHourSettings {
    pub fn is_quiet(&self, now: TimeOfDay) -> bool {
        self.enabled
            && if self.from <= self.to {
                self.from <= now && now < self.to
            } else {
                self.from <= now || now < self.to
            }
    }

    /// Multiply the volume by this when playing. The volume set by the user isn't changed, so there
    /// is nothing to restore when the quiet hours end.
    pub fn volume_factor(&self, now: TimeOfDay) -> f64 {
        match self.mode {
            QuietMode::LowerVolume(percentage) if self.is_quiet(now) => {
                1.0 - percentage.clamp(0.0, 100.0) / 100.0
            }
            _ => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
}

/// Pauses the playback when the quiet hours start and resumes it when they end.
#[derive(Debug, Clone, Default)]
pub struct QuietHours {
    pausing: bool,
    /// The playback was paused by this, not by the user.
    paused: bool,
}

impl QuietHours {
    /// Call this regularly, and when the settings change. Do the returned action.
    pub fn update(
        &mut self,
        settings: &QuietHourSettings,
        now: TimeOfDay,
        playing: bool,
    ) -> Option<Action> {
        let pausing = settings.mode == QuietMode::Pause && settings.is_quiet(now);
        let changed = pausing != self.pausing;
        self.pausing = pausing;
        if !changed {
            return None;
        }
        if pausing {
            self.paused = playing;
            return playing.then_some(Action::Pause);
        }
        (std::mem::take(&mut self.paused) && !playing).then_some(Action::Resume)
    }

    /// Call this when the user plays, pauses or stops. The user's choice is then left as it is.
    pub fn user_changed_playback(&mut self) {
        self.paused = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> TimeOfDay {
        text.parse().unwrap()
    }

    fn settings(from: &str, to: &str, mode: QuietMode) -> QuietHourSettings {
        QuietHourSettings {
            enabled: true,
            from: time(from),
            to: time(to),
            mode,
        }
    }

    /// Checks every minute of the day against the quiet hours of the day.
    fn check(from: &str, to: &str, quiet: impl Fn(u16) -> bool) {
        let settings = settings(from, to, QuietMode::Pause);
        for hour in 0..24 {
            for minute in 0..60 {
                let now = TimeOfDay::new(hour, minute).unwrap();
                assert_eq!(settings.is_quiet(now), quiet(hour), "{hour}:{minute}");
            }
        }
    }

    // The next two tests are ported from QuietHours.cs.

    #[test]
    fn nice_neighbor() {
        check("23:00", "09:00", |hour| !(9..23).contains(&hour));
    }

    #[test]
    fn day_sleeper() {
        check("07:00", "17:00", |hour| (7..17).contains(&hour));
    }

    #[test]
    fn same_start_and_end_is_never_quiet() {
        check("12:00", "12:00", |_| false);
    }

    #[test]
    fn disabled_is_never_quiet() {
        let settings = QuietHourSettings {
            enabled: false,
            ..Default::default()
        };
        assert!(!settings.is_quiet(time("23:30")));
        assert_eq!(settings.volume_factor(time("23:30")), 1.0);
    }

    #[test]
    fn times() {
        assert_eq!(time("23:05"), TimeOfDay(23 * 60 + 5));
        assert_eq!(time(" 8:00 "), time("08:00"));
        for invalid in [
            "", "24:00", "12:60", "12", "12:", ":", "+1:00", "12:000", "a:b", "1:2:3",
        ] {
            assert!(invalid.parse::<TimeOfDay>().is_err(), "{invalid}");
        }
    }

    /// In the old version quiet hours over midnight never took effect, and the volume wasn't
    /// restored when they ended.
    #[test]
    fn the_volume_is_lowered_only_during_quiet_hours() {
        let settings = QuietHourSettings {
            enabled: true,
            ..Default::default()
        };
        for (now, factor) in [
            ("22:59", 1.0),
            ("23:00", 0.7),
            ("03:00", 0.7),
            ("07:59", 0.7),
            ("08:00", 1.0),
        ] {
            assert_eq!(settings.volume_factor(time(now)), factor, "{now}");
        }
    }

    #[test]
    fn the_volume_factor_stays_in_range() {
        for (percentage, factor) in [(-10.0, 1.0), (0.0, 1.0), (100.0, 0.0), (500.0, 0.0)] {
            let settings = settings("23:00", "08:00", QuietMode::LowerVolume(percentage));
            assert_eq!(settings.volume_factor(time("00:00")), factor);
        }
    }

    #[test]
    fn playback_is_paused_once_and_resumed() {
        let settings = settings("23:00", "08:00", QuietMode::Pause);
        let mut quiet = QuietHours::default();
        assert_eq!(quiet.update(&settings, time("22:59"), true), None);
        assert_eq!(
            quiet.update(&settings, time("23:00"), true),
            Some(Action::Pause)
        );
        assert_eq!(quiet.update(&settings, time("23:01"), false), None);
        assert_eq!(
            quiet.update(&settings, time("08:00"), false),
            Some(Action::Resume)
        );
        assert_eq!(quiet.update(&settings, time("08:01"), true), None);
    }

    #[test]
    fn playback_that_was_not_on_is_not_started() {
        let settings = settings("23:00", "08:00", QuietMode::Pause);
        let mut quiet = QuietHours::default();
        assert_eq!(quiet.update(&settings, time("23:00"), false), None);
        assert_eq!(quiet.update(&settings, time("08:00"), false), None);
    }

    #[test]
    fn the_choice_of_the_user_wins() {
        let settings = settings("23:00", "08:00", QuietMode::Pause);
        let mut quiet = QuietHours::default();
        quiet.update(&settings, time("23:00"), true);
        quiet.user_changed_playback();
        // The user started the playback again; it isn't paused a second time.
        assert_eq!(quiet.update(&settings, time("23:01"), true), None);
        // Then the user paused it, so it isn't resumed either.
        quiet.user_changed_playback();
        assert_eq!(quiet.update(&settings, time("08:00"), false), None);
    }

    #[test]
    fn turning_quiet_hours_off_resumes() {
        let mut settings = settings("23:00", "08:00", QuietMode::Pause);
        let mut quiet = QuietHours::default();
        quiet.update(&settings, time("23:00"), true);
        settings.enabled = false;
        assert_eq!(
            quiet.update(&settings, time("23:01"), false),
            Some(Action::Resume)
        );
    }
}
