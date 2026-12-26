//! The last played files.

use std::collections::{HashSet, VecDeque};

use crate::TrackId;

/// The last played files, so that the random selection can avoid them. A file is forgotten when
/// enough other files have been played after it.
///
/// This has files instead of the tracks of one album, so a file is avoided in every album.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory(VecDeque<TrackId>);

impl Memory {
    /// The number of files that are remembered. [`crate::selection::SelectionSettings::memory`]
    /// tells how many of them are avoided.
    pub const CAPACITY: usize = 500;

    /// Creates a memory from saved files, the newest one first.
    pub fn new(newest_first: impl IntoIterator<Item = TrackId>) -> Self {
        let mut seen = HashSet::new();
        Self(
            newest_first
                .into_iter()
                .filter(|id| seen.insert(*id))
                .take(Self::CAPACITY)
                .collect(),
        )
    }

    /// Adds a played file, or makes it the newest one again.
    pub fn remember(&mut self, id: TrackId) {
        self.0.retain(|old| *old != id);
        self.0.push_front(id);
        self.0.truncate(Self::CAPACITY);
    }

    /// The files, the newest one first.
    pub fn newest_first(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.0.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_file_is_forgotten_first() {
        let mut memory = Memory::default();
        (0..=500).for_each(|id| memory.remember(TrackId(id)));
        // Playing a file again makes it the newest one without using another place.
        memory.remember(TrackId(300));
        let ids: Vec<_> = memory.newest_first().map(|id| id.0).collect();
        assert_eq!(ids.len(), Memory::CAPACITY);
        assert_eq!((ids[0], ids[1], ids[499]), (300, 500, 1));
        assert_eq!(Memory::new(memory.newest_first()), memory);
    }
}
