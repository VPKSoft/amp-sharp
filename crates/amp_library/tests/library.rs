use std::{fs, path::Path};

use amp_core::{memory::Memory, queue::Queue, search::Query, AlbumTrackId, TrackId};
use amp_library::{
    backup::{back_up, restore, Files},
    files::FileState,
    import::{import, Count, ImportReport},
    Error, Library, QueueKind,
};
use sqlx::{sqlite::SqliteConnectOptions, AssertSqlSafe, ConnectOptions, Connection};
use tempfile::TempDir;

struct Test {
    folder: TempDir,
    library: Library,
}

impl Test {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(&folder.path().join("library.sqlite"))
            .await
            .unwrap();
        Self { folder, library }
    }

    fn path(&self, name: &str) -> String {
        self.folder.path().join(name).to_str().unwrap().to_string()
    }

    /// Creates the music files and an album with them.
    async fn album(&self, names: &[&str]) -> i64 {
        let paths: Vec<_> = names.iter().map(|name| self.path(name)).collect();
        paths
            .iter()
            .for_each(|path| fs::write(path, "music").unwrap());
        let album = self.library.create_album("Album").await.unwrap();
        self.library.add_files(album, &paths).await.unwrap();
        album
    }

    /// Creates a database of the .NET version. `{music}` in the SQL is the folder of the files.
    async fn old_data(&self, files: &[&str], sql: &str) {
        let (old, music) = (
            self.folder.path().join("old"),
            self.folder.path().join("music"),
        );
        fs::create_dir(&old).unwrap();
        fs::create_dir(&music).unwrap();
        files
            .iter()
            .for_each(|file| fs::write(music.join(file), "music").unwrap());
        let mut connection = SqliteConnectOptions::new()
            .filename(old.join("amp_ef_core.sqlite"))
            .create_if_missing(true)
            .connect()
            .await
            .unwrap();
        let sql = sql.replace("{music}", music.to_str().unwrap());
        for sql in [include_str!("old_database.sql"), &sql] {
            sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
                .execute(&mut connection)
                .await
                .unwrap();
        }
        connection.close().await.unwrap();
    }

    async fn import(&self) -> Result<ImportReport, Error> {
        import(&self.library, &self.folder.path().join("old"))
            .await
            .map(|(report, _)| report)
    }

    fn music(&self, name: &str) -> String {
        self.folder
            .path()
            .join("music")
            .join(name)
            .to_str()
            .unwrap()
            .to_string()
    }

    fn files(&self) -> Files {
        Files {
            database: self.folder.path().join("library.sqlite"),
            config: self.folder.path().join("config.json"),
        }
    }
}

fn count(source: usize, imported: usize) -> Count {
    Count { source, imported }
}

/// The names of the files in the queue.
async fn queued(library: &Library, album: i64, kind: QueueKind) -> Vec<String> {
    let tracks = library.album_tracks(album).await.unwrap();
    let queue = library.queue(album, kind).await.unwrap();
    let name = |id: &AlbumTrackId| {
        let track = tracks.iter().find(|t| t.id == *id).unwrap();
        Path::new(&track.path)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string()
    };
    queue.tracks().iter().map(name).collect()
}

#[tokio::test]
async fn files_are_added_once() {
    let test = Test::new().await;
    let album = test.album(&["a.mp3", "b.wma"]).await;
    let paths = [test.path("a.mp3"), test.path("missing.ogg")];
    assert_eq!(test.library.add_files(album, &paths).await.unwrap(), 1);
    let tracks = test.library.album_tracks(album).await.unwrap();
    let states: Vec<_> = tracks
        .iter()
        .map(|t| (t.state, t.candidate().playable))
        .collect();
    assert_eq!(
        states,
        [
            (FileState::Ok, true),
            (FileState::Unsupported, false),
            (FileState::Missing, false)
        ]
    );
    assert_eq!(test.library.albums().await.unwrap()[0].track_count, 3);
}

