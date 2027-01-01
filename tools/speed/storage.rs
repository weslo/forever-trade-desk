//! Times the app's saved data, and measures how big it gets.
//!
//!   cargo bench --bench storage
//!
//! It makes up a market as big as a real one: 7,700 items with a year of prices, and 5 scans a day after that.

#![forbid(unsafe_code)]

use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use forever_trade_desk::market::{Kind, Market, MarketReport, Price, Report, Scan, Source};
use forever_trade_desk::storage::{Storage, delete_everything};

const ITEMS: u32 = 7_700;
const DAYS: i64 = 365;
/// How many days an addon keeps, and the item's chart shows
const NEWEST_DAYS: i64 = 90;
const SCANS_A_DAY: i64 = 5;

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
const FIRST: i64 = 20_000;

fn main() {
    let market = Market::named("eu-normal-alliance").unwrap();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("storage");
    let _ = fs::remove_dir_all(&folder);
    let size = || {
        let file = fs::metadata(folder.join("forever-trade-desk.db")).unwrap();
        file.len() as f64 / 1024.0 / 1024.0
    };

    let mut storage = Storage::open(&folder).unwrap();
    let mut add = |source, prices: &[Price]| {
        let scan = |price: &Price| Scan {
            time: price.time,
            complete: true,
        };
        let prices = MarketReport {
            prices: prices.to_vec(),
            scans: prices.last().map(scan).into_iter().collect(),
            ..MarketReport::default()
        };
        let report = Report {
            markets: [(market.clone(), prices)].into(),
            ..Report::default()
        };
        time(|| storage.add(source, report).unwrap())
    };
    let days: Vec<_> = (FIRST..FIRST + DAYS)
        .flat_map(|day| scan(day * DAY + 20 * HOUR))
        .collect();
    println!(
        "Adding a year of prices: {:.0} ms, {:.1} MB",
        add(Source::ForeverTrading, &days),
        size()
    );
    // An addon keeps them by item
    let newest = &days[days.len() - NEWEST_DAYS as usize * ITEMS as usize..];
    let by_item: Vec<_> = (0..ITEMS as usize)
        .flat_map(|item| newest.iter().skip(item).step_by(ITEMS as usize).copied())
        .collect();
    println!(
        "Adding the last {NEWEST_DAYS} days again: {:.0} ms",
        add(Source::ForeverTrading, &by_item)
    );

    let mut first_of_a_day = vec![];
    let mut others = vec![];
    for day in FIRST + DAYS..FIRST + DAYS + 20 {
        for n in 0..SCANS_A_DAY {
            let taken = add(Source::ForeverTrading, &scan(day * DAY + n * 4 * HOUR));
            let times = if n == 0 {
                &mut first_of_a_day
            } else {
                &mut others
            };
            times.push(taken);
        }
    }
    println!(
        "Adding a scan: {:.0} ms, or {:.0} ms for the first of a day",
        median(&mut others),
        median(&mut first_of_a_day)
    );
    let mut times: Vec<_> = (0..21)
        .map(|n| {
            let days = (FIRST..FIRST + DAYS).map(|day| Price {
                kind: Kind::Daily,
                ..price(n, day * DAY)
            });
            add(Source::Undermine, &days.collect::<Vec<_>>())
        })
        .collect();
    println!(
        "Adding a year of Undermine's prices for one item: {:.0} ms",
        median(&mut times)
    );
    drop(storage);

    let newest = FIRST + DAYS + 19;
    for items in [1, 50] {
        let items: Vec<_> = (0..items).map(|n| item(n * 150)).collect();
        let mut times: Vec<_> = (0..21)
            .map(|_| {
                time(|| {
                    let storage = Storage::open(&folder).unwrap();
                    let now = storage.now(&market, &items).unwrap();
                    let since = newest - NEWEST_DAYS + 1;
                    let daily = storage.daily(&market, &items, since).unwrap();
                    assert_eq!(now.len(), items.len());
                    assert_eq!(daily.len(), items.len() * NEWEST_DAYS as usize);
                })
            })
            .collect();
        println!(
            "Opening it, for {} of the items: {:.1} ms",
            items.len(),
            median(&mut times)
        );
    }

    let storage = Storage::open(&folder).unwrap();
    let mut times: Vec<_> = (0..11)
        .map(|_| time(|| storage.daily_of_all(&market, newest - 29).unwrap()))
        .collect();
    println!(
        "Every item's prices from 30 days: {:.1} ms",
        median(&mut times)
    );
    let mut times: Vec<_> = (0..21)
        .map(|_| {
            time(|| {
                let now = storage.now(&market, &[1]).unwrap();
                assert!(now[0].prices.is_empty());
            })
        })
        .collect();
    println!(
        "Looking for an item that was never seen: {:.1} ms",
        median(&mut times)
    );
    let copy = folder.join("copy.json");
    let export = time(|| storage.export(&copy).unwrap());
    println!(
        "Exporting it: {export:.0} ms, {:.1} MB",
        fs::metadata(&copy).unwrap().len() as f64 / 1024.0 / 1024.0
    );
    fs::remove_file(copy).unwrap();
    drop(storage);
    println!(
        "Deleting it: {:.0} ms",
        time(|| delete_everything(&folder).unwrap())
    );
}

/// In milliseconds
fn time<T>(work: impl FnOnce() -> T) -> f64 {
    let start = Instant::now();
    black_box(work());
    start.elapsed().as_secs_f64() * 1000.0
}

fn median(times: &mut [f64]) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn scan(time: i64) -> Vec<Price> {
    (0..ITEMS).map(|n| price(n, time)).collect()
}

fn price(n: u32, time: i64) -> Price {
    let seed = i64::from(n) * 7_919 + time / HOUR;
    Price {
        item: item(n),
        time,
        kind: Kind::Seen,
        price: 100 + seed * 31 % 50_000,
        quantity: Some((1 + seed * 37 % 3_000) as u32),
    }
}

/// The game's item numbers are far apart, and an addon saves them in no useful order.
fn item(n: u32) -> u32 {
    2_589 + n * 7_919 % ITEMS * 33
}
