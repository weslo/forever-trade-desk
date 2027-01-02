//! Keeps what the app knows in one SQLite file: prices, item names, lists and settings.
//!
//! On a market's newest day, an item keeps its newest price from each source. Once there's a price from a later day,
//! one is left: Undermine's daily price, or else the newest. It doesn't matter which came first.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Row, Statement, Transaction, TransactionBehavior, ffi,
};

use crate::items;
use crate::market::{Doubt, Kind, Market, Price, PriceLevels, Report, Scan, Source};

/// The name of every file the app makes in its folder starts with this.
const NAME: &str = "forever-trade-desk";

/// The version of the app
const VERSION: &str = env!("CARGO_PKG_VERSION");

const DAY: i64 = 24 * 60 * 60;

/// What makes the tables. The file counts the steps it has had, in `user_version`. To change a table, add a step at the
/// end and leave the others as they are.
const STEPS: [&str; 1] = ["
    CREATE TABLE markets (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    ) STRICT;

    -- The days that a market has prices from, counted from 1970 in UTC
    CREATE TABLE days (
        id INTEGER PRIMARY KEY,
        market INTEGER NOT NULL REFERENCES markets,
        day INTEGER NOT NULL,
        UNIQUE (market, day)
    ) STRICT;

    -- What items cost on those days. `kind` is a `Kind`. The key keeps a day's prices together, so a scan changes
    -- little of the file. SQLite can't write out a date after the year 9999.
    CREATE TABLE prices (
        day INTEGER NOT NULL REFERENCES days,
        item INTEGER NOT NULL,
        source INTEGER NOT NULL,
        kind INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        price INTEGER NOT NULL CHECK (price > 0),
        quantity INTEGER,
        PRIMARY KEY (day, item, source, kind)
    ) STRICT, WITHOUT ROWID;

    -- The newest price of an item that a source doesn't believe: when it last looked, and when it first saw one so low.
    -- It doesn't say how low.
    CREATE TABLE doubts (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        item INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        since INTEGER NOT NULL CHECK (since BETWEEN 0 AND 253402300799),
        quantity INTEGER,
        PRIMARY KEY (market, item, source)
    ) STRICT, WITHOUT ROWID;

    -- When a source last scanned a market. If that scan was `complete`, an item that it didn't find wasn't for sale.
    CREATE TABLE scans (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        complete INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        PRIMARY KEY (market, source, complete)
    ) STRICT, WITHOUT ROWID;

    -- The newest price levels of an item, as JSON: [[price, how many cost that], ...]. It's [] if nobody was selling
    -- the item.
    CREATE TABLE levels (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        item INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        levels TEXT NOT NULL,
        PRIMARY KEY (market, item, source)
    ) STRICT, WITHOUT ROWID;

    CREATE TABLE names (
        item INTEGER PRIMARY KEY,
        name TEXT NOT NULL
    ) STRICT;

    -- The watchlist and the hidden items. An item is on one of them at most.
    CREATE TABLE lists (
        place INTEGER PRIMARY KEY,
        item INTEGER NOT NULL UNIQUE,
        list INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE settings (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT, WITHOUT ROWID;

    -- The addon files that were read, and by which version of the app. Where they are isn't here, because an account's
    -- folder can name the player. `modified` is in nanoseconds since 1970.
    CREATE TABLE files (
        source INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        size INTEGER NOT NULL,
        version TEXT NOT NULL,
        PRIMARY KEY (source, modified, size)
    ) STRICT, WITHOUT ROWID;

    -- When a source last had new prices, and how many
    CREATE TABLE updates (
        source INTEGER PRIMARY KEY,
        time INTEGER NOT NULL,
        prices INTEGER NOT NULL
    ) STRICT;
"];

/// The setting for the game's folder, if the user picked it. A copy leaves it out, because a path can have the user's
/// name in it.
pub const GAME_FOLDER: &str = "game folder";

/// The setting for the sources that the user left out, by their names
pub const LEFT_OUT: &str = "left out";

/// The setting for when the watchlist started with what was watched in an addon, in seconds since 1970. It's 0 if the
/// user had already started it.
const WATCHLIST_STARTED: &str = "watchlist started";

/// How many seconds the game can take to save an addon's file, and more
const SAVING: i64 = 10;

/// The app's saved data. Use it off the interface thread.
pub struct Storage {
    db: Connection,
    folder: PathBuf,
    /// How many seconds after midnight UTC it's midnight on this computer. Addons count days of 24 hours from the
    /// start of 2020, so it's as it was then, and summer time changes nothing.
    midnight: i64,
}

/// A saved price. If an item has several from one day, the greatest is the one that stays. That's why the fields are in
/// this order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Saved {
    pub item: u32,
    /// In seconds since 1970, UTC
    pub time: i64,
    pub kind: Kind,
    /// How many were listed, if the source says
    pub quantity: Option<u32>,
    /// In copper
    pub price: i64,
    pub source: Source,
}

/// A market that has prices
#[derive(Clone, Debug, PartialEq)]
pub struct KnownMarket {
    pub market: Market,
    /// Where the prices on its newest day are from
    pub sources: Vec<Source>,
    /// When the newest one is from, in seconds since 1970, UTC
    pub newest: i64,
}

/// What the app last knew about an item
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub item: u32,
    /// What the newest look at it found, whichever source made it
    pub state: State,
    pub source: Source,
    pub time: i64,
    /// How many were listed then, if the source says
    pub quantity: Option<u32>,
    /// What each source last saw it for, on the newest day that has a price. The first is the price now, or the last
    /// one if nobody is selling the item. It can be from another source than the newest look, and there's none if the
    /// item never had a price.
    pub prices: Vec<Saved>,
}

/// What a source saw when it last looked for an item
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Listed,
    /// Nobody was selling it.
    Gone,
    /// It was for sale, but the source doesn't believe the price. That's when it first saw one so low.
    Doubted {
        since: i64,
    },
}

/// A version of a file that an addon saved. The game writes a whole new file each time, so its time and size tell one
/// version from another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddonFile {
    pub source: Source,
    /// When it last changed, in nanoseconds since 1970
    pub modified: i64,
    /// In bytes
    pub size: i64,
}

/// When a source last had new prices
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Update {
    pub source: Source,
    /// When the app read them, in seconds since 1970, UTC
    pub time: i64,
    pub prices: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    Watchlist = 1,
    Hidden = 2,
}

/// The files the app keeps. There's more than one if it had to start again with a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Files {
    pub count: usize,
    /// How big they are together, in bytes
    pub size: u64,
}

/// Every file in the app's folder that's named like its own. That's also a damaged one, the ones that were set aside,
/// and a copy of the app's file that the user made by hand. It isn't a copy that they saved there with the app.
fn own_files(folder: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
        entries => entries?,
    };
    let mut files = vec![];
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Half a copy is there if the app was stopped while it made one
        let is_ours = name.contains(".db") || name.ends_with(".part");
        if name.starts_with(NAME) && is_ours && !entry.file_type()?.is_dir() {
            files.push(entry.path());
        }
    }
    Ok(files)
}

/// Deletes every file in the app's folder that's named like its own. The folder goes as well, unless something else is
/// in it, such as a copy that the user saved there with the app. Close the saved data first. If another program has one
/// of the files open, they all stay.
pub fn delete_everything(folder: &Path) -> Result<(), Error> {
    let mut files = own_files(folder)?;
    // The file can need its journal as long as it's there, so that goes last
    let file = file(folder);
    let last = [file.clone(), journal(&file)];
    files.sort_by_key(|file| last.iter().position(|last| last == file));
    #[cfg(windows)]
    for file in &files {
        use std::os::windows::fs::OpenOptionsExt;
        /// What Windows calls the right to delete a file. It only gives that if nobody is in the way.
        const DELETE: u32 = 0x0001_0000;
        let free = fs::OpenOptions::new().access_mode(DELETE).open(file);
        unless_in_use(free.map(drop))?;
    }
    for file in files {
        unless_in_use(fs::remove_file(file))?;
    }
    let _ = fs::remove_dir(folder);
    Ok(())
}

fn unless_in_use(result: io::Result<()>) -> Result<(), Error> {
    /// What Windows says while another program has a file open, such as another copy of the app
    const IN_USE: i32 = 32;
    match ignore(ErrorKind::NotFound, result) {
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(IN_USE) => Err(Error::InUse),
        result => Ok(result?),
    }
}

/// The app's own folder on this computer. It may not be there yet.
pub fn folder() -> Option<PathBuf> {
    let parent = if cfg!(windows) {
        PathBuf::from(env::var_os("LOCALAPPDATA")?)
    } else {
        env::home_dir()?.join("Library/Application Support")
    };
    parent
        .is_absolute()
        .then(|| parent.join("Forever Trade Desk"))
}

impl Storage {
    /// Opens the saved data in a folder, or starts it there.
    pub fn open(folder: &Path) -> Result<Self, Error> {
        fs::create_dir_all(folder)?;
        let mut db = Connection::open(file(folder))?;
        // Or SQLite could put prices in the computer's temp folder while it sorts them
        db.pragma_update(None, "temp_store", "memory")?;
        // Or a power cut could damage the file on a Mac, where a drive has to be told to finish writing
        db.pragma_update(None, "fullfsync", true)?;

        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let had: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let steps = STEPS.get(had as usize..).ok_or(Error::Newer)?;
        for step in steps {
            tx.execute_batch(step)?;
        }
        if !steps.is_empty() {
            tx.pragma_update(None, "user_version", STEPS.len() as u32)?;
        }
        tx.commit()?;

        let midnight = "SELECT unixepoch('2020-01-01', 'utc') - unixepoch('2020-01-01')";
        Ok(Self {
            midnight: db.query_row(midnight, [], |row| row.get(0))?,
            db,
            folder: folder.to_owned(),
        })
    }

    /// Starts again with a new file, for when the old one can't be opened. That one is kept next to it.
    pub fn open_new(folder: &Path) -> Result<Self, Error> {
        let old = file(folder);
        if old.try_exists()? {
            let aside = (1..)
                .map(|n| folder.join(format!("{NAME} (set aside {n}).db")))
                .find(|path| !path.exists() && !journal(path).exists())
                .expect("there's always another number");
            // SQLite may need the journal to repair the old file, and finds it by its name. It's copied first, so the
            // file is never without it.
            ignore(
                ErrorKind::NotFound,
                fs::copy(journal(&old), journal(&aside)).map(drop),
            )?;
            fs::rename(&old, &aside)?;
            ignore(ErrorKind::NotFound, fs::remove_file(journal(&old)))?;
        }
        Self::open(folder)
    }

