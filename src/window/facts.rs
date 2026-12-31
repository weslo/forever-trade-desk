//! What's behind each number, for its hover details. Each fact is a label and a value, and the last line says where the
//! number is from and how old it is.

use std::collections::BTreeSet;

use eframe::egui::Color32;

use super::look;
use super::parts::Details;
use crate::clock::{Clock, DAY};
use crate::dashboard::{Dashboard, Item, NEAR};
use crate::fair_price;
use crate::market::Source;
use crate::signals::{self, Flag, MONTH, WEEK};
use crate::storage::{Now, Saved, State};
use crate::words::{self, about, change, compared, count, limit, money, number_of, times};

pub struct Facts<'a> {
    pub dashboard: &'a Dashboard,
    pub clock: &'a Clock,
    /// How many days the user wants to see
    pub view: i64,
}

/// The colour of a distance from the fair price or the normal price
pub fn shade(percent: i64) -> Color32 {
    if percent < -NEAR {
        look::PRICE_BELOW
    } else if percent > NEAR {
        look::PRICE_ABOVE
    } else {
        look::TEXT_SOFT
    }
}

/// The same, for a number that stands out
pub fn strong_shade(percent: i64) -> Color32 {
    if percent.abs() <= NEAR {
        look::TEXT_STRONG
    } else {
        shade(percent)
    }
}

/// How far a number is from another one, in whole percent. A half is rounded away from 0, like in the table, also if the
/// computer can only store something a little below it.
pub fn percent(change: f64) -> i64 {
    (change * 100.0 + 1e-9_f64.copysign(change)).round() as i64
}

fn line(label: impl Into<String>, value: impl Into<String>) -> (String, String) {
    (label.into(), value.into())
}

/// Details with an item's whole name, for where it's cut off
pub fn with_name(mut details: Details, item: &Item) -> Details {
    details.lines.insert(0, line(&item.name, ""));
    details
}

