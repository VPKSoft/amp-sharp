//! The queue of an album.

use std::collections::HashSet;

use rand::{seq::SliceRandom, Rng};

use crate::AlbumTrackId;

/// Tracks in playing order. Each track is in the queue at most once.
///
/// The order of the list is the only source of the positions, so they are always 1…n without gaps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue(Vec<AlbumTrackId>);

impl Queue {
    /// Reads saved positions. Positions under 1 mean that the track isn't in the queue.
    pub fn from_positions(positions: impl IntoIterator<Item = (AlbumTrackId, i64)>) -> Self {
        let mut positions: Vec<_> = positions.into_iter().filter(|(_, p)| *p > 0).collect();
        positions.sort_by_key(|(_, position)| *position);
        let mut queue = Self::default();
        queue.append(&positions.into_iter().map(|(id, _)| id).collect::<Vec<_>>());
        queue
    }

    /// The tracks with their positions, starting from 1.
    pub fn positions(&self) -> impl Iterator<Item = (AlbumTrackId, i64)> + '_ {
        self.0.iter().copied().zip(1..)
    }

    pub fn tracks(&self) -> &[AlbumTrackId] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, id: AlbumTrackId) -> bool {
        self.0.contains(&id)
    }

    /// Removes the tracks that are in the queue and adds the others to the end.
    pub fn toggle(&mut self, ids: &[AlbumTrackId]) {
        let added = self.not_queued(ids);
        self.remove(ids);
        self.0.extend(added);
    }

    /// Moves or adds the tracks to the start, in the given order.
    pub fn put_first(&mut self, ids: &[AlbumTrackId]) {
        self.remove(ids);
        self.insert(ids);
    }

    /// Adds the tracks to the end. Those already in the queue keep their places.
    pub fn append(&mut self, ids: &[AlbumTrackId]) {
        let added = self.not_queued(ids);
        self.0.extend(added);
    }

    /// Adds the tracks to the start. Those already in the queue keep their places.
    pub fn insert(&mut self, ids: &[AlbumTrackId]) {
        let added = self.not_queued(ids);
        self.0.splice(0..0, added);
    }

    /// Moves the queued tracks to the start. They keep their order.
    pub fn move_to_start(&mut self, ids: &[AlbumTrackId]) {
        let ids = set(ids);
        self.0.sort_by_key(|id| !ids.contains(id));
    }

    /// Moves the queued tracks to the end. They keep their order.
    pub fn move_to_end(&mut self, ids: &[AlbumTrackId]) {
        let ids = set(ids);
        self.0.sort_by_key(|id| ids.contains(id));
    }

    pub fn remove(&mut self, ids: &[AlbumTrackId]) {
        let ids = set(ids);
        self.0.retain(|id| !ids.contains(id));
    }

    /// Empties the queue and returns its tracks, for example to put them into the stash.
    pub fn take(&mut self) -> Vec<AlbumTrackId> {
        std::mem::take(&mut self.0)
    }

    /// Changes the order of the queue. If at least two of the `selected` tracks are in the queue,
    /// only they change places with each other.
    pub fn scramble(&mut self, selected: &[AlbumTrackId], rng: &mut (impl Rng + ?Sized)) {
        let selected = set(selected);
        let mut places: Vec<usize> = (0..self.0.len())
            .filter(|i| selected.contains(&self.0[*i]))
            .collect();
        if places.len() < 2 {
            places = (0..self.0.len()).collect();
        }
        let before: Vec<_> = places.iter().map(|i| self.0[*i]).collect();
        let mut after = before.clone();
        after.shuffle(rng);
        if after == before && !after.is_empty() {
            // The user asked for a new order, so don't leave it unchanged.
            after.rotate_left(1);
        }
        for (place, id) in places.into_iter().zip(after) {
            self.0[place] = id;
        }
    }

    /// Takes the next track to play. Tracks before it that aren't `playable` are removed.
    pub fn next(&mut self, playable: impl Fn(AlbumTrackId) -> bool) -> Option<AlbumTrackId> {
        let index = self.0.iter().position(|id| playable(*id));
        self.0
            .drain(..index.map_or(self.0.len(), |i| i + 1))
            .next_back()
            .filter(|_| index.is_some())
    }

    /// Takes the next track to play and puts it back to the end, so the queue never ends. The given
    /// percentage of the other tracks, counted from the end, gets a new random order.
    pub fn next_in_stack_mode(
        &mut self,
        random_percentage: u32,
        playable: impl Fn(AlbumTrackId) -> bool,
        rng: &mut (impl Rng + ?Sized),
    ) -> Option<AlbumTrackId> {
        let index = self.0.iter().position(|id| playable(*id))?;
        let id = self.0.remove(index);
        let randomized = self.0.len() * random_percentage.min(100) as usize / 100;
        let start = self.0.len() - randomized;
        self.0[start..].shuffle(rng);
        self.0.push(id);
        Some(id)
    }

    /// The tracks that aren't in the queue, without duplicates.
    fn not_queued(&self, ids: &[AlbumTrackId]) -> Vec<AlbumTrackId> {
        let mut seen = set(&self.0);
        ids.iter().copied().filter(|id| seen.insert(*id)).collect()
    }
}