    /// Keeps everything as it is for this one, until the result is dropped. So all that it reads fits together, although
    /// another thread is saving something, and it locks the file once. Inside another one, it does nothing.
    pub fn hold(&self) -> Result<Option<Transaction<'_>>, Error> {
        let is_free = self.db.is_autocommit();
        Ok(is_free
            .then(|| self.db.unchecked_transaction())
            .transpose()?)
    }

    /// Adds what a source says, all of it or nothing, and says how many prices are new. A price of 0 or a time after
    /// the year 9999 can't be right and keeps the rest out, so leave those out first.
    ///
    /// Adding something again changes nothing. An item keeps only its newest doubt and its newest price levels, and the
    /// last name it was given.
    pub fn add(&mut self, source: Source, report: Report) -> Result<usize, Error> {
        self.add_from(source, None, report)
    }

    /// Adds what's in an addon's file, and remembers that this version of the app has read it. `time` is when it did,
    /// in seconds since 1970. Files with the same time count as one update.
    ///
    /// The first update also starts the watchlist with the items that are watched in the addon, unless something is on
    /// it already. Another account's file that was there then still counts if it can only be read later that day. After
    /// that, each keeps its own.
    pub fn add_file(&mut self, file: AddonFile, report: Report, time: i64) -> Result<usize, Error> {
        self.add_from(file.source, Some((file, time)), report)
    }

    fn add_from(
        &mut self,
        source: Source,
        file: Option<(AddonFile, i64)>,
        report: Report,
    ) -> Result<usize, Error> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut new = 0;
        for (market, mut report) in report.markets {
            tx.execute(
                "INSERT INTO markets (name) VALUES (?1) ON CONFLICT DO NOTHING",
                [market.name()],
            )?;
            let id = "SELECT id FROM markets WHERE name = ?1";
            let market = tx.query_row(id, [market.name()], |row| row.get(0))?;
            // The last one of each date by this computer's clock
            report.scans.sort_unstable_by_key(|scan| scan.time);
            let scans = report.scans.iter().map(|scan| scan.time);
            let last_scans: BTreeMap<_, _> = scans.map(|t| (date(t, self.midnight), t)).collect();
            // A closing price says nothing new if the source also has it with its time
            let looks = report
                .prices
                .iter()
                .filter(|price| price.kind == Kind::Seen);
            let looks = looks.map(|look| (look.item, date(look.time, self.midnight), look.price));
            let looks: HashSet<_> = looks.collect();
            let is_new = |price: &&Price| {
                let look = (price.item, price.time.div_euclid(DAY), price.price);
                price.kind != Kind::Closing || !looks.contains(&look)
            };
            let prices = report.prices.iter().filter(is_new).map(|price| Saved {
                item: price.item,
                time: match (price.kind, price.time.div_euclid(DAY)) {
                    (Kind::Seen, _) => price.time,
                    (Kind::Closing, date) => match last_scans.get(&date) {
                        // Exactly midnight UTC stands for a guess
                        Some(scan) => scan + i64::from(scan % DAY == 0),
                        // In America, midnight UTC on that date is at the start of the next one.
                        None if self.midnight > 0 => (date + 1) * DAY,
                        None => date * DAY,
                    },
                    (Kind::Daily, day) => (day + 1) * DAY - 1,
                },
                kind: price.kind,
                quantity: price.quantity,
                price: price.price,
                source,
            });
            new += add_prices(&tx, market, prices)?;
            add_doubts(&tx, market, source, &report.doubts)?;
            add_levels(&tx, market, source, &report.levels)?;
            add_scans(&tx, market, source, &report.scans)?;
        }
        {
            let mut add = tx.prepare(
                "INSERT INTO names (item, name) VALUES (?1, ?2)
                 ON CONFLICT DO UPDATE SET name = excluded.name",
            )?;
            for name in report.names {
                add.execute(name)?;
            }
        }
        if let Some((file, time)) = file {
            tx.execute(
                "INSERT INTO files (source, modified, size, version) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO UPDATE SET version = excluded.version",
                (source as u8, file.modified, file.size, VERSION),
            )?;
            tx.execute(
                "INSERT INTO settings (name, value)
                 VALUES (?1, iif(EXISTS (SELECT 1 FROM lists WHERE list = ?2), '0', ?3))
                 ON CONFLICT DO NOTHING",
                (WATCHLIST_STARTED, List::Watchlist as u8, time.to_string()),
            )?;
            let started = "SELECT CAST(value AS INTEGER) FROM settings WHERE name = ?1";
            let started: i64 = tx.query_row(started, [WATCHLIST_STARTED], |row| row.get(0))?;
            let was_there = file.modified / 1_000_000_000 <= started + SAVING;
            if time == started || was_there && (started..started + DAY).contains(&time) {
                let mut watch = tx.prepare(
                    "INSERT INTO lists (item, list) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                )?;
                for item in report.watched {
                    watch.execute((item, List::Watchlist as u8))?;
                }
            }
            if new > 0 {
                tx.execute(
                    "INSERT INTO updates (source, time, prices) VALUES (?1, ?2, ?3)
                     ON CONFLICT DO UPDATE
                     SET time = excluded.time, prices = excluded.prices + iif(time = excluded.time, prices, 0)",
                    (source as u8, time, new as i64),
                )?;
            }
        }
        tx.commit()?;
        Ok(new)
    }

    /// The files that this version of the app has read. A newer one may find more in them, so it reads them again.
    pub fn files_read(&self) -> Result<Vec<AddonFile>, Error> {
        let mut rows = self
            .db
            .prepare("SELECT source, modified, size FROM files WHERE version = ?1")?;
        let files = rows.query_map([VERSION], |row| {
            Ok(AddonFile {
                source: row.get(0)?,
                modified: row.get(1)?,
                size: row.get(2)?,
            })
        })?;
        Ok(files.collect::<Result<_, _>>()?)
    }

    /// Forgets the files that were read, but not these, which are there now.
    pub fn forget_files_but(&self, files: &[AddonFile]) -> Result<(), Error> {
        let files = files
            .iter()
            .map(|file| format!("[{},{},{}]", file.source as u8, file.modified, file.size));
        self.db.execute(
            "DELETE FROM files WHERE version <> ?1
             OR json_array(source, modified, size) NOT IN (SELECT value FROM json_each(?2))",
            (
                VERSION,
                format!("[{}]", files.collect::<Vec<_>>().join(",")),
            ),
        )?;
        Ok(())
    }

    /// When each source last had new prices, and how many
    pub fn updates(&self) -> Result<Vec<Update>, Error> {
        let mut rows = self
            .db
            .prepare("SELECT source, time, prices FROM updates ORDER BY source")?;
        let updates = rows.query_map([], |row| {
            Ok(Update {
                source: row.get(0)?,
                time: row.get(1)?,
                prices: row.get(2)?,
            })
        })?;
        Ok(updates.collect::<Result<_, _>>()?)
    }

    /// The markets that have prices, by name
    pub fn markets(&self) -> Result<Vec<KnownMarket>, Error> {
        let mut rows = self.db.prepare(
            "SELECT name, source, max(time)
             FROM (SELECT market, id AS newest, max(day) FROM days GROUP BY market)
                 JOIN markets ON markets.id = market JOIN prices ON day = newest
             GROUP BY name, source ORDER BY name, source",
        )?;
        let mut rows = rows.query([])?;
        let mut markets: Vec<KnownMarket> = vec![];
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            if markets.last().is_none_or(|last| last.market.name() != name) {
                markets.push(KnownMarket {
                    market: Market::named(&name).ok_or(Error::Damaged)?,
                    sources: vec![],
                    newest: 0,
                });
            }
            if let Some(last) = markets.last_mut() {
                last.sources.push(row.get(1)?);
                last.newest = last.newest.max(row.get(2)?);
            }
        }
        Ok(markets)
    }

    /// The days that a market has prices from, the newest first. They're counted from 1970 in UTC.
    pub fn days(&self, market: &Market) -> Result<Vec<i64>, Error> {
        let days = self.day_ids(market, 0)?;
        Ok(days.into_iter().map(|(day, _)| day).collect())
    }

    /// What items cost on each day from `since` on, by item and then by day. Days are counted from 1970 in UTC. On the
    /// market's newest day, it's the newest price.
    pub fn daily(&self, market: &Market, items: &[u32], since: i64) -> Result<Vec<Saved>, Error> {
        let _held = self.hold()?;
        let mut find = self.db.prepare(FIND)?;
        let mut all = vec![];
        // A closing price on the first day could be the same one as the price before it
        for (_, id) in self.day_ids(market, since - 1)? {
            for &item in items {
                all.extend(prices_on(&mut find, id, item)?.first());
            }
        }
        Ok(self.one_a_day(all, since))
    }

    /// The same for every item of the market
    pub fn daily_of_all(&self, market: &Market, since: i64) -> Result<Vec<Saved>, Error> {
        let _held = self.hold()?;
        let mut find = self.db.prepare(
            "SELECT item, time, kind, quantity, price, source FROM prices WHERE day = ?1 ORDER BY item",
        )?;
        let mut all = vec![];
        for (_, id) in self.day_ids(market, since - 1)? {
            let prices = find.query_map([id], Saved::read)?;
            let prices: Vec<_> = prices.collect::<Result<_, _>>()?;
            let of_items = prices.chunk_by(|a, b| a.item == b.item);
            all.extend(of_items.filter_map(|prices| that_count(prices).max()));
        }
        Ok(self.one_a_day(all, since))
    }

    /// The last price of each of these items from before a day. One that had none yet is left out.
    pub fn before(&self, market: &Market, items: &[u32], day: i64) -> Result<Vec<Saved>, Error> {
        let _held = self.hold()?;
        let mut days = self.day_ids(market, 0)?;
        days.retain(|(other, _)| *other < day);
        let mut find = self.db.prepare(FIND)?;
        let mut all = vec![];
        for &item in items {
            all.extend(last_prices(&mut find, &days, item, self.midnight)?.first());
        }
        Ok(all)
    }

    /// Takes out a closing price if it could be the same one as the price before it.
    fn one_a_day(&self, mut prices: Vec<Saved>, since: i64) -> Vec<Saved> {
        prices.sort_unstable();
        prices.dedup_by(|price, before| price.may_be(before, self.midnight));
        prices.retain(|price| price.day() >= since);
        prices
    }

    /// What the app last knew about these items, in the same order. One that nobody has looked for is left out. If a
    /// source has seen the whole market without finding it, it wasn't for sale.
    pub fn now(&self, market: &Market, items: &[u32]) -> Result<Vec<Now>, Error> {
        let _held = self.hold()?;
        let days = self.day_ids(market, 0)?;
        let mut find = self.db.prepare(FIND)?;
        let mut complete = self.db.prepare(
            "SELECT time, source FROM scans
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND complete
             ORDER BY time DESC, source LIMIT 1",
        )?;
        let complete = complete.query_row([market.name()], |row| row.try_into());
        let complete: Option<(i64, Source)> = complete.optional()?;
        let mut without_levels = self.db.prepare(
            "SELECT time, source FROM levels
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND item = ?2 AND levels = '[]'
             ORDER BY time DESC, source LIMIT 1",
        )?;
        let mut doubt = self.db.prepare(
            "SELECT time, source, since, quantity FROM doubts
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND item = ?2
             ORDER BY time DESC, source LIMIT 1",
        )?;
        let mut all = vec![];
        for &item in items {
            let prices = last_prices(&mut find, &days, item, self.midnight)?;
            let mut look = prices.first().map(|last| {
                // A price for a whole day isn't a look. The newest day still has its looks, so if there are none, any
                // scan that day says more.
                let is_newest = days.first().is_some_and(|(day, _)| *day == last.day());
                let time = match last.kind {
                    Kind::Daily if is_newest => last.day() * DAY,
                    _ => last.time,
                };
                (time, last.source, State::Listed, last.quantity)
            });
            let key = (market.name(), item);
            let without_levels = without_levels.query_row(key, |row| row.try_into());
            let without_levels: Option<(i64, Source)> = without_levels.optional()?;
            // A price from the time of the scan is one that it found, or a closing price, which can be from after it.
            // But if a look at just this item found nobody selling it in the same minute, someone had bought the last
            // one.
            let seen = look.map(|(time, ..)| time);
            let gone = complete
                .filter(|(time, _)| seen.is_none_or(|seen| *time > seen))
                .max(without_levels.filter(|(time, _)| seen.is_none_or(|seen| *time >= seen)));
            look = gone
                .map(|(time, source)| (time, source, State::Gone, Some(0)))
                .or(look);
            let doubt = doubt.query_row(key, |row| row.try_into());
            let doubt: Option<(i64, Source, i64, Option<u32>)> = doubt.optional()?;
            // In a file, it's always about the newest look
            let seen = look.map(|(time, ..)| time);
            look = doubt
                .filter(|(time, ..)| seen.is_none_or(|seen| *time >= seen))
                .map(|(time, source, since, quantity)| {
                    (time, source, State::Doubted { since }, quantity)
                })
                .or(look);
            all.extend(look.map(|(time, source, state, quantity)| Now {
                item,
                state,
                source,
                time,
                quantity,
                prices,
            }));
        }
        Ok(all)
    }

    /// When each source last scanned a market. None of the prices from that scan may be left.
    pub fn last_scans(&self, market: &Market) -> Result<Vec<(Source, i64)>, Error> {
        let mut rows = self.db.prepare(
            "SELECT source, max(time) FROM scans
             WHERE market = (SELECT id FROM markets WHERE name = ?1) GROUP BY source",
        )?;
        let scans = rows.query_map([market.name()], |row| row.try_into())?;
        Ok(scans.collect::<Result<_, _>>()?)
    }

    /// The newest price levels that each source has for an item
    pub fn levels(&self, market: &Market, item: u32) -> Result<Vec<(Source, PriceLevels)>, Error> {
        let mut rows = self.db.prepare(
            "SELECT source, time, value ->> 0, value ->> 1
             FROM levels LEFT JOIN json_each(levels)
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND item = ?2
             ORDER BY source, key",
        )?;
        let mut rows = rows.query((market.name(), item))?;
        let mut found: Vec<(Source, PriceLevels)> = vec![];
        while let Some(row) = rows.next()? {
            let source = row.get(0)?;
            if found.last().is_none_or(|(last, _)| *last != source) {
                let (time, levels) = (row.get(1)?, vec![]);
                found.push((source, PriceLevels { item, time, levels }));
            }
            if let (Some((_, last)), Some(price)) = (found.last_mut(), row.get(2)?) {
                last.levels.push((price, row.get(3)?));
            }
        }
        Ok(found)
    }

    /// What to call an item: its name from an addon, or else from the built-in list. Without one, it's its number.
    pub fn name(&self, item: u32) -> Result<String, Error> {
        let name = "SELECT name FROM names WHERE item = ?1";
        let name = self.db.query_row(name, [item], |row| row.get(0));
        Ok(name.optional()?.unwrap_or_else(|| items::name(item)))
    }

    /// Every item that has a name, by its number
    pub fn names(&self) -> Result<BTreeMap<u32, String>, Error> {
        let built_in = items::BUILT_IN.map(|(item, name)| (item, name.to_owned()));
        let mut names = BTreeMap::from(built_in);
        let mut rows = self.db.prepare("SELECT item, name FROM names")?;
        for name in rows.query_map([], |row| row.try_into())? {
            let (item, name) = name?;
            names.insert(item, name);
        }
        Ok(names)
    }

    /// If the app has seen an item in any market, or the user has put it on a list. It may not have a name.
    pub fn knows(&self, item: u32) -> Result<bool, Error> {
        // SQLite would go through every price if it weren't told to go through the days
        let mut rows = self.db.prepare(
            "SELECT EXISTS (SELECT 1 FROM lists WHERE item = ?1) OR EXISTS
                 (SELECT 1 FROM days CROSS JOIN prices ON prices.day = days.id WHERE item = ?1)",
        )?;
        Ok(rows.query_row([item], |row| row.get(0))?)
    }

    /// The days that a market has prices from, `since` or later, and their numbers in the file. The newest comes first.
    fn day_ids(&self, market: &Market, since: i64) -> Result<Vec<(i64, i64)>, Error> {
        let mut rows = self.db.prepare(
            "SELECT day, id FROM days
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND day >= ?2
             ORDER BY day DESC",
        )?;
        let days = rows.query_map((market.name(), since), |row| row.try_into())?;
        Ok(days.collect::<Result<_, _>>()?)
    }

    /// The items on a list, in the order they were put there
    pub fn items_on(&self, list: List) -> Result<Vec<u32>, Error> {
        let mut rows = self
            .db
            .prepare("SELECT item FROM lists WHERE list = ?1 ORDER BY place")?;
        let items = rows.query_map([list as u8], |row| row.get(0))?;
        Ok(items.collect::<Result<_, _>>()?)
    }

    /// Puts an item at the end of a list, and takes it off the other one.
    pub fn put_on(&self, list: List, item: u32) -> Result<(), Error> {
        self.db.execute(
            "INSERT INTO lists (item, list) VALUES (?1, ?2)
             ON CONFLICT (item) DO UPDATE
             SET list = excluded.list, place = (SELECT max(place) + 1 FROM lists)
             WHERE list <> excluded.list",
            (item, list as u8),
        )?;
        Ok(())
    }

    /// Takes an item off the list it's on.
    pub fn take_off(&self, item: u32) -> Result<(), Error> {
        self.db
            .execute("DELETE FROM lists WHERE item = ?1", [item])?;
        Ok(())
    }

    pub fn setting(&self, name: &str) -> Result<Option<String>, Error> {
        let mut rows = self
            .db
            .prepare("SELECT value FROM settings WHERE name = ?1")?;
        Ok(rows.query_row([name], |row| row.get(0)).optional()?)
    }

    /// Saves a setting. Never the Undermine key, which belongs in the system's credential store.
    pub fn set(&self, name: &str, value: &str) -> Result<(), Error> {
        self.db.execute(
            "INSERT INTO settings (name, value) VALUES (?1, ?2)
             ON CONFLICT DO UPDATE SET value = excluded.value",
            [name, value],
        )?;
        Ok(())
    }

    /// Takes a setting away, so its default counts again.
    pub fn forget(&self, name: &str) -> Result<(), Error> {
        self.db
            .execute("DELETE FROM settings WHERE name = ?1", [name])?;
        Ok(())
    }

    pub fn files(&self) -> Result<Files, Error> {
        let mut files = Files::default();
        for file in own_files(&self.folder)? {
            if file.extension().is_some_and(|extension| extension == "db") {
                files.count += 1;
                files.size += fs::metadata(file)?.len();
            }
        }
        Ok(files)
    }

    /// Saves a copy of everything in a new file, as JSON. Undermine's prices aren't in it, because a copy could keep
    /// them for too long, and neither is where the game is.
    pub fn export(&self, path: &Path) -> Result<(), Error> {
        // It gets its real name when it's whole, because the app could be closed before that
        let part = path.with_added_extension("part");
        let copied = self.copy_to(&part).and_then(|()| {
            if path.try_exists()? {
                return Err(io::Error::from(ErrorKind::AlreadyExists).into());
            }
            Ok(fs::rename(&part, path)?)
        });
        if copied.is_err() {
            let _ = fs::remove_file(part);
        }
        copied
    }

    fn copy_to(&self, path: &Path) -> Result<(), Error> {
        let mut file = File::create(path)?;
        // Nothing new can be saved while it's read, and this can be a slow drive. So it's all read before it's written.
        file.write_all(&self.copy()?)?;
        // Not every network drive can say when a file is safe
        ignore(ErrorKind::Unsupported, file.sync_all())?;
        Ok(())
    }

    fn copy(&self) -> Result<Vec<u8>, Error> {
        let mut file = vec![];
        // So all of it is from one moment
        let tx = self.db.unchecked_transaction()?;
        let (watchlist, hidden, settings, names): (String, String, String, String) = tx.query_row(
            "SELECT (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?1),
                    (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?2),
                    (SELECT json_group_object(name, value ORDER BY name) FROM settings WHERE name <> ?3),
                    (SELECT json_group_object(item, name ORDER BY item) FROM names)",
            (List::Watchlist as u8, List::Hidden as u8, GAME_FOLDER),
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        write!(
            file,
            r#"{{
"about": "A copy of what Forever Trade Desk had saved. A price is an item's number, what it cost in copper, how many were listed, and when it was seen, if the source says. Days and times are in UTC. A doubt is when a source last saw a price that it didn't believe, since when, and how many were listed. A price level is a price, and how many cost that.",
"watchlist": {watchlist},
"hidden": {hidden},
"settings": {settings},
"names": {names}"#
        )?;

        // Rust writes a list of text the way JSON does
        let sources = format!("{:?}", Source::ALL.map(Source::name));
        for (list, rows) in [
            (
                "prices",
                "SELECT json_object('market', name, 'source', ?2 ->> (source - 1),
                     'day', date(days.day * 86400, 'unixepoch'),
                     'prices', json((SELECT json_group_array(json_array(item, price, quantity,
                                         iif(kind, strftime('%H:%M', time, 'unixepoch'), NULL)) ORDER BY item)
                                     FROM prices WHERE day = days.id AND source = used.source)))
                 FROM (SELECT DISTINCT day, source FROM prices) AS used
                     JOIN days ON days.id = used.day JOIN markets ON markets.id = market
                 WHERE source <> ?1 ORDER BY name, days.day, source",
            ),
            (
                "doubts",
                "SELECT json_object('market', name, 'source', ?2 ->> (source - 1), 'item', item,
                     'time', strftime('%Y-%m-%dT%H:%M:%SZ', time, 'unixepoch'),
                     'since', strftime('%Y-%m-%dT%H:%M:%SZ', since, 'unixepoch'), 'quantity', quantity)
                 FROM doubts JOIN markets ON markets.id = market
                 WHERE source <> ?1 ORDER BY name, source, item",
            ),
            (
                "levels",
                "SELECT json_object('market', name, 'source', ?2 ->> (source - 1), 'item', item,
                     'time', strftime('%Y-%m-%dT%H:%M:%SZ', time, 'unixepoch'), 'levels', json(levels))
                 FROM levels JOIN markets ON markets.id = market
                 WHERE source <> ?1 ORDER BY name, source, item",
            ),
            (
                "scans",
                "SELECT json_object('market', name, 'source', ?2 ->> (source - 1),
                     'time', strftime('%Y-%m-%dT%H:%M:%SZ', time, 'unixepoch'),
                     'complete', json(iif(complete, 'true', 'false')))
                 FROM scans JOIN markets ON markets.id = market
                 WHERE source <> ?1 ORDER BY name, source, complete",
            ),
        ] {
            write!(file, ",\n\"{list}\": [")?;
            let mut rows = tx.prepare(rows)?;
            let mut rows = rows.query((Source::Undermine as u8, &sources))?;
            let mut separator = "\n";
            while let Some(row) = rows.next()? {
                write!(file, "{separator}{}", row.get::<_, String>(0)?)?;
                separator = ",\n";
            }
            write!(file, "\n]")?;
        }
        writeln!(file, "\n}}")?;
        Ok(file)
    }

    /// Does this instead of waiting for another program, and gives up at once.
    #[cfg(test)]
    pub fn instead_of_waiting(&mut self, mut what: impl FnMut() + Send + 'static) {
        let no_more = move |_| {
            what();
            false
        };
        self.db.busy_handler(Some(no_more)).unwrap();
    }
}

