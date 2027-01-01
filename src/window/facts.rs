//! What's behind each number, for its hover details. Each fact is a label and a value, and the last line says where the
//! number is from and how old it is.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::Color32;

use super::Tab;
use super::levels::Level;
use super::look;
use super::parts::Details;
use crate::clock::{Clock, DAY};
use crate::dashboard::{Dashboard, Item, NEAR};
use crate::fair_price;
use crate::market::{Kind, PriceLevels, Source};
use crate::signals::{self, Flag, MONTH, Numbers, Threshold, Thresholds, WEEK};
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

/// Where a flag starts, or that it's off
fn starts(threshold: Threshold, words: impl Fn(i64) -> String) -> String {
    threshold.start().map_or_else(|| "Off".into(), words)
}

/// Where Falling and Rising start
pub fn trend_starts(threshold: Threshold) -> String {
    starts(threshold, |percent| format!("{percent}% in 7 days"))
}

/// Where Many listed starts
pub fn many_starts(threshold: Threshold) -> String {
    starts(threshold, |tenths| format!("{} usual", limit(tenths)))
}

/// An item's whole name, for where it's cut off
pub fn named(name: &str, id: u32) -> Details {
    Details {
        title: name.into(),
        color: look::TEXT_STRONG,
        lines: vec![],
        source: format!("Item {id}"),
    }
}

/// The button on an item's page that goes back
pub fn back(to: Tab) -> Details {
    Details {
        title: to.back().into(),
        color: look::TEXT_STRONG,
        lines: vec![line("Key", "Esc")],
        source: "It opens where you left it".into(),
    }
}

/// The button that makes the thresholds the ones that the app started with
pub fn reset() -> Details {
    let start = Thresholds::default();
    Details {
        title: "Back to the start".into(),
        color: look::TEXT_STRONG,
        lines: vec![
            line("Falling, Rising", trend_starts(start.trend)),
            line("Many listed", many_starts(start.many)),
        ],
        source: String::new(),
    }
}