impl Facts<'_> {
    /// How many days the user sees, counted back from the newest one
    pub fn days(&self) -> i64 {
        match self.dashboard.today - self.dashboard.first_day + 1 {
            // Nothing shows more than that day yet
            1 => self.view,
            days => days.min(self.view),
        }
    }

    /// The first day that the user wants to see. There may be no prices yet.
    pub fn first_day(&self) -> i64 {
        self.dashboard.today - self.view + 1
    }

    /// The price that an item's change is compared with
    fn then<'a>(&self, item: &'a Item) -> Option<&'a Saved> {
        item.first(self.first_day().max(self.dashboard.first_day))
    }

    /// How far an item's price moved over the days that the user sees, in percent
    pub fn change_of(&self, item: &Item) -> Option<i64> {
        let then = self.then(item)?;
        Some(signals::percent(item.numbers.price_now()?, then.price))
    }

    /// The date of a time here
    fn date(&self, time: i64) -> String {
        if self.clock.is_today(time) {
            "Today".into()
        } else {
            self.clock.date(time)
        }
    }

    /// How many days something was before a newest price. That's only as long ago if the price is from today.
    fn before(&self, days: i64, newest: i64) -> String {
        let word = if self.clock.is_today(newest) {
            "ago"
        } else {
            "before"
        };
        format!("{} {word}", number_of(days, "day"))
    }

    /// The same for the market's newest prices
    fn days_before(&self, days: i64) -> String {
        self.before(days, self.dated(self.dashboard.today))
    }

    /// What the number from a week ago is called
    pub fn week_ago_name(&self) -> String {
        let day = self.dashboard.middle_a_week_ago().map(|(day, _)| day);
        self.days_before(day.map_or(WEEK as i64, |day| self.dashboard.today - day))
    }

    /// Such as "Today, 13:53"
    fn date_and_time(&self, time: i64) -> String {
        format!("{}, {}", self.date(time), self.clock.time(time))
    }

    /// The date of a day's price, if the next one is from `next`. A day ends at midnight UTC. That's in the afternoon in
    /// America, so two of them can have the same date here. Then the first one says when it ended.
    fn date_before(&self, next: Option<i64>, time: i64) -> String {
        let date = self.date(time);
        if next.is_none_or(|next| self.clock.day(next) != self.clock.day(time)) {
            return date;
        }
        let end = (time.div_euclid(DAY) + 1) * DAY;
        format!("{date}, until {}", self.clock.time(end))
    }

    /// What a day on the chart is called
    pub fn day_name(&self, day: i64) -> String {
        let next = (day < self.dashboard.today).then(|| self.dated(day + 1));
        self.date_before(next, self.dated(day))
    }

    /// The same, but short enough for under the chart
    pub fn short_day_name(&self, day: i64) -> String {
        let time = self.dated(day);
        if self.clock.is_today(time) {
            "Today".into()
        } else {
            self.clock.short_date(time)
        }
    }

    /// How many days ago an item was last listed, by the dates here
    pub fn last_listed(&self, item: &Item) -> Option<i64> {
        let last = item.last()?.dated();
        let today = self.clock.day(self.clock.now());
        Some((today - self.clock.day(last)).max(0))
    }

    /// The time to take a day's date from
    pub fn dated(&self, day: i64) -> i64 {
        let items = self.dashboard.key_items();
        let prices = items.filter_map(|item| item.on(day));
        let newest = prices.filter(|price| price.day() == day && price.has_time());
        let newest = newest.map(|price| price.time).max();
        newest.unwrap_or(day * DAY + DAY / 2)
    }

    /// Where a price is from, and when
    fn seen(&self, price: &Saved) -> String {
        let when = if price.has_time() {
            self.clock.when(price.time)
        } else {
            format!("on {}", self.clock.date(price.dated()))
        };
        format!("{} {when}", price.source.name())
    }

    /// The same, and how old it is
    fn source(&self, price: &Saved) -> String {
        let seen = self.seen(price);
        if price.has_time() {
            format!("{seen}, {}", self.clock.ago(price.time))
        } else {
            seen
        }
    }

    /// Where the newest look at an item was from, and how old that is
    fn look(&self, now: &Now) -> String {
        let (when, ago) = (self.clock.when(now.time), self.clock.ago(now.time));
        format!("{} {when}, {ago}", now.source.name())
    }

    /// Where the market's newest price is from, and how old it is
    fn newest(&self) -> String {
        let prices = self.dashboard.items.iter().filter_map(Item::last);
        let newest = prices.max_by_key(|price| price.time);
        newest.map_or(String::new(), |price| self.source(price))
    }

    /// Where the prices of the market's days are from
    fn sources(&self) -> String {
        let today = self.dashboard.today;
        let prices = || self.dashboard.key_items().flat_map(|item| &item.daily);
        let past = names(prices().filter(|price| price.day() < today));
        let now = names(prices().filter(|price| price.day() == today));
        if past.is_empty() || past == now {
            now
        } else {
            let newest = self.date(self.dated(today));
            format!("Past days: {past}. {newest}: {now}")
        }
    }

    pub fn price(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let (Some(price), Some(last)) = (numbers.price_now(), item.last()) else {
            return self.flag(item);
        };
        let mut lines = vec![
            line("Fair price", known(numbers.fair.map(money))),
            line("Normal price", known(numbers.normal.map(money))),
        ];
        lines.extend(self.doubt(item));
        Details {
            title: money(price),
            color: look::GOLD_VALUE,
            lines,
            source: self.source(last),
        }
    }

    /// Since when a low price is doubted. The flag can't always say it: it starts on day 7, and another can come first.
    fn doubt(&self, item: &Item) -> Option<(String, String)> {
        let Some(State::Doubted { since }) = item.numbers.state else {
            return None;
        };
        Some(line("Doubted low price", self.date_and_time(since)))
    }

    /// Why an item with a price doesn't have a fair one: the price before that is too old for it.
    fn too_old(&self, item: &Item) -> Vec<(String, String)> {
        match &item.daily[..] {
            [.., before, _] if item.numbers.fair.is_none() => vec![
                line("Price before this one", self.clock.date(before.dated())),
                line("Fair price uses", "The 7 days before"),
            ],
            _ => vec![],
        }
    }

    /// What there is to say where a fair price is missing
    fn without_fair(&self, item: &Item) -> Details {
        let lines = self.too_old(item);
        match (item.numbers.price_now(), item.last()) {
            (Some(_), Some(last)) if !lines.is_empty() => Details {
                title: "No fair price".into(),
                color: look::TEXT_STRONG,
                lines,
                source: self.source(last),
            },
            _ => self.flag(item),
        }
    }

    pub fn fair(&self, item: &Item) -> Details {
        let Some(fair) = item.numbers.fair else {
            return self.without_fair(item);
        };
        let days: Vec<_> = item
            .daily
            .iter()
            .map(|price| (price.day(), price.price))
            .collect();
        let today = days.last().map_or(0, |(day, _)| *day);
        let behind = fair_price::behind(today, &days);
        let mut lines = vec![line("Middle of", number_of(behind.len() as i64, "day"))];
        let mut prices = vec![];
        for (n, price) in item.daily.iter().enumerate() {
            if behind.iter().any(|(day, _)| *day == price.day()) {
                let next = item.daily.get(n + 1).map(Saved::dated);
                let date = self.date_before(next, price.dated());
                lines.push(line(date, money(price.price)));
                prices.push(price);
            }
        }
        lines.extend(self.week_ago(item));
        Details {
            title: format!("Fair price {}", money(fair)),
            color: look::TEXT_STRONG,
            lines,
            source: each_day(prices.into_iter()),
        }
    }

    /// What the fair price was a week ago
    fn week_ago(&self, item: &Item) -> Option<(String, String)> {
        let (day, price) = item.numbers.week_ago?;
        let newest = item.daily.last()?;
        let ago = self.before(newest.day() - day, newest.dated());
        Some(line(ago, money(price)))
    }

    pub fn against_fair(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let (Some(percent), Some(last)) = (numbers.against_fair(), item.last()) else {
            return self.without_fair(item);
        };
        Details {
            title: compared(percent, "fair"),
            color: strong_shade(percent),
            lines: vec![
                line("Price now", known(numbers.price.map(money))),
                line("Fair price", known(numbers.fair.map(money))),
            ],
            source: self.source(last),
        }
    }

    /// An item's first flag: the number, and the threshold that it has passed
    pub fn flag(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let limits = &self.dashboard.thresholds;
        let last = item.last();
        let flag = item.flags.first();
        let mut lines = vec![];
        let mut source = match (last, &item.now) {
            (Some(price), _) => self.source(price),
            // It never had a price that's kept
            (None, Some(now)) => self.look(now),
            (None, None) => self.newest(),
        };
        match flag {
            Some(Flag::NoneListed) => {
                let Some(last) = last else {
                    lines.push(line("Listed", "0"));
                    return self.about_flag(flag, lines, source);
                };
                lines.push(line("Last price", money(last.price)));
                lines.extend(
                    numbers
                        .fair
                        .map(|fair| line("Fair price then", money(fair))),
                );
                lines.extend(
                    numbers
                        .usual
                        .map(|usual| line("Usually listed", about(usual))),
                );
                let date = self.clock.date(last.dated());
                source = format!("{}, last listed on {date}", last.source.name());
            }
            Some(Flag::Falling | Flag::Rising) => {
                lines.extend(numbers.fair.map(|fair| line("Fair price now", money(fair))));
                lines.extend(self.week_ago(item));
                lines.extend(numbers.trend().map(|trend| line("Change", change(trend))));
                let is_falling = flag == Some(&Flag::Falling);
                let trend = if is_falling {
                    -limits.trend
                } else {
                    limits.trend
                };
                lines.push(line("Threshold", change(trend)));
                // Today's own price isn't part of the fair price
                if let [.., before, _] = &item.daily[..] {
                    let date = self.clock.date(before.dated());
                    source = format!("{}, to {date}", before.source.name());
                }
            }
            Some(Flag::ManyListed) => {
                lines.extend(numbers.listed.map(|listed| line("Listed", count(listed))));
                lines.extend(
                    numbers
                        .usual
                        .map(|usual| line("Usually listed", about(usual))),
                );
                let compared = numbers.times_usual();
                lines.extend(compared.map(|compared| line("Compared to usual", times(compared))));
                lines.push(line("Threshold", limit(limits.many)));
                source = item.now.as_ref().map_or(source, |now| self.look(now));
            }
            Some(Flag::Doubted) => {
                if let Some(State::Doubted { since }) = numbers.state {
                    lines.push(line("Low price first seen", self.date_and_time(since)));
                }
                lines.extend(
                    numbers
                        .price
                        .map(|price| line("Price in use", money(price))),
                );
                lines.push(line("Settled by", "The next price"));
            }
            Some(Flag::FewDays(days)) => {
                lines.push(line("Days of prices", days.to_string()));
                lines.push(line("Signals need", WEEK.to_string()));
            }
            None => {
                let against = numbers.against_fair();
                lines.extend(against.map(|against| line("Compared to fair", change(against))));
                let trend = numbers.trend();
                lines.extend(trend.map(|trend| line("Fair price, 7 days", change(trend))));
                lines.extend(self.too_old(item));
            }
        }
        self.about_flag(flag, lines, source)
    }

    fn about_flag(
        &self,
        flag: Option<&Flag>,
        lines: Vec<(String, String)>,
        source: String,
    ) -> Details {
        Details {
            title: flag.map_or("No signal".into(), |flag| flag.name().into()),
            color: look::TEXT_STRONG,
            lines,
            source,
        }
    }

    /// An item compared to its normal price
    pub fn against_normal(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let (Some(last), Some(normal)) = (item.last(), numbers.normal) else {
            return self.flag(item);
        };
        if numbers.price_now().is_none() {
            let mut details = self.flag(item);
            details.lines = vec![
                line("Last price", money(last.price)),
                line("Normal price", money(normal)),
            ];
            return details;
        }
        let percent = numbers.against_normal().unwrap_or_default();
        let month = signals::last_days(&item.daily, MONTH);
        let prices = || month.iter().map(|price| price.price);
        Details {
            title: compared(percent, "normal"),
            color: strong_shade(percent),
            lines: vec![
                line("Price now", money(last.price)),
                line("Normal price", money(normal)),
                line("30-day low", known(prices().min().map(money))),
                line("30-day high", known(prices().max().map(money))),
            ],
            source: self.source(last),
        }
    }

    pub fn change(&self, item: &Item) -> Details {
        let (Some(percent), Some(then), Some(now)) =
            (self.change_of(item), self.then(item), item.last())
        else {
            return self.without_change(item);
        };
        let source = if then.source == now.source {
            now.source.name().into()
        } else {
            let (then, now) = (then.source.name(), now.source.name());
            format!("Then: {then}. Now: {now}")
        };
        let date_then = self.date_before(Some(now.dated()), then.dated());
        Details {
            title: format!("{} in {}", change(percent), number_of(self.days(), "day")),
            color: look::TEXT_STRONG,
            lines: vec![
                line(date_then, money(then.price)),
                line(self.date(now.dated()), money(now.price)),
            ],
            source,
        }
    }

    /// An item's first price in the days that the user sees, if it's too late to compare the newest one with
    fn too_new(&self, item: &Item) -> Option<(String, String)> {
        let first = item
            .daily
            .partition_point(|price| price.day() < self.first_day());
        let first = item.daily.get(first)?;
        let is_missing = item.numbers.price_now().is_some() && self.change_of(item).is_none();
        let label = format!("First price in {}", number_of(self.days(), "day"));
        // On the first day, there's nothing to compare with for any of them
        (is_missing && self.dashboard.days > 1).then(|| line(label, self.date(first.dated())))
    }

    /// What there is to say where a change is missing
    fn without_change(&self, item: &Item) -> Details {
        let is_explained = matches!(
            item.flags.first(),
            Some(Flag::NoneListed | Flag::FewDays(_))
        );
        match (self.too_new(item), item.last()) {
            (Some(first), Some(last)) if !is_explained => Details {
                title: format!("No {}-day change", self.days()),
                color: look::TEXT_STRONG,
                lines: vec![first],
                source: self.source(last),
            },
            _ => self.flag(item),
        }
    }

    pub fn listed(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let (Some(listed), Some(now)) = (numbers.listed, &item.now) else {
            return self.flag(item);
        };
        let mut lines = vec![];
        lines.extend(
            numbers
                .usual
                .map(|usual| line("Usually listed", about(usual))),
        );
        let compared = numbers.times_usual();
        lines.extend(compared.map(|compared| line("Compared to usual", times(compared))));
        lines.push(line(
            "Many listed at",
            limit(self.dashboard.thresholds.many),
        ));
        Details {
            title: format!("{} listed", count(listed)),
            color: look::TEXT_STRONG,
            lines,
            source: self.look(now),
        }
    }

    /// Everything in an item's row at once, for the keyboard
    pub fn row(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let mut lines = vec![];
        lines.extend(item.flags.first().map(|flag| line("Signal", flag.name())));
        let price = numbers.price_now();
        lines.extend(price.map(|price| line("Price now", money(price))));
        lines.extend(self.doubt(item));
        if price.is_some() {
            lines.extend(numbers.fair.map(|fair| line("Fair price", money(fair))));
            lines.extend(self.too_old(item));
            let against = numbers.against_fair();
            lines.extend(against.map(|against| line("Compared to fair", change(against))));
            let label = format!("{}-day change", self.days());
            lines.extend(self.change_of(item).map(|moved| line(label, change(moved))));
            lines.extend(self.too_new(item));
        } else {
            lines.extend(numbers.price.map(|price| line("Last price", money(price))));
        }
        lines.extend(numbers.listed.map(|listed| line("Listed", count(listed))));
        lines.extend(
            numbers
                .usual
                .map(|usual| line("Usually listed", about(usual))),
        );
        Details {
            title: item.name.clone(),
            color: look::TEXT_STRONG,
            lines,
            source: match (item.last(), numbers.price_now()) {
                (Some(last), Some(_)) => self.source(last),
                _ => self.flag(item).source,
            },
        }
    }

    /// The middle of the key commodities, compared to normal
    pub fn middle(&self) -> Details {
        let today = self.dashboard.today;
        let middle = self.dashboard.middle(today).map(percent);
        let items = self.dashboard.key_items().count();
        let mut lines = vec![line("Middle of", number_of(items as i64, "item"))];
        if let Some((_, then)) = self.dashboard.middle_a_week_ago() {
            lines.push(line(self.week_ago_name(), change(percent(then))));
        }
        if let Some(then) = self.dashboard.middle(today - MONTH) {
            lines.push(line(self.days_before(MONTH), change(percent(then))));
        }
        let days = number_of(self.dashboard.days as i64, "day");
        lines.push(line("Normal price", format!("Middle of {days}")));
        Details {
            title: middle.map_or(String::new(), |middle| compared(middle, "normal")),
            color: middle.map_or(look::TEXT_STRONG, strong_shade),
            lines,
            source: self.sources(),
        }
    }

    /// How many of the key commodities are below normal, near it and above it
    pub fn spread(&self) -> Details {
        let spread = self.dashboard.spread();
        let items = number_of(spread.iter().sum::<usize>() as i64, "item");
        let labels = ["More than 5% below", "Within 5%", "More than 5% above"];
        let lines = labels.into_iter().zip(spread);
        Details {
            title: format!("{items} compared to normal"),
            color: look::TEXT_STRONG,
            lines: lines
                .map(|(label, number)| line(label, number.to_string()))
                .collect(),
            source: self.newest(),
        }
    }

    pub fn normal(&self) -> Details {
        Details {
            title: "Normal price".into(),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Middle of", "Last 30 days"),
                line("Blue", "Below normal"),
                line("Coral", "Above normal"),
            ],
            source: self.sources(),
        }
    }

    /// The switch for the days
    pub fn views(&self) -> Details {
        Details {
            title: "Days shown".into(),
            color: look::TEXT_STRONG,
            lines: vec![line("Keys", "1, 2 and 3")],
            source: "Normal is always the last 30 days".into(),
        }
    }

    pub fn thresholds(&self) -> Details {
        let limits = &self.dashboard.thresholds;
        Details {
            title: "Thresholds".into(),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Falling, Rising", format!("{}% in 7 days", limits.trend)),
                line("Many listed", format!("{} usual", limit(limits.many))),
            ],
            source: String::new(),
        }
    }

    /// A day on the chart, and an item's price then
    pub fn day(&self, day: i64, item: Option<&Item>) -> Details {
        let middle = self.dashboard.middle(day).map(percent);
        let mut lines = vec![line(self.middle_name(), known(middle.map(change)))];
        let price = item.and_then(|item| Some((item, item.on(day)?)));
        if let Some((item, price)) = price {
            let normal = item.numbers.normal.unwrap_or(price.price);
            let against = signals::percent(price.price, normal);
            lines.push(line(&item.name, change(against)));
            let is_from_then = price.day() == day;
            let label = if is_from_then {
                "Its price"
            } else {
                "Last price"
            };
            lines.push(line(label, money(price.price)));
        }
        Details {
            title: self.day_name(day),
            color: look::TEXT_STRONG,
            lines,
            source: match price {
                // The title says the date
                Some((_, price)) if price.day() == day && !price.has_time() => {
                    price.source.name().into()
                }
                Some((_, price)) => self.seen(price),
                None if day == self.dashboard.today => self.newest(),
                None => self.last_before(day),
            },
        }
    }

    /// Where the market's prices on a day are from. If there are none from that day, it says which day they're from.
    fn last_before(&self, day: i64) -> String {
        let prices = || self.dashboard.key_items().filter_map(|item| item.on(day));
        let last = prices().map(Saved::day).max().unwrap_or(day);
        let names = names(prices().filter(|price| price.day() == last));
        if last == day {
            names
        } else {
            format!("{names} on {}", self.clock.date(self.dated(last)))
        }
    }

    /// What the middle of the key commodities is called
    pub fn middle_name(&self) -> String {
        format!("Middle of all {}", self.dashboard.key_items().count())
    }
}

/// A value, or a dash if nobody knows
fn known(value: Option<String>) -> String {
    value.unwrap_or_else(|| "\u{2013}".into())
}

/// The sources that these prices are from
fn names<'a>(prices: impl Iterator<Item = &'a Saved>) -> String {
    words::sources(prices.map(|price| price.source))
}

/// The same, with what each source's price of a day is
fn each_day<'a>(prices: impl Iterator<Item = &'a Saved>) -> String {
    let sources: BTreeSet<_> = prices.map(|price| price.source).collect();
    let sources = sources.into_iter().rev().map(|source| {
        let what = match source {
            Source::Undermine => "busiest hour",
            _ => "last scan",
        };
        format!("{}, {what} each day", source.name())
    });
    sources.collect::<Vec<_>>().join(". ")
}
