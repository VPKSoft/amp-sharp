//! Decides what is played.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use amp_core::{
    history::History,
    memory::Memory,
    order::{next_track, OrderSettings, Source},
    queue::Queue,
    quiet_hours::{Action, QuietHourSettings, QuietHours, TimeOfDay},
    selection::Candidate,
    AlbumTrackId, TrackId,
};
use amp_library::{AlbumTrack, Error, Library, QueueKind, Result};
use rand::{rngs::StdRng, SeedableRng};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{
        mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
        oneshot, watch,
    },
    time::MissedTickBehavior,
};

use crate::{Audio, AudioEvent, PlaybackSettings, QueueFinishAction};

const HISTORY: usize = 1000;
/// How often the position is published.
const TICK: Duration = Duration::from_millis(250);
/// The state is saved at most this often, because moving a slider changes it all the time.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Command {
    SelectAlbum(i64),
    /// Reads the tracks again after the library has changed.
    Reload,
    Play(AlbumTrackId),
    /// Continues, or plays the next track if there is none.
    Resume,
    Pause,
    TogglePause,
    Next,
    Previous,
    /// The position in seconds.
    Seek(f64),
    /// Moves forward or backward by this many seconds.
    SeekBy(f64),
    SetVolume(f64),
    SetShuffle(bool),
    SetStackMode(bool),
    /// Changes the main or the alternate queue.
    EditQueue(QueueKind, QueueEdit, Vec<AlbumTrackId>),
    /// Moves the queue to the end of the stash.
    StashQueue,
    /// Moves the stash to the end of the queue.
    PopStash,
    /// Uses the tracks of a saved queue.
    QueueSaved(i64, QueuePlacement),
    SetRating(Vec<TrackId>, Option<u32>),
    SetTrackVolume(Vec<TrackId>, f64),
    ApplySettings(PlaybackSettings),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueEdit {
    /// Removes the queued tracks and adds the others to the end.
    Toggle,
    PutFirst,
    Append,
    Insert,
    MoveToStart,
    MoveToEnd,
    Remove,
    /// Changes the order of the given tracks, or of the whole queue.
    Scramble,
    Clear,
}

/// Where the tracks of a saved queue go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuePlacement {
    /// The current queue is removed.
    Replace,
    Start,
    End,
}

/// Something the user should know about.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Notice {
    /// The file can't be played. The next one is played instead.
    TrackFailed {
        path: String,
        error: String,
    },
    /// The playback stopped, because this many files in a row couldn't be played.
    TooManyFailures(u32),
    /// The album has nothing to play.
    NothingToPlay,
    SeekFailed(String),
    OutputLost(String),
    /// Saving or reading the library or the state failed.
    LibraryError(String),
    /// The queue ended, and the application must be closed.
    Quit,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurrentTrack {
    pub album_track_id: i64,
    pub track_id: i64,
    pub path: String,
    /// In seconds, if it is known.
    pub duration: Option<f64>,
    pub volume: f64,
    pub rating: Option<u32>,
}

/// What the user interface shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct State {
    pub album_id: Option<i64>,
    pub current: Option<CurrentTrack>,
    pub playing: bool,
    pub volume: f64,
    pub shuffle: bool,
    pub stack_mode: bool,
    /// It is a quiet hour now.
    pub quiet: bool,
    pub can_go_back: bool,
    pub queue: Vec<i64>,
    pub alternate_queue: Vec<i64>,
    pub stash: Vec<i64>,
    /// The name of the output device.
    pub device: Option<String>,
}

/// What is restored when the application starts again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedState {
    pub album_id: Option<i64>,
    pub volume: f64,
    pub shuffle: bool,
    pub stack_mode: bool,
}

impl Default for SavedState {
    fn default() -> Self {
        Self {
            album_id: None,
            volume: 0.5,
            shuffle: true,
            stack_mode: false,
        }
    }
}

