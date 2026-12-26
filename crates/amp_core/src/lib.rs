//! The rules of amp#: what plays next, how the queue changes, when it is quiet, and how tracks are
//! named and found.
//!
//! This crate must not depend on Tauri, audio or the database. The time and the random generator
//! are passed in, so everything here can be tested.

use serde::{Deserialize, Serialize};

pub mod history;
pub mod memory;
pub mod order;
pub mod queue;
pub mod quiet_hours;
pub mod search;
pub mod selection;
pub mod track_name;

/// A track in an album. The same audio file has a different id in each album.
///
/// This and [`TrackId`] are separate types, so they can't be compared by mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AlbumTrackId(pub i64);

/// An audio file in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrackId(pub i64);
