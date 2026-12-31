//! A folder for a test

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;
use std::{env, fs, process};

/// It isn't there until the test makes it, and it's deleted when the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(test: &str) -> Self {
        // Tests run at the same time, and two can have the same name
        static FOLDERS: AtomicU32 = AtomicU32::new(0);
        let n = FOLDERS.fetch_add(1, Ordering::Relaxed);
        // People's names are in these paths, so not every letter is a plain one
        let name = format!("forever-trade-desk-{}-{n}-{test}-é名", process::id());
        Self(env::temp_dir().join(name))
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
        let _ = fs::remove_dir_all(&self.0);
    }
}