impl SavedState {
    fn load(path: &Path) -> Self {
        let json = std::fs::read(path).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        // Renaming replaces the file at once, so it is never left half written.
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec(self)?)?;
        std::fs::rename(temporary, path)
    }
}

/// The track that is playing or paused.
struct Current {
    id: AlbumTrackId,
    track_id: TrackId,
    path: String,
    volume: f64,
    rating: Option<u32>,
    /// Identifies the events of this file.
    audio_id: u64,
    duration: Option<f64>,
    opened: bool,
    /// Why this was chosen, or `None` if it came from the history.
    reason: Option<Reason>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
    User,
    Next(Source),
}

struct Track {
    path: String,
    volume: f64,
}

/// The logic of the player. [`start`] runs it as a task.
pub struct Player<A> {
    library: Library,
    audio: A,
    state_path: PathBuf,
    saved: SavedState,
    /// The settings of `saved` are changed after they were last written.
    unsaved: bool,
    last_save: Instant,

    settings: PlaybackSettings,
    order: OrderSettings,
    quiet_settings: QuietHourSettings,
    quiet_hours: QuietHours,
    quiet_factor: f64,
    quiet: bool,

    /// The album of the tracks and queues below.
    album_read: Option<i64>,
    candidates: Vec<Candidate>,
    tracks: HashMap<AlbumTrackId, Track>,
    queue: Queue,
    alternate: Queue,
    stash: Queue,
    memory: Memory,
    history: History<AlbumTrackId>,
    rng: StdRng,

    current: Option<Current>,
    playing: bool,
    /// The last track that was chosen came from the queue.
    from_queue: bool,
    last_audio_id: u64,
    /// Files that couldn't be played. They are tried again only if the user plays them.
    failed: HashSet<TrackId>,
    /// How many files in a row have failed.
    failures: u32,
    device: Option<String>,
    notices: UnboundedSender<Notice>,
}

impl<A: Audio> Player<A> {
    /// Reads the saved state and the last album.
    pub async fn new(
        library: Library,
        audio: A,
        settings: PlaybackSettings,
        state_path: PathBuf,
        notices: UnboundedSender<Notice>,
    ) -> Result<Self> {
        let saved = SavedState::load(&state_path);
        let memory = library.memory().await?;
        let mut player = Self {
            library,
            audio,
            state_path,
            order: settings.order(saved.shuffle, saved.stack_mode),
            quiet_settings: settings.quiet_hours(),
            quiet_hours: QuietHours::default(),
            quiet_factor: 1.0,
            quiet: false,
            settings,
            saved,
            unsaved: false,
            last_save: Instant::now(),
            album_read: None,
            candidates: Vec::new(),
            tracks: HashMap::new(),
            queue: Queue::default(),
            alternate: Queue::default(),
            stash: Queue::default(),
            memory,
            history: History::with_capacity(HISTORY),
            rng: StdRng::from_rng(&mut rand::rng()),
            current: None,
            playing: false,
            from_queue: false,
            last_audio_id: 0,
            failed: HashSet::new(),
            failures: 0,
            device: None,
            notices,
        };
        player.read_album().await?;
        Ok(player)
    }

    pub async fn handle(&mut self, command: Command) {
        if let Err(error) = self.run_command(command).await {
            self.library_error(error);
        }
    }

