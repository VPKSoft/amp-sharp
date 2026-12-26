//! Tests the player with a simulated audio output.

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex},
};

use amp_core::{quiet_hours::TimeOfDay, AlbumTrackId, TrackId};
use amp_library::{AlbumTrack, Library, QueueKind};
use amp_player::{
    start, Audio, AudioEvent, Command, Notice, PlaybackSettings, Player, QueueEdit,
    QueueFinishAction, QueuePlacement, QuietHours,
};
use tempfile::TempDir;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

#[derive(Default)]
struct Output {
    /// The open file and its id.
    file: Option<(u64, String)>,
    opened: Vec<String>,
    playing: bool,
    position: f64,
    volume: f64,
}

struct FakeAudio(Arc<Mutex<Output>>);

impl Audio for FakeAudio {
    fn open(&mut self, id: u64, path: &Path) {
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let mut output = self.0.lock().unwrap();
        output.opened.push(name.clone());
        output.file = Some((id, name));
        output.playing = true;
        // The position of the previous file stays for a while, as with the real output.
    }
    fn play(&mut self) {
        self.0.lock().unwrap().playing = true;
    }
    fn pause(&mut self) {
        self.0.lock().unwrap().playing = false;
    }
    fn stop(&mut self) {
        let mut output = self.0.lock().unwrap();
        (output.file, output.playing) = (None, false);
    }
    fn seek(&mut self, position: f64) {
        self.0.lock().unwrap().position = position;
    }
    fn set_volume(&mut self, volume: f64) {
        self.0.lock().unwrap().volume = volume;
    }
    fn position(&self) -> f64 {
        self.0.lock().unwrap().position
    }
}

struct Test {
    folder: TempDir,
    library: Library,
    player: Player<FakeAudio>,
    output: Arc<Mutex<Output>>,
    notices: UnboundedReceiver<Notice>,
    /// The files that can't be opened.
    broken: HashSet<String>,
}

impl Test {
    /// An album with the tracks `names`, played in order.
    async fn new(names: &[&str], settings: PlaybackSettings) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(&folder.path().join("library.sqlite"))
            .await
            .unwrap();
        // This makes the ids of the album tracks differ from those of the tracks.
        let other = library.create_album("Other").await.unwrap();
        add(&library, other, &folder, &["other 1", "other 2", "other 3"]).await;
        library
            .remove_from_album(&[library.album_tracks(other).await.unwrap()[0].id])
            .await
            .unwrap();
        let album = library.create_album("Album").await.unwrap();
        add(&library, album, &folder, names).await;
        let (player, output, notices) = player(&library, &folder, settings).await;
        let broken = HashSet::new();
        let mut test = Self {
            folder,
            library,
            player,
            output,
            notices,
            broken,
        };
        test.send(Command::SelectAlbum(album)).await;
        test.send(Command::SetShuffle(false)).await;
        test
    }

    async fn track(&self, name: &str) -> AlbumTrack {
        for album in self.library.albums().await.unwrap() {
            for track in self.library.album_tracks(album.id).await.unwrap() {
                if Path::new(&track.path).file_stem().unwrap() == name {
                    return track;
                }
            }
        }
        panic!("no track {name}");
    }

    async fn id(&self, name: &str) -> AlbumTrackId {
        self.track(name).await.id
    }

    async fn play(&mut self, name: &str) {
        self.send(Command::Play(self.id(name).await)).await;
    }

    async fn queue(&mut self, names: &[&str]) {
        let mut ids = Vec::new();
        for name in names {
            ids.push(self.id(name).await);
        }
        self.send(Command::EditQueue(QueueKind::Main, QueueEdit::Append, ids))
            .await;
    }

    /// Runs the command and what follows from it.
    async fn send(&mut self, command: Command) {
        self.player.handle(command).await;
        self.open().await;
    }

    /// Answers to the player as the real output does, until a file is open.
    async fn open(&mut self) {
        let mut answered = None;
        loop {
            let file = self.output.lock().unwrap().file.clone();
            let current = self.player.state().current;
            let Some((id, name)) = file.filter(|(id, _)| Some(*id) != answered) else {
                return;
            };
            // Files that are already open have a duration.
            if current.is_none_or(|current| current.duration.is_some()) {
                return;
            }
            answered = Some(id);
            if self.broken.contains(&name) {
                self.output.lock().unwrap().file = None;
                let error = "broken".into();
                self.player
                    .audio_event(AudioEvent::Failed { id, error })
                    .await;
            } else {
                self.output.lock().unwrap().position = 0.0;
                let duration = Some(100.0);
                self.player
                    .audio_event(AudioEvent::Opened { id, duration })
                    .await;
            }
        }
    }

    /// Plays the current file to its end.
    async fn end(&mut self) {
        let (id, _) = self
            .output
            .lock()
            .unwrap()
            .file
            .take()
            .expect("nothing is open");
        self.player.audio_event(AudioEvent::Ended { id }).await;
        self.open().await;
    }

    fn position(&self, position: f64) {
        self.output.lock().unwrap().position = position;
    }

    /// The name of the track that is playing.
    fn playing(&self) -> Option<String> {
        let state = self.player.state();
        let output = self.output.lock().unwrap();
        assert_eq!(state.playing, output.playing);
        assert_eq!(state.current.is_some(), output.file.is_some());
        let current = state.current.filter(|_| state.playing)?;
        Some(
            Path::new(&current.path)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .into(),
        )
    }

    fn notices(&mut self) -> Vec<Notice> {
        std::iter::from_fn(|| self.notices.try_recv().ok()).collect()
    }

    /// Played by the user, played by randomization and skipped.
    async fn counts(&self, name: &str) -> (u32, u32, u32) {
        let track = self.track(name).await;
        (
            track.played_by_user,
            track.played_by_randomize,
            track.skipped_early,
        )
    }

    async fn saved_queue(&self, kind: QueueKind) -> usize {
        let album = self.player.state().album_id.unwrap();
        self.library.queue(album, kind).await.unwrap().len()
    }
}

