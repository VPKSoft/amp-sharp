//! Adding music, tags, images, saved queues and replacing the library.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use amp_core::{queue::Queue, TrackId};
use amp_library::{
    backup::{back_up, prepare_import, prepare_restore, Files},
    files::FileState,
    scan::{Monitor, Progress},
    tags::{read_picture, read_tags, write_tags, FileTags},
    AlbumTrack, Error, Library, QueueKind, SharedTags, TrackInfo,
};
use tempfile::TempDir;

struct Test {
    folder: TempDir,
    library: Library,
    album: i64,
}

impl Test {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(&folder.path().join("library.sqlite"))
            .await
            .unwrap();
        let album = library.create_album("Album").await.unwrap();
        Self {
            folder,
            library,
            album,
        }
    }

    /// Writes a file to the music folder and returns its path.
    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.music().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    }

    async fn tagged(&self, name: &str, tags: FileTags) -> PathBuf {
        let path = self.file(name, &mp3());
        write_tags(&path, &tags).await.unwrap();
        path
    }

    fn music(&self) -> PathBuf {
        self.folder.path().join("music")
    }

    async fn add(&self, path: &Path) -> amp_library::scan::AddReport {
        let added = self
            .library
            .add_music(self.album, vec![path.to_path_buf()], quiet());
        added.await.unwrap().unwrap()
    }

    async fn tracks(&self) -> Vec<AlbumTrack> {
        self.library.album_tracks(self.album).await.unwrap()
    }

    fn files(&self) -> Files {
        Files {
            database: self.folder.path().join("library.sqlite"),
            config: self.folder.path().join("config.json"),
        }
    }
}

fn quiet() -> Arc<Monitor> {
    Monitor::new(|_| {})
}

/// Ten silent MP3 frames.
fn mp3() -> Vec<u8> {
    let mut frame = vec![0; 417];
    frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
    frame.repeat(10)
}