/// The saved data, in the app's own folder
pub fn file(folder: &Path) -> PathBuf {
    folder.join(format!("{NAME}.db"))
}

/// Where SQLite keeps what it needs to undo a change that was cut short
fn journal(file: &Path) -> PathBuf {
    let mut path = file.as_os_str().to_owned();
    path.push("-journal");
    path.into()
}

fn ignore(kind: ErrorKind, result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == kind => Ok(()),
        result => result,
    }
}

/// Adds prices to a market, and says how many are new.
fn add_prices(
    tx: &Transaction,
    market: i64,
    prices: impl Iterator<Item = Saved>,
) -> Result<usize, Error> {
    // By day, with what's already saved
    let mut days: BTreeMap<_, Vec<(Saved, bool)>> = BTreeMap::new();
    for price in prices {
        days.entry(price.day()).or_default().push((price, false));
    }
    // Until now, this was the newest day. It may be over.
    let last = "SELECT max(day) FROM days WHERE market = ?1";
    let last: Option<i64> = tx.query_row(last, [market], |row| row.get(0))?;
    if let Some(last) = last {
        days.entry(last).or_default();
    }
    let newest = days.keys().max().copied();

    let mut id = tx.prepare("SELECT id FROM days WHERE market = ?1 AND day = ?2")?;
    let mut start = tx.prepare("INSERT INTO days (market, day) VALUES (?1, ?2)")?;
    let mut find = tx.prepare(
        "SELECT item, time, kind, quantity, price, source FROM prices
         WHERE day = ?1 AND item BETWEEN ?2 AND ?3",
    )?;
    let mut remove = tx
        .prepare("DELETE FROM prices WHERE day = ?1 AND item = ?2 AND source = ?3 AND kind = ?4")?;
    let mut put = tx.prepare(
        "INSERT INTO prices (day, item, time, kind, quantity, price, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let mut new = 0;
    for (day, mut prices) in days {
        let id = match id.query_row((market, day), |row| row.get(0)).optional()? {
            Some(id) => id,
            None => start.insert((market, day))?,
        };
        // When a day ends, every item can have too many. Otherwise only these can, and the other ones needn't be read.
        let items = prices.iter().map(|(price, _)| price.item);
        let (from, to) = if Some(day) == last && last != newest {
            (Some(0), Some(u32::MAX))
        } else {
            (items.clone().min(), items.max())
        };
        for saved in find.query_map((id, from, to), Saved::read)? {
            prices.push((saved?, true));
        }
        // Each item has one price from a day that's over. On the newest day, it has one from each source, and another
        // for Undermine's daily price, which has to wait until the day is over.
        let place = |price: &Saved| {
            let is_daily = price.kind == Kind::Daily;
            let of_source = (Some(day) == newest).then_some((price.source, is_daily));
            (price.item, of_source)
        };
        prices.sort_by_key(|(price, is_saved)| (place(price), Reverse((*price, *is_saved))));
        for prices in prices.chunk_by(|(a, _), (b, _)| place(a) == place(b)) {
            for (price, _) in prices[1..].iter().filter(|(_, is_saved)| *is_saved) {
                remove.execute((id, price.item, price.source as u8, price.kind as u8))?;
            }
            if let (stays, false) = prices[0] {
                let Saved {
                    item,
                    time,
                    kind,
                    quantity,
                    price,
                    source,
                } = stays;
                new += put.execute((id, item, time, kind as u8, quantity, price, source as u8))?;
            }
        }
    }
    Ok(new)
}

/// Keeps the newest doubt about each item.
fn add_doubts(
    tx: &Transaction,
    market: i64,
    source: Source,
    doubts: &[Doubt],
) -> Result<(), Error> {
    let mut add = tx.prepare(
        "INSERT INTO doubts (market, source, item, time, since, quantity) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT DO UPDATE SET time = excluded.time, since = excluded.since, quantity = excluded.quantity
         WHERE (excluded.time, excluded.since, ifnull(excluded.quantity, -1)) > (time, since, ifnull(quantity, -1))",
    )?;
    for doubt in doubts {
        let Doubt {
            item,
            time,
            since,
            quantity,
        } = doubt;
        add.execute((market, source as u8, item, time, since, quantity))?;
    }
    Ok(())
}

/// Keeps the newest price levels of each item.
fn add_levels(
    tx: &Transaction,
    market: i64,
    source: Source,
    all: &[PriceLevels],
) -> Result<(), Error> {
    let mut add = tx.prepare(
        "INSERT INTO levels (market, source, item, time, levels) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT DO UPDATE SET time = excluded.time, levels = excluded.levels
         WHERE (excluded.time, excluded.levels) > (time, levels)",
    )?;
    for PriceLevels { item, time, levels } in all {
        let levels: Vec<_> = levels
            .iter()
            .map(|(price, quantity)| format!("[{price},{quantity}]"))
            .collect();
        add.execute((
            market,
            source as u8,
            item,
            time,
            format!("[{}]", levels.join(",")),
        ))?;
    }
    Ok(())
}

/// Keeps the newest scan, and the newest one that saw everything.
fn add_scans(tx: &Transaction, market: i64, source: Source, scans: &[Scan]) -> Result<(), Error> {
    let mut add = tx.prepare(
        "INSERT INTO scans (market, source, complete, time) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET time = excluded.time WHERE excluded.time > time",
    )?;
    for scan in scans {
        add.execute((market, source as u8, scan.complete, scan.time))?;
    }
    Ok(())
}

impl Saved {
    /// The day it's from, counted from 1970 in UTC
    pub fn day(&self) -> i64 {
        self.time.div_euclid(DAY)
    }

    /// If the source says when it saw this. Otherwise it only says the day.
    pub fn has_time(&self) -> bool {
        self.kind != Kind::Daily && !self.is_guess()
    }

    /// The time to take its date from. A closing price always counts from a time on its own date here. A price for a
    /// whole day has the middle of that, which is on the same date nearly everywhere.
    pub fn dated(&self) -> i64 {
        match self.kind {
            Kind::Daily => self.day() * DAY + DAY / 2,
            Kind::Closing | Kind::Seen => self.time,
        }
    }

    /// If it's a closing price without a scan, so nobody knows its time
    fn is_guess(&self) -> bool {
        self.kind == Kind::Closing && self.time % DAY == 0
    }

    /// If it's a guess, and could be the same price as the one before it. That one is from an earlier day in UTC, but
    /// both are from the same date here. What Undermine saw is never the same one.
    fn may_be(&self, before: &Self, midnight: i64) -> bool {
        let is_same_date = date(self.time, midnight) == date(before.time, midnight);
        let is_addons = before.source != Source::Undermine;
        self.is_guess() && self.item == before.item && is_same_date && is_addons
    }

    fn read(row: &Row) -> rusqlite::Result<Self> {
        let price = row.get(4)?;
        if price <= 0 {
            // The table refuses that, so the file is damaged. Nothing can be compared with a price of 0.
            return Err(rusqlite::Error::IntegralValueOutOfRange(4, price));
        }
        Ok(Self {
            item: row.get(0)?,
            time: row.get(1)?,
            kind: row.get(2)?,
            quantity: row.get(3)?,
            price,
            source: row.get(5)?,
        })
    }
}

/// The date by this computer's clock, counted from 1970. `midnight` is as in `Storage`.
fn date(time: i64, midnight: i64) -> i64 {
    (time - midnight).div_euclid(DAY)
}

/// What an item cost on a day
const FIND: &str = "SELECT item, time, kind, quantity, price, source FROM prices
                    WHERE day = ?1 AND item = ?2";

/// What each source last saw an item for on a day, the newest first
fn prices_on(find: &mut Statement, day: i64, item: u32) -> Result<Vec<Saved>, Error> {
    let prices = find.query_map((day, item), Saved::read)?;
    let prices: Vec<_> = prices.collect::<Result<_, _>>()?;
    let mut prices: Vec<_> = that_count(&prices).copied().collect();
    prices.sort_unstable_by_key(|price| Reverse(*price));
    Ok(prices)
}

/// The prices of an item that count on a day. If it was also seen that day, the day isn't over, and Undermine's price
/// for all of it has to wait.
fn that_count(prices: &[Saved]) -> impl Iterator<Item = &Saved> {
    let mut prices_seen = prices.iter().filter(|price| price.kind != Kind::Daily);
    let was_seen = prices_seen.any(|price| !price.is_guess());
    let counts = move |price: &&Saved| !was_seen || price.kind != Kind::Daily;
    prices.iter().filter(counts)
}

/// What each source last saw an item for, on the newest of these days that has a price. The newest comes first.
fn last_prices(
    find: &mut Statement,
    days: &[(i64, i64)],
    item: u32,
    midnight: i64,
) -> Result<Vec<Saved>, Error> {
    let mut days = days.iter();
    let mut last = vec![];
    while last.is_empty()
        && let Some((_, id)) = days.next()
    {
        last = prices_on(find, *id, item)?;
    }
    if let (Some(price), Some((_, id))) = (last.first(), days.next()) {
        let before = prices_on(find, *id, item)?;
        if before
            .first()
            .is_some_and(|before| price.may_be(before, midnight))
        {
            last = before;
        }
    }
    Ok(last)
}

impl FromSql for Source {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let number = value.as_i64()?;
        let source = Self::ALL
            .into_iter()
            .find(|source| *source as i64 == number);
        source.ok_or(FromSqlError::OutOfRange(number))
    }
}

impl FromSql for Kind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let number = value.as_i64()?;
        let kind = [Self::Closing, Self::Seen, Self::Daily]
            .into_iter()
            .find(|kind| *kind as i64 == number);
        kind.ok_or(FromSqlError::OutOfRange(number))
    }
}

/// Why the saved data can't be opened, read or changed. It never holds a path, or anything that was saved.
#[derive(Debug)]
pub enum Error {
    /// A file or folder can't be made, moved or deleted
    System(io::Error),
    /// It isn't the app's saved data, or not all of it is
    Damaged,
    /// Another program is busy with it
    InUse,
    /// A newer version of the app has changed it
    Newer,
    /// Anything else SQLite can't do, such as write to a full disk
    Database(ffi::Error),
}

