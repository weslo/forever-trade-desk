//! The panel that lists the items with a signal, with the number behind each. Without any, it says what it looks for.

use eframe::egui::{Align, Id, Rect, Role, ScrollArea, Ui, pos2, vec2};

use super::State;
use super::facts::{self, Facts, with_name};
use super::look;
use super::page;
use super::parts;
use super::settings::{self, Part};
use crate::dashboard::Item;
use crate::signals::{Flag, WEEK};
use crate::words::{change, limit, money, times};

/// The thresholds under the list
const FOOTER_HEIGHT: f32 = 33.0;

pub fn show(ui: &mut Ui, rect: Rect, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let side = if state.is_small { 14.0 } else { 18.0 };
    let days = facts.dashboard.days;
    if days < WEEK {
        let top = inner.top() + 12.0;
        let day = format!("Day {days} of {WEEK}");
        parts::panel_head(ui, inner, top, side, "Signals", &day);
        let bar = pos2(inner.left() + side, top + 30.0);
        let bar = Rect::from_min_size(bar, vec2(inner.width() - 2.0 * side, 8.0));
        parts::bar(ui.painter(), bar, days as f32 / WEEK as f32);
        looks_for(ui, inner, top + 48.0, 33.0, side, facts);
        return;
    }

    let signals = facts.dashboard.signals();
    let top = inner.top() + if state.is_small { 10.0 } else { 14.0 };
    let count = format!("{} of {} items", signals.len(), facts.dashboard.items.len());
    parts::panel_head(ui, inner, top, side, "Signals", &count);
    let top = top + if state.is_small { 28.0 } else { 32.0 };
    parts::line(ui.painter(), inner.x_range(), top, look::LINE);
    let mut list = inner.with_min_y(top + 1.0);
    if !state.is_small {
        list.max.y -= FOOTER_HEIGHT;
        let footer = inner.with_min_y(list.bottom());
        thresholds(ui, footer, side, facts, state);
    }
    if signals.is_empty() {
        looks_for(ui, inner, list.top(), 32.0, side, facts);
        return;
    }
    let height = if state.is_small { 30.0 } else { 32.0 };
    let mut ui = parts::part_of(ui, "signals", list);
    let scroll = ScrollArea::vertical().auto_shrink(false);
    scroll.show(&mut ui, |ui| {
        for (item, flag) in signals {
            let (_, row) = ui.allocate_space(vec2(list.width(), height));
            show_item(ui, row, side, item, flag, facts, state);
        }
    });
}

/// What egui knows an item's signal by
pub fn id(item: u32) -> Id {
    Id::unique(("signal", item))
}

fn show_item(
    ui: &Ui,
    row: Rect,
    side: f32,
    item: &Item,
    flag: Flag,
    facts: &Facts,
    state: &mut State,
) {
    let words = format!("{}. {}", item.name, facts.flag(item).words());
    let control = parts::control(ui, id(item.id), row, Role::Link, &words);
    if parts::is_pressed(&control) {
        page::open_from(ui, item.id, &control, state);
    }
    if state.hover.is_on(ui, row) {
        ui.painter().rect_filled(row, 0.0, look::FIELD);
    }

    let painter = ui.painter();
    let bottom = row.bottom() - 1.0;
    parts::line(painter, row.x_range(), bottom, look::ROW_LINE);
    let y = f32::midpoint(row.top(), bottom);
    let (left, right) = (row.left() + side, row.right() - side);
    parts::flag(painter, pos2(left, y), &flag.name(), false);

    // The number that the flag is about, and what it is
    let numbers = &item.numbers;
    let (number, unit) = match flag {
        Flag::Falling | Flag::Rising => (numbers.trend().map(change), "in 7 days"),
        Flag::ManyListed => (numbers.times_usual().map(times), "usual"),
        _ => match facts.last_listed(item) {
            None => (None, ""),
            Some(0) => (None, "today"),
            Some(1) => (Some("1".into()), "day ago"),
            Some(days) => (Some(days.to_string()), "days ago"),
        },
    };
    let (flags, numbers_width, units) = if state.is_small {
        (90.0, 46.0, 58.0)
    } else {
        (96.0, 58.0, 60.0)
    };
    let muted = look::TEXT_MUTED;
    let at = pos2(right - units + 5.0, y + 1.0);
    parts::text(painter, at, Align::Min, look::SMALL, muted, unit);
    let strong = look::TEXT_STRONG;
    let at = pos2(right - units, y);
    let number = number.unwrap_or_default();
    parts::text(painter, at, Align::Max, look::NUMBER, strong, &number);
    let mut end = at.x - numbers_width;
    if !state.is_small {
        let at = pos2(end, y);
        if let Some(price) = numbers.price_now() {
            let (style, gold) = (look::NUMBER, look::GOLD_VALUE);
            parts::text(painter, at, Align::Max, style, gold, &money(price));
        } else if let Some(price) = numbers.price {
            let last = format!("Last {}", money(price));
            let style = look::OTHER_PRICE;
            parts::text(painter, at, Align::Max, style, muted, &last);
        }
        end -= 92.0;
    }
    let at = pos2(left + flags, y);
    let name = &item.name;
    let is_cut_off = parts::text_within(painter, at, end - at.x, look::ITEM, strong, name);
    if state.hover.is_on(ui, row) || state.hover.has_keyboard(ui, &control) {
        let mut details = facts.flag(item);
        if is_cut_off {
            details = with_name(details, item);
        }
        state.hover.explain(row, Align::Max, details);
        state.hover.item = Some(item.id);
    }
    parts::focus_ring(ui, &control, true);
}

