//! Decides which track plays next.

use rand::Rng;

use crate::{
    memory::Memory,
    queue::Queue,
    selection::{select, Candidate, SelectionSettings},
    AlbumTrackId,
};

#[derive(Debug, Clone, PartialEq)]
pub struct OrderSettings {
    /// Random order when the queue is empty. Otherwise the tracks play in the order of the list.
    pub shuffle: bool,
    /// Played tracks go back to the end of the queue.
    pub stack_mode: bool,
    /// How many percent of the queue gets a new order after each track in stack mode.
    pub stack_random_percentage: u32,
    pub selection: SelectionSettings,
}

impl Default for OrderSettings {
    fn default() -> Self {
        Self {
            shuffle: true,
            stack_mode: false,
            stack_random_percentage: 30,
            selection: SelectionSettings::default(),
        }
    }
}

/// Why a track was chosen. This decides which play counter is increased.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Queue,
    Shuffle,
    Sequential,
}

/// Chooses the next track and updates the queue.
///
/// `tracks` has the tracks of the album in the order of the list, `previous` is the track that
/// was played last, and `memory` has the last played files. Returns `None` if the album has nothing
/// playable.
pub fn next_track(
    tracks: &[Candidate],
    queue: &mut Queue,
    previous: Option<AlbumTrackId>,
    memory: &Memory,
    settings: &OrderSettings,
    rng: &mut (impl Rng + ?Sized),
) -> Option<(AlbumTrackId, Source)> {
    let playable = |id| tracks.iter().any(|t| t.id == id && t.playable);
    let queued = if settings.stack_mode {
        queue.next_in_stack_mode(settings.stack_random_percentage, playable, rng)
    } else {
        queue.next(playable)
    };
    if let Some(id) = queued {
        return Some((id, Source::Queue));
    }
    if settings.shuffle {
        let id = select(tracks, memory, &settings.selection, rng)?;
        return Some((id, Source::Shuffle));
    }
    // Continue after the previous track, and from the start after the last one.
    let previous = previous.and_then(|id| tracks.iter().position(|t| t.id == id));
    let (before, after) = tracks.split_at(previous.map_or(0, |i| i + 1));
    let next = after.iter().chain(before).find(|t| t.playable)?;
    Some((next.id, Source::Sequential))
}

#[cfg(test)]
mod tests {
    use rand::{rngs::StdRng, SeedableRng};

    use super::*;
    use crate::TrackId;

    fn tracks(count: i64) -> Vec<Candidate> {
        (1..=count)
            .map(|id| Candidate::new(AlbumTrackId(id), TrackId(id)))
            .collect()
    }

    fn sequential() -> OrderSettings {
        OrderSettings {
            shuffle: false,
            ..Default::default()
        }
    }

    fn next(
        tracks: &[Candidate],
        queue: &mut Queue,
        previous: Option<i64>,
        settings: &OrderSettings,
    ) -> Option<(i64, Source)> {
        let mut rng = StdRng::seed_from_u64(1);
        let memory = Memory::new(previous.map(TrackId));
        let previous = previous.map(AlbumTrackId);
        next_track(tracks, queue, previous, &memory, settings, &mut rng).map(|(id, s)| (id.0, s))
    }

    fn play_in_order(tracks: &[Candidate], count: usize) -> Vec<i64> {
        let mut played: Vec<i64> = Vec::new();
        for _ in 0..count {
            let previous = played.last().copied();
            let next = next(tracks, &mut Queue::default(), previous, &sequential()).unwrap();
            assert_eq!(next.1, Source::Sequential);
            played.push(next.0);
        }
        played
    }

    /// The shuffle button did nothing in the old version.
    #[test]
    fn shuffle_can_be_turned_off() {
        assert_eq!(play_in_order(&tracks(3), 7), [1, 2, 3, 1, 2, 3, 1]);
        let next = next(
            &tracks(3),
            &mut Queue::default(),
            Some(1),
            &OrderSettings::default(),
        );
        assert_eq!(next.unwrap().1, Source::Shuffle);
    }

    #[test]
    fn sequential_order_skips_unplayable_tracks() {
        let mut tracks = tracks(4);
        tracks[0].playable = false;
        tracks[2].playable = false;
        assert_eq!(play_in_order(&tracks, 4), [2, 4, 2, 4]);
    }

    #[test]
    fn the_queue_goes_first() {
        let tracks = tracks(5);
        let mut queue = Queue::default();
        // The last one isn't in the album.
        queue.append(&[4, 2, 99].map(AlbumTrackId));
        let mut next = |previous| next(&tracks, &mut queue, Some(previous), &sequential());
        assert_eq!(next(1), Some((4, Source::Queue)));
        assert_eq!(next(4), Some((2, Source::Queue)));
        assert_eq!(next(2), Some((3, Source::Sequential)));
    }

    #[test]
    fn stack_mode_never_leaves_the_queue() {
        let tracks = tracks(5);
        let mut queue = Queue::default();
        queue.append(&[4, 2].map(AlbumTrackId));
        let settings = OrderSettings {
            stack_mode: true,
            ..Default::default()
        };
        for _ in 0..10 {
            let (id, source) = next(&tracks, &mut queue, None, &settings).unwrap();
            assert!([4, 2].contains(&id));
            assert_eq!((source, queue.len()), (Source::Queue, 2));
        }
    }

    #[test]
    fn an_empty_or_unplayable_album_has_no_next_track() {
        let mut tracks = tracks(2);
        tracks.iter_mut().for_each(|t| t.playable = false);
        for tracks in [&[][..], &tracks] {
            for settings in [sequential(), OrderSettings::default()] {
                assert_eq!(next(tracks, &mut Queue::default(), None, &settings), None);
            }
        }
    }
}