impl Error {
    /// If there's no room left on the drive. Starting again with a new file wouldn't help then.
    pub fn is_full(&self) -> bool {
        match self {
            Self::System(error) => error.kind() == ErrorKind::StorageFull,
            Self::Database(error) => error.code == ErrorCode::DiskFull,
            _ => false,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System(error) => error.fmt(f),
            Self::Damaged => write!(f, "It's damaged."),
            Self::InUse => write!(f, "Another program is using it."),
            Self::Newer => write!(f, "It's from a newer version of the app."),
            // SQLite's own words are for programmers
            Self::Database(error) => match error.code {
                ErrorCode::ReadOnly | ErrorCode::PermissionDenied => {
                    write!(f, "It can't be changed.")
                }
                ErrorCode::CannotOpen => write!(f, "It can't be opened."),
                ErrorCode::DiskFull => write!(f, "The drive is full."),
                ErrorCode::SystemIoFailure => write!(f, "The drive can't read or write it."),
                _ => write!(f, "SQLite stopped with error {}.", error.extended_code),
            },
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::System(error)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        // The message can hold the path, so only the code is kept
        match error.sqlite_error() {
            Some(error) => match error.code {
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt => Self::Damaged,
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Self::InUse,
                _ => Self::Database(*error),
            },
            // It has something the app never saves
            None => Self::Damaged,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::slice;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::clock::Clock;
    use crate::fair_price;
    use crate::forever_trading;
    use crate::market::MarketReport;
    use crate::test_folder::Folder;
    use crate::test_zone;

    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const MIDNIGHT: i64 = 20_000 * DAY;

    fn here() -> Market {
        Market::named("eu-normal-alliance").unwrap()
    }

    fn elsewhere() -> Market {
        Market::named("us-pvp-horde").unwrap()
    }

    fn price(item: u32, time: i64, price: i64, quantity: impl Into<Option<u32>>) -> Price {
        Price {
            item,
            time,
            kind: Kind::Seen,
            price,
            quantity: quantity.into(),
        }
    }

    /// As the storage gives it back
    fn saved(source: Source, price: Price) -> Saved {
        Saved {
            item: price.item,
            time: price.time,
            kind: price.kind,
            quantity: price.quantity,
            price: price.price,
            source,
        }
    }

    /// That price as Undermine's for the whole day
    fn whole_day(price: Price) -> Price {
        Price {
            kind: Kind::Daily,
            ..price
        }
    }

    fn report(market: MarketReport) -> Report {
        Report {
            markets: [(here(), market)].into(),
            ..Report::default()
        }
    }

    fn prices(prices: impl Into<Vec<Price>>) -> Report {
        report(MarketReport {
            prices: prices.into(),
            ..MarketReport::default()
        })
    }

    fn scan(time: i64, complete: bool) -> Report {
        report(MarketReport {
            scans: vec![Scan { time, complete }],
            ..MarketReport::default()
        })
    }

    /// A closing price in a file with these scans
    fn closing(price: Price, scans: impl IntoIterator<Item = i64>) -> Report {
        let scans = scans.into_iter();
        report(MarketReport {
            prices: vec![Price {
                kind: Kind::Closing,
                ..price
            }],
            scans: scans
                .map(|time| Scan {
                    time,
                    complete: false,
                })
                .collect(),
            ..MarketReport::default()
        })
    }

    fn in_the_other_market(report: Report) -> Report {
        let markets = report.markets.into_values();
        Report {
            markets: markets.map(|market| (elsewhere(), market)).collect(),
            ..Report::default()
        }
    }

    fn doubt(item: u32, time: i64, since: i64) -> Report {
        report(MarketReport {
            doubts: vec![Doubt {
                item,
                time,
                since,
                quantity: Some(9),
            }],
            ..MarketReport::default()
        })
    }

    fn levels(item: u32, time: i64, levels: &[(i64, u32)]) -> PriceLevels {
        PriceLevels {
            item,
            time,
            levels: levels.to_vec(),
        }
    }

    /// For the tests that save the most. It doesn't wait for the drive, or they'd hold up the others.
    fn open_fast(folder: &Path) -> Storage {
        let storage = Storage::open(folder).unwrap();
        storage
            .db
            .pragma_update(None, "synchronous", "off")
            .unwrap();
        storage
    }

    #[test]
    fn a_day_keeps_each_sources_newest_price_until_it_is_over() {
        let folder = Folder::new("sources");
        let mut storage = Storage::open(&folder.0).unwrap();
        let look = |hour| price(2589, MIDNIGHT + hour * HOUR, 100 + hour, 1);
        let [one, two, three, four] = Source::ALL;
        for (source, first, second) in [(one, 3, 1), (two, 2, 4), (three, 0, 2), (four, 1, 0)] {
            assert_eq!(storage.add(source, prices([look(first)])).unwrap(), 1);
            let new = storage.add(source, prices([look(second)])).unwrap();
            assert_eq!(new, usize::from(second > first));
        }
        let newest = [(two, 4), (one, 3), (three, 2), (four, 1)];
        let newest = newest.map(|(source, hour)| saved(source, look(hour)));
        let now = |storage: &Storage| storage.now(&here(), &[2589]).unwrap().remove(0);
        assert_eq!(now(&storage).prices, newest);
        assert_eq!(storage.daily(&here(), &[2589], 0).unwrap(), newest[..1]);
        assert_eq!(count(&storage), 4);

        // In another market, it's already the next day
        let next = prices([price(4306, MIDNIGHT + DAY, 100, 1)]);
        storage.add(one, in_the_other_market(next.clone())).unwrap();
        assert_eq!(count(&storage), 5);
        // Now it is here too
        storage.add(one, next).unwrap();
        assert_eq!(count(&storage), 3);
        assert_eq!(now(&storage).prices, newest[..1]);
        assert_eq!(storage.daily(&here(), &[2589], 0).unwrap(), newest[..1]);
        assert_eq!(storage.daily(&elsewhere(), &[2589], 0).unwrap(), []);
    }

    #[test]
    fn a_finished_day_has_undermines_daily_price_or_else_the_newest() {
        let folder = Folder::new("finished");
        let (addon, undermine) = (Source::ForeverTrading, Source::Undermine);
        let look = |hour| price(2589, MIDNIGHT + hour * HOUR, 100 + hour, 1);
        let early = (addon, look(10));
        let late = (undermine, look(20));
        let whole = (
            undermine,
            whole_day(price(2589, MIDNIGHT + 5 * HOUR, 50, 7)),
        );
        let next = (addon, price(4306, MIDNIGHT + DAY, 100, 1));
        let undermines = Saved {
            time: MIDNIGHT + DAY - 1,
            ..saved(undermine, whole.1)
        };
        let latest = saved(undermine, late.1);
        for (n, (all, expected, left)) in [
            (vec![early, late, whole, next], undermines, 2),
            (vec![early, late, next], latest, 2),
            // It isn't over yet
            (vec![early, late, whole], latest, 3),
            (vec![early, whole], saved(addon, early.1), 2),
            (vec![whole], undermines, 1),
        ]
        .into_iter()
        .enumerate()
        {
            for (m, order) in orders(&all).into_iter().enumerate() {
                let mut storage = open_fast(&folder.0.join(format!("{n}-{m}")));
                for (source, price) in &order {
                    storage.add(*source, prices([*price])).unwrap();
                }
                let found = storage.daily(&here(), &[2589], 0).unwrap();
                assert_eq!(found, [expected], "{order:?}");
                assert_eq!(
                    storage.now(&here(), &[2589]).unwrap()[0].prices[0],
                    expected
                );
                assert_eq!(count(&storage), left, "{order:?}");
            }
        }
    }

    #[test]
    fn a_price_that_was_replaced_never_comes_back() {
        let folder = Folder::new("replaced");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let addon = Source::ForeverTrading;
        let days = [0, 1, 2].map(|day| price(2589, MIDNIGHT + day * DAY, 100, 1));
        let addons = report(MarketReport {
            prices: vec![
                Price {
                    kind: Kind::Closing,
                    ..days[0]
                },
                Price {
                    kind: Kind::Closing,
                    ..days[1]
                },
                days[2],
            ],
            // Of the first day, it has lost the last scan
            scans: vec![Scan {
                time: days[1].time + 20 * HOUR,
                complete: false,
            }],
            ..MarketReport::default()
        });
        let undermines = days.map(|day| Price { price: 90, ..day });
        let undermines = prices([
            whole_day(undermines[0]),
            whole_day(undermines[1]),
            Price {
                time: days[2].time + HOUR,
                ..undermines[2]
            },
        ]);
        assert_eq!(storage.add(addon, addons.clone()).unwrap(), 3);
        assert_eq!(storage.add(Source::Undermine, undermines).unwrap(), 3);
        let daily = |storage: &Storage| storage.daily(&here(), &[2589], 0).unwrap();
        let before = daily(&storage);
        assert_eq!(
            before.iter().map(|day| day.price).collect::<Vec<_>>(),
            [90; 3]
        );
        assert_eq!(storage.add(addon, addons).unwrap(), 0);
        assert_eq!(daily(&storage), before);
    }

    #[test]
    fn at_the_same_time_the_price_with_more_listed_stays_or_else_the_higher_one() {
        let folder = Folder::new("two-prices");
        let mut storage = Storage::open(&folder.0).unwrap();
        // The second of each two stays
        let pairs = [
            [(200, None), (100, Some(1))],
            [(200, Some(4)), (100, Some(5))],
            [(100, Some(5)), (200, Some(5))],
            [(100, None), (200, None)],
        ];
        for (item, pair) in (1..).zip(pairs) {
            let [goes, stays] = pair.map(|(copper, listed)| price(item, MIDNIGHT, copper, listed));
            for (n, (source, batches, new)) in (1..).zip([
                (Source::ForeverTrading, vec![vec![goes, stays]], 1),
                (Source::Auctionator, vec![vec![stays, goes]], 1),
                (
                    Source::Undermine,
                    vec![vec![goes], vec![stays], vec![goes]],
                    2,
                ),
            ]) {
                let add = |batch| storage.add(source, prices(batch)).unwrap();
                assert_eq!(batches.into_iter().map(add).sum::<usize>(), new);
                let found = storage.now(&here(), &[item]).unwrap().remove(0).prices;
                assert!(found.contains(&saved(source, stays)), "{found:?}");
                assert_eq!(found.len(), n);
            }
        }
    }

    #[test]
    fn daily_prices_go_by_item_then_day() {
        let folder = Folder::new("sorted");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::Auctionator;
        let sorted = [(1, 0), (1, 1), (2, 0), (2, 1)];
        let sorted = sorted.map(|(item, day)| price(item, MIDNIGHT + day * DAY, 100, 1));
        for price in sorted.iter().rev() {
            storage.add(source, prices([*price])).unwrap();
        }
        let found = storage.daily(&here(), &[2, 1], 0).unwrap();
        assert_eq!(found, sorted.map(|price| saved(source, price)));
    }

    #[test]
    fn the_last_price_before_a_day_can_be_from_long_ago() {
        let folder = Folder::new("before");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let source = Source::ForeverTrading;
        let day = |day| MIDNIGHT + day * DAY;
        let all = [(1, 0), (1, 200), (2, 201), (3, 201), (3, 202), (4, 202)];
        let all = all.map(|(item, on)| price(item, day(on), 100 + on, 1));
        storage.add(source, prices(all)).unwrap();
        let before = |storage: &Storage, on| {
            let found = storage.before(&here(), &[4, 3, 2, 1], MIDNIGHT / DAY + on);
            let found = found.unwrap().into_iter();
            found
                .map(|price| (price.item, price.price - 100))
                .collect::<Vec<_>>()
        };
        assert_eq!(before(&storage, 0), []);
        assert_eq!(before(&storage, 200), [(1, 0)]);
        assert_eq!(before(&storage, 201), [(1, 200)]);
        assert_eq!(before(&storage, 202), [(3, 201), (2, 201), (1, 200)]);
        let all = [(4, 202), (3, 202), (2, 201), (1, 200)];
        assert_eq!(before(&storage, 203), all);
        assert_eq!(storage.before(&elsewhere(), &[1], i64::MAX).unwrap(), []);

        // A closing price without its scan can be the same one as what was seen on that date. In America, that's the
        // day before in UTC.
        storage.midnight = 8 * HOUR;
        let look = price(5, day(200) + 9 * HOUR, 300, 1);
        storage.add(source, prices([look])).unwrap();
        let close = closing(price(5, day(200), 7, 1), []);
        storage.add(source, close).unwrap();
        let found = storage.before(&here(), &[5], MIDNIGHT / DAY + 202);
        assert_eq!(found.unwrap(), [saved(source, look)]);
    }

    #[test]
    fn what_is_held_stays_the_same_until_it_is_dropped() {
        let folder = Folder::new("held");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        let first = price(1, MIDNIGHT, 100, 1);
        storage.add(source, prices([first])).unwrap();
        let mut other = Storage::open(&folder.0).unwrap();
        other.db.busy_timeout(Duration::ZERO).unwrap();
        let second = || prices([price(1, MIDNIGHT + 1, 200, 1)]);

        let held = storage.hold().unwrap();
        let read = || storage.now(&here(), &[1]).unwrap()[0].prices[0].price;
        assert_eq!(read(), 100);
        assert!(matches!(other.add(source, second()), Err(Error::InUse)));
        assert_eq!(read(), 100);
        // Holding it twice does nothing
        assert!(storage.hold().unwrap().is_none());
        assert!(matches!(other.add(source, second()), Err(Error::InUse)));
        drop(held);
        assert_eq!(other.add(source, second()).unwrap(), 1);
        assert_eq!(read(), 200);
    }

    #[test]
    fn a_price_that_cannot_be_right_means_that_the_file_is_damaged() {
        let folder = Folder::new("no-price-is-0");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        storage
            .add(source, prices([price(1, MIDNIGHT, 100, 1)]))
            .unwrap();
        for price in [0, -1] {
            // The table refuses it, so only damage can do that
            let damage = format!("UPDATE prices SET price = {price}");
            assert!(storage.db.execute(&damage, []).is_err());
            let ignoring = "ignore_check_constraints";
            storage.db.pragma_update(None, ignoring, true).unwrap();
            storage.db.execute(&damage, []).unwrap();
            storage.db.pragma_update(None, ignoring, false).unwrap();
            let is_damaged = |error| matches!(error, Some(Error::Damaged));
            assert!(is_damaged(storage.now(&here(), &[1]).err()));
            assert!(is_damaged(storage.daily(&here(), &[1], 0).err()));
            assert!(is_damaged(storage.daily_of_all(&here(), 0).err()));
        }
    }

    #[test]
    fn a_day_has_the_last_price_before_midnight_utc() {
        let folder = Folder::new("days");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 8 * HOUR; // in America, it's all one afternoon
        let first = price(2589, MIDNIGHT - 100, 1, 1);
        let last = price(2589, MIDNIGHT - 1, 2, 1);
        let next = price(2589, MIDNIGHT, 3, 1);
        let source = Source::ForeverTrading;
        storage.add(source, prices([next, last, first])).unwrap();
        // The last scan of that date was after midnight UTC, so its price counts beside the one from before
        let date = price(4306, MIDNIGHT - DAY, 3, 1);
        let before = price(4306, MIDNIGHT - 1, 2, 1);
        storage.add(source, prices([before])).unwrap();
        storage.add(source, closing(date, [MIDNIGHT + 1])).unwrap();
        for item in [2589, 4306] {
            let since = |day| {
                let days = storage.daily(&here(), &[item], day).unwrap();
                days.iter().map(|day| day.price).collect::<Vec<_>>()
            };
            assert_eq!(since(0), [2, 3]);
            assert_eq!(since(MIDNIGHT / DAY), [3]);
            assert_eq!(since(MIDNIGHT / DAY + 1), []);
        }
    }

    #[test]
    fn a_closing_price_counts_for_the_utc_day_of_its_last_scan() {
        let folder = Folder::new("closing");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        // All in hours: when midnight is here, the scans by this computer's clock, and when it counts in UTC
        for (item, (midnight, scans, hour)) in (1..).zip([
            // America: from the afternoon on, it's the next day in UTC
            (8, &[0, 15][..], 23),
            (8, &[16, 15], 24),
            (8, &[], 24), // the start of the next day is the best guess
            (5, &[], 24),
            (0, &[23], 23),
            (0, &[], 0),
            // Europe and Asia: at first, it's still the day before
            (-1, &[0], -1),
            (-1, &[0, 1], 0),
            (-1, &[], 0),
            (-9, &[0, 8], -1),
            (-9, &[8, 9], 0),
            (-9, &[], 0),
        ]) {
            storage.midnight = midnight * HOUR;
            let price = price(item, MIDNIGHT + i64::from(item) * 10 * DAY, 100, 1);
            let start = price.time + midnight * HOUR;
            // Exactly midnight UTC stands for a guess, so a scan then counts as a second later
            let later = i64::from(!scans.is_empty() && hour % 24 == 0);
            let scans = scans.iter().map(|hour| start + hour * HOUR);
            // These two are from other days
            let scans = [start - 1].into_iter().chain(scans).chain([start + DAY]);
            let file = closing(price, scans);
            // And this one is from another file
            let other = scan(start + 23 * HOUR, true);
            for add in [other.clone(), file, other] {
                storage.add(source, add).unwrap();
            }
            let expected = Saved {
                time: price.time + hour * HOUR + later,
                kind: Kind::Closing,
                ..saved(source, price)
            };
            let found = storage.daily(&here(), &[item], 0).unwrap();
            assert_eq!(found, [expected], "{midnight} {item}");
            // Here, it always has the date that the addon gave it
            let dated = date(found[0].dated(), storage.midnight);
            assert_eq!(dated, price.time / DAY, "{midnight} {item}");
        }
    }

    #[test]
    fn a_day_closes_with_the_price_from_the_file_with_the_last_scan() {
        let folder = Folder::new("accounts");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let source = Source::ForeverTrading;
        // Someone plays on two accounts. The third file has lost its scans from that day.
        let files = [
            (100, 50, Some(10 * HOUR)),
            (80, 5, Some(22 * HOUR)),
            (120, 99, None),
        ];
        for (item, order) in (1..).zip(orders(&files)) {
            for (copper, listed, scan) in order.clone() {
                let price = price(item, MIDNIGHT, copper, listed);
                let file = closing(price, scan.map(|time| MIDNIGHT + time));
                storage.add(source, file).unwrap();
            }
            let found = storage.daily(&here(), &[item], 0).unwrap();
            let expected = Saved {
                kind: Kind::Closing,
                ..saved(source, price(item, MIDNIGHT + 22 * HOUR, 80, 5))
            };
            assert_eq!(found, [expected], "{order:?}");
        }
    }

    #[test]
    fn a_scan_at_midnight_utc_is_not_a_guess() {
        let folder = Folder::new("exactly-midnight");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 8 * HOUR;
        let source = Source::ForeverTrading;
        let look = price(2589, MIDNIGHT + 20 * HOUR, 100, 1);
        let close = closing(price(2589, MIDNIGHT, 80, 1), [MIDNIGHT + DAY]);
        for new in [prices([look]), close] {
            storage.add(source, new).unwrap();
        }
        let days = storage.daily(&here(), &[2589], 0).unwrap();
        assert_eq!(
            days.iter().map(|day| day.price).collect::<Vec<_>>(),
            [100, 80]
        );
    }

    #[test]
    fn a_closing_price_can_be_from_after_the_last_scan() {
        let folder = Folder::new("after");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let last = MIDNIGHT + 20 * HOUR;
        let mut state = |new| {
            storage.add(Source::ForeverTrading, new).unwrap();
            storage.now(&here(), &[2589]).unwrap()[0].state
        };
        // From another player, for example. The addon's own scan didn't find it, but that may have been too early.
        let price = closing(price(2589, MIDNIGHT, 100, 1), [last]);
        assert_eq!(state(price), State::Listed);
        assert_eq!(state(scan(last, true)), State::Listed);
        assert_eq!(state(scan(last + MINUTE, true)), State::Gone);
    }

    #[test]
    fn a_closing_price_gives_way_to_what_its_scan_saw() {
        let folder = Folder::new("last");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let scan = MIDNIGHT + 10 * HOUR;
        let look = |time, copper| prices([price(2589, time, copper, 7)]);
        let closes = |copper| closing(price(2589, MIDNIGHT, copper, 9), [scan]);
        let mut last = |new| {
            storage.add(Source::ForeverTrading, new).unwrap();
            let last = storage.daily(&here(), &[2589], 0).unwrap();
            assert_eq!(last, storage.now(&here(), &[2589]).unwrap()[0].prices);
            (last.len(), last[0].price, last[0].quantity.unwrap())
        };
        assert_eq!(last(closes(80)), (1, 80, 9));
        assert_eq!(last(look(scan - MINUTE, 90)), (1, 80, 9));
        // The addon has the most that were listed that day, and the scan has how many there were at the end
        assert_eq!(last(look(scan, 80)), (1, 80, 7));
        assert_eq!(last(closes(80)), (1, 80, 7));
        assert_eq!(last(look(scan + MINUTE, 90)), (1, 90, 7));
        assert_eq!(last(closes(80)), (1, 90, 7));
    }

    #[test]
    fn a_closing_price_says_nothing_new_if_its_time_is_known() {
        let folder = Folder::new("known-time");
        let mut storage = Storage::open(&folder.0).unwrap();
        // This date goes from hour 8 to hour 32
        storage.midnight = 8 * HOUR;
        let at = |hour| MIDNIGHT + hour * HOUR;
        for (item, looks, scan, close, expected) in [
            // It was gone when the last scan came, which was on the next day in UTC
            (1, &[(20, 100)][..], 27, 100, &[(20, 100)][..]),
            // Someone sold it again after the last scan
            (2, &[(20, 100), (25, 120)], 23, 120, &[(20, 100), (25, 120)]),
            // The last look isn't there with its time
            (3, &[(20, 100)], 27, 80, &[(20, 100), (27, 80)]),
            // That look is from the date before
            (4, &[(7, 100)], 27, 100, &[(7, 100), (27, 100)]),
            (5, &[], 27, 100, &[(27, 100)]),
        ] {
            let mut report = closing(price(item, MIDNIGHT, close, 1), [at(scan)]);
            let looks = looks
                .iter()
                .map(|(hour, copper)| price(item, at(*hour), *copper, 1));
            for market in report.markets.values_mut() {
                market.prices.extend(looks.clone());
                // The same look at another item
                market.prices.push(price(99, at(20), 100, 1));
            }
            storage.add(Source::ForeverTrading, report).unwrap();
            let days = storage.daily(&here(), &[item], 0).unwrap();
            let days = days.iter().map(|day| (day.time, day.price));
            let expected = expected.iter().map(|(hour, copper)| (at(*hour), *copper));
            assert!(days.eq(expected), "{item}");
        }
    }

    #[test]
    fn a_closing_price_never_counts_beside_another_one_from_its_date() {
        let folder = Folder::new("twice");
        let mut storage = open_fast(&folder.0);
        let source = Source::ForeverTrading;
        for (n, midnight) in (0..).zip(-14..=12) {
            storage.midnight = midnight * HOUR;
            let date = MIDNIGHT + n * 10 * DAY;
            let start = date + storage.midnight;
            let items: Vec<_> = (1..=24).collect();
            // One item for each hour of that date
            let looks = items.iter().zip(0..);
            let looks = looks.map(|(item, hour)| price(*item, start + hour * HOUR, 100, 1));
            let looks: Vec<_> = looks.collect();
            let closes = looks.iter().map(|look| Price {
                time: date,
                kind: Kind::Closing,
                ..*look
            });
            storage
                .add(source, prices(closes.collect::<Vec<_>>()))
                .unwrap();
            let since = date / DAY - 1;
            let alone = storage.daily(&here(), &items, since).unwrap();
            assert_eq!(alone.len(), 24);
            let is_that_date = |price: &Saved| (start..start + DAY).contains(&price.time);
            assert!(alone.iter().all(is_that_date), "{midnight}");

            storage.add(source, prices(looks.clone())).unwrap();
            let looks: Vec<_> = looks.iter().map(|look| saved(source, *look)).collect();
            for since in since..since + 4 {
                let mut expected = looks.clone();
                expected.retain(|look| look.day() >= since);
                let found = storage.daily(&here(), &items, since).unwrap();
                assert_eq!(found, expected, "{midnight}");
            }
            for (now, look) in storage.now(&here(), &items).unwrap().iter().zip(looks) {
                assert_eq!(now.prices, [look], "{midnight}");
            }

            // The date before is another day
            let before = price(25, start - 1, 90, 1);
            let both = closing(price(25, date, 100, 1), []);
            for new in [prices([before]), both] {
                storage.add(source, new).unwrap();
            }
            let both = storage.daily(&here(), &[25], since).unwrap();
            assert_eq!(
                both.iter().map(|day| day.price).collect::<Vec<_>>(),
                [90, 100]
            );
            assert_eq!(storage.now(&here(), &[25]).unwrap()[0].prices, both[1..]);
        }
    }

    #[test]
    fn a_closing_price_counts_after_what_undermine_saw_the_day_before() {
        let folder = Folder::new("after-undermines");
        let mut storage = open_fast(&folder.0);
        for (item, midnight) in (1..).zip(-14..=12) {
            storage.midnight = midnight * HOUR;
            let close = closing(price(item, MIDNIGHT, 100, 1), []);
            storage.add(Source::ForeverTrading, close).unwrap();
            let alone = storage.daily(&here(), &[item], 0).unwrap();
            let before = price(item, alone[0].time - 1, 90, None);
            for before in [before, whole_day(before)] {
                storage.add(Source::Undermine, prices([before])).unwrap();
                let both = storage.daily(&here(), &[item], 0).unwrap();
                assert_eq!(both, [saved(Source::Undermine, before), alone[0]]);
                assert_eq!(storage.now(&here(), &[item]).unwrap()[0].prices, alone);
            }
        }
    }

    #[test]
    fn a_guess_does_not_hold_back_undermines_price_for_the_day() {
        let folder = Folder::new("guess");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 8 * HOUR;
        let (addon, undermine) = (Source::ForeverTrading, Source::Undermine);
        // Both are from the same date here, so they can be the same price
        let look = price(2589, MIDNIGHT + 20 * HOUR, 100, 1);
        let close = closing(price(2589, MIDNIGHT, 100, 1), []);
        let next = whole_day(price(2589, MIDNIGHT + 2 * DAY - 1, 90, 5));
        for (source, new) in [
            (addon, prices([look])),
            (addon, close),
            (undermine, prices([next])),
        ] {
            storage.add(source, new).unwrap();
        }
        let days = storage.daily(&here(), &[2589], 0).unwrap();
        assert_eq!(days, [saved(addon, look), saved(undermine, next)]);
        let now = &storage.now(&here(), &[2589]).unwrap()[0];
        assert_eq!(now.prices[0], days[1]);
    }

    /// In the west of America, clocks go back an hour on 1 November 2026. ForeverTrading's days don't change. They
    /// start at 8:00 UTC all year, and until then that's 1 a.m.
    #[test]
    fn no_day_is_counted_twice_when_clocks_change() {
        let folder = Folder::new("clocks");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 8 * HOUR;
        let source = Source::ForeverTrading;
        let first = 1_793_491_200; // 1 November, midnight UTC
        // Half past midnight, when it's still the addon's 31 October. Then 9 p.m., now an hour later in UTC.
        let scans = [first + 7 * HOUR + 30 * MINUTE, first + DAY + 5 * HOUR];
        for (n, time) in (0..).zip(scans) {
            // The addon's file has a price as the newest one, and a day later as a closing one, with the most that were
            // listed that day
            let seen = price(2589, time, 100 + n, 1);
            let last = price(2589, first + (n - 1) * DAY, 100 + n, 9);
            storage.add(source, prices([seen])).unwrap();
            storage.add(source, closing(last, scans)).unwrap();
            let days = storage.daily(&here(), &[2589], 0).unwrap();
            assert_eq!(days.len(), n as usize + 1);
            assert_eq!(days.last(), Some(&saved(source, seen)));
        }
    }

    #[test]
    fn a_day_with_ten_scans_counts_once_in_the_fair_price() {
        let folder = Folder::new("ten-scans");
        let mut storage = Storage::open(&folder.0).unwrap();
        // The days are worth 50, 70 and 60, and today is 500. If each scan counted, it would be 70.
        let scans = [10, 90, 20, 90, 30, 90, 40, 90, 90, 70];
        let scans = (0..)
            .zip(scans)
            .map(|(hour, copper)| (DAY + hour * HOUR, copper));
        let days = [(0, 50), (2 * DAY, 60), (3 * DAY, 500)];
        let looks = scans
            .chain(days)
            .map(|(time, copper)| price(2589, MIDNIGHT + time, copper, 1));
        let looks: Vec<_> = looks.collect();
        storage.add(Source::ForeverTrading, prices(looks)).unwrap();
        let days = storage.daily(&here(), &[2589], 0).unwrap();
        let days: Vec<_> = (0..).zip(days.iter().map(|day| day.price)).collect();
        assert_eq!(fair_price::on(3, &days), Some(60));
    }

    #[test]
    fn midnight_is_when_it_is_on_this_computer() {
        let test = "storage::tests::midnight_is_when_it_is_on_this_computer";
        let zones = ["EST5EDT", "UTC0", "CET-1CEST"];
        let Some(zone) = test_zone::each(test, &zones) else {
            return;
        };
        let hours = match zone {
            "EST5EDT" => 5,
            "UTC0" => 0,
            _ => -1,
        };
        let folder = Folder::new("midnight");
        let midnight = Storage::open(&folder.0).unwrap().midnight;
        assert_eq!(midnight, hours * HOUR);
    }

    #[test]
    fn a_price_for_a_whole_day_has_the_date_of_that_day() {
        let test = "storage::tests::a_price_for_a_whole_day_has_the_date_of_that_day";
        // From Hawaii to Sydney
        let zones = ["HST10", "UTC0", "JST-9", "AES-10"];
        if test_zone::each(test, &zones).is_none() {
            return;
        }
        // Undermine's price is saved with the last second of its day
        let price = Price {
            kind: Kind::Daily,
            ..price(2589, MIDNIGHT + DAY - 1, 90, 3)
        };
        let price = saved(Source::Undermine, price);
        let date = Clock::stopped(price.time).day(price.dated());
        assert_eq!((price.day(), date), (MIDNIGHT / DAY, MIDNIGHT / DAY));
    }

    #[test]
    fn the_newest_look_counts_whichever_source_made_it() {
        let folder = Folder::new("now");
        let mut storage = Storage::open(&folder.0).unwrap();
        let (one, two) = (Source::ForeverTrading, Source::Auctionator);
        let at = |minutes| MIDNIGHT + minutes * MINUTE;
        let looks = [(0, 100, 7), (8, 90, 3), (9, 80, 3)];
        let [first, second, third] = looks.map(|(m, copper, n)| price(2589, at(m), copper, n));
        let full_scan = |minutes| scan(at(minutes), true);
        let found = |item, minutes, found: &[_]| {
            report(MarketReport {
                levels: vec![levels(item, at(minutes), found)],
                ..MarketReport::default()
            })
        };
        let doubt = |item, minutes, since| doubt(item, at(minutes), at(since));

        let listed = |source, price: Price| {
            let (time, quantity) = (price.time, price.quantity);
            (State::Listed, source, time, quantity, saved(source, price))
        };
        let gone = |source, minutes| {
            let last = saved(one, first);
            (State::Gone, source, at(minutes), Some(0), last)
        };
        let doubted = |source, minutes, since, last| {
            let state = State::Doubted { since: at(since) };
            (state, source, at(minutes), Some(9), saved(one, last))
        };
        for (source, new, expected) in [
            (one, prices([first]), listed(one, first)),
            (one, full_scan(0), listed(one, first)), // the one that found it
            (one, scan(at(1), false), listed(one, first)), // it may have missed some
            // These say nothing about it
            (one, in_the_other_market(full_scan(9)), listed(one, first)),
            (
                one,
                in_the_other_market(doubt(2589, 9, 9)),
                listed(one, first),
            ),
            (
                one,
                in_the_other_market(found(2589, 9, &[])),
                listed(one, first),
            ),
            (one, found(4306, 9, &[]), listed(one, first)),
            (one, doubt(4306, 9, 9), listed(one, first)),
            (one, found(2589, -1, &[]), listed(one, first)),
            (one, doubt(2589, -1, -1), listed(one, first)),
            // Someone buys the last ones in the same minute
            (one, found(2589, 0, &[]), gone(one, 0)),
            (one, found(2589, 1, &[(100, 7)]), listed(one, first)),
            // Nobody sells it any more
            (one, full_scan(3), gone(one, 3)),
            (one, full_scan(2), gone(one, 3)), // from an older file
            (two, full_scan(2), gone(one, 3)),
            (two, full_scan(4), gone(two, 4)),
            // Then someone does, for so little that it's doubted
            (one, doubt(2589, 5, 3), doubted(one, 5, 3, first)),
            (one, doubt(2589, 5, 4), doubted(one, 5, 4, first)), // whichever comes first
            (one, doubt(2589, 5, 3), doubted(one, 5, 4, first)),
            (one, full_scan(5), doubted(one, 5, 4, first)), // the one that found it
            (one, doubt(2589, 4, 4), doubted(one, 5, 4, first)), // from an older file
            (two, doubt(2589, 4, 3), doubted(one, 5, 4, first)),
            (one, found(2589, 6, &[]), gone(one, 6)),
            (two, found(2589, 7, &[]), gone(two, 7)),
            (two, doubt(2589, 7, 7), doubted(two, 7, 7, first)),
            // The price was believed, until a scan in the same minute
            (one, prices([second]), listed(one, second)),
            (one, doubt(2589, 8, 8), doubted(one, 8, 8, second)),
            (two, prices([third]), listed(two, third)),
        ] {
            storage.add(source, new).unwrap();
            let now = storage.now(&here(), &[2589]).unwrap();
            let [now] = &now[..] else { panic!("{now:?}") };
            let last = now.prices[0];
            let found = (now.state, now.source, now.time, now.quantity, last);
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn an_item_that_never_had_a_price_can_be_gone_or_doubted() {
        let folder = Folder::new("never");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        let at = |minutes| MIDNIGHT + minutes * MINUTE;
        let now = |storage: &Storage, item| {
            let mut now = storage.now(&here(), &[item]).unwrap();
            assert!(now.iter().all(|now| now.prices.is_empty()));
            now.pop().map(|now| (now.state, now.time, now.quantity))
        };
        // These say nothing about it
        let other = prices([price(1, at(0), 100, 1)]);
        for new in [
            other,
            scan(at(1), false),
            in_the_other_market(scan(at(1), true)),
            in_the_other_market(doubt(2589, at(1), at(1))),
        ] {
            storage.add(source, new).unwrap();
            assert_eq!(now(&storage, 2589), None);
        }
        // A whole scan didn't find it, and then one did
        storage.add(source, scan(at(2), true)).unwrap();
        let gone = |minutes| Some((State::Gone, at(minutes), Some(0)));
        assert_eq!(now(&storage, 2589), gone(2));
        storage.add(source, doubt(2589, at(2), at(2))).unwrap();
        let doubted = Some((State::Doubted { since: at(2) }, at(2), Some(9)));
        assert_eq!(now(&storage, 2589), doubted);
        storage.add(source, scan(at(3), true)).unwrap();
        assert_eq!(now(&storage, 2589), gone(3));

        // Nobody was selling it when the player looked for it
        let none = report(MarketReport {
            levels: vec![levels(2589, at(1), &[])],
            ..MarketReport::default()
        });
        let mut storage = Storage::open(&folder.0.join("other")).unwrap();
        storage.add(source, none).unwrap();
        assert_eq!(now(&storage, 2589), gone(1));
        assert_eq!(now(&storage, 1), None);
        // A look at just this one found its first price, and that's doubted
        storage.add(source, doubt(1, at(2), at(2))).unwrap();
        assert_eq!(now(&storage, 1), doubted);
    }

    #[test]
    fn a_look_or_a_scan_says_more_than_the_price_for_that_whole_day() {
        let folder = Folder::new("not-a-look");
        let mut storage = Storage::open(&folder.0).unwrap();
        let (addon, undermine) = (Source::ForeverTrading, Source::Undermine);
        let at = |hour| MIDNIGHT + hour * HOUR;
        let whole = whole_day(price(2589, at(24) - 1, 90, 50));
        let look = price(2589, at(14), 95, 3);
        let doubted = State::Doubted { since: at(12) };
        for (source, new, state, time, last) in [
            (undermine, prices([whole]), State::Listed, at(0), whole),
            (addon, scan(at(-1), true), State::Listed, at(0), whole),
            (addon, scan(at(10), true), State::Gone, at(10), whole),
            (addon, doubt(2589, at(12), at(12)), doubted, at(12), whole),
            (addon, prices([look]), State::Listed, at(14), look),
            // Once the day is over, that look is gone, and nobody knows what the scans found
            (
                addon,
                prices([price(4306, at(24), 1, 1)]),
                State::Listed,
                at(24) - 1,
                whole,
            ),
        ] {
            storage.add(source, new).unwrap();
            let now = &storage.now(&here(), &[2589]).unwrap()[0];
            assert_eq!((now.state, now.time), (state, time));
            let source = if last == look { addon } else { undermine };
            assert_eq!(now.prices, [saved(source, last)]);
        }
    }

    #[test]
    fn a_source_can_say_that_an_item_is_gone_or_doubted_without_a_price_of_its_own() {
        let folder = Folder::new("no-price");
        for source in Source::ALL {
            let mut storage = Storage::open(&folder.0.join(source.name())).unwrap();
            // It had one yesterday, but Undermine's for that day has replaced it
            let yesterday = price(2589, MIDNIGHT - HOUR, 100, 7);
            let today = price(4306, MIDNIGHT, 100, 7);
            storage.add(source, prices([yesterday])).unwrap();
            let undermines = prices([whole_day(yesterday), today]);
            storage.add(Source::Undermine, undermines).unwrap();
            let last = Saved {
                time: MIDNIGHT - 1,
                ..saved(Source::Undermine, whole_day(yesterday))
            };
            let time = MIDNIGHT + MINUTE;
            let doubted = State::Doubted { since: time };
            for (new, state, quantity) in [
                (Report::default(), State::Listed, Some(7)),
                (scan(time, true), State::Gone, Some(0)),
                (doubt(2589, time, time), doubted, Some(9)),
            ] {
                storage.add(source, new).unwrap();
                let now = storage.now(&here(), &[2589]).unwrap().remove(0);
                let is_listed = state == State::Listed;
                let expected = Now {
                    item: 2589,
                    state,
                    source: if is_listed { last.source } else { source },
                    time: if is_listed { last.time } else { time },
                    quantity,
                    prices: vec![last],
                };
                assert_eq!(now, expected);
            }
        }
    }

    #[test]
    fn the_last_scans_are_known_when_none_of_their_prices_are_left() {
        let folder = Folder::new("scans");
        let mut storage = Storage::open(&folder.0).unwrap();
        let (addon, undermine) = (Source::ForeverTrading, Source::Undermine);
        let at = |hour| MIDNIGHT + hour * HOUR;
        let mut file = scan(at(20), true);
        let market = file.markets.get_mut(&here()).unwrap();
        market.prices.push(price(2589, at(20), 100, 1));
        market.scans.extend([21, 19].map(|hour| Scan {
            time: at(hour),
            complete: false,
        }));
        storage.add(addon, file).unwrap();
        storage.add(undermine, scan(at(30), true)).unwrap();
        storage.add(undermine, scan(at(25), false)).unwrap();
        let whole = whole_day(price(2589, MIDNIGHT, 90, 1));
        let next = price(2589, at(30), 90, 1);
        storage.add(undermine, prices([whole, next])).unwrap();
        let prices = storage.daily(&here(), &[2589], 0).unwrap();
        assert!(prices.iter().all(|price| price.source == undermine));
        let scans = storage.last_scans(&here()).unwrap();
        assert_eq!(scans, [(addon, at(21)), (undermine, at(30))]);
        assert_eq!(storage.last_scans(&elsewhere()).unwrap(), []);
    }

    #[test]
    fn a_market_has_the_days_and_sources_of_its_prices() {
        let folder = Folder::new("markets");
        let mut storage = Storage::open(&folder.0).unwrap();
        assert_eq!(storage.markets().unwrap(), []);
        let (addon, undermine) = (Source::ForeverTrading, Source::Undermine);
        let at = |hour| MIDNIGHT + hour * HOUR;
        // The older day doesn't count, and neither does a market without a price
        let old = price(1, at(1), 100, 1);
        let new = [
            price(1, at(50), 100, 1),
            price(2, at(51), 100, 1),
            price(3, at(49), 100, 1),
        ];
        storage.add(Source::Auctionator, prices([old])).unwrap();
        storage.add(addon, prices(new)).unwrap();
        storage.add(undermine, prices([new[0]])).unwrap();
        let mut other = scan(at(90), true);
        let empty = other.markets.remove(&here()).unwrap();
        other.markets.insert(elsewhere(), empty);
        storage.add(addon, other).unwrap();
        let known = KnownMarket {
            market: here(),
            sources: vec![addon, undermine],
            newest: at(51),
        };
        assert_eq!(storage.markets().unwrap(), slice::from_ref(&known));
        let days = [MIDNIGHT / DAY + 2, MIDNIGHT / DAY];
        assert_eq!(storage.days(&here()).unwrap(), days);
        assert_eq!(storage.days(&elsewhere()).unwrap(), []);

        let mut other = prices([old]);
        let price = other.markets.remove(&here()).unwrap();
        other.markets.insert(elsewhere(), price);
        storage.add(undermine, other).unwrap();
        let other = KnownMarket {
            market: elsewhere(),
            sources: vec![undermine],
            newest: at(1),
        };
        assert_eq!(storage.markets().unwrap(), [known, other]);
    }

    #[test]
    fn only_the_newest_price_levels_stay() {
        let folder = Folder::new("levels");
        let mut storage = Storage::open(&folder.0).unwrap();
        let old = levels(2589, MIDNIGHT, &[(95, 12), (100, 28)]);
        let new = levels(
            2589,
            MIDNIGHT + MINUTE,
            &[(95, 1), (1_234_567_890, u32::MAX)],
        );
        let empty = levels(2589, MIDNIGHT + 2 * MINUTE, &[]);
        let other = levels(4306, MIDNIGHT, &[(7, 1)]);
        let (one, two) = (Source::ForeverTrading, Source::GoonbergTerminal);
        for (source, levels) in [
            (one, vec![old.clone(), other]),
            (one, vec![new.clone()]),
            (one, vec![old.clone()]),
            (two, vec![empty.clone(), old]),
        ] {
            let levels = report(MarketReport {
                levels,
                ..MarketReport::default()
            });
            storage.add(source, levels).unwrap();
        }
        let found = storage.levels(&here(), 2589).unwrap();
        assert_eq!(found, [(one, new), (two, empty)]);
        assert_eq!(storage.levels(&here(), 13468).unwrap(), []);
    }

    #[test]
    fn an_item_has_a_name_or_else_its_number() {
        let folder = Folder::new("names");
        let mut storage = Storage::open(&folder.0).unwrap();
        let names = |names: &[(u32, &str)]| Report {
            names: names
                .iter()
                .map(|(item, name)| (*item, (*name).into()))
                .collect(),
            ..Report::default()
        };
        assert_eq!(storage.name(14047).unwrap(), "Runecloth"); // built in
        assert_eq!(storage.name(12345).unwrap(), "Item 12345");
        let source = Source::ForeverTrading;
        storage
            .add(source, names(&[(14047, "Old name"), (1, "Same name")]))
            .unwrap();
        storage
            .add(source, names(&[(14047, "New name"), (2, "Same name")]))
            .unwrap();
        let all = [14047, 1, 2, 3].map(|item| storage.name(item).unwrap());
        assert_eq!(all, ["New name", "Same name", "Same name", "Item 3"]);

        // All of them at once. The one without a name isn't there.
        let names = storage.names().unwrap();
        assert_eq!(names.len(), items::BUILT_IN.len() + 2);
        for (item, name) in names {
            assert_eq!(storage.name(item).unwrap(), name);
        }
    }

    #[test]
    fn nobodys_name_is_saved() {
        let private = [
            "chars", "inv", "owned", "recipes", "journal", "peers", "sales", "listed",
        ];
        let private = private.map(|table| {
            format!(
                r#"["{table}"] = {{
[2589] = "Marked",
["Marked-Realm"] = {{
["by"] = "Marked",
[1] = "Marked",
}},
}},
"#
            )
        });
        let private = private.concat();
        let file = format!(
            r#"ForeverTradingDB = {{
{private}["names"] = {{
["enUS"] = {{
[2589] = "Linen Cloth",
}},
}},
["realms"] = {{
["eu-normal-Alliance"] = {{
{private}["meta"] = {{
["lastPeerFrom"] = "Marked-Realm",
}},
["today"] = {{
[2589] = "1yr,2i,2s,2i,2n,rs,14,xjiu",
}},
}},
}},
}}
"#
        );
        let folder = Folder::new("private");
        let mut storage = Storage::open(&folder.0).unwrap();
        let report = forever_trading::read(file.as_bytes(), 1_800_000_000).unwrap();
        assert!(!format!("{report:?}").contains("Marked"));
        assert_eq!(storage.add(Source::ForeverTrading, report).unwrap(), 1);
        let copy = everything(&storage);
        drop(storage);
        let saved = fs::read(super::file(&folder.0)).unwrap();
        for saved in [copy, String::from_utf8_lossy(&saved).into()] {
            assert!(saved.contains("Linen Cloth"));
            assert!(!saved.contains("Marked"));
        }
    }

    #[test]
    fn prices_from_an_unknown_server_count_once_the_addon_has_named_it() {
        let folder = Folder::new("unknown");
        let mut storage = Storage::open(&folder.0).unwrap();
        let mut last_prices = |realms: &[(&str, &str)]| {
            let realms = realms.iter().map(|(name, days)| {
                format!("[\"{name}\"] = {{\n[\"days\"] = {{\n[2589] = \"{days}\",\n}},\n}},\n")
            });
            let realms: String = realms.collect();
            let file = format!("ForeverTradingDB = {{\n[\"realms\"] = {{\n{realms}}},\n}}\n");
            let report = forever_trading::read(file.as_bytes(), 1_800_000_000).unwrap();
            storage.add(Source::ForeverTrading, report).unwrap();
            let days = storage.daily(&here(), &[2589], 0).unwrap();
            days.iter().map(|day| day.price).collect::<Vec<_>>()
        };
        // Both have the second day
        let unknown = ("?-Alliance", "1yn,2s,2s,2s,2s,1,1;1yo,2s,2s,2s,2s,1,1;");
        let known = ("eu-normal-Alliance", "1yo,2i,2i,2i,2i,1,1;");
        assert_eq!(last_prices(&[unknown, known]), [90]);
        let joined = "1yn,2s,2s,2s,2s,1,1;1yo,2i,2i,2i,2i,1,1;";
        assert_eq!(last_prices(&[(known.0, joined)]), [100, 90]);
    }

    #[test]
    fn the_order_files_come_in_changes_nothing() {
        let mut numbers = Numbers(1);
        let mut files: Vec<_> = (0..40)
            .map(|n| (Source::ALL[n % 4], Report::default()))
            .collect();
        for _ in 0..2_000 {
            // Few enough choices that many are for the same item and time, and don't agree
            let item = 1 + numbers.below(3) as u32;
            let date = MIDNIGHT + numbers.below(3) as i64 * DAY;
            let time = date + numbers.below(4) as i64 * DAY / 5;
            let quantity = numbers.below(4).checked_sub(1).map(|n| n as u32);
            let price = price(item, time, 1 + numbers.below(4) as i64, quantity);
            let market = [here(), elsewhere()][numbers.below(2)].clone();
            let file = &mut files[numbers.below(40)].1;
            let file = file.markets.entry(market).or_default();
            match numbers.below(8) {
                0 => file.scans.push(Scan {
                    time,
                    complete: numbers.below(4) == 0,
                }),
                1 => {
                    let some = vec![(price.price, 1); numbers.below(3)];
                    file.levels.push(levels(item, time, &some));
                }
                2 => file.doubts.push(Doubt {
                    item,
                    time,
                    since: time - numbers.below(2) as i64 * MINUTE,
                    quantity,
                }),
                3 | 4 => file.prices.push(Price {
                    time: date,
                    kind: Kind::Closing,
                    ..price
                }),
                5 => file.prices.push(whole_day(price)),
                _ => file.prices.push(price),
            }
        }

        let folder = Folder::new("order");
        let mut first = [None, None, None];
        for run in 0..9 {
            let mut storage = open_fast(&folder.0.join(run.to_string()));
            // In Asia, England and America
            storage.midnight = [-9, 0, 8][run % 3] * HOUR;
            let first = &mut first[run % 3];
            for (source, file) in &files {
                storage.add(*source, file.clone()).unwrap();
            }
            let result = || {
                let markets = [here(), elsewhere()].map(|market| {
                    let items = [1, 2, 3];
                    let levels = items.map(|item| storage.levels(&market, item).unwrap());
                    let daily = storage.daily(&market, &items, 0).unwrap();
                    for since in [0, MIDNIGHT / DAY + 1] {
                        let some = storage.daily(&market, &items, since).unwrap();
                        assert_eq!(storage.daily_of_all(&market, since).unwrap(), some);
                    }
                    (daily, storage.now(&market, &items).unwrap(), levels)
                });
                (everything(&storage), markets)
            };
            assert_eq!(result(), result());
            assert_eq!(result(), *first.get_or_insert_with(result));
            if run % 3 == 2 {
                numbers.shuffle(&mut files);
            }
        }
    }

    #[test]
    fn adding_something_again_changes_nothing() {
        let folder = Folder::new("again");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        let mut all: Vec<_> = (1..500).map(|n| price(n, MIDNIGHT, 100, n)).collect();
        // One day before that has a scan here, and another one has none
        let closes = |n: u32| Price {
            kind: Kind::Closing,
            ..price(n, MIDNIGHT - (2 + i64::from(n % 3)) * DAY, 100, n)
        };
        all.extend((1..500).map(closes));
        let time = MIDNIGHT;
        let mut whole = report(MarketReport {
            prices: all.clone(),
            doubts: vec![Doubt {
                item: 1,
                time,
                since: time,
                quantity: None,
            }],
            levels: vec![levels(1, time, &[(100, 1)])],
            scans: vec![
                Scan {
                    time: MIDNIGHT - 2 * DAY + HOUR,
                    complete: false,
                },
                Scan {
                    time,
                    complete: false,
                },
                Scan {
                    time,
                    complete: true,
                },
            ],
        });
        whole.names.insert(1, "Name".into());
        let other = in_the_other_market(prices(&all[..1]));
        whole.markets.extend(other.markets);
        assert_eq!(storage.add(source, whole.clone()).unwrap(), 2 * 499 + 1);

        let before = fs::read(file(&folder.0)).unwrap();
        for again in [whole, prices(&all[400..]), scan(time, false)] {
            assert_eq!(storage.add(source, again).unwrap(), 0);
        }
        let after = fs::read(file(&folder.0)).unwrap();
        assert!(after == before, "it wrote something");

        // One that's new, and one that's better known than before
        let new = [price(1_000, MIDNIGHT, 100, 1), price(2, MIDNIGHT, 100, 3)];
        assert_eq!(storage.add(source, prices(new)).unwrap(), 2);
    }

    #[test]
    fn a_price_that_cannot_be_right_keeps_the_rest_out() {
        let folder = Folder::new("wrong");
        let mut storage = Storage::open(&folder.0).unwrap();
        let before = everything(&storage);
        for wrong in [
            price(2, MIDNIGHT + 1, 0, 1),
            price(2, MIDNIGHT * 1_000, 100, 1), // in milliseconds
            price(2, -1, 100, 1),
        ] {
            let mut report = prices([price(1, MIDNIGHT, 100, 1), wrong]);
            report.names.insert(1, "Name".into());
            assert!(storage.add(Source::ForeverTrading, report).is_err());
            assert_eq!(everything(&storage), before, "{wrong:?}");
        }
    }

    #[test]
    fn an_item_is_on_one_list_and_goes_to_the_end_of_it() {
        let folder = Folder::new("lists");
        let storage = Storage::open(&folder.0).unwrap();
        let lists = || {
            let items = |list| storage.items_on(list).unwrap();
            (items(List::Watchlist), items(List::Hidden))
        };
        for item in [3, 1, 2] {
            storage.put_on(List::Watchlist, item).unwrap();
        }
        assert_eq!(lists(), (vec![3, 1, 2], vec![]));
        storage.put_on(List::Watchlist, 3).unwrap(); // it's there already
        assert_eq!(lists(), (vec![3, 1, 2], vec![]));
        storage.put_on(List::Hidden, 1).unwrap();
        storage.put_on(List::Hidden, 3).unwrap();
        assert_eq!(lists(), (vec![2], vec![1, 3]));
        storage.put_on(List::Watchlist, 1).unwrap();
        assert_eq!(lists(), (vec![2, 1], vec![3]));
        storage.take_off(2).unwrap();
        storage.take_off(3).unwrap();
        assert_eq!(lists(), (vec![1], vec![]));
    }

    #[test]
    fn lists_and_settings_survive_a_restart() {
        let folder = Folder::new("restart");
        let storage = Storage::open(&folder.0).unwrap();
        storage.put_on(List::Watchlist, 14047).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.put_on(List::Hidden, 13468).unwrap();
        storage.set("market", "us-pvp-horde").unwrap();
        storage.set("market", "eu-normal-alliance").unwrap();
        storage.set("limit", "5").unwrap();
        // The second time, it's gone already
        storage.forget("limit").unwrap();
        storage.forget("limit").unwrap();
        drop(storage);

        let storage = Storage::open(&folder.0).unwrap();
        assert_eq!(storage.items_on(List::Watchlist).unwrap(), [14047, 2589]);
        assert_eq!(storage.items_on(List::Hidden).unwrap(), [13468]);
        let market = storage.setting("market").unwrap();
        assert_eq!(market.unwrap(), "eu-normal-alliance");
        assert_eq!(storage.setting("limit").unwrap(), None);
    }

    #[test]
    fn every_file_it_keeps_counts() {
        let folder = Folder::new("files");
        drop(Storage::open(&folder.0).unwrap());
        // A copy that the user saved there isn't one of them
        fs::write(folder.0.join("forever-trade-desk-2026-12-27.json"), "{}").unwrap();
        let size = |path: PathBuf| fs::metadata(path).unwrap().len();
        // Neither is what SQLite needs while it changes the file
        let files = |storage: Storage| {
            fs::write(journal(&file(&folder.0)), "").unwrap();
            storage.files().unwrap()
        };
        let first = Files {
            count: 1,
            size: size(file(&folder.0)),
        };
        assert!(first.size > 0);
        assert_eq!(files(Storage::open(&folder.0).unwrap()), first);
        let both = Files {
            count: 2,
            size: 2 * first.size,
        };
        assert_eq!(files(Storage::open_new(&folder.0).unwrap()), both);
    }

    #[test]
    fn a_file_that_was_read_is_remembered_with_its_prices() {
        let folder = Folder::new("files");
        let mut storage = Storage::open(&folder.0).unwrap();
        let file = |modified, size| AddonFile {
            source: Source::ForeverTrading,
            modified,
            size,
        };
        let one = || prices([price(1, HOUR, 100, 1), price(2, HOUR, 100, 1)]);
        assert_eq!(storage.add_file(file(5, 9), one(), 100).unwrap(), 2);
        // Another account's file, at the same time
        let other = prices([price(3, HOUR, 100, 1)]);
        assert_eq!(storage.add_file(file(5, 8), other, 100).unwrap(), 1);
        let updates = |storage: &Storage| -> Vec<_> {
            let updates = storage.updates().unwrap().into_iter();
            updates.map(|last| (last.time, last.prices)).collect()
        };
        assert_eq!(updates(&storage), [(100, 3)]);

        // Nothing new isn't an update, but a later price is
        assert_eq!(storage.add_file(file(6, 9), one(), 200).unwrap(), 0);
        assert_eq!(updates(&storage), [(100, 3)]);
        let later = prices([price(1, 2 * HOUR, 100, 1)]);
        assert_eq!(storage.add_file(file(7, 9), later, 300).unwrap(), 1);
        assert_eq!(updates(&storage), [(300, 1)]);

        let read = [file(5, 8), file(5, 9), file(6, 9), file(7, 9)];
        assert_eq!(storage.files_read().unwrap(), read);
        // One that wasn't read stays that way
        let there = [file(7, 9), file(5, 8), file(8, 8)];
        storage.forget_files_but(&there).unwrap();
        assert_eq!(storage.files_read().unwrap(), [file(5, 8), file(7, 9)]);

        // A new version of the app reads them again
        let older = "UPDATE files SET version = '0.0.1' WHERE size = 8";
        storage.db.execute(older, []).unwrap();
        assert_eq!(storage.files_read().unwrap(), [file(7, 9)]);
        assert_eq!(storage.add_file(file(5, 8), one(), 400).unwrap(), 0);
        assert_eq!(storage.files_read().unwrap(), [file(5, 8), file(7, 9)]);
        storage.db.execute(older, []).unwrap();
        storage.forget_files_but(&there).unwrap();
        let left = "SELECT count(*) FROM files";
        let left: u8 = storage.db.query_row(left, [], |row| row.get(0)).unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn the_watchlist_starts_with_what_the_addon_has() {
        let folder = Folder::new("watched");
        let start = MIDNIGHT;
        // Reads a file that the game saved so many seconds after the start, and `read` seconds after it
        let add = |storage: &mut Storage, saved: i64, read: i64, items: &[u32]| {
            let file = AddonFile {
                source: Source::ForeverTrading,
                modified: (start + saved) * 1_000_000_000,
                size: 1,
            };
            let watched = Report {
                watched: items.to_vec(),
                ..Report::default()
            };
            storage.add_file(file, watched, start + read).unwrap();
        };
        let on = |storage: &Storage| storage.items_on(List::Watchlist).unwrap();

        let mut storage = Storage::open(&folder.0.join("1")).unwrap();
        storage.put_on(List::Hidden, 7).unwrap();
        // Two accounts' files, in one update
        add(&mut storage, -DAY, 0, &[5, 7, 3]);
        add(&mut storage, -9 * DAY, 0, &[3, 9]);
        assert_eq!(on(&storage), [5, 3, 9]);
        // After that, each keeps its own
        storage.take_off(3).unwrap();
        add(&mut storage, HOUR, HOUR, &[3, 1]);
        assert_eq!(on(&storage), [5, 9]);
        for item in [5, 9] {
            storage.take_off(item).unwrap();
        }
        add(&mut storage, 2 * HOUR, 2 * HOUR, &[3, 1]);
        assert_eq!(on(&storage), []);
        // A new version of the app reads the old files again, and the clock may have been put back
        for later in [DAY, -1] {
            add(&mut storage, -DAY, later, &[5, 7, 3]);
            assert_eq!(on(&storage), []);
        }

        // At the start, another program was using the second one, and the game was still saving the third. It doesn't
        // matter if the first one has a time that hasn't come yet.
        let mut storage = Storage::open(&folder.0.join("2")).unwrap();
        add(&mut storage, 9 * DAY, 0, &[5]);
        add(&mut storage, SAVING, SAVING, &[3]);
        add(&mut storage, -DAY, DAY - 1, &[9]);
        add(&mut storage, SAVING + 1, SAVING + 1, &[1]);
        assert_eq!(on(&storage), [5, 3, 9]);

        // The addon had none at first
        let mut storage = Storage::open(&folder.0.join("3")).unwrap();
        add(&mut storage, -DAY, 0, &[]);
        add(&mut storage, HOUR, HOUR, &[1]);
        assert_eq!(on(&storage), []);

        // The user had already started one, and then took it all off
        let mut storage = Storage::open(&folder.0.join("4")).unwrap();
        storage.put_on(List::Watchlist, 2).unwrap();
        add(&mut storage, -DAY, 0, &[1]);
        assert_eq!(on(&storage), [2]);
        storage.take_off(2).unwrap();
        add(&mut storage, -DAY, 0, &[1]);
        assert_eq!(on(&storage), []);
    }

    #[test]
    fn a_copy_has_everything_but_undermines_prices() {
        let folder = Folder::new("copy");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let time = MIDNIGHT + 13 * HOUR + 56 * MINUTE;
        let closing = Price {
            kind: Kind::Closing,
            ..price(2589, MIDNIGHT - DAY, 120, None)
        };
        let mut report = report(MarketReport {
            prices: vec![price(4306, time, 80, 2), price(2589, time, 124, 1), closing],
            doubts: vec![Doubt {
                item: 2589,
                time,
                since: time - MINUTE,
                quantity: Some(9),
            }],
            levels: vec![
                levels(4306, 90, &[]),
                levels(2589, 90, &[(120, 1), (124, 5)]),
            ],
            scans: vec![
                Scan {
                    time: 90,
                    complete: false,
                },
                Scan {
                    time,
                    complete: true,
                },
            ],
        });
        let mut undermines = report.clone();
        undermines.markets.get_mut(&here()).unwrap().prices.pop();
        report.names.insert(4306, r#"A "quoted" name"#.into());
        storage.add(Source::GoonbergTerminal, report).unwrap();
        storage.add(Source::Undermine, undermines).unwrap();
        storage.put_on(List::Watchlist, 14047).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.put_on(List::Hidden, 13468).unwrap();
        storage.set("market", "eu-normal-alliance").unwrap();
        storage.set("made up", r"\").unwrap();
        // This one isn't in the copy
        storage.set(GAME_FOLDER, r"D:\Games").unwrap();

        let path = folder.0.join("copy.json");
        storage.export(&path).unwrap();
        let copy = fs::read_to_string(&path).unwrap();
        let (about, rest) = copy.split_at(copy.find("\"watchlist\"").unwrap());
        assert!(about.starts_with("{\n\"about\": \"A copy of what Forever Trade Desk had saved."));
        let from = r#""market":"eu-normal-alliance","source":"Goonberg Terminal""#;
        let expected = r#""watchlist": [14047,2589],
"hidden": [13468],
"settings": {"made up":"\\","market":"eu-normal-alliance"},
"names": {"4306":"A \"quoted\" name"},
"prices": [
{FROM,"day":"2024-10-03","prices":[[2589,120,null,null]]},
{FROM,"day":"2024-10-04","prices":[[2589,124,1,"13:56"],[4306,80,2,"13:56"]]}
],
"doubts": [
{FROM,"item":2589,"time":"2024-10-04T13:56:00Z","since":"2024-10-04T13:55:00Z","quantity":9}
],
"levels": [
{FROM,"item":2589,"time":"1970-01-01T00:01:30Z","levels":[[120,1],[124,5]]},
{FROM,"item":4306,"time":"1970-01-01T00:01:30Z","levels":[]}
],
"scans": [
{FROM,"time":"1970-01-01T00:01:30Z","complete":false},
{FROM,"time":"2024-10-04T13:56:00Z","complete":true}
]
}
"#;
        assert_eq!(rest, expected.replace("FROM", from));
        let is_json = "SELECT json_valid(?1)";
        assert!(
            storage
                .db
                .query_row(is_json, [&copy], |row| row.get::<_, bool>(0))
                .unwrap()
        );

        // Another one never replaces it
        storage.set("market", "us-pvp-horde").unwrap();
        assert!(matches!(storage.export(&path), Err(Error::System(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), copy);
        assert_eq!(names(&folder), ["copy.json", "forever-trade-desk.db"]);
    }

    /// Another copy of the app can delete them at the same time.
    #[test]
    fn a_file_that_is_gone_already_is_no_problem() {
        let folder = Folder::new("gone");
        unless_in_use(fs::remove_file(file(&folder.0))).unwrap();
    }

    #[test]
    fn deleting_everything_leaves_nothing_behind() {
        let folder = Folder::new("delete");
        drop(Storage::open(&folder.0).unwrap());
        fs::write(journal(&file(&folder.0)), "").unwrap();
        drop(Storage::open_new(&folder.0).unwrap());
        drop(Storage::open_new(&folder.0).unwrap());
        // A file that the app can't open, with a journal
        fs::write(file(&folder.0), "damaged").unwrap();
        fs::write(journal(&file(&folder.0)), "damaged").unwrap();
        // Half a copy, because the app was stopped while it made one there
        let half = "forever-trade-desk-2026-12-27.json.part";
        fs::write(folder.0.join(half), "{").unwrap();
        // And one of the app's own file, made by hand
        let by_hand = "forever-trade-desk - Copy.db";
        fs::copy(file(&folder.0), folder.0.join(by_hand)).unwrap();
        assert_eq!(names(&folder).len(), 7);
        delete_everything(&folder.0).unwrap();
        assert!(!folder.0.exists());
        // There's nothing left to delete
        delete_everything(&folder.0).unwrap();

        // It's not ours to delete what someone else put there, or a copy that the user wants to keep
        drop(Storage::open(&folder.0).unwrap());
        let others = [
            "another.db",
            "another.part",
            "forever-trade-desk-2026-12-27.json",
            "forever-trade-desk.db backup",
        ];
        for name in &others[..3] {
            fs::write(folder.0.join(name), "").unwrap();
        }
        fs::create_dir(folder.0.join(others[3])).unwrap();
        delete_everything(&folder.0).unwrap();
        assert_eq!(names(&folder), others);
    }

    /// Windows refuses to delete a file that another program has open.
    #[cfg(windows)]
    #[test]
    fn either_everything_is_deleted_or_nothing() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = Folder::new("delete-later");
        drop(Storage::open(&folder.0).unwrap());
        let storage = Storage::open_new(&folder.0).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        drop(storage);
        let all = names(&folder);
        for other in [aside(&folder, 1), file(&folder.0)] {
            // It lets others read and write, but not delete
            let busy = fs::OpenOptions::new().read(true).share_mode(3).open(&other);
            let error = delete_everything(&folder.0).unwrap_err();
            assert!(matches!(error, Error::InUse), "{error:?}");
            drop(busy);
            assert_eq!(names(&folder), all);
            let storage = Storage::open(&folder.0).unwrap();
            assert_eq!(storage.items_on(List::Watchlist).unwrap(), [2589]);
        }
        delete_everything(&folder.0).unwrap();
        assert!(!folder.0.exists());
    }

    /// A Mac deletes a file that's open, but none in a folder that can't be changed.
    #[cfg(unix)]
    #[test]
    fn either_everything_is_deleted_or_nothing() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Folder::new("delete-later");
        drop(Storage::open(&folder.0).unwrap());
        drop(Storage::open_new(&folder.0).unwrap());
        let all = names(&folder);
        let allow = |mode| {
            fs::set_permissions(&folder.0, fs::Permissions::from_mode(mode)).unwrap();
        };
        allow(0o500);
        let result = delete_everything(&folder.0);
        allow(0o700);
        assert!(matches!(result, Err(Error::System(_))), "{result:?}");
        assert_eq!(names(&folder), all);
        delete_everything(&folder.0).unwrap();
        assert!(!folder.0.exists());
    }

    #[test]
    fn two_copies_of_the_app_can_be_open() {
        let folder = Folder::new("two");
        let mut one = Storage::open(&folder.0).unwrap();
        let mut two = Storage::open(&folder.0).unwrap();
        let add = |storage: &mut Storage, item| {
            let prices = prices([price(item, MIDNIGHT, 100, 1)]);
            assert_eq!(storage.add(Source::ForeverTrading, prices).unwrap(), 1);
        };
        add(&mut one, 1);
        // While one of them saves something, the other has to wait
        let saving = one
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        thread::scope(|scope| {
            scope.spawn(|| add(&mut two, 2));
            thread::sleep(Duration::from_millis(100));
            saving.commit().unwrap();
        });
        assert_eq!(everything(&one), everything(&two));
        assert_eq!(two.daily(&here(), &[1, 2], 0).unwrap().len(), 2);

        // Windows doesn't let one of them delete what the other has open
        #[cfg(windows)]
        {
            let before = everything(&two);
            drop(one);
            assert!(delete_everything(&folder.0).is_err());
            assert!(Storage::open_new(&folder.0).is_err());
            assert_eq!(names(&folder), ["forever-trade-desk.db"]);
            assert_eq!(everything(&two), before);
        }
    }

    #[test]
    fn a_change_that_was_cut_short_is_undone() {
        let folder = Folder::new("cut");
        let mut storage = Storage::open(&folder.0).unwrap();
        let all: Vec<_> = (1..5_000).map(|n| price(n, MIDNIGHT, 100, n)).collect();
        storage.add(Source::ForeverTrading, prices(all)).unwrap();
        let before = everything(&storage);
        let saved = fs::read(file(&folder.0)).unwrap();

        // With so little memory, SQLite has to write to the file before the change is done
        let change = "PRAGMA cache_size = 1; BEGIN; UPDATE prices SET price = 7;";
        storage.db.execute_batch(change).unwrap();
        let after_a_crash = Folder::new("crash");
        fs::create_dir(&after_a_crash.0).unwrap();
        for name in names(&folder) {
            fs::copy(folder.0.join(&name), after_a_crash.0.join(&name)).unwrap();
        }
        assert_eq!(names(&after_a_crash).len(), 2);
        assert!(fs::read(file(&after_a_crash.0)).unwrap() != saved);

        let storage = Storage::open(&after_a_crash.0).unwrap();
        assert_eq!(everything(&storage), before);
        assert_eq!(names(&after_a_crash), ["forever-trade-desk.db"]);
    }

    #[test]
    fn what_will_not_open_is_set_aside() {
        let folder = Folder::new("aside");
        fs::create_dir(&folder.0).unwrap();
        for n in 1..=2 {
            let damaged = [n; 5_000];
            fs::write(file(&folder.0), damaged).unwrap();
            let error = Storage::open(&folder.0).err().unwrap();
            assert!(matches!(error, Error::Damaged), "{error:?}");

            fs::write(journal(&file(&folder.0)), [n]).unwrap();
            let storage = Storage::open_new(&folder.0).unwrap();
            storage.put_on(List::Watchlist, 2589).unwrap();
            assert_eq!(fs::read(aside(&folder, n)).unwrap(), damaged);
            assert_eq!(fs::read(journal(&aside(&folder, n))).unwrap(), [n]);
        }
        assert_eq!(names(&folder).len(), 5);

        // If someone deletes a file but not its journal, that journal must not end up with another file
        fs::write(journal(&aside(&folder, 3)), "").unwrap();
        Storage::open_new(&folder.0).unwrap();
        assert!(aside(&folder, 4).exists() && !aside(&folder, 3).exists());
    }

    /// Another program, such as a virus scanner, may have the journal open
    #[cfg(windows)]
    #[test]
    fn a_file_is_never_set_aside_without_its_journal() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = Folder::new("journal");
        drop(Storage::open(&folder.0).unwrap());
        let journal_of_old = journal(&file(&folder.0));
        fs::write(&journal_of_old, "to undo a change").unwrap();
        let to_read_only = 1;
        let open = File::options()
            .read(true)
            .share_mode(to_read_only)
            .open(journal_of_old);
        assert!(Storage::open_new(&folder.0).is_err());
        drop(open);
        assert!(aside(&folder, 1).exists());
        let journal = fs::read(journal(&aside(&folder, 1))).unwrap();
        assert_eq!(journal, b"to undo a change");
    }

    #[test]
    fn no_damaged_page_can_crash_it() {
        let folder = Folder::new("damaged");
        let mut storage = Storage::open(&folder.0).unwrap();
        let all =
            (0..5_000).map(|n| price(1 + n % 500, MIDNIGHT + i64::from(n / 500) * DAY, 100, n));
        let mut report = prices(all.collect::<Vec<_>>());
        let market = report.markets.get_mut(&here()).unwrap();
        market.levels = (1..500)
            .map(|item| levels(item, MIDNIGHT, &[(100, 1); 9]))
            .collect();
        market.doubts = (1..500)
            .map(|item| Doubt {
                item,
                time: MIDNIGHT,
                since: MIDNIGHT,
                quantity: Some(item),
            })
            .collect();
        report.names = (1..500)
            .map(|item| (item, format!("Name {item}")))
            .collect();
        storage.add(Source::ForeverTrading, report).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.set("market", "eu-normal-alliance").unwrap();
        let whole = everything(&storage);
        drop(storage);

        let good = fs::read(file(&folder.0)).unwrap();
        let mut refused = 0;
        for page in good.chunks(4096).enumerate().map(|(n, _)| n * 4096) {
            let mut bytes = good.clone();
            bytes[page..page + 4096].fill(0xa5);
            fs::write(file(&folder.0), bytes).unwrap();
            let copy = folder.0.join("copy.json");
            match Storage::open(&folder.0).and_then(|storage| storage.export(&copy)) {
                Ok(()) => {
                    assert_eq!(fs::read_to_string(&copy).unwrap(), whole);
                    fs::remove_file(copy).unwrap();
                }
                Err(Error::Damaged) => refused += 1,
                Err(error) => panic!("{error:?}"),
            }
            assert_eq!(names(&folder), ["forever-trade-desk.db"], "half a copy");
        }
        assert!(refused > 20, "{refused}");
    }

    #[test]
    fn a_file_from_a_newer_version_is_left_alone() {
        let folder = Folder::new("newer");
        let storage = Storage::open(&folder.0).unwrap();
        storage.db.pragma_update(None, "user_version", 99).unwrap();
        drop(storage);
        let before = fs::read(file(&folder.0)).unwrap();
        let error = Storage::open(&folder.0).err().unwrap();
        assert!(matches!(error, Error::Newer), "{error:?}");
        assert!(fs::read(file(&folder.0)).unwrap() == before);
    }

    #[test]
    fn sqlite_keeps_prices_private_and_waits_for_the_drive() {
        let folder = Folder::new("settings");
        let storage = Storage::open(&folder.0).unwrap();
        // Sorting in memory instead of the temp folder, and full syncs, on a Mac too
        for (name, value) in [("temp_store", 2), ("synchronous", 2), ("fullfsync", 1)] {
            let is = storage.db.pragma_query_value(None, name, |row| row.get(0));
            assert_eq!(is, Ok(value), "{name}");
        }
    }

    #[test]
    fn a_full_drive_can_be_told_from_other_problems() {
        let folder = Folder::new("full");
        let mut storage = open_fast(&folder.0);
        // The file can't grow
        storage.db.pragma_update(None, "max_page_count", 1).unwrap();
        let many: Vec<_> = (1..=1000)
            .map(|item| price(item, MIDNIGHT, 5, None))
            .collect();
        let full = storage.add(Source::ForeverTrading, prices(many));
        assert!(full.unwrap_err().is_full());

        fs::create_dir_all(file(&folder.0.join("other"))).unwrap(); // a folder where the file should be
        let cannot_open = Storage::open(&folder.0.join("other")).err().unwrap();
        assert!(!cannot_open.is_full());
    }

    #[test]
    fn an_error_says_what_is_wrong_in_plain_words() {
        for (code, words) in [
            (ffi::SQLITE_NOTADB, "It's damaged."),
            (ffi::SQLITE_CORRUPT, "It's damaged."),
            (ffi::SQLITE_BUSY, "Another program is using it."),
            (ffi::SQLITE_READONLY, "It can't be changed."),
            (ffi::SQLITE_PERM, "It can't be changed."),
            (ffi::SQLITE_CANTOPEN, "It can't be opened."),
            (ffi::SQLITE_FULL, "The drive is full."),
            (ffi::SQLITE_IOERR_WRITE, "The drive can't read or write it."),
            (ffi::SQLITE_NOMEM, "SQLite stopped with error 7."),
        ] {
            let why = Some("secret-place".into());
            let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), why);
            assert_eq!(Error::from(error).to_string(), words, "{code}");
        }
    }

