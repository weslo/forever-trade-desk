//! Finds World of Warcraft: Forever on this computer.
//!
//! Battle.net's list of what it installed comes first, then the registry, then the usual folders on each drive.
//! `docs/data-sources.md` says where they are.

use std::path::{Path, PathBuf};
use std::{env, fs, io, iter};

use crate::saved_file;

/// The game's own folder. It's in World of Warcraft's, next to the other versions.
const FOLDER: &str = "_forever_";

/// What Battle.net calls the game
const CODE: &[u8] = b"wowf";

/// Where people keep World of Warcraft on a drive. The first two are where Battle.net puts it.
const USUAL: [&str; 7] = [
    "Program Files (x86)",
    "Applications",
    "",
    "Games",
    "Program Files",
    "Battle.net",
    "Blizzard",
];

/// Looks for the game's folder, the one called `_forever_`.
pub fn find() -> Option<PathBuf> {
    let programs = if cfg!(windows) {
        env::var_os("ProgramData").map(PathBuf::from)
    } else {
        Some("/Users/Shared/".into())
    };
    let list = programs.map(|folder| folder.join("Battle.net/Agent/product.db"));
    let list = list.and_then(|path| saved_file::load(&path).ok());
    find_in(&list.unwrap_or_default(), from_registry, drives)
}

/// Looks at the registry and the drives only if the list doesn't lead to the game.
fn find_in(
    list: &[u8],
    from_registry: impl FnOnce() -> Option<PathBuf>,
    drives: impl FnOnce() -> Vec<PathBuf>,
) -> Option<PathBuf> {
    let listed = installed(list).iter().find_map(|folder| at(folder));
    let registered = || at(&from_registry()?);
    let usual = || {
        let drives = drives();
        let mut folders = drives
            .iter()
            .flat_map(|drive| USUAL.map(|folder| drive.join(folder)));
        folders.find_map(|folder| at(&folder.join("World of Warcraft")))
    };
    listed.or_else(registered).or_else(usual)
}

/// The game's folder, if it's this one, or if it's in this one or in one above it. So any folder of World of Warcraft
/// will do.
pub fn at(folder: &Path) -> Option<PathBuf> {
    // It would be looked for in whatever folder the app was started from
    if !folder.is_absolute() {
        return None;
    }
    // Battle.net writes `/` on Windows too, and the registry can have a `\` at the end
    let folder: PathBuf = folder.components().collect();
    let mut places = folder.ancestors().map(|folder| folder.join(FOLDER));
    places.find(|place| place.is_dir())
}

/// Where each account keeps what its addons save. It's an error if nobody has played yet, or the game is gone.
pub fn saved_variables(game: &Path) -> io::Result<Vec<PathBuf>> {
    let accounts = fs::read_dir(game.join("WTF").join("Account"))?;
    accounts
        .map(|account| Ok(account?.path().join("SavedVariables")))
        .collect()
}

/// The folders in Battle.net's list, with the game's first. What can't be read is left out.
pub fn installed(list: &[u8]) -> Vec<PathBuf> {
    let products = fields(list, 1).filter_map(|product| {
        let folder = fields(fields(product, 3).next()?, 1).next()?;
        let folder = str::from_utf8(folder).ok()?;
        Some((fields(product, 2).next(), PathBuf::from(folder)))
    });
    let mut products: Vec<_> = products.collect();
    products.sort_by_key(|(code, _)| *code != Some(CODE));
    products.into_iter().map(|(_, folder)| folder).collect()
}

/// The fields in a protobuf message that have this number, up to the first thing that can't be read.
fn fields(mut message: &[u8], wanted: u64) -> impl Iterator<Item = &[u8]> {
    let all = iter::from_fn(move || {
        let key = number(&mut message)?;
        let size = match key % 8 {
            0 => number(&mut message).map(|_| 0)?,
            1 => 8,
            2 => usize::try_from(number(&mut message)?).ok()?,
            5 => 4,
            _ => return None,
        };
        let (value, rest) = message.split_at_checked(size)?;
        message = rest;
        Some((key / 8, value))
    });
    all.filter_map(move |(number, value)| (number == wanted).then_some(value))
}

/// Takes a number off the front of a protobuf message. Each byte holds 7 bits of it, and says if there's another.
fn number(message: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = message.split_first()?;
        *message = rest;
        number |= u64::from(byte % 128) << shift;
        if *byte < 128 {
            return Some(number);
        }
    }
    None
}

/// Where the game's installer says it is. That can be the folder of any version.
#[cfg(windows)]
fn from_registry() -> Option<PathBuf> {
    folder_in(
        r"SOFTWARE\WOW6432Node\Blizzard Entertainment\World of Warcraft",
        "InstallPath",
    )
}