/// For fast lookups, because everything in a large album can be selected.
fn set(ids: &[AlbumTrackId]) -> HashSet<AlbumTrackId> {
    ids.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    use rand::{rngs::StdRng, SeedableRng};

    use super::*;

    fn ids<const N: usize>(ids: [i64; N]) -> [AlbumTrackId; N] {
        ids.map(AlbumTrackId)
    }

    fn queue<const N: usize>(tracks: [i64; N]) -> Queue {
        Queue(ids(tracks).to_vec())
    }

    fn rng() -> StdRng {
        StdRng::seed_from_u64(1)
    }

    fn sorted(queue: &Queue) -> Vec<i64> {
        let mut ids: Vec<_> = queue.0.iter().map(|id| id.0).collect();
        ids.sort();
        ids
    }

    #[test]
    fn positions_are_read_and_written_without_gaps() {
        let saved = [(1, 7), (2, 0), (3, 2), (4, -1), (5, 3)].map(|(id, p)| (AlbumTrackId(id), p));
        let queue = Queue::from_positions(saved);
        let positions: Vec<_> = queue.positions().map(|(id, p)| (id.0, p)).collect();
        assert_eq!(positions, [(3, 1), (5, 2), (1, 3)]);
    }

    #[test]
    fn toggle_removes_queued_tracks_and_adds_others() {
        let mut q = queue([1, 2, 3]);
        q.toggle(&ids([2, 5, 4, 5]));
        assert_eq!(q, queue([1, 3, 5, 4]));
    }

    #[test]
    fn put_first_moves_tracks_already_in_the_queue() {
        let mut q = queue([1, 2, 3]);
        q.put_first(&ids([4, 3]));
        assert_eq!(q, queue([4, 3, 1, 2]));
    }

    /// The old version renumbered the existing queue in the order of the track list, and left gaps
    /// for the tracks that were already queued.
    #[test]
    fn inserting_a_saved_queue_keeps_the_order_of_the_existing_one() {
        let mut q = queue([9, 1, 5]);
        q.insert(&ids([3, 1, 2]));
        assert_eq!(q, queue([3, 2, 9, 1, 5]));
        q.append(&ids([8, 9, 7]));
        assert_eq!(q, queue([3, 2, 9, 1, 5, 8, 7]));
    }

    /// Ctrl+PgUp and Ctrl+PgDn.
    #[test]
    fn moving_to_start_and_end_keeps_the_order_of_both_parts() {
        let mut q = queue([1, 2, 3, 4, 5]);
        q.move_to_start(&ids([5, 3, 99]));
        assert_eq!(q, queue([3, 5, 1, 2, 4]));
        q.move_to_end(&ids([1, 3]));
        assert_eq!(q, queue([5, 2, 4, 3, 1]));
    }

    #[test]
    fn a_whole_large_album_can_be_queued() {
        let ids: Vec<_> = (0..50_000).map(AlbumTrackId).collect();
        let mut q = Queue::default();
        q.toggle(&ids);
        q.move_to_end(&ids);
        q.put_first(&ids);
        assert_eq!(q.tracks(), ids);
        q.toggle(&ids);
        assert!(q.is_empty());
    }

    #[test]
    fn take_empties_the_queue() {
        let mut q = queue([2, 1]);
        assert_eq!(q.take(), ids([2, 1]));
        assert!(q.is_empty());
    }

    #[test]
    fn scramble_always_changes_the_order_and_keeps_the_tracks() {
        let mut rng = rng();
        for _ in 0..200 {
            let mut q = queue([1, 2]);
            q.scramble(&[], &mut rng);
            assert_eq!(q, queue([2, 1]));
            let mut q = queue([1, 2, 3, 4, 5]);
            q.scramble(&ids([3]), &mut rng);
            assert_ne!(q, queue([1, 2, 3, 4, 5]));
            assert_eq!(sorted(&q), [1, 2, 3, 4, 5]);
        }
        for mut q in [queue([]), queue([1])] {
            let before = q.clone();
            q.scramble(&[], &mut rng);
            assert_eq!(q, before);
        }
    }

    #[test]
    fn scrambling_a_selection_leaves_the_other_tracks_in_place() {
        let mut rng = rng();
        for _ in 0..200 {
            let mut q = queue([1, 2, 3, 4, 5]);
            q.scramble(&ids([1, 3, 5, 99]), &mut rng);
            assert_eq!((q.0[1].0, q.0[3].0), (2, 4));
            assert_ne!(q, queue([1, 2, 3, 4, 5]));
            assert_eq!(sorted(&q), [1, 2, 3, 4, 5]);
        }
    }

    #[test]
    fn next_consumes_the_queue_and_drops_unplayable_tracks() {
        let mut q = queue([1, 2, 3, 4]);
        let playable = |id: AlbumTrackId| id.0 % 2 == 0;
        assert_eq!(q.next(playable), Some(AlbumTrackId(2)));
        assert_eq!(q, queue([3, 4]));
        assert_eq!(q.next(playable), Some(AlbumTrackId(4)));
        assert_eq!(q.next(playable), None);
        let mut q = queue([1, 3]);
        assert_eq!(q.next(playable), None);
        assert!(q.is_empty());
    }

    /// The old version repeated the same track when the part to randomize was rounded to 0, which
    /// happened with 30 % and at most four tracks.
    #[test]
    fn stack_mode_always_advances() {
        let mut rng = rng();
        for length in 1..=8 {
            for percentage in [0, 1, 30, 99, 100, 200] {
                let mut q = Queue((1..=length).map(AlbumTrackId).collect());
                let before = sorted(&q);
                for _ in 0..20 {
                    let expected = q.0[0];
                    let played = q.next_in_stack_mode(percentage, |_| true, &mut rng);
                    assert_eq!(played, Some(expected));
                    assert_eq!(q.0.last(), Some(&expected));
                    assert!(length == 1 || q.0[0] != expected);
                    assert_eq!(sorted(&q), before);
                }
            }
        }
    }

    #[test]
    fn stack_mode_randomizes_only_the_end() {
        let mut rng = rng();
        let mut changed = false;
        for _ in 0..50 {
            let mut q = queue([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
            q.next_in_stack_mode(30, |_| true, &mut rng);
            assert_eq!(q.0[..7], ids([2, 3, 4, 5, 6, 7, 8]));
            changed |= q.0[7..10] != ids([9, 10, 11]);
        }
        assert!(changed);
    }

    #[test]
    fn stack_mode_skips_but_keeps_unplayable_tracks() {
        let mut q = queue([1, 2, 3]);
        assert_eq!(
            q.next_in_stack_mode(0, |id| id.0 != 1, &mut rng()),
            Some(AlbumTrackId(2))
        );
        assert_eq!(q, queue([1, 3, 2]));
        assert_eq!(q.next_in_stack_mode(0, |_| false, &mut rng()), None);
    }
}