    async fn run_command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::SelectAlbum(id) => {
                if self.saved.album_id != Some(id) {
                    self.select_album(id).await?;
                }
            }
            Command::Reload => {
                // The files may have been found again.
                self.failed.clear();
                self.read_album().await?;
            }
            Command::Play(id) => {
                self.quiet_hours.user_changed_playback();
                self.failures = 0;
                self.open(id, Some(Reason::User)).await?;
            }
            Command::Resume => self.resume().await?,
            Command::Pause => self.pause(),
            Command::TogglePause if self.playing => self.pause(),
            Command::TogglePause => self.resume().await?,
            Command::Next => {
                self.quiet_hours.user_changed_playback();
                self.failures = 0;
                match self.history.redo() {
                    Some(id) => self.open(id, None).await?,
                    None => self.play_next().await?,
                }
            }
            Command::Previous => {
                self.quiet_hours.user_changed_playback();
                // The newest item is the current track.
                if self.current.is_some() && self.history.undo_count() > 1 {
                    self.history.undo();
                }
                if let Some(id) = self.history.last().copied() {
                    self.open(id, None).await?;
                }
            }
            Command::Seek(position) => {
                if self.current.is_some() && position.is_finite() {
                    self.audio.seek(position);
                }
            }
            Command::SeekBy(seconds) => {
                if self.current.is_some() && seconds.is_finite() {
                    self.audio.seek((self.position() + seconds).max(0.0));
                }
            }
            Command::SetVolume(volume) => {
                if volume.is_finite() {
                    self.saved.volume = volume.clamp(0.0, 1.0);
                    self.unsaved = true;
                    self.update_volume();
                }
            }
            Command::SetShuffle(shuffle) => {
                self.saved.shuffle = shuffle;
                self.unsaved = true;
                self.update_order();
            }
            Command::SetStackMode(stack_mode) => {
                self.saved.stack_mode = stack_mode;
                self.unsaved = true;
                self.update_order();
            }
            Command::EditQueue(kind, edit, mut ids) => {
                ids.retain(|id| self.tracks.contains_key(id));
                let queue = match kind {
                    QueueKind::Main => &mut self.queue,
                    QueueKind::Alternate => &mut self.alternate,
                    QueueKind::Stash => &mut self.stash,
                };
                match edit {
                    QueueEdit::Toggle => queue.toggle(&ids),
                    QueueEdit::PutFirst => queue.put_first(&ids),
                    QueueEdit::Append => queue.append(&ids),
                    QueueEdit::Insert => queue.insert(&ids),
                    QueueEdit::MoveToStart => queue.move_to_start(&ids),
                    QueueEdit::MoveToEnd => queue.move_to_end(&ids),
                    QueueEdit::Remove => queue.remove(&ids),
                    QueueEdit::Scramble => queue.scramble(&ids, &mut self.rng),
                    QueueEdit::Clear => {
                        queue.take();
                    }
                }
                self.save_queues(&[kind]).await?;
            }
            Command::StashQueue => {
                let tracks = self.queue.take();
                self.stash.append(&tracks);
                // Emptying the queue by hand isn't the end of the queue.
                self.from_queue = false;
                self.save_queues(&[QueueKind::Main, QueueKind::Stash])
                    .await?;
            }
            Command::PopStash => self.pop_stash().await?,
            Command::QueueSaved(id, placement) => {
                let tracks = self.library.saved_queue_tracks(id).await?;
                let known = |id: &AlbumTrackId| self.tracks.contains_key(id);
                let tracks: Vec<_> = tracks.into_iter().filter(known).collect();
                match placement {
                    QueuePlacement::Replace => {
                        self.queue.take();
                        self.queue.append(&tracks);
                    }
                    QueuePlacement::Start => self.queue.put_first(&tracks),
                    QueuePlacement::End => self.queue.append(&tracks),
                }
                self.save_queues(&[QueueKind::Main]).await?;
            }
            Command::SetRating(ids, rating) => {
                let rating = rating.map(|rating| rating.min(1000));
                self.library.set_rating(&ids, rating).await?;
                self.candidates
                    .iter_mut()
                    .filter(|c| ids.contains(&c.track_id))
                    .for_each(|c| c.rating = rating);
                if let Some(current) = &mut self.current {
                    if ids.contains(&current.track_id) {
                        current.rating = rating;
                    }
                }
            }
            Command::SetTrackVolume(ids, volume) => {
                let volume = if volume.is_finite() {
                    volume.max(0.0)
                } else {
                    1.0
                };
                self.library.set_volume(&ids, volume).await?;
                for candidate in &self.candidates {
                    if ids.contains(&candidate.track_id) {
                        if let Some(track) = self.tracks.get_mut(&candidate.id) {
                            track.volume = volume;
                        }
                    }
                }
                if let Some(current) = &mut self.current {
                    if ids.contains(&current.track_id) {
                        current.volume = volume;
                        self.update_volume();
                    }
                }
            }
            Command::ApplySettings(settings) => {
                self.quiet_settings = settings.quiet_hours();
                self.settings = settings;
                self.update_order();
            }
        }
        Ok(())
    }

    pub async fn audio_event(&mut self, event: AudioEvent) {
        if let Err(error) = self.run_audio_event(event).await {
            self.library_error(error);
        }
    }

    async fn run_audio_event(&mut self, event: AudioEvent) -> Result<()> {
        // The events of a file that is already replaced are ignored.
        let audio_id = self.current.as_ref().map(|current| current.audio_id);
        match event {
            AudioEvent::Opened { id, duration } if audio_id == Some(id) => {
                self.track_opened(duration).await?;
            }
            AudioEvent::Failed { id, error } if audio_id == Some(id) => {
                self.track_failed(error).await?;
            }
            AudioEvent::Ended { id } if audio_id == Some(id) => {
                self.failures = 0;
                // Played to the end, so this isn't a skip.
                self.current = None;
                self.play_next().await?;
            }
            AudioEvent::SeekFailed { id, error } if audio_id == Some(id) => {
                self.notice(Notice::SeekFailed(error));
            }
            AudioEvent::OutputOpened(device) => self.device = Some(device),
            AudioEvent::OutputLost(error) => {
                self.device = None;
                self.notice(Notice::OutputLost(error));
            }
            _ => {}
        }
        Ok(())
    }

    /// Follows the quiet hours. Call this regularly.
    pub async fn tick(&mut self, now: TimeOfDay) {
        // Opening a file isn't enough, because it can still turn out to have no sound.
        if self.failures > 0 && self.position() > 1.0 {
            self.failures = 0;
        }
        match self
            .quiet_hours
            .update(&self.quiet_settings, now, self.playing)
        {
            Some(Action::Pause) => {
                self.playing = false;
                self.audio.pause();
            }
            Some(Action::Resume) if self.current.is_some() => {
                self.playing = true;
                self.audio.play();
            }
            _ => {}
        }
        self.quiet = self.quiet_settings.is_quiet(now);
        let factor = self.quiet_settings.volume_factor(now);
        if factor != self.quiet_factor {
            self.quiet_factor = factor;
            self.update_volume();
        }
        if self.unsaved && self.last_save.elapsed() > SAVE_INTERVAL {
            self.save_state();
        }
    }

    /// Stops the playback and saves the state.
    pub fn shut_down(&mut self) {
        self.audio.stop();
        if self.unsaved {
            self.save_state();
        }
    }

    pub fn state(&self) -> State {
        let ids = |queue: &Queue| queue.tracks().iter().map(|id| id.0).collect();
        State {
            album_id: self.saved.album_id,
            current: self.current.as_ref().map(|current| CurrentTrack {
                album_track_id: current.id.0,
                track_id: current.track_id.0,
                path: current.path.clone(),
                duration: current.duration,
                volume: current.volume,
                rating: current.rating,
            }),
            playing: self.playing,
            volume: self.saved.volume,
            shuffle: self.saved.shuffle,
            stack_mode: self.saved.stack_mode,
            quiet: self.quiet,
            can_go_back: self.history.undo_count() > usize::from(self.current.is_some()),
            queue: ids(&self.queue),
            alternate_queue: ids(&self.alternate),
            stash: ids(&self.stash),
            device: self.device.clone(),
        }
    }

    /// The position in seconds.
    pub fn position(&self) -> f64 {
        // Before the file is open, the audio still has the position of the previous one.
        match &self.current {
            Some(current) if current.opened => self.audio.position(),
            _ => 0.0,
        }
    }

    async fn select_album(&mut self, id: i64) -> Result<()> {
        let previous = self.saved.album_id.replace(id);
        if let Err(error) = self.read_album().await {
            self.saved.album_id = previous;
            return Err(error);
        }
        self.unsaved = true;
        Ok(())
    }

    /// Reads the selected album, or the first one if it doesn't exist.
    async fn read_album(&mut self) -> Result<()> {
        let albums = self.library.albums().await?;
        let selected = albums
            .iter()
            .find(|album| Some(album.id) == self.saved.album_id);
        let Some(album) = selected.or(albums.first()).map(|album| album.id) else {
            self.saved.album_id = None;
            self.candidates.clear();
            self.tracks.clear();
            (self.queue, self.alternate, self.stash) = Default::default();
            return Ok(());
        };
        let tracks = self.library.album_tracks(album).await?;
        let queue = self.library.queue(album, QueueKind::Main).await?;
        let alternate = self.library.queue(album, QueueKind::Alternate).await?;
        self.stash = self.library.queue(album, QueueKind::Stash).await?;
        (self.queue, self.alternate) = (queue, alternate);
        self.candidates = tracks.iter().map(AlbumTrack::candidate).collect();
        for candidate in &mut self.candidates {
            candidate.playable &= !self.failed.contains(&candidate.track_id);
        }
        if self.album_read != Some(album) {
            // These belong to the previous album. Its track is still played to the end.
            self.history = History::with_capacity(HISTORY);
            self.from_queue = false;
        }
        self.saved.album_id = Some(album);
        self.album_read = Some(album);
        self.tracks = tracks
            .into_iter()
            .map(|track| {
                (
                    track.id,
                    Track {
                        path: track.path,
                        volume: track.volume,
                    },
                )
            })
            .collect();
        Ok(())
    }

    fn pause(&mut self) {
        self.quiet_hours.user_changed_playback();
        self.playing = false;
        self.audio.pause();
    }

    async fn resume(&mut self) -> Result<()> {
        self.quiet_hours.user_changed_playback();
        if self.current.is_some() {
            self.playing = true;
            self.audio.play();
            return Ok(());
        }
        self.failures = 0;
        self.play_next().await
    }

    /// Chooses the next track and plays it.
    async fn play_next(&mut self) -> Result<()> {
        if std::mem::take(&mut self.from_queue) && !self.has_queued() {
            let [first, second] = self.settings.queue_finish_actions;
            let action = match first {
                QueueFinishAction::PopStash if self.stash.is_empty() => second,
                first => first,
            };
            match action {
                QueueFinishAction::Continue => {}
                QueueFinishAction::PopStash => self.pop_stash().await?,
                QueueFinishAction::Stop => {
                    return self.stop().await;
                }
                QueueFinishAction::Quit => {
                    self.notice(Notice::Quit);
                    return self.stop().await;
                }
            }
        }
        let previous = self.history.last().copied();
        let queue = self.queue.clone();
        let next = next_track(
            &self.candidates,
            &mut self.queue,
            previous,
            &self.memory,
            &self.order,
            &mut self.rng,
        );
        // The playback doesn't depend on whether saving works.
        if self.queue != queue {
            if let Err(error) = self.save_queues(&[QueueKind::Main]).await {
                self.library_error(error);
            }
        }
        match next {
            Some((id, source)) => {
                self.from_queue = source == Source::Queue;
                self.open(id, Some(Reason::Next(source))).await
            }
            None => {
                self.notice(Notice::NothingToPlay);
                self.stop().await
            }
        }
    }

    /// True if the queue has something to play.
    fn has_queued(&self) -> bool {
        !self.queue.is_empty()
            && self
                .candidates
                .iter()
                .any(|c| c.playable && self.queue.contains(c.id))
    }

    /// Starts playing the track. The result comes as an event.
    async fn open(&mut self, id: AlbumTrackId, reason: Option<Reason>) -> Result<()> {
        let track = self.tracks.get(&id);
        let candidate = self.candidates.iter().find(|c| c.id == id);
        let (Some(track), Some(candidate)) = (track, candidate) else {
            // It was removed from the album.
            return Ok(());
        };
        self.last_audio_id += 1;
        let next = Current {
            id,
            track_id: candidate.track_id,
            path: track.path.clone(),
            volume: track.volume,
            rating: candidate.rating,
            audio_id: self.last_audio_id,
            duration: None,
            opened: false,
            reason,
        };
        // This reads the position, so it must be done before the file changes.
        let skipped = self.skipped(id);
        self.playing = true;
        self.current = Some(next);
        self.update_volume();
        if let Some(current) = &self.current {
            self.audio.open(current.audio_id, Path::new(&current.path));
        }
        self.count_skip(skipped).await
    }

    /// Closes the current track.
    async fn stop(&mut self) -> Result<()> {
        let skipped = self
            .current
            .as_ref()
            .and_then(|current| self.skipped_track(current));
        self.current = None;
        self.playing = false;
        self.audio.stop();
        self.count_skip(skipped).await
    }

    /// The current track, if changing to the given one now means that it is skipped.
    fn skipped(&self, next: AlbumTrackId) -> Option<TrackId> {
        self.current
            .as_ref()
            .filter(|current| current.id != next)
            .and_then(|current| self.skipped_track(current))
    }

    fn skipped_track(&self, current: &Current) -> Option<TrackId> {
        // Tracks from the history weren't counted as played, so they can't be skipped either.
        current.reason?;
        let duration = current.duration.filter(|duration| *duration > 0.0)?;
        let percentage = self.position() / duration * 100.0;
        (current.opened && percentage < self.settings.skipped_percentage)
            .then_some(current.track_id)
    }

    async fn count_skip(&mut self, track_id: Option<TrackId>) -> Result<()> {
        if let Some(track_id) = track_id {
            for candidate in self
                .candidates
                .iter_mut()
                .filter(|c| c.track_id == track_id)
            {
                candidate.skipped = candidate.skipped.saturating_add(1);
                candidate.finished = candidate.finished.saturating_sub(1);
            }
            self.library.count_skipped_early(track_id).await?;
        }
        Ok(())
    }

    async fn track_opened(&mut self, duration: Option<f64>) -> Result<()> {
        let Some(current) = &mut self.current else {
            return Ok(());
        };
        current.duration = duration;
        current.opened = true;
        let (id, track_id, reason) = (current.id, current.track_id, current.reason);
        self.failed.remove(&track_id);
        self.memory.remember(track_id);
        if reason.is_some() {
            self.history.add(id);
        }
        for candidate in self
            .candidates
            .iter_mut()
            .filter(|c| c.track_id == track_id)
        {
            candidate.playable = true;
            if reason.is_some() {
                candidate.finished = candidate.finished.saturating_add(1);
            }
        }
        self.library.remember(track_id).await?;
        match reason {
            Some(Reason::Next(Source::Shuffle)) => {
                self.library.count_played_by_randomize(track_id).await
            }
            Some(_) => self.library.count_played_by_user(track_id).await,
            None => Ok(()),
        }
    }

    /// Continues with another track, unless too many files have failed.
    async fn track_failed(&mut self, error: String) -> Result<()> {
        let Some(current) = self.current.take() else {
            return Ok(());
        };
        self.notice(Notice::TrackFailed {
            path: current.path,
            error,
        });
        self.set_failed(current.track_id);
        self.failures += 1;
        if self.failures < self.settings.retry_count.max(1) {
            return self.play_next().await;
        }
        self.notice(Notice::TooManyFailures(self.failures));
        self.failures = 0;
        self.playing = false;
        self.audio.stop();
        // The reason is perhaps a disk that isn't connected, so all files are tried again later.
        self.failed.clear();
        self.read_album().await
    }

    fn set_failed(&mut self, track_id: TrackId) {
        self.failed.insert(track_id);
        for candidate in self
            .candidates
            .iter_mut()
            .filter(|c| c.track_id == track_id)
        {
            candidate.playable = false;
        }
    }

    async fn pop_stash(&mut self) -> Result<()> {
        let tracks = self.stash.take();
        self.queue.append(&tracks);
        self.save_queues(&[QueueKind::Main, QueueKind::Stash]).await
    }

    async fn save_queues(&self, kinds: &[QueueKind]) -> Result<()> {
        let Some(album) = self.saved.album_id else {
            return Ok(());
        };
        let queues: Vec<_> = kinds
            .iter()
            .map(|kind| match kind {
                QueueKind::Main => (*kind, &self.queue),
                QueueKind::Alternate => (*kind, &self.alternate),
                QueueKind::Stash => (*kind, &self.stash),
            })
            .collect();
        self.library.save_queues(album, &queues).await
    }

    fn update_order(&mut self) {
        self.order = self
            .settings
            .order(self.saved.shuffle, self.saved.stack_mode);
    }

    fn update_volume(&mut self) {
        let track = self.current.as_ref().map_or(1.0, |current| current.volume);
        self.audio
            .set_volume(self.saved.volume * track * self.quiet_factor);
    }

    fn save_state(&mut self) {
        self.last_save = Instant::now();
        match self.saved.save(&self.state_path) {
            Ok(()) => self.unsaved = false,
            Err(error) => self.library_error(Error::File(self.state_path.clone(), error)),
        }
    }

    fn library_error(&self, error: Error) {
        self.notice(Notice::LibraryError(error.to_string()));
    }

    fn notice(&self, notice: Notice) {
        let _ = self.notices.send(notice);
    }
}

