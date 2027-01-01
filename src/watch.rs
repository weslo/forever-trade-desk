//! Keeps the saved data up to date. It reads what the addons saved when the app starts, and again whenever it changes.
//!
//! The game saves an addon's file on `/reload`, logout and exit: it moves the old one aside and writes a new one. So
//! twice a second, this looks at when each file changed and how big it is, and reads the ones that are new. That's also
//! how the app notices that a new day has started.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::clock::Clock;
use crate::market::{Report, Source};
use crate::storage::{self, AddonFile, GAME_FOLDER, LEFT_OUT, Storage, Update};
use crate::{forever_trading, game, saved_file};

/// How long it waits between two looks. A new scan has to be on screen within a second, and reading and saving it can
/// take a third of that.
const SOON: Duration = Duration::from_millis(500);

/// How long it waits before it looks for the game again, or tries again to save something
const LATER: Duration = Duration::from_secs(10);

const DAY: i64 = 24 * 60 * 60;

/// An addon whose file the app can read
struct Addon {
    source: Source,
    /// What its own folder is called, and its saved file
    name: &'static str,
    read: fn(&[u8], i64) -> Result<Report, saved_file::Error>,
}

const ADDONS: [Addon; 1] = [Addon {
    source: Source::ForeverTrading,
    name: "ForeverTrading",
    read: forever_trading::read,
}];

/// The sources that it can read
pub fn sources() -> impl Iterator<Item = Source> {
    ADDONS.iter().map(|addon| addon.source)
}

/// What the window can say about the game and the addons
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The date here, counted from 1970. The window goes by its own clock, but it has to hear of a new day, or it would
    /// still say "Today" about the one before.
    pub today: i64,
    pub game: Game,
    /// The answer to a folder that the user just picked: the game isn't there, so the app still uses the one before.
    /// It's only said once.
    pub is_wrong_folder: bool,
    /// The addons in the game's folder. One can have saved nothing yet.
    pub installed: Vec<Source>,
    /// The addon whose file is being read
    pub reading: Option<Source>,
    /// How many files it has read since the app started. Even without a new price, one can have something new in it,
    /// such as that nobody is selling an item any more.
    pub files_read: u32,
    /// When each source last had new prices, and how many
    pub updates: Vec<Update>,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Game {
    /// The app hasn't looked yet
    #[default]
    Unknown,
    /// Only the user can say where it is. Until then, the app keeps looking.
    Missing,
    Found {
        /// The one called `_forever_`
        folder: PathBuf,
        /// If the user picked it. Otherwise the app found it by itself.
        is_picked: bool,
    },
}

/// What keeps new prices out. It's gone from the list once it's solved.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The game's folder can't be read, so nobody knows what's in it.
    Folder { why: String },
    /// An addon's file can't be read
    File {
        source: Source,
        is_too_big: bool,
        why: String,
        /// For opening its folder. Never show or save it, because the name of an account is in it.
        path: PathBuf,
    },
    /// The saved data can't be opened or changed
    Storage {
        /// There's no room left on the drive, so a new file wouldn't help.
        is_full: bool,
        why: String,
    },
}

impl From<storage::Error> for Problem {
    fn from(error: storage::Error) -> Self {
        Self::Storage {
            is_full: error.is_full(),
            why: error.to_string(),
        }
    }
}

/// Reads new prices on a thread of its own, until it's dropped.
pub struct Watcher {
    picked: Sender<PathBuf>,
    is_stopped: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Watcher {
    /// `folder` is the app's own. `find` looks for the game's folder, and `tell` is called whenever the window has
    /// something new to say, from that other thread.
    pub fn start(
        folder: PathBuf,
        find: impl Fn() -> Option<PathBuf> + Send + 'static,
        tell: impl FnMut(&Status) + Send + 'static,
    ) -> Self {
        let (picked, folders) = mpsc::channel();
        let worker = Worker::new(folder, find, tell);
        let is_stopped = Arc::clone(&worker.is_stopped);
        let thread = thread::spawn(move || worker.run(&folders));
        Self {
            picked,
            is_stopped,
            thread,
        }
    }

    /// Reads what's in a folder that the user picked, and remembers it. If the game isn't there, only `is_wrong_folder`
    /// changes. The window always gets an answer, even if it's the same as before.
    pub fn use_folder(&self, folder: PathBuf) {
        let _ = self.picked.send(folder);
    }

    /// Stops, and waits until the saved data is closed. If a file is being read, it's finished first. Dropping this
    /// also stops it, but doesn't wait.
    pub fn stop(self) {
        self.is_stopped.store(true, Ordering::Relaxed);
        drop(self.picked);
        let _ = self.thread.join();
    }
}

struct Worker {
    clock: Clock,
    /// The app's own
    folder: PathBuf,
    find: Box<dyn Fn() -> Option<PathBuf> + Send>,
    tell: Box<dyn FnMut(&Status) + Send>,
    storage: Option<Storage>,
    /// The files that this version of the app has read
    read: Vec<AddonFile>,
    failures: BTreeMap<PathBuf, Failure>,
    /// The game's folder, if the user picked it and it isn't saved yet
    picked: Option<PathBuf>,
    /// When it last looked for the game, in seconds since 1970. It's nothing if it has to look now.
    searched: Option<i64>,
    is_stopped: Arc<AtomicBool>,
    status: Status,
    /// What the window knows. It's nothing if the window waits for an answer.
    told: Option<Status>,
}

/// A file that couldn't be read
struct Failure {
    file: AddonFile,
    tries: u32,
    error: saved_file::Error,
}

impl Failure {
    /// The first time, the game may still be writing it.
    fn is_problem(&self) -> bool {
        self.tries > 1 || matches!(self.error, saved_file::Error::TooBig { .. })
    }

