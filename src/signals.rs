//! The numbers behind the signals, and the flags that show when one of them passes its threshold. It also says which
//! items are the busiest. All of these are the app's own rules, and the reasons are under "The numbers behind the
//! signals" in `docs/plans/forever-trade-desk/REQUIREMENTS.md`.
//!
//! An item's days are counted back from its own newest price, and never from what the computer's clock says. So the same
//! prices always give the same flags.

use std::borrow::Cow;
use std::cmp::Reverse;

use crate::fair_price;
use crate::items;
use crate::storage::{Now, Saved, State};

/// How many days the normal price goes by, and how many are usually listed
pub const MONTH: i64 = 30;

/// How many days of prices an item needs for a flag about them, and a market for its busiest items
pub const WEEK: usize = 7;

/// How many key commodities there are
pub const KEY_ITEMS: usize = 24;

/// Only an item with at least this many usually listed can be one of the busiest.
const ENOUGH_LISTED: u32 = 30;

/// Where the flags start that have a threshold
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    /// For Falling and Rising: how far the fair price moved in 7 days, in percent
    pub trend: Threshold,
    /// For Many listed: how many times as many as usual, in tenths
    pub many: Threshold,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            trend: Threshold::on(20),
            many: Threshold::on(30),
        }
    }
}

/// A number where a flag starts. The user can change it, or turn the flag off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threshold {
    /// At least 1. While the flag is off, this is where it would start.
    pub number: i64,
    pub is_on: bool,
}

/// What's after the number of one that's off, when it's saved
const OFF: &str = ", off";

impl Threshold {
    pub const fn on(number: i64) -> Self {
        let is_on = true;
        Self { number, is_on }
    }

    /// Where the flag starts. It's nothing if the flag is off.
    pub fn start(self) -> Option<i64> {
        self.is_on.then_some(self.number)
    }

    /// How it's saved, such as "25" or "25, off"
    pub fn text(self) -> String {
        let off = if self.is_on { "" } else { OFF };
        format!("{}{off}", self.number)
    }

    /// It's nothing if the text isn't one.
    pub fn from_text(text: &str) -> Option<Self> {
        let off = text.strip_suffix(OFF);
        let number = off.unwrap_or(text).parse().ok()?;
        let is_on = off.is_none();
        (1..10_000)
            .contains(&number)
            .then_some(Self { number, is_on })
    }
}

/// What there is to say about an item. The most important one comes first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Flag {
    NoneListed,
    Falling,
    Rising,
    ManyListed,
    Doubted,
    /// There are too few days of prices for the flags about them. That's how many there are.
    FewDays(usize),
}

impl Flag {
    pub fn name(self) -> Cow<'static, str> {
        match self {
            Self::NoneListed => "None listed".into(),
            Self::Falling => "Falling".into(),
            Self::Rising => "Rising".into(),
            Self::ManyListed => "Many listed".into(),
            Self::Doubted => "Doubted".into(),
            Self::FewDays(days) => format!("{days} of {WEEK} days").into(),
        }
    }

    /// If it's a signal. The others only say why there isn't one.
    pub fn is_signal(self) -> bool {
        self < Self::Doubted
    }
}

/// An item's numbers. One that can't be worked out is missing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    pub state: Option<State>,
    /// The price now. If nobody is selling the item, or its newest price is doubted, it's the last one.
    pub price: Option<i64>,
    /// How many are listed now
    pub listed: Option<u32>,
    pub fair: Option<i64>,
    /// The day a week ago, and the fair price then
    pub week_ago: Option<(i64, i64)>,
    pub normal: Option<i64>,
    /// How many are usually listed
    pub usual: Option<u32>,
    /// How many of the last 30 days have a price
    pub days: usize,
}

impl Numbers {
    /// `daily` has one price for each day, the oldest first. It goes back at least 30 days from the last one.
    pub fn new(now: &Now, daily: &[Saved]) -> Self {
        let days: Vec<_> = daily
            .iter()
            .map(|price| (price.day(), price.price))
            .collect();
        let today = days.last().map(|(day, _)| *day);
        let month = last_days(daily, MONTH);
        // On the first day, there's nothing to compare with
        let has_more = month.len() > 1;
        Self {
            state: Some(now.state),
            price: now.prices.first().map(|price| price.price),
            listed: now.quantity,
            fair: today.and_then(|day| fair_price::on(day, &days)),
            week_ago: today.and_then(|day| fair_price::a_week_before(day, &days)),
            normal: median(month.iter().map(|price| price.price)).filter(|_| has_more),
            usual: usual(month).filter(|_| has_more),
            days: month.len(),
        }
    }

