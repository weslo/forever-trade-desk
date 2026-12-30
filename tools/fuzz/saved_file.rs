//! Tries to crash the reader of saved addon files.
//!
//!   cd tools/fuzz && cargo run --release -- -dict=words.dict -timeout=5
//!
//! It goes on until it finds a crash, or a file that takes over 5 seconds. Add `-max_total_time=60` for one minute.
//! What it found is in the new `crash-` file: make a test of it in `src/saved_file.rs`.

#![forbid(unsafe_code)]
#![no_main]

use libfuzzer_sys::fuzz_target;

#[cfg(windows)]
compile_error!("libFuzzer needs more than Rust on Windows. GitHub runs it on every pull request.");

#[path = "../../src/saved_file.rs"]
#[allow(dead_code)] // the part that opens files
mod saved_file;

fuzz_target!(|bytes: &[u8]| {
    let mut file = saved_file::SavedFile::new(bytes);
    while let Ok(Some(_)) = file.next_value() {}
    // Carrying on after an error mustn't crash it either
    let _ = file.next_value();
});
