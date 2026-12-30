//! Times how long the app takes to read a saved addon file. REQ-050 says 20 MB in under 150 ms.
//!
//!   cargo bench --bench saved_file
//!
//! It makes up the files itself. The time includes getting them from the disk, but Windows and macOS keep a file
//! that was just used in memory, so the first read after starting the computer takes longer.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::time::Instant;

use forever_trade_desk::saved_file::{self, SavedFile};

const SIZE: usize = 20 * 1024 * 1024;

fn main() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("benchmark.lua");
    for (name, contents) in [
        ("Like ForeverTrading's", like_forever_trading()),
        ("Only tiny values", tiny_values()),
    ] {
        fs::write(&path, &contents).unwrap();
        let mut values = 0;
        let mut times: Vec<f64> = (0..21)
            .map(|_| {
                let start = Instant::now();
                values = read(&path);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "{name:<22} {:.1} MB, {values:>9} values: {:.0} ms (fastest {:.0}, slowest {:.0})",
            contents.len() as f64 / 1024.0 / 1024.0,
            times[times.len() / 2],
            times[0],
            times[times.len() - 1],
        );
    }
    fs::remove_file(&path).unwrap();
}

/// How many values a file has
fn read(path: &Path) -> usize {
    let bytes = saved_file::load(path).unwrap();
    let mut file = SavedFile::new(&bytes);
    let mut values = 0;
    while file.next_value().unwrap().is_some() {
        values += 1;
    }
    values
}

/// Items with a line of daily prices each, a name and a quality. 20 MB of them is about 110 days.
fn like_forever_trading() -> String {
    let items = 7_700;
    let days = "1zu,2s,2t,2r,2s,b4,3k;".repeat((SIZE - items * 70) / items / 22);
    let mut file = String::from("\r\nForeverTradingDB = {\r\n[\"realms\"] = {\r\n");
    file += "[\"eu-normal-Alliance\"] = {\r\n[\"days\"] = {\r\n";
    for item in 0..items {
        write!(file, "[{}] = \"{days}\",\r\n", 2589 + item * 7).unwrap();
    }
    file += "},\r\n},\r\n},\r\n[\"names\"] = {\r\n[\"enUS\"] = {\r\n";
    for item in 0..items {
        write!(file, "[{}] = \"Made-up Item {item}\",\r\n", 2589 + item * 7).unwrap();
    }
    file += "},\r\n},\r\n[\"quality\"] = {\r\n";
    for item in 0..items {
        write!(file, "[{}] = {},\r\n", 2589 + item * 7, item % 5).unwrap();
    }
    file + "},\r\n}\r\n"
}

/// The most work a file of this size can be
fn tiny_values() -> String {
    let mut file = String::from("\r\nTinyDB = {\r\n");
    while file.len() < SIZE {
        file += "[1] = 1,\r\n";
    }
    file + "}\r\n"
}