    #[test]
    fn errors_never_say_where_the_file_is() {
        let folder = Folder::new("secret-place");
        fs::create_dir_all(file(&folder.0)).unwrap(); // a folder where the file should be
        let cannot_open = Storage::open(&folder.0).err().unwrap();
        let under_a_file = folder.0.join("a file");
        fs::write(&under_a_file, "").unwrap();
        let no_folder = Storage::open(&under_a_file.join("folder")).err().unwrap();
        for error in [cannot_open, no_folder] {
            let said = format!("{error} {error:?}");
            assert!(!said.contains("secret-place"), "{said}");
        }
    }

    #[test]
    fn the_app_has_a_folder_of_its_own() {
        let folder = folder().unwrap();
        assert!(folder.is_absolute());
        assert!(folder.ends_with("Forever Trade Desk"));
    }

    /// All that's saved, as text
    fn everything(storage: &Storage) -> String {
        let path = storage.folder.join("everything.json");
        storage.export(&path).unwrap();
        let copy = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        copy
    }

    /// How many prices there are, in every market
    fn count(storage: &Storage) -> i64 {
        let count = "SELECT count(*) FROM prices";
        storage.db.query_row(count, [], |row| row.get(0)).unwrap()
    }

    /// Every order that these can come in
    fn orders<T: Clone>(all: &[T]) -> Vec<Vec<T>> {
        let order = |mut number: usize| {
            let mut left = all.to_vec();
            let mut order = vec![];
            while !left.is_empty() {
                order.push(left.remove(number % left.len()));
                number /= left.len() + 1;
            }
            order
        };
        (0..(1..=all.len()).product()).map(order).collect()
    }

    /// Made-up numbers, the same in every run
    struct Numbers(u32);

    impl Numbers {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as usize % limit
        }

        fn shuffle<T>(&mut self, all: &mut [T]) {
            for i in (1..all.len()).rev() {
                all.swap(i, self.below(i + 1));
            }
        }
    }

    /// Where the app sets an old file aside
    fn aside(folder: &Folder, n: u8) -> PathBuf {
        let name = format!("forever-trade-desk (set aside {n}).db");
        folder.0.join(name)
    }

    fn names(folder: &Folder) -> Vec<String> {
        let entries = fs::read_dir(&folder.0).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }
}
