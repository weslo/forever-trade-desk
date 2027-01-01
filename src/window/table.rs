//! The table: the watchlist and the busiest items, with their numbers. It can be sorted by most of its columns.

use std::cmp::Ordering;

use eframe::egui::{
    Align, Color32, CursorIcon, Id, Key, Modifiers, Painter, Pos2, Rangef, Rect, Response, Role,
    ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2,
};

use super::facts::{Facts, shade};
use super::look::{self, Type};
use super::menu::Menu;
use super::parts::{self, Button};
use super::{Ask, State, page, signal_list};
use crate::dashboard::Item;
use crate::desk::{Gone, Order, View};
use crate::signals::{Flag, Numbers, WEEK};
use crate::words::{change, count, money};

const ROW_HEIGHT: f32 = 32.0;
/// A row with a button, for an item that was just taken out of the table
const GONE_HEIGHT: f32 = 42.0;

/// How far the text is from the sides of the panel, and of its own column
const SIDE: f32 = 18.0;
const SPACE: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Star,
    Name,
    Signal,
    Price,
    Fair,
    AgainstFair,
    Chart,
    Change,
    Listed,
}

/// The columns, with how much of the width each has, in percent. The second one is for the smallest window.
const COLUMNS: [(Column, f32, f32); 9] = [
    (Column::Star, 3.6, 4.6),
    (Column::Name, 18.4, 21.2),
    (Column::Signal, 9.0, 11.0),
    (Column::Price, 9.5, 10.5),
    (Column::Fair, 9.0, 9.5),
    (Column::AgainstFair, 17.0, 14.0),
    (Column::Chart, 13.5, 11.4),
    (Column::Change, 10.5, 8.8),
    (Column::Listed, 9.5, 9.0),
];

impl Column {
    /// What it's called above the column, and after "by" when the table is sorted by it. It's nothing for the ones that
    /// can't be sorted by.
    fn names(self, days: i64, is_small: bool) -> (String, Option<&'static str>) {
        match self {
            Self::Star => (String::new(), None),
            Self::Name => ("Item".into(), Some("name")),
            Self::Signal => ("Signal".into(), Some("signal")),
            Self::Price => ("Price".into(), Some("price")),
            Self::Fair => ("Fair price".into(), Some("fair price")),
            Self::AgainstFair => ("Compared to fair".into(), Some("compared to fair")),
            Self::Chart => (format!("Last {days} days"), None),
            Self::Change if is_small => ("Change".into(), Some("change")),
            Self::Change => (format!("{days}-day change"), Some("change")),
            Self::Listed => ("Listed".into(), Some("listed")),
        }
    }

    fn is_left(self) -> bool {
        matches!(self, Self::Name | Self::Signal)
    }
}

/// What the table is sorted by, if it isn't the busiest first
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sort {
    column: Column,
    is_upwards: bool,
}

impl Sort {
    /// What a click on a column does: it sorts by it, then the other way round, and then not at all.
    fn after_click(sort: Option<Self>, column: Column) -> Option<Self> {
        // Names and signals start at the top, and numbers with the largest
        let first = Self {
            column,
            is_upwards: column.is_left(),
        };
        match sort.filter(|sort| sort.column == column) {
            None => Some(first),
            Some(sort) if sort == first => Some(Self {
                is_upwards: !first.is_upwards,
                ..first
            }),
            Some(_) => None,
        }
    }

