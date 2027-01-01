//! An item's page: everything the app knows about one item. It takes the dashboard's place until the user goes back.

use eframe::egui::{
    Align, Color32, Context, Id, Rangef, Rect, Response, Role, ScrollArea, Ui, pos2, vec2,
};

use super::facts::{Facts, strong_shade};
use super::frame::SIDE;
use super::look;
use super::parts::{self, Button, Details};
use super::{Ask, GAP, State, chart, gauges, levels, price_chart, sources};
use crate::dashboard::Item;
use crate::desk::{Order, View};
use crate::signals::{Flag, MONTH, WEEK, last_days};
use crate::storage::Saved;
use crate::words::{about, change, count, money, number_of};

const HEAD_HEIGHT: f32 = 32.0;
const FIGURES_HEIGHT: f32 = 93.0;

/// The page that's open
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub item: u32,
    /// What the keyboard goes back to afterwards, if it opened the page
    from: Option<Id>,
    /// If it has only just opened. Then it starts at the top.
    is_new: bool,
}

/// Opens an item's page. If the keyboard did that, it goes on at the button that leads back. `from` is what it was on.
pub fn open(ctx: &Context, item: u32, from: Option<Id>, state: &mut State) {
    state.asks.push(Ask::Order(Order::Open(item)));
    if from.is_some() || state.hover.by_keyboard {
        ctx.memory_mut(|memory| memory.request_focus(back_id()));
    }
    state.page = Some(Page {
        item,
        from: from.or(state.page.and_then(|page| page.from)),
        is_new: true,
    });
}

/// The same, for something on the dashboard that was pressed
pub fn open_from(ui: &Ui, item: u32, control: &Response, state: &mut State) {
    let from = control.has_focus().then_some(control.id);
    open(ui.ctx(), item, from, state);
}

/// Goes back to the dashboard.
pub fn close(ctx: &Context, state: &mut State) {
    let from = state.page.take().and_then(|page| page.from);
    if let Some(from) = from {
        ctx.memory_mut(|memory| memory.request_focus(from));
    }
}

fn back_id() -> Id {
    Id::unique("back to the dashboard")
}

