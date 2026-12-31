//! Tries to crash the readers of saved addon files, and of Battle.net's list.
//!
//!   cd tools/fuzz && cargo run --release -- -dict=words.dict -timeout=5
//!
//! It goes on until it finds a crash, or a file that takes over 5 seconds. Add `-max_total_time=60` for one minute.
//! What it found is in the new `crash-` file: make a test of it next to the reader.

#![forbid(unsafe_code)]
#![allow(dead_code)] // it only needs the parts that read
#![no_main]

use libfuzzer_sys::fuzz_target;

#[cfg(windows)]
compile_error!("libFuzzer needs more than Rust on Windows. GitHub runs it on every pull request.");

#[path = "../../src/forever_trading.rs"]
mod forever_trading;
#[path = "../../src/game.rs"]
mod game;
#[path = "../../src/market.rs"]
mod market;
#[path = "../../src/saved_file.rs"]
mod saved_file;

fuzz_target!(|bytes: &[u8]| {
    let mut file = saved_file::SavedFile::new(bytes);
    while let Ok(Some(_)) = file.next_value() {}
    // Carrying on after an error mustn't crash it either
    let _ = file.next_value();

    // As a market's tables, because the rest is always the same and would only take time to find
    let start: &[u8] = b"ForeverTradingDB={[\"realms\"]={[\"us-pvp-Horde\"]={";
    let file = [start, bytes, b"}}}"].concat();
    let _ = forever_trading::read(&file, 1_800_000_000);

    let _ = game::installed(bytes);
});