    fn compare(self, facts: &Facts, a: &Item, b: &Item) -> Ordering {
        let order = if self.column == Column::Name {
            a.name.to_lowercase().cmp(&b.name.to_lowercase())
        } else {
            match (self.number(facts, a), self.number(facts, b)) {
                (Some(a), Some(b)) => a.cmp(&b),
                // What has nothing to sort by goes last, whichever way the others go
                (Some(_), None) => return Ordering::Less,
                (None, Some(_)) => return Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        };
        if self.is_upwards {
            order
        } else {
            order.reverse()
        }
    }

    fn number(self, facts: &Facts, item: &Item) -> Option<(Option<Flag>, i64)> {
        let numbers = &item.numbers;
        let number = match self.column {
            Column::Signal => return Some((Some(*item.flags.first()?), 0)),
            Column::Price => numbers.price_now(),
            Column::Fair => numbers.fair,
            Column::AgainstFair => numbers.against_fair(),
            Column::Change => facts.change_of(item),
            Column::Listed => numbers.listed.map(i64::from),
            Column::Star | Column::Name | Column::Chart => None,
        };
        Some((None, number?))
    }
}

enum Row<'a> {
    Heading(&'static str),
    /// What to do when there's nothing to show
    Hint(&'static str),
    Item(&'a Item),
    /// One that the user just took out of the table
    Gone(&'a Gone),
}

impl Row<'_> {
    fn height(&self) -> f32 {
        if matches!(self, Self::Gone(_)) {
            GONE_HEIGHT
        } else {
            ROW_HEIGHT
        }
    }
}

pub fn show(ui: &mut Ui, rect: Rect, view: &View, facts: &Facts, state: &mut State) {
    let table = Table::new(ui, rect, facts, state);
    table.head(ui, state);
    let rows = rows(view, facts, state.sort);
    let body = table.inner.with_min_y(table.inner.top() + 70.0);
    let mut ui = parts::part_of(ui, "table", body);
    let scroll = ScrollArea::vertical().auto_shrink(false);
    scroll.show(&mut ui, |ui| {
        let mut group: Option<Rect> = None;
        for row in rows {
            let (_, rect) = ui.allocate_space(vec2(body.width(), row.height()));
            if let Row::Item(item) = row {
                table.item(ui, rect, item, state);
                group = Some(group.map_or(rect, |group| group.union(rect)));
                continue;
            }
            if let Some(group) = group.take() {
                table.later(ui, group);
            }
            match row {
                Row::Heading(words) => heading(ui, rect, words),
                Row::Gone(gone) => table.gone(ui, rect, gone, state),
                Row::Hint(words) => hint(ui, rect, words),
                Row::Item(_) => {}
            }
        }
        if let Some(group) = group {
            table.later(ui, group);
        }
    });
}

/// The watchlist comes first.
fn rows<'a>(view: &'a View, facts: &Facts<'a>, sort: Option<Sort>) -> Vec<Row<'a>> {
    let items = facts.dashboard.items.iter().map(|item| (item, None));
    let mut items: Vec<_> = items.collect();
    if let Some(gone) = &view.gone {
        // It keeps its place until something else is done
        items.insert(gone.place.min(items.len()), (&gone.item, Some(gone)));
    }
    if let Some(sort) = sort {
        items.sort_by(|a, b| sort.compare(facts, a.0, b.0));
    }
    let (watched, busy): (Vec<_>, Vec<_>) =
        items.into_iter().partition(|(item, _)| item.is_watched);
    let row = |(item, gone): (&'a Item, Option<&'a Gone>)| gone.map_or(Row::Item(item), Row::Gone);
    let mut rows = vec![];
    if !watched.is_empty() || facts.dashboard.days > 1 {
        rows.push(Row::Heading("Watchlist"));
        if watched.is_empty() {
            rows.push(Row::Hint("Star an item to add it here."));
        }
        rows.extend(watched.into_iter().map(row));
        rows.push(Row::Heading("Busiest items"));
    }
    if busy.is_empty() {
        // The scans so far had none of them
        rows.push(Row::Hint(
            "Open the auction house in the game and let it scan. Then type /reload, or log out.",
        ));
    }
    rows.extend(busy.into_iter().map(row));
    rows
}

fn heading(ui: &Ui, rect: Rect, words: &str) {
    let (painter, bottom) = (ui.painter(), rect.bottom() - 1.0);
    let at = pos2(rect.left() + SIDE, f32::midpoint(rect.top(), bottom));
    let (style, soft) = (look::SMALL_BOLD, look::TEXT_SOFT);
    parts::text(painter, at, Align::Min, style, soft, words);
    parts::line(painter, rect.x_range(), bottom, look::LINE);
    parts::say(ui, words, rect, Role::Heading, words);
}

fn hint(ui: &Ui, rect: Rect, words: &str) {
    let (painter, bottom) = (ui.painter(), rect.bottom() - 1.0);
    let at = pos2(rect.left() + SIDE, f32::midpoint(rect.top(), bottom));
    let soft = look::TEXT_SOFT;
    parts::text(painter, at, Align::Min, look::BODY, soft, words);
    parts::line(painter, rect.x_range(), bottom, look::ROW_LINE);
    parts::say(ui, words, rect, Role::Label, words);
}

fn undo(item: &Item) -> Button<'static> {
    Button::new("Undo").about(item.id)
}

fn star_id(ui: &Ui, item: &Item) -> Id {
    ui.scope_id().with(("star", item.id))
}

fn name_id(ui: &Ui, item: &Item) -> Id {
    ui.scope_id().with(("name", item.id))
}

/// What the table needs for painting a row
struct Table<'a> {
    facts: &'a Facts<'a>,
    /// The space inside the panel
    inner: Rect,
    /// Where each column is
    columns: [(Column, Rangef); 9],
    is_small: bool,
    /// What had the keyboard when this started
    focus: Option<Id>,
}

impl<'a> Table<'a> {
    fn new(ui: &Ui, rect: Rect, facts: &'a Facts<'a>, state: &State) -> Self {
        let inner = parts::panel(ui.painter(), rect);
        let mut part = 0.0;
        let columns = COLUMNS.map(|(column, wide, small)| {
            let left = part;
            part += if state.is_small { small } else { wide };
            let x = |part: f32| (inner.left() + inner.width() * part / 100.0).round();
            (column, Rangef::new(x(left), x(part)))
        });
        Self {
            facts,
            inner,
            columns,
            is_small: state.is_small,
            focus: ui.memory(|memory| memory.focused()),
        }
    }