/// The search in the top bar, with the keys that lead there
pub fn search(is_mac: bool) -> Details {
    let keys = if is_mac { "Cmd+F" } else { "Ctrl+F" };
    Details {
        title: "Find an item".into(),
        color: look::TEXT_STRONG,
        lines: vec![line("By", "Name or ID"), line("Keys", keys)],
        source: String::new(),
    }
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
    pub fn then<'a>(&self, item: &'a Item) -> Option<&'a Saved> {
        item.first(self.first_day().max(self.dashboard.first_day))
    }

    /// How far an item's price moved over the days that the user sees, in percent
    pub fn change_of(&self, item: &Item) -> Option<i64> {
        let then = self.then(item)?;
        Some(signals::percent(item.numbers.price_now()?, then.price))
    }

    /// The date of a time here
    pub fn date(&self, time: i64) -> String {
        if self.clock.is_today(time) {
            "Today".into()
        } else {
            self.clock.date(time)
        }
    }

    /// The same, but short if there's less room
    pub fn date_within(&self, time: i64, is_small: bool) -> String {
        if is_small && !self.clock.is_today(time) {
            self.clock.short_date(time)
        } else {
            self.date(time)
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

    /// What a day is called under a chart. It can be an item's own chart.
    pub fn short_day_name(&self, item: Option<&Item>, day: i64) -> String {
        self.date_within(self.dated_by(item, day), true)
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
        let prices = prices.filter(|price| price.day() == day);
        // On the last day, someone may have looked at another item after them
        let last = self.dashboard.last_look;
        let last = last.filter(|_| day == self.dashboard.today);
        let newest = prices.map(Saved::dated).chain(last).max();
        newest.unwrap_or(day * DAY + DAY / 2)
    }

    /// The same, but if the item has a price from that day, it goes by that one.
    pub fn dated_by(&self, item: Option<&Item>, day: i64) -> i64 {
        let price = item.and_then(|item| item.on(day));
        let price = price.filter(|price| price.day() == day);
        price.map_or_else(|| self.dated(day), Saved::dated)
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
        match now.prices.first() {
            // Nobody may know when that was
            Some(price) if now.state == State::Listed => self.source(price),
            _ => self.look_at(now.source, now.time),
        }
    }

    fn look_at(&self, source: Source, time: i64) -> String {
        let (when, ago) = (self.clock.when(time), self.clock.ago(time));
        format!("{} {when}, {ago}", source.name())
    }

    /// Where the market's newest price is from, and how old it is
    fn newest(&self) -> String {
        let prices = self.dashboard.items.iter().filter_map(Item::last);
        let newest = prices.max_by_key(|price| price.time);
        newest.map_or(String::new(), |price| self.source(price))
    }

    /// Where the market's prices of the last 30 days are from
    fn sources(&self) -> String {
        let today = self.dashboard.today;
        let prices = self.dashboard.key_items().flat_map(|item| &item.daily);
        let prices = prices.filter(|price| price.day() >= today - MONTH);
        self.past_and_now(prices, today, self.dated(today))
    }

    /// Where an item's prices are from, the oldest first
    fn sources_of(&self, prices: &[Saved]) -> String {
        prices.last().map_or(String::new(), |last| {
            self.past_and_now(prices.iter(), last.day(), last.dated())
        })
    }

    /// The same for the prices on its chart. That starts with the last one from before its first day.
    pub fn sources_shown(&self, item: &Item) -> String {
        let start = item
            .daily
            .partition_point(|price| price.day() <= self.first_day());
        self.sources_of(&item.daily[start.saturating_sub(1)..])
    }

    /// Where prices are from, up to a day, and where that day's own are from. `dated` is a time on it.
    fn past_and_now<'a>(
        &self,
        prices: impl Iterator<Item = &'a Saved>,
        today: i64,
        dated: i64,
    ) -> String {
        let (past, now): (Vec<_>, Vec<_>) = prices.partition(|price| price.day() < today);
        let [past, now] = [past, now].map(|prices| names(prices.into_iter()));
        if past.is_empty() || past == now {
            now
        } else {
            format!("Past days: {past}. {}: {now}", self.date(dated))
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

    /// What there is to say where a number needs more days of prices. Another flag can come first, but it isn't why.
    fn too_few(&self, item: &Item) -> Details {
        let is_why = |flag: &&Flag| matches!(flag, Flag::FewDays(_));
        let why = item.flags.iter().find(is_why);
        self.about(item, why.or(item.flags.first()))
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
            _ => self.too_few(item),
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

    /// An item's first flag
    pub fn flag(&self, item: &Item) -> Details {
        self.about(item, item.flags.first())
    }

    /// One of an item's flags: the number, and the threshold that it has passed
    pub fn about(&self, item: &Item, flag: Option<&Flag>) -> Details {
        let numbers = &item.numbers;
        let limits = &self.dashboard.thresholds;
        let last = item.last();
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
                lines = self.fair_prices(item);
                lines.extend(numbers.trend().map(|trend| line("Change", change(trend))));
                let is_falling = flag == Some(&Flag::Falling);
                let trend = limits.trend.number;
                let trend = if is_falling { -trend } else { trend };
                lines.push(line("Threshold", change(trend)));
                source = self.up_to_the_day_before(item).unwrap_or(source);
            }
            Some(Flag::ManyListed) => {
                lines.extend(numbers.listed.map(|listed| line("Listed", count(listed))));
                lines.extend(
                    numbers
                        .usual
                        .map(|usual| line("Usually listed", about(usual))),
                );
                let compared = times_usual(numbers);
                lines.extend(compared.map(|compared| line("Compared to usual", compared)));
                lines.push(line("Threshold", limit(limits.many.number)));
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

    /// The fair price now, and a week ago
    fn fair_prices(&self, item: &Item) -> Vec<(String, String)> {
        let now = item.numbers.fair;
        let mut lines: Vec<_> = now
            .map(|fair| line("Fair price now", money(fair)))
            .into_iter()
            .collect();
        lines.extend(self.week_ago(item));
        lines
    }

    /// Where the newest price behind the fair price is from. Today's own price isn't one of them.
    fn up_to_the_day_before(&self, item: &Item) -> Option<String> {
        let [.., before, _] = &item.daily[..] else {
            return None;
        };
        let date = self.clock.date(before.dated());
        Some(format!("{}, to {date}", before.source.name()))
    }

    /// How far the fair price moved in 7 days. If there's a flag for that, it's about the flag.
    pub fn trend(&self, item: &Item) -> Details {
        let is_about_it = |flag: &&Flag| matches!(flag, Flag::Falling | Flag::Rising);
        if let flag @ Some(_) = item.flags.iter().find(is_about_it) {
            return self.about(item, flag);
        }
        let numbers = &item.numbers;
        let (Some(_), Some(last)) = (numbers.fair, item.last()) else {
            return self.without_fair(item);
        };
        let mut lines = self.fair_prices(item);
        let title = if let Some(trend) = numbers.trend() {
            let start = starts(self.dashboard.thresholds.trend, |start| {
                format!("±{start}%")
            });
            lines.push(line("Falling, Rising at", start));
            format!("{} in {WEEK} days", change(trend))
        } else {
            let week_ago = self.before(WEEK as i64, last.dated());
            lines.push(line(week_ago, known(None)));
            format!("No {WEEK}-day change")
        };
        Details {
            title,
            color: look::TEXT_STRONG,
            lines,
            source: self
                .up_to_the_day_before(item)
                .unwrap_or_else(|| self.source(last)),
        }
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
            return self.too_few(item);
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
        let mut lines = vec![
            line("Price now", money(last.price)),
            line("Normal price", money(normal)),
        ];
        lines.extend(low_and_high(item));
        Details {
            title: compared(percent, "normal"),
            color: strong_shade(percent),
            lines,
            source: self.source(last),
        }
    }

    /// An item's normal price, and what it goes by
    pub fn normal_price(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        let Some(normal) = numbers.normal else {
            return self.too_few(item);
        };
        let mut lines = vec![];
        if numbers.price_now().is_some() {
            let against = numbers.against_normal();
            lines.extend(against.map(|against| line("Compared to normal", change(against))));
        }
        lines.extend(low_and_high(item));
        lines.push(line("Middle of", number_of(numbers.days as i64, "day")));
        Details {
            title: format!("Normal price {}", money(normal)),
            color: look::TEXT_STRONG,
            lines,
            source: self.sources_of(signals::last_days(&item.daily, MONTH)),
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

    /// An item's first price in the days that the user sees
    pub fn first_shown<'a>(&self, item: &'a Item) -> Option<&'a Saved> {
        let mut prices = item.daily.iter();
        prices.find(|price| price.day() >= self.first_day())
    }

    /// The same, if it's too late to compare the newest one with
    fn too_new(&self, item: &Item) -> Option<(String, String)> {
        let first = self.first_shown(item)?;
        let label = format!("First price in {}", number_of(self.days(), "day"));
        // On the first day, there's nothing to compare with for any of them
        let is_missing = self.change_of(item).is_none() && self.dashboard.days > 1;
        is_missing.then(|| line(label, self.date(first.dated())))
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
        let Some(now) = &item.now else {
            return self.flag(item);
        };
        let mut lines = vec![];
        lines.extend(
            numbers
                .usual
                .map(|usual| line("Usually listed", about(usual))),
        );
        let compared = times_usual(numbers);
        lines.extend(compared.map(|compared| line("Compared to usual", compared)));
        let start = starts(self.dashboard.thresholds.many, limit);
        lines.push(line("Many listed at", start));
        Details {
            title: match numbers.listed {
                Some(listed) => format!("{} listed", count(listed)),
                // Not every source says
                None => "No count".into(),
            },
            color: look::TEXT_STRONG,
            lines,
            source: self.look(now),
        }
    }

    /// How many are listed, compared to how many usually are. If there's a flag for that, it's about the flag.
    pub fn against_usual(&self, item: &Item) -> Details {
        let numbers = &item.numbers;
        if item.flags.contains(&Flag::ManyListed) {
            return self.about(item, Some(&Flag::ManyListed));
        }
        if numbers.days < 2 {
            return self.too_few(item);
        }
        let (Some(compared), Some(listed), Some(now)) =
            (times_usual(numbers), numbers.listed, &item.now)
        else {
            return self.listed(item);
        };
        let usual = numbers.usual.map(about);
        let start = starts(self.dashboard.thresholds.many, limit);
        Details {
            title: format!("{compared} usual"),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Listed", count(listed)),
                line("Usually listed", known(usual)),
                line("Many listed at", start),
            ],
            source: self.look(now),
        }
    }

    /// What an item cost on a day of its own chart, its fair price then, and how many were listed
    pub fn on_day(&self, item: &Item, day: i64) -> Details {
        let Some(price) = item.on(day) else {
            return self.flag(item);
        };
        let date = self.on_its_day(item, day);
        if price.day() != day {
            return Details {
                title: format!("No price {date}"),
                color: look::TEXT_STRONG,
                lines: vec![line("Last price", money(price.price))],
                source: self.seen(price),
            };
        }
        let days: Vec<_> = item
            .daily
            .iter()
            .map(|price| (price.day(), price.price))
            .collect();
        let fair = fair_price::on(day, &days);
        let mut lines = vec![line("Fair price", known(fair.map(money)))];
        lines.extend(fair.map(|fair| {
            let percent = signals::percent(price.price, fair);
            line("Compared to fair", change(percent))
        }));
        lines.push(line("Listed", known(price.quantity.map(count))));
        Details {
            title: format!("{} {date}", money(price.price)),
            color: look::GOLD_VALUE,
            lines,
            source: if price.has_time() && Some(price) == item.last() {
                self.source(price)
            } else {
                format!("{}, {} that day", price.source.name(), what(price))
            },
        }
    }

    /// A day of an item's chart, such as "today", or "on 27 December, until 16:00"
    fn on_its_day(&self, item: &Item, day: i64) -> String {
        let dated = |day| self.dated_by(Some(item), day);
        let next = (day < self.dashboard.today).then(|| dated(day + 1));
        let date = self.date_before(next, dated(day));
        match date.strip_prefix("Today") {
            Some(rest) => format!("today{rest}"),
            None => format!("on {date}"),
        }
    }

    /// Such as "today", or "on 27 December"
    pub fn on(&self, time: i64) -> String {
        if self.clock.is_today(time) {
            "today".into()
        } else {
            format!("on {}", self.clock.date(time))
        }
    }

    /// The items listed at a price, and what it would cost to buy them all, from the cheapest one on
    pub fn level(&self, level: &Level, source: Source, levels: &PriceLevels) -> Details {
        let mut lines = vec![
            line("Listed here", count(level.listed)),
            line("Up to here", count(level.up_to)),
            line("Cost of all", money(level.cost)),
        ];
        lines.extend(level.is_used.map(|is_used| {
            let words = if is_used { "Yes" } else { "No, too few" };
            line("Used as the price", words)
        }));
        let is_used = level.is_used == Some(true);
        Details {
            title: money(level.price),
            color: if is_used {
                look::GOLD_VALUE
            } else {
                look::TEXT_STRONG
            },
            lines,
            source: self.look_at(source, levels.time),
        }
    }

    /// How many more are listed than the source's price levels have. They all cost more than the last one.
    pub fn higher(&self, item: &Item, more: i64, above: i64) -> Details {
        let source = item.now.as_ref().map(|now| self.look(now));
        Details {
            title: format!("Above {}", money(above)),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Listed", count(more)),
                line("Listed at any price", known(item.numbers.listed.map(count))),
            ],
            source: source.unwrap_or_default(),
        }
    }

    /// What a source knows about an item, and how many of its days are from there
    pub fn about_source(
        &self,
        item: &Item,
        source: Source,
        newest: Option<&Saved>,
        scanned: Option<i64>,
    ) -> Details {
        let mut lines = vec![];
        if let Some(price) = newest {
            lines.push(line("Newest price", money(price.price)));
            lines.extend(price.quantity.map(|listed| line("Listed", count(listed))));
        }
        lines.extend(scanned.map(|time| line("Last scan", self.date_and_time(time))));
        let month = signals::last_days(&item.daily, MONTH);
        let used = month.iter().filter(|price| price.source == source).count();
        lines.push(line("Days used", format!("{used} of {}", month.len())));
        Details {
            title: source.name().into(),
            color: look::TEXT_STRONG,
            lines,
            source: match (newest, scanned) {
                (Some(price), _) => self.source(price),
                (None, Some(time)) => self.look_at(source, time),
                (None, None) => String::new(),
            },
        }
    }

    /// How far apart the newest prices of an item's sources are
    pub fn apart(&self, prices: &[Saved], title: String) -> Details {
        let price = |price: &Saved| line(price.source.name(), money(price.price));
        // They're from one day in UTC, and that can have two dates here
        let dates = prices.iter().map(|price| {
            let date = self.date(price.dated()).replace("Today", "today");
            (self.clock.day(price.dated()), date)
        });
        let dates: BTreeMap<_, _> = dates.collect();
        let dates: Vec<_> = dates.into_values().collect();
        Details {
            title,
            color: look::TEXT_STRONG,
            lines: prices.iter().rev().map(price).collect(),
            source: format!("Newest prices, {}", dates.join(" and ")),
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

    /// The button on an item's page that takes the item off the dashboard, or puts it back
    pub fn hide(&self, item: &Item) -> Details {
        let (title, dashboard) = if item.is_hidden {
            ("Hidden from the dashboard", "Hidden")
        } else if item.is_key || item.is_watched {
            ("Hide from the dashboard", "Leaves the list")
        } else {
            ("Hide from the dashboard", "Stays off it")
        };
        let watchlist = if item.is_watched {
            "Leaves it"
        } else {
            "Not on it"
        };
        Details {
            title: title.into(),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Dashboard", dashboard),
                line("Watchlist", watchlist),
                line("New prices", "Still come in"),
            ],
            source: "Undo it here or in Settings".into(),
        }
    }

    /// The items that have one of these flags now
    pub fn now(&self, flags: &[Flag]) -> Details {
        /// More than that would be a second list of signals
        const MOST: usize = 8;
        let items = self.dashboard.flagged(flags);
        let number = |item: &Item, flag| match flag {
            Flag::ManyListed => known(item.numbers.times_usual().map(times)),
            _ => known(item.numbers.trend().map(change)),
        };
        let shown = items.iter().take(MOST);
        let more = items.len().saturating_sub(MOST);
        Details {
            title: format!("{} now", items.len()),
            color: look::TEXT_STRONG,
            lines: shown
                .map(|(item, flag)| line(&item.name, number(item, *flag)))
                .collect(),
            source: if more > 0 {
                format!("And {more} more")
            } else {
                String::new()
            },
        }
    }

    pub fn thresholds(&self) -> Details {
        let limits = &self.dashboard.thresholds;
        Details {
            title: "Thresholds".into(),
            color: look::TEXT_STRONG,
            lines: vec![
                line("Falling, Rising", trend_starts(limits.trend)),
                line("Many listed", many_starts(limits.many)),
            ],
            source: "Change them in Settings".into(),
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
    let sources: BTreeSet<_> = prices.map(|price| (price.source, what(price))).collect();
    let sources = sources.into_iter().rev();
    let sources = sources.map(|(source, what)| format!("{}, {what} each day", source.name()));
    sources.collect::<Vec<_>>().join(". ")
}

/// What the price of a past day is
fn what(price: &Saved) -> &'static str {
    match (price.source, price.kind) {
        (Source::Undermine, Kind::Daily) => "busiest hour",
        (Source::Undermine, _) => "newest hour",
        _ => "last scan",
    }
}

/// How many times as many as usual are listed. If there are none, that's exactly 0.
fn times_usual(numbers: &Numbers) -> Option<String> {
    let compared = numbers.times_usual()?;
    Some(match numbers.listed {
        Some(0) => limit(0),
        _ => times(compared),
    })
}

/// The lowest and the highest price of the last 30 days
fn low_and_high(item: &Item) -> [(String, String); 2] {
    let month = signals::last_days(&item.daily, MONTH);
    let prices = || month.iter().map(|price| price.price);
    [
        line("30-day low", known(prices().min().map(money))),
        line("30-day high", known(prices().max().map(money))),
    ]
}
