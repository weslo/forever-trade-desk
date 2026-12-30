//! Keeps what the app knows in one SQLite file: prices, lists and settings.
//!
//! Every price stays as its source gave it. Anything else, such as one price a day, is worked out from them when it's
//! needed, so it doesn't matter which came first.

use std::cmp::Reverse;
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, ffi};

/// The name of every file the app makes in its folder starts with this.
const NAME: &str = "forever-trade-desk";

const DAY: i64 = 24 * 60 * 60;

/// What makes the tables. The file counts the steps it has had, in `user_version`. To change a table, add a step at the
/// end and leave the others as they are.
const STEPS: [&str; 1] = ["
    CREATE TABLE markets (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    ) STRICT;

    -- A time when a source saw prices, such as a scan. SQLite can't write out a date after the year 9999.
    CREATE TABLE snapshots (
        id INTEGER PRIMARY KEY,
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        closing INTEGER NOT NULL,
        UNIQUE (market, source, time, closing)
    ) STRICT;

    -- What it saw. The key keeps a snapshot's prices together, so a new one changes little of the file.
    CREATE TABLE prices (
        snapshot INTEGER NOT NULL REFERENCES snapshots,
        item INTEGER NOT NULL,
        price INTEGER NOT NULL CHECK (price > 0),
        quantity INTEGER,
        PRIMARY KEY (snapshot, item)
    ) STRICT, WITHOUT ROWID;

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
"];

/// The app's saved data. Use it off the interface thread.
pub struct Storage {
    db: Connection,
    folder: PathBuf,
}

/// What an item cost at some time
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub item: u32,
    /// In seconds since 1970, UTC
    pub time: i64,
    /// For the last price of a day, from a source that doesn't say when that was. Then `time` is a guess.
    pub closing: bool,
    /// In copper
    pub price: i64,
    /// How many were listed, if the source says
    pub quantity: Option<u32>,
}

