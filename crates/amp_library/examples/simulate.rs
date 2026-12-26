//! Plays every album with the random selection and prints how it works with the real library.
//! Usage: cargo run --release -p amp_library --example simulate -- <database>
use std::{collections::HashMap, path::Path, time::Instant};

use amp_core::{
    memory::Memory,
    selection::{group_sizes, select, Group, SelectionSettings},
    track_name::{track_name, NameParts, NameSettings},
};
use amp_library::Library;
use rand::{rngs::StdRng, SeedableRng};

const COUNT: usize = 5000;

#[tokio::main]
async fn main() {
    let path = std::env::args().nth(1).expect("the database is needed");
    let library = Library::open(Path::new(&path)).await.unwrap();
    println!("Groups: {:?}", Group::ALL);
    for album in library.albums().await.unwrap() {
        let tracks = library.album_tracks(album.id).await.unwrap();
        let candidates: Vec<_> = tracks.iter().map(|t| t.candidate()).collect();
        println!(
            "\n{}: {} tracks {:?}",
            album.name,
            tracks.len(),
            group_sizes(&candidates)
        );
        if candidates.is_empty() {
            continue;
        }
        let groups: HashMap<_, _> = candidates
            .iter()
            .map(|c| (c.id, (c.track_id, c.group())))
            .collect();
        for memory_size in [100, 200, 500] {
            let settings = SelectionSettings {
                memory: memory_size,
                ..Default::default()
            };
            let mut rng = StdRng::seed_from_u64(1);
            let mut memory = Memory::default();
            let mut played = [0; 4];
            let start = Instant::now();
            for _ in 0..COUNT {
                let Some(id) = select(&candidates, &memory, &settings, &mut rng) else {
                    break;
                };
                let (track, group) = groups[&id];
                played[group as usize] += 1;
                memory.remember(track);
            }
            let shares = played.map(|n| format!("{:.1} %", 100.0 * f64::from(n) / COUNT as f64));
            let time = start.elapsed().as_micros() / COUNT as u128;
            println!(
                "  memory {memory_size}: {} ({time} µs each)",
                shares.join(", ")
            );
        }
        let name = |index: usize| {
            let t = &tracks[index];
            let parts = NameParts {
                artist: t.artist.as_deref(),
                album: t.album.as_deref(),
                track_number: t.track_number.as_deref(),
                title: t.title.as_deref(),
                year: t.year.as_deref(),
                custom_name: t.custom_name.as_deref(),
                path: &t.path,
            };
            track_name(&parts, &NameSettings::default())
        };
        (0..tracks.len())
            .step_by(tracks.len().div_ceil(6))
            .for_each(|i| println!("  {}", name(i)));
    }
}
