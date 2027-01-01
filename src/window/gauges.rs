//! The gauges on an item's page: how close three of its numbers are to where a flag starts.

use eframe::egui::{Align, Color32, Rangef, Rect, Ui, pos2, vec2};

use super::State;
use super::facts::{Facts, strong_shade};
use super::look;
use super::parts::{self, Details};
use crate::dashboard::Item;
use crate::signals::Flag;
use crate::words::{change, limit, times};

pub const HEIGHT: f32 = 70.0;

/// The text and the numbers are this high together, and start this far under the panel's top.
const INSIDE: f32 = 47.0;
const ABOVE: f32 = 9.0;

/// How wide a gauge is at most, and how much room there is for what's beside it
const WIDEST: f32 = 236.0;
const BESIDE: f32 = 119.0;

struct Gauge {
    label: &'static str,
    /// Without a number, there's a dash, and no mark.
    value: Option<String>,
    color: Color32,
    /// Where the mark is, from 0 at the left side to 1 at the right
    mark: Option<f32>,
    /// Where the fair price is, or no change, or as many as usual
    middle: f32,
    /// Up to this part of it, and from this one on, a flag is there.
    low: Option<Zone>,
    high: Option<Zone>,
    details: Details,
}

struct Zone {
    part: f32,
    name: &'static str,
    /// Where it starts. Nobody has to be told that for "None listed".
    start: String,
    /// If the item has the flag
    is_on: bool,
}

pub fn show(ui: &Ui, rect: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let (numbers, limits) = (&item.numbers, &facts.dashboard.thresholds);
    let strong = look::TEXT_STRONG;
    let against_fair = numbers.against_fair();
    let trend = numbers.trend();
    // These go from -50% to +50%
    let part = |percent: i64| percent as f32 / 100.0 + 0.5;
    let moved = |flag: Flag, start: i64, name| Zone {
        part: part(start),
        name,
        start: change(start),
        is_on: item.flags.contains(&flag),
    };
    // Nothing marks where a flag would start that's off
    let trend_starts = limits.trend.start();
    // This one goes from 0 to 5 times as many as usual, and counts in tenths
    let usual = |tenths: i64| tenths as f32 / 50.0;
    let compared = numbers.times_usual();
    let is_gone = numbers.listed == Some(0);
    let none_listed = Zone {
        part: 0.024,
        name: "None listed",
        start: String::new(),
        is_on: true,
    };
    let gauges = [
        Gauge {
            label: "Compared to fair",
            value: against_fair.map(change),
            color: against_fair.map_or(strong, strong_shade),
            mark: against_fair.map(part),
            middle: 0.5,
            // The flags that start here aren't there yet
            low: None,
            high: None,
            details: facts.against_fair(item),
        },
        Gauge {
            label: "Fair price, 7 days",
            value: trend.map(change),
            color: strong,
            mark: trend.map(part),
            middle: 0.5,
            low: trend_starts.map(|start| moved(Flag::Falling, -start, "Falling")),
            high: trend_starts.map(|start| moved(Flag::Rising, start, "Rising")),
            details: facts.trend(item),
        },
        Gauge {
            label: "Listed vs usual",
            value: if is_gone {
                Some(limit(0))
            } else {
                compared.map(times)
            },
            color: strong,
            mark: if is_gone {
                Some(0.0)
            } else {
                compared.map(usual)
            },
            middle: usual(10),
            low: is_gone.then_some(none_listed),
            high: limits.many.start().map(|start| Zone {
                part: usual(start),
                name: "Many listed",
                start: limit(start),
                is_on: item.flags.contains(&Flag::ManyListed),
            }),
            details: facts.against_usual(item),
        },
    ];
    let line = Rangef::new(inner.top() + ABOVE, inner.top() + ABOVE + INSIDE);
    let cells = parts::columns(ui.painter(), inner, gauges.len(), line);
    for (n, (gauge, cell)) in gauges.iter().zip(cells).enumerate() {
        let value = gauge.value.as_deref().unwrap_or("\u{2013}");
        let words = format!("{}: {value}", gauge.label);
        let (hover, details) = (&mut state.hover, || gauge.details.clone());
        parts::explained(ui, ("gauge", n), cell, &words, hover, details);
        show_gauge(ui, cell, gauge, state.is_small);
    }
}

fn show_gauge(ui: &Ui, cell: Rect, gauge: &Gauge, is_small: bool) {
    let painter = ui.painter();
    let side = if is_small { 14.0 } else { 18.0 };
    let left = cell.left() + side;
    let top = cell.top() + ABOVE;
    let muted = look::TEXT_MUTED;
    let at = pos2(left, top + 9.5);
    parts::text(painter, at, Align::Min, look::SMALL, muted, gauge.label);
    let (value, color) = match &gauge.value {
        Some(value) => (&**value, gauge.color),
        None => ("\u{2013}", muted),
    };
    let at = pos2(left, top + 33.0);
    parts::text(painter, at, Align::Min, look::FIGURE, color, value);

    let width = (cell.width() - 2.0 * side - BESIDE).floor().min(WIDEST);
    let right = cell.right() - side;
    let track = Rect::from_min_size(pos2(right - width, top + 8.5), vec2(width, 8.0));
    let x = |part: f32| track.left() + track.width() * part.clamp(0.0, 1.0);
    painter.rect_filled(track, 0.0, look::LINE);
    let zones = [(&gauge.low, Align::Min), (&gauge.high, Align::Max)];
    for (zone, end) in zones {
        let Some(zone) = zone else {
            continue;
        };
        let mut place = track;
        if end == Align::Min {
            place.max.x = x(zone.part);
        } else {
            place.min.x = x(zone.part);
        }
        let (style, number, color, fill) = if zone.is_on {
            let (bold, number) = (look::SMALL_BOLD, look::SMALL_PRICE_BOLD);
            (bold, number, look::TEXT_STRONG, look::TEXT_SOFT)
        } else {
            (look::SMALL, look::SMALL_PRICE, muted, look::CONTROL_BORDER)
        };
        painter.rect_filled(place, 0.0, fill);

        let gap = if zone.start.is_empty() { 0.0 } else { 4.0 };
        let name = parts::width(painter, style, zone.name) + gap;
        let all = name + parts::width(painter, number, &zone.start);
        let left = track.left() + (width - all) * end.to_factor();
        let y = track.top() - 4.0 + 28.5;
        parts::text(painter, pos2(left, y), Align::Min, style, color, zone.name);
        let at = pos2(left + name, y);
        parts::text(painter, at, Align::Min, number, color, &zone.start);
    }
    let middle = (x(gauge.middle) - 0.5).round();
    parts::upright(painter, middle, track.y_range(), muted);
    if let Some(mark) = gauge.mark {
        let mark = x(mark).clamp(track.left() + 2.0, track.right() - 2.0);
        for (width, color) in [(6.0, look::PANEL), (3.0, look::TEXT_STRONG)] {
            let size = vec2(width, 16.0);
            let line = Rect::from_center_size(pos2(mark, track.center().y), size);
            painter.rect_filled(line, 0.0, color);
        }
    }
}