/// Where a price comes from. For the same day, the app goes by the first of these that has one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    ForeverTrading = 1,
    Auctionator = 2,
    GoonbergTerminal = 3,
    Undermine = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    Watchlist = 1,
    Hidden = 2,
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

        Ok(Self {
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

    /// Adds prices from one source, all of them or none, and says how many are new. A price of 0 or a time after the
    /// year 9999 can't be right and keeps the others out, so leave those out first.
    ///
    /// Adding a price again changes nothing. If a source has two prices for an item at the same time, the one with
    /// more listed stays, or else the higher one.
    pub fn add(
        &mut self,
        market: &str,
        source: Source,
        mut prices: Vec<Price>,
    ) -> Result<usize, Error> {
        // If two are for the same item and time, the one that stays comes first, so the other doesn't count as new
        prices
            .sort_unstable_by_key(|p| (p.time, p.closing, p.item, Reverse((p.quantity, p.price))));

        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO markets (name) VALUES (?1) ON CONFLICT DO NOTHING",
            [market],
        )?;
        let market: i64 =
            tx.query_row("SELECT id FROM markets WHERE name = ?1", [market], |row| {
                row.get(0)
            })?;

        let mut new = 0;
        {
            let mut find = tx.prepare(
                "SELECT id FROM snapshots
                 WHERE market = ?1 AND source = ?2 AND time = ?3 AND closing = ?4",
            )?;
            let mut start = tx.prepare(
                "INSERT INTO snapshots (market, source, time, closing) VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut saved = tx.prepare(
                "SELECT item, price, quantity FROM prices WHERE snapshot = ?1 ORDER BY item",
            )?;
            let mut add = tx.prepare(
                "INSERT INTO prices (snapshot, item, price, quantity) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO UPDATE SET price = excluded.price, quantity = excluded.quantity
                 WHERE (ifnull(excluded.quantity, -1), excluded.price) > (ifnull(quantity, -1), price)",
            )?;
            for snapshot in prices.chunk_by(|a, b| (a.time, a.closing) == (b.time, b.closing)) {
                let key = (market, source as u8, snapshot[0].time, snapshot[0].closing);
                let id: i64 = match find.query_row(key, |row| row.get(0)).optional()? {
                    Some(id) => id,
                    None => start.insert(key)?,
                };
                // An addon's file has the same months of prices each time, and comparing them is faster than adding
                // them again. Both go by item, so one look through is enough.
                let mut saved =
                    saved.query_map([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
                if snapshot
                    .iter()
                    .all(|p| saved.any(|saved| saved == Ok((p.item, p.price, p.quantity))))
                {
                    continue;
                }
                for p in snapshot {
                    new += add.execute((id, p.item, p.price, p.quantity))?;
                }
            }
        }
        tx.commit()?;
        Ok(new)
    }

    /// The last price of each day since a time, from every source that has one. Days are in UTC. It goes by item, then
    /// by day, then by source.
    pub fn daily(
        &self,
        market: &str,
        items: &[u32],
        since: i64,
    ) -> Result<Vec<(Source, Price)>, Error> {
        let mut rows = self.db.prepare(
            "SELECT source, item, time, closing, price, quantity
             FROM snapshots JOIN prices ON snapshot = id
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND time >= ?2
                 AND item IN (SELECT value FROM json_each(?3))
             ORDER BY item, time / ?4, source, time DESC, closing",
        )?;
        // Rust writes a list of numbers the way JSON does
        let rows = rows.query_map((market, since, format!("{items:?}"), DAY), |row| {
            let price = Price {
                item: row.get(1)?,
                time: row.get(2)?,
                closing: row.get(3)?,
                price: row.get(4)?,
                quantity: row.get(5)?,
            };
            Ok((row.get(0)?, price))
        })?;
        let mut daily = rows.collect::<Result<Vec<(Source, Price)>, _>>()?;
        daily.dedup_by_key(|(source, price)| (price.item, price.time / DAY, *source));
        Ok(daily)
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

    /// Saves a copy of the lists, the settings and the addons' prices in a new file, as JSON. Undermine's prices aren't
    /// in it, because a copy could keep them for too long.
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
        let mut file = BufWriter::new(File::create(path)?);
        // Keeps everything as it is until the copy is done
        let tx = self.db.unchecked_transaction()?;
        let (watchlist, hidden, settings): (String, String, String) = tx.query_row(
            "SELECT (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?1),
                    (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?2),
                    (SELECT json_group_object(name, value ORDER BY name) FROM settings)",
            [List::Watchlist as u8, List::Hidden as u8],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        write!(
            file,
            r#"{{
"about": "A copy of what Forever Trade Desk had saved. A price is an item's number, what it cost in copper, and how many were listed. Times are in UTC. A closing price is the last one of its day, and its time is a guess.",
"watchlist": {watchlist},
"hidden": {hidden},
"settings": {settings},
"snapshots": ["#
        )?;

        let mut rows = tx.prepare(
            "SELECT source, json_quote(name), strftime('%Y-%m-%dT%H:%M:%SZ', time, 'unixepoch'), closing,
                 (SELECT json_group_array(json_array(item, price, quantity) ORDER BY item)
                  FROM prices WHERE snapshot = snapshots.id)
             FROM snapshots JOIN markets ON markets.id = market
             WHERE source <> ?1
             ORDER BY name, source, time, closing",
        )?;
        let mut rows = rows.query([Source::Undermine as u8])?;
        let mut separator = "\n";
        while let Some(row) = rows.next()? {
            let source: Source = row.get(0)?;
            let (market, time): (String, String) = (row.get(1)?, row.get(2)?);
            let (closing, prices): (bool, String) = (row.get(3)?, row.get(4)?);
            write!(
                file,
                r#"{separator}{{"market": {market}, "source": "{}", "time": "{time}", "closing": {closing}, "prices": {prices}}}"#,
                source.name()
            )?;
            separator = ",\n";
        }
        writeln!(file, "\n]\n}}")?;
        let file = file.into_inner().map_err(|error| error.into_error())?;
        // Not every network drive can say when a file is safe
        ignore(ErrorKind::Unsupported, file.sync_all())?;
        Ok(())
    }

    /// Deletes every file the app has in its folder, the ones it set aside too. The folder goes as well, unless
    /// something else is in it.
    pub fn delete_everything(self) -> Result<(), Error> {
        self.db.close().map_err(|(_, error)| error)?;
        // First, because Windows refuses it while another copy of the app is open, and then nothing is lost
        ignore(ErrorKind::NotFound, fs::remove_file(file(&self.folder)))?;
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            let is_ours = entry.file_name().to_string_lossy().starts_with(NAME);
            if is_ours && entry.file_type()?.is_file() {
                fs::remove_file(entry.path())?;
            }
        }
        let _ = fs::remove_dir(&self.folder);
        Ok(())
    }
}

fn file(folder: &Path) -> PathBuf {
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

impl Source {
    const ALL: [Self; 4] = [
        Self::ForeverTrading,
        Self::Auctionator,
        Self::GoonbergTerminal,
        Self::Undermine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ForeverTrading => "ForeverTrading",
            Self::Auctionator => "Auctionator",
            Self::GoonbergTerminal => "Goonberg Terminal",
            Self::Undermine => "Undermine",
        }
    }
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

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System(error) => error.fmt(f),
            Self::Damaged => write!(f, "It's damaged."),
            Self::InUse => write!(f, "Another program is using it."),
            Self::Newer => write!(f, "It's from a newer version of the app."),
            Self::Database(error) => error.fmt(f),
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
    use std::thread;

    use super::*;

    const MARKET: &str = "eu-normal-alliance";
    const MIDNIGHT: i64 = 20_000 * DAY;

    fn price(item: u32, time: i64, price: i64, quantity: impl Into<Option<u32>>) -> Price {
        Price {
            item,
            time,
            closing: false,
            price,
            quantity: quantity.into(),
        }
    }

    #[test]
    fn no_source_replaces_another() {
        let folder = Folder::new("sources");
        let mut storage = Storage::open(&folder.0).unwrap();
        let prices = [4, 3, 2, 1].map(|n| price(2589, MIDNIGHT, n * 100, n as u32));
        for (source, price) in Source::ALL.into_iter().rev().zip(prices) {
            assert_eq!(storage.add(MARKET, source, vec![price]).unwrap(), 1);
        }
        let daily = [
            (Source::ForeverTrading, prices[3]),
            (Source::Auctionator, prices[2]),
            (Source::GoonbergTerminal, prices[1]),
            (Source::Undermine, prices[0]),
        ];
        assert_eq!(storage.daily(MARKET, &[2589], 0).unwrap(), daily);
        assert_eq!(storage.daily("us-pvp-horde", &[2589], 0).unwrap(), []);
    }

    #[test]
    fn the_price_with_more_listed_stays_or_else_the_higher_one() {
        let folder = Folder::new("two-prices");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        // The second of each two stays
        let pairs = [
            [(200, None), (100, Some(1))],
            [(200, Some(4)), (100, Some(5))],
            [(100, Some(5)), (200, Some(5))],
            [(100, None), (200, None)],
        ];
        for (item, pair) in (1..).zip(pairs) {
            let [goes, stays] = pair.map(|(copper, listed)| price(item, MIDNIGHT, copper, listed));
            for (market, batches, new) in [
                ("together", vec![vec![goes, stays]], 1),
                ("the other way round", vec![vec![stays, goes]], 1),
                ("one by one", vec![vec![goes], vec![stays], vec![goes]], 2),
            ] {
                let add = |batch| storage.add(market, source, batch).unwrap();
                assert_eq!(batches.into_iter().map(add).sum::<usize>(), new);
                let daily = storage.daily(market, &[item], 0).unwrap();
                assert_eq!(daily, [(source, stays)], "{market}");
            }
        }
    }

    #[test]
    fn daily_prices_go_by_item_then_day_then_source() {
        let folder = Folder::new("sorted");
        let mut storage = Storage::open(&folder.0).unwrap();
        let mut sorted = vec![];
        for item in [1, 2] {
            for time in [MIDNIGHT, MIDNIGHT + DAY] {
                for source in [Source::Auctionator, Source::Undermine] {
                    sorted.push((source, price(item, time, 100, 1)));
                }
            }
        }
        for (source, price) in sorted.iter().rev() {
            storage.add(MARKET, *source, vec![*price]).unwrap();
        }
        assert_eq!(storage.daily(MARKET, &[2, 1], 0).unwrap(), sorted);
    }

    #[test]
    fn a_day_has_the_last_price_before_midnight_utc() {
        let folder = Folder::new("days");
        let mut storage = Storage::open(&folder.0).unwrap();
        let first = price(2589, MIDNIGHT - 100, 1, 1);
        let last = price(2589, MIDNIGHT - 1, 2, 1);
        let next = price(2589, MIDNIGHT, 3, 1);
        let guess = Price {
            closing: true,
            price: 4,
            ..next
        };
        let source = Source::ForeverTrading;
        storage
            .add(MARKET, source, vec![guess, next, last, first])
            .unwrap();
        let daily = |since| storage.daily(MARKET, &[2589], since).unwrap();
        assert_eq!(daily(0), [(source, last), (source, next)]);
        assert_eq!(daily(MIDNIGHT), [(source, next)]);
        assert_eq!(daily(MIDNIGHT + 1), []);
    }

    #[test]
    fn the_order_prices_come_in_changes_nothing() {
        let markets = [MARKET, "us-pvp-horde"];
        let mut from = markets.map(|m| Source::ALL.map(|s| (m, s))).concat();
        let mut numbers = Numbers(1);
        let mut prices: Vec<_> = (0..1_500)
            .map(|_| {
                // Few enough choices that many prices are for the same item and time, and don't agree
                let price = Price {
                    item: 1 + numbers.below(3) as u32,
                    time: MIDNIGHT + numbers.below(12) as i64 * DAY / 5,
                    closing: numbers.below(2) == 0,
                    price: 1 + numbers.below(4) as i64,
                    quantity: numbers.below(4).checked_sub(1).map(|n| n as u32),
                };
                (from[numbers.below(8)], price)
            })
            .collect();

        let folder = Folder::new("order");
        let mut first = None;
        for run in 0..6 {
            let mut storage = Storage::open(&folder.0.join(run.to_string())).unwrap();
            for batch in prices.chunks(100 + run * 250) {
                for &(market, source) in &from {
                    let same = batch.iter().filter(|(from, _)| *from == (market, source));
                    let same = same.map(|(_, price)| *price).collect();
                    storage.add(market, source, same).unwrap();
                }
            }
            let result = || {
                let daily = markets.map(|market| storage.daily(market, &[1, 2, 3], 0).unwrap());
                (everything(&storage), daily)
            };
            assert_eq!(result(), result());
            assert_eq!(result(), *first.get_or_insert_with(result));
            numbers.shuffle(&mut prices);
            numbers.shuffle(&mut from);
        }
    }

    #[test]
    fn adding_a_price_again_changes_nothing() {
        let folder = Folder::new("again");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        let mut prices: Vec<_> = (1..500).map(|n| price(n, MIDNIGHT, 100, n)).collect();
        assert_eq!(storage.add(MARKET, source, prices.clone()).unwrap(), 499);

        let before = fs::read(file(&folder.0)).unwrap();
        assert_eq!(storage.add(MARKET, source, prices.clone()).unwrap(), 0);
        assert_eq!(
            storage.add(MARKET, source, prices.split_off(400)).unwrap(),
            0
        );
        assert!(
            fs::read(file(&folder.0)).unwrap() == before,
            "it wrote something"
        );

        // One that's new, and one that's better known than before
        prices[0].item = 1_000;
        prices[1].quantity = Some(3);
        assert_eq!(storage.add(MARKET, source, prices).unwrap(), 2);
    }

    #[test]
    fn a_price_that_cannot_be_right_keeps_the_others_out() {
        let folder = Folder::new("wrong");
        let mut storage = Storage::open(&folder.0).unwrap();
        let before = everything(&storage);
        let right = price(1, MIDNIGHT, 100, 1);
        for wrong in [
            price(2, MIDNIGHT + 1, 0, 1),
            price(2, MIDNIGHT * 1_000, 100, 1), // in milliseconds
            price(2, -1, 100, 1),
        ] {
            let added = storage.add(MARKET, Source::ForeverTrading, vec![right, wrong]);
            assert!(added.is_err(), "{wrong:?}");
            assert_eq!(everything(&storage), before);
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
        storage.set("market", MARKET).unwrap();
        drop(storage);

        let storage = Storage::open(&folder.0).unwrap();
        assert_eq!(storage.items_on(List::Watchlist).unwrap(), [14047, 2589]);
        assert_eq!(storage.items_on(List::Hidden).unwrap(), [13468]);
        assert_eq!(storage.setting("market").unwrap().unwrap(), MARKET);
        assert_eq!(storage.setting("limit").unwrap(), None);
    }

    #[test]
    fn a_copy_has_everything_but_undermines_prices() {
        let folder = Folder::new("copy");
        let mut storage = Storage::open(&folder.0).unwrap();
        let closing = Price {
            closing: true,
            ..price(2589, MIDNIGHT, 120, None)
        };
        let prices = vec![price(4306, 90, 300, 2), price(2589, 90, 124, 1), closing];
        storage
            .add("a \"quoted\" market", Source::GoonbergTerminal, prices)
            .unwrap();
        let undermines = vec![price(2589, 90, 987_654, 1)];
        storage.add(MARKET, Source::Undermine, undermines).unwrap();
        storage.put_on(List::Watchlist, 14047).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.put_on(List::Hidden, 13468).unwrap();
        storage.set("market", MARKET).unwrap();
        storage.set("game", r"D:\Games").unwrap();

        let path = folder.0.join("copy.json");
        storage.export(&path).unwrap();
        let copy = fs::read_to_string(&path).unwrap();
        let (about, rest) = copy.split_at(copy.find("\"watchlist\"").unwrap());
        assert!(about.starts_with("{\n\"about\": \"A copy of what Forever Trade Desk had saved."));
        let expected = r#""watchlist": [14047,2589],
"hidden": [13468],
"settings": {"game":"D:\\Games","market":"eu-normal-alliance"},
"snapshots": [
{"market": "a \"quoted\" market", "source": "Goonberg Terminal", "time": "1970-01-01T00:01:30Z", "closing": false, "prices": [[2589,124,1],[4306,300,2]]},
{"market": "a \"quoted\" market", "source": "Goonberg Terminal", "time": "2024-10-04T00:00:00Z", "closing": true, "prices": [[2589,120,null]]}
]
}
"#;
        assert_eq!(rest, expected);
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
        assert_eq!(folder.names(), ["copy.json", "forever-trade-desk.db"]);
    }

    #[test]
    fn deleting_everything_leaves_nothing_behind() {
        let folder = Folder::new("delete");
        drop(Storage::open(&folder.0).unwrap());
        fs::write(journal(&file(&folder.0)), "").unwrap();
        drop(Storage::open_new(&folder.0).unwrap());
        let storage = Storage::open_new(&folder.0).unwrap();
        assert_eq!(folder.names().len(), 4);
        storage.delete_everything().unwrap();
        assert!(!folder.0.exists());

        // It's not ours to delete what someone else put there
        let storage = Storage::open(&folder.0).unwrap();
        fs::write(folder.0.join("notes.txt"), "").unwrap();
        fs::create_dir(folder.0.join("forever-trade-desk backup")).unwrap();
        storage.delete_everything().unwrap();
        assert_eq!(folder.names(), ["forever-trade-desk backup", "notes.txt"]);
    }

    #[test]
    fn two_copies_of_the_app_can_be_open() {
        let folder = Folder::new("two");
        let mut one = Storage::open(&folder.0).unwrap();
        let two = Storage::open(&folder.0).unwrap();
        let add = |storage: &mut Storage, item| {
            for n in 0..20 {
                let prices = vec![price(item, MIDNIGHT + n, 100, 1)];
                let new = storage.add(MARKET, Source::ForeverTrading, prices);
                assert_eq!(new.unwrap(), 1);
            }
        };
        let two = thread::scope(|scope| {
            let other = scope.spawn(|| {
                let mut two = two;
                add(&mut two, 2);
                two
            });
            add(&mut one, 1);
            other.join().unwrap()
        });
        assert_eq!(everything(&one), everything(&two));
        assert_eq!(two.daily(MARKET, &[1, 2], 0).unwrap().len(), 2);

        // Windows doesn't let one of them delete what the other has open
        #[cfg(windows)]
        {
            let before = everything(&two);
            assert!(one.delete_everything().is_err());
            assert!(Storage::open_new(&folder.0).is_err());
            assert_eq!(folder.names(), ["forever-trade-desk.db"]);
            assert_eq!(everything(&two), before);
        }
    }

    #[test]
    fn a_change_that_was_cut_short_is_undone() {
        let folder = Folder::new("cut");
        let mut storage = Storage::open(&folder.0).unwrap();
        let prices = (1..5_000).map(|n| price(n, MIDNIGHT, 100, n)).collect();
        storage.add(MARKET, Source::ForeverTrading, prices).unwrap();
        let before = everything(&storage);
        let saved = fs::read(file(&folder.0)).unwrap();

        // With so little memory, SQLite has to write to the file before the change is done
        let change = "PRAGMA cache_size = 1; BEGIN; UPDATE prices SET price = 7;";
        storage.db.execute_batch(change).unwrap();
        let after_a_crash = Folder::new("crash");
        fs::create_dir(&after_a_crash.0).unwrap();
        for name in folder.names() {
            fs::copy(folder.0.join(&name), after_a_crash.0.join(&name)).unwrap();
        }
        assert_eq!(after_a_crash.names().len(), 2);
        assert!(fs::read(file(&after_a_crash.0)).unwrap() != saved);

        let storage = Storage::open(&after_a_crash.0).unwrap();
        assert_eq!(everything(&storage), before);
        assert_eq!(after_a_crash.names(), ["forever-trade-desk.db"]);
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
            assert_eq!(fs::read(folder.aside(n)).unwrap(), damaged);
            assert_eq!(fs::read(journal(&folder.aside(n))).unwrap(), [n]);
        }
        assert_eq!(folder.names().len(), 5);

        // If someone deletes a file but not its journal, that journal must not end up with another file
        fs::write(journal(&folder.aside(3)), "").unwrap();
        Storage::open_new(&folder.0).unwrap();
        assert!(folder.aside(4).exists() && !folder.aside(3).exists());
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
        assert!(folder.aside(1).exists());
        let journal = fs::read(journal(&folder.aside(1))).unwrap();
        assert_eq!(journal, b"to undo a change");
    }

    #[test]
    fn no_damaged_page_can_crash_it() {
        let folder = Folder::new("damaged");
        let mut storage = Storage::open(&folder.0).unwrap();
        let prices = (0..5_000).map(|n| price(1 + n % 500, MIDNIGHT + i64::from(n / 500), 100, n));
        storage
            .add(MARKET, Source::ForeverTrading, prices.collect())
            .unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.set("market", MARKET).unwrap();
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
            assert_eq!(folder.names(), ["forever-trade-desk.db"], "half a copy");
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

    /// The app's folder in a test. It's deleted when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            // People's names are in these paths, so not every letter is a plain one
            let name = format!("forever-trade-desk-{}-{test}-é名", std::process::id());
            Self(env::temp_dir().join(name))
        }

        fn aside(&self, n: u8) -> PathBuf {
            self.0
                .join(format!("forever-trade-desk (set aside {n}).db"))
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
