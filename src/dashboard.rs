//! What the dashboard shows of a market: its key commodities, the watchlist, and the numbers behind them. It also has
//! everything that an item's page shows.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::market::{Kind, Market, PriceLevels, Source};
use crate::signals::{self, Flag, MONTH, Numbers, Thresholds};
use crate::storage::{Error, KnownMarket, Now, Saved, State, Storage};

/// The longest view of the chart, in days
pub const LONGEST_VIEW: i64 = 90;

/// If there's no price from the day that a number is compared with, one from this many days earlier or later will do.
const CLOSE: i64 = 3;

/// Up to this many percent away is near a price.
pub const NEAR: i64 = 5;

/// All days are counted from 1970 in UTC.
#[derive(Clone, Debug, PartialEq)]
pub struct Dashboard {
    pub market: Market,
    /// When the newest price is from, in seconds since 1970, UTC
    pub newest: i64,
    /// A time to take the last day's date from, if a source says when it saw any item then
    pub last_look: Option<i64>,
    /// The first day with a price, and the last one
    pub first_day: i64,
    pub today: i64,
    /// How many of the last 30 days have a price
    pub days: usize,
    /// Everything in the table, the busiest first
    pub items: Vec<Item>,
    /// When each source last scanned the market
    pub scans: Vec<(Source, i64)>,
    /// Where the flags start
    pub thresholds: Thresholds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: u32,
    pub name: String,
    pub is_watched: bool,
    /// If the user doesn't want it on the dashboard
    pub is_hidden: bool,
    /// If it's one of the key commodities, which the market's numbers and the chart are about
    pub is_key: bool,
    /// It's nothing if nobody has looked for the item in this market.
    pub now: Option<Now>,
    /// One price for each day that has any, the oldest first
    pub daily: Vec<Saved>,
    /// How many were listed at each price, when a source last looked that closely. If a newer look found none, that
    /// counts instead.
    pub levels: Option<(Source, PriceLevels)>,
    pub numbers: Numbers,
    /// The most important one comes first
    pub flags: Vec<Flag>,
}

impl Dashboard {
    /// `watched` and `hidden` are the items on the user's two lists.
    pub fn load(
        storage: &Storage,
        known: &KnownMarket,
        watched: &[u32],
        hidden: &[u32],
        thresholds: &Thresholds,
    ) -> Result<Self, Error> {
        let KnownMarket { market, newest, .. } = known;
        let days = storage.days(market)?;
        let today = days.first().copied().unwrap_or_default();
        let first_day = days.last().copied().unwrap_or_default();
        let is_recent = |day: &&i64| **day > today - MONTH;
        let days = days.iter().filter(is_recent).count();

        let everything = storage.daily_of_all(market, today - MONTH + 1)?;
        let looks = everything
            .iter()
            .filter(|price| price.day() == today && price.kind != Kind::Daily);
        let last_look = looks.map(Saved::dated).max();
        let key_items = signals::key_items(&everything, days, hidden);
        let only_watched = watched.iter().filter(|item| !key_items.contains(item));
        let ids: Vec<_> = key_items.iter().chain(only_watched).copied().collect();

        let mut dashboard = Self {
            market: market.clone(),
            newest: *newest,
            last_look,
            first_day,
            today,
            days,
            items: vec![],
            scans: storage.last_scans(market)?,
            thresholds: *thresholds,
        };
        dashboard.items = dashboard.load_items(storage, &ids, watched, hidden)?;
        for item in &mut dashboard.items {
            item.is_key = key_items.contains(&item.id);
        }
        // Without a look at it, nobody knows if someone is selling it
        dashboard
            .items
            .retain(|item| item.now.is_some() || item.is_watched);
        dashboard.items.sort_by_cached_key(|item| {
            let old = item
                .daily
                .partition_point(|price| price.day() <= today - MONTH);
            Reverse(signals::turnover(&item.daily[old..]))
        });
        Ok(dashboard)
    }

