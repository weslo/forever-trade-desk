//! Times the app's saved data, and measures how much it grows.
//!
//!   cargo bench --bench storage
//!
//! It makes up a market as big as a real one: 7,700 items with 90 days of prices, and 5 scans a day for the last 30.

#![forbid(unsafe_code)]

use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use forever_trade_desk::market::{Kind, Market, MarketReport, Price, Report, Scan, Source};
use forever_trade_desk::storage::Storage;

const ITEMS: u32 = 7_700;
const DAYS: i64 = 90;
const SCANNED_DAYS: i64 = 30;
const SCANS_A_DAY: i64 = 5;

const DAY: i64 = 24 * 60 * 60;
const START: i64 = 20_000 * DAY;

fn main() {
    let market = Market::named("eu-normal-alliance").unwrap();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("storage");
    let _ = fs::remove_dir_all(&folder);
    let size = || {
        let file = fs::metadata(folder.join("forever-trade-desk.db")).unwrap();
        file.len() as f64 / 1024.0 / 1024.0
    };

    let mut storage = Storage::open(&folder).unwrap();
    let last_scans: Vec<_> = (0..DAYS)
        .map(|day| Scan {
            time: START + day * DAY + DAY * 5 / 6,
            complete: false,
        })
        .collect();
    let mut add = |prices: &[Price]| {
        let prices = MarketReport {
            prices: prices.to_vec(),
            scans: last_scans.clone(),
            ..MarketReport::default()
        };
        let report = Report {
            markets: [(market.clone(), prices)].into(),
            ..Report::default()
        };
        time(|| storage.add(Source::ForeverTrading, report).unwrap())
    };
    let days: Vec<_> = (0..DAYS)
        .flat_map(|day| snapshot(START + day * DAY, Kind::Closing))
        .collect();
    // An addon keeps them by item
    let by_item: Vec<_> = (0..ITEMS as usize)
        .flat_map(|item| days.iter().skip(item).step_by(ITEMS as usize).copied())
        .collect();
    println!(
        "Adding {DAYS} days of prices: {:.0} ms, {:.1} MB",
        add(&by_item),
        size()
    );
    println!("Adding them again: {:.0} ms", add(&by_item));

    let before = size();
    let scans = SCANNED_DAYS * SCANS_A_DAY;
    let first = START + (DAYS - SCANNED_DAYS) * DAY;
    let mut times: Vec<_> = (0..scans)
        .map(|n| add(&snapshot(first + n * DAY / SCANS_A_DAY, Kind::Seen)))
        .collect();
    let each = (size() - before) / scans as f64 * 1024.0;
    println!("Adding a scan: {:.0} ms, {each:.0} KB", median(&mut times));
    println!("With {scans} scans: {:.1} MB", size());
    drop(storage);

    for items in [1, 50] {
        let items: Vec<_> = (0..items).map(|n| item(n * 150)).collect();
        let mut times: Vec<_> = (0..21)
            .map(|_| {
                time(|| {
                    let storage = Storage::open(&folder).unwrap();
                    let now = storage.now(&market, &items).unwrap();
                    let daily = storage.daily(&market, &items, START).unwrap();
                    assert_eq!(now.len(), items.len());
                    assert!(daily.len() >= items.len() * DAYS as usize);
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
    let copy = folder.join("copy.json");
    let export = time(|| storage.export(&copy).unwrap());
    println!(
        "Exporting it: {export:.0} ms, {:.1} MB",
        fs::metadata(&copy).unwrap().len() as f64 / 1024.0 / 1024.0
    );
    fs::remove_file(copy).unwrap();
    println!(
        "Deleting it: {:.0} ms",
        time(|| storage.delete_everything().unwrap())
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

fn snapshot(time: i64, kind: Kind) -> Vec<Price> {
    (0..ITEMS)
        .map(|n| {
            let seed = i64::from(n) * 7_919 + time / 3_600;
            Price {
                item: item(n),
                time,
                kind,
                price: 100 + seed * 31 % 50_000,
                quantity: Some((1 + seed * 37 % 3_000) as u32),
            }
        })
        .collect()
}

/// The game's item numbers are far apart, and an addon saves them in no useful order.
fn item(n: u32) -> u32 {
    2_589 + n * 7_919 % ITEMS * 33
}
