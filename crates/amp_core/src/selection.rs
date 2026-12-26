//! Biased randomization.
//!
//! Every track belongs to exactly one [`Group`]. The user gives each group a share of the random
//! selections with sliders, and the shares are always 100 % together. A track is drawn by first
//! drawing a group and then a track from it, so the shares hold however many tracks a group has.

use std::{collections::HashSet, ops::RangeInclusive};

use rand::{Rng, RngExt};

use crate::{memory::Memory, AlbumTrackId, TrackId};

/// The lowest rating of a high-rated track. The middle of the scale from 0 to 1000 is 500.
pub const HIGH_RATING: u32 = 600;
/// The highest rating of a low-rated track.
pub const LOW_RATING: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The user has given a high rating.
    HighRated,
    /// Usually played to the end without skipping.
    Finished,
    /// Not played or skipped yet.
    New,
    /// The user has given a low rating, or skips the track at least as often as listens to it.
    LowRatedOrSkipped,
}

impl Group {
    pub const ALL: [Self; 4] = [
        Self::HighRated,
        Self::Finished,
        Self::New,
        Self::LowRatedOrSkipped,
    ];

    fn index(self) -> usize {
        self as usize
    }
}

/// How many percent of the random selections each group gets, in the order of [`Group::ALL`].
/// The sum is always 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shares([u32; 4]);

impl Default for Shares {
    fn default() -> Self {
        Self([45, 30, 20, 5])
    }
}

impl Shares {
    /// Creates the shares in proportion to the values, so they don't have to be 100 together.
    /// If all of them are 0, the result is the default.
    pub fn new(values: [u32; 4]) -> Self {
        if values == [0; 4] {
            Self::default()
        } else {
            Self(divide(100, values))
        }
    }

    pub fn get(self, group: Group) -> u32 {
        self.0[group.index()]
    }

    pub fn values(self) -> [u32; 4] {
        self.0
    }

    /// Moves the slider of one group. The others change in proportion to their current values, so
    /// that the sum stays 100.
    pub fn set(&mut self, group: Group, percentage: u32) {
        let percentage = percentage.min(100);
        let mut others = self.0;
        others[group.index()] = 0;
        if others == [0; 4] {
            others = [1; 4];
            others[group.index()] = 0;
        }
        self.0 = divide(100 - percentage, others);
        self.0[group.index()] = percentage;
    }
}