/// A second of silence.
fn wav() -> Vec<u8> {
    let data = vec![0_u8; 16_000];
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(8_000_u32.to_le_bytes());
    file.extend(16_000_u32.to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

fn tags(artist: &str, title: &str) -> FileTags {
    FileTags {
        artist: artist.into(),
        title: title.into(),
        ..Default::default()
    }
}

fn png() -> Vec<u8> {
    b"\x89PNG\r\n\x1a\nimage".to_vec()
}

#[tokio::test]
async fn tags_are_written_and_the_sound_stays() {
    let test = Test::new().await;
    let all = FileTags {
        title: "Säkeet".into(),
        artist: "音楽".into(),
        album: "Album".into(),
        album_artist: "Many".into(),
        original_artist: "First".into(),
        conductor: "Leader".into(),
        genre: "Folk".into(),
        year: "1999".into(),
        track_number: "3".into(),
        track_total: "12".into(),
        comment: "Good".into(),
        copyright: "Someone".into(),
        lyrics: "One\nTwo".into(),
    };
    let path = test.file("a.mp3", &mp3());
    write_tags(&path, &all).await.unwrap();
    let (read, info) = read_tags(&path).await.unwrap();
    assert_eq!(read, all);
    assert_eq!(
        (info.format.as_str(), info.sample_rate),
        ("MP3", Some(44_100))
    );
    assert!(fs::read(&path).unwrap().ends_with(&mp3()));

    // Only the changed tag changes, and an empty one is removed.
    let changed = FileTags {
        title: "New".into(),
        comment: String::new(),
        ..all
    };
    write_tags(&path, &changed).await.unwrap();
    assert_eq!(read_tags(&path).await.unwrap().0, changed);

    let path = test.file("a.wav", &wav());
    write_tags(&path, &tags("A", "B")).await.unwrap();
    assert_eq!(read_tags(&path).await.unwrap().0, tags("A", "B"));
    // No temporary files are left.
    assert_eq!(fs::read_dir(test.music()).unwrap().count(), 2);
}

#[cfg(windows)]
#[tokio::test]
async fn writing_tags_keeps_the_creation_time() {
    use std::{os::windows::fs::FileTimesExt, time::Duration};
    let test = Test::new().await;
    let path = test.file("a.mp3", &mp3());
    let old = std::time::SystemTime::now() - Duration::from_secs(1_000_000);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_times(fs::FileTimes::new().set_created(old))
        .unwrap();
    drop(file);
    let created = path.metadata().unwrap().created().unwrap();
    write_tags(&path, &tags("A", "B")).await.unwrap();
    assert_eq!(path.metadata().unwrap().created().unwrap(), created);
}

#[tokio::test]
async fn a_file_that_is_not_music_is_not_changed() {
    let test = Test::new().await;
    let path = test.file("a.mp3", b"text");
    assert!(read_tags(&path).await.is_err());
    assert!(matches!(
        write_tags(&path, &tags("A", "B")).await,
        Err(Error::Tags(..))
    ));
    assert_eq!(fs::read(&path).unwrap(), b"text");
    assert_eq!(fs::read_dir(test.music()).unwrap().count(), 1);
}

#[tokio::test]
async fn a_read_only_file_is_not_changed() {
    let test = Test::new().await;
    let path = test.file("a.mp3", &mp3());
    let set = |read_only| {
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(read_only);
        fs::set_permissions(&path, permissions).unwrap();
    };
    set(true);
    let written = write_tags(&path, &tags("A", "B")).await;
    let kept = path.metadata().unwrap().permissions().readonly();
    // Windows can't delete a read-only file.
    set(false);
    assert!(matches!(written, Err(Error::ReadOnly(_))));
    assert!(kept);
    assert_eq!(fs::read(&path).unwrap(), mp3());
}

#[tokio::test]
async fn folders_are_added_with_their_tags() {
    let test = Test::new().await;
    let full = FileTags {
        year: "2001-05-06".into(),
        genre: "Folk".into(),
        ..tags("Artist", "Title")
    };
    test.tagged("a/one.MP3", full).await;
    test.file("a/b/two.wav", &wav());
    test.file("a/damaged.mp3", b"text");
    test.file("a/old.wma", b"wma");
    test.file("a/cover.jpg", b"image");

    let report = test.add(&test.music()).await;
    assert_eq!((report.added, report.existing), (3, 0));
    assert_eq!(report.unsupported.len(), 1);
    assert_eq!(report.without_tags.len(), 1);
    assert!(report.unreadable.is_empty());
    let tracks = test.tracks().await;
    let one = tracks.iter().find(|t| t.path.ends_with("one.MP3")).unwrap();
    assert_eq!(one.artist.as_deref(), Some("Artist"));
    assert_eq!(one.year.as_deref(), Some("2001"));
    assert_eq!((one.rating, one.state), (None, FileState::Ok));
    let found = test.library.searchable_tracks(test.album).await.unwrap();
    let query = amp_core::search::Query::parse("folk");
    assert_eq!(found.iter().filter(|(_, t)| query.matches(t)).count(), 1);

    // Again to the same album, and to another one.
    let again = test.add(&test.music()).await;
    assert_eq!((again.added, again.existing), (0, 3));
    let other = test.library.create_album("Other").await.unwrap();
    let sources = vec![test.music().join("a").join("one.MP3")];
    let report = test.library.add_music(other, sources, quiet()).await;
    assert_eq!(report.unwrap().unwrap().added, 1);
    assert_eq!(
        test.library.album_tracks(other).await.unwrap()[0].track_id,
        one.track_id
    );
}

#[tokio::test]
async fn a_missing_folder_is_reported() {
    let test = Test::new().await;
    let report = test.add(&test.folder.path().join("nothing")).await;
    assert_eq!((report.added, report.unreadable.len()), (0, 1));
}

#[cfg(windows)]
#[tokio::test]
async fn the_case_of_a_path_does_not_matter() {
    let test = Test::new().await;
    let path = test.file("a.mp3", &mp3());
    test.add(&path).await;
    let upper = path.to_str().unwrap().to_uppercase();
    let report = test.add(Path::new(&upper)).await;
    assert_eq!((report.added, report.existing), (0, 1));
}

#[tokio::test]
async fn progress_is_reported_and_cancelling_changes_nothing() {
    let test = Test::new().await;
    for index in 0..20 {
        test.file(&format!("{index}.mp3"), &mp3());
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let monitor = Monitor::new(move |progress| sink.lock().unwrap().push(progress));
    let add = |monitor| {
        test.library
            .add_music(test.album, vec![test.music()], monitor)
    };
    let cancelled = quiet();
    cancelled.cancel();
    assert_eq!(add(cancelled).await.unwrap(), None);
    assert!(test.tracks().await.is_empty());

    assert_eq!(add(monitor).await.unwrap().unwrap().added, 20);
    let last = seen.lock().unwrap().last().copied();
    let expected = Progress {
        done: 20,
        total: Some(20),
    };
    assert_eq!(last, Some(expected));

    let cancelled = quiet();
    cancelled.cancel();
    assert_eq!(
        test.library.update_tags(None, cancelled).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn tags_changed_elsewhere_are_read_again() {
    let test = Test::new().await;
    let path = test.tagged("a.mp3", tags("Old", "Title")).await;
    let damaged = test.tagged("b.mp3", tags("Kept", "Title")).await;
    test.add(&test.music()).await;
    let id = test.tracks().await[0].track_id;
    test.library.set_rating(&[id], Some(800)).await.unwrap();
    test.library.rename_track(id, Some("Own")).await.unwrap();

    write_tags(&path, &tags("New", "Title")).await.unwrap();
    fs::write(&damaged, "text").unwrap();
    let report = test.library.update_tags(Some(test.album), quiet()).await;
    let report = report.unwrap().unwrap();
    assert_eq!((report.updated, report.failed.len()), (1, 1));
    let tracks = test.tracks().await;
    assert_eq!(tracks[0].artist.as_deref(), Some("New"));
    assert_eq!(tracks[0].rating, Some(800));
    assert_eq!(tracks[0].custom_name.as_deref(), Some("Own"));
    assert_eq!(tracks[1].artist.as_deref(), Some("Kept"));
}

#[tokio::test]
async fn track_information_is_changed() {
    let test = Test::new().await;
    let path = test.tagged("a.mp3", tags("Artist", "Title")).await;
    test.add(&path).await;
    let id = test.tracks().await[0].track_id;

    // Only in the library.
    let details = test.library.track_details(id).await.unwrap();
    let info = TrackInfo {
        title: "Own title".into(),
        ..details.info
    };
    test.library.set_track_info(id, &info).await.unwrap();
    assert_eq!(read_tags(&path).await.unwrap().0.title, "Title");

    // Also in the file. The user's own title stays in the library.
    let new = FileTags {
        artist: "New".into(),
        title: "File title".into(),
        genre: "Folk".into(),
        ..Default::default()
    };
    test.library.set_file_tags(id, &new).await.unwrap();
    assert_eq!(read_tags(&path).await.unwrap().0, new);
    let info = test.library.track_details(id).await.unwrap().info;
    assert_eq!(
        (info.artist.as_str(), info.title.as_str()),
        ("New", "Own title")
    );
}

#[tokio::test]
async fn images_are_chosen_and_removed() {
    let test = Test::new().await;
    let path = test.file("a.mp3", &mp3());
    test.add(&path).await;
    let id = test.tracks().await[0].track_id;
    assert_eq!(test.library.track_image(id).await.unwrap(), None);
    assert_eq!(read_picture(&path).await.unwrap(), None);

    let image = test.file("cover.png", &png());
    let set = |path| test.library.set_track_image(id, path);
    set(Some(image.as_path())).await.unwrap();
    assert_eq!(test.library.track_image(id).await.unwrap(), Some(png()));
    assert!(test.library.track_details(id).await.unwrap().has_image);
    // A file that isn't an image doesn't replace it.
    assert!(matches!(
        set(Some(path.as_path())).await,
        Err(Error::InvalidImage(_))
    ));
    assert_eq!(test.library.track_image(id).await.unwrap(), Some(png()));
    set(None).await.unwrap();
    assert_eq!(test.library.track_image(id).await.unwrap(), None);
}

#[tokio::test]
async fn saved_queues_are_changed_and_copied() {
    let test = Test::new().await;
    for name in ["a.mp3", "b.mp3", "c.mp3"] {
        test.file(name, &mp3());
    }
    test.add(&test.music()).await;
    let tracks = test.tracks().await;
    let ids: Vec<_> = tracks.iter().map(|t| t.id).collect();
    let mut queue = Queue::default();
    queue.append(&ids);
    let id = test.library.create_saved_queue(test.album, "Queue", &queue);
    let id = id.await.unwrap();

    // A track that isn't in the album anymore stays in the saved queue.
    test.library.remove_from_album(&ids[..1]).await.unwrap();
    let items = test.library.saved_queue_items(id).await.unwrap();
    let in_album: Vec<_> = items.iter().map(|item| item.in_album).collect();
    assert_eq!(in_album, [false, true, true]);
    let order: Vec<TrackId> = [2, 0].map(|index: usize| items[index].track_id).to_vec();
    test.library.change_saved_queue(id, &order).await.unwrap();
    let items = test.library.saved_queue_items(id).await.unwrap();
    assert_eq!(
        items.iter().map(|item| item.track_id).collect::<Vec<_>>(),
        order
    );

    let target = test.folder.path().join("copies");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("02 a.mp3"), "other").unwrap();
    let copy = || test.library.copy_saved_queue(id, target.clone(), quiet());
    let report = copy().await.unwrap();
    assert_eq!((report.copied, report.existing.len()), (1, 1));
    assert_eq!(fs::read(target.join("01 c.mp3")).unwrap(), mp3());
    assert_eq!(fs::read(target.join("02 a.mp3")).unwrap(), b"other");
    assert_eq!(copy().await.unwrap().copied, 0);
    let main = test
        .library
        .queue(test.album, QueueKind::Main)
        .await
        .unwrap();
    assert!(main.is_empty());
}

#[tokio::test]
async fn the_library_is_replaced_only_when_the_new_one_is_ready() {
    let test = Test::new().await;
    let files = test.files();
    let backup = test.folder.path().join("backup.zip");
    back_up(&test.library, &files, &backup).await.unwrap();
    test.library
        .rename_album(test.album, "Changed")
        .await
        .unwrap();

    let broken = test.file("broken.zip", b"zip");
    assert!(prepare_restore(&broken, &files).await.is_err());
    assert!(prepare_import(&test.music(), &files).await.is_err());
    // Preparing doesn't change anything, and the library is still usable.
    let replacement = prepare_restore(&backup, &files).await.unwrap();
    assert_eq!(test.library.albums().await.unwrap()[0].name, "Changed");

    test.library.close().await;
    replacement.finish(&files).unwrap();
    let library = Library::open(&files.database).await.unwrap();
    assert_eq!(library.albums().await.unwrap()[0].name, "Album");
    library.close().await;
    let path = test.folder.path().join("library.before-restore.sqlite");
    let kept = Library::open(&path).await.unwrap();
    assert_eq!(kept.albums().await.unwrap()[0].name, "Changed");
    kept.close().await;
}

#[tokio::test]
async fn moved_files_are_found_and_keep_their_ratings() {
    let test = Test::new().await;
    let named = |artist: &str| tags(artist, "Song");
    test.tagged("old/A/One/01.mp3", named("First")).await;
    test.tagged("old/B/One/01.mp3", named("Second one")).await;
    test.tagged("old/edited/a/b/02.mp3", named("Edited")).await;
    test.tagged("old/gone.mp3", named("Gone")).await;
    test.tagged("old/copied.mp3", named("Copied")).await;
    test.tagged("old/again.mp3", named("Again")).await;
    test.add(&test.music()).await;
    let old = test.tracks().await;
    let ids: Vec<TrackId> = old.iter().map(|track| track.track_id).collect();
    test.library.set_rating(&ids, Some(900)).await.unwrap();

    let new = test.folder.path().join("new");
    fs::rename(test.music().join("old"), &new).unwrap();
    fs::remove_file(new.join("gone.mp3")).unwrap();
    // Two equal copies: neither is chosen.
    for copy in ["x", "y"] {
        fs::create_dir(new.join(copy)).unwrap();
        fs::copy(new.join("copied.mp3"), new.join(copy).join("copied.mp3")).unwrap();
    }
    fs::remove_file(new.join("copied.mp3")).unwrap();
    // The size changes, but the folders are the same.
    let edited = new.join("edited/a/b/02.mp3");
    let long = tags(&"Long name ".repeat(200), "Song");
    write_tags(&edited, &long).await.unwrap();
    // The user already added one of the files again.
    test.add(&new.join("again.mp3")).await;

    let cancelled = quiet();
    cancelled.cancel();
    let find = |monitor| test.library.find_moved(new.clone(), monitor);
    assert_eq!(find(cancelled).await.unwrap(), None);

    let report = find(quiet()).await.unwrap().unwrap();
    let name = |path: &String| Path::new(path).file_name().unwrap().to_owned();
    assert_eq!(report.found.len(), 3, "{report:?}");
    assert_eq!(report.combined.len(), 1, "{report:?}");
    assert_eq!(
        report.ambiguous.iter().map(name).collect::<Vec<_>>(),
        ["copied.mp3"]
    );
    assert_eq!(
        report.not_found.iter().map(name).collect::<Vec<_>>(),
        ["gone.mp3"]
    );

    let tracks = test.tracks().await;
    assert_eq!(tracks.len(), 6);
    assert!(tracks.iter().all(|track| track.rating == Some(900)));
    for before in old.iter().filter(|t| t.path.contains("01.mp3")) {
        let after = tracks
            .iter()
            .find(|t| t.track_id == before.track_id)
            .unwrap();
        assert_eq!(
            (after.state, &after.artist),
            (FileState::Ok, &before.artist)
        );
        let (file, _) = read_tags(Path::new(&after.path)).await.unwrap();
        assert_eq!(Some(file.artist), after.artist);
    }
    // Nothing more is found.
    let report = find(quiet()).await.unwrap().unwrap();
    assert!(report.found.is_empty() && report.combined.is_empty());
}

#[tokio::test]
async fn a_file_of_another_track_is_not_taken() {
    let test = Test::new().await;
    test.tagged("old/A/01.mp3", tags("Artist", "Song")).await;
    test.add(&test.music()).await;
    fs::remove_dir_all(test.music()).unwrap();
    // The same name and one folder aren't enough when the size differs.
    test.tagged("new/A/01.mp3", tags(&"Other ".repeat(300), "Song"))
        .await;
    let report = test.library.find_moved(test.music(), quiet()).await;
    let report = report.unwrap().unwrap();
    assert_eq!((report.found.len(), report.not_found.len()), (0, 1));
}

#[tokio::test]
async fn the_tags_of_several_files_are_changed() {
    let test = Test::new().await;
    let file = |artist: &str, title: &str| FileTags {
        album: "Same".into(),
        comment: "Old".into(),
        ..tags(artist, title)
    };
    let one = test.tagged("1.mp3", file("One", "First")).await;
    let two = test.tagged("2.mp3", file("Two", "Second")).await;
    let locked = test.tagged("3.mp3", file("Two", "Third")).await;
    test.add(&test.music()).await;
    let ids: Vec<TrackId> = test.tracks().await.iter().map(|t| t.track_id).collect();

    let shared = test.library.shared_tags(&ids, quiet()).await;
    let shared = shared.unwrap().unwrap().tags;
    assert_eq!((shared.artist, shared.album), (None, Some("Same".into())));
    assert_eq!(shared.genre, Some(String::new()));

    let read_only = |value| {
        let mut permissions = fs::metadata(&locked).unwrap().permissions();
        permissions.set_readonly(value);
        fs::set_permissions(&locked, permissions).unwrap();
    };
    read_only(true);
    let changes = SharedTags {
        artist: Some(" Two ".into()),
        comment: Some(String::new()),
        ..Default::default()
    };
    let change = |monitor| test.library.change_tags(&ids, changes.clone(), monitor);
    let report = change(quiet()).await.unwrap();
    assert_eq!((report.changed, report.failed.len()), (2, 1), "{report:?}");
    let report = change(quiet()).await.unwrap();
    assert_eq!((report.unchanged, report.failed.len()), (2, 1));
    read_only(false);

    for (path, title) in [(&one, "First"), (&two, "Second")] {
        let (tags, _) = read_tags(path).await.unwrap();
        let actual = [&tags.artist, &tags.title, &tags.album, &tags.comment];
        assert_eq!(actual, ["Two", title, "Same", ""]);
    }
    let artists = test.tracks().await.into_iter().map(|t| t.artist);
    assert!(artists
        .into_iter()
        .all(|artist| artist.as_deref() == Some("Two")));

    let cancelled = quiet();
    cancelled.cancel();
    let report = change(cancelled).await.unwrap();
    assert!(report.cancelled && report.changed == 0);
}

#[tokio::test]
async fn the_tags_of_a_playing_file_are_changed() {
    use std::io::Read;
    let test = Test::new().await;
    let path = test.tagged("a.mp3", tags("Artist", "Song")).await;
    let before = fs::read(&path).unwrap();
    let mut playing = fs::File::open(&path).unwrap();
    write_tags(&path, &tags("Changed", "Song")).await.unwrap();
    assert_eq!(read_tags(&path).await.unwrap().0.artist, "Changed");
    // The player still reads the old file, and no copies are left.
    let mut rest = Vec::new();
    playing.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, before);
    assert_eq!(fs::read_dir(test.music()).unwrap().count(), 1);
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const TEMPORARY: u32 = 0x100;
        let attributes = fs::metadata(&path).unwrap().file_attributes();
        assert_eq!(attributes & TEMPORARY, 0);
    }
}