    fn column(&self, column: Column) -> Rangef {
        let place = self.columns.iter().find(|(other, _)| *other == column);
        place.map_or(Rangef::NOTHING, |(_, place)| *place)
    }

    /// The names of the columns. A click on one sorts the table by it.
    fn head(&self, ui: &Ui, state: &mut State) {
        let (inner, painter) = (self.inner, ui.painter());
        let dashboard = self.facts.dashboard;
        let key_items = dashboard.key_items().count();
        let sorted_by = state.sort.and_then(|sort| sort.column.names(0, false).1);
        let order = sorted_by.map_or("busiest first".into(), |name| format!("by {name}"));
        let note = if key_items == 0 {
            String::new()
        } else if dashboard.days < WEEK {
            format!("Built-in list of {key_items}, until day {WEEK}")
        } else {
            format!("{key_items} busiest, {order}")
        };
        let top = inner.top() + 12.0;
        parts::panel_head(ui, inner, top, SIDE, "Key commodities", &note);

        let top = inner.top() + 38.0;
        parts::line(painter, inner.x_range(), top + 31.0, look::LINE);
        let y = top + 15.5;
        for (column, x) in self.columns {
            let (name, order) = column.names(self.facts.days(), self.is_small);
            let width = parts::width(painter, look::HEAD, &name);
            let (left, right) = if column.is_left() {
                (x.min + SPACE, x.min + SPACE + width)
            } else {
                let right = x.max - self.space_after(column);
                (right - width, right)
            };
            let Some(order) = order else {
                let muted = look::TEXT_MUTED;
                let at = pos2(right, y);
                parts::text(painter, at, Align::Max, look::HEAD, muted, &name);
                continue;
            };
            // There's an arrow beside the name, and a little space around both
            let arrow = if column.is_left() {
                right + 10.5
            } else {
                left - 10.5
            };
            let x = left.min(arrow - 4.5) - 4.0..=right.max(arrow + 4.5) + 4.0;
            let button = Rect::from_x_y_ranges(x, top..=top + 31.0);
            let id = ui.scope_id().with(("sort by", order));
            let sort = state.sort.filter(|sort| sort.column == column);
            let way = sort.map_or("", |sort| match sort.is_upwards {
                true => ", sorted upwards",
                false => ", sorted downwards",
            });
            let control = parts::control(ui, id, button, Role::Button, &format!("{name}{way}"));
            if parts::is_pressed(&control) {
                state.sort = Sort::after_click(state.sort, column);
            }
            let is_hovered = control.hovered();
            let color = match sort {
                Some(_) => look::GOLD_VALUE,
                None if is_hovered => look::TEXT_STRONG,
                None => look::TEXT_MUTED,
            };
            let at = pos2(left, y);
            parts::text(painter, at, Align::Min, look::HEAD, color, &name);
            if sort.is_some() || is_hovered {
                let is_upwards = sort.map_or(column.is_left(), |sort| sort.is_upwards);
                let color = sort.map_or(look::TEXT_MUTED, |_| look::GOLD_VALUE);
                parts::arrow(painter, pos2(arrow, y), is_upwards, color);
            }
            parts::focus_ring(ui, &control, true);
        }
    }