/// The old version compared the ids of album tracks to the ids of tracks, so changes to several
/// tracks may not have been saved.
#[tokio::test]
async fn rating_and_volume_of_several_tracks() {
    let test = Test::new().await;
    // This makes the ids of the album tracks differ from those of the tracks.
    let first = test.album(&["a.mp3", "b.mp3", "c.mp3"]).await;
    let second = test.album(&["c.mp3", "b.mp3"]).await;
    let tracks = test.library.album_tracks(second).await.unwrap();
    assert!(tracks.iter().all(|t| t.id.0 != t.track_id.0));
    let ids: Vec<TrackId> = tracks.iter().map(|t| t.track_id).collect();
    test.library.set_rating(&ids, Some(5000)).await.unwrap();
    test.library.set_volume(&ids, 1.5).await.unwrap();
    let tracks = test.library.album_tracks(first).await.unwrap();
    let values: Vec<_> = tracks.iter().map(|t| (t.rating, t.volume)).collect();
    assert_eq!(values, [(None, 1.0), (Some(1000), 1.5), (Some(1000), 1.5)]);
}

#[tokio::test]
async fn counters_and_names() {
    let test = Test::new().await;
    let album = test.album(&["a.mp3"]).await;
    let id = test.library.album_tracks(album).await.unwrap()[0].track_id;
    test.library.count_played_by_user(id).await.unwrap();
    test.library.count_played_by_randomize(id).await.unwrap();
    test.library.count_played_by_randomize(id).await.unwrap();
    test.library.count_skipped_early(id).await.unwrap();
    test.library.rename_track(id, Some(" Name ")).await.unwrap();
    let track = test.library.album_tracks(album).await.unwrap().remove(0);
    assert_eq!(
        (
            track.played_by_user,
            track.played_by_randomize,
            track.skipped_early
        ),
        (1, 2, 1)
    );
    assert_eq!(track.custom_name.as_deref(), Some("Name"));
    test.library.rename_track(id, Some(" ")).await.unwrap();
    assert_eq!(
        test.library.album_tracks(album).await.unwrap()[0].custom_name,
        None
    );
}