    /// Any items of this market, in this order. They don't have to be on the dashboard, and then they aren't key items.
    pub fn load_items(
        &self,
        storage: &Storage,
        ids: &[u32],
        watched: &[u32],
        hidden: &[u32],
    ) -> Result<Vec<Item>, Error> {
        let now = storage.now(&self.market, ids)?;
        let mut now: BTreeMap<_, _> = now.into_iter().map(|now| (now.item, now)).collect();
        // An item's numbers go by its own last 30 days, and its last price can be from long ago. Most go back as far as
        // each other, and then it's faster to read them together.
        let start = self.today - LONGEST_VIEW;
        let mut groups: BTreeMap<_, Vec<u32>> = BTreeMap::new();
        for id in ids {
            let last_day = now.get(id).and_then(|now| Some(now.prices.first()?.day()));
            let first = last_day.unwrap_or(start).min(start) - MONTH;
            groups.entry(first).or_default().push(*id);
        }
        let mut daily: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (first, ids) in groups {
            for price in storage.daily(&self.market, &ids, first)? {
                daily.entry(price.item).or_default().push(price);
            }
            // The chart also needs the last price before its first day, and that can be from even longer ago. So can the
            // one before the last price.
            let is_late = |id: &u32| {
                let days = daily.get(id);
                days.is_none_or(|days| days.len() < 2 || days[0].day() > start)
            };
            let late: Vec<_> = ids.into_iter().filter(is_late).collect();
            for price in storage.before(&self.market, &late, first)? {
                daily.entry(price.item).or_default().insert(0, price);
            }
        }

        let item = |id: &u32| {
            let (now, daily) = (now.remove(id), daily.remove(id).unwrap_or_default());
            let numbers = now.as_ref().map(|now| Numbers::new(now, &daily));
            let numbers = numbers.unwrap_or_default();
            let levels = storage.levels(&self.market, *id)?.into_iter();
            let mut levels = levels.max_by_key(|(source, levels)| (levels.time, Reverse(*source)));
            if let Some(now) = now.as_ref().filter(|now| now.state == State::Gone)
                && levels
                    .as_ref()
                    .is_none_or(|(_, levels)| levels.time < now.time)
            {
                // That look found none at any price
                let none = PriceLevels {
                    item: *id,
                    time: now.time,
                    levels: vec![],
                };
                levels = Some((now.source, none));
            }
            Ok(Item {
                id: *id,
                name: storage.name(*id)?,
                is_watched: watched.contains(id),
                is_hidden: hidden.contains(id),
                is_key: false,
                now,
                daily,
                levels,
                numbers,
                flags: numbers.flags(&self.thresholds),
            })
        };
        ids.iter().map(item).collect()
    }

    pub fn key_items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.is_key)
    }

    /// How far the middle of the key items was from normal on a day. 0.1 is 10% above.
    pub fn middle(&self, day: i64) -> Option<f64> {
        let items = self.key_items();
        let mut all: Vec<_> = items.filter_map(|item| item.against_normal(day)).collect();
        all.sort_unstable_by(f64::total_cmp);
        let middle = all.len() / 2;
        let high = *all.get(middle)?;
        Some(if all.len() % 2 == 0 {
            f64::midpoint(all[middle - 1], high)
        } else {
            high
        })
    }

    /// The day a week ago, and the same for it. If there were no prices yet, it's the first day that had some.
    pub fn middle_a_week_ago(&self) -> Option<(i64, f64)> {
        let week_ago = self.today - signals::WEEK as i64;
        let day = week_ago.max(self.first_day);
        let middle = self.middle(day).filter(|_| day - week_ago <= CLOSE)?;
        Some((day, middle))
    }

    /// How many key items are below normal, near it and above it
    pub fn spread(&self) -> [usize; 3] {
        let all = self.key_items();
        let all: Vec<_> = all
            .filter_map(|item| item.numbers.against_normal())
            .collect();
        let below = all.iter().filter(|percent| **percent < -NEAR).count();
        let above = all.iter().filter(|percent| **percent > NEAR).count();
        [below, all.len() - below - above, above]
    }

    /// The items with a signal, by their first flag. The furthest past its threshold comes first.
    pub fn signals(&self) -> Vec<(&Item, Flag)> {
        self.by_flag(|item| item.flags.first().filter(|flag| flag.is_signal()))
    }

    /// The items that have one of these flags, in the same order. An item can have another one first.
    pub fn flagged(&self, flags: &[Flag]) -> Vec<(&Item, Flag)> {
        self.by_flag(|item| item.flags.iter().find(|flag| flags.contains(flag)))
    }

    /// The items for which this finds a flag
    fn by_flag(&self, find: impl Fn(&Item) -> Option<&Flag>) -> Vec<(&Item, Flag)> {
        let items = self.items.iter();
        let mut items: Vec<_> = items
            .filter_map(|item| Some((item, *find(item)?)))
            .collect();
        items.sort_by_key(|(item, flag)| {
            let how_far = match flag {
                Flag::Falling | Flag::Rising => item.numbers.trend(),
                Flag::ManyListed => item.numbers.times_usual(),
                _ => None,
            };
            (*flag, Reverse(how_far.map(i64::abs)))
        });
        items
    }
}