    /// How far a number is from the right side of its column
    fn space_after(&self, column: Column) -> f32 {
        if column == Column::Listed {
            SIDE
        } else {
            SPACE
        }
    }

    /// Says that an item left the table, and lets the user bring it back.
    fn gone(&self, ui: &Ui, rect: Rect, gone: &Gone, state: &mut State) {
        let (painter, item) = (ui.painter(), &gone.item);
        let bottom = rect.bottom() - 1.0;
        parts::line(painter, rect.x_range(), bottom, look::ROW_LINE);
        let at = pos2(rect.left() + SIDE, rect.center().y);
        let (strong, soft) = (look::TEXT_STRONG, look::TEXT_SOFT);
        let name = parts::text(painter, at, Align::Min, look::BODY_BOLD, strong, &item.name);
        let words = if gone.is_hidden {
            " is hidden"
        } else {
            " isn’t watched any more"
        };
        let at = pos2(name.right(), at.y);
        let end = parts::text(painter, at, Align::Min, look::BODY, soft, words).right();
        let place = Rect::from_x_y_ranges(rect.left() + SIDE..=end, rect.y_range());
        let sentence = format!("{}{words}", item.name);
        parts::say(ui, "gone", place, Role::Status, &sentence);

        let undo = undo(item);
        // The keyboard was on the item, so it goes on here
        let places = [
            star_id(ui, item),
            name_id(ui, item),
            signal_list::id(item.id),
        ];
        if places.map(Some).contains(&self.focus) {
            ui.memory_mut(|memory| memory.request_focus(undo.id(ui)));
        }
        let at = pos2(end + 14.0, at.y - parts::BUTTON_HEIGHT / 2.0);
        if parts::is_pressed(&undo.show(ui, at)) {
            state.asks.push(Ask::Order(Order::Undo));
        }
    }

    fn item(&self, ui: &Ui, rect: Rect, item: &Item, state: &mut State) {
        let id = ui.scope_id().with(("row", item.id));
        // The star and the name are on top of this
        let row = ui.interact(rect, id, Sense::CLICK);
        let row = row.on_hover_cursor(CursorIcon::PointingHand);
        let painter = ui.painter();
        if state.hover.is_on(ui, rect) {
            painter.rect_filled(rect, 0.0, look::FIELD);
            state.hover.item = Some(item.id);
        }
        let bottom = rect.bottom() - 1.0;
        parts::line(painter, rect.x_range(), bottom, look::ROW_LINE);
        let star = self.star(ui, rect, item, state);
        let name = self.name(ui, rect, item, state);
        if parts::is_pressed(&row) || parts::is_pressed(&name) {
            page::open_from(ui, item.id, &name, state);
        }
        if [row, star, name].iter().any(Response::secondary_clicked) {
            let at = ui.input(|input| input.pointer.interact_pos());
            state.menu = Some(Menu::for_item(item, at.unwrap_or(rect.center()), None));
        }

        let y = f32::midpoint(rect.top(), bottom);
        let facts = self.facts;
        let days = facts.dashboard.days;
        self.price(painter, y, item);
        let listed = item.numbers.listed.map(count);
        let is_many = item.flags.first() == Some(&Flag::ManyListed);
        let color = if is_many {
            look::TEXT_STRONG
        } else {
            look::TEXT_SOFT
        };
        self.number(painter, y, Column::Listed, color, listed);
        let cell = |column| Rect::from_x_y_ranges(self.column(column), rect.y_range());
        let hover = &mut state.hover;
        hover.explain_on(ui, cell(Column::Price), || facts.price(item));
        hover.explain_on(ui, cell(Column::Listed), || facts.listed(item));

        // The other columns start later
        if days >= WEEK {
            if let Some(flag) = item.flags.first() {
                let at = pos2(self.column(Column::Signal).min + SPACE, y + 1.0);
                parts::flag(painter, at, &flag.name(), false);
            }
            hover.explain_on(ui, cell(Column::Signal), || facts.flag(item));
        }
        if days < 2 {
            return;
        }
        let soft = look::TEXT_SOFT;
        let fair = item.numbers.fair.map(money);
        self.number(painter, y, Column::Fair, soft, fair);
        self.against_fair(painter, y, item);
        self.chart(painter, y + 1.0, item);
        let moved = facts.change_of(item).map(change);
        self.number(painter, y, Column::Change, soft, moved);
        hover.explain_on(ui, cell(Column::Fair), || facts.fair(item));
        hover.explain_on(ui, cell(Column::AgainstFair), || facts.against_fair(item));
        hover.explain_on(ui, cell(Column::Chart), || facts.against_normal(item));
        hover.explain_on(ui, cell(Column::Change), || facts.change(item));
    }