    /// If there's no use in trying again until the file changes. When it can't be opened, another program can be in the
    /// way.
    fn is_final(&self) -> bool {
        self.is_problem() && !matches!(self.error, saved_file::Error::System(_))
    }
}

impl Worker {
    fn new(
        folder: PathBuf,
        find: impl Fn() -> Option<PathBuf> + Send + 'static,
        tell: impl FnMut(&Status) + Send + 'static,
    ) -> Self {
        Self {
            clock: Clock::default(),
            folder,
            find: Box::new(find),
            tell: Box::new(tell),
            storage: None,
            read: vec![],
            failures: BTreeMap::new(),
            picked: None,
            searched: None,
            is_stopped: Arc::default(),
            status: Status::default(),
            told: None,
        }
    }

    fn run(mut self, folders: &Receiver<PathBuf>) {
        let mut pause = Duration::ZERO;
        loop {
            match folders.recv_timeout(pause) {
                Ok(folder) => self.pick(&folder),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            pause = self.look(now.unwrap_or_default().as_secs() as i64);
        }
    }

    fn pick(&mut self, folder: &Path) {
        self.told = None;
        self.picked = game::at(folder);
        self.status.is_wrong_folder = self.picked.is_none();
    }

    /// Reads what's new, and says how long to wait before the next look. `now` is in seconds since 1970.
    fn look(&mut self, now: i64) -> Duration {
        self.status.today = self.clock.day(now);
        let storage = self.storage.take().map_or_else(|| self.open(), Ok);
        let looked = storage.map_err(Problem::from).and_then(|mut storage| {
            let pause = self.look_with(&mut storage, now)?;
            // After a problem it's opened again, because on a Mac, another copy of the app can delete an open file
            self.storage = Some(storage);
            Ok(pause)
        });

        let problems = self.failures.iter().filter(|(_, file)| file.is_problem());
        let problems = problems.map(|(path, failure)| Problem::File {
            source: failure.file.source,
            is_too_big: matches!(failure.error, saved_file::Error::TooBig { .. }),
            why: failure.error.to_string(),
            path: path.clone(),
        });
        self.status.problems = problems.collect();
        self.status.reading = None;
        let pause = looked.unwrap_or_else(|problem| {
            self.status.problems.push(problem);
            LATER
        });
        self.tell();
        pause
    }

    fn open(&mut self) -> Result<Storage, storage::Error> {
        let storage = Storage::open(&self.folder)?;
        self.read = storage.files_read()?;
        self.status.updates = storage.updates()?;
        Ok(storage)
    }

    fn look_with(&mut self, storage: &mut Storage, now: i64) -> Result<Duration, Problem> {
        if let Some(folder) = &self.picked {
            storage.set(GAME_FOLDER, &folder.to_string_lossy())?;
            self.picked = None;
            self.searched = None;
        }
        // The right folder can come back after another was found, such as when its drive was gone for a moment
        let is_late = |time: i64| time.abs_diff(now) >= LATER.as_secs();
        let is_due = self.searched.is_none_or(is_late);
        let mut files = if is_due { None } else { self.files()? };
        if files.is_none() {
            self.status.game = self.search(storage)?;
            self.searched = Some(now);
            files = self.files()?;
        }
        self.read_new(storage, files.as_deref().unwrap_or_default(), now)?;
        Ok(if files.is_some() { SOON } else { LATER })
    }

    /// Looks for the game in the folder that the user picked, and then everywhere else.
    fn search(&self, storage: &Storage) -> Result<Game, storage::Error> {
        let picked = storage.setting(GAME_FOLDER)?;
        let picked = picked.and_then(|folder| game::at(Path::new(&folder)));
        let is_picked = picked.is_some();
        let folder = picked.or_else(|| (self.find)());
        Ok(folder.map_or(Game::Missing, |folder| Game::Found { folder, is_picked }))
    }

    /// What's in the game's folder now. It's nothing if the game is gone, or nobody has played yet.
    fn files(&mut self) -> Result<Option<Vec<Found>>, Problem> {
        self.status.installed.clear();
        let Game::Found { folder, .. } = &self.status.game else {
            return Ok(None);
        };
        self.status.installed = installed(folder);
        match files(folder) {
            Ok(files) => Ok(Some(files)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => {
                let why = error.to_string();
                Err(Problem::Folder { why })
            }
        }
    }

    /// Reads the files that are new, or have changed.
    fn read_new(
        &mut self,
        storage: &mut Storage,
        files: &[Found],
        now: i64,
    ) -> Result<(), storage::Error> {
        // Another copy of the app can change this too, so it's looked up whenever there's something to read
        let is_new = |found: &Found| !self.read.contains(&found.file);
        let left_out = if files.iter().any(is_new) {
            storage.setting(LEFT_OUT)?
        } else {
            None
        };
        let left_out = Source::named_in(&left_out.unwrap_or_default());
        self.failures.retain(|path, failure| {
            let is_same = |file: &Found| file.path == *path && file.file == failure.file;
            files.iter().any(is_same) && !left_out.contains(&failure.file.source)
        });
        let read_before = self.status.files_read;
        let mut problems = self.status.problems.iter();
        let could_save = !problems.any(|problem| matches!(problem, Problem::Storage { .. }));
        for Found { path, addon, file } in files {
            if self.is_stopped.load(Ordering::Relaxed) {
                break;
            }
            // The clock is behind. The reader would leave out what's new, and then the file would count as read.
            let is_from_tomorrow = file.modified / 1_000_000_000 > now + DAY;
            let failure = self.failures.get(path);
            let is_final = failure.is_some_and(Failure::is_final);
            let is_left_out = left_out.contains(&addon.source);
            if self.read.contains(file) || is_final || is_from_tomorrow || is_left_out {
                continue;
            }
            let tries = failure.map_or(0, |failure| failure.tries);
            // Trying again is nothing new to the window
            if tries == 0 && could_save {
                self.status.reading = Some(addon.source);
                self.tell();
            }
            // The file itself isn't kept, because saving takes memory too
            let report = saved_file::load(path).and_then(|bytes| (addon.read)(&bytes, now));
            match report {
                Ok(report) => {
                    storage.add_file(*file, report, now)?;
                    self.read.push(*file);
                    self.failures.remove(path);
                    self.status.files_read += 1;
                    self.status.updates = storage.updates()?;
                }
                Err(error) => {
                    let failure = Failure {
                        file: *file,
                        tries: tries + 1,
                        error,
                    };
                    self.failures.insert(path.clone(), failure);
                }
            }
        }
        if self.status.files_read > read_before {
            let files: Vec<_> = files.iter().map(|found| found.file).collect();
            storage.forget_files_but(&files)?;
            self.read.retain(|file| files.contains(file));
        }
        Ok(())
    }

    /// Tells the window, but only if there's something new to say.
    fn tell(&mut self) {
        if self.told.as_ref() != Some(&self.status) {
            (self.tell)(&self.status);
            self.status.is_wrong_folder = false;
            self.told = Some(self.status.clone());
        }
    }
}

/// The addons in the game's folder
fn installed(game: &Path) -> Vec<Source> {
    let folder = game.join("Interface").join("AddOns");
    let addons = ADDONS.iter();
    let installed = addons.filter(|addon| folder.join(addon.name).is_dir());
    installed.map(|addon| addon.source).collect()
}

/// A file that an addon saved
struct Found {
    path: PathBuf,
    addon: &'static Addon,
    file: AddonFile,
}

/// What the addons of every account have saved
fn files(game: &Path) -> io::Result<Vec<Found>> {
    let mut files = vec![];
    for folder in game::saved_variables(game)? {
        for addon in &ADDONS {
            let path = folder.join(addon.name).with_extension("lua");
            // Not every account has every addon, and the file is missing for a moment when the game saves it
            let Ok(about) = fs::metadata(&path) else {
                continue;
            };
            let modified = about.modified()?.duration_since(UNIX_EPOCH);
            let file = AddonFile {
                source: addon.source,
                modified: modified.unwrap_or_default().as_nanos() as i64,
                size: about.len() as i64,
            };
            files.push(Found { path, addon, file });
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicU32;
    use std::time::Instant;

    use rusqlite::Connection;

    use super::*;
    use crate::market::Market;
    use crate::saved_file::MAX_SIZE;
    use crate::test_folder::{Folder, file, file_of};
    use crate::test_zone;

    /// 1 January 2100, so the files that a test makes aren't from the future
    const NOW: i64 = 4_102_444_800;
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;

    /// Two prices of an item, and one of another, all from 22 December 2026
    const LINEN: &str = "[2589] = \"xjgh,2i,28,5;xjgs,2n,14,5;\",";
    const WOOL: &str = "[2592] = \"xjgh,3c,28,5;\",";
    /// The first item again, with a price from a later scan
    const LINEN_LATER: &str = "[2589] = \"xjgh,2i,28,5;xjgs,2n,14,5;xjiu,32,7,2;\",";

    /// A made-up game, and the app's folder next to it
    struct Computer {
        folder: Folder,
        /// What the window was told
        told: Arc<Mutex<Vec<Status>>>,
    }

    impl Computer {
        fn new(test: &str) -> Self {
            let folder = Folder::new(&format!("watch-{test}"));
            fs::create_dir_all(folder.0.join("World of Warcraft/_forever_")).unwrap();
            let told = Arc::default();
            Self { folder, told }
        }

        fn game(&self) -> PathBuf {
            self.folder.0.join("World of Warcraft").join("_forever_")
        }

        fn app(&self) -> PathBuf {
            self.folder.0.join("App")
        }

        fn file(&self, account: &str) -> PathBuf {
            file_of(&self.game(), account)
        }

        /// The app's saved data, as another program sees it
        fn saved_data(&self) -> Connection {
            Connection::open(self.app().join("forever-trade-desk.db")).unwrap()
        }

        /// Saves these prices like the game does.
        fn save(&self, account: &str, prices: &str) {
            let path = self.file(account);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            if path.exists() {
                fs::rename(&path, path.with_extension("lua.bak")).unwrap();
            }
            fs::write(path, file(prices)).unwrap();
        }

        /// Starts the app.
        fn start(&self) -> Worker {
            let game = self.game();
            self.start_with(move || game.is_dir().then(|| game.clone()))
        }

        fn start_with(&self, find: impl Fn() -> Option<PathBuf> + Send + 'static) -> Worker {
            self.told.lock().unwrap().clear();
            let told = Arc::clone(&self.told);
            let tell = move |status: &Status| told.lock().unwrap().push(status.clone());
            Worker::new(self.app(), find, tell)
        }

        /// How often the window was told something
        fn news(&self) -> usize {
            self.told.lock().unwrap().len()
        }

        /// How often the window was told that a file is being read
        fn reads(&self) -> usize {
            let told = self.told.lock().unwrap();
            told.iter()
                .filter(|status| status.reading.is_some())
                .count()
        }
    }

    /// Makes the app's saved data refuse anything new in one of its tables.
    fn refuse(saved_data: &Connection, table: &str) {
        let refuse = "BEGIN SELECT raise(ABORT, 'no'); END";
        let trigger = format!("CREATE TRIGGER refuse BEFORE INSERT ON {table} {refuse}");
        saved_data.execute_batch(&trigger).unwrap();
    }

    impl Worker {
        fn status_after_a_look(&mut self, now: i64) -> Status {
            self.look(now);
            self.status.clone()
        }

        /// What an item last cost
        fn price(&self, item: u32) -> Option<i64> {
            let market = Market::named("eu-normal-alliance").unwrap();
            let storage = Storage::open(&self.folder).unwrap();
            let now = storage.now(&market, &[item]).unwrap();
            now.first().map(|now| now.prices[0].price)
        }
    }

    fn update(time: i64, prices: i64) -> Vec<Update> {
        let source = Source::ForeverTrading;
        vec![Update {
            source,
            time,
            prices,
        }]
    }

    #[test]
    fn every_accounts_file_is_read_when_the_app_starts() {
        let computer = Computer::new("start");
        computer.save("1#1", LINEN);
        computer.save("2#1", WOOL);
        let addon = computer.game().join("Interface/AddOns/ForeverTrading");
        fs::create_dir_all(addon).unwrap();
        let mut app = computer.start();
        assert_eq!(app.look(NOW), SOON);

        assert_eq!(
            [2589, 2592].map(|item| app.price(item)),
            [Some(95), Some(120)]
        );
        let found = Game::Found {
            folder: computer.game(),
            is_picked: false,
        };
        let installed = vec![Source::ForeverTrading];
        // The window never hears only half of it
        for told in computer.told.lock().unwrap().iter() {
            assert_eq!((&told.game, &told.installed), (&found, &installed));
        }
        let status = Status {
            today: Clock::default().day(NOW),
            game: found,
            installed,
            files_read: 2,
            // Both files are one update. The first price of the day isn't kept.
            updates: update(NOW, 2),
            ..Status::default()
        };
        assert_eq!(app.status, status);
        assert_eq!(computer.told.lock().unwrap().last(), Some(&status));
        assert_eq!(computer.reads(), 2);
    }

    #[test]
    fn a_new_day_is_news_at_midnight_here() {
        // The first one has summer time
        let zones = ["EST5EDT", "UTC0", "IST-5:30"];
        let test = "watch::tests::a_new_day_is_news_at_midnight_here";
        let Some(zone) = test_zone::each(test, &zones) else {
            return;
        };
        // When 14 March and 7 November 2027 start here, after they do in UTC, and how many hours they have
        let days = match zone {
            "EST5EDT" => [(5 * HOUR, 23), (4 * HOUR, 25)],
            "UTC0" => [(0, 24); 2],
            _ => [(-5 * HOUR - 30 * MINUTE, 24); 2],
        };
        for (day, (after, hours)) in [20_891, 21_129].into_iter().zip(days) {
            let start = day * DAY + after;
            let computer = Computer::new("new-day");
            let mut app = computer.start();
            let mut news = |time| {
                let today = app.status_after_a_look(time).today;
                (today, computer.news())
            };
            assert_eq!(news(start - 1), (day - 1, 1), "{zone}");
            for minutes in 0..hours * 60 {
                assert_eq!(news(start + minutes * MINUTE), (day, 2), "{zone}");
            }
            let end = start + hours * HOUR;
            assert_eq!(news(end), (day + 1, 3), "{zone}");
            // The computer's clock was wrong, and the user sets it right
            assert_eq!(news(end - 1), (day, 4), "{zone}");
        }
    }

    #[test]
    fn a_second_start_reads_nothing_again() {
        let computer = Computer::new("again");
        computer.save("1#1", LINEN);
        computer.save("2#1", WOOL);
        computer.start().look(NOW);

        let mut app = computer.start();
        let status = app.status_after_a_look(NOW + MINUTE);
        assert_eq!((computer.reads(), status.files_read), (0, 0));
        // It still knows when the last prices came, and says everything at once
        assert_eq!(status.updates, update(NOW, 2));
        assert_eq!(computer.news(), 1);

        // Only the file that changed is read
        computer.save("1#1", LINEN_LATER);
        let mut app = computer.start();
        let status = app.status_after_a_look(NOW + MINUTE);
        assert_eq!((computer.reads(), status.files_read), (1, 1));
        assert_eq!(status.updates, update(NOW + MINUTE, 1));
        assert_eq!(app.price(2589), Some(110));
    }

    #[test]
    fn new_prices_come_in_while_the_app_is_open() {
        let computer = Computer::new("open");
        computer.save("1#1", LINEN);
        let mut app = computer.start();
        app.look(NOW);

        computer.save("1#1", LINEN_LATER);
        assert_eq!(app.look(NOW + MINUTE), SOON);
        assert_eq!(app.price(2589), Some(110));
        assert_eq!(app.status.updates, update(NOW + MINUTE, 1));

        // Someone plays on another account for the first time
        computer.save("2#1", WOOL);
        assert_eq!(app.look(NOW + 2 * MINUTE), SOON);
        assert_eq!(app.price(2592), Some(120));

        // A reload without a scan
        fs::write(computer.file("1#1"), file(LINEN_LATER) + "\r\n").unwrap();
        assert_eq!(app.look(NOW + 3 * MINUTE), SOON);
        assert_eq!(app.status.files_read, 4);
        assert_eq!(app.status.updates, update(NOW + 2 * MINUTE, 1));

        // It remembers only the files that are there now
        let storage = app.storage.unwrap();
        assert_eq!(storage.files_read().unwrap().len(), 2);
        assert_eq!(app.read, storage.files_read().unwrap());
    }

    #[test]
    fn a_file_is_new_if_its_time_or_its_size_is() {
        let computer = Computer::new("time-or-size");
        computer.save("1#1", LINEN);
        let path = computer.file("1#1");
        let save = |prices: &str, microseconds| {
            fs::write(&path, file(prices)).unwrap();
            let saved = File::options().write(true).open(&path).unwrap();
            let time = UNIX_EPOCH + Duration::from_secs(NOW as u64);
            let time = time + Duration::from_micros(microseconds);
            saved.set_modified(time).unwrap();
        };
        save(LINEN, 0);
        let mut app = computer.start();
        app.look(NOW);

        // The last price is 1 copper higher
        let as_long = LINEN.replace("xjgs,2n", "xjgs,2o");
        save(&as_long, 1);
        app.look(NOW);
        assert_eq!(app.price(2589), Some(96));
        save(LINEN_LATER, 1);
        app.look(NOW);
        assert_eq!(app.price(2589), Some(110));
        assert_eq!(app.status.files_read, 3);
    }

    #[test]
    fn a_file_from_tomorrow_waits_until_the_clock_is_right() {
        let computer = Computer::new("clock");
        computer.save("1#1", LINEN);
        let saved = File::options().write(true).open(computer.file("1#1"));
        let time = UNIX_EPOCH + Duration::from_secs(NOW as u64);
        saved.unwrap().set_modified(time).unwrap();
        let mut app = computer.start();
        assert_eq!(app.status_after_a_look(NOW - DAY - 1).files_read, 0);
        assert_eq!(app.status_after_a_look(NOW - DAY).files_read, 1);
        assert_eq!(app.price(2589), Some(95));
    }

    #[test]
    fn the_window_hears_nothing_while_nothing_changes() {
        let computer = Computer::new("idle");
        computer.save("1#1", LINEN);
        fs::create_dir_all(computer.file("2#1").parent().unwrap()).unwrap();
        fs::create_dir_all(computer.file("3#1").parent().unwrap()).unwrap();
        fs::write(computer.file("3#1"), "ForeverTradingDB = {").unwrap();
        let mut app = computer.start();
        for _ in 0..5 {
            app.look(NOW);
        }
        let news = computer.news();
        for n in 1..=20 {
            assert_eq!(app.look(NOW + n), SOON);
        }
        assert_eq!(computer.news(), news);
    }

    #[test]
    fn a_file_can_be_missing_for_a_moment() {
        let computer = Computer::new("missing");
        computer.save("1#1", LINEN);
        let mut app = computer.start();
        let before = app.status_after_a_look(NOW);

        // Between the two steps of a save
        let path = computer.file("1#1");
        fs::rename(&path, path.with_extension("lua.bak")).unwrap();
        assert_eq!(app.look(NOW + 1), SOON);
        assert_eq!(app.status, before);

        fs::write(&path, file(LINEN_LATER)).unwrap();
        assert_eq!(app.look(NOW + 2), SOON);
        assert_eq!(app.price(2589), Some(110));
        assert_eq!(app.status.problems, []);
    }

    #[test]
    fn a_half_written_file_is_read_when_it_is_whole() {
        let computer = Computer::new("half");
        computer.save("1#1", LINEN);
        let mut app = computer.start();
        app.look(NOW);

        let new = file(LINEN_LATER);
        // It grows between looks, so nothing is wrong
        for end in [0, 1, 9, new.len() / 3, new.len() / 2, new.len() - 3] {
            fs::write(computer.file("1#1"), &new[..end]).unwrap();
            assert_eq!(app.look(NOW + 1), SOON);
            assert_eq!(app.status.problems, []);
            assert_eq!(app.price(2589), Some(95));
        }
        fs::write(computer.file("1#1"), new).unwrap();
        assert_eq!(app.look(NOW + 2), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(110));
    }

    #[test]
    fn a_file_that_stays_damaged_is_a_problem_until_it_changes() {
        let computer = Computer::new("damaged");
        computer.save("1#1", LINEN);
        computer.save("2#1", WOOL);
        let path = computer.file("1#1");
        let whole = file(LINEN);
        // Its end is gone, but it's just as long
        fs::write(&path, format!("{:1$}", &whole[..60], whole.len())).unwrap();
        let mut app = computer.start();
        assert_eq!(app.status_after_a_look(NOW).problems, []);
        assert_eq!(app.price(2592), Some(120));

        // The second time, it's sure
        assert_eq!(app.look(NOW), SOON);
        let problems = [Problem::File {
            source: Source::ForeverTrading,
            is_too_big: false,
            why: "It stops in the middle.".into(),
            path: path.clone(),
        }];
        assert_eq!(app.status.problems, problems);

        // After that, it's left alone. Without a new time or size, the app doesn't see that it's whole again.
        let changed = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, &whole).unwrap();
        let open = File::options().write(true).open(&path).unwrap();
        open.set_modified(changed).unwrap();
        drop(open);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems, problems);

        computer.save("1#1", LINEN_LATER);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(110));
    }

    #[test]
    fn a_file_that_is_too_big_is_a_problem_at_once() {
        let computer = Computer::new("too-big");
        computer.save("1#1", LINEN);
        let path = computer.file("1#1");
        File::create(&path).unwrap().set_len(MAX_SIZE + 1).unwrap();
        let mut app = computer.start();
        let problem = Problem::File {
            source: Source::ForeverTrading,
            is_too_big: true,
            why: "It's 201 MB, and the limit is 200 MB.".into(),
            path: path.clone(),
        };
        assert_eq!(app.status_after_a_look(NOW).problems, [problem]);

        // A file that's gone is no problem any more, and neither is one in a game that's gone
        fs::remove_file(&path).unwrap();
        assert_eq!(app.status_after_a_look(NOW).problems, []);
        File::create(&path).unwrap().set_len(MAX_SIZE + 1).unwrap();
        assert_eq!(app.status_after_a_look(NOW).problems.len(), 1);
        fs::remove_dir_all(computer.game()).unwrap();
        let status = app.status_after_a_look(NOW);
        assert_eq!((status.game, status.problems), (Game::Missing, vec![]));
    }

    #[test]
    #[cfg(windows)]
    fn a_file_that_another_program_keeps_for_itself_is_tried_again() {
        use std::os::windows::fs::OpenOptionsExt;

        let computer = Computer::new("kept");
        computer.save("1#1", LINEN);
        let mut open = File::options();
        let kept = open.read(true).share_mode(0).open(computer.file("1#1"));
        let mut app = computer.start();
        assert_eq!(app.status_after_a_look(NOW).problems, []);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems.len(), 1);
        // Trying again is nothing to tell the window
        let news = computer.news();
        for _ in 0..5 {
            app.look(NOW);
        }
        assert_eq!(computer.news(), news);

        drop(kept.unwrap());
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(95));
    }

