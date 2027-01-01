//! Reads what ForeverTrading saves: prices, past days, price levels and item names.
//!
//! `docs/data-sources.md` has the format. The file also says who the players are and what they own, so this takes only
//! the tables it names and passes over the others.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::market::{self, Doubt, Kind, Market, MarketReport, Price, PriceLevels, Report, Scan};
use crate::saved_file::Key::{self, Number, Text};
use crate::saved_file::{Error, SavedFile, Value};

const MINUTE: i64 = 60;
const DAY: i64 = 24 * 60 * MINUTE;

/// The addon counts minutes from the start of 2024, UTC.
const MINUTES_FROM: i64 = 1_704_067_200;

/// It counts days from the start of 2020, by the computer's clock. This is that date at midnight UTC.
const DAYS_FROM: i64 = 1_577_836_800;

/// The longest watchlist it reads. If there's more, it's the newest items. The dashboard has to load them all.
const MOST_WATCHED: usize = 1000;

/// Reads everything the app uses from a whole file. `now` is in seconds since 1970, and what's dated later than that
/// can't be right, so it's left out.
pub fn read(file: &[u8], now: i64) -> Result<Report, Error> {
    let mut report = Report::default();
    let mut realms: BTreeMap<&[u8], Realm> = BTreeMap::new();
    // With when each was picked
    let mut watched = vec![];
    let mut file = SavedFile::new(file);
    while let Some((path, value)) = file.next_value()? {
        let [Text(b"ForeverTradingDB"), path @ ..] = path else {
            continue;
        };
        match (path, value) {
            ([Text(b"realms"), Text(realm), path @ ..], value) => {
                realms.entry(realm).or_default().take(path, &value);
            }
            ([Text(b"names"), Text(language), Number(number)], Value::Text(name)) => {
                // There can be names in several languages, and the app is in English
                let is_english = language.starts_with(b"en");
                if let (Some(item), Ok(name)) = (item(*number), str::from_utf8(&name))
                    && market::is_name(name)
                    && (is_english || !report.names.contains_key(&item))
                {
                    report.names.insert(item, name.to_owned());
                }
            }
            ([Text(b"watch"), Number(number), Text(b"added")], Value::Number(added)) => {
                watched.extend(item(*number).map(|item| (added as i64, item)));
            }
            _ => {}
        }
    }

    for (name, realm) in realms {
        let found = realm.report(now);
        if found.prices.is_empty() {
            continue;
        }
        let name = String::from_utf8_lossy(name);
        match Market::named(&name) {
            Some(market) => {
                report.markets.insert(market, found);
            }
            // Such as `?-Horde`, from when the game didn't tell the addon which server it was on. Another market in the
            // file is no proof that it's the same server. The addon moves these prices to the real name as soon as it
            // knows it.
            None => report.unknown.push(name.into()),
        }
    }
    watched.sort_unstable();
    let newest = &watched[watched.len().saturating_sub(MOST_WATCHED)..];
    report.watched = newest.iter().map(|(_, item)| *item).collect();
    Ok(report)
}

/// What the file has for one market
#[derive(Default)]
struct Realm {
    /// Past days, and every look at the items that the player follows
    prices: Vec<Price>,
    /// When the last of those looks at an item was
    last_looks: HashMap<u32, i64>,
    /// The newest look at every item. The quantity is the most that were listed that day.
    today: Vec<Price>,
    /// Items with a newest price that's too low for the addon to believe, and when it first saw that
    doubts: HashMap<u32, i64>,
    levels: Vec<PriceLevels>,
    /// When each scan was, by its place in the list
    scans: BTreeMap<u64, i64>,
    /// Scans that stand for a day from another player. Their times are made up.
    made_up: BTreeSet<u64>,
    last_full: Option<i64>,
}