/// `space` is everything between the top bar and the status line, or under a notice. `above` is how far down the page
/// starts there.
pub fn show(
    ui: &mut Ui,
    space: Rect,
    above: f32,
    item: &Item,
    view: &View,
    facts: &Facts,
    state: &mut State,
) {
    let sources = sources::of(item, view, facts);
    let sources_height = sources::height(sources.len());
    let least_chart = if state.is_small { 346.0 } else { 298.0 };
    let least = least_chart + GAP + sources_height;
    let top = above + HEAD_HEIGHT + FIGURES_HEIGHT + gauges::HEIGHT + 3.0 * GAP;
    let room = space.height() - top - GAP;
    // If everything fits, the price levels scroll by themselves. Otherwise the page does.
    let (left_height, right_height) = if least <= room {
        (room, room)
    } else {
        (least, levels::height(item))
    };
    let height = top + left_height.max(right_height) + GAP;

    let mut ui = parts::part_of(ui, "page", space);
    let mut scroll = ScrollArea::vertical().auto_shrink(false);
    if let Some(page) = state.page.as_mut().filter(|page| page.is_new) {
        page.is_new = false;
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    scroll.show(&mut ui, |ui| {
        let (_, page) = ui.allocate_space(vec2(space.width(), height));
        let inside = page.shrink2(vec2(SIDE, 0.0));
        let row =
            |top: f32, height: f32| Rect::from_x_y_ranges(inside.x_range(), top..=top + height);
        let head_row = row(page.top() + above, HEAD_HEIGHT);
        head(ui, head_row, item, facts, state);
        let figures_row = row(head_row.bottom() + GAP, FIGURES_HEIGHT);
        figures(ui, figures_row, item, facts, state);
        let gauges_row = row(figures_row.bottom() + GAP, gauges::HEIGHT);
        gauges::show(ui, gauges_row, item, facts, state);

        let part = if state.is_small {
            564.0 / 906.0
        } else {
            826.0 / 1226.0
        };
        let middle = inside.left() + ((inside.width() - GAP) * part).round();
        let left = row(gauges_row.bottom() + GAP, left_height).with_max_x(middle);
        let chart = left.with_max_y(left.bottom() - GAP - sources_height);
        price_chart::show(ui, chart, item, facts, state);
        let below = left.with_min_y(chart.bottom() + GAP);
        sources::show(ui, below, item, &sources, facts, state);
        let right = row(left.top(), right_height).with_min_x(middle + GAP);
        levels::show(ui, right, item, facts, state);
    });
}

/// The way back, the item's name and flags, and what the user can do with it
fn head(ui: &Ui, row: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let painter = ui.painter();
    let (is_small, y) = (state.is_small, row.center().y);

    let (watch, watch_label) = if item.is_watched {
        (Order::StopWatching(item.id), "Stop watching")
    } else {
        (Order::Watch(item.id), "Watch")
    };
    let watch_button = Button::toggle("watch", watch_label, watch_label).with_star(item.is_watched);
    let (hide, hide_name, short) = if item.is_hidden {
        (
            Order::Unhide(item.id),
            "Show on the dashboard",
            "Show again",
        )
    } else {
        (Order::Hide(item.id), "Hide from the dashboard", "Hide")
    };
    let hide_label = if is_small { short } else { hide_name };
    let hide_button = Button::toggle("hide", hide_label, hide_name);
    let views_left = row.right() - chart::views_width(painter);
    let hide_left = views_left - GAP - hide_button.width(painter);
    let watch_left = hide_left - GAP - watch_button.width(painter);

    let back = Button::back("Dashboard", "Back to the dashboard", back_id());
    let back = back.show(ui, row.min);
    state.hover.explain_control(ui, &back, || facts.back());
    if back.clicked() {
        close(ui.ctx(), state);
    }

    // The name gets what the rest leaves
    let number = format!("Item {}", item.id);
    let has_number = !is_small && item.name != number;
    let number_width = if has_number {
        GAP + parts::width(painter, look::CONTROL, &number)
    } else {
        0.0
    };
    let names = item.flags.iter().map(|flag| flag.name());
    let flag_widths = names.map(|name| parts::flag_width(painter, &name) + 6.0);
    let flags_width = GAP - 6.0 + flag_widths.sum::<f32>();
    let at = pos2(back.rect.right() + GAP, y);
    let width = watch_left - GAP - number_width - flags_width - at.x;
    let (style, strong) = (look::TITLE, look::TEXT_STRONG);
    let is_cut_off = parts::text_within(painter, at, width, style, strong, &item.name);
    let name_width = parts::width(painter, style, &item.name).min(width);
    let name = Rect::from_x_y_ranges(at.x..=at.x + name_width, row.y_range());
    parts::say(ui, "item", name, Role::Heading, &item.name);
    if is_cut_off {
        state.hover.explain_on(ui, name, || facts.named(item));
    }

    let mut left = name.right() + GAP;
    for (n, flag) in item.flags.iter().enumerate() {
        let place = parts::flag(painter, pos2(left, y + 1.5), &flag.name(), false);
        left = place.right() + 6.0;
        let words = format!("Signal: {}", flag.name());
        let details = || facts.about(item, Some(flag));
        parts::explained(ui, ("flag", n), place, &words, &mut state.hover, details);
    }
    if has_number {
        let at = pos2(name.right() + flags_width + GAP, y + 3.0);
        let muted = look::TEXT_MUTED;
        let place = parts::text(painter, at, Align::Min, look::CONTROL, muted, &number);
        parts::say(ui, "number", place, Role::Label, &number);
    }

    if watch_button.show(ui, pos2(watch_left, row.top())).clicked() {
        state.asks.push(Ask::Order(watch));
    }
    let hide_button = hide_button.show(ui, pos2(hide_left, row.top()));
    if hide_button.clicked() {
        state.asks.push(Ask::Order(hide));
    }
    state
        .hover
        .explain_control(ui, &hide_button, || facts.hide(item));
    chart::views(ui, row.right_top(), facts, state);
}

/// A number with its name over it, and one more fact under it
struct Figure {
    label: String,
    /// What isn't known is a dash.
    value: Option<String>,
    color: Color32,
    note: Note,
    details: Details,
}

enum Note {
    Words(String),
    /// How far the price now is from it, in percent
    PriceNow(i64),
}

fn figures(ui: &Ui, rect: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let (is_small, numbers) = (state.is_small, &item.numbers);
    let (price, fair) = (price(item, facts, is_small), fair(item, facts, is_small));
    let (normal, listed) = (normal(item, facts), listed(item, facts));
    let figures = match &item.now {
        _ if item.flags.contains(&Flag::NoneListed) => {
            [price, fair, normal, last_listed(item, facts), listed]
        }
        Some(now) if item.flags.contains(&Flag::Doubted) => {
            let scan = newest_scan(item, now.time, facts, is_small);
            [price, scan, fair, normal, listed]
        }
        _ if numbers.days < 2 => [price, fair, normal, days_of_prices(item, facts), listed],
        _ => [price, fair, normal, moved(item, facts, is_small), listed],
    };
    let line = Rangef::new(inner.top() + 11.0, inner.top() + 77.0);
    let cells = parts::columns(ui.painter(), inner, figures.len(), line);
    for (n, (figure, cell)) in figures.iter().zip(cells).enumerate() {
        show_figure(ui, cell, n, figure, state);
    }
}

fn show_figure(ui: &Ui, cell: Rect, n: usize, figure: &Figure, state: &mut State) {
    let painter = ui.painter();
    let side = if state.is_small { 14.0 } else { 18.0 };
    let left = cell.left() + side;
    let at = |y: f32| pos2(left, cell.top() + 11.0 + y);
    let (small, muted, soft) = (look::SMALL, look::TEXT_MUTED, look::TEXT_SOFT);
    parts::text(painter, at(9.5), Align::Min, small, muted, &figure.label);
    let (value, color) = match &figure.value {
        Some(value) => (&**value, figure.color),
        None => ("\u{2013}", muted),
    };
    parts::text(painter, at(33.0), Align::Min, look::FIGURE, color, value);
    let note = match &figure.note {
        Note::Words(words) => {
            let width = cell.right() - side - left;
            parts::text_within(painter, at(56.5), width, small, soft, words);
            words.clone()
        }
        Note::PriceNow(percent) => {
            let (bold, shade) = (look::SMALL_BOLD, strong_shade(*percent));
            let percent = change(*percent);
            let pieces = [(small, soft, "Price now "), (bold, shade, &*percent)];
            parts::pieces(painter, at(56.5), &pieces);
            format!("Price now {percent}")
        }
    };
    let mut words = format!("{}: {value}", figure.label);
    if !note.is_empty() {
        words = format!("{words}. {note}");
    }
    let (hover, details) = (&mut state.hover, || figure.details.clone());
    parts::explained(ui, ("figure", n), cell, &words, hover, details);
}

/// The price now, or the last one if nobody is selling the item
fn price(item: &Item, facts: &Facts, is_small: bool) -> Figure {
    let now = item.numbers.price_now();
    let (label, color, note) = match item.last() {
        Some(last) if now.is_some() => {
            let when = sources::when(last, facts, is_small);
            let note = format!("{}, {when}", last.source.name());
            ("Price now", look::GOLD_VALUE, note)
        }
        Some(last) => ("Last price", look::TEXT_SOFT, last_day(last, facts)),
        None => ("Price now", look::GOLD_VALUE, "No price yet".into()),
    };
    Figure {
        label: label.into(),
        value: now.or(item.numbers.price).map(money),
        color,
        note: Note::Words(note),
        details: facts.price(item),
    }
}

/// Such as "On 27 December"
fn last_day(last: &Saved, facts: &Facts) -> String {
    let date = facts.date(last.dated());
    if date == "Today" {
        date
    } else {
        format!("On {date}")
    }
}

fn fair(item: &Item, facts: &Facts, is_small: bool) -> Figure {
    let numbers = &item.numbers;
    let note = match (numbers.fair, numbers.against_fair(), &item.daily[..]) {
        (Some(_), Some(percent), _) => Note::PriceNow(percent),
        (Some(_), None, _) => {
            let day = item.last().map(|last| last_day(last, facts));
            Note::Words(day.unwrap_or_default())
        }
        // The one before is too old to go by
        (None, _, [.., before, _]) => {
            let date = facts.date_within(before.dated(), is_small);
            Note::Words(format!("Price before: {date}"))
        }
        (None, ..) => Note::Words("Needs 2 days".into()),
    };
    Figure {
        label: "Fair price".into(),
        value: numbers.fair.map(money),
        color: look::TEXT_STRONG,
        note,
        details: facts.fair(item),
    }
}

fn normal(item: &Item, facts: &Facts) -> Figure {
    let numbers = &item.numbers;
    let days = last_days(&item.daily, MONTH).len() as i64;
    let note = match (numbers.normal, numbers.price_now()) {
        (None, _) => Note::Words("Needs 2 days".into()),
        (Some(_), Some(_)) => Note::PriceNow(numbers.against_normal().unwrap_or_default()),
        (Some(_), None) => Note::Words(format!("Middle of {}", number_of(days, "day"))),
    };
    Figure {
        label: "Normal price".into(),
        value: numbers.normal.map(money),
        color: look::TEXT_STRONG,
        note,
        details: facts.normal_price(item),
    }
}

/// How far the price moved over the days that the user sees, and since when
fn moved(item: &Item, facts: &Facts, is_small: bool) -> Figure {
    let on = |price: &Saved| match &*facts.date_within(price.dated(), is_small) {
        "Today" => "today".into(),
        date => format!("on {date}"),
    };
    let note = match (facts.then(item), facts.first_shown(item)) {
        (Some(then), _) => format!("From {} {}", money(then.price), on(then)),
        (None, Some(first)) => format!("First price {}", on(first)),
        (None, None) => String::new(),
    };
    Figure {
        label: format!("{}-day change", facts.days()),
        value: facts.change_of(item).map(change),
        color: look::TEXT_STRONG,
        note: Note::Words(note),
        details: facts.change(item),
    }
}

/// In place of the change, for an item that nobody is selling
fn last_listed(item: &Item, facts: &Facts) -> Figure {
    let days = facts.last_listed(item).map(|days| match days {
        0 => "Today".into(),
        days => format!("{} ago", number_of(days, "day")),
    });
    let source = item
        .last()
        .map_or("No price yet", |last| last.source.name());
    Figure {
        label: "Last listed".into(),
        value: days,
        color: look::TEXT_STRONG,
        note: Note::Words(source.into()),
        details: facts.flag(item),
    }
}

/// In place of the change, for an item whose newest price the addon doubts
fn newest_scan(item: &Item, time: i64, facts: &Facts, is_small: bool) -> Figure {
    let date = facts.date_within(time, is_small);
    Figure {
        label: "Newest scan".into(),
        value: Some(facts.clock.time(time)),
        color: look::TEXT_SOFT,
        note: Note::Words(format!("{date}, price not used")),
        details: facts.about(item, Some(&Flag::Doubted)),
    }
}

/// In place of the change, while there's nothing to compare the first price with
fn days_of_prices(item: &Item, facts: &Facts) -> Figure {
    Figure {
        label: "Days of prices".into(),
        value: Some(item.numbers.days.to_string()),
        color: look::TEXT_STRONG,
        note: Note::Words(format!("Signals need {WEEK}")),
        details: facts.flag(item),
    }
}

fn listed(item: &Item, facts: &Facts) -> Figure {
    let numbers = &item.numbers;
    let note = match (numbers.listed, numbers.usual) {
        (Some(_), _) if numbers.days == 1 => "First scan".into(),
        (_, Some(usual)) if numbers.days > 1 => format!("Usually about {}", about(usual)),
        _ => String::new(),
    };
    Figure {
        label: "Listed".into(),
        value: numbers.listed.map(count),
        color: look::TEXT_STRONG,
        note: Note::Words(note),
        details: facts.listed(item),
    }
}
