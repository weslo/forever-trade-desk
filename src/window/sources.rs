//! The panel with the sources of an item's prices: what each one has, what the app uses it for, and what it means by a
//! price.

use std::collections::BTreeSet;

use eframe::egui::{Align, Rect, Ui, pos2, vec2};

use super::State;
use super::facts::Facts;
use super::look;
use super::parts;
use crate::clock::DAY;
use crate::dashboard::Item;
use crate::desk::View;
use crate::market::Source;
use crate::signals;
use crate::storage::Saved;
use crate::words::{count, money};

const HEADING_HEIGHT: f32 = 34.0;
const COLUMNS_HEIGHT: f32 = 32.0;
const ROW_HEIGHT: f32 = 34.0;
/// The panel's border, at the top and the bottom, and the space under the last row
const REST: f32 = 11.0;

/// How far the text is from the sides of the panel, and of its own column
const SIDE: f32 = 18.0;
const SPACE: f32 = 10.0;

/// The columns, with how much of the width each has, in percent. The second one is for a small window.
const COLUMNS: [(&str, f32, f32); 4] = [
    ("Source", 17.0, 24.0),
    ("Newest price", 24.0, 27.0),
    ("Used for", 15.0, 15.0),
    ("Price it gives", 44.0, 34.0),
];

/// How high the panel is with this many sources
pub fn height(sources: usize) -> f32 {
    HEADING_HEIGHT + COLUMNS_HEIGHT + ROW_HEIGHT * sources as f32 + REST
}

/// The sources of an item's prices and of its market's newest ones, and the ones that scanned the market
pub fn of(item: &Item, view: &View, facts: &Facts) -> Vec<Source> {
    let dashboard = facts.dashboard;
    let newest = item.now.iter().flat_map(|now| &now.prices);
    let mut sources: BTreeSet<_> = newest
        .chain(&item.daily)
        .map(|price| price.source)
        .collect();
    sources.extend(dashboard.scans.iter().map(|(source, _)| *source));
    let mut markets = view.markets.iter();
    let known = markets.find(|known| known.market == dashboard.market);
    sources.extend(known.iter().flat_map(|known| &known.sources));
    sources.into_iter().rev().collect()
}

/// A source's newest price of an item. If it's from before the source's last scan, it isn't there any more.
fn newest(item: &Item, source: Source, scanned: Option<i64>) -> Option<&Saved> {
    let is_from = |price: &&Saved| price.source == source;
    let now = item.now.iter().flat_map(|now| &now.prices).find(is_from);
    now.or_else(|| {
        let price = item.daily.iter().rev().find(is_from)?;
        let scanned = scanned.map(|time| time.div_euclid(DAY));
        scanned
            .is_none_or(|day| price.day() >= day)
            .then_some(price)
    })
}

/// What the app uses a source for
fn used_for(item: &Item, source: Source) -> &'static str {
    let is_from = |price: &Saved| price.source == source;
    // If nobody is selling the item, all of its prices are from the past
    let (is_now, past) = match item.daily.split_last() {
        Some((now, past)) if item.numbers.price_now().is_some() => (is_from(now), past),
        _ => (false, &item.daily[..]),
    };
    match (is_now, past.iter().any(is_from)) {
        (false, false) => "\u{2013}",
        _ if item.daily.iter().all(is_from) => "All prices",
        (true, true) => "Both",
        (true, false) => "Price now",
        (false, true) => "Past days",
    }
}

/// What a source means by a price
fn gives(source: Source, used_for: &str, is_small: bool) -> &'static str {
    match source {
        Source::ForeverTrading if is_small => "Cheapest real offer",
        Source::ForeverTrading => "Cheapest offer, very cheap lots skipped",
        Source::Auctionator => "Cheapest offer",
        Source::GoonbergTerminal if is_small => "Cheapest 15%, average",
        Source::GoonbergTerminal => "Average of the cheapest 15%",
        Source::Undermine if used_for == "Past days" => "Busiest hour each day",
        Source::Undermine if is_small => "Busiest or newest hour",
        Source::Undermine => "Past days: busiest hour. Today: newest hour",
    }
}