async fn player(
    library: &Library,
    folder: &TempDir,
    settings: PlaybackSettings,
) -> (
    Player<FakeAudio>,
    Arc<Mutex<Output>>,
    UnboundedReceiver<Notice>,
) {
    let output = Arc::<Mutex<Output>>::default();
    let (sender, notices) = unbounded_channel();
    let state = folder.path().join("state.json");
    let audio = FakeAudio(output.clone());
    let player = Player::new(library.clone(), audio, settings, state, sender)
        .await
        .unwrap();
    (player, output, notices)
}

async fn add(library: &Library, album: i64, folder: &TempDir, names: &[&str]) {
    let path = |name: &&str| folder.path().join(format!("{name}.mp3"));
    let paths: Vec<_> = names.iter().map(path).collect();
    paths
        .iter()
        .for_each(|path| std::fs::write(path, "").unwrap());
    let paths: Vec<_> = paths
        .iter()
        .map(|path| path.to_str().unwrap().to_string())
        .collect();
    library.add_files(album, &paths).await.unwrap();
}

fn time(text: &str) -> TimeOfDay {
    text.parse().unwrap()
}

fn finish(first: QueueFinishAction, second: QueueFinishAction) -> PlaybackSettings {
    PlaybackSettings {
        queue_finish_actions: [first, second],
        ..Default::default()
    }
}

#[tokio::test]
async fn tracks_play_after_each_other() {
    let mut test = Test::new(&["a", "b", "c"], Default::default()).await;
    assert_eq!(test.playing(), None);
    test.send(Command::Resume).await;
    for name in ["a", "b", "c", "a"] {
        assert_eq!(test.playing().as_deref(), Some(name));
        test.end().await;
    }
    assert_eq!(test.counts("a").await, (2, 0, 0));
    assert_eq!(test.counts("c").await, (1, 0, 0));
    assert!(test.notices().is_empty());
}

#[tokio::test]
async fn plays_are_counted_by_why_they_were_chosen() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.play("a").await;
    test.queue(&["b"]).await;
    test.end().await;
    assert_eq!(test.playing().as_deref(), Some("b"));
    test.send(Command::SetShuffle(true)).await;
    test.end().await;
    // The track that was just played is avoided, so this is the only possible one.
    assert_eq!(test.playing().as_deref(), Some("a"));
    assert_eq!(test.counts("a").await, (1, 1, 0));
    assert_eq!(test.counts("b").await, (1, 0, 0));
    let remembered: Vec<_> = test
        .library
        .memory()
        .await
        .unwrap()
        .newest_first()
        .collect();
    let expected = [
        test.track("a").await.track_id,
        test.track("b").await.track_id,
    ];
    assert_eq!(remembered, expected);
}