    #[test]
    fn the_app_keeps_looking_for_a_game_that_is_nowhere() {
        let computer = Computer::new("nowhere");
        let game = computer.game();
        fs::remove_dir(&game).unwrap();
        let mut app = computer.start();
        for _ in 0..3 {
            assert_eq!(app.look(NOW), LATER);
            assert_eq!(app.status.game, Game::Missing);
        }
        assert_eq!(computer.news(), 1);

        // It's installed, but nobody has played yet
        fs::create_dir(&game).unwrap();
        let found = Game::Found {
            folder: game,
            is_picked: false,
        };
        for _ in 0..3 {
            assert_eq!(app.look(NOW), LATER);
            assert_eq!(app.status.game, found);
            assert_eq!(app.status.problems, []);
        }

        computer.save("1#1", LINEN);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.price(2589), Some(95));
    }

    #[test]
    fn a_games_folder_that_cannot_be_read_is_a_problem() {
        let computer = Computer::new("cannot-read");
        // Nothing can look into it, because it's a file
        let accounts = computer.game().join("WTF").join("Account");
        fs::create_dir(accounts.parent().unwrap()).unwrap();
        fs::write(&accounts, "").unwrap();
        let mut app = computer.start();
        for _ in 0..2 {
            assert_eq!(app.look(NOW), LATER);
            assert!(matches!(app.status.problems[..], [Problem::Folder { .. }]));
        }
        assert_eq!(computer.news(), 1);

        fs::remove_file(accounts).unwrap();
        computer.save("1#1", LINEN);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(95));
    }

    #[test]
    fn an_addon_can_be_installed_before_it_has_saved_anything() {
        let computer = Computer::new("installed");
        // As if Battle.net had a list with only the game in it
        let list = computer.folder.0.join("list");
        fs::write(&list, "").unwrap();
        let find = (list.clone(), computer.game());
        let mut app = computer.start_with(move || find.0.exists().then(|| find.1.clone()));
        assert_eq!(app.status_after_a_look(NOW).installed, []);
        let addon = computer.game().join("Interface/AddOns/ForeverTrading");
        fs::create_dir_all(&addon).unwrap();
        assert_eq!(app.look(NOW), LATER);
        assert_eq!(app.status.installed, [Source::ForeverTrading]);

        // Without a game, there are no addons, whatever is left of its folder
        fs::remove_file(&list).unwrap();
        let status = app.status_after_a_look(NOW);
        assert_eq!((status.game, status.installed), (Game::Missing, vec![]));
        fs::write(&list, "").unwrap();

        // Its file stays when it's removed
        computer.save("1#1", LINEN);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.installed, [Source::ForeverTrading]);
        fs::remove_dir(addon).unwrap();
        computer.save("1#1", LINEN_LATER);
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.installed, []);
        assert_eq!(app.price(2589), Some(110));
    }

    #[test]
    fn the_game_can_move_while_the_app_is_open() {
        let computer = Computer::new("moves");
        computer.save("1#1", LINEN);
        let places = ["World of Warcraft", "Elsewhere"];
        let places = places.map(|place| computer.folder.0.join(place));
        let [old, new] = places.clone();
        let mut app = computer.start_with(move || places.iter().find_map(|place| game::at(place)));
        app.look(NOW);

        fs::rename(&old, &new).unwrap();
        assert_eq!(app.look(NOW), SOON);
        let found = Game::Found {
            folder: new.join("_forever_"),
            is_picked: false,
        };
        assert_eq!(app.status.game, found);
        // The files are the same ones
        assert_eq!(app.status.files_read, 1);
    }

    #[test]
    fn the_right_folder_is_used_again_when_it_is_back() {
        let computer = Computer::new("back");
        let places = ["Picked", "Found first", "Found second"].map(|place| {
            let folder = computer.folder.0.join(place).join("World of Warcraft");
            let saved = file_of(&folder.join("_forever_"), "1#1");
            fs::create_dir_all(saved.parent().unwrap()).unwrap();
            folder
        });
        let [picked, first, second] = places.clone();
        let find = move || places[1..].iter().find_map(|place| game::at(place));
        let mut app = computer.start_with(find);
        let is_used = |app: &mut Worker, now, folder: &Path, is_picked| {
            app.look(now);
            let folder = folder.join("_forever_");
            assert_eq!(app.status.game, Game::Found { folder, is_picked });
        };

        // As if its drive is gone for a moment. The app only looks for another folder when it's gone, or after a while.
        let away = computer.folder.0.join("Away");
        is_used(&mut app, NOW, &first, false);
        fs::rename(&first, &away).unwrap();
        is_used(&mut app, NOW + 1, &second, false);
        fs::rename(&away, &first).unwrap();
        is_used(&mut app, NOW + 10, &second, false);
        is_used(&mut app, NOW + 11, &first, false);

        app.pick(&picked);
        is_used(&mut app, NOW + 12, &picked, true);
        fs::rename(&picked, &away).unwrap();
        is_used(&mut app, NOW + 13, &first, false);
        fs::rename(&away, &picked).unwrap();
        is_used(&mut app, NOW + 14, &first, false);
        // Also when the clock is set back
        is_used(&mut app, NOW - DAY, &picked, true);
    }

    #[test]
    fn a_folder_that_the_user_picked_is_remembered() {
        let computer = Computer::new("picked");
        computer.save("1#1", LINEN);
        let picked = computer.folder.0.join("Picked").join("World of Warcraft");
        let path = file_of(&picked.join("_forever_"), "3#1");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, file(WOOL)).unwrap();
        let found = |folder: PathBuf, is_picked| Game::Found { folder, is_picked };

        // Even if the app finds one by itself
        let mut app = computer.start();
        app.look(NOW);
        app.pick(&picked);
        let status = app.status_after_a_look(NOW);
        assert_eq!(status.game, found(picked.join("_forever_"), true));
        assert_eq!(app.price(2592), Some(120));
        let mut app = computer.start();
        let status = app.status_after_a_look(NOW);
        assert_eq!(status.game, found(picked.join("_forever_"), true));

        // The game isn't in this one. Every time the user picks one, the window gets an answer
        let answer = || {
            let told = computer.told.lock().unwrap();
            (told.len(), told.last().unwrap().is_wrong_folder)
        };
        let news = computer.news();
        for n in 1..=2 {
            app.pick(&computer.folder.0);
            let status = app.status_after_a_look(NOW);
            assert_eq!(status.game, found(picked.join("_forever_"), true));
            assert_eq!(answer(), (news + n, true));
        }
        // What's new later isn't another answer
        app.look(NOW + DAY);
        assert_eq!(answer(), (news + 3, false));
        app.pick(&picked.join("_retail_"));
        app.look(NOW + DAY);
        assert_eq!(answer(), (news + 4, false));

        // If it's gone, the app looks by itself again
        fs::remove_dir_all(&picked).unwrap();
        let status = app.status_after_a_look(NOW);
        assert_eq!(status.game, found(computer.game(), false));
    }

    /// Leaves out the sources with these names, or none.
    fn leave_out(computer: &Computer, names: &str) {
        let storage = Storage::open(&computer.app()).unwrap();
        storage.set(LEFT_OUT, names).unwrap();
    }

    #[test]
    fn a_source_that_is_left_out_is_not_read() {
        let computer = Computer::new("left-out");
        let source = Source::ForeverTrading;
        fs::create_dir_all(computer.game().join("Interface/AddOns/ForeverTrading")).unwrap();
        computer.save("1#1", LINEN);
        computer.save("2#1", WOOL);
        fs::write(computer.file("2#1"), "damaged").unwrap();
        let mut app = computer.start();
        app.look(NOW);
        let status = app.status_after_a_look(NOW);
        assert_eq!((status.files_read, status.problems.len()), (1, 1));

        // What it had stays, and its problems go
        leave_out(&computer, source.name());
        computer.save("1#1", LINEN_LATER);
        let left_out = Status {
            problems: vec![],
            ..status
        };
        let reads = computer.reads();
        assert_eq!(app.look(NOW), SOON);
        assert_eq!((&app.status, app.price(2589)), (&left_out, Some(95)));
        assert_eq!(computer.reads(), reads);
        let mut app = computer.start();
        assert_eq!(app.look(NOW), SOON);
        let left_out = Status {
            files_read: 0,
            ..left_out
        };
        assert_eq!((&app.status, app.price(2589)), (&left_out, Some(95)));

        // When it's back, so is everything that's new
        leave_out(&computer, "");
        app.look(NOW);
        let status = app.status_after_a_look(NOW);
        assert_eq!((status.files_read, status.problems.len()), (1, 1));
        assert_eq!(app.price(2589), Some(110));
    }

    #[test]
    fn nothing_is_lost_while_the_saved_data_cannot_change() {
        let computer = Computer::new("cannot-save");
        computer.save("1#1", LINEN);
        let mut app = computer.start();
        app.look(NOW);

        let db = computer.saved_data();
        refuse(&db, "files");
        computer.save("1#1", LINEN_LATER);
        app.look(NOW + 1);
        let news = computer.news();
        for _ in 0..3 {
            assert_eq!(app.look(NOW + 1), LATER);
            assert!(matches!(app.status.problems[..], [Problem::Storage { .. }]));
            assert_eq!(app.status.reading, None);
            // All of it is saved, or nothing
            assert_eq!(app.price(2589), Some(95));
        }
        // Trying again is nothing to tell the window
        assert_eq!(computer.news(), news);

        db.execute_batch("DROP TRIGGER refuse").unwrap();
        assert_eq!(app.look(NOW + 2), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(110));

        // The same goes for a folder that the user picks
        refuse(&db, "settings");
        app.pick(&computer.game());
        assert_eq!(app.look(NOW + 3), LATER);
        assert!(matches!(app.status.problems[..], [Problem::Storage { .. }]));
        db.execute_batch("DROP TRIGGER refuse").unwrap();
        assert_eq!(app.look(NOW + 4), SOON);
        let folder = app.storage.unwrap().setting(GAME_FOLDER).unwrap();
        assert_eq!(folder, computer.game().to_str().map(str::to_owned));
    }

    #[test]
    fn saved_data_that_will_not_open_is_tried_again() {
        let computer = Computer::new("will-not-open");
        computer.save("1#1", LINEN);
        drop(Storage::open(&computer.app()).unwrap());
        let db = computer.saved_data();
        db.pragma_update(None, "user_version", 99).unwrap();
        let mut app = computer.start();
        // A folder that's picked now is saved when it can be
        app.pick(&computer.game());
        assert_eq!(app.look(NOW), LATER);
        let problem = Problem::Storage {
            is_full: false,
            why: "It's from a newer version of the app.".into(),
        };
        assert_eq!(app.status.problems, [problem]);

        db.pragma_update(None, "user_version", 1).unwrap();
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.status.problems, []);
        assert_eq!(app.price(2589), Some(95));
        let folder = app.storage.unwrap().setting(GAME_FOLDER).unwrap();
        assert_eq!(folder, computer.game().to_str().map(str::to_owned));
    }

    #[test]
    fn saved_data_that_another_copy_of_the_app_deleted_starts_again() {
        let computer = Computer::new("deleted");
        computer.save("1#1", LINEN);
        let mut app = computer.start();
        app.look(NOW);

        refuse(&computer.saved_data(), "files");
        computer.save("1#1", LINEN_LATER);
        assert_eq!(app.look(NOW), LATER);
        // Windows allows it, because after a problem, the app doesn't keep the file open
        fs::remove_dir_all(computer.app()).unwrap();
        assert_eq!(app.look(NOW), SOON);
        assert_eq!(app.price(2589), Some(110));

        // A Mac allows it at any time, and then the app can't save what's new in the old file
        if cfg!(not(windows)) {
            fs::remove_dir_all(computer.app()).unwrap();
            computer.save("1#1", LINEN);
            assert_eq!(app.look(NOW), LATER);
            assert_eq!(app.look(NOW), SOON);
            assert_eq!(app.price(2589), Some(95));
        }
    }

    #[test]
    fn the_window_can_tell_when_the_drive_is_full() {
        let full = io::Error::from(ErrorKind::StorageFull);
        let problem = Problem::from(storage::Error::from(full));
        assert!(matches!(problem, Problem::Storage { is_full: true, .. }));
        let problem = Problem::from(storage::Error::InUse);
        assert!(matches!(problem, Problem::Storage { is_full: false, .. }));
    }

    #[test]
    fn nothing_in_the_games_folder_changes() {
        let computer = Computer::new("unchanged");
        computer.save("1#1", LINEN);
        computer.save("1#1", LINEN_LATER);
        computer.save("2#1", "damaged");
        fs::write(
            computer.game().join("WTF").join("Config.wtf"),
            "SET made up",
        )
        .unwrap();
        let game = Folder(computer.folder.0.join("World of Warcraft"));
        let before = game.everything();
        let mut app = computer.start();
        app.look(NOW);
        app.pick(&computer.game());
        for n in 1..=3 {
            app.look(NOW + n);
        }
        assert_eq!(app.price(2589), Some(110));
        assert_eq!(app.status.problems.len(), 1);
        assert_eq!(game.everything(), before);
    }

    #[test]
    fn an_accounts_name_is_neither_saved_nor_shown() {
        let computer = Computer::new("names");
        computer.save("MARKED#1", LINEN);
        computer.save("MARKED#2", "damaged");
        let mut app = computer.start();
        app.pick(&computer.file("MARKED#1"));
        for _ in 0..3 {
            app.look(NOW);
        }
        assert_eq!(app.price(2589), Some(95));
        let [Problem::File { why, .. }] = &app.status.problems[..] else {
            panic!("{:?}", app.status);
        };
        assert!(!why.contains("MARKED"));

        let copy = computer.app().join("copy.json");
        app.storage.unwrap().export(&copy).unwrap();
        for file in fs::read_dir(computer.app()).unwrap() {
            let saved = fs::read(file.unwrap().path()).unwrap();
            assert!(!String::from_utf8_lossy(&saved).contains("MARKED"));
        }
        // Where the game is can name the user, so a copy doesn't say
        assert!(!fs::read_to_string(copy).unwrap().contains("_forever_"));
    }

    #[test]
    fn it_works_by_itself_until_it_is_stopped() {
        let computer = Computer::new("thread");
        computer.save("1#1", LINEN);
        let other = Computer::new("thread-other");
        let (tell, news) = mpsc::channel();
        let wait_for = |is_it: &dyn Fn(&Status) -> bool| {
            loop {
                // It only takes this long if something is wrong
                let status = news.recv_timeout(Duration::from_secs(60)).unwrap();
                if is_it(&status) {
                    return;
                }
            }
        };
        let game = computer.game();
        let find = move || Some(game.clone());
        let watcher = Watcher::start(computer.app(), find, move |status| {
            let _ = tell.send(Status::clone(status));
        });
        wait_for(&|status| status.files_read == 1 && status.reading.is_none());
        computer.save("1#1", LINEN_LATER);
        wait_for(&|status| status.files_read == 2);
        watcher.use_folder(other.game());
        wait_for(
            &|status| matches!(&status.game, Game::Found { folder, .. } if *folder == other.game()),
        );
        leave_out(&computer, "ForeverTrading");
        other.save("1#1", WOOL);
        // It has looked by the time it says that this isn't the game's folder
        watcher.use_folder(computer.folder.0.clone());
        wait_for(&|status| {
            assert_eq!((status.reading, status.files_read), (None, 2));
            status.is_wrong_folder
        });
        leave_out(&computer, "");
        wait_for(&|status| status.files_read == 3);

        watcher.stop();
        // Windows wouldn't delete it while it's open
        storage::delete_everything(&computer.app()).unwrap();
        assert!(!computer.app().exists());
    }

    #[test]
    fn stopping_does_not_wait_for_every_file() {
        let computer = Computer::new("stopped");
        computer.save("1#1", LINEN);
        computer.save("2#1", WOOL);
        let game = computer.game();
        let (tell, news) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<Arc<AtomicBool>>();
        let watcher = Watcher::start(
            computer.app(),
            move || Some(game.clone()),
            move |status| {
                let _ = tell.send(status.files_read);
                if status.files_read == 0 {
                    // The first file isn't read before the window has stopped it
                    let (start, is_stopped) = (Instant::now(), stopped.recv().unwrap());
                    while !is_stopped.load(Ordering::Relaxed) && start.elapsed().as_secs() < 60 {
                        thread::yield_now();
                    }
                }
            },
        );
        assert_eq!(news.recv(), Ok(0));
        stop.send(Arc::clone(&watcher.is_stopped)).unwrap();
        watcher.stop();
        assert_eq!(news.iter().last(), Some(1));
    }

    #[test]
    fn it_waits_between_looks_and_ends_when_it_is_dropped() {
        let computer = Computer::new("dropped");
        let looks = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&looks);
        let find = move || {
            count.fetch_add(1, Ordering::Relaxed);
            None
        };
        let (tell, news) = mpsc::channel::<()>();
        let start = Instant::now();
        let watcher = Watcher::start(computer.app(), find, move |_| {
            let _ = tell.send(());
        });
        news.recv_timeout(Duration::from_secs(60)).unwrap();
        thread::sleep(Duration::from_millis(50));
        drop(watcher);
        let end = news.recv_timeout(Duration::from_secs(60));
        assert_eq!(end, Err(RecvTimeoutError::Disconnected));
        let pauses = start.elapsed().as_secs() / LATER.as_secs();
        assert!(u64::from(looks.load(Ordering::Relaxed)) <= pauses + 1);
    }
}
