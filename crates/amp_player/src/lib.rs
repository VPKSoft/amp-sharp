//! The player. [`Player`] decides what is played and [`engine::Engine`] plays it.
//!
//! The player gets [`Command`]s and publishes its [`State`]. It doesn't know what sends the
//! commands, and it plays through the [`Audio`] trait, so it can be tested without a sound card.

pub mod decode;
pub mod engine;
mod player;
mod settings;
pub mod spectrum;

use std::path::Path;

pub use player::{
    start, Command, CurrentTrack, Handle, Notice, Player, QueueEdit, QueuePlacement, SavedState,
    State,
};
pub use settings::{PlaybackSettings, QueueFinishAction, QuietHours};

/// Plays one file at a time. The calls return at once and the results come as [`AudioEvent`]s.
pub trait Audio: Send + Sync + 'static {
    /// Starts playing the file. The events of this file have the same `id`.
    fn open(&mut self, id: u64, path: &Path);
    fn play(&mut self);
    fn pause(&mut self);
    /// Closes the file.
    fn stop(&mut self);
    /// Moves to the position in seconds.
    fn seek(&mut self, position: f64);
    /// Sets the volume, where 1 is the original one.
    fn set_volume(&mut self, volume: f64);
    /// The position in seconds.
    fn position(&self) -> f64;
}

#[derive(Debug, Clone, PartialEq)]
pub enum AudioEvent {
    Opened {
        id: u64,
        /// In seconds, if it is known.
        duration: Option<f64>,
    },
    /// The file can't be played.
    Failed {
        id: u64,
        error: String,
    },
    /// The file was played to its end.
    Ended {
        id: u64,
    },
    SeekFailed {
        id: u64,
        error: String,
    },
    /// Playing on the device with this name.
    OutputOpened(String),
    /// There is no usable output device. The playback continues when there is one again.
    OutputLost(String),
}
