// SPDX-License-Identifier: Apache-2.0
//
// This is `An.FairNow` from `Analytics.lua` in ForeverTrading 1.1.2027.1: https://github.com/thewoolfi/ForeverTrading.
// Its license is in `LICENSES/Apache-2.0.txt`. It was changed for this app:
// - It's in Rust, and it's given a time instead of asking the clock.
// - A past day without looks goes by its closing price, and today without looks by every newest price that the app has
//   read. The addon only does this until an item's first look. Of today, it uses the last two prices at most.
// - It needs a price from an earlier day.
// - If two prices are equally in the middle, it's the lower one. In the addon, that's up to how numbers round.

//! What an item was worth lately, so that a sudden jump or fall shows against it.

use crate::market::{Kind, Price};

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;

/// Older prices don't count.
pub const LOOK_BACK: i64 = 4 * DAY;

/// A price that counts
struct Counted<'a> {
    price: &'a Price,
    since: i64,
    /// How long it stood, in seconds, if that isn't until the next one
    stood: Option<i64>,
}

/// The fair price of an item at some time: the middle of its prices from the 4 days before, without the last hour. A
/// price counts by how many were listed, how long it stood, and how recent it is: half as much for each day.
///
/// The prices are from one source, and go from old to new. A closing price comes after the newest prices of its day,
/// unless another account saw one later. `midnight` is how many seconds after midnight UTC the days start. `first_look`
/// is when the source first kept a look at the item, however long ago that is.
pub fn at(time: i64, prices: &[Price], midnight: i64, first_look: Option<i64>) -> Option<i64> {
    let date = |time: i64| (time - midnight).div_euclid(DAY);
    // Whether a closing price counts depends on the looks of its whole day
    let start = prices.partition_point(|price| price.time < time - LOOK_BACK - DAY);
    let end = prices.partition_point(|price| price.time <= time);

    let mut counted = vec![];
    for day in prices[start..end].chunk_by(|a, b| date(a.time) == date(b.time)) {
        let noon = date(day[0].time) * DAY + midnight + 12 * HOUR;
        let is_over = date(day[0].time) < date(time);
        let has_looks = day.iter().any(|price| price.kind == Kind::Seen);
        // If the source began to keep looks that afternoon, the closing price counts for the time before
        if is_over && (!has_looks || Some(noon) < first_look) {
            let last = day.iter().rfind(|price| price.kind != Kind::Seen);
            counted.extend(last.map(|price| Counted {
                price,
                since: noon,
                stood: Some(12 * HOUR),
            }));
        }
        if has_looks || !is_over {
            let kind = if has_looks { Kind::Seen } else { Kind::Newest };
            let looks = day.iter().filter(|price| price.kind == kind);
            counted.extend(looks.map(|price| Counted {
                price,
                since: price.time,
                stood: None,
            }));
        }
    }
    counted.retain(|one| (time - LOOK_BACK..=time - HOUR).contains(&one.since));
    if date(counted.first()?.since) == date(time) {
        return None;
    }

    let listed = |one: &Counted| one.price.quantity.filter(|quantity| *quantity > 0);
    let mut known: Vec<_> = counted.iter().filter_map(listed).collect();
    known.sort_unstable();
    let usual = known.get(known.len().saturating_sub(1) / 2);
    let usual = usual.copied().unwrap_or(1);

    let mut weights = vec![];
    let mut next = time - HOUR;
    for one in counted.iter().rev() {
        // After 3 hours without a look, there's no telling what changed
        let until_next = (next - one.since).clamp(HOUR / 6, 3 * HOUR);
        next = one.since;
        let stood = one.stood.unwrap_or(until_next) as f64;
        let days_ago = (time - one.since) as f64 / DAY as f64;
        let listed = f64::from(listed(one).unwrap_or(usual));
        weights.push((one.price.price, listed * stood * 0.5_f64.powf(days_ago)));
    }
    weights.sort_unstable_by_key(|(price, _)| *price);
    let all: f64 = weights.iter().map(|(_, weight)| weight).sum();
    // A little under half, so that rounding never decides between two prices
    let half = all * (0.5 - 1e-9);
    let mut sum = 0.0;
    let middle = weights.iter().find(|(_, weight)| {
        sum += weight;
        sum >= half
    });
    middle.map(|(price, _)| *price)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60;
    /// In most of these tests, days start at midnight UTC, and now it's 8 p.m.
    const TODAY: i64 = 20_000 * DAY;
    const NOW: i64 = TODAY + 20 * HOUR;

    fn price(kind: Kind, time: i64, price: i64, quantity: impl Into<Option<u32>>) -> Price {
        Price {
            item: 2589,
            time,
            kind,
            price,
            quantity: quantity.into(),
        }
    }

    fn look(time: i64, copper: i64, quantity: u32) -> Price {
        price(Kind::Seen, time, copper, quantity)
    }

    fn closing(days_ago: i64, copper: i64, quantity: impl Into<Option<u32>>) -> Price {
        price(Kind::Closing, NOW - days_ago * DAY, copper, quantity)
    }

    fn fair_at(time: i64, midnight: i64, prices: &[Price]) -> Option<i64> {
        let mut prices = prices.to_vec();
        prices.sort_by_key(|price| (price.time, price.kind));
        let first_look = prices.iter().find(|price| price.kind == Kind::Seen);
        at(time, &prices, midnight, first_look.map(|price| price.time))
    }

    fn fair(prices: &[Price]) -> Option<i64> {
        fair_at(NOW, 0, prices)
    }

    #[test]
    fn the_newer_price_counts_twice_as_much_for_each_day() {
        assert_eq!(fair(&[closing(2, 10, 7), closing(1, 20, 4)]), Some(20));
        assert_eq!(fair(&[closing(2, 10, 9), closing(1, 20, 4)]), Some(10));
        assert_eq!(fair(&[closing(3, 10, 15), closing(1, 20, 4)]), Some(20));
        assert_eq!(fair(&[closing(3, 10, 17), closing(1, 20, 4)]), Some(10));
    }

    #[test]
    fn a_look_stands_until_the_next_one() {
        // The second look is from midnight. Five minutes of it count, so it counts as the shortest: 10 minutes.
        let now = TODAY + HOUR + 5 * MINUTE;
        for (minutes_before, listed, expected) in [
            // An hour, so 6 times as long. It's a little less, because it's older.
            (60, 5, 10),
            (60, 6, 20),
            // 3 hours
            (180, 16, 10),
            (180, 17, 20),
            // 10 hours, but 3 is the longest
            (600, 13, 10),
            (600, 14, 20),
        ] {
            let first = look(TODAY - minutes_before * MINUTE, 10, 1);
            let prices = [first, look(TODAY, 20, listed)];
            let case = (minutes_before, listed);
            assert_eq!(fair_at(now, 0, &prices), Some(expected), "{case:?}");
        }
        // A closing price stands for 12 hours around noon
        assert_eq!(fair(&[closing(1, 10, 1), look(TODAY, 20, 2)]), Some(10));
        assert_eq!(fair(&[closing(1, 10, 1), look(TODAY, 20, 3)]), Some(20));
    }

    #[test]
    fn prices_count_from_an_hour_ago_to_4_days_ago() {
        let with = |time| fair(&[look(NOW - 2 * DAY, 10, 1), look(time, 20, 100)]);
        assert_eq!(with(NOW - HOUR + 1), Some(10));
        assert_eq!(with(NOW - HOUR), Some(20));
        assert_eq!(with(NOW - LOOK_BACK), Some(20));
        assert_eq!(with(NOW - LOOK_BACK - 1), Some(10));
        // A closing price counts as from noon, unless there was a look that day
        let noon = TODAY - 12 * HOUR;
        let close = closing(1, 10, 1);
        let after_noon = |seconds| fair_at(noon + LOOK_BACK + seconds, 0, &[close]);
        assert_eq!((after_noon(0), after_noon(1)), (Some(10), None));
        let prices = [look(noon - 12 * HOUR, 5, 1), close];
        assert_eq!(fair_at(noon + LOOK_BACK, 0, &prices), None);
    }

    #[test]
    fn an_unknown_quantity_counts_as_the_usual_one() {
        // At 10 a.m., four noons count: once, twice, 4 times and 8 times as much
        for (listed, unknown, expected) in [
            // Usually, 5 are listed
            ([Some(9), Some(5), Some(1)], None, 20),
            ([Some(1), Some(5), Some(9)], None, 10),
            ([Some(9), Some(5), Some(1)], Some(0), 20),
            // The lower one, if two are in the middle
            ([None, Some(5), Some(10)], None, 10),
            ([None, None, None], None, 20),
        ] {
            let days = (2..).zip(listed.into_iter().rev());
            let mut prices: Vec<_> = days.map(|(day, listed)| closing(day, 10, listed)).collect();
            prices.push(closing(1, 20, unknown));
            let found = fair_at(TODAY + 10 * HOUR, 0, &prices);
            assert_eq!(found, Some(expected), "{listed:?} {unknown:?}");
        }
    }

    #[test]
    fn a_day_goes_by_its_looks_or_else_by_its_closing_price() {
        let newest = |time, copper| price(Kind::Newest, time, copper, 1);
        let yesterday = TODAY - DAY;
        let (before, close) = (closing(2, 10, 1), closing(1, 20, 1));
        for (case, prices, expected) in [
            ("no looks", vec![before, close], 20),
            (
                "looks from the morning on",
                vec![before, look(yesterday + 11 * HOUR, 5, 1), close],
                10,
            ),
            (
                "looks from noon on",
                vec![before, look(yesterday + 12 * HOUR, 5, 1), close],
                10,
            ),
            // The closing price counts for the time before them
            (
                "looks from the afternoon on",
                vec![before, look(yesterday + 12 * HOUR + MINUTE, 5, 1), close],
                20,
            ),
            (
                "not the first look",
                vec![
                    look(yesterday - HOUR, 10, 2),
                    look(yesterday + 13 * HOUR, 5, 1),
                    close,
                ],
                10,
            ),
            (
                "no look on just that day",
                vec![look(yesterday - HOUR, 10, 2), close, look(TODAY, 5, 1)],
                20,
            ),
            // The app wasn't running when the source had others
            (
                "a newest price without a closing one",
                vec![before, newest(yesterday + 19 * HOUR, 20)],
                20,
            ),
            (
                "a newest price before the closing one",
                vec![newest(yesterday, 5), closing(1, 20, 9)],
                20,
            ),
            (
                "only newest prices today",
                vec![
                    closing(1, 10, 1),
                    newest(TODAY, 20),
                    newest(TODAY + 3 * HOUR, 20),
                    newest(TODAY + 6 * HOUR, 20),
                ],
                20,
            ),
            (
                "a look today",
                vec![
                    closing(1, 10, 1),
                    newest(TODAY, 20),
                    newest(TODAY + 3 * HOUR, 20),
                    look(TODAY + 6 * HOUR, 20, 1),
                ],
                10,
            ),
            (
                "a look right now",
                vec![
                    closing(1, 10, 1),
                    newest(TODAY, 20),
                    newest(TODAY + 3 * HOUR, 20),
                    newest(TODAY + 6 * HOUR, 20),
                    look(NOW, 20, 1),
                ],
                10,
            ),
            (
                "looks before, but not today",
                vec![
                    look(yesterday + 19 * HOUR, 10, 1),
                    newest(TODAY, 20),
                    newest(TODAY + 3 * HOUR, 20),
                    newest(TODAY + 6 * HOUR, 20),
                ],
                20,
            ),
            (
                "a look later on",
                vec![
                    closing(1, 10, 1),
                    newest(TODAY, 20),
                    newest(TODAY + 3 * HOUR, 20),
                    newest(TODAY + 6 * HOUR, 20),
                    look(NOW + MINUTE, 5, 1),
                ],
                20,
            ),
            // At that time, nobody could know the day's last price
            (
                "today's closing price",
                vec![
                    closing(1, 10, 1),
                    price(Kind::Closing, NOW - 2 * HOUR, 20, 99),
                ],
                10,
            ),
        ] {
            assert_eq!(fair(&prices), Some(expected), "{case}");
        }
    }

    #[test]
    fn it_needs_a_price_from_an_earlier_day() {
        let today = [look(TODAY, 10, 1), look(TODAY + 9 * HOUR, 20, 1)];
        assert_eq!(fair(&today), None);
        assert_eq!(fair(&[&today[..], &[closing(5, 10, 1)]].concat()), None);
        assert!(fair(&[&today[..], &[closing(1, 10, 1)]].concat()).is_some());
        assert_eq!(fair(&[]), None);
    }

    #[test]
    fn its_days_are_the_ones_on_this_computer() {
        // In the west of America, it's 8 a.m. UTC at midnight
        let midnight = TODAY + 8 * HOUR;
        let at = |time, prices: &[_]| fair_at(time, 8 * HOUR, prices);
        // This is from 7 p.m. The next day there is still the same day in UTC.
        let close = [price(Kind::Closing, midnight - 5 * HOUR, 10, 1)];
        assert_eq!(at(midnight - 1, &close), None);
        assert_eq!(at(midnight, &close), Some(10));
        let noon = midnight - 12 * HOUR;
        assert_eq!(at(noon + LOOK_BACK, &close), Some(10));
        assert_eq!(at(noon + LOOK_BACK + 1, &close), None);
        // This is from 3 p.m., the day before in UTC. At 7 p.m., it's still the same day there.
        let look = [look(midnight - 9 * HOUR, 10, 1)];
        assert_eq!(at(midnight - 5 * HOUR, &look), None);
    }

    #[test]
    fn of_two_prices_in_the_middle_it_is_always_the_lower_one() {
        let prices = [closing(2, 10, 2), closing(1, 20, 1)];
        for minute in 0..24 * 60 {
            let time = NOW + minute * MINUTE;
            assert_eq!(fair_at(time, 0, &prices), Some(10), "{minute}");
        }
    }

    /// Made-up prices of an item, in a way that the addon could have saved them, with a time to ask at and midnight on
    /// that computer. They're the same in every run.
    fn made_up(items: usize, mut seed: u32) -> Vec<(i64, i64, Vec<Price>)> {
        let mut below = |limit: i64| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            i64::from(seed >> 8) % limit
        };
        let mut made_up = vec![];
        for n in 0..items {
            let midnight = [-9, 0, 5, 8][n % 4] * HOUR;
            let day = |time: i64| (time - TODAY - midnight).div_euclid(DAY);
            let mut times = vec![];
            // It keeps every look at two of three items, from some day on. Of the others, it keeps the newest one.
            let is_followed = below(3) > 0;
            let mut time =
                TODAY + midnight + below(if is_followed { 6 } else { 3 } * 24 * 60) * MINUTE;
            if is_followed {
                while day(time) < 8 {
                    times.push((Kind::Seen, time));
                    time += [10 + below(170), 180 + below(1_000)][n / 4 % 2] * MINUTE;
                }
            } else {
                time += 5 * DAY;
                times.push((Kind::Newest, time));
            }
            let first = times[0].1;
            for date in 0..8 {
                let has_looks = times.iter().any(|(_, time)| day(*time) == date);
                let is_there = date < day(first) || is_followed && has_looks;
                if is_there && below(4) > 0 {
                    times.push((Kind::Closing, TODAY + midnight + date * DAY + 20 * HOUR));
                }
            }
            times.sort_by_key(|(kind, time)| (*time, *kind));
            let prices = times.into_iter().map(|(kind, time)| {
                let listed = [
                    None,
                    Some(0),
                    Some(1 + below(9) as u32),
                    Some(1 + below(900) as u32),
                ];
                price(kind, time, 1 + below(9_999), listed[below(4) as usize])
            });
            let prices = prices.collect();
            let ask_at = TODAY + midnight + 4 * DAY + below(4 * 24 * 60) * MINUTE;
            made_up.push((ask_at, midnight, prices));
        }
        made_up
    }

    #[test]
    fn it_says_what_the_addon_says() {
        // The addon's own code gave these for the same prices
        let expected = [
            2820, 9398, 605, 4090, 5133, 4024, 8739, 3740, 2940, 8956, 6684, 5542, 4957, 1684,
            4354, 5452, 4598, 2478, 1983, 3918, 8497, 4236, 9170, 6937, 7813, 6737, 697, 6243,
            3878, 3455, 4041, 7425, 4557, 6815, 9805, 3465, 4021, 351, 8173, 9015, 4359, 4953,
            3718, 2542, 3815, 8829, 4958, 3790, 7172, 3402, 6720, 7895, 4666, 8521, 8724, 254,
            7986, 4692, 3831, 3629, 1365, 4894, 3100, 5283, 2997, 5410, 7897, 4138, 5338, 6436,
            5369, 4462, 7695, 6440, 7960, 627, 2427, 5716, 1620, 2598, 2238, 7684, 4741, 3958,
            5793, 7011, 3040, 145, 1810, 6186, 6180, 838, 5407, 9344, 7320, 6483, 3627, 9080, 3547,
            7366, 1700, 6777, 1956, 6076, 397, 19, 1980, 9860, 8690, 8285, 9489, 1964, 6649, 3273,
            3488, 1971, 3724, 628, 9277, 1455, 3122, 2388, 4068, 5574, 249, 2347, 9778, 6488, 5048,
            4244, 4644, 6712, 6661, 4556, 3094, 8396, 2913, 1407, 2703, 7530, 8709, 4406, 2690,
            4851, 5396, 6946, 9935, 5846, 4099, 6019, 2033, 9265, 6850, 5638, 6485, 5235, 5971,
            4144, 5764, 8034, 6159, 3605, 946, 7571, 8676, 2887, 3010, 4099, 6863, 4565, 3606,
            2596, 4394, 3793, 6670, 9001, 3390, 5202, 122, 4036, 4300, 2603, 3168, 4196, 3125,
            7593, 5376, 3436, 4429, 9514, 3864, 4624, 4836, 1604, 4321, 1715, 8182, 5528, 6606,
            8765,
        ];
        for (n, (time, midnight, prices)) in made_up(expected.len(), 3).iter().enumerate() {
            let found = fair_at(*time, *midnight, prices);
            assert_eq!(
                found,
                Some(expected[n]),
                "{n}: {time} {midnight} {prices:?}"
            );
        }
    }
}