#[tokio::test]
async fn queues_are_saved_and_follow_removed_tracks() {
    let test = Test::new().await;
    let album = test.album(&["a.mp3", "b.mp3", "c.mp3"]).await;
    let ids: Vec<_> = test
        .library
        .album_tracks(album)
        .await
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    let mut queue = Queue::default();
    queue.append(&[ids[2], ids[0], ids[1]]);
    let mut alternate = Queue::default();
    alternate.append(&[ids[1]]);
    let queues = [
        (QueueKind::Main, &queue),
        (QueueKind::Alternate, &alternate),
    ];
    test.library.save_queues(album, &queues).await.unwrap();
    let saved = test
        .library
        .create_saved_queue(album, "Saved", &queue)
        .await
        .unwrap();
    assert_eq!(
        queued(&test.library, album, QueueKind::Main).await,
        ["c.mp3", "a.mp3", "b.mp3"]
    );
    assert_eq!(
        queued(&test.library, album, QueueKind::Alternate).await,
        ["b.mp3"]
    );
    assert_eq!(
        test.library.saved_queue_tracks(saved).await.unwrap(),
        queue.tracks()
    );

    test.library.remove_from_album(&[ids[0]]).await.unwrap();
    assert_eq!(
        queued(&test.library, album, QueueKind::Main).await,
        ["c.mp3", "b.mp3"]
    );
    assert_eq!(
        test.library.saved_queue_tracks(saved).await.unwrap(),
        [ids[2], ids[1]]
    );
    // The saved queue is complete again when the track comes back.
    test.library
        .add_files(album, &[test.path("a.mp3")])
        .await
        .unwrap();
    assert_eq!(
        test.library.saved_queue_tracks(saved).await.unwrap().len(),
        3
    );

    test.library
        .rename_saved_queue(saved, "New name")
        .await
        .unwrap();
    assert_eq!(
        test.library.saved_queues(album).await.unwrap()[0].name,
        "New name"
    );
    test.library.delete_album(album).await.unwrap();
    assert!(test.library.saved_queues(album).await.unwrap().is_empty());
    assert!(test
        .library
        .queue(album, QueueKind::Main)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn a_queue_can_not_have_tracks_of_another_album() {
    let test = Test::new().await;
    let first = test.album(&["a.mp3"]).await;
    let second = test.album(&["a.mp3"]).await;
    let mut queue = Queue::default();
    queue.append(&[test.library.album_tracks(first).await.unwrap()[0].id]);
    assert!(test
        .library
        .save_queues(second, &[(QueueKind::Main, &queue)])
        .await
        .is_err());
    assert!(test
        .library
        .queue(second, QueueKind::Main)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn old_data_is_imported() {
    let test = Test::new().await;
    test.old_data(
        &["a.mp3", "b.flac"],
        "INSERT INTO Album (Id, AlbumName) VALUES (3, 'Kaikki'), (7, 'Tyhjä');
         INSERT INTO AudioTrack (Id, FilePath, FileName, Artist, Album, Title, Track, Year, Lyrics, TagFindString,
             OverrideName, Rating, RatingSpecified, PlayedByUser, PlayedByRandomize, SkippedEarlyCount,
             PlaybackVolume, TrackImageData) VALUES
         (10, '{music}', 'a.mp3', 'Yö', 'Al', 'Ti', '2', '1999', 'La', 'Genre: Rock', 'Nimi', 780, 1, 5, 6, 7, 1.5, x'FFD8'),
         (11, '{music}', 'b.flac', '', NULL, '', NULL, NULL, NULL, NULL, '', 500, 0, NULL, NULL, NULL, 1, x''),
         (12, '{music}', 'gone.ogg', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 500, 1, -3, 0, 0, 1, NULL);
         INSERT INTO AlbumTrack (Id, AlbumId, AudioTrackId, QueueIndex, QueueIndexAlternate) VALUES
         (20, 3, 10, 9, 0), (21, 3, 11, 4, 0), (22, 3, 12, 0, 1);
         INSERT INTO QueueSnapshot (Id, AlbumId, SnapshotName, SnapshotDate) VALUES (5, 3, 'Jono', '2017-10-16 19:56:59');
         INSERT INTO QueueTrack (QueueSnapshotId, AudioTrackId, QueueIndex) VALUES (5, 11, 8), (5, 10, 2);
         INSERT INTO QueueStash (AlbumId, AudioTrackId, QueueIndex) VALUES (3, 12, 2), (3, 10, 1), (7, 10, 1);",
    )
    .await;
    let old_file = test.folder.path().join("old/amp_ef_core.sqlite");
    let before = fs::read(&old_file).unwrap();
    let report = test.import().await.unwrap();
    assert_eq!(fs::read(&old_file).unwrap(), before);

    assert_eq!(report.albums, count(2, 2));
    assert_eq!(report.tracks, count(3, 3));
    assert_eq!(report.album_tracks, count(3, 3));
    assert_eq!(report.images, count(1, 1));
    assert_eq!(report.queue, count(2, 2));
    assert_eq!(report.alternate_queue, count(1, 1));
    // One stashed track isn't in its album.
    assert_eq!(report.stash, count(3, 2));
    assert_eq!(report.saved_queues, count(1, 1));
    assert_eq!(report.saved_queue_tracks, count(2, 2));
    assert_eq!(report.missing, [test.music("gone.ogg")]);

    let library = &test.library;
    let tracks = library.album_tracks(3).await.unwrap();
    let a = &tracks[0];
    assert_eq!(
        (a.id, a.track_id, &a.path),
        (AlbumTrackId(20), TrackId(10), &test.music("a.mp3"))
    );
    assert_eq!(
        (a.artist.as_deref(), a.year.as_deref()),
        (Some("Yö"), Some("1999"))
    );
    assert_eq!(
        (a.custom_name.as_deref(), a.rating, a.volume),
        (Some("Nimi"), Some(780), 1.5)
    );
    assert_eq!(
        (a.played_by_user, a.played_by_randomize, a.skipped_early),
        (5, 6, 7)
    );
    let b = &tracks[1];
    assert_eq!(
        (&b.artist, &b.custom_name, b.rating, b.played_by_user),
        (&None, &None, None, 0)
    );
    let gone = &tracks[2];
    // The user gave this the default rating.
    assert_eq!(
        (gone.state, gone.rating, gone.played_by_user),
        (FileState::Missing, Some(500), 0)
    );
    assert_eq!(
        library.image(TrackId(10)).await.unwrap(),
        Some(vec![0xFF, 0xD8])
    );
    assert_eq!(library.image(TrackId(11)).await.unwrap(), None);
    assert_eq!(
        queued(library, 3, QueueKind::Main).await,
        ["b.flac", "a.mp3"]
    );
    assert_eq!(queued(library, 3, QueueKind::Alternate).await, ["gone.ogg"]);
    assert_eq!(
        queued(library, 3, QueueKind::Stash).await,
        ["a.mp3", "gone.ogg"]
    );
    assert_eq!(
        library.saved_queues(3).await.unwrap()[0].created_at,
        "2017-10-16 19:56:59"
    );
    let saved = library.saved_queue_tracks(5).await.unwrap();
    assert_eq!(saved, [AlbumTrackId(20), AlbumTrackId(21)]);
}

#[tokio::test]
async fn tracks_with_the_same_file_are_merged() {
    let test = Test::new().await;
    test.old_data(
        &["a.mp3"],
        "INSERT INTO Album (Id, AlbumName) VALUES (1, 'A');
         INSERT INTO AudioTrack (Id, FilePath, FileName, Title, Rating, RatingSpecified, PlayedByUser) VALUES
         (1, '{music}', 'a.mp3', 'Title', 780, 1, 2), (2, '{music}', 'a.mp3', NULL, 500, 0, 3);
         INSERT INTO AlbumTrack (AlbumId, AudioTrackId, QueueIndex) VALUES (1, 1, 0), (1, 2, 1);
         INSERT INTO QueueSnapshot (Id, AlbumId, SnapshotName, SnapshotDate) VALUES (1, 1, 'Q', '2017-10-16');
         INSERT INTO QueueTrack (QueueSnapshotId, AudioTrackId, QueueIndex) VALUES (1, 1, 1), (1, 2, 2);",
    )
    .await;
    let report = test.import().await.unwrap();
    assert_eq!(report.merged, [test.music("a.mp3")]);
    assert_eq!(
        (report.tracks, report.album_tracks),
        (count(2, 1), count(2, 1))
    );
    let tracks = test.library.album_tracks(1).await.unwrap();
    assert_eq!((tracks[0].rating, tracks[0].played_by_user), (Some(780), 5));
    assert_eq!(tracks[0].title.as_deref(), Some("Title"));
    assert_eq!(queued(&test.library, 1, QueueKind::Main).await, ["a.mp3"]);
    assert_eq!(test.library.saved_queue_tracks(1).await.unwrap().len(), 1);
}

#[tokio::test]
async fn wma_tracks_use_their_converted_files() {
    let test = Test::new().await;
    test.old_data(
        &["both.m4a", "both.mp3", "own.wma", "own.mp3", "waiting.wma"],
        "INSERT INTO Album (Id, AlbumName) VALUES (1, 'A');
         INSERT INTO AudioTrack (Id, FilePath, FileName, Rating, RatingSpecified, PlayedByUser) VALUES
         (1, '{music}', 'both.WMA', 900, 1, 4), (2, '{music}', 'own.wma', 650, 1, 2),
         (3, '{music}', 'own.mp3', 500, 0, 3), (4, '{music}', 'waiting.wma', 700, 1, 1);
         INSERT INTO AlbumTrack (AlbumId, AudioTrackId, QueueIndex) VALUES (1, 1, 2), (1, 2, 0), (1, 3, 0), (1, 4, 1);",
    )
    .await;
    let report = test.import().await.unwrap();
    // The WMA file itself doesn't have to exist any more, and M4A is preferred.
    assert_eq!(
        report.wma.relinked,
        [(test.music("both.WMA"), test.music("both.m4a"))]
    );
    assert_eq!(
        report.wma.combined,
        [(test.music("own.wma"), test.music("own.mp3"))]
    );
    assert_eq!(report.wma.not_converted, [test.music("waiting.wma")]);
    assert_eq!(report.tracks, count(4, 4));
    assert!(report.missing.is_empty());

    let tracks = test.library.album_tracks(1).await.unwrap();
    let find = |name| tracks.iter().find(|t| t.path == test.music(name)).unwrap();
    let relinked = find("both.m4a");
    assert_eq!((relinked.rating, relinked.played_by_user), (Some(900), 4));
    assert!(relinked.candidate().playable);
    let combined = find("own.mp3");
    assert_eq!(
        (combined.track_id, combined.rating),
        (TrackId(3), Some(650))
    );
    assert_eq!(combined.played_by_user, 5);
    assert_eq!(tracks.len(), 3);
    assert!(!find("waiting.wma").candidate().playable);
    assert_eq!(
        queued(&test.library, 1, QueueKind::Main).await,
        ["waiting.wma", "both.m4a"]
    );

    // A file converted later is found too.
    fs::write(test.music("waiting.ogg"), "music").unwrap();
    let report = test.library.relink_wma().await.unwrap();
    assert_eq!(
        report.relinked,
        [(test.music("waiting.wma"), test.music("waiting.ogg"))]
    );
    let tracks = test.library.album_tracks(1).await.unwrap();
    let track = tracks
        .iter()
        .find(|t| t.path == test.music("waiting.ogg"))
        .unwrap();
    assert_eq!((track.rating, track.state), (Some(700), FileState::Ok));
}

/// The WMA track is 1 and the converted one 2.
#[tokio::test]
async fn a_combined_track_takes_the_places_of_the_wma_track() {
    let test = Test::new().await;
    test.old_data(
        &["a.m4a", "b.mp3"],
        "INSERT INTO Album (Id, AlbumName) VALUES (1, 'Both'), (2, 'Only WMA'), (3, 'Both in the queue');
         INSERT INTO AudioTrack (Id, FilePath, FileName, Rating, RatingSpecified, PlayedByUser, PlayedByRandomize,
             SkippedEarlyCount, PlaybackVolume, OverrideName, TrackImageData) VALUES
         (1, '{music}', 'a.wma', 300, 1, 1, 2, 3, 1.5, 'WMA', x'01'),
         (2, '{music}', 'a.m4a', 800, 1, 10, 20, 30, 1, NULL, NULL),
         (3, '{music}', 'b.mp3', 500, 0, 0, 0, 0, 1, NULL, NULL);
         INSERT INTO AlbumTrack (Id, AlbumId, AudioTrackId, QueueIndex, QueueIndexAlternate) VALUES
         (1, 1, 1, 1, 0), (2, 1, 2, 0, 1), (3, 1, 3, 2, 0),
         (4, 2, 1, 2, 0), (5, 2, 3, 1, 0),
         (6, 3, 1, 1, 0), (7, 3, 2, 3, 0), (8, 3, 3, 2, 0);
         INSERT INTO QueueSnapshot (Id, AlbumId, SnapshotName, SnapshotDate) VALUES
         (1, 1, 'WMA', '2017-10-16'), (2, 1, 'Both', '2017-10-16');
         INSERT INTO QueueTrack (QueueSnapshotId, AudioTrackId, QueueIndex) VALUES (1, 1, 1), (1, 3, 2), (2, 3, 1), (2, 1, 2), (2, 2, 3);",
    )
    .await;
    let report = test.import().await.unwrap();
    assert_eq!(
        report.wma.combined,
        [(test.music("a.wma"), test.music("a.m4a"))]
    );

    let library = &test.library;
    for (album, count) in [(1, 2), (2, 2), (3, 2)] {
        let tracks = library.album_tracks(album).await.unwrap();
        assert_eq!(tracks.len(), count);
        // The rating of the converted track is kept, and what it doesn't have comes from the other.
        let track = tracks.iter().find(|t| t.track_id == TrackId(2)).unwrap();
        assert_eq!((track.rating, track.volume), (Some(800), 1.5));
        assert_eq!(track.custom_name.as_deref(), Some("WMA"));
        let counts = (
            track.played_by_user,
            track.played_by_randomize,
            track.skipped_early,
        );
        assert_eq!(counts, (11, 22, 33));
    }
    assert_eq!(library.image(TrackId(2)).await.unwrap(), Some(vec![1]));
    assert_eq!(
        queued(library, 1, QueueKind::Main).await,
        ["a.m4a", "b.mp3"]
    );
    assert_eq!(queued(library, 1, QueueKind::Alternate).await, ["a.m4a"]);
    assert_eq!(
        queued(library, 2, QueueKind::Main).await,
        ["b.mp3", "a.m4a"]
    );
    // Only the place of the converted track is kept when both were in the queue.
    assert_eq!(
        queued(library, 3, QueueKind::Main).await,
        ["b.mp3", "a.m4a"]
    );
    let expected = [AlbumTrackId(2), AlbumTrackId(3)];
    assert_eq!(library.saved_queue_tracks(1).await.unwrap(), expected);
    assert_eq!(
        library.saved_queue_tracks(2).await.unwrap(),
        [AlbumTrackId(3), AlbumTrackId(2)]
    );
}

#[tokio::test]
async fn the_last_played_tracks_are_saved() {
    let test = Test::new().await;
    let names: Vec<_> = (0..=Memory::CAPACITY)
        .map(|i| format!("{i:03}.mp3"))
        .collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let album = test.album(&names).await;
    let tracks = test.library.album_tracks(album).await.unwrap();
    let mut memory = Memory::default();
    // The last one is played again.
    for track in tracks.iter().chain([&tracks[5]]) {
        memory.remember(track.track_id);
        test.library.remember(track.track_id).await.unwrap();
    }
    assert_eq!(test.library.memory().await.unwrap(), memory);
    assert_eq!(memory.newest_first().count(), Memory::CAPACITY);
}

/// The old version counts a skipped track also as played.
#[tokio::test]
async fn skipped_plays_are_not_finished() {
    let test = Test::new().await;
    let album = test.album(&["a.mp3"]).await;
    let id = test.library.album_tracks(album).await.unwrap()[0].track_id;
    test.library.count_played_by_user(id).await.unwrap();
    test.library.count_played_by_randomize(id).await.unwrap();
    test.library.count_skipped_early(id).await.unwrap();
    let candidate = test.library.album_tracks(album).await.unwrap()[0].candidate();
    assert_eq!(
        (candidate.track_id, candidate.finished, candidate.skipped),
        (id, 1, 1)
    );
}

#[tokio::test]
async fn missing_files_are_noticed_when_they_come_back() {
    let test = Test::new().await;
    let album = test.album(&["a.mp3"]).await;
    fs::remove_file(test.path("a.mp3")).unwrap();
    assert_eq!(
        test.library.check_files().await.unwrap(),
        [test.path("a.mp3")]
    );
    assert_eq!(
        test.library.album_tracks(album).await.unwrap()[0].state,
        FileState::Missing
    );
    fs::write(test.path("a.mp3"), "music").unwrap();
    assert!(test.library.check_files().await.unwrap().is_empty());
    assert_eq!(
        test.library.album_tracks(album).await.unwrap()[0].state,
        FileState::Ok
    );
}

#[tokio::test]
async fn unusable_old_data_changes_nothing() {
    let test = Test::new().await;
    assert!(matches!(test.import().await, Err(Error::NoOldData(_))));
    test.old_data(&[], "DELETE FROM VersionInfo WHERE Version = 4;")
        .await;
    assert!(matches!(test.import().await, Err(Error::OldVersion)));
    fs::write(
        test.folder.path().join("old/amp_ef_core.sqlite"),
        "not a database, only some text",
    )
    .unwrap();
    assert!(matches!(test.import().await, Err(Error::Database(_))));
    assert!(test.library.albums().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_import_leaves_the_library_empty() {
    let test = Test::new().await;
    // The last step fails, because the album of the saved queue doesn't exist.
    test.old_data(
        &["a.mp3"],
        "PRAGMA foreign_keys = OFF;
         INSERT INTO Album (Id, AlbumName) VALUES (1, 'A');
         INSERT INTO AudioTrack (Id, FilePath, FileName) VALUES (1, '{music}', 'a.mp3');
         INSERT INTO QueueSnapshot (Id, AlbumId, SnapshotName, SnapshotDate) VALUES (1, 99, 'Q', '2017-10-16');",
    )
    .await;
    assert!(test.import().await.is_err());
    assert!(test.library.albums().await.unwrap().is_empty());
}

#[tokio::test]
async fn import_needs_an_empty_library() {
    let test = Test::new().await;
    test.old_data(&[], "").await;
    test.library.create_album("Mine").await.unwrap();
    assert!(matches!(test.import().await, Err(Error::NotEmpty)));
}

#[tokio::test]
async fn a_backup_of_the_old_version_can_be_imported() {
    let test = Test::new().await;
    test.old_data(
        &["a.mp3"],
        "INSERT INTO Album (Id, AlbumName) VALUES (1, 'A');",
    )
    .await;
    let path = test.folder.path().join("old.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, content) in [
        ("settings.json", b"{\"SelectedAlbum\": 26}".to_vec()),
        (
            "amp_ef_core.sqlite",
            fs::read(test.folder.path().join("old/amp_ef_core.sqlite")).unwrap(),
        ),
    ] {
        zip.start_file(name, options).unwrap();
        std::io::Write::write_all(&mut zip, &content).unwrap();
    }
    zip.finish().unwrap();
    let (report, settings) = import(&test.library, &path).await.unwrap();
    assert_eq!(report.albums, count(1, 1));
    assert_eq!(settings.unwrap().selected_album, 26);
}

#[tokio::test]
async fn a_backup_restores_the_library_and_the_settings() {
    let test = Test::new().await;
    let files = test.files();
    let album = test.album(&["a.mp3"]).await;
    fs::write(&files.config, "{\"locale\":\"fi\"}").unwrap();
    let backup = test.folder.path().join("backup.zip");
    fs::write(&backup, "an older backup").unwrap();
    back_up(&test.library, &files, &backup).await.unwrap();

    test.library.rename_album(album, "Changed").await.unwrap();
    test.library.close().await;
    fs::write(&files.config, "{\"locale\":\"en\"}").unwrap();
    restore(&backup, &files).await.unwrap();

    let library = Library::open(&files.database).await.unwrap();
    assert_eq!(library.albums().await.unwrap()[0].name, "Album");
    assert_eq!(library.album_tracks(album).await.unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(&files.config).unwrap(),
        "{\"locale\":\"fi\"}"
    );
    // The replaced files are kept.
    let kept = Library::open(&test.folder.path().join("library.before-restore.sqlite"))
        .await
        .unwrap();
    assert_eq!(kept.albums().await.unwrap()[0].name, "Changed");
    let kept = fs::read_to_string(test.folder.path().join("config.before-restore.json")).unwrap();
    assert_eq!(kept, "{\"locale\":\"en\"}");
}

#[tokio::test]
async fn an_unusable_backup_changes_nothing() {
    let test = Test::new().await;
    let files = test.files();
    test.album(&["a.mp3"]).await;
    let good = test.folder.path().join("good.zip");
    back_up(&test.library, &files, &good).await.unwrap();
    test.library.close().await;
    let before = fs::read(&files.database).unwrap();

    let bytes = fs::read(&good).unwrap();
    let mut damaged = bytes.clone();
    damaged[200] ^= 0xFF;
    for content in [&b"text"[..], &bytes[..bytes.len() / 2], &damaged] {
        let bad = test.folder.path().join("bad.zip");
        fs::write(&bad, content).unwrap();
        assert!(restore(&bad, &files).await.is_err());
        assert_eq!(fs::read(&files.database).unwrap(), before);
    }
    assert!(!test
        .folder
        .path()
        .join("library.before-restore.sqlite")
        .exists());
}

#[tokio::test]
async fn the_search_covers_names_files_and_dates() {
    let test = Test::new().await;
    let album = test.album(&["first song.mp3", "second.mp3"]).await;
    let tracks = test.library.album_tracks(album).await.unwrap();
    let renamed = tracks.iter().find(|t| t.path.ends_with("second.mp3"));
    let renamed = renamed.unwrap();
    let library = &test.library;
    library
        .rename_track(renamed.track_id, Some("My Favourite"))
        .await
        .unwrap();
    // This has no file, so it has no date.
    fs::remove_file(test.path("second.mp3")).unwrap();

    let searchable = test.library.searchable_tracks(album).await.unwrap();
    let found = |text: &str| {
        let query = Query::parse(text);
        let found = searchable.iter().filter(|(_, track)| query.matches(track));
        found.map(|(id, _)| *id).collect::<Vec<_>>()
    };
    assert_eq!(found("").len(), 2);
    assert_eq!(found("favourite MY"), [renamed.id]);
    assert_eq!(found("song").len(), 1);
    assert_eq!(found(">2020-01-01").len(), 1);
    assert_eq!(found("<2020-01-01").len(), 0);
}
