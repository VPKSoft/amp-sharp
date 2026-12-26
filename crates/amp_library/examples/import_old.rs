//! Imports the data of the .NET version into a new database and prints the report.
//! Usage: cargo run --release -p amp_library --example import_old -- <old folder or backup> <new database>
use std::{path::Path, time::Instant};

use amp_library::{import::import, Library};

#[tokio::main]
async fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [source, target] = &arguments[..] else {
        panic!("the old data and the new database are needed");
    };
    let start = Instant::now();
    let library = Library::open(Path::new(target)).await.unwrap();
    let (report, settings) = import(&library, Path::new(source)).await.unwrap();
    library.close().await;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    eprintln!("{settings:#?}\n{:.1} s", start.elapsed().as_secs_f64());
}
