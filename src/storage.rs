//! Keeps what the app knows in one SQLite file: prices, item names, lists and settings.
//!
//! Every price stays as its source gave it. Anything else, such as one price a day, is worked out from them when it's
//! needed, so it doesn't matter which came first.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Statement, Transaction, TransactionBehavior, ffi,
};

use crate::fair_price;
use crate::items;
use crate::market::{Doubt, Kind, Market, Price, PriceLevels, Report, Scan, Source};

/// The name of every file the app makes in its folder starts with this.
const NAME: &str = "forever-trade-desk";

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;

/// What makes the tables. The file counts the steps it has had, in `user_version`. To change a table, add a step at the
/// end and leave the others as they are.
const STEPS: [&str; 1] = ["
    CREATE TABLE markets (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    ) STRICT;

    -- A time when a source saw prices, such as a scan. `kind` is a `Kind`. Closing prices have their date, at midnight
    -- UTC. SQLite can't write out a date after the year 9999.
    CREATE TABLE snapshots (
        id INTEGER PRIMARY KEY,
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        kind INTEGER NOT NULL,
        UNIQUE (market, source, time, kind)
    ) STRICT;

    -- What it saw. The key keeps a snapshot's prices together, so a new one changes little of the file. For a closing
    -- price, `scan` is when the last scan of that day was, if the file it's from says so.
    CREATE TABLE prices (
        snapshot INTEGER NOT NULL REFERENCES snapshots,
        item INTEGER NOT NULL,
        price INTEGER NOT NULL CHECK (price > 0),
        quantity INTEGER,
        scan INTEGER,
        PRIMARY KEY (snapshot, item)
    ) STRICT, WITHOUT ROWID;

    -- Every item that a source has had a price for, and when it first kept a look at it. The prices say so too, but
    -- searching all of them would take longer every day.
    CREATE TABLE items (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        item INTEGER NOT NULL,
        first_look INTEGER,
        PRIMARY KEY (market, source, item)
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
        PRIMARY KEY (market, source, item)
    ) STRICT, WITHOUT ROWID;

    -- When a source looked at a whole market. If a scan is `complete`, an item that it didn't find wasn't for sale.
    CREATE TABLE scans (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        complete INTEGER NOT NULL,
        PRIMARY KEY (market, source, time)
    ) STRICT, WITHOUT ROWID;

    -- The newest price levels of an item, as JSON: [[price, how many cost that], ...]. It's [] if nobody was selling
    -- the item.
    CREATE TABLE levels (
        market INTEGER NOT NULL REFERENCES markets,
        source INTEGER NOT NULL,
        item INTEGER NOT NULL,
        time INTEGER NOT NULL CHECK (time BETWEEN 0 AND 253402300799),
        levels TEXT NOT NULL,
        PRIMARY KEY (market, source, item)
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
"];

/// The app's saved data. Use it off the interface thread.
pub struct Storage {
    db: Connection,
    folder: PathBuf,
    /// How many seconds after midnight UTC it's midnight on this computer. Addons count days of 24 hours from the
    /// start of 2020, so it's as it was then, and summer time changes nothing.
    midnight: i64,
}

/// What an item last cost on a day
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Daily {
    pub item: u32,
    /// Counted from 1970, in UTC
    pub day: i64,
    pub source: Source,
    /// In copper
    pub price: i64,
    /// How many were listed, if the source says
    pub quantity: Option<u32>,
    /// The fair price when it cost that, in copper. There's none on an item's first day, or after a break of 4 days.
    pub fair_price: Option<i64>,
}

/// What a source last knew about an item
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub source: Source,
    /// When it last looked
    pub time: i64,
    pub state: State,
    /// How many were listed then, if the source says
    pub quantity: Option<u32>,
    /// The last price that it believes, which can be older. A closing price can be from some hours before its time, or
    /// after it.
    pub price: Price,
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

    /// Adds what a source says, all of it or nothing, and says how many prices are new. A price of 0 or a time after
    /// the year 9999 can't be right and keeps the rest out, so leave those out first.
    ///
    /// Adding something again changes nothing. If a source has two prices for an item at the same time, the one with
    /// more listed stays, or else the higher one. For two closing prices of a day, it's first of all the one from the
    /// file with the later scan. An item keeps only its newest doubt and its newest price levels, and the last name it
    /// was given.
    pub fn add(&mut self, source: Source, report: Report) -> Result<usize, Error> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut new = 0;
        for (market, report) in report.markets {
            tx.execute(
                "INSERT INTO markets (name) VALUES (?1) ON CONFLICT DO NOTHING",
                [market.name()],
            )?;
            let id = "SELECT id FROM markets WHERE name = ?1";
            let market = tx.query_row(id, [market.name()], |row| row.get(0))?;
            let mut last_scans = BTreeMap::new();
            for scan in &report.scans {
                let date = (scan.time - self.midnight).div_euclid(DAY) * DAY;
                let last = last_scans.entry(date).or_insert(scan.time);
                *last = scan.time.max(*last);
            }
            add_items(&tx, market, source, &report.prices)?;
            new += add_prices(&tx, market, source, report.prices, &last_scans)?;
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
        tx.commit()?;
        Ok(new)
    }

    /// The last price of each day since a time, from every source that has one, and the fair price then. Days are in
    /// UTC. It goes by item, then by day, then by source.
    pub fn daily(&self, market: &Market, items: &[u32], since: i64) -> Result<Vec<Daily>, Error> {
        // So it locks the file once, and not for every item
        let _tx = self.db.unchecked_transaction()?;
        let mut find = self.db.prepare(
            "SELECT item, source, kind, time, scan, price, quantity
             FROM snapshots JOIN prices ON snapshot = id
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND time >= ?2
                 AND item IN (SELECT value FROM json_each(?3))",
        )?;
        let mut first_look = self.db.prepare(
            "SELECT first_look FROM items
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND source = ?2 AND item = ?3",
        )?;

        // The first day's fair price needs days from before that, and those from their start
        let from = since - fair_price::LOOK_BACK - DAY;
        let mut rows = find.query((market.name(), from, format!("{items:?}")))?;
        let mut all: BTreeMap<(u32, Source), Vec<Price>> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let (item, kind) = (row.get(0)?, row.get(2)?);
            let (time, scan): (_, Option<i64>) = (row.get(3)?, row.get(4)?);
            all.entry((item, row.get(1)?)).or_default().push(Price {
                item,
                time: scan.unwrap_or(self.time(kind, time)),
                kind,
                price: row.get(5)?,
                quantity: row.get(6)?,
            });
        }

        let scans = self.scans(market)?;
        let mut daily = vec![];
        for ((item, source), mut prices) in all {
            self.sort(&mut prices, |time| scans.contains(&(source, time)));
            let key = (market.name(), source as u8, item);
            let first_look = first_look.query_row(key, |row| row.get(0))?;
            for day in prices.chunk_by(|a, b| a.time / DAY == b.time / DAY) {
                if let Some(last) = day.iter().copied().reduce(later)
                    && last.time >= since
                {
                    daily.push(Daily {
                        item,
                        day: last.time / DAY,
                        source,
                        price: last.price,
                        quantity: last.quantity,
                        fair_price: fair_price::at(last.time, &prices, self.midnight, first_look),
                    });
                }
            }
        }
        daily.sort_by_key(|day| (day.item, day.day, day.source));
        Ok(daily)
    }

    /// What each source last knew about these items, if it has a price. It goes by item, and the source that looked
    /// last comes first.
    pub fn now(&self, market: &Market, items: &[u32]) -> Result<Vec<Now>, Error> {
        let _tx = self.db.unchecked_transaction()?;
        let snapshots = self.snapshots(market)?;
        let scans = self.scans(market)?;
        let mut is_known = self.db.prepare(
            "SELECT 1 FROM items
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND source = ?2 AND item = ?3",
        )?;
        let mut find = self.db.prepare(FIND)?;
        let mut complete = self.db.prepare(
            "SELECT max(time) FROM scans
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND source = ?2 AND complete",
        )?;
        let mut without_levels = self.db.prepare(
            "SELECT max(time) FROM levels
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND source = ?2 AND item = ?3
                 AND levels = '[]'",
        )?;
        let mut doubt = self.db.prepare(
            "SELECT time, since, quantity FROM doubts
             WHERE market = (SELECT id FROM markets WHERE name = ?1) AND source = ?2 AND item = ?3",
        )?;
        let mut all = vec![];
        for snapshots in snapshots.chunk_by(|a, b| a.source == b.source) {
            let source = snapshots[0].source;
            let complete: Option<i64> =
                complete.query_row((market.name(), source as u8), |row| row.get(0))?;
            let looks = snapshots.partition_point(|snapshot| snapshot.kind != Kind::Closing);
            let (looks, closing) = snapshots.split_at(looks);
            for &item in items {
                let key = (market.name(), source as u8, item);
                if !is_known.exists(key)? {
                    continue;
                }
                let look = newest(&mut find, item, looks)?;
                let closing = newest(&mut find, item, closing)?;
                let mut prices: Vec<_> = look.into_iter().chain(closing).collect();
                self.sort(&mut prices, |time| scans.contains(&(source, time)));
                let Some(price) = prices.into_iter().reduce(later) else {
                    continue;
                };
                let mut now = Now {
                    source,
                    time: price.time,
                    state: State::Listed,
                    quantity: price.quantity,
                    price,
                };
                let without_levels: Option<i64> =
                    without_levels.query_row(key, |row| row.get(0))?;
                // A price from the time of a scan is one that it found, or a closing price, which can be from after it.
                // But if a look at just this item found nobody selling it in the same minute, someone had bought the
                // last one.
                let gone = complete
                    .filter(|time| *time > price.time)
                    .max(without_levels.filter(|time| *time >= price.time));
                if let Some(time) = gone {
                    now = Now {
                        time,
                        state: State::Gone,
                        quantity: Some(0),
                        ..now
                    };
                }
                let doubt = doubt.query_row(key, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
                // In a file, it's always about the newest look
                if let Some((time, since, quantity)) = doubt.optional()?
                    && time >= now.time
                {
                    now = Now {
                        time,
                        state: State::Doubted { since },
                        quantity,
                        ..now
                    };
                }
                all.push(now);
            }
        }
        all.sort_by_key(|now| (now.price.item, Reverse(now.time)));
        Ok(all)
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
        let built_in = || items::BUILT_IN.iter().find(|(number, _)| *number == item);
        Ok(match (name.optional()?, built_in()) {
            (Some(name), _) => name,
            (None, Some((_, name))) => (*name).to_owned(),
            (None, None) => format!("Item {item}"),
        })
    }

    /// Every time that a source saw prices in a market, then every day that it has closing prices for. It goes by
    /// source, and the newest comes first.
    fn snapshots(&self, market: &Market) -> Result<Vec<Snapshot>, Error> {
        let mut rows = self.db.prepare(
            "SELECT id, source, kind, time FROM snapshots
             WHERE market = (SELECT id FROM markets WHERE name = ?1)
             ORDER BY source, kind = ?2, time DESC, kind DESC",
        )?;
        let rows = rows.query_map((market.name(), Kind::Closing as u8), |row| {
            let (kind, time) = (row.get(2)?, row.get::<_, i64>(3)?);
            Ok(Snapshot {
                id: row.get(0)?,
                source: row.get(1)?,
                kind,
                time: self.time(kind, time),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// When each source looked at the whole market
    fn scans(&self, market: &Market) -> Result<BTreeSet<(Source, i64)>, Error> {
        let mut rows = self.db.prepare(
            "SELECT source, time FROM scans WHERE market = (SELECT id FROM markets WHERE name = ?1)",
        )?;
        let rows = rows.query_map([market.name()], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// When a snapshot's prices are from. For closing prices, it's 8 p.m., a good guess for those that don't say when
    /// their day's last scan was.
    fn time(&self, kind: Kind, saved: i64) -> i64 {
        match kind {
            Kind::Seen | Kind::Newest => saved,
            Kind::Closing => saved + self.midnight + 20 * HOUR,
        }
    }

    /// Puts an item's prices in order, from old to new. If the player browsed after the last scan of a day, its closing
    /// price isn't from before that. But a newest price from an even later scan is from another account.
    fn sort(&self, prices: &mut [Price], is_scan: impl Fn(i64) -> bool) {
        let date = |price: &Price| (price.time - self.midnight).div_euclid(DAY);
        let order = |price: &Price| (price.time, price.kind);
        prices.sort_unstable_by_key(order);
        for day in prices.chunk_by_mut(|a, b| date(a) == date(b)) {
            let browsed = |price: &&Price| price.kind == Kind::Newest && !is_scan(price.time);
            if let Some(Price { time, .. }) = day.iter().rfind(browsed).copied() {
                for closing in day.iter_mut().filter(|price| price.kind == Kind::Closing) {
                    closing.time = closing.time.max(time);
                }
                day.sort_unstable_by_key(order);
            }
        }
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

    /// Saves a copy of everything in a new file, as JSON. Undermine's prices aren't in it, because a copy could keep
    /// them for too long.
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
        let (watchlist, hidden, settings, names): (String, String, String, String) = tx.query_row(
            "SELECT (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?1),
                    (SELECT json_group_array(item ORDER BY place) FROM lists WHERE list = ?2),
                    (SELECT json_group_object(name, value ORDER BY name) FROM settings),
                    (SELECT json_group_object(item, name ORDER BY item) FROM names)",
            [List::Watchlist as u8, List::Hidden as u8],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        write!(
            file,
            r#"{{
"about": "A copy of what Forever Trade Desk had saved. A price is an item's number, what it cost in copper, and how many were listed. Times are in UTC. A closing price is the last one of its day by this computer's clock. A newest price is from a source that doesn't keep the others of that day. A doubt is when a source last saw a price that it didn't believe, since when, and how many were listed. A price level is a price, and how many cost that.",
"watchlist": {watchlist},
"hidden": {hidden},
"settings": {settings},
"names": {names}"#
        )?;

        // Rust writes a list of text the way JSON does
        let sources = format!("{:?}", Source::ALL.map(Source::name));
        for (list, rows) in [
            (
                "snapshots",
                "SELECT json_object('market', name, 'source', ?2 ->> (source - 1),
                     'kind', CASE kind WHEN 0 THEN 'newest' WHEN 1 THEN 'seen' ELSE 'closing' END,
                     'time', strftime(iif(kind = 2, '%Y-%m-%d', '%Y-%m-%dT%H:%M:%SZ'), time, 'unixepoch'),
                     'prices', json((SELECT json_group_array(json_array(item, price, quantity) ORDER BY item)
                                     FROM prices WHERE snapshot = snapshots.id)))
                 FROM snapshots JOIN markets ON markets.id = market
                 WHERE source <> ?1 ORDER BY name, source, time, kind",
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
                 WHERE source <> ?1 ORDER BY name, source, time",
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

/// Remembers which items have a price, and the first look at each.
fn add_items(tx: &Transaction, market: i64, source: Source, prices: &[Price]) -> Result<(), Error> {
    let mut items: BTreeMap<u32, Option<i64>> = BTreeMap::new();
    for prices in prices.chunk_by(|a, b| a.item == b.item) {
        let looks = prices.iter().filter(|price| price.kind == Kind::Seen);
        let first_look = items.entry(prices[0].item).or_default();
        *first_look = looks.map(|look| look.time).chain(*first_look).min();
    }
    let mut add = tx.prepare(
        "INSERT INTO items (market, source, item, first_look) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET first_look = excluded.first_look
         WHERE excluded.first_look < ifnull(first_look, excluded.first_look + 1)",
    )?;
    for (item, first_look) in items {
        add.execute((market, source as u8, item, first_look))?;
    }
    Ok(())
}

/// Adds prices to a market, and says how many are new. `last_scans` has the last scan of each date that has one.
fn add_prices(
    tx: &Transaction,
    market: i64,
    source: Source,
    mut prices: Vec<Price>,
    last_scans: &BTreeMap<i64, i64>,
) -> Result<usize, Error> {
    // If two are for the same item and time, the one that stays comes first, so the other doesn't count as new
    prices.sort_unstable_by_key(|p| (p.time, p.kind, p.item, Reverse((p.quantity, p.price))));

    let mut find = tx.prepare(
        "SELECT id FROM snapshots WHERE market = ?1 AND source = ?2 AND time = ?3 AND kind = ?4",
    )?;
    let mut start =
        tx.prepare("INSERT INTO snapshots (market, source, time, kind) VALUES (?1, ?2, ?3, ?4)")?;
    let mut saved = tx.prepare(
        "SELECT item, scan, quantity, price FROM prices WHERE snapshot = ?1 ORDER BY item",
    )?;
    let mut add = tx.prepare(
        "INSERT INTO prices (snapshot, item, price, quantity, scan) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT DO UPDATE SET price = excluded.price, quantity = excluded.quantity, scan = excluded.scan
         WHERE (ifnull(excluded.scan, -1), ifnull(excluded.quantity, -1), excluded.price)
             > (ifnull(scan, -1), ifnull(quantity, -1), price)",
    )?;
    let mut new = 0;
    for snapshot in prices.chunk_by(|a, b| (a.time, a.kind) == (b.time, b.kind)) {
        let Price { time, kind, .. } = snapshot[0];
        let scan = match kind {
            Kind::Seen | Kind::Newest => None,
            Kind::Closing => last_scans.get(&time).copied(),
        };
        let key = (market, source as u8, time, kind as u8);
        let id: i64 = match find.query_row(key, |row| row.get(0)).optional()? {
            Some(id) => id,
            None => start.insert(key)?,
        };
        // An addon's file has the same months of prices each time, and comparing them is faster than adding them again.
        // Both go by item, so one look through is enough.
        let mut saved = saved.query_map([id], |row| {
            let old: (Option<i64>, Option<u32>, i64) = (row.get(1)?, row.get(2)?, row.get(3)?);
            Ok((row.get::<_, u32>(0)?, old))
        })?;
        if snapshot.iter().all(|p| {
            let new = (scan, p.quantity, p.price);
            saved.any(|saved| saved.is_ok_and(|(item, old)| item == p.item && old >= new))
        }) {
            continue;
        }
        for p in snapshot {
            new += add.execute((id, p.item, p.price, p.quantity, scan))?;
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

fn add_scans(tx: &Transaction, market: i64, source: Source, scans: &[Scan]) -> Result<(), Error> {
    let mut add = tx.prepare(
        "INSERT INTO scans (market, source, time, complete) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET complete = 1 WHERE excluded.complete > complete",
    )?;
    for scan in scans {
        add.execute((market, source as u8, scan.time, scan.complete))?;
    }
    Ok(())
}

/// Some time when a source saw prices, or a day that it has closing prices for
struct Snapshot {
    id: i64,
    source: Source,
    kind: Kind,
    time: i64,
}

/// What a snapshot has for an item
const FIND: &str = "SELECT price, quantity, scan FROM prices WHERE snapshot = ?1 AND item = ?2";

/// The first price of an item in these snapshots, which go from new to old
fn newest(find: &mut Statement, item: u32, snapshots: &[Snapshot]) -> Result<Option<Price>, Error> {
    for snapshot in snapshots {
        let price = find.query_row((snapshot.id, item), |row| {
            let scan: Option<i64> = row.get(2)?;
            Ok(Price {
                item,
                time: scan.unwrap_or(snapshot.time),
                kind: snapshot.kind,
                price: row.get(0)?,
                quantity: row.get(1)?,
            })
        });
        if let Some(price) = price.optional()? {
            return Ok(Some(price));
        }
    }
    Ok(None)
}

/// The newer one of two prices that are in order. If a day closed with the price that its last look saw, that look says
/// better how many were listed.
fn later(one: Price, next: Price) -> Price {
    let is_the_same = (one.time, one.price) == (next.time, next.price);
    if is_the_same && next.kind == Kind::Closing {
        one
    } else {
        next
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

impl FromSql for Kind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let number = value.as_i64()?;
        let kind = [Self::Seen, Self::Newest, Self::Closing]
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
    use std::process::Command;
    use std::thread;

    use super::*;
    use crate::forever_trading;
    use crate::market::MarketReport;

    const MINUTE: i64 = 60;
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

    /// That price as the last one of its day
    fn daily(source: Source, price: Price) -> Daily {
        Daily {
            item: price.item,
            day: price.time / DAY,
            source,
            price: price.price,
            quantity: price.quantity,
            fair_price: None,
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

    fn levels(item: u32, time: i64, levels: &[(i64, u32)]) -> PriceLevels {
        PriceLevels {
            item,
            time,
            levels: levels.to_vec(),
        }
    }

    #[test]
    fn no_source_replaces_another() {
        let folder = Folder::new("sources");
        let mut storage = Storage::open(&folder.0).unwrap();
        let all = [1, 2, 3, 4].map(|n| price(2589, MIDNIGHT, n * 100, n as u32));
        let mut expected = vec![];
        for (source, price) in Source::ALL.into_iter().zip(all).rev() {
            assert_eq!(storage.add(source, prices([price])).unwrap(), 1);
            expected.insert(0, daily(source, price));
        }
        assert_eq!(storage.daily(&here(), &[2589], 0).unwrap(), expected);
        assert_eq!(storage.daily(&elsewhere(), &[2589], 0).unwrap(), []);
    }

    #[test]
    fn the_price_with_more_listed_stays_or_else_the_higher_one() {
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
            for (source, batches, new) in [
                (Source::ForeverTrading, vec![vec![goes, stays]], 1),
                (Source::Auctionator, vec![vec![stays, goes]], 1),
                (
                    Source::Undermine,
                    vec![vec![goes], vec![stays], vec![goes]],
                    2,
                ),
            ] {
                let add = |batch| storage.add(source, prices(batch)).unwrap();
                assert_eq!(batches.into_iter().map(add).sum::<usize>(), new);
                let found = storage.daily(&here(), &[item], 0).unwrap();
                assert_eq!(found.last(), Some(&daily(source, stays)));
            }
        }
    }

    #[test]
    fn daily_prices_go_by_item_then_day_then_source() {
        let folder = Folder::new("sorted");
        let mut storage = Storage::open(&folder.0).unwrap();
        let mut sorted = vec![];
        for item in [1, 2] {
            for day in [0, 1] {
                for source in [Source::Auctionator, Source::Undermine] {
                    let copper = |day| i64::from(item) * 100 + day * 10 + source as i64;
                    let price = price(item, MIDNIGHT + day * DAY, copper(day), 1);
                    sorted.push(Daily {
                        // From the same item and source
                        fair_price: (day == 1).then_some(copper(0)),
                        ..daily(source, price)
                    });
                    let new = prices([price]);
                    assert_eq!(storage.add(source, new).unwrap(), 1);
                }
            }
        }
        assert_eq!(storage.daily(&here(), &[2, 1], 0).unwrap(), sorted);
    }

    #[test]
    fn a_days_fair_price_goes_by_what_was_known_then() {
        let folder = Folder::new("fair");
        let mut numbers = Numbers(1);
        // In New Zealand and in Hawaii
        for midnight in [-13, 10] {
            let mut storage = Storage::open(&folder.0.join(midnight.to_string())).unwrap();
            storage.midnight = midnight * HOUR;
            let date = |price: Price| (price.time - midnight * HOUR).div_euclid(DAY) * DAY;
            // An addon keeps every look at the first item, but only from the fourth evening on
            let is_kept = |item, time| item == 1 && time >= MIDNIGHT + 3 * DAY + 21 * HOUR;

            let mut file = MarketReport::default();
            let mut newest = [None; 2];
            let mut said = BTreeMap::new();
            for hours in (0..10).flat_map(|day| [1, 3, 19, 23].map(|hour| day * 24 + hour)) {
                let time = MIDNIGHT + hours * HOUR;
                for (item, newest) in (1..).zip(&mut newest) {
                    let (copper, listed) = (1 + numbers.below(1_000), numbers.below(50));
                    let look = price(item, time, copper as i64, listed as u32);
                    if let Some(last) = newest.replace(look).filter(|last| date(*last) < date(look))
                    {
                        let (kind, time) = (Kind::Closing, date(last));
                        file.prices.push(Price { kind, time, ..last });
                    }
                    if is_kept(item, time) {
                        file.prices.push(look);
                    }
                }
                file.scans.push(Scan {
                    time,
                    complete: false,
                });
                let mut file = file.clone();
                let newest = newest
                    .into_iter()
                    .flatten()
                    .filter(|look| !is_kept(look.item, time));
                file.prices.extend(newest.map(|look| Price {
                    kind: Kind::Newest,
                    ..look
                }));
                storage.add(Source::ForeverTrading, report(file)).unwrap();
                for day in storage.daily(&here(), &[1, 2], time).unwrap() {
                    said.insert((day.item, day.day), day);
                }
            }
            // In UTC, the first day has parts of two days there, so it has a fair price already
            assert_eq!(said.len(), 20);
            assert!(said.values().all(|day| day.fair_price.is_some()));

            // It doesn't matter how far back the app asks for either
            for since in (0..10).map(|day| MIDNIGHT + day * DAY) {
                let mut expected: Vec<_> = said.values().copied().collect();
                expected.retain(|day| day.day * DAY >= since);
                let found = storage.daily(&here(), &[1, 2], since).unwrap();
                assert_eq!(found, expected, "{midnight} {since}");
            }
        }
    }

    #[test]
    fn a_days_fair_price_goes_by_older_prices() {
        let folder = Folder::new("older");
        let mut storage = Storage::open(&folder.0).unwrap();
        // Where the day ends last of all, it's noon at midnight UTC
        storage.midnight = 12 * HOUR;
        let source = Source::Auctionator;
        let mut add = |source, report| storage.add(source, report).unwrap();
        let yesterday = MIDNIGHT - 2 * DAY;
        let at_1_pm = |item| price(item, yesterday + 25 * HOUR, 10, 1);
        let [first, second] = [1, 2].map(|item| price(item, MIDNIGHT - 9 * DAY, 10, 1));
        // None of these is a look at the second item here
        add(source, in_the_other_market(prices([second])));
        add(Source::ForeverTrading, prices([second]));
        add(source, closing(second, []));
        for item in [1, 2] {
            add(source, closing(price(item, yesterday, 20, 1), []));
        }
        // There was a look at the first item before that, so its closing price doesn't count
        let [look, other] = [1, 2].map(at_1_pm);
        add(source, prices([look, other, first, look, other, look]));
        // This day's noon was exactly 4 days ago
        add(source, closing(price(3, MIDNIGHT - 5 * DAY, 30, 1), []));

        let now = [1, 2, 3].map(|item| price(item, MIDNIGHT, 99, 1));
        add(source, prices(now));
        let days = storage.daily(&here(), &[1, 2, 3], MIDNIGHT).unwrap();
        let fair: Vec<_> = days.iter().map(|day| day.fair_price).collect();
        assert_eq!(fair, [Some(10), Some(20), Some(30)]);
    }

    #[test]
    fn a_day_has_the_last_price_before_midnight_utc() {
        let folder = Folder::new("days");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let first = price(2589, MIDNIGHT - 100, 1, 1);
        let last = price(2589, MIDNIGHT - 1, 2, 1);
        let next = price(2589, MIDNIGHT, 3, 1);
        let source = Source::ForeverTrading;
        let file = MarketReport {
            prices: vec![next, last, first],
            // It says nothing about when those were
            scans: vec![Scan {
                time: MIDNIGHT + HOUR,
                complete: false,
            }],
            ..MarketReport::default()
        };
        storage.add(source, report(file)).unwrap();
        let since = |time| storage.daily(&here(), &[2589], time).unwrap();
        assert_eq!(since(0), [daily(source, last), daily(source, next)]);
        assert_eq!(since(MIDNIGHT), [daily(source, next)]);
        assert_eq!(since(MIDNIGHT + 1), []);
    }

    #[test]
    fn a_closing_price_counts_for_the_utc_day_of_its_last_scan() {
        let folder = Folder::new("closing");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        for (item, (midnight, scans, day)) in (1..).zip([
            // America: from the afternoon on, it's the next day in UTC
            (8, &[0, 15][..], 0),
            (8, &[16, 15], 1),
            (8, &[], 1), // the evening is the best guess
            (5, &[], 1),
            (0, &[23], 0),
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
            let scans = scans.iter().map(|hour| start + hour * HOUR);
            // These two are from other days
            let scans = [start - 1].into_iter().chain(scans).chain([start + DAY]);
            let file = closing(price, scans);
            // And this one is from another file
            let other = scan(start + 23 * HOUR, true);
            for add in [other.clone(), file, other] {
                storage.add(source, add).unwrap();
            }
            let expected = Daily {
                day: price.time / DAY + day,
                ..daily(source, price)
            };
            let found = storage.daily(&here(), &[item], 0).unwrap();
            assert_eq!(found, [expected], "{midnight} {item}");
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
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for (item, order) in (1..).zip(orders) {
            let file = |n: usize| {
                let (copper, listed, scan) = files[n];
                let price = price(item, MIDNIGHT, copper, listed);
                (price, closing(price, scan.map(|time| MIDNIGHT + time)))
            };
            for n in order {
                storage.add(source, file(n).1).unwrap();
            }
            let since = MIDNIGHT + 22 * HOUR;
            let found = storage.daily(&here(), &[item], since).unwrap();
            assert_eq!(found, [daily(source, file(1).0)], "{order:?}");
            // Nothing in that one is better than what's saved
            assert_eq!(storage.add(source, file(2).1).unwrap(), 0);
        }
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
    fn a_closing_price_is_the_last_one_of_its_day() {
        let folder = Folder::new("last");
        let mut storage = Storage::open(&folder.0).unwrap();
        // In America, a day goes on after this scan, but in UTC, the next one starts
        storage.midnight = 8 * HOUR;
        let source = Source::ForeverTrading;
        let scan = MIDNIGHT + DAY - 1;
        for (item, kind) in [(1, Kind::Seen), (2, Kind::Newest)] {
            let look = |time, copper| Price {
                kind,
                ..price(item, time, copper, 7)
            };
            let closes = |copper| closing(price(item, MIDNIGHT, copper, 9), [scan]);
            let mut last = |new| {
                storage.add(source, new).unwrap();
                let now = storage.now(&here(), &[item]).unwrap()[0].price;
                let days = storage.daily(&here(), &[item], 0).unwrap();
                assert_eq!(days.last(), Some(&daily(source, now)));
                (now.time - scan, now.price, now.quantity.unwrap())
            };
            assert_eq!(last(closes(80)), (0, 80, 9));
            assert_eq!(last(prices([look(scan - DAY / 2, 80)])), (0, 80, 9));
            // The last scan saw another price, so there was a look after it that the file doesn't have the time of
            assert_eq!(last(prices([look(scan, 100)])), (0, 80, 9));
            // If it's the same price, the scan's is the one that says how many were listed then
            assert_eq!(last(closes(100)), (0, 100, 7));
            // This look was after the last scan in the file with the closing price. If the addon keeps every look, it's
            // from another account. If it keeps only the newest one, the closing price is from an even later look.
            let expected = if kind == Kind::Seen {
                (1, 90, 7)
            } else {
                (1, 100, 9)
            };
            assert_eq!(last(prices([look(scan + 1, 90)])), expected);

            let next = price(item, MIDNIGHT + 2 * DAY, 1, 1);
            storage.add(source, prices([next])).unwrap();
            let days = storage.daily(&here(), &[item], next.time).unwrap();
            assert_eq!(days[0].fair_price, Some(expected.1));
        }
    }

    #[test]
    fn another_accounts_scan_can_be_newer_than_a_closing_price() {
        let folder = Folder::new("account");
        let mut storage = Storage::open(&folder.0).unwrap();
        storage.midnight = 0;
        let source = Source::ForeverTrading;
        let last = |storage: &Storage| {
            let now = storage.now(&here(), &[2589]).unwrap()[0].price;
            let days = storage.daily(&here(), &[2589], 0).unwrap();
            assert_eq!(days, [daily(source, now)]);
            now.price
        };
        let [morning, evening] = [10, 20].map(|hour| MIDNIGHT + hour * HOUR);
        let closes = closing(price(2589, MIDNIGHT, 100, 1), [morning]);
        storage.add(source, closes).unwrap();
        let newest = Price {
            kind: Kind::Newest,
            ..price(2589, evening, 90, 1)
        };
        storage.add(source, prices([newest])).unwrap();

        // The player was browsing in the evening, so the closing price is from an even later look
        let elsewhere = in_the_other_market(scan(evening, true));
        storage.add(source, elsewhere).unwrap();
        let another = Source::Auctionator;
        storage.add(another, scan(evening, true)).unwrap();
        assert_eq!(last(&storage), 100);
        // It was a scan, and the file with the closing price would have it if it were from the same account
        storage.add(source, scan(evening, false)).unwrap();
        assert_eq!(last(&storage), 90);
    }

    #[test]
    fn a_look_is_newer_than_a_newest_price_from_the_same_minute() {
        let folder = Folder::new("minute");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        for (item, copper) in [(1, 90), (2, 100)] {
            let look = price(item, MIDNIGHT, 100, 5);
            // It's from an older file. In one with that look, it says nothing more.
            let newest = Price {
                kind: Kind::Newest,
                price: copper,
                quantity: Some(9),
                ..look
            };
            storage.add(source, prices([newest, look])).unwrap();
            let days = storage.daily(&here(), &[item], 0).unwrap();
            assert_eq!(days, [daily(source, look)]);
            assert_eq!(storage.now(&here(), &[item]).unwrap()[0].price, look);
        }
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
            let expected = Daily {
                fair_price: (n == 1).then_some(100),
                ..daily(source, seen)
            };
            assert_eq!(days.last(), Some(&expected));
        }
    }

    #[test]
    fn midnight_is_when_it_is_on_this_computer() {
        // A program can't safely change its own time zone, so this test starts itself again for each one
        const HOURS: &str = "HOURS_AFTER_MIDNIGHT_UTC";
        if let Ok(hours) = env::var(HOURS) {
            let folder = Folder::new("midnight");
            let midnight = Storage::open(&folder.0).unwrap().midnight;
            assert_eq!(midnight, hours.parse::<i64>().unwrap() * HOUR);
            return;
        }
        for (zone, hours) in [("EST5EDT", "5"), ("UTC0", "0"), ("CET-1CEST", "-1")] {
            let test = "storage::tests::midnight_is_when_it_is_on_this_computer";
            let ran = Command::new(env::current_exe().unwrap())
                .args([test, "--exact"])
                .envs([("TZ", zone), (HOURS, hours)])
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&ran.stdout);
            assert!(said.contains("1 passed"), "{zone}: {said}");
        }
    }

    #[test]
    fn what_a_source_saw_last_counts() {
        let folder = Folder::new("now");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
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
        let doubt = |item, minutes, since| {
            report(MarketReport {
                doubts: vec![Doubt {
                    item,
                    time: at(minutes),
                    since: at(since),
                    quantity: Some(9),
                }],
                ..MarketReport::default()
            })
        };

        let listed = |price: Price| (State::Listed, price.time, price.quantity, price);
        let gone = |minutes, price| (State::Gone, at(minutes), Some(0), price);
        let doubted = |minutes, since, price| {
            let state = State::Doubted { since: at(since) };
            (state, at(minutes), Some(9), price)
        };
        for (source, new, expected) in [
            (source, prices([first]), listed(first)),
            (source, full_scan(0), listed(first)), // the one that found it
            (source, scan(at(1), false), listed(first)), // it may have missed some
            // These say nothing about it
            (Source::Auctionator, full_scan(9), listed(first)),
            (Source::Auctionator, doubt(2589, 9, 9), listed(first)),
            (source, in_the_other_market(full_scan(9)), listed(first)),
            (
                source,
                in_the_other_market(doubt(2589, 9, 9)),
                listed(first),
            ),
            (source, found(4306, 9, &[]), listed(first)),
            (source, doubt(4306, 9, 9), listed(first)),
            (source, found(2589, -1, &[]), listed(first)),
            (source, doubt(2589, -1, -1), listed(first)),
            // Someone buys the last ones in the same minute
            (source, found(2589, 0, &[]), gone(0, first)),
            (source, found(2589, 1, &[(100, 7)]), listed(first)),
            // Nobody sells it any more
            (source, full_scan(3), gone(3, first)),
            (source, full_scan(2), gone(3, first)), // from an older file
            // Then someone does, for so little that it's doubted
            (source, doubt(2589, 5, 4), doubted(5, 4, first)),
            (source, full_scan(5), doubted(5, 4, first)), // the one that found it
            (source, doubt(2589, 4, 4), doubted(5, 4, first)), // from an older file
            (source, found(2589, 6, &[]), gone(6, first)),
            // The price was believed, until a scan in the same minute
            (source, prices([second]), listed(second)),
            (source, doubt(2589, 8, 8), doubted(8, 8, second)),
            (source, prices([third]), listed(third)),
        ] {
            storage.add(source, new).unwrap();
            let now = storage.now(&here(), &[2589]).unwrap();
            let [now] = now[..] else { panic!("{now:?}") };
            assert_eq!((now.state, now.time, now.quantity, now.price), expected);
        }
        // Without a price, there's nothing to show
        assert_eq!(storage.now(&here(), &[4306]).unwrap(), []);
        assert_eq!(storage.now(&elsewhere(), &[2589]).unwrap(), []);
    }

    #[test]
    fn the_source_that_looked_last_comes_first() {
        let folder = Folder::new("newest");
        let mut storage = Storage::open(&folder.0).unwrap();
        for (source, minutes) in [
            (Source::ForeverTrading, [1, 2]),
            (Source::Auctionator, [3, 2]),
            (Source::Undermine, [2, 9]),
        ] {
            let [one, two] = minutes.map(|minutes| MIDNIGHT + minutes * MINUTE);
            let both = [price(1, one, 100, 1), price(2, two, 100, 1)];
            storage.add(source, prices(both)).unwrap();
        }
        // It looked for the second one too, but didn't find it
        let source = Source::ForeverTrading;
        storage
            .add(source, scan(MIDNIGHT + 3 * MINUTE, true))
            .unwrap();
        let now = storage.now(&here(), &[2, 1]).unwrap();
        let now: Vec<_> = now.iter().map(|now| (now.price.item, now.source)).collect();
        let expected = [
            (1, Source::ForeverTrading), // both looked in the third minute
            (1, Source::Auctionator),
            (1, Source::Undermine),
            (2, Source::Undermine),
            (2, Source::ForeverTrading),
            (2, Source::Auctionator),
        ];
        assert_eq!(now, expected);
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
            match numbers.below(7) {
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
                5 => file.prices.push(Price {
                    kind: Kind::Newest,
                    ..price
                }),
                _ => file.prices.push(price),
            }
        }

        let folder = Folder::new("order");
        let mut first = None;
        for run in 0..6 {
            let mut storage = Storage::open(&folder.0.join(run.to_string())).unwrap();
            for (source, file) in &files {
                storage.add(*source, file.clone()).unwrap();
            }
            let result = || {
                let markets = [here(), elsewhere()].map(|market| {
                    let items = [1, 2, 3];
                    let levels = items.map(|item| storage.levels(&market, item).unwrap());
                    let daily = storage.daily(&market, &items, 0).unwrap();
                    (daily, storage.now(&market, &items).unwrap(), levels)
                });
                (everything(&storage), markets)
            };
            assert_eq!(result(), result());
            assert_eq!(result(), *first.get_or_insert_with(result));
            numbers.shuffle(&mut files);
        }
    }

    #[test]
    fn adding_something_again_changes_nothing() {
        let folder = Folder::new("again");
        let mut storage = Storage::open(&folder.0).unwrap();
        let source = Source::ForeverTrading;
        let all: Vec<_> = (1..500).map(|n| price(n, MIDNIGHT, 100, n)).collect();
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
            scans: [false, true].map(|complete| Scan { time, complete }).into(),
        });
        whole.names.insert(1, "Name".into());
        assert_eq!(storage.add(source, whole.clone()).unwrap(), 499);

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
        drop(storage);

        let storage = Storage::open(&folder.0).unwrap();
        assert_eq!(storage.items_on(List::Watchlist).unwrap(), [14047, 2589]);
        assert_eq!(storage.items_on(List::Hidden).unwrap(), [13468]);
        let market = storage.setting("market").unwrap();
        assert_eq!(market.unwrap(), "eu-normal-alliance");
        assert_eq!(storage.setting("limit").unwrap(), None);
    }

    #[test]
    fn a_copy_has_everything_but_undermines_prices() {
        let folder = Folder::new("copy");
        let mut storage = Storage::open(&folder.0).unwrap();
        let closing = Price {
            kind: Kind::Closing,
            ..price(2589, MIDNIGHT, 120, None)
        };
        let mut report = report(MarketReport {
            // The looks have the same time as the closing price
            prices: vec![
                price(4306, MIDNIGHT, 300, 2),
                price(2589, MIDNIGHT, 124, 1),
                closing,
                Price {
                    kind: Kind::Newest,
                    ..price(13468, MIDNIGHT, 500, 3)
                },
            ],
            doubts: vec![Doubt {
                item: 2589,
                time: MIDNIGHT,
                since: MIDNIGHT - MINUTE,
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
                    time: MIDNIGHT,
                    complete: true,
                },
            ],
        });
        let undermines = report.clone();
        report.names.insert(4306, r#"A "quoted" name"#.into());
        storage.add(Source::GoonbergTerminal, report).unwrap();
        storage.add(Source::Undermine, undermines).unwrap();
        storage.put_on(List::Watchlist, 14047).unwrap();
        storage.put_on(List::Watchlist, 2589).unwrap();
        storage.put_on(List::Hidden, 13468).unwrap();
        storage.set("market", "eu-normal-alliance").unwrap();
        storage.set("game", r"D:\Games").unwrap();

        let path = folder.0.join("copy.json");
        storage.export(&path).unwrap();
        let copy = fs::read_to_string(&path).unwrap();
        let (about, rest) = copy.split_at(copy.find("\"watchlist\"").unwrap());
        assert!(about.starts_with("{\n\"about\": \"A copy of what Forever Trade Desk had saved."));
        let from = r#""market":"eu-normal-alliance","source":"Goonberg Terminal""#;
        let expected = r#""watchlist": [14047,2589],
"hidden": [13468],
"settings": {"game":"D:\\Games","market":"eu-normal-alliance"},
"names": {"4306":"A \"quoted\" name"},
"snapshots": [
{FROM,"kind":"newest","time":"2024-10-04T00:00:00Z","prices":[[13468,500,3]]},
{FROM,"kind":"seen","time":"2024-10-04T00:00:00Z","prices":[[2589,124,1],[4306,300,2]]},
{FROM,"kind":"closing","time":"2024-10-04","prices":[[2589,120,null]]}
],
"doubts": [
{FROM,"item":2589,"time":"2024-10-04T00:00:00Z","since":"2024-10-03T23:59:00Z","quantity":9}
],
"levels": [
{FROM,"item":2589,"time":"1970-01-01T00:01:30Z","levels":[[120,1],[124,5]]},
{FROM,"item":4306,"time":"1970-01-01T00:01:30Z","levels":[]}
],
"scans": [
{FROM,"time":"1970-01-01T00:01:30Z","complete":false},
{FROM,"time":"2024-10-04T00:00:00Z","complete":true}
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
                let prices = prices([price(item, MIDNIGHT + n, 100, 1)]);
                let new = storage.add(Source::ForeverTrading, prices);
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
        assert_eq!(two.daily(&here(), &[1, 2], 0).unwrap().len(), 2);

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
        let all: Vec<_> = (1..5_000).map(|n| price(n, MIDNIGHT, 100, n)).collect();
        storage.add(Source::ForeverTrading, prices(all)).unwrap();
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
        let all = (0..5_000).map(|n| price(1 + n % 500, MIDNIGHT + i64::from(n / 500), 100, n));
        let mut report = prices(all.collect::<Vec<_>>());
        let market = report.markets.get_mut(&here()).unwrap();
        market.levels = (1..500)
            .map(|item| levels(item, MIDNIGHT, &[(100, 1); 9]))
            .collect();
        market.scans = (0..500)
            .map(|n| Scan {
                time: n,
                complete: true,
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
