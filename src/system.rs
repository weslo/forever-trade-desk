//! Asks the system to show something that the app doesn't: a page in the browser, or a file in its folder. Also where the
//! user keeps what they download.

use std::env;
use std::path::{Path, PathBuf};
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

/// The user's own folder for what they download. This doesn't look if it's there, because the window would have to wait
/// if it's on another computer.
pub fn downloads() -> Option<PathBuf> {
    let usual = || Some(env::home_dir()?.join("Downloads"));
    let folder = moved_downloads().or_else(usual)?;
    folder.is_absolute().then_some(folder)
}

/// On Windows, the user can have it anywhere.
#[cfg(windows)]
fn moved_downloads() -> Option<PathBuf> {
    const FOLDERS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
    const DOWNLOADS: &str = "{374DE290-123F-4565-9164-39C4925E467B}";
    let folders = windows_registry::CURRENT_USER.open(FOLDERS).ok()?;
    let folder = folders.get_string(DOWNLOADS).ok()?;
    Some(with_variables(&folder, |name| env::var(name).ok()).into())
}

#[cfg(not(windows))]
fn moved_downloads() -> Option<PathBuf> {
    None
}

/// Windows writes a path such as `%USERPROFILE%\Downloads` like that. This puts in what the variables say, and leaves
/// every other `%` as it is, like Windows does.
#[cfg(any(windows, test))]
fn with_variables(path: &str, get: impl Fn(&str) -> Option<String>) -> String {
    let parts: Vec<_> = path.split('%').collect();
    let mut whole = parts[0].to_owned();
    let mut rest = &parts[1..];
    while let [name, others @ ..] = rest {
        rest = match (get(name), others) {
            (Some(value), [after, others @ ..]) => {
                whole += &value;
                whole += after;
                others
            }
            _ => {
                whole.push('%');
                whole += name;
                others
            }
        };
    }
    whole
}

/// The system's own program for this. It has its whole path, so another one with the same name can't take its place.
fn opener() -> Command {
    if cfg!(windows) {
        let windows = env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
        Command::new(Path::new(&windows).join("explorer.exe"))
    } else {
        Command::new("/usr/bin/open")
    }
}

/// Nobody waits for it. If it fails, nothing opens.
fn start(program: &mut Command) {
    let _ = program.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_can_be_written_with_variables() {
        let get = |name: &str| match name {
            "HOME" => Some(r"D:\Home".into()),
            "drive" => Some("E:".into()),
            _ => None,
        };
        for (path, expected) in [
            (r"%HOME%\Downloads", r"D:\Home\Downloads"),
            (r"%drive%\%HOME%", r"E:\D:\Home"),
            (r"F:\New files", r"F:\New files"),
            ("", ""),
            // These aren't variables
            (r"%OTHER%\Downloads", r"%OTHER%\Downloads"),
            (r"%HOME\Downloads", r"%HOME\Downloads"),
            (r"%HOME%\100% mine", r"D:\Home\100% mine"),
            (r"D:\50% off\%drive%", r"D:\50% off\E:"),
            (r"D:\100%%HOME%%", r"D:\100%D:\Home%"),
        ] {
            assert_eq!(with_variables(path, get), expected, "{path}");
        }
    }
}