/// Divides the total into whole numbers in proportion to the values.
fn divide(total: u32, values: [u32; 4]) -> [u32; 4] {
    let sum: u64 = values.iter().map(|v| u64::from(*v)).sum();
    let exact = values.map(|value| u64::from(total) * u64::from(value));
    let mut result = exact.map(|value| (value / sum) as u32);
    // The rest goes to those that lost most in the rounding.
    let mut order = [0, 1, 2, 3];
    order.sort_by_key(|index| std::cmp::Reverse(exact[*index] % sum));
    let rest = total - result.iter().sum::<u32>();
    for index in order.into_iter().take(rest as usize) {
        result[index] += 1;
    }
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSettings {
    /// When false, all tracks are equally likely. The last played files are still avoided.
    pub biased: bool,
    pub shares: Shares,
    /// The number of last played files that are not selected. At most half of the album is avoided.
    pub memory: usize,
}

impl SelectionSettings {
    /// The values the user can choose for [`Self::memory`].
    pub const MEMORY_RANGE: RangeInclusive<usize> = 100..=Memory::CAPACITY;
}

impl Default for SelectionSettings {
    fn default() -> Self {
        Self {
            biased: true,
            shares: Shares::default(),
            memory: 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    pub id: AlbumTrackId,
    pub track_id: TrackId,
    /// 0 to 1000, or `None` if the user hasn't rated the track.
    pub rating: Option<u32>,
    /// How many times the track was played without skipping it early.
    pub finished: u32,
    pub skipped: u32,
    /// False if the file is missing or can't be played. It is then never selected.
    pub playable: bool,
}

impl Candidate {
    pub fn new(id: AlbumTrackId, track_id: TrackId) -> Self {
        Self {
            id,
            track_id,
            rating: None,
            finished: 0,
            skipped: 0,
            playable: true,
        }
    }

    /// The user's rating decides first, then how the user has listened to the track.
    pub fn group(&self) -> Group {
        match self.rating {
            Some(rating) if rating >= HIGH_RATING => Group::HighRated,
            Some(rating) if rating <= LOW_RATING => Group::LowRatedOrSkipped,
            _ if self.skipped > 0 && self.skipped >= self.finished => Group::LowRatedOrSkipped,
            _ if self.finished > 0 => Group::Finished,
            _ => Group::New,
        }
    }

    /// How likely the track is compared to the others in its group.
    fn weight(&self) -> f64 {
        // Close to 1 if the track is never skipped, and close to 0 if it always is. The added
        // numbers keep a single skip from deciding too much.
        let (finished, skipped) = (f64::from(self.finished), f64::from(self.skipped));
        let liked = (finished + 1.0) / (finished + skipped + 1.0);
        match self.group() {
            Group::HighRated => liked * f64::from(self.rating.unwrap_or(HIGH_RATING)),
            Group::Finished => liked,
            Group::New | Group::LowRatedOrSkipped => 1.0,
        }
    }
}

/// Draws the next track. Returns `None` only if there is nothing playable.
pub fn select(
    candidates: &[Candidate],
    memory: &Memory,
    settings: &SelectionSettings,
    rng: &mut (impl Rng + ?Sized),
) -> Option<AlbumTrackId> {
    let chances = chances(candidates, memory, settings);
    let total: f64 = chances.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut point = rng.random_range(0.0..total);
    let mut selected = None;
    for (candidate, chance) in candidates.iter().zip(chances) {
        if chance > 0.0 {
            // Rounding can leave the point after the last chance; the last track is used then.
            selected = Some(candidate.id);
            if point < chance {
                break;
            }
            point -= chance;
        }
    }
    selected
}

/// The chance of each candidate to be the next one, in the same order. The sum is 1, or 0 if
/// nothing is playable.
///
/// If a group has no tracks that can be selected now, its share is divided between the others in
/// proportion to their shares.
pub fn chances(
    candidates: &[Candidate],
    memory: &Memory,
    settings: &SelectionSettings,
) -> Vec<f64> {
    let avoided = avoided(candidates, memory, settings.memory);
    let available = |c: &Candidate| c.playable && !avoided.contains(&c.track_id);

    if settings.biased {
        let mut weights = [0.0; 4];
        for candidate in candidates.iter().filter(|c| available(c)) {
            weights[candidate.group().index()] += candidate.weight();
        }
        let share = |group: Group| {
            if weights[group.index()] > 0.0 {
                f64::from(settings.shares.get(group))
            } else {
                0.0
            }
        };
        let total: f64 = Group::ALL.into_iter().map(share).sum();
        if total > 0.0 {
            let chance = |c: &Candidate| {
                if available(c) {
                    share(c.group()) / total * c.weight() / weights[c.group().index()]
                } else {
                    0.0
                }
            };
            return candidates.iter().map(chance).collect();
        }
        // Only tracks from groups with the share 0 are left. Something must still be played.
    }
    let count = candidates.iter().filter(|c| available(c)).count();
    candidates
        .iter()
        .map(|c| {
            if available(c) {
                1.0 / count as f64
            } else {
                0.0
            }
        })
        .collect()
}

/// The number of playable tracks in each group, in the order of [`Group::ALL`]. With these the
/// preferences can show which groups are empty or small.
pub fn group_sizes(candidates: &[Candidate]) -> [usize; 4] {
    let mut sizes = [0; 4];
    for candidate in candidates.iter().filter(|c| c.playable) {
        sizes[candidate.group().index()] += 1;
    }
    sizes
}

/// The last played files of the album that must not be selected now.
fn avoided(candidates: &[Candidate], memory: &Memory, count: usize) -> HashSet<TrackId> {
    let playable: HashSet<_> = candidates
        .iter()
        .filter(|c| c.playable)
        .map(|c| c.track_id)
        .collect();
    let count = count.min(playable.len() / 2);
    memory
        .newest_first()
        .filter(|id| playable.contains(id))
        .take(count)
        .collect()
}

#[cfg(test)]
mod tests {
    use rand::{rngs::StdRng, SeedableRng};

    use super::*;

    fn track(id: i64, rating: Option<u32>, finished: u32, skipped: u32) -> Candidate {
        Candidate {
            rating,
            finished,
            skipped,
            ..Candidate::new(AlbumTrackId(id), TrackId(id))
        }
    }

    /// An album with the given number of tracks in each group.
    fn album(sizes: [i64; 4]) -> Vec<Candidate> {
        let kinds = [
            (Some(900), 0, 0),
            (None, 3, 0),
            (None, 0, 0),
            (Some(100), 5, 0),
        ];
        let kinds = sizes
            .into_iter()
            .zip(kinds)
            .flat_map(|(n, kind)| (0..n).map(move |_| kind));
        kinds
            .zip(0..)
            .map(|((rating, f, s), id)| track(id, rating, f, s))
            .collect()
    }

    /// The chance of each group.
    fn group_chances(
        tracks: &[Candidate],
        memory: &Memory,
        settings: &SelectionSettings,
    ) -> [f64; 4] {
        let mut result = [0.0; 4];
        for (track, chance) in tracks.iter().zip(chances(tracks, memory, settings)) {
            result[track.group().index()] += chance;
        }
        result
    }

    fn assert_near(actual: [f64; 4], expected: [f64; 4], tolerance: f64) {
        let near = actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - e).abs() < tolerance);
        assert!(near, "{actual:?} {expected:?}");
    }

    /// Plays `count` tracks and returns the share of each group.
    fn play(tracks: &[Candidate], settings: &SelectionSettings, count: usize) -> [f64; 4] {
        let mut rng = StdRng::seed_from_u64(1);
        let mut memory = Memory::default();
        let mut counts = [0.0; 4];
        for _ in 0..count {
            let id = select(tracks, &memory, settings, &mut rng).unwrap();
            counts[tracks[id.0 as usize].group().index()] += 1.0 / count as f64;
            memory.remember(TrackId(id.0));
        }
        counts
    }

    #[test]
    fn tracks_are_divided_into_groups() {
        for (rating, finished, skipped, group) in [
            (Some(1000), 0, 0, Group::HighRated),
            (Some(600), 0, 9, Group::HighRated),
            (Some(400), 9, 0, Group::LowRatedOrSkipped),
            (Some(0), 0, 0, Group::LowRatedOrSkipped),
            (None, 0, 1, Group::LowRatedOrSkipped),
            (None, 2, 2, Group::LowRatedOrSkipped),
            (None, 3, 2, Group::Finished),
            (Some(500), 1, 0, Group::Finished),
            (Some(599), 0, 0, Group::New),
            (None, 0, 0, Group::New),
        ] {
            let track = track(1, rating, finished, skipped);
            assert_eq!(track.group(), group, "{track:?}");
        }
    }

    #[test]
    fn the_shares_do_not_depend_on_the_sizes_of_the_groups() {
        let settings = SelectionSettings::default();
        let expected = [0.45, 0.30, 0.20, 0.05];
        for sizes in [[1, 1, 1, 1], [100, 100, 100, 100], [5, 9000, 300, 70]] {
            let chances = group_chances(&album(sizes), &Memory::default(), &settings);
            assert_near(chances, expected, 1e-9);
        }
        assert_near(
            play(&album([200, 900, 600, 100]), &settings, 20_000),
            expected,
            0.01,
        );
    }

    #[test]
    fn an_empty_group_gives_its_share_to_the_others() {
        let settings = SelectionSettings::default();
        let chances = group_chances(&album([0, 10, 10, 10]), &Memory::default(), &settings);
        assert_near(chances, [0.0, 30.0 / 55.0, 20.0 / 55.0, 5.0 / 55.0], 1e-9);
    }

    #[test]
    fn a_group_with_the_share_zero_is_used_only_when_nothing_else_is_left() {
        let settings = SelectionSettings {
            shares: Shares::new([1, 1, 1, 0]),
            ..Default::default()
        };
        let chances = group_chances(&album([1, 1, 1, 50]), &Memory::default(), &settings);
        assert_eq!(chances[3], 0.0);
        let chances = group_chances(&album([0, 0, 0, 50]), &Memory::default(), &settings);
        assert_near(chances, [0.0, 0.0, 0.0, 1.0], 1e-9);
    }

    #[test]
    fn better_and_less_skipped_tracks_are_preferred_in_their_group() {
        let compare = |better: Candidate, worse: Candidate| {
            assert_eq!(better.group(), worse.group());
            let chances = chances(
                &[better, worse],
                &Memory::default(),
                &SelectionSettings::default(),
            );
            assert!(chances[0] > chances[1], "{better:?} {worse:?}");
        };
        compare(track(1, Some(1000), 0, 0), track(2, Some(600), 0, 0));
        compare(track(1, Some(900), 5, 0), track(2, Some(900), 5, 5));
        compare(track(1, None, 5, 0), track(2, None, 5, 4));
    }

    #[test]
    fn unbiased_selection_is_uniform() {
        let settings = SelectionSettings {
            biased: false,
            ..Default::default()
        };
        let chances = chances(&album([1, 5, 3, 1]), &Memory::default(), &settings);
        assert!(chances.iter().all(|chance| *chance == 0.1), "{chances:?}");
    }

    #[test]
    fn a_file_is_not_selected_before_enough_others_have_been_played() {
        let tracks = album([60, 100, 60, 30]);
        let mut rng = StdRng::seed_from_u64(1);
        for (setting, avoided) in [(100, 100), (500, 125)] {
            let settings = SelectionSettings {
                memory: setting,
                ..Default::default()
            };
            let mut memory = Memory::default();
            let mut played: Vec<AlbumTrackId> = Vec::new();
            for _ in 0..2000 {
                let id = select(&tracks, &memory, &settings, &mut rng).unwrap();
                let start = played.len().saturating_sub(avoided);
                assert!(!played[start..].contains(&id));
                memory.remember(TrackId(id.0));
                played.push(id);
            }
        }
    }

    #[test]
    fn files_played_in_other_albums_are_avoided_too() {
        // The same files have other ids in this album. The last one isn't in it at all.
        let tracks = [10, 11, 12, 13].map(|id| Candidate::new(AlbumTrackId(id), TrackId(id - 10)));
        let memory = Memory::new([99, 0, 1].map(TrackId));
        let chances = chances(&tracks, &memory, &SelectionSettings::default());
        assert_eq!(chances, [0.0, 0.0, 0.5, 0.5]);
    }

    #[test]
    fn small_albums_and_unplayable_tracks() {
        let mut rng = StdRng::seed_from_u64(1);
        let settings = SelectionSettings::default();
        assert_eq!(select(&[], &Memory::default(), &settings, &mut rng), None);
        let mut tracks = album([1, 0, 0, 1]);
        tracks[0].playable = false;
        // The only playable track is selected even right after it was played.
        let memory = Memory::new([TrackId(1)]);
        for _ in 0..100 {
            assert_eq!(
                select(&tracks, &memory, &settings, &mut rng),
                Some(AlbumTrackId(1))
            );
        }
        assert_eq!(group_sizes(&tracks), [0, 0, 0, 1]);
        tracks[1].playable = false;
        assert_eq!(select(&tracks, &memory, &settings, &mut rng), None);
    }

    #[test]
    fn the_same_seed_gives_the_same_tracks() {
        let tracks = album([5, 5, 5, 5]);
        let draw = |seed| {
            let mut rng = StdRng::seed_from_u64(seed);
            let settings = SelectionSettings::default();
            (0..50)
                .map(|_| select(&tracks, &Memory::default(), &settings, &mut rng))
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(7), draw(7));
        assert_ne!(draw(7), draw(8));
    }

    #[test]
    fn moving_a_slider_changes_the_others_in_proportion() {
        let mut shares = Shares::default();
        shares.set(Group::HighRated, 0);
        assert_eq!(shares.values(), [0, 55, 36, 9]);
        shares.set(Group::Finished, 100);
        assert_eq!(shares.values(), [0, 100, 0, 0]);
        // There are no proportions left, so the rest is divided evenly.
        shares.set(Group::Finished, 70);
        assert_eq!(shares.values(), [10, 70, 10, 10]);
        shares.set(Group::New, 500);
        assert_eq!(shares.values(), [0, 0, 100, 0]);
    }

    #[test]
    fn the_sum_of_the_shares_is_always_100() {
        assert_eq!(Shares::default().values().iter().sum::<u32>(), 100);
        assert_eq!(Shares::new([0; 4]), Shares::default());
        assert_eq!(Shares::new([45, 30, 20, 5]), Shares::default());
        assert_eq!(Shares::new([1, 1, 1, 0]).values(), [34, 33, 33, 0]);
        assert_eq!(Shares::new([u32::MAX; 4]).values(), [25; 4]);
        let mut rng = StdRng::seed_from_u64(1);
        let mut shares = Shares::default();
        for _ in 0..10_000 {
            let group = Group::ALL[rng.random_range(0..4)];
            let percentage = rng.random_range(0..=100);
            shares.set(group, percentage);
            assert_eq!(shares.get(group), percentage);
            assert_eq!(shares.values().iter().sum::<u32>(), 100);
        }
    }
}