enum Message {
    Command(Command),
    ShutDown(oneshot::Sender<()>),
}

/// Controls the player task.
#[derive(Clone)]
pub struct Handle {
    messages: UnboundedSender<Message>,
    pub state: watch::Receiver<State>,
    /// The position in seconds.
    pub position: watch::Receiver<f64>,
}

impl Handle {
    pub fn send(&self, command: Command) {
        let _ = self.messages.send(Message::Command(command));
    }

    /// Stops the player and waits until everything is saved.
    pub async fn shut_down(&self) {
        let (done, wait) = oneshot::channel();
        if self.messages.send(Message::ShutDown(done)).is_ok() {
            let _ = wait.await;
        }
    }
}

/// Runs the player as a task until [`Handle::shut_down`] is called or all handles are gone.
pub fn start<A: Audio>(player: Player<A>, events: UnboundedReceiver<AudioEvent>) -> Handle {
    let (messages, receiver) = unbounded_channel();
    let (state, state_receiver) = watch::channel(player.state());
    let (position, position_receiver) = watch::channel(0.0);
    tokio::spawn(run(player, receiver, events, state, position));
    Handle {
        messages,
        state: state_receiver,
        position: position_receiver,
    }
}

async fn run<A: Audio>(
    mut player: Player<A>,
    mut messages: UnboundedReceiver<Message>,
    mut events: UnboundedReceiver<AudioEvent>,
    state: watch::Sender<State>,
    position: watch::Sender<f64>,
) {
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            message = messages.recv() => match message {
                Some(Message::Command(command)) => player.handle(command).await,
                Some(Message::ShutDown(done)) => {
                    player.shut_down();
                    let _ = done.send(());
                    return;
                }
                None => return player.shut_down(),
            },
            Some(event) = events.recv() => player.audio_event(event).await,
            _ = ticks.tick() => player.tick(time_of_day()).await,
        }
        fn publish<T: PartialEq>(sender: &watch::Sender<T>, new: T) {
            sender.send_if_modified(|old| {
                let changed = *old != new;
                *old = new;
                changed
            });
        }
        publish(&state, player.state());
        publish(&position, player.position());
    }
}

/// The local time.
fn time_of_day() -> TimeOfDay {
    let now = jiff::ZonedDateTime::now();
    TimeOfDay::new(now.hour() as u16, now.minute() as u16).expect("a valid time")
}