impl Realm {
    fn take(&mut self, path: &[Key], value: &Value) {
        match (path, value) {
            ([Text(b"snaps"), Number(item)], Value::Text(text)) => {
                let looks = records(*item, text, snap);
                let last = looks.last().map(|look| (look.item, look.time));
                self.last_looks.extend(last);
                self.prices.extend(looks);
            }
            ([Text(b"days"), Number(item)], Value::Text(text)) => {
                self.prices.extend(records(*item, text, day));
            }
            ([Text(b"today"), Number(item)], Value::Text(text)) => {
                self.today.extend(records(*item, text, today));
            }
            ([Text(b"doubts"), Number(number)], Value::Number(since)) => {
                self.doubts
                    .extend(item(*number).map(|item| (item, minute(*since))));
            }
            ([Text(b"books"), Number(item)], Value::Text(text)) => {
                self.levels.extend(book(*item, text));
            }
            ([Text(b"scans"), Number(place), Text(b"t")], Value::Number(time)) => {
                self.scans.insert(*place as u64, minute(*time));
            }
            ([Text(b"scans"), Number(place), Text(b"history")], Value::Bool(true)) => {
                self.made_up.insert(*place as u64);
            }
            ([Text(b"meta"), Text(b"lastFull")], Value::Number(time)) => {
                self.last_full = Some(minute(*time));
            }
            _ => {}
        }
    }

    fn report(self, now: i64) -> MarketReport {
        let (mut prices, mut levels) = (self.prices, self.levels);
        let mut doubts = vec![];
        for price in self.today {
            if let Some(&since) = self.doubts.get(&price.item) {
                // It has the time of the price that the addon doubts, but not that price: only the last one it believed
                doubts.push(Doubt {
                    item: price.item,
                    time: price.time,
                    since,
                    quantity: price.quantity,
                });
            } else if self.last_looks.get(&price.item) != Some(&price.time) {
                // That look would say how many were listed then
                prices.push(price);
            }
        }

        let mut scans = vec![];
        for (place, time) in self.scans {
            if !self.made_up.contains(&place) {
                scans.push(Scan {
                    time,
                    complete: false,
                });
            }
        }
        scans.extend(self.last_full.map(|time| Scan {
            time,
            complete: true,
        }));

        // This computer's clock may be a little behind
        let can_be_right = |time: i64| 0 < time && time < now + DAY;
        prices.retain(|price| can_be_right(price.time));
        doubts.retain(|doubt| can_be_right(doubt.time) && can_be_right(doubt.since));
        levels.retain(|levels| can_be_right(levels.time));
        scans.retain(|scan| can_be_right(scan.time));
        MarketReport {
            prices,
            doubts,
            levels,
            scans,
        }
    }
}

/// The prices that a table has for an item. A record that can't be read is left out.
fn records(number: f64, text: &[u8], read: fn(u32, &str) -> Option<Price>) -> Vec<Price> {
    let (Some(item), Ok(text)) = (item(number), str::from_utf8(text)) else {
        return vec![];
    };
    let records = text.split(';');
    records.filter_map(|record| read(item, record)).collect()
}

/// `time,price,quantity,auctions,sellers`
fn snap(item: u32, record: &str) -> Option<Price> {
    let [time, price, quantity] = fields(record)?;
    self::price(item, Kind::Seen, minutes(time)?, price, quantity)
}

/// `day,open,high,low,close,quantity,auctions`
fn day(item: u32, record: &str) -> Option<Price> {
    let [day, _, _, _, close, quantity] = fields(record)?;
    let date = DAYS_FROM + count(day)? * DAY;
    price(item, Kind::Closing, date, close, quantity)
}

/// `day,open,high,low,close,quantity,auctions,time`
fn today(item: u32, record: &str) -> Option<Price> {
    let [_, _, _, _, close, quantity, _, time] = fields(record)?;
    price(item, Kind::Seen, minutes(time)?, close, quantity)
}

fn price(item: u32, kind: Kind, time: i64, price: &str, quantity: &str) -> Option<Price> {
    Some(Price {
        item,
        time,
        kind,
        price: count(price)?,
        quantity: base_36(quantity).and_then(|quantity| quantity.try_into().ok()),
    })
}

