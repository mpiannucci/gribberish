//! Times what readers spend their time on, for each file given: scanning for messages,
//! and decoding the values and working out the coordinates of the first message.
//!
//! Compare the best times of two builds on an otherwise idle machine.

use std::hint::black_box;
use std::time::{Duration, Instant};

use gribberish::message::read_messages;
use gribberish::message_metadata::scan_message_metadata;

/// The fastest of the runs that fit in a quarter of a second, in milliseconds.
fn best<T>(mut run: impl FnMut() -> T) -> f64 {
    let start = Instant::now();
    let mut best = f64::INFINITY;
    while best.is_infinite() || start.elapsed() < Duration::from_millis(250) {
        let start = Instant::now();
        black_box(run());
        best = best.min(start.elapsed().as_secs_f64() * 1e3);
    }
    best
}

fn main() {
    println!(
        "{:<52} {:>9} {:>9} {:>9} {:>9}  packing",
        "file", "points", "scan ms", "data ms", "coord ms"
    );
    for path in std::env::args().skip(1) {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let Some(message) = read_messages(&bytes).next() else {
            eprintln!("{path}: no GRIB messages");
            continue;
        };
        let points = match message.data() {
            Ok(values) => values.len(),
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        println!(
            "{:<52} {points:>9} {:>9.3} {:>9.3} {:>9.3}  {}",
            path.rsplit('/').next().unwrap_or(&path),
            best(|| scan_message_metadata(&bytes)),
            best(|| message.data()),
            best(|| message.latlng_projector().map(|p| p.lat_lng())),
            message.data_compression_type().unwrap_or_default(),
        );
    }
}