impl Item {
    /// The price now, or the last one if nobody is selling it
    pub fn last(&self) -> Option<&Saved> {
        self.now.as_ref()?.prices.first()
    }

    /// What it cost on a day, or the last time before that
    pub fn on(&self, day: i64) -> Option<&Saved> {
        let before = self.daily.partition_point(|price| price.day() <= day);
        self.daily[..before].last()
    }

    /// How far that was from what's normal now. 0.1 is 10% above.
    pub fn against_normal(&self, day: i64) -> Option<f64> {
        Some(self.on(day)?.price as f64 / self.numbers.normal? as f64 - 1.0)
    }

    /// The price to compare today's with, from the first day of a view. If it had none, it's the one from the closest
    /// day that did, at most 3 days away. If two are as close, it's the later one.
    pub fn first(&self, day: i64) -> Option<&Saved> {
        let closest = self
            .daily
            .iter()
            .rev()
            .min_by_key(|price| price.day().abs_diff(day))?;
        let is_last = self.daily.last() == Some(closest);
        (closest.day().abs_diff(day) <= CLOSE as u64 && !is_last).then_some(closest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items;
    use crate::market::{Doubt, MarketReport, Price, Report, Scan};
    use crate::storage::List;
    use crate::test_folder::Folder;

    const DAY: i64 = 24 * 60 * 60;
    /// The market's newest day, and when it was scanned
    const TODAY: i64 = 20_800;
    const NOW: i64 = TODAY * DAY + 20 * 60 * 60;

    /// A price from the scan on a day, counted back from today
    fn price(item: u32, days_ago: i64, price: i64, quantity: u32) -> Price {
        Price {
            item,
            time: NOW - days_ago * DAY,
            kind: Kind::Seen,
            price,
            quantity: Some(quantity),
        }
    }

    /// Saved data with these prices, from whole scans
    fn storage(folder: &Folder, prices: Vec<Price>) -> Storage {
        let scan = Scan {
            time: NOW,
            complete: true,
        };
        let mut storage = Storage::open(&folder.0).unwrap();
        add(
            &mut storage,
            MarketReport {
                prices,
                scans: vec![scan],
                ..MarketReport::default()
            },
        );
        storage
    }

    fn add(storage: &mut Storage, report: MarketReport) {
        let market = Market::named("eu-normal-alliance").unwrap();
        let report = Report {
            markets: [(market, report)].into(),
            ..Report::default()
        };
        storage.add(Source::ForeverTrading, report).unwrap();
    }

    fn load(storage: &Storage) -> Dashboard {
        let market = storage.markets().unwrap().remove(0);
        let [watched, hidden] =
            [List::Watchlist, List::Hidden].map(|list| storage.items_on(list).unwrap());
        Dashboard::load(storage, &market, &watched, &hidden, &Thresholds::default()).unwrap()
    }

    fn item(dashboard: &Dashboard, id: u32) -> &Item {
        dashboard.items.iter().find(|item| item.id == id).unwrap()
    }

    /// The built-in items on each of the last days, with what they cost then. 100 of each are listed.
    fn market(days: i64, cost: impl Fn(u32, i64) -> i64) -> Vec<Price> {
        let items = items::BUILT_IN.map(|(item, _)| item);
        let on = |days_ago| items.map(|item| price(item, days_ago, cost(item, days_ago), 100));
        (0..days).flat_map(on).collect()
    }

    #[test]
    fn one_scan_fills_it() {
        let folder = Folder::new("one-scan");
        // Too few of the built-in items are for sale, and what's busier doesn't count yet
        let mut prices = market(1, |item, _| i64::from(item));
        prices.truncate(21);
        prices.extend((1..=8).map(|n| price(n, 0, 1_000_000, 1000)));
        let dashboard = load(&storage(&folder, prices));
        assert_eq!((dashboard.days, dashboard.items.len()), (1, 24));
        assert_eq!((dashboard.first_day, dashboard.today), (TODAY, TODAY));
        assert_eq!(dashboard.newest, NOW);
        for (n, item) in dashboard.items.iter().enumerate() {
            assert!(item.is_key && !item.is_watched);
            let is_listed = n < 21;
            assert_eq!(item.numbers.price_now().is_some(), is_listed);
            let flag = if is_listed {
                Flag::FewDays(1)
            } else {
                Flag::NoneListed
            };
            assert_eq!(item.flags, [flag], "{}", item.name);
        }
        assert_eq!(dashboard.signals().len(), 3);
        // There's nothing to compare a price with
        assert_eq!(dashboard.middle(TODAY), None);
        assert_eq!(dashboard.middle_a_week_ago(), None);
        assert_eq!(dashboard.spread(), [0; 3]);
    }

    #[test]
    fn the_same_prices_always_give_the_same_dashboard() {
        // Many items are as busy as others, and have days without a price
        let cost = |item, days_ago| 10_000 + i64::from(item % 5) * 1000 + days_ago % 3 * 900;
        let mut prices = market(40, cost);
        prices.retain(|price| (i64::from(price.item) + price.time / DAY) % 4 > 0);
        let folder = Folder::new("same-prices");
        let first = load(&storage(&folder, prices.clone()));
        assert_eq!(load(&Storage::open(&folder.0).unwrap()), first);

        // It doesn't matter in which order they came
        prices.reverse();
        let folder = Folder::new("same-prices-reversed");
        assert_eq!(load(&storage(&folder, prices)), first);
    }

    #[test]
    fn an_item_that_was_never_seen_is_only_gone_after_a_whole_scan() {
        let folder = Folder::new("never-seen");
        let mut storage = Storage::open(&folder.0).unwrap();
        let mut report = MarketReport {
            prices: vec![price(14_047, 0, 900, 100)],
            ..MarketReport::default()
        };
        add(&mut storage, report.clone());
        storage.put_on(List::Watchlist, 5).unwrap();
        let ids = |dashboard: &Dashboard| -> Vec<_> {
            dashboard.items.iter().map(|item| item.id).collect()
        };
        // Nobody knows about the built-in items, but one that's watched is always there
        let dashboard = load(&storage);
        assert_eq!(ids(&dashboard), [14_047, 5]);
        assert_eq!(item(&dashboard, 5).flags, [Flag::FewDays(0)]);
        assert_eq!(item(&dashboard, 5).name, "Item 5");

        report.scans.push(Scan {
            time: NOW,
            complete: true,
        });
        add(&mut storage, report);
        let dashboard = load(&storage);
        assert_eq!(dashboard.items.len(), 25);
        assert_eq!(ids(&dashboard)[0], 14_047);
        assert_eq!(item(&dashboard, 5).flags, [Flag::NoneListed]);
        assert_eq!(item(&dashboard, 5).numbers.listed, Some(0));
    }

    #[test]
    fn a_first_price_that_is_doubted_is_not_the_same_as_none() {
        let folder = Folder::new("first-doubt");
        let mut storage = storage(&folder, vec![price(14_047, 0, 900, 100)]);
        let doubt = |item| Doubt {
            item,
            time: NOW,
            since: NOW - 60,
            quantity: Some(200),
        };
        add(
            &mut storage,
            MarketReport {
                // One of the built-in items, and one that's watched
                doubts: vec![doubt(12_360), doubt(5)],
                ..MarketReport::default()
            },
        );
        storage.put_on(List::Watchlist, 5).unwrap();
        let dashboard = load(&storage);
        for id in [12_360, 5] {
            let item = item(&dashboard, id);
            assert_eq!(item.flags, [Flag::Doubted, Flag::FewDays(0)]);
            assert_eq!(item.numbers.listed, Some(200));
            assert_eq!((item.numbers.price_now(), item.last()), (None, None));
        }
        let signals = dashboard.signals();
        assert!(
            signals
                .iter()
                .all(|(item, _)| ![12_360, 5].contains(&item.id))
        );
        assert_eq!(signals.len(), 22);
    }

    #[test]
    fn the_items_are_the_busiest_and_the_watched_ones() {
        let folder = Folder::new("items");
        // The busier an item, the higher its number
        let on = |days_ago| (1..=40).map(move |n| price(n, days_ago, 10_000, 30 + n));
        let storage = storage(&folder, (0..7).flat_map(on).collect());
        storage.put_on(List::Watchlist, 40).unwrap();
        storage.put_on(List::Watchlist, 3).unwrap();
        storage.put_on(List::Watchlist, 9).unwrap();
        storage.put_on(List::Hidden, 38).unwrap();
        let dashboard = load(&storage);
        let ids: Vec<_> = dashboard.items.iter().map(|item| item.id).collect();
        let expected = (16..=40).rev().filter(|id| *id != 38).chain([9, 3]);
        assert_eq!(ids, expected.collect::<Vec<_>>());
        let some = |test: fn(&Item) -> bool| -> Vec<_> {
            let items = dashboard.items.iter().filter(|item| test(item));
            items.map(|item| item.id).collect()
        };
        assert_eq!(some(|item| item.is_watched), [40, 9, 3]);
        assert_eq!(some(|item| !item.is_key), [9, 3]);
        assert_eq!(dashboard.key_items().count(), 24);
    }

    #[test]
    fn any_item_has_what_its_page_shows() {
        let folder = Folder::new("any-item");
        let mut prices = market(30, |_, _| 1000);
        // Too few of this one were for sale, and the last ones were long ago
        prices.extend([205, 200, 190].map(|ago| price(7, ago, 900 + ago, 2)));
        // Of a busy one, the last price from before the chart is enough
        prices.extend([200, 150].map(|ago| price(14_047, ago, 1000, 100)));
        let mut storage = storage(&folder, prices);
        let levels = |item, ago, price| PriceLevels {
            item,
            time: NOW - ago * DAY,
            levels: vec![(price, 3), (price + 1, 2)],
        };
        let market = Market::named("eu-normal-alliance").unwrap();
        for (source, levels) in [
            (
                Source::ForeverTrading,
                vec![levels(7, 190, 5), levels(14_047, 0, 6), levels(9, 0, 9)],
            ),
            (
                Source::GoonbergTerminal,
                vec![levels(7, 189, 7), levels(14_047, 1, 8)],
            ),
        ] {
            let report = MarketReport {
                levels,
                scans: vec![Scan {
                    time: NOW - 60,
                    complete: false,
                }],
                ..MarketReport::default()
            };
            let report = Report {
                markets: [(market.clone(), report)].into(),
                ..Report::default()
            };
            storage.add(source, report).unwrap();
        }
        let dashboard = load(&storage);
        assert_eq!(
            dashboard.scans,
            [
                (Source::ForeverTrading, NOW),
                (Source::GoonbergTerminal, NOW - 60)
            ]
        );
        // Whoever looked last
        let newest = |item: &Item| {
            let (source, levels) = item.levels.clone().unwrap();
            (source, levels.levels[0].0)
        };
        let runecloth = item(&dashboard, 14_047);
        assert_eq!(newest(runecloth), (Source::ForeverTrading, 6));
        let first = &runecloth.daily[..2];
        let first: Vec<_> = first.iter().map(|price| TODAY - price.day()).collect();
        assert_eq!(first, [150, 29]);
        assert_eq!(item(&dashboard, 14_342).levels, None);

        let other = |id, watched: &[u32], hidden: &[u32]| {
            let items = dashboard.load_items(&storage, &[id], watched, hidden);
            items.unwrap().remove(0)
        };
        let rare = other(7, &[5], &[7]);
        assert_eq!((rare.id, rare.name.as_str()), (7, "Item 7"));
        assert!(rare.is_hidden && !rare.is_watched && !rare.is_key);
        assert!(other(7, &[7], &[]).is_watched);
        // The levels from back then aren't for sale any more
        let none = |id| PriceLevels {
            item: id,
            time: NOW,
            levels: vec![],
        };
        assert_eq!(rare.levels, Some((Source::ForeverTrading, none(7))));
        // Its own last 30 days count, however long ago they were
        let days: Vec<_> = rare.daily.iter().map(|price| TODAY - price.day()).collect();
        assert_eq!((days, rare.numbers.days), (vec![205, 200, 190], 3));
        assert_eq!(rare.numbers.normal, Some(1100));
        assert_eq!(rare.flags, [Flag::NoneListed]);
        // Nobody has ever seen this one, but the scan would have
        let unseen = other(8, &[], &[]);
        assert_eq!((unseen.last(), unseen.daily.len()), (None, 0));
        assert_eq!(unseen.flags, [Flag::NoneListed]);
        assert_eq!(unseen.levels, Some((Source::ForeverTrading, none(8))));
        // The scan didn't see this one either, but another look was as late as that
        let found = other(9, &[], &[]);
        assert_eq!(found.flags, [Flag::NoneListed]);
        assert_eq!(newest(&found), (Source::ForeverTrading, 9));
        // Several at once are the same, and in this order
        let several = dashboard.load_items(&storage, &[8, 14_047, 7], &[5], &[7]);
        let runecloth = Item {
            is_key: false,
            ..runecloth.clone()
        };
        assert_eq!(several.unwrap(), [unseen, runecloth, rare]);
    }

    #[test]
    fn the_price_before_the_last_one_can_be_from_long_ago() {
        let folder = Folder::new("before");
        let mut prices = market(40, |_, _| 1000);
        for (item, days) in [
            // Only one of these days is among the 30 up to the last price, and it's from before the chart too
            (7, &[200, 130, 95][..]),
            // Here it's in the chart
            (8, &[200, 130, 50]),
            (9, &[130, 50, 49]),
            (10, &[95]),
        ] {
            prices.extend(days.iter().map(|ago| price(item, *ago, 1000, 5)));
        }
        let storage = storage(&folder, prices);
        let dashboard = load(&storage);
        let items = dashboard.load_items(&storage, &[7, 8, 9, 10], &[], &[]);
        let days = items.unwrap().into_iter().map(|item| {
            let days = item.daily.iter().map(|price| TODAY - price.day());
            days.collect::<Vec<_>>()
        });
        let expected = [vec![130, 95], vec![130, 50], vec![130, 50, 49], vec![95]];
        assert_eq!(days.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn it_knows_when_anyone_last_looked_on_the_last_day() {
        let folder = Folder::new("last-look");
        let mut storage = storage(&folder, market(3, |_, _| 1000));
        assert_eq!(load(&storage).last_look, Some(NOW));
        // Undermine has the next day too, but doesn't say when that was
        let (next, item) = ((TODAY + 1) * DAY, price(14_047, 0, 1000, 100));
        let daily = MarketReport {
            prices: vec![Price {
                time: next,
                kind: Kind::Daily,
                ..item
            }],
            ..MarketReport::default()
        };
        let market = Market::named("eu-normal-alliance").unwrap();
        let report = Report {
            markets: [(market, daily)].into(),
            ..Report::default()
        };
        storage.add(Source::Undermine, report).unwrap();
        let dashboard = load(&storage);
        assert_eq!((dashboard.today, dashboard.last_look), (TODAY + 1, None));
        // The last look was at an item that isn't on the dashboard
        let looks = [(5, 600), (6, 660), (14_047, 60)];
        let looks = looks.map(|(item, after)| Price {
            time: next + after,
            ..price(item, 0, 1000, 1)
        });
        add(
            &mut storage,
            MarketReport {
                prices: looks.into(),
                ..MarketReport::default()
            },
        );
        let dashboard = load(&storage);
        assert!(dashboard.items.iter().all(|item| item.id != 6));
        assert_eq!(dashboard.last_look, Some(next + 660));
    }

    #[test]
    fn it_says_where_the_market_is() {
        let by_day = [
            ("flat", (|_| 100) as fn(i64) -> i64, 0, 0, None),
            // 2% less every day
            ("falling", |ago| 1000 + 20 * ago, -22, -12, None),
            (
                "falling fast",
                |ago| 1000 + 70 * ago,
                -50,
                -26,
                Some(Flag::Falling),
            ),
            (
                "rising",
                |ago| 10_000 - 250 * ago,
                57,
                29,
                Some(Flag::Rising),
            ),
            // One odd day isn't a trend
            (
                "spiking",
                |ago| if ago == 0 { 200 } else { 100 },
                100,
                0,
                None,
            ),
        ];
        for (name, cost, now, a_week_ago, flag) in by_day {
            let folder = Folder::new(name);
            let prices = market(30, |_, days_ago| cost(days_ago));
            let dashboard = load(&storage(&folder, prices));
            let percent = |middle: Option<f64>| (middle.unwrap() * 100.0).round() as i64;
            assert_eq!(percent(dashboard.middle(TODAY)), now, "{name}");
            let (day, then) = dashboard.middle_a_week_ago().unwrap();
            assert_eq!(
                (day, percent(Some(then))),
                (TODAY - 7, a_week_ago),
                "{name}"
            );
            let spread = match now {
                ..-5 => [24, 0, 0],
                -5..=5 => [0, 24, 0],
                _ => [0, 0, 24],
            };
            assert_eq!(dashboard.spread(), spread, "{name}");
            let signals = dashboard.signals();
            assert!(signals.iter().all(|(_, first)| Some(*first) == flag));
            let expected = if flag.is_some() { 24 } else { 0 };
            assert_eq!(signals.len(), expected, "{name}");
        }
    }

    #[test]
    fn the_middle_is_between_the_two_in_the_middle_and_only_about_key_items() {
        let folder = Folder::new("middle");
        // On the last day, each of them moved by a different amount: -12% to 11%
        let on = |ago| {
            (0..24).map(move |n| {
                let moved = if ago == 0 { 10 * i64::from(n) - 120 } else { 0 };
                price(100 + n, ago, 1000 + moved, 100)
            })
        };
        let mut prices: Vec<_> = (0..7).flat_map(on).collect();
        // A watched one that isn't among them doubled
        prices.extend((0..7).map(|ago| price(7, ago, if ago == 0 { 200 } else { 100 }, 1)));
        let storage = storage(&folder, prices);
        storage.put_on(List::Watchlist, 7).unwrap();
        let dashboard = load(&storage);
        assert_eq!(dashboard.items.len(), 25);
        assert!((dashboard.middle(TODAY).unwrap() + 0.005).abs() < 1e-9);
        assert_eq!(dashboard.middle(TODAY - 1), Some(0.0));
        // 5% away is still near
        assert_eq!(dashboard.spread(), [7, 11, 6]);
        // There are prices from 6 days ago, but not from 7
        assert_eq!(dashboard.middle(TODAY - 7), None);
        assert_eq!(dashboard.middle_a_week_ago(), Some((TODAY - 6, 0.0)));
    }

    #[test]
    fn with_few_days_the_market_is_compared_with_its_first_one() {
        // It got cheaper every day. A day that's 4 days off is too far from a week ago.
        let expected = [
            (4, None),
            (5, Some((4, 17))),
            (6, Some((5, 20))),
            (8, Some((7, 26))),
        ];
        for (days, expected) in expected {
            let folder = Folder::new("few-days");
            let prices = market(days, |_, ago| 1000 + 100 * ago);
            let then = load(&storage(&folder, prices)).middle_a_week_ago();
            let then = then.map(|(day, then)| (TODAY - day, (then * 100.0).round() as i64));
            assert_eq!(then, expected, "{days}");
        }
    }

    #[test]
    fn only_the_last_30_days_say_how_busy_an_item_is() {
        let folder = Folder::new("busy");
        let mut prices: Vec<_> = (0..30).map(|ago| price(1, ago, 1000, 100)).collect();
        // This one was busier until a month ago
        prices.extend((0..70).map(|ago| price(2, ago, 1000, if ago < 30 { 50 } else { 9000 })));
        // This one was there on 15 of the last 30 days, which isn't most of them, and on the day before those
        prices.extend((16..=30).chain([0]).map(|ago| price(3, ago, 1000, 9000)));
        let dashboard = load(&storage(&folder, prices));
        let ids: Vec<_> = dashboard.items.iter().map(|item| item.id).collect();
        assert_eq!((dashboard.days, ids), (30, vec![1, 2]));
        // The chart has the days before that too
        assert!(item(&dashboard, 2).on(TODAY - 69).is_some());
    }

    #[test]
    fn a_signal_that_is_further_past_its_threshold_comes_first() {
        let folder = Folder::new("signals");
        let mut prices = vec![];
        // What it cost until a week ago, and since then
        for (id, before, after) in [
            (1, 100, 70),
            (2, 100, 50),
            (3, 100, 130),
            (4, 100, 190),
            (5, 100, 100),
            (6, 100, 100),
            (7, 100, 100),
        ] {
            for ago in 0..14 {
                let cost = if ago < 7 { after } else { before };
                let listed = match (id, ago) {
                    (5, 0) => 300,
                    (6, 0) => 900,
                    _ => 100,
                };
                prices.push(price(id, ago, cost, listed));
            }
        }
        // Nobody sells this one any more
        prices.push(price(8, 1, 100, 100));
        let mut storage = storage(&folder, prices);
        storage.put_on(List::Watchlist, 8).unwrap();
        let doubt = |item| Doubt {
            item,
            time: NOW + 60,
            since: NOW,
            quantity: Some(100),
        };
        // This only says why there's no signal
        add(
            &mut storage,
            MarketReport {
                doubts: vec![doubt(7), doubt(1)],
                ..MarketReport::default()
            },
        );
        let dashboard = load(&storage);
        let signals = dashboard.signals();
        let signals = signals.iter().map(|(item, flag)| (item.id, *flag));
        let expected = [
            (8, Flag::NoneListed),
            (2, Flag::Falling),
            (1, Flag::Falling),
            (4, Flag::Rising),
            (3, Flag::Rising),
            (6, Flag::ManyListed),
            (5, Flag::ManyListed),
        ];
        assert_eq!(signals.collect::<Vec<_>>(), expected);
        assert_eq!(item(&dashboard, 7).flags, [Flag::Doubted]);
    }

    #[test]
    fn a_day_without_a_price_goes_by_the_last_one() {
        let folder = Folder::new("gaps");
        let mut prices: Vec<_> = (0..95).map(|ago| price(1, ago, 1000, 100)).collect();
        prices.extend([95, 40, 20, 19, 0].map(|ago| price(2, ago, 1000 + ago, 100)));
        // Nobody has sold this one for a while, and its last prices are from before the chart
        prices.extend([130, 121, 110].map(|ago| price(3, ago, 1000 + ago, 100)));
        let storage = storage(&folder, prices);
        for id in [2, 3] {
            storage.put_on(List::Watchlist, id).unwrap();
        }
        let dashboard = load(&storage);
        assert_eq!((dashboard.first_day, dashboard.days), (TODAY - 130, 30));
        let on = |id, ago| {
            let price = item(&dashboard, id).on(TODAY - ago);
            price.map(|price| price.price - 1000)
        };
        let found = [89, 41, 40, 39, 20, 10, 1, 0].map(|ago| on(2, ago));
        let expected = [95, 95, 40, 40, 20, 19, 19, 0].map(Some);
        assert_eq!(found, expected);
        assert_eq!(
            [111, 110, 0].map(|ago| on(3, ago)),
            [121, 110, 110].map(Some)
        );
        // Its own last 30 days have all three prices
        let gone = item(&dashboard, 3);
        assert_eq!((gone.numbers.days, gone.numbers.normal), (3, Some(1121)));

        // Today's price is compared with one from 3 days earlier or later at most
        let first = |id, ago| {
            let first = item(&dashboard, id).first(TODAY - ago);
            first.map(|price| price.price - 1000)
        };
        for ago in [44, 36, 30, 24, 6, 3, 0] {
            assert_eq!(first(2, ago), None, "{ago}");
        }
        for (days, expected) in [([43, 40, 37], 40), ([23, 21, 20], 20), ([19, 17, 16], 19)] {
            assert_eq!(days.map(|ago| first(2, ago)), [Some(expected); 3]);
        }
        assert_eq!(first(1, 29), Some(0));
    }

    #[test]
    fn a_line_starts_with_the_last_price_from_before_the_chart() {
        let folder = Folder::new("long-ago");
        let mut prices: Vec<_> = (0..95).map(|ago| price(1, ago, 1000, 100)).collect();
        // Nobody sold this one for months, until 60 days ago
        let ago = [300, 250].into_iter().chain((0..=60).rev());
        prices.extend(ago.map(|ago| price(2, ago, 1000 + ago, 100)));
        // And this one is new
        prices.extend((0..=60).map(|ago| price(3, ago, 1000 + ago, 100)));
        let storage = storage(&folder, prices);
        let on = |id, ago| {
            let dashboard = load(&storage);
            let price = item(&dashboard, id).on(TODAY - ago);
            price.map(|price| price.price - 1000)
        };
        let expected = [250, 250, 60, 59].map(Some);
        assert_eq!([90, 61, 60, 59].map(|ago| on(2, ago)), expected);
        assert_eq!([90, 61, 60].map(|ago| on(3, ago)), [None, None, Some(60)]);
        // Another item's prices make no difference
        storage.put_on(List::Watchlist, 5).unwrap();
        assert_eq!([90, 61, 60, 59].map(|ago| on(2, ago)), expected);
    }
}