pub fn show(
    ui: &Ui,
    rect: Rect,
    item: &Item,
    sources: &[Source],
    facts: &Facts,
    state: &mut State,
) {
    let inner = parts::panel(ui.painter(), rect);
    parts::heading(ui, inner.min + vec2(SIDE, 21.0), "Sources");
    apart(ui, inner, item, facts, state);

    let painter = ui.painter();
    let mut left = 0.0;
    let columns = COLUMNS.map(|(words, wide, small)| {
        let part = if state.is_small { small } else { wide };
        let space = if left == 0.0 { SIDE } else { SPACE };
        let x = inner.left() + inner.width() * left / 100.0 + space;
        left += part;
        let end = if words == COLUMNS[3].0 { SIDE } else { SPACE };
        (words, x, inner.left() + inner.width() * left / 100.0 - end)
    });
    let top = inner.top() + HEADING_HEIGHT;
    let muted = look::TEXT_MUTED;
    for (words, left, _) in columns {
        let at = pos2(left, top + 15.5);
        parts::text(painter, at, Align::Min, look::HEAD, muted, words);
    }
    let mut top = top + COLUMNS_HEIGHT;
    parts::line(painter, inner.x_range(), top - 1.0, look::LINE);

    for (n, &source) in sources.iter().enumerate() {
        let row = Rect::from_x_y_ranges(inner.x_range(), top..=top + ROW_HEIGHT);
        top = row.bottom();
        let used_for = used_for(item, source);
        let gives = gives(source, used_for, state.is_small);
        let scans = facts.dashboard.scans.iter();
        let scanned = scans.clone().find(|(other, _)| *other == source);
        let scanned = scanned.map(|(_, time)| *time);
        let newest = newest(item, source, scanned);
        // The price, or nothing, and what's after it
        let (price, rest) = match (newest, scanned) {
            (Some(price), _) => {
                let when = when(price, facts, state.is_small);
                (money(price.price), format!(", {when}"))
            }
            (None, Some(time)) => {
                let date = facts.date_within(time, state.is_small);
                (String::new(), format!("Last scan {}", lower(&date)))
            }
            (None, None) => (String::new(), "\u{2013}".into()),
        };

        let words = format!(
            "{}. Newest price: {price}{rest}. Used for: {used_for}. Price it gives: {gives}",
            source.name()
        );
        if state.hover.is_on(ui, row) {
            painter.rect_filled(row, 0.0, look::FIELD);
        }
        if n + 1 < sources.len() {
            let bottom = row.bottom() - 1.0;
            parts::line(painter, row.x_range(), bottom, look::ROW_LINE);
        }
        let details = || facts.about_source(item, source, newest, scanned);
        let id = ("source", source.name());
        parts::explained(ui, id, row, &words, &mut state.hover, details);

        let (y, soft) = (row.center().y - 0.5, look::TEXT_SOFT);
        let at = |column: usize| pos2(columns[column].1, y);
        let width = |column: usize| columns[column].2 - columns[column].1;
        let (bold, strong) = (look::BODY_BOLD, look::TEXT_STRONG);
        parts::text_within(painter, at(0), width(0), bold, strong, source.name());
        if price.is_empty() {
            parts::text_within(painter, at(1), width(1), look::BODY, muted, &rest);
        } else {
            let pieces = [
                (look::OTHER_PRICE, soft, &*price),
                (look::BODY, soft, &*rest),
            ];
            parts::pieces(painter, at(1), &pieces);
        }
        let color = if used_for == "\u{2013}" { muted } else { soft };
        parts::text(painter, at(2), Align::Min, look::BODY, color, used_for);
        parts::text_within(painter, at(3), width(3), look::CONTROL, soft, gives);
    }
}

/// When a price is from, such as "13:56 today" or "28 December"
pub fn when(price: &Saved, facts: &Facts, is_small: bool) -> String {
    let date = lower(&facts.date_within(price.dated(), is_small));
    if price.has_time() && date == "today" {
        format!("{} today", facts.clock.time(price.time))
    } else {
        date
    }
}

/// "Today" inside other words
fn lower(date: &str) -> String {
    date.replace("Today", "today")
}

/// How far apart the newest prices of two or more sources are
fn apart(ui: &Ui, inner: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let prices = item.now.as_ref().map_or(&[][..], |now| &now.prices);
    let costs = || prices.iter().map(|price| price.price);
    let (Some(lowest), Some(highest)) = (costs().min(), costs().max()) else {
        return;
    };
    if prices.len() < 2 {
        return;
    }
    let percent = signals::percent(highest, lowest.max(1));
    let title = format!("{}% apart", count(percent));
    let date = facts.date_within(prices[0].dated(), state.is_small);
    let words = format!("{date}: {title}");
    let (at, muted) = (
        pos2(inner.right() - SIDE, inner.top() + 22.0),
        look::TEXT_MUTED,
    );
    let place = parts::text(ui.painter(), at, Align::Max, look::SMALL, muted, &words);
    let details = || facts.apart(prices, title.clone());
    parts::explained(ui, "apart", place, &words, &mut state.hover, details);
}