    fn star(&self, ui: &Ui, row: Rect, item: &Item, state: &mut State) -> Response {
        let place = Rect::from_min_size(row.min, vec2(42.0, 31.0));
        let id = star_id(ui, item);
        let (order, words) = if item.is_watched {
            (Order::StopWatching(item.id), "Stop watching")
        } else {
            (Order::Watch(item.id), "Watch")
        };
        let words = format!("{words} {}", item.name);
        let star = parts::control(ui, id, place, Role::Button, &words);
        if parts::is_pressed(&star) {
            state.asks.push(Ask::Order(order));
        }
        open_menu(ui, &star, item, state);
        let line = if item.is_watched || star.hovered() {
            look::GOLD_VALUE
        } else {
            look::OUTLINE
        };
        let middle = place.center() + vec2(4.5, 0.0);
        parts::star(ui.painter(), middle, item.is_watched, line);
        parts::focus_ring(ui, &star, true);
        star
    }

    /// The name opens the item's page. When it has the keyboard, it shows the whole row at once.
    fn name(&self, ui: &Ui, row: Rect, item: &Item, state: &mut State) -> Response {
        let x = self.column(Column::Name);
        let place = Rect::from_x_y_ranges(x, row.top()..=row.top() + 31.0);
        let id = name_id(ui, item);
        // The item is back, and so is the keyboard. Or it was on the item's signal, and there's none any more.
        let has_signal = item.flags.first().is_some_and(|flag| flag.is_signal());
        let was_on_signal = !has_signal && self.focus == Some(signal_list::id(item.id));
        if was_on_signal || self.focus == Some(undo(item).id(ui)) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let words = self.facts.row(item).words();
        let name = parts::control(ui, id, place, Role::Link, &words);
        open_menu(ui, &name, item, state);
        let at = pos2(x.min + SPACE, row.top() + 16.0);
        let width = x.span() - 2.0 * SPACE;
        let strong = look::TEXT_STRONG;
        let is_cut_off =
            parts::text_within(ui.painter(), at, width, look::ITEM, strong, &item.name);
        let is_on = is_cut_off && state.hover.is_on(ui, place);
        if is_on || state.hover.has_keyboard(ui, &name) {
            state.hover.explain(place, Align::Max, self.facts.row(item));
            state.hover.item = Some(item.id);
        }
        parts::focus_ring(ui, &name, true);
        name
    }

    fn price(&self, painter: &Painter, y: f32, item: &Item) {
        let at = pos2(self.column(Column::Price).max - SPACE, y);
        let is_gone = item.flags.first() == Some(&Flag::NoneListed);
        let price = if is_gone && self.facts.dashboard.days < WEEK {
            // There's no Signal column yet to say it
            let words = Flag::NoneListed.name().into();
            Some((look::BODY_BOLD, look::TEXT_MUTED, words))
        } else {
            price(&item.numbers)
        };
        if let Some((style, color, words)) = price {
            parts::text(painter, at, Align::Max, style, color, &words);
        }
    }

    fn number(
        &self,
        painter: &Painter,
        y: f32,
        column: Column,
        color: Color32,
        number: Option<String>,
    ) {
        let at = pos2(self.column(column).max - self.space_after(column), y);
        let number = number.unwrap_or_default();
        parts::text(painter, at, Align::Max, look::OTHER_PRICE, color, &number);
    }

    /// A bar from the middle, to the left if the price is below fair and to the right if it's above, and the number
    fn against_fair(&self, painter: &Painter, y: f32, item: &Item) {
        let (half, number_width) = if self.is_small {
            (26.0, 42.0)
        } else {
            (52.0, 46.0)
        };
        let right = self.column(Column::AgainstFair).max - SPACE;
        let middle = right - number_width - 12.0 - half;
        if let Some(percent) = item.numbers.against_fair() {
            let color = shade(percent);
            let (at, bold) = (pos2(right, y), look::NUMBER);
            let number = parts::text(painter, at, Align::Max, bold, color, &change(percent));
            // From 1,000%, there's no room left for the bar
            if number.width() > number_width + 8.0 {
                return;
            }
            // It's full at 50%
            let length = (percent as f32 / 50.0).clamp(-1.0, 1.0) * (half - 1.0);
            let x = Rangef::new(middle + length.min(0.0), middle + length.max(0.0));
            let bar = Rect::from_x_y_ranges(x, y - 4.0..=y + 4.0);
            painter.rect_filled(bar, 0.0, color);
        }
        let height = y - 6.0..=y + 6.0;
        parts::upright(painter, (middle - 0.5).round(), height, look::OUTLINE);
    }

