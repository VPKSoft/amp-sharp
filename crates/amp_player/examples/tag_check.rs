//! Changes the tags of all music files in a folder and checks that the sound stays the same.
//!
//! This changes the files, so use copies:
//! `cargo run --release -p amp_player --example tag_check -- <folder with copies>`

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::Mutex,
};

use amp_library::tags::{read_picture, read_tags, write_tags};
use amp_player::decode::open_file;

/// The number of samples and their hash.
fn sound(path: &Path) -> Result<(u64, u64), String> {
    let mut hasher = DefaultHasher::new();
    let mut count = 0;
    for sample in open_file(path, 0.0)? {
        sample.to_bits().hash(&mut hasher);
        count += 1;
    }
    Ok((count, hasher.finish()))
}

async fn check(path: &Path) -> Result<(), String> {
    let text = |error: amp_library::Error| error.to_string();
    let before = sound(path).map_err(|error| format!("not playable before: {error}"))?;
    let picture = read_picture(path).await.map_err(text)?;
    let (mut tags, _) = read_tags(path).await.map_err(text)?;
    let original = tags.clone();
    tags.title = "Testi ääkköset 音楽 — a longer title than the one in the file had".repeat(3);
    tags.genre = "Test".into();
    write_tags(path, &tags).await.map_err(text)?;
    if sound(path)? != before {
        return Err("THE SOUND CHANGED".into());
    }
    if read_picture(path).await.map_err(text)? != picture {
        return Err("THE PICTURE CHANGED".into());
    }
    write_tags(path, &original).await.map_err(text)?;
    let mut restored = read_tags(path).await.map_err(text)?.0;
    // The leading zeros aren't kept.
    let number = |text: &str| text.trim_start_matches('0').to_string();
    if number(&restored.track_number) == number(&original.track_number) {
        restored.track_number.clone_from(&original.track_number);
    }
    if restored != original {
        return Err(format!(
            "OTHER TAGS AFTER RESTORING: {original:?} {restored:?}"
        ));
    }
    if sound(path)? != before {
        return Err("THE SOUND CHANGED".into());
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let folder = std::env::args().nth(1).expect("a folder is needed");
    let files = std::fs::read_dir(folder).expect("the folder can't be read");
    let files = Mutex::new(files.flatten().map(|f| f.path()).collect::<Vec<PathBuf>>());
    let results = Mutex::new(HashMap::<String, (u32, u32)>::new());
    let runtime = tokio::runtime::Handle::current();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let next = files.lock().unwrap().pop();
                let Some(path) = next else { break };
                let result = runtime.block_on(check(&path));
                let extension = path.extension().unwrap_or_default().to_string_lossy();
                let mut results = results.lock().unwrap();
                let (passed, failed) = results.entry(extension.to_lowercase()).or_default();
                match result {
                    Ok(()) => *passed += 1,
                    Err(error) => {
                        *failed += 1;
                        println!("{}: {error}", path.display());
                    }
                }
            });
        }
    });
    println!("passed and failed by type: {:?}", results.lock().unwrap());
}