#[tokio::test]
async fn leaving_a_track_early_is_a_skip() {
    let mut test = Test::new(&["a", "b", "c", "d"], Default::default()).await;
    test.play("a").await;
    test.position(64.9);
    test.send(Command::Next).await;
    assert_eq!(test.playing().as_deref(), Some("b"));
    test.position(65.0);
    test.send(Command::Next).await;
    test.position(1.0);
    // Pausing, or playing the same track again, isn't a skip.
    test.send(Command::Pause).await;
    test.play("c").await;
    test.end().await;
    let counts = [
        test.counts("a").await,
        test.counts("b").await,
        test.counts("c").await,
    ];
    assert_eq!(counts, [(1, 0, 1), (1, 0, 0), (2, 0, 0)]);
}

/// The old version first returned the track that was already playing.
#[tokio::test]
async fn going_back_and_forward() {
    let mut test = Test::new(&["a", "b", "c", "d"], Default::default()).await;
    test.send(Command::Previous).await;
    assert_eq!(test.playing(), None);
    for name in ["d", "b", "a"] {
        test.play(name).await;
        test.position(90.0);
    }
    for name in ["b", "d", "d"] {
        test.send(Command::Previous).await;
        assert_eq!(test.playing().as_deref(), Some(name));
    }
    assert!(!test.player.state().can_go_back);
    for name in ["b", "a", "b"] {
        test.send(Command::Next).await;
        assert_eq!(test.playing().as_deref(), Some(name));
    }
    // Only the last one was a new play. The others don't change the counters, also when skipped.
    assert_eq!(test.counts("b").await, (2, 0, 0));
    assert_eq!(test.counts("d").await, (1, 0, 0));
}

#[tokio::test]
async fn pausing_and_continuing() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.play("a").await;
    test.send(Command::TogglePause).await;
    assert_eq!(test.playing(), None);
    test.send(Command::TogglePause).await;
    assert_eq!(test.playing().as_deref(), Some("a"));
    test.send(Command::Seek(50.0)).await;
    test.send(Command::Seek(f64::NAN)).await;
    assert_eq!(test.player.position(), 50.0);
    test.send(Command::SeekBy(-5.0)).await;
    assert_eq!(test.player.position(), 45.0);
    test.send(Command::SeekBy(-100.0)).await;
    assert_eq!(test.player.position(), 0.0);
    assert_eq!(test.output.lock().unwrap().opened, ["a"]);
}

/// The old version asked for another track only after the limit, never played it, and never reset
/// the counter.
#[tokio::test]
async fn files_that_fail_are_passed() {
    let settings = PlaybackSettings {
        retry_count: 3,
        ..Default::default()
    };
    let mut test = Test::new(&["a", "b", "c", "d", "e", "f"], settings).await;
    test.broken = ["b", "c", "e", "f"].map(String::from).into();
    test.play("a").await;
    test.end().await;
    assert_eq!(test.playing().as_deref(), Some("d"));
    let failed =
        |notice: &Notice| matches!(notice, Notice::TrackFailed { error, .. } if error == "broken");
    let notices = test.notices();
    assert!(
        notices.len() == 2 && notices.iter().all(failed),
        "{notices:?}"
    );
    // The failures aren't in a row, and the files that failed aren't tried again.
    for name in ["a", "d", "a"] {
        test.end().await;
        assert_eq!(test.playing().as_deref(), Some(name));
    }
    assert_eq!(test.output.lock().unwrap().opened.join(""), "abcdefada");
    assert_eq!(test.counts("b").await, (0, 0, 0));

    // The user can still try, and it works when the file is good again.
    test.broken.remove("b");
    test.play("b").await;
    assert_eq!(test.playing().as_deref(), Some("b"));
}

