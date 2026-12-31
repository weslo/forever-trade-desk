//! Asks the system to show something that the app doesn't: a page in the browser, or a file in its folder.

use std::path::Path;
use std::process::Command;

const FOREVER_TRADING: &str = "https://github.com/thewoolfi/ForeverTrading";

/// Opens the page of the addon, where people can get it.
pub fn show_forever_trading() {
    start(opener().arg(FOREVER_TRADING));
}

/// Opens the folder of a file, with the file selected.
pub fn show_file(path: &Path) {
    let mut opener = opener();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer has rules of its own for quotes, and no name of a file can hold one
        opener.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    #[cfg(not(windows))]
    opener.arg("-R").arg(path);
    start(&mut opener);
}

/// The system's own program for this. It has its whole path, so another one with the same name can't take its place.
fn opener() -> Command {
    if cfg!(windows) {
        let windows = std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
        Command::new(Path::new(&windows).join("explorer.exe"))
    } else {
        Command::new("/usr/bin/open")
    }
}

/// Nobody waits for it. If it fails, nothing opens.
fn start(program: &mut Command) {
    let _ = program.spawn();
}