/// `time,auctions,quantity,sellers,source`, then `price,quantity,auctions` for each price level
fn book(number: f64, text: &[u8]) -> Option<PriceLevels> {
    let mut records = str::from_utf8(text).ok()?.split_terminator(';');
    let [time] = fields(records.next()?)?;
    let mut levels = BTreeMap::new();
    for record in records {
        // Without the ones that can't be read, it could look as if nobody was selling the item
        let [price, quantity] = fields(record)?;
        let quantity: u32 = base_36(quantity)?.try_into().ok()?;
        let listed: &mut u32 = levels.entry(count(price)?).or_default();
        *listed = listed.saturating_add(quantity);
    }
    Some(PriceLevels {
        item: item(number)?,
        time: minutes(time)?,
        levels: levels.into_iter().collect(),
    })
}

/// The first fields of a record. There can be more after them.
fn fields<const N: usize>(record: &str) -> Option<[&str; N]> {
    let mut found = [""; N];
    let mut fields = record.split(',');
    for field in &mut found {
        *field = fields.next()?;
    }
    Some(found)
}

/// An item's number. A negative one is a version of a piece of gear.
fn item(number: f64) -> Option<u32> {
    let item = number as u32;
    (item > 0 && f64::from(item) == number).then_some(item)
}

/// Prices have their times in whole minutes, so a scan has to match them.
fn minute(time: f64) -> i64 {
    time as i64 / MINUTE * MINUTE
}

fn minutes(field: &str) -> Option<i64> {
    Some(MINUTES_FROM + count(field)? * MINUTE)
}

/// A price, or the number of a day or a minute. The addon writes 0 for what can't be right, and none is ever so high
/// that a time couldn't hold it.
fn count(field: &str) -> Option<i64> {
    base_36(field).filter(|count| (1..1_000_000_000_000).contains(count))
}

