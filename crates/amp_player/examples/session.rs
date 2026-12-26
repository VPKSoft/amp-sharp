//! Plays an album unattended, muted, on the real output device and reports what went wrong.
//! Usage: cargo run --release -p amp_player --example session -- <database> <album id> <minutes>
//!
//! Most of each track is jumped over, so that many files are opened, moved and played to their end.
//! The counters of the database change, so use a copy.
use std::{
    collections::HashMap,
    path::Path,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use amp_library::Library;
use amp_player::{engine::Engine, start, Command, Notice, Player};
use tokio::{sync::mpsc::unbounded_channel, time::sleep};

#[tokio::main]
async fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [database, album, minutes] = &arguments[..] else {
        panic!("the database, album and minutes are needed");
    };
    let database = Path::new(database);
    let length = Duration::from_secs_f64(minutes.parse::<f64>().unwrap() * 60.0);
    let library = Library::open(database).await.unwrap();
    let (events, receiver) = unbounded_channel();
    let (notices, mut notice_receiver) = unbounded_channel();
    let engine = Engine::start(events);
    let underruns = engine.underruns();
    let state = database.with_extension("state.json");
    let player = Player::new(library, engine, Default::default(), state, notices)
        .await
        .unwrap();
    let handle = start(player, receiver);
    handle.send(Command::SetVolume(0.0));
    handle.send(Command::SelectAlbum(album.parse().unwrap()));
    handle.send(Command::Next);

    let begin = Instant::now();
    let (mut tracks, mut previous, mut changed) = (0_u32, None, Instant::now());
    let mut slowest = Duration::ZERO;
    let mut formats: HashMap<String, u32> = HashMap::new();
    let mut problems = Vec::new();
    let (mut failed, mut failed_seeks, mut unknown_lengths) = (0, 0, 0);
    while begin.elapsed() < length {
        sleep(Duration::from_millis(20)).await;
        while let Ok(notice) = notice_receiver.try_recv() {
            println!("{:>7.1} s  {notice:?}", begin.elapsed().as_secs_f64());
            match notice {
                Notice::TrackFailed { .. } => failed += 1,
                // The track continues where it was, so go on from here.
                Notice::SeekFailed(_) => {
                    failed_seeks += 1;
                    handle.send(Command::Next);
                }
                notice => problems.push(format!("{notice:?}")),
            }
        }
        let state = handle.state.borrow().clone();
        // The position is 0 until the file is open.
        let current = state.current.filter(|_| *handle.position.borrow() > 0.0);
        let id = current
            .as_ref()
            .map(|track| (track.album_track_id, track.path.clone()));
        if let Some(track) = current.filter(|_| id != previous) {
            slowest = slowest.max(changed.elapsed());
            (previous, changed) = (id, Instant::now());
            tracks += 1;
            let extension = Path::new(&track.path).extension().unwrap_or_default();
            *formats
                .entry(extension.to_string_lossy().to_lowercase())
                .or_default() += 1;
            sleep(Duration::from_millis(150)).await;
            let Some(duration) = track.duration else {
                unknown_lengths += 1;
                handle.send(Command::Next);
                continue;
            };
            match tracks % 20 {
                // Skipping, pausing and going back.
                5 => handle.send(Command::Next),
                10 => {
                    handle.send(Command::Pause);
                    sleep(Duration::from_millis(200)).await;
                    handle.send(Command::Resume);
                    handle.send(Command::Seek(duration - 0.5));
                }
                15 => handle.send(Command::Previous),
                _ => handle.send(Command::Seek(duration - 0.5)),
            }
        }
        if changed.elapsed() > Duration::from_secs(20) {
            problems.push(format!(
                "stuck: {previous:?} at {}",
                *handle.position.borrow()
            ));
            handle.send(Command::Next);
            changed = Instant::now();
        }
    }
    handle.shut_down().await;
    println!(
        "{tracks} tracks in {:.1} min {formats:?}, slowest change {:.1} s, gaps {}",
        begin.elapsed().as_secs_f64() / 60.0,
        slowest.as_secs_f64(),
        underruns.load(Ordering::Relaxed)
    );
    println!(
        "{failed} failed files, {failed_seeks} failed seeks, {unknown_lengths} unknown lengths"
    );
    println!("{} problems {problems:#?}", problems.len());
}
