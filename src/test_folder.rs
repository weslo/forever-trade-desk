//! A folder for a test, and the file that an addon saves in a made-up game

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};
use std::{env, fs, process, thread};

/// It isn't there until the test makes it, and it's deleted when the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(test: &str) -> Self {
        // Tests run at the same time, and two can have the same name
        static FOLDERS: AtomicU32 = AtomicU32::new(0);
        let n = FOLDERS.fetch_add(1, Ordering::Relaxed);
        // People's names are in these paths, so not every letter is a plain one
        let name = format!("forever-trade-desk-{}-{n}-{test}-é名", process::id());
        let folder = env::temp_dir().join(name);
        // A process can have the number of an earlier one, and a test that was stopped leaves its folder there
        let _ = fs::remove_dir_all(&folder);
        Self(folder)
    }

    /// Every file and folder in it, when it last changed, and what's in it
    pub fn everything(&self) -> Vec<(PathBuf, SystemTime, Vec<u8>)> {
        let mut found = Vec::new();
        let mut folders = vec![self.0.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let changed = fs::metadata(&path).unwrap().modified().unwrap();
                let mut bytes = Vec::new();
                if path.is_dir() {
                    folders.push(path.clone());
                } else {
                    bytes = fs::read(&path).unwrap();
                }
                found.push((path, changed, bytes));
            }
        }
        found.sort();
        found
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // The app that used it can still be closing its files
        for _ in 0..100 {
            match fs::remove_dir_all(&self.0) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    thread::sleep(Duration::from_millis(10));
                }
                _ => return,
            }
        }
    }
}

/// Where a game keeps ForeverTrading's file for an account
pub fn file_of(game: &Path, account: &str) -> PathBuf {
    let account = game.join("WTF").join("Account").join(account);
    account.join("SavedVariables").join("ForeverTrading.lua")
}

/// The addon's file with these prices in it
pub fn file(prices: &str) -> String {
    let file = format!(
        r#"
ForeverTradingDB = {{
["realms"] = {{
["eu-normal-Alliance"] = {{
["snaps"] = {{
{prices}
}},
}},
}},
}}
"#
    );
    file.replace('\n', "\r\n")
}