/// A field can be empty.
fn base_36(field: &str) -> Option<i64> {
    i64::from_str_radix(field, 36).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 22 December 2026, 19:00 UTC
    const NOW: i64 = 1_797_966_000;

    /// The addon's file, with these tables in it
    fn file(tables: &str) -> Vec<u8> {
        let file = format!("\nForeverTradingDB = {{\n{tables}}}\n");
        file.replace('\n', "\r\n").into()
    }

    /// The same, with these tables for each market
    fn markets(markets: &[(&str, &str)]) -> Vec<u8> {
        let markets = markets.iter();
        let markets = markets.map(|(name, tables)| format!("[\"{name}\"] = {{\n{tables}}},\n"));
        let markets: String = markets.collect();
        file(&format!("[\"realms\"] = {{\n{markets}}},\n"))
    }

    fn market(name: &str) -> Market {
        Market::named(name).unwrap()
    }

    #[test]
    fn it_reads_everything_the_app_uses() {
        let tables = r#"["days"] = {
[2589] = "1yp,2s,3c,2i,32,6y,c;1yq,32,32,2i,2i,,;",
},
["today"] = {
[2589] = "1yr,2i,2s,2i,2n,rs,14,xjiu",
[4306] = "1yr,6y,6y,6y,6y,5,3,xjgh",
[2592] = "1yr,2s,2s,2s,2s,c,3,xjiu",
},
["snaps"] = {
[2589] = "xjgh,2i,28,5,3;xjiu,2n,14,5;",
},
["doubts"] = {
[2592] = 1797961830,
},
["books"] = {
[2589] = "xjiu,8,14,3,full;2n,c,3;2s,s,5;",
[4306] = "xjjo,0,0,0,live;",
},
["scans"] = {
{
["t"] = 1797940800,
["history"] = true,
},
{
["t"] = 1797959130,
["source"] = "peer",
},
{
["items"] = 7353,
["t"] = 1797964245,
["source"] = "full",
["summary"] = true,
},
},
["meta"] = {
["lastFull"] = 1797964245,
["lastPeer"] = 1797959130,
},
"#;
        let (first, last) = (1_797_959_100, 1_797_964_200);
        let (seen, closing) = (Kind::Seen, Kind::Closing);
        let prices = [
            // The 20th and the 21st
            (2589, 1_797_724_800, closing, 110, Some(250)),
            (2589, 1_797_811_200, closing, 90, None),
            (2589, first, seen, 90, Some(80)),
            (2589, last, seen, 95, Some(40)),
            (4306, first, seen, 250, Some(5)),
        ];
        let prices = prices.map(|(item, time, kind, price, quantity)| Price {
            item,
            time,
            kind,
            price,
            quantity,
        });
        let levels = |item, time, levels: &[_]| PriceLevels {
            item,
            time,
            levels: levels.to_vec(),
        };
        let scan = |time, complete| Scan { time, complete };
        let expected = MarketReport {
            prices: prices.to_vec(),
            doubts: vec![Doubt {
                item: 2592,
                time: last,
                since: 1_797_961_800,
                quantity: Some(12),
            }],
            levels: vec![
                levels(2589, last, &[(95, 12), (100, 28)]),
                levels(4306, NOW, &[]),
            ],
            scans: vec![scan(first, false), scan(last, false), scan(last, true)],
        };
        let report = read(&markets(&[("us-pvp-Horde", tables)]), NOW).unwrap();
        assert_eq!(report.markets, [(market("us-pvp-horde"), expected)].into());
        assert!(report.unknown.is_empty());
    }

    #[test]
    fn what_cannot_be_right_is_left_out() {
        let right = "1yr,2i,2s,2i,2n,rs,14,xjiu";
        let today = [
            ("2589", right),
            ("-2589", right), // a version of a piece of gear
            ("0", right),
            ("1.5", right),
            ("4294967297", right), // it would be 1 if the rest was cut off
            ("\"1\"", right),
            ("1", "1yr,2i,2s,2i,0,rs,14,xjiu"), // no price
            ("2", "1yr,2i,2s,2i,,rs,14,xjiu"),
            ("3", "1yr,2i,2s,2i,-2n,rs,14,xjiu"),
            ("4", "1yr,2i,2s,2i,zzzzzzzzzzzzzzzz,rs,14,xjiu"),
            ("5", "1yr,2i,2s,2i,2n,rs,14,0"), // no time
            ("6", "1yr,2i,2s,2i,2n,rs,14"),
            ("7", "1yr,2i,2s,2i,2n,rs,14,xkno"), // a day from now
            ("8", "1yr,2i,2s,2i,2n,rs,14,zzzzzzzzzzzz"),
            ("9", ""),
            ("10", "é,,,,,,,"),
            // Doubted since a time that can't be right
            ("12", right),
            ("13", right),
        ];
        let today = today.map(|(item, record)| format!("[{item}] = \"{record}\",\n"));
        let tables = format!(
            r#"["today"] = {{
{}[11] = 5,
}},
["days"] = {{
[2589] = "1yq,2i,2s;1yp,2i,2s,2i,2n,zzzzzzz,14;0,2i,2s,2i,2n,rs,14;zzzzzzzzzz,2i,2s,2i,2n,rs,14;",
}},
["doubts"] = {{
[12] = 0,
[13] = 1798052400,
}},
["books"] = {{
[2589] = "xjiu,8,14,3,full;2n,c,3;2s;",
[1] = "",
[2] = "0,8,14,3,full;2n,c,3;",
}},
["scans"] = {{
{{ ["t"] = 0 }},
{{ ["t"] = -5 }},
{{ ["t"] = 1e300 }},
{{ ["t"] = "now" }},
}},
"#,
            today.concat()
        );
        let mut report = read(&markets(&[("us-pvp-Horde", &tables)]), NOW).unwrap();
        let report = report.markets.remove(&market("us-pvp-horde")).unwrap();
        let prices = report.prices.iter().map(|p| (p.item, p.price, p.quantity));
        // Too many to be a quantity, but the price can be right
        let expected = [(2589, 95, None), (2589, 95, Some(1000))];
        assert_eq!(prices.collect::<Vec<_>>(), expected);
        assert_eq!(report.doubts, []);
        assert_eq!((report.levels, report.scans), (vec![], vec![]));
    }

    #[test]
    fn each_price_level_has_its_own_price_and_the_cheapest_comes_first() {
        let tables = r#"["days"] = {
[2589] = "1yp,2s,3c,2i,32,6y,c;",
},
["books"] = {
[2589] = "xjiu,8,14,3,full;2s,s,5;2n,c,3;2s,1,1;2r,zzzzzz,1;2r,zzzzzz,1;",
},
"#;
        let mut report = read(&markets(&[("us-pvp-Horde", tables)]), NOW).unwrap();
        let report = report.markets.remove(&market("us-pvp-horde")).unwrap();
        let levels: Vec<_> = report.levels.into_iter().map(|item| item.levels).collect();
        assert_eq!(levels, [[(95, 12), (99, u32::MAX), (100, 29)]]);
    }

    #[test]
    fn a_name_that_does_not_say_which_market_it_is_is_only_named() {
        let one = "[\"days\"] = {\n[2589] = \"1yp,2s,3c,2i,32,6y,c;\",\n},\n";
        // Another server than the only one it names, for all the file says
        let names = [
            "?-Horde",
            "?-Neutral",
            "Made-up Realm-Horde",
            "us-pvp-Horde",
        ];
        let report = read(&markets(&names.map(|name| (name, one))), NOW).unwrap();
        assert_eq!(report.unknown, names[..3]);
        let known: Vec<_> = report.markets.keys().map(Market::name).collect();
        assert_eq!(known, ["us-pvp-horde"]);
        // One without prices isn't worth asking about
        let empty = "[\"books\"] = {\n[2589] = \"xjiu,0,0,0,live;\",\n},\n";
        let report = read(&markets(&[("?-Horde", empty)]), NOW).unwrap();
        assert_eq!(report, Report::default());
    }

    #[test]
    fn names_are_in_english_if_they_can_be() {
        let names = r#"["names"] = {
["deDE"] = {
[2589] = "Leinenstoff",
[4306] = "Seidenstoff",
},
["enUS"] = {
[2589] = "Linen Cloth",
[4306] = "",
[14047] = "\a",
[-7] = "A version of a piece of gear",
},
["frFR"] = {
[2589] = "Étoffe de lin",
},
["koKR"] = {
[14047] = "룬무늬 옷감",
[14256] = "지옥매듭 천",
},
},
"#;
        let report = read(&file(names), NOW).unwrap();
        let names = [(2589, "Linen Cloth"), (4306, "Seidenstoff")];
        assert_eq!(
            report.names,
            names.map(|(item, name)| (item, name.into())).into()
        );
    }

    #[test]
    fn watched_items_are_in_the_order_they_were_picked() {
        let watch = r#"["watch"] = {
[2589] = {
["added"] = 1797959130,
["below"] = 100,
["belowQty"] = 20,
["state"] = "below",
},
[4306] = {
["added"] = 1797940800,
},
[-7] = {
["added"] = 1797940800,
},
[2592] = {
["above"] = 5,
},
[13468] = {
["added"] = "now",
},
},
"#;
        assert_eq!(read(&file(watch), NOW).unwrap().watched, [4306, 2589]);

        let many =
            (1..=1002).map(|item| format!("[{item}] = {{ [\"added\"] = {} }},\n", 5000 - item));
        let watch = format!("[\"watch\"] = {{\n{}}},\n", many.collect::<String>());
        let newest: Vec<_> = (1..=1000).rev().collect();
        assert_eq!(read(&file(&watch), NOW).unwrap().watched, newest);
    }

    #[test]
    fn it_reads_only_its_own_table() {
        let names = "[\"names\"] = {\n[\"enUS\"] = {\n[2589] = \"Linen Cloth\",\n},\n},\n";
        let other = String::from_utf8(file(names)).unwrap();
        let other = other.replace("ForeverTradingDB", "SomethingElse");
        assert_eq!(read(other.as_bytes(), NOW).unwrap(), Report::default());
    }

    #[test]
    fn nothing_comes_from_a_file_that_is_not_whole() {
        let whole = file("[\"names\"] = {\n[\"enUS\"] = {\n[2589] = \"Linen Cloth\",\n},\n},\n");
        assert_eq!(read(&whole, NOW).unwrap().names.len(), 1);
        for end in 0..whole.len() - 2 {
            match read(&whole[..end], NOW) {
                Err(error) => assert!(matches!(error, Error::EndsEarly), "{error:?}"),
                Ok(report) => assert_eq!(report, Report::default()),
            }
        }
    }
}