#[tokio::test]
async fn the_playback_stops_after_too_many_failures() {
    let settings = PlaybackSettings {
        retry_count: 3,
        ..Default::default()
    };
    let mut test = Test::new(&["a", "b", "c", "d", "e"], settings).await;
    test.broken = ["b", "c", "d", "e"].map(String::from).into();
    test.play("a").await;
    test.end().await;
    assert_eq!(test.playing(), None);
    assert_eq!(test.notices().last(), Some(&Notice::TooManyFailures(3)));
    // Everything is tried again, because the disk was perhaps disconnected.
    test.broken.clear();
    test.send(Command::Resume).await;
    assert_eq!(test.playing().as_deref(), Some("b"));
}

#[tokio::test]
async fn an_album_without_playable_files() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.broken = ["a", "b"].map(String::from).into();
    test.send(Command::Resume).await;
    assert_eq!(test.playing(), None);
    assert_eq!(test.notices().last(), Some(&Notice::NothingToPlay));
    let mut test = Test::new(&[], Default::default()).await;
    test.send(Command::Next).await;
    assert_eq!(test.notices(), [Notice::NothingToPlay]);
}

#[tokio::test]
async fn the_position_of_the_previous_file_is_not_shown() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.play("a").await;
    test.position(70.0);
    test.player.handle(Command::Next).await;
    // The file isn't open yet, so the output still has the old position.
    assert_eq!(test.player.position(), 0.0);
    test.open().await;
    test.position(2.0);
    assert_eq!(test.player.position(), 2.0);
}

#[tokio::test]
async fn late_events_are_ignored() {
    let mut test = Test::new(&["a", "b", "c"], Default::default()).await;
    test.play("a").await;
    let (old, _) = test.output.lock().unwrap().file.clone().unwrap();
    test.play("c").await;
    let error = String::new();
    test.player.audio_event(AudioEvent::Ended { id: old }).await;
    test.player
        .audio_event(AudioEvent::Failed { id: old, error })
        .await;
    test.player
        .audio_event(AudioEvent::Opened {
            id: old,
            duration: None,
        })
        .await;
    assert_eq!(test.playing().as_deref(), Some("c"));
    assert_eq!(test.counts("c").await, (1, 0, 0));
}

#[tokio::test]
async fn the_queue_continues_with_the_album() {
    let mut test = Test::new(&["a", "b", "c", "d"], Default::default()).await;
    test.play("a").await;
    test.queue(&["d", "b"]).await;
    assert_eq!(test.saved_queue(QueueKind::Main).await, 2);
    for name in ["d", "b", "c"] {
        test.end().await;
        assert_eq!(test.playing().as_deref(), Some(name));
    }
    assert_eq!(test.saved_queue(QueueKind::Main).await, 0);
}

#[tokio::test]
async fn a_saved_queue_goes_to_its_place() {
    use QueuePlacement::*;
    for (placement, expected) in [
        (Replace, ["c", "a"].as_slice()),
        (Start, &["c", "a", "b"]),
        (End, &["a", "b", "c"]),
    ] {
        let mut test = Test::new(&["a", "b", "c"], Default::default()).await;
        let album = test.player.state().album_id.unwrap();
        test.queue(&["c", "a"]).await;
        let queue = test.library.queue(album, QueueKind::Main).await.unwrap();
        let saved = test.library.create_saved_queue(album, "Saved", &queue);
        let saved = saved.await.unwrap();
        test.send(Command::EditQueue(
            QueueKind::Main,
            QueueEdit::Clear,
            vec![],
        ))
        .await;
        test.queue(&["a", "b"]).await;
        test.send(Command::QueueSaved(saved, placement)).await;
        let mut ids = Vec::new();
        for name in expected {
            ids.push(test.id(name).await.0);
        }
        assert_eq!(test.player.state().queue, ids, "{placement:?}");
    }
}

#[tokio::test]
async fn the_playback_can_stop_after_the_queue() {
    use QueueFinishAction::*;
    for (settings, quits) in [
        (finish(Stop, Continue), false),
        (finish(PopStash, Quit), true),
    ] {
        let mut test = Test::new(&["a", "b", "c"], settings).await;
        test.queue(&["b"]).await;
        test.send(Command::Resume).await;
        assert_eq!(test.playing().as_deref(), Some("b"));
        test.end().await;
        assert_eq!(test.playing(), None);
        assert_eq!(test.notices() == [Notice::Quit], quits);
        // The user can still continue. The action isn't done again without a queue.
        test.send(Command::Resume).await;
        test.end().await;
        assert_eq!(test.playing().as_deref(), Some("a"));
    }
}