    /// The price now, if someone is selling the item
    pub fn price_now(&self) -> Option<i64> {
        self.price.filter(|_| self.state != Some(State::Gone))
    }

    /// How far the price now is from the fair price, in percent
    pub fn against_fair(&self) -> Option<i64> {
        Some(percent(self.price_now()?, self.fair?))
    }

    /// How far the price is from the normal price, in percent. If nobody is selling the item, it's about the last one.
    pub fn against_normal(&self) -> Option<i64> {
        Some(percent(self.price?, self.normal?))
    }

    /// How far the fair price moved in 7 days, in percent
    pub fn trend(&self) -> Option<i64> {
        Some(percent(self.fair?, self.week_ago?.1))
    }

    /// How many times as many as usual are listed now, in tenths
    pub fn times_usual(&self) -> Option<i64> {
        let (listed, usual) = (i64::from(self.listed?), i64::from(self.usual?));
        (usual > 0).then(|| (listed * 20 + usual) / (usual * 2))
    }

    /// The item's flags, the most important one first
    pub fn flags(&self, thresholds: &Thresholds) -> Vec<Flag> {
        if self.state == Some(State::Gone) {
            return vec![Flag::NoneListed];
        }
        let has_a_week = self.days >= WEEK;
        let trend = self.trend().filter(|_| has_a_week).unwrap_or_default();
        let times = self
            .times_usual()
            .filter(|_| has_a_week)
            .unwrap_or_default();
        let is_doubted = matches!(self.state, Some(State::Doubted { .. }));
        let has_passed = |threshold: Threshold, number| {
            let start = threshold.start();
            start.is_some_and(|start| number >= start)
        };
        let flags = [
            (has_passed(thresholds.trend, -trend), Flag::Falling),
            (has_passed(thresholds.trend, trend), Flag::Rising),
            (has_passed(thresholds.many, times), Flag::ManyListed),
            (is_doubted, Flag::Doubted),
            (!has_a_week, Flag::FewDays(self.days)),
        ];
        let shown = flags.into_iter().filter(|(is_on, _)| *is_on);
        shown.map(|(_, flag)| flag).collect()
    }
}

/// The prices from the last days, counted back from the newest price
pub fn last_days(daily: &[Saved], days: i64) -> &[Saved] {
    let newest = daily.last().map_or(0, Saved::day);
    &daily[daily.partition_point(|price| price.day() <= newest - days)..]
}

/// How far a price is from another one, in whole percent. That's how it's on screen, so a flag never disagrees with the
/// number beside it. Halves are rounded away from 0.
pub fn percent(price: i64, base: i64) -> i64 {
    let change = (price - base) * 200;
    (change + base * change.signum()) / (base * 2)
}

/// The key commodities of a market: its busiest items, the busiest first. `daily` has the prices of every item over the
/// last 30 days, by item and then by day, and `days` is how many of those days have any.
pub fn key_items(daily: &[Saved], days: usize, hidden: &[u32]) -> Vec<u32> {
    let of_items = daily.chunk_by(|a, b| a.item == b.item);
    let mut items: Vec<_> = if days < WEEK {
        // That's too few to tell. An item without a price goes last.
        let mut items = items::BUILT_IN.map(|(item, _)| (0, item));
        for prices in of_items {
            let item = items.iter_mut().find(|(_, item)| *item == prices[0].item);
            if let Some((turnover, _)) = item {
                *turnover = self::turnover(prices);
            }
        }
        items.into()
    } else {
        let is_steady = |prices: &&[Saved]| {
            let usual = usual(prices).unwrap_or_default();
            prices.len() * 2 > days && usual >= ENOUGH_LISTED
        };
        let steady = of_items.filter(is_steady);
        steady
            .map(|prices| (turnover(prices), prices[0].item))
            .collect()
    };
    items.retain(|(_, item)| !hidden.contains(item));
    items.sort_by_key(|(turnover, _)| Reverse(*turnover));
    items.truncate(KEY_ITEMS);
    items.into_iter().map(|(_, item)| item).collect()
}

/// How busy an item is, by its prices from the last 30 days: the middle one, times how many are usually listed
pub fn turnover(month: &[Saved]) -> i128 {
    let price = median(month.iter().map(|price| price.price)).unwrap_or_default();
    i128::from(price) * i128::from(usual(month).unwrap_or_default())
}

fn usual(month: &[Saved]) -> Option<u32> {
    let quantities = month.iter().filter_map(|price| price.quantity);
    median(quantities.map(i64::from)).map(|usual| usual as u32)
}