/// The flags with their thresholds
fn looks_for(ui: &Ui, inner: Rect, top: f32, height: f32, side: f32, facts: &Facts) {
    let limits = &facts.dashboard.thresholds;
    let trend = facts::trend_starts(limits.trend);
    let many = facts::many_starts(limits.many);
    let rows: [(&[&str], String); 2] = [(&["Falling", "Rising"], trend), (&["Many listed"], many)];
    let painter = ui.painter();
    let mut top = top;
    for (n, (flags, threshold)) in rows.into_iter().enumerate() {
        let row = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), height));
        if n > 0 {
            parts::line(painter, row.x_range(), top, look::ROW_LINE);
        }
        let y = f32::midpoint(top + n.min(1) as f32, row.bottom());
        let mut left = row.left() + side;
        for flag in flags {
            left = parts::flag(painter, pos2(left, y), flag, true).right() + 8.0;
        }
        let at = pos2(row.right() - side, y);
        let muted = look::TEXT_MUTED;
        parts::text(painter, at, Align::Max, look::CONTROL, muted, &threshold);
        let words = format!("{}: {threshold}", flags.join(", "));
        parts::say(ui, flags[0], row, Role::Label, &words);
        top += height;
    }
}

/// The thresholds that are on, which lead to where the user can change them
fn thresholds(ui: &Ui, rect: Rect, side: f32, facts: &Facts, state: &mut State) {
    let painter = ui.painter();
    parts::line(painter, rect.x_range(), rect.top(), look::LINE);
    let details = facts.thresholds();
    let id = ui.scope_id().with("thresholds");
    let control = parts::control(ui, id, rect, Role::Link, &details.words());
    if parts::is_pressed(&control) {
        settings::open_at(Part::Thresholds, &control, state);
    }
    let limits = &facts.dashboard.thresholds;
    let y = rect.center().y;
    let (at, style) = (pos2(rect.right() - side, y), look::SMALL);
    let blue = if control.hovered() {
        look::BLUE_HOVER
    } else {
        look::BLUE
    };
    let link = parts::text(painter, at, Align::Max, style, blue, "Thresholds");
    parts::underline(painter, link, style, blue);
    let mut left = rect.left() + side;
    let trend = limits.trend.start();
    for (label, threshold) in [
        ("7 days ", trend.map(|percent| format!("±{percent}%"))),
        ("Listed ", limits.many.start().map(limit)),
    ] {
        let Some(threshold) = threshold else {
            continue;
        };
        let pieces = [
            (look::SMALL, look::TEXT_MUTED, label),
            (look::SMALL_BOLD, look::TEXT_SOFT, &threshold),
        ];
        left = parts::pieces(painter, pos2(left, y), &pieces) + 18.0;
    }
    state.hover.explain_control(ui, &control, || details);
    parts::focus_ring(ui, &control, true);
}