#[tokio::test]
async fn the_stash_can_continue_the_queue() {
    use QueueFinishAction::*;
    let mut test = Test::new(&["a", "b", "c", "d"], finish(PopStash, Stop)).await;
    test.queue(&["d", "b"]).await;
    test.send(Command::StashQueue).await;
    test.queue(&["c"]).await;
    assert_eq!(test.saved_queue(QueueKind::Stash).await, 2);
    test.send(Command::Resume).await;
    for name in ["c", "d", "b"] {
        assert_eq!(test.playing().as_deref(), Some(name));
        test.end().await;
    }
    assert_eq!(test.playing(), None);
    assert_eq!(test.saved_queue(QueueKind::Stash).await, 0);
}

#[tokio::test]
async fn queue_edits() {
    let mut test = Test::new(&["a", "b", "c"], Default::default()).await;
    let ids = [test.id("a").await, test.id("b").await, test.id("c").await];
    let other = test.id("other 2").await;
    for (kind, edit, tracks, expected) in [
        // Tracks of other albums can't be in the queue.
        (
            QueueKind::Main,
            QueueEdit::Toggle,
            vec![ids[0], ids[1], other],
            vec![ids[0], ids[1]],
        ),
        (
            QueueKind::Main,
            QueueEdit::Toggle,
            vec![ids[0], ids[2]],
            vec![ids[1], ids[2]],
        ),
        (
            QueueKind::Main,
            QueueEdit::MoveToStart,
            vec![ids[2]],
            vec![ids[2], ids[1]],
        ),
        (
            QueueKind::Main,
            QueueEdit::Remove,
            vec![ids[2]],
            vec![ids[1]],
        ),
        (
            QueueKind::Alternate,
            QueueEdit::PutFirst,
            vec![ids[2]],
            vec![ids[2]],
        ),
        (QueueKind::Alternate, QueueEdit::Clear, vec![], vec![]),
    ] {
        test.send(Command::EditQueue(kind, edit, tracks)).await;
        let state = test.player.state();
        let queue = if kind == QueueKind::Main {
            state.queue
        } else {
            state.alternate_queue
        };
        assert_eq!(queue, expected.iter().map(|id| id.0).collect::<Vec<_>>());
        assert_eq!(test.saved_queue(kind).await, expected.len());
    }
}

#[tokio::test]
async fn the_volume_of_the_track_and_the_player() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    let track = test.track("a").await.track_id;
    test.send(Command::SetTrackVolume(vec![track], 1.5)).await;
    test.send(Command::SetVolume(0.5)).await;
    test.play("a").await;
    assert_eq!(test.output.lock().unwrap().volume, 0.75);
    test.send(Command::SetTrackVolume(vec![track, TrackId(1)], 0.5))
        .await;
    assert_eq!(test.output.lock().unwrap().volume, 0.25);
    test.send(Command::SetRating(vec![track], Some(5000))).await;
    assert_eq!(test.player.state().current.unwrap().rating, Some(1000));
    test.end().await;
    assert_eq!(test.output.lock().unwrap().volume, 0.5);
    test.send(Command::SetVolume(7.0)).await;
    test.send(Command::SetVolume(f64::NAN)).await;
    assert_eq!(test.output.lock().unwrap().volume, 1.0);
    let saved = test.track("a").await;
    assert_eq!((saved.volume, saved.rating), (0.5, Some(1000)));
}

#[tokio::test]
async fn quiet_hours_lower_the_volume_for_a_while() {
    let mut test = Test::new(&["a"], Default::default()).await;
    let quiet_hours = QuietHours {
        enabled: true,
        ..Default::default()
    };
    let settings = PlaybackSettings {
        quiet_hours,
        ..Default::default()
    };
    test.send(Command::SetVolume(1.0)).await;
    test.send(Command::ApplySettings(settings)).await;
    test.play("a").await;
    for (now, volume) in [
        ("22:59", 1.0),
        ("23:00", 0.7),
        ("07:59", 0.7),
        ("08:00", 1.0),
    ] {
        test.player.tick(time(now)).await;
        assert_eq!(test.output.lock().unwrap().volume, volume, "{now}");
        assert_eq!(test.player.state().volume, 1.0);
        assert_eq!(test.player.state().quiet, volume < 1.0);
    }
}