/// The middle one. With an even number of them, it's halfway between the two in the middle. A half is rounded up, or an
/// item of which there are usually one or two would soon have three times as many as usual.
fn median(values: impl Iterator<Item = i64>) -> Option<i64> {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable();
    let middle = values.len() / 2;
    let high = *values.get(middle)?;
    Some(if values.len() % 2 == 0 {
        values[middle - 1].midpoint(high + 1)
    } else {
        high
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::{Kind, Source};

    const DAY: i64 = 24 * 60 * 60;

    fn saved(item: u32, day: i64, price: i64, quantity: impl Into<Option<u32>>) -> Saved {
        Saved {
            item,
            time: day * DAY,
            kind: Kind::Seen,
            quantity: quantity.into(),
            price,
            source: Source::ForeverTrading,
        }
    }

    /// An item with one price a day, from day 100 on. A 0 is a day without one. 100 of it are usually listed.
    fn numbers(prices: &[i64], listed: u32, state: State) -> Numbers {
        let days = (100..).zip(prices).filter(|(_, price)| **price > 0);
        let daily: Vec<_> = days
            .map(|(day, price)| saved(1, day, *price, 100))
            .collect();
        Numbers::new(&now(&daily, listed, state), &daily)
    }

    fn now(daily: &[Saved], listed: u32, state: State) -> Now {
        let last = *daily.last().unwrap();
        Now {
            item: 1,
            state,
            source: last.source,
            time: last.time,
            quantity: Some(listed),
            prices: vec![last],
        }
    }

    /// An item with exactly 7 days of prices. Its fair price was 1000 a week ago, and is this now.
    fn week(fair: i64, listed: u32, state: State) -> Numbers {
        let prices = [1000, 1000, 1000, 0, 0, 0, 0, fair, fair, fair, 1000];
        numbers(&prices, listed, state)
    }

    fn flags(numbers: Numbers) -> Vec<Flag> {
        numbers.flags(&Thresholds::default())
    }

    #[test]
    fn a_flag_shows_once_its_number_has_reached_the_threshold() {
        for (fair, trend, expected) in [
            (810, -19, None),
            (800, -20, Some(Flag::Falling)),
            (790, -21, Some(Flag::Falling)),
            (1190, 19, None),
            (1200, 20, Some(Flag::Rising)),
            (1210, 21, Some(Flag::Rising)),
            // It goes by the number on screen
            (806, -19, None),
            (805, -20, Some(Flag::Falling)),
            (1194, 19, None),
            (1195, 20, Some(Flag::Rising)),
        ] {
            let numbers = week(fair, 100, State::Listed);
            assert_eq!(numbers.trend(), Some(trend));
            assert_eq!(flags(numbers), Vec::from_iter(expected), "{fair}");
        }
        for (listed, times, expected) in [
            (290, 29, None),
            (300, 30, Some(Flag::ManyListed)),
            (310, 31, Some(Flag::ManyListed)),
            (294, 29, None),
            (295, 30, Some(Flag::ManyListed)),
        ] {
            let numbers = week(1000, listed, State::Listed);
            assert_eq!(numbers.times_usual(), Some(times));
            assert_eq!(flags(numbers), Vec::from_iter(expected), "{listed}");
        }
    }

    #[test]
    fn a_flag_goes_by_its_own_threshold() {
        let (trend, many) = (Threshold::on(5), Threshold::on(12));
        let off = |threshold| Threshold {
            is_on: false,
            ..threshold
        };
        for (fair, listed, trends, manies) in [
            (960, 114, vec![], vec![]),
            (950, 115, vec![Flag::Falling], vec![Flag::ManyListed]),
            (1040, 124, vec![], vec![Flag::ManyListed]),
            (1050, 100, vec![Flag::Rising], vec![]),
        ] {
            let numbers = week(fair, listed, State::Listed);
            let flags = |trend, many| numbers.flags(&Thresholds { trend, many });
            assert_eq!(flags(trend, many), [&trends[..], &manies].concat());
            // Without its threshold, a flag is gone, however far the number is
            assert_eq!(flags(off(trend), many), manies);
            assert_eq!(flags(trend, off(many)), trends);
            assert_eq!(flags(off(trend), off(many)), []);
        }
        // The other flags have none
        let thresholds = Thresholds {
            trend: off(trend),
            many: off(many),
        };
        let gone = week(1000, 0, State::Gone);
        assert_eq!(gone.flags(&thresholds), [Flag::NoneListed]);
        let doubted = numbers(&[1000], 900, State::Doubted { since: 0 });
        let expected = [Flag::Doubted, Flag::FewDays(1)];
        assert_eq!(doubted.flags(&thresholds), expected);
    }

    #[test]
    fn a_threshold_is_saved_with_its_number() {
        for (number, is_on, text) in [
            (25, true, "25"),
            (1, false, "1, off"),
            (9_990, true, "9990"),
        ] {
            let threshold = Threshold { number, is_on };
            assert_eq!(threshold.text(), text);
            assert_eq!(Threshold::from_text(text), Some(threshold));
        }
        for wrong in [
            "", "off", "0", "-5", "2.5", "10000", "20 off", ", off", "20, on",
        ] {
            assert_eq!(Threshold::from_text(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn with_too_few_days_it_only_says_how_many() {
        let six = [1000, 1000, 0, 0, 0, 0, 0, 500, 500, 500, 500];
        let numbers = numbers(&six[1..], 900, State::Listed);
        assert_eq!(numbers.trend(), Some(-50));
        assert_eq!(numbers.times_usual(), Some(90));
        assert_eq!(flags(numbers), [Flag::FewDays(5)]);
        assert_eq!(Flag::FewDays(5).name(), "5 of 7 days");

        // Days from over a month ago don't count either
        let mut old = vec![1000; 20];
        old.extend([0; 30]);
        old.extend(six);
        let numbers = self::numbers(&old, 900, State::Listed);
        assert_eq!(flags(numbers), [Flag::FewDays(6)]);
        assert_eq!(flags(Numbers::default()), [Flag::FewDays(0)]);
    }

    #[test]
    fn the_most_important_flag_comes_first() {
        let doubted = State::Doubted { since: 0 };
        for (state, expected) in [
            (State::Listed, vec![Flag::Falling, Flag::ManyListed]),
            (
                doubted,
                vec![Flag::Falling, Flag::ManyListed, Flag::Doubted],
            ),
            // The others would be about a price that's no longer there
            (State::Gone, vec![Flag::NoneListed]),
        ] {
            let flags = flags(week(500, 900, state));
            assert_eq!(flags, expected);
            assert!(flags.is_sorted());
        }
        let one_day = flags(numbers(&[1000], 900, doubted));
        assert_eq!(one_day, [Flag::Doubted, Flag::FewDays(1)]);
        assert!(!one_day.iter().any(|flag| flag.is_signal()));
        assert!(Flag::ManyListed.is_signal());
    }

    #[test]
    fn a_number_that_cannot_be_worked_out_is_missing() {
        // The first day
        let first = numbers(&[1000], 100, State::Listed);
        assert_eq!((first.fair, first.normal, first.usual), (None, None, None));
        assert_eq!((first.against_fair(), first.times_usual()), (None, None));
        assert_eq!((first.listed, first.days), (Some(100), 1));
        // The second one
        let second = numbers(&[1000, 1100], 100, State::Listed);
        assert_eq!((second.fair, second.normal), (Some(1000), Some(1050)));
        assert_eq!((second.against_fair(), second.trend()), (Some(10), None));
        assert_eq!((second.usual, second.times_usual()), (Some(100), Some(10)));

        // Nobody was selling it a week ago, or around then
        let gap = [&[1000; 2][..], &[0; 16], &[500; 5]].concat();
        let numbers = numbers(&gap, 100, State::Listed);
        assert_eq!(numbers.trend(), None);
        assert_eq!(flags(numbers), []);
    }

    #[test]
    fn an_item_that_nobody_sells_has_no_price_now() {
        let gone = numbers(&[1000, 1000, 1000, 500], 0, State::Gone);
        assert_eq!((gone.price, gone.price_now()), (Some(500), None));
        assert_eq!(gone.against_fair(), None);
        assert_eq!(gone.against_normal(), Some(-50));
        // A doubted one still has the last price that its addon believed
        let doubted = numbers(&[1000, 1000, 1000, 500], 9, State::Doubted { since: 0 });
        assert_eq!(doubted.against_fair(), Some(-50));
    }

    #[test]
    fn the_price_is_from_the_source_that_looked_last() {
        let daily = [saved(1, 100, 1000, 100)];
        let mut now = now(&daily, 100, State::Listed);
        now.prices.push(saved(1, 100, 1200, 100));
        assert_eq!(Numbers::new(&now, &daily).price, Some(1000));
    }

    #[test]
    fn normal_and_usual_are_the_middle_of_the_last_30_days() {
        let daily: Vec<_> = (0..40)
            .map(|n| saved(1, 100 + n, 1000 + n, 10 + n as u32))
            .collect();
        let month = last_days(&daily, MONTH);
        assert_eq!((month[0].day(), month.len()), (110, 30));
        // Halfway between 1024 and 1025, and between 34 and 35
        assert_eq!(median(month.iter().map(|price| price.price)), Some(1025));
        assert_eq!(usual(month), Some(35));
        let numbers = Numbers::new(&now(&daily, 100, State::Listed), &daily);
        assert_eq!((numbers.normal, numbers.usual), (Some(1025), Some(35)));
        assert_eq!(numbers.days, 30);
        // A source doesn't always say how many
        let some = [
            saved(1, 100, 1, None),
            saved(1, 101, 1, 8),
            saved(1, 102, 1, 6),
        ];
        assert_eq!(usual(&some), Some(7));
        assert_eq!(usual(&some[..1]), None);
        assert_eq!(last_days(&[], MONTH), []);
    }

    #[test]
    fn three_of_an_item_with_usually_one_or_two_are_not_many() {
        let quantities = [1, 2, 1, 2, 1, 2, 1, 2];
        let daily = (100..).zip(quantities);
        let daily: Vec<_> = daily.map(|(day, n)| saved(1, day, 1000, n)).collect();
        for (listed, times, expected) in [
            (3, 15, vec![]),
            (5, 25, vec![]),
            (6, 30, vec![Flag::ManyListed]),
        ] {
            let numbers = Numbers::new(&now(&daily, listed, State::Listed), &daily);
            assert_eq!(
                (numbers.usual, numbers.times_usual()),
                (Some(2), Some(times))
            );
            assert_eq!(flags(numbers), expected, "{listed}");
        }
    }

    #[test]
    fn halves_are_rounded_away_from_zero() {
        for (price, expected) in [
            (1000, 0),
            (1004, 0),
            (1005, 1),
            (996, 0),
            (995, -1),
            (1, -100),
            (3000, 200),
        ] {
            assert_eq!(percent(price, 1000), expected, "{price}");
        }
    }

    /// Items with a price on each of these many days, at 1g each
    fn market(items: impl IntoIterator<Item = (u32, i64, u32)>) -> Vec<Saved> {
        let days = |(item, days, quantity)| {
            (0..days).map(move |day| saved(item, 100 + day, 10_000, quantity))
        };
        items.into_iter().flat_map(days).collect()
    }

    #[test]
    fn the_key_items_are_the_24_busiest() {
        // The number is how many are listed, so the last one is the busiest
        let daily = market((100..200).map(|item| (item, 30, item)));
        let expected: Vec<_> = (176..200).rev().collect();
        assert_eq!(key_items(&daily, 30, &[]), expected);
        // The next one takes the place of one that's hidden
        let hidden = key_items(&daily, 30, &[199, 180, 100]);
        assert_eq!((hidden.len(), hidden[0]), (24, 198));
        assert_eq!(hidden.last(), Some(&174));
        // It's the gold in it that counts, not how many there are
        let dear = [saved(9, 100, 1_000_000_000, 40)];
        let cheap = [saved(9, 100, 1, 1_000_000)];
        assert!(turnover(&dear) > turnover(&cheap));
    }

    #[test]
    fn a_key_item_is_listed_on_most_days_and_there_are_enough_of_it() {
        for (item, days, is_key) in [
            ((1, 7, 30), 7, true),
            ((1, 7, 29), 7, false),
            ((1, 4, 30), 7, true),
            ((1, 3, 30), 7, false),
            ((1, 16, 30), 30, true),
            ((1, 15, 30), 30, false),
        ] {
            let found = key_items(&market([item]), days, &[]);
            assert_eq!(found.len(), usize::from(is_key), "{item:?}");
        }
    }

    #[test]
    fn until_there_are_7_days_they_come_from_the_built_in_list() {
        let built_in = items::BUILT_IN.map(|(item, _)| item);
        assert_eq!(key_items(&[], 0, &[]), built_in[..24]);
        // The last one of the list is busy, and an item that isn't in it is busier
        for days in [1, 6] {
            let daily = market([(built_in[29], days, 10), (274_031, days, 1000)]);
            let found = key_items(&daily, days as usize, &built_in[..3]);
            assert_eq!(found[0], built_in[29]);
            assert_eq!(found[1..], built_in[3..26]);
        }
        let daily = market([(built_in[29], 7, 30), (274_031, 7, 1000)]);
        assert_eq!(key_items(&daily, 7, &[]), [274_031, built_in[29]]);
        // With enough of them hidden, there are fewer
        assert_eq!(key_items(&[], 0, &built_in[..10]).len(), 20);
    }
}