    /// The item's price over the days that the user sees, with its normal price
    fn chart(&self, painter: &Painter, y: f32, item: &Item) {
        let Some(normal) = item.numbers.normal else {
            return;
        };
        let width = if self.is_small { 84.0 } else { 116.0 };
        let left = self.column(Column::Chart).max - SPACE - width + 2.0;
        let dashboard = self.facts.dashboard;
        let first = self.facts.first_day().max(dashboard.first_day);
        let days = first..=dashboard.today;
        let prices = days.filter_map(|day| Some((day, item.on(day)?.price as f32)));
        let prices: Vec<_> = prices.collect();
        let normal = normal as f32;
        let all = || prices.iter().map(|(_, price)| *price);
        let low = all().fold(normal * 0.88, f32::min);
        let high = all().fold(normal * 1.12, f32::max);
        let height = |price: f32| y + 9.0 - (price - low) / (high - low) * 18.0;
        let span = (dashboard.today - first).max(1) as f32;
        let place = |&(day, price): &(i64, f32)| {
            let part = (day - first) as f32 / span;
            pos2(left + part * (width - 7.0), height(price))
        };
        let line: Vec<Pos2> = prices.iter().map(place).collect();
        let x = left..=left + width - 7.0;
        parts::line(painter, x, height(normal) - 0.5, look::OUTLINE);
        let end = line.last().copied();
        painter.add(Shape::line(line, Stroke::new(1.4, look::TEXT_MUTED)));
        if let Some(end) = end {
            painter.circle_filled(end, 2.6, look::TEXT_STRONG);
        }
    }

    /// Says when the columns start that need more days of prices. `group` is where the items are.
    fn later(&self, ui: &Ui, group: Rect) {
        let days = self.facts.dashboard.days;
        let painter = ui.painter();
        let cover = |x: Rangef, end: Align, words: &str| {
            let y = group.top()..=group.bottom() - 1.0;
            let place = Rect::from_x_y_ranges(x, y.clone());
            painter.rect_filled(place, 0.0, look::PANEL);
            parts::upright(painter, x.min, y.clone(), look::ROW_LINE);
            parts::upright(painter, x.max - 1.0, y, look::ROW_LINE);
            let at = if end == Align::Min {
                x.min + 1.0 + SPACE
            } else {
                x.center()
            };
            let (at, muted) = (pos2(at, group.top() + 15.0), look::TEXT_MUTED);
            parts::text(painter, at, end, look::CONTROL, muted, words);
            let id = ("later", words, group.top() as i32);
            parts::say(ui, id, place, Role::Label, words);
        };
        if days < WEEK {
            let words = format!("From day {WEEK}");
            cover(self.column(Column::Signal), Align::Min, &words);
        }
        if days < 2 {
            let (first, last) = (self.column(Column::Fair), self.column(Column::Change));
            let x = Rangef::new(first.min, last.max);
            cover(x, Align::Center, "From day 2");
        }
    }
}

/// How a list shows what an item costs, or what it cost when somebody was still selling it
pub fn price(numbers: &Numbers) -> Option<(Type, Color32, String)> {
    let (last, muted) = (look::OTHER_PRICE, look::TEXT_MUTED);
    match numbers.price_now() {
        Some(price) => Some((look::NUMBER, look::GOLD_VALUE, money(price))),
        None => Some((last, muted, format!("Last {}", money(numbers.price?)))),
    }
}

/// Opens an item's menu if this has the keyboard, and the user pressed a key for that.
fn open_menu(ui: &Ui, control: &Response, item: &Item, state: &mut State) {
    let is_pressed = || {
        ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Menu)
                || input.consume_key(Modifiers::SHIFT, Key::F10)
        })
    };
    if control.has_focus() && is_pressed() {
        let at = control.rect.left_bottom() + vec2(SPACE, 0.0);
        state.menu = Some(Menu::for_item(item, at, Some(control)));
    }
}