#[tokio::test]
async fn quiet_hours_can_pause() {
    let mut test = Test::new(&["a"], Default::default()).await;
    let quiet_hours = QuietHours {
        enabled: true,
        pause: true,
        ..Default::default()
    };
    test.send(Command::ApplySettings(PlaybackSettings {
        quiet_hours,
        ..Default::default()
    }))
    .await;
    test.play("a").await;
    test.player.tick(time("23:00")).await;
    assert_eq!(test.playing(), None);
    test.player.tick(time("08:00")).await;
    assert_eq!(test.playing().as_deref(), Some("a"));
    test.player.tick(time("23:00")).await;
    // The user wants to listen anyway, and pauses later.
    test.send(Command::Resume).await;
    test.player.tick(time("23:01")).await;
    assert_eq!(test.playing().as_deref(), Some("a"));
    test.send(Command::Pause).await;
    test.player.tick(time("08:00")).await;
    assert_eq!(test.playing(), None);
}

#[tokio::test]
async fn changing_the_album_lets_the_track_play_to_the_end() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.play("b").await;
    let other = test
        .library
        .albums()
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.name == "Other");
    test.send(Command::SelectAlbum(other.unwrap().id)).await;
    assert_eq!(test.playing().as_deref(), Some("b"));
    test.end().await;
    assert_eq!(test.playing().as_deref(), Some("other 2"));
    // The history of the previous album isn't used, because its tracks aren't here.
    assert!(!test.player.state().can_go_back);
}

#[tokio::test]
async fn reloading_after_the_library_has_changed() {
    let mut test = Test::new(&["a", "b", "c"], Default::default()).await;
    test.queue(&["b", "c"]).await;
    test.play("a").await;
    test.library
        .remove_from_album(&[test.id("b").await])
        .await
        .unwrap();
    test.send(Command::Reload).await;
    assert_eq!(test.player.state().queue.len(), 1);
    test.end().await;
    assert_eq!(test.playing().as_deref(), Some("c"));
    // The first album is used when the selected one is deleted.
    let album = test.player.state().album_id.unwrap();
    test.library.delete_album(album).await.unwrap();
    test.send(Command::Reload).await;
    test.end().await;
    assert_eq!(test.playing().as_deref(), Some("other 2"));
}

#[tokio::test]
async fn the_state_is_restored() {
    let mut test = Test::new(&["a", "b"], Default::default()).await;
    test.send(Command::SetVolume(0.2)).await;
    test.send(Command::SetStackMode(true)).await;
    test.queue(&["b"]).await;
    let before = test.player.state();
    test.player.shut_down();
    let (player, ..) = player(&test.library, &test.folder, Default::default()).await;
    assert_eq!(player.state(), before);
    assert_eq!(
        (before.volume, before.shuffle, before.stack_mode),
        (0.2, false, true)
    );
}

/// Commands and events through the task, as in the application.
#[tokio::test]
async fn the_task_publishes_the_state() {
    let test = Test::new(&["a", "b"], Default::default()).await;
    let (id, output, folder) = (test.id("b").await, test.output.clone(), test.folder);
    let (events, receiver) = unbounded_channel();
    let handle = start(test.player, receiver);
    let mut state = handle.state.clone();
    handle.send(Command::Play(id));
    state.wait_for(|state| state.playing).await.unwrap();
    let (audio_id, _) = output.lock().unwrap().file.clone().unwrap();
    events
        .send(AudioEvent::Opened {
            id: audio_id,
            duration: Some(9.0),
        })
        .unwrap();
    let opened = |state: &amp_player::State| {
        state
            .current
            .as_ref()
            .is_some_and(|current| current.duration == Some(9.0))
    };
    state.wait_for(opened).await.unwrap();
    output.lock().unwrap().position = 3.0;
    handle
        .position
        .clone()
        .wait_for(|position| *position == 3.0)
        .await
        .unwrap();
    handle.send(Command::SetVolume(0.1));
    handle.shut_down().await;
    assert!(output.lock().unwrap().file.is_none());
    let saved = std::fs::read_to_string(folder.path().join("state.json")).unwrap();
    assert!(saved.contains("\"volume\":0.1"), "{saved}");
}