#[cfg(windows)]
fn folder_in(key: &str, value: &str) -> Option<PathBuf> {
    let key = windows_registry::LOCAL_MACHINE.open(key).ok()?;
    Some(key.get_string(value).ok()?.into())
}

/// The drives that are built in, or that Windows takes for one. For an empty card reader, Windows could ask for a card,
/// and a network drive that's gone could keep the app waiting.
#[cfg(windows)]
fn drives() -> Vec<PathBuf> {
    let Ok(devices) = windows_registry::LOCAL_MACHINE.open(r"SYSTEM\MountedDevices") else {
        return vec![];
    };
    let letters = ('A'..='Z').filter(|letter| {
        let id = devices.get_value(format!(r"\DosDevices\{letter}:"));
        id.is_ok_and(|id| is_built_in(&id))
    });
    letters
        .map(|letter| format!(r"{letter}:\").into())
        .collect()
}

/// What Windows remembers a drive by says what it is: a partition on a disk, or the name of something that can be taken
/// out.
#[cfg(windows)]
fn is_built_in(id: &[u8]) -> bool {
    let is_on_an_older_disk = id.len() == 12;
    id.starts_with(b"DMIO:ID:") || is_on_an_older_disk
}

#[cfg(not(windows))]
fn from_registry() -> Option<PathBuf> {
    None
}

/// Only the startup disk. The others are in `/Volumes`, but so are network drives, which could keep the app waiting.
#[cfg(not(windows))]
fn drives() -> Vec<PathBuf> {
    vec!["/".into()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::Folder;

    /// Makes the game's folder in a World of Warcraft folder.
    fn install(world_of_warcraft: PathBuf) -> PathBuf {
        let game = world_of_warcraft.join("_forever_");
        fs::create_dir_all(&game).unwrap();
        game
    }

    /// Battle.net's list, with these products and their folders
    fn list(products: &[(&str, &Path)]) -> Vec<u8> {
        let products = products.iter().map(|(code, folder)| {
            let folder = folder.to_str().unwrap().replace('\\', "/");
            // What the app passes over is in front: a yes or no, a long text, and numbers of 8 and 4 bytes
            let settings = [
                vec![3 << 3, 1],
                text(13, &[b'_'; 300]),
                text(1, folder.as_bytes()),
            ];
            let product = [
                [&[4 << 3 | 1][..], &[255; 8], &[5 << 3 | 5], &[255; 4]].concat(),
                text(1, format!("{code}_uid").as_bytes()),
                text(2, code.as_bytes()),
                text(3, &settings.concat()),
            ];
            text(1, &product.concat())
        });
        let mut list: Vec<_> = products.collect();
        list.push(text(6, b"what the app doesn't need"));
        list.concat()
    }

    /// A field with a text or a message in it
    fn text(number: u8, value: &[u8]) -> Vec<u8> {
        let mut field = vec![number << 3 | 2];
        let mut size = value.len();
        while size > 127 {
            field.push(size as u8 | 128);
            size >>= 7;
        }
        field.push(size as u8);
        field.extend(value);
        field
    }

    #[test]
    fn battle_nets_list_says_where_the_game_is() {
        let folder = Folder::new("battle-net");
        let game = install(folder.0.join("Anywhere"));
        // What's left when Retail stays on the old drive and Forever moves to another
        install(folder.0.join("Old"));
        let list = list(&[
            ("agent", &folder.0.join("Battle.net")),
            ("wow", &folder.0.join("Old")),
            ("wowf", &folder.0.join("Anywhere")),
        ]);
        // It doesn't even look at the rest
        let found = find_in(&list, || unreachable!(), || unreachable!()).unwrap();
        // As people write it on this computer, because the window shows it
        assert_eq!(found.to_str(), game.to_str());
    }

    #[test]
    fn it_is_in_the_folder_of_another_version_if_battle_net_calls_it_something_else() {
        let folder = Folder::new("another-code");
        let game = install(folder.0.join("Anywhere"));
        let list = list(&[
            ("agent", &folder.0.join("Battle.net")),
            ("wow", &folder.0.join("Anywhere")),
        ]);
        assert_eq!(find_in(&list, || None, Vec::new), Some(game));
    }

    #[test]
    fn the_registry_says_where_the_game_is() {
        let folder = Folder::new("registry");
        let game = install(folder.0.join("Anywhere"));
        for version in ["_forever_", "_retail_"] {
            // With a separator at the end, as the installer writes it
            let installed = folder.0.join("Anywhere").join(version).join("");
            let found = find_in(&[], || Some(installed), || unreachable!());
            assert_eq!(found, Some(game.clone()));
        }
    }

    #[test]
    fn the_game_is_in_one_of_the_usual_folders_on_any_drive() {
        let usual = ["Program Files (x86)", "Applications", "Games", ""];
        for (n, usual) in usual.iter().enumerate() {
            let folder = Folder::new(&format!("drives-{n}"));
            let drives = ["C", "D", "E"].map(|drive| folder.0.join(drive));
            let find = || find_in(&[], || None, || drives.to_vec());
            assert_eq!(find(), None);
            let game = install(drives[1].join(usual).join("World of Warcraft"));
            assert_eq!(find(), Some(game), "{usual}");
        }
    }

    #[test]
    fn what_battle_net_says_comes_first_and_then_the_registry() {
        let folder = Folder::new("order");
        let usual = install(folder.0.join("World of Warcraft"));
        let listed = install(folder.0.join("Listed"));
        let registered = install(folder.0.join("Registered"));
        let list = list(&[("wowf", &folder.0.join("Listed"))]);
        let from_registry = || Some(folder.0.join("Registered"));
        let find = || find_in(&list, from_registry, || vec![folder.0.clone()]);

        assert_eq!(find(), Some(listed.clone()));
        fs::remove_dir(listed).unwrap();
        assert_eq!(find(), Some(registered.clone()));
        fs::remove_dir(registered).unwrap();
        assert_eq!(find(), Some(usual.clone()));
        fs::remove_dir(usual).unwrap();
        assert_eq!(find(), None);
    }

    #[test]
    fn any_folder_of_world_of_warcraft_will_do() {
        let folder = Folder::new("any");
        let world_of_warcraft = folder.0.join("World of Warcraft");
        let game = install(world_of_warcraft.clone());
        for inside in ["", "_forever_", "_forever_/WTF/Account", "_retail_"] {
            assert_eq!(at(&world_of_warcraft.join(inside)), Some(game.clone()));
        }
        assert_eq!(at(&folder.0), None);
        assert_eq!(at(&folder.0.join("Something else")), None);
    }

    #[test]
    fn a_file_or_a_folder_without_a_drive_is_not_the_game() {
        let folder = Folder::new("not-the-game");
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(folder.0.join("_forever_"), "").unwrap();
        assert_eq!(at(&folder.0), None);

        // Tests are started from the project's folder
        let game = install(Path::new("target").join("World of Warcraft"));
        assert_eq!(at(Path::new("target/World of Warcraft")), None);
        assert_eq!(at(Path::new("")), None);
        fs::remove_dir_all(game.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_damaged_list_is_read_as_far_as_it_goes() {
        let folders = [Path::new("/Games/One"), Path::new("/Games/Two")];
        let rest = list(&[]).len();
        let one = list(&[("wowf", folders[0])]).len() - rest;
        let list = list(&[("wowf", folders[0]), ("wow", folders[1])]);
        let both = list.len() - rest;
        for length in 0..=list.len() {
            let found = usize::from(length >= one) + usize::from(length >= both);
            assert_eq!(installed(&list[..length]), folders[..found]);
        }
        for at in 0..list.len() {
            for byte in 0..=255 {
                let mut damaged = list.clone();
                damaged[at] = byte;
                assert!(installed(&damaged).len() <= 2);
            }
        }
        assert!(installed(&[255; 99]).is_empty());
    }

    #[test]
    fn every_account_has_a_folder_for_its_addons() {
        let folder = Folder::new("accounts");
        assert!(saved_variables(&folder.0).is_err());
        let accounts = ["1#1", "2#1"].map(|name| folder.0.join("WTF").join("Account").join(name));
        for account in &accounts {
            fs::create_dir_all(account).unwrap();
        }
        let mut found = saved_variables(&folder.0).unwrap();
        found.sort();
        assert_eq!(
            found,
            accounts.map(|account| account.join("SavedVariables"))
        );
    }

    #[test]
    #[cfg(windows)]
    fn it_reads_the_registry_of_this_computer() {
        let windows = PathBuf::from(env::var_os("SystemRoot").unwrap());
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let found = folder_in(key, "SystemRoot").unwrap();
        assert!(found.as_os_str().eq_ignore_ascii_case(&windows));
        assert_eq!(folder_in(key, "Made up"), None);
        assert_eq!(folder_in(r"SOFTWARE\Made up", "SystemRoot"), None);

        let drive = windows.ancestors().last().unwrap().to_owned();
        assert!(drives().contains(&drive), "{:?}", drives());
    }

    #[test]
    #[cfg(windows)]
    fn a_card_reader_is_not_a_built_in_drive() {
        let new_disk = [&b"DMIO:ID:"[..], &[7; 16]].concat();
        let old_disk = [7; 12];
        let stick = r"_??_USBSTOR#Disk&Ven_Made&Prod_Up".encode_utf16();
        let stick: Vec<_> = stick.flat_map(u16::to_le_bytes).collect();
        assert!(is_built_in(&new_disk));
        assert!(is_built_in(&old_disk));
        assert!(!is_built_in(&stick));
        assert!(!is_built_in(&[]));
    }
}
