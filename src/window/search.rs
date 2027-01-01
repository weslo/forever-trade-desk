//! The fields that look for items: the search in the top bar, which opens one, and the field on the Settings page that
//! puts one on the watchlist. Each has a menu under it with the items that fit what the user types.

use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Area, Context, CursorIcon, Id, InputState, Key, LayerId, Modifiers, Order as Layer,
    Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};

use super::facts::{self, Facts};
use super::fields::{self, Field};
use super::look;
use super::menu::{EDGE, ROW_HEIGHT};
use super::parts::{self, Hover};
use super::table;
use super::{Ask, State, page};
use crate::dashboard::Item;
use crate::desk::{Finder, Found, Order, View};
use crate::search::MOST;
use crate::words::money;

/// How wide the search is, and how narrow it gets if there's no room for that
pub const WIDTH: f32 = 248.0;
pub const LEAST_WIDTH: f32 = 170.0;

/// How wide its menu is at most. With a price and an ID, there's room for nearly every name then. It's narrower if the
/// field is too far right for that, because both start at the same place.
const WIDEST: f32 = 450.0;
const NARROWEST: f32 = 380.0;
/// How far the text in a menu is from its border
const SIDE: f32 = 12.0;
/// From a field to its menu. The ring around the field needs more room than other menus have.
const GAP: f32 = 6.0;

/// More than any item's name needs
const MOST_LETTERS: usize = 100;

const SEARCH: &str = "Find an item by name or ID";
const ADD: &str = "Add an item by name or ID";
const ALREADY: &str = "Already on your watchlist";

/// One of the fields, and its menu
#[derive(Default)]
pub struct Search {
    by: Finder,
    /// What's in the field
    text: String,
    /// The item that the user moved to. Without one, they're on the first.
    on: Option<u32>,
    /// If the user pressed Enter. What they typed just before that may not be looked for yet.
    is_picked: bool,
    /// What had the keyboard before Ctrl+F. It goes back there.
    from: Option<Id>,
    /// Where the field is. It's nothing while that's out of sight.
    place: Option<Rect>,
    /// Where the menu was when the window was last drawn
    menu: Option<Rect>,
}

/// What egui knows a field by
pub fn id(by: Finder) -> Id {
    match by {
        Finder::Search => Id::unique("search"),
        Finder::Watchlist => Id::unique("add to the watchlist"),
    }
}

impl Search {
    pub fn by(by: Finder) -> Self {
        Self {
            by,
            ..Self::default()
        }
    }

    /// If the pointer is on the menu. It's nothing while that's closed.
    pub fn is_on_menu(&self, ctx: &Context) -> Option<bool> {
        let menu = self.menu?;
        let pointer = ctx.input(|input| input.pointer.interact_pos());
        Some(pointer.is_some_and(|pointer| menu.contains(pointer)))
    }

    /// If what the user types goes into the field
    fn has_keyboard(&self, ctx: &Context) -> bool {
        parts::is_focused(ctx, id(self.by))
    }

    /// If there's a menu with what was found
    fn is_open(&self, ctx: &Context) -> bool {
        self.has_keyboard(ctx) && !self.text.trim().is_empty()
    }

    /// What was found for this field
    fn found<'a>(&self, view: &'a View) -> Option<&'a Found> {
        view.found.as_ref().filter(|found| found.by == self.by)
    }

    /// The row of the item that the user moved to
    fn moved_to(&self, found: &Found) -> Option<usize> {
        let is_on = |item: &Item| Some(item.id) == self.on;
        found.items.iter().position(is_on)
    }

    /// The row that the user is on
    fn row(&self, found: &Found) -> usize {
        self.moved_to(found).unwrap_or_default()
    }

    /// Empties the field.
    fn clear(&mut self, ctx: &Context, asks: &mut Vec<Ask>) {
        TextEditState::default().store(ctx, id(self.by));
        if !self.text.is_empty() {
            asks.push(Ask::Order(Order::Find(self.by, String::new())));
        }
        *self = Self {
            menu: self.menu,
            ..Self::by(self.by)
        };
    }

    /// Shows the field. While it has the keyboard, it gets the keys for its menu too. It says if the user is done with
    /// it, which is what Esc means.
    fn field(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        field: &Field,
        view: &View,
        asks: &mut Vec<Ask>,
    ) -> (Response, bool) {
        let found = self.found(view);
        let (mut is_done, mut is_entered) = (false, false);
        if self.has_keyboard(ui.ctx()) {
            let count =
                |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key));
            let steps = (count(Key::ArrowDown), count(Key::ArrowUp));
            is_entered = count(Key::Enter) > 0;
            // In an empty field on a page, Esc is for the page
            let is_for_field = self.by == Finder::Search || !self.text.is_empty();
            is_done = is_for_field && count(Key::Escape) > 0;
            if let (Some(found), (down, up)) = (found, steps)
                && down + up > 0
            {
                let rows = found.items.len();
                let row = self.row(found) + down + up * rows.saturating_sub(1);
                self.on = row.checked_rem(rows).map(|row| found.items[row].id);
            }
        }
        if is_done {
            self.clear(ui.ctx(), asks);
        }

        let is_in_menu = self.is_on_menu(ui.ctx()) == Some(true);
        let control = field.show(ui, rect, &mut self.text, is_in_menu);
        if control.changed() {
            (self.on, self.is_picked) = (None, false);
            // A screen reader can write there from anywhere
            control.request_focus();
        }
        // The other field may have looked for something else since
        let is_back = control.gained_focus() && !self.text.is_empty() && found.is_none();
        if control.changed() || is_back {
            let order = Order::Find(self.by, self.text.clone());
            asks.push(Ask::Order(order));
        }
        self.is_picked |= is_entered;
        if !self.has_keyboard(ui.ctx()) {
            (self.from, self.is_picked) = (None, false);
        }
        // The one in the top bar is always there, whatever size the window has
        let is_there = self.by == Finder::Search || ui.is_rect_visible(rect);
        self.place = is_there.then_some(rect);
        (control, is_done)
    }

    /// Where the menu goes, for how high it is: under the field, or above it if there's no room for a whole one. So it
    /// doesn't change sides while the user types.
    fn menu_place(&self, window: Rect) -> Option<impl Fn(f32) -> Rect + use<>> {
        let field = self.place?;
        let (left, width) = match self.by {
            Finder::Search => {
                let right = window.right() - 8.0;
                let width = (right - field.left()).clamp(NARROWEST, WIDEST);
                (field.left().min(right - width).max(8.0), width)
            }
            Finder::Watchlist => (field.left(), field.width()),
        };
        let (above, below) = (field.top() - window.top(), window.bottom() - field.bottom());
        let whole = GAP + 2.0 * EDGE + MOST as f32 * ROW_HEIGHT + 8.0;
        let is_above = below < whole && below < above;
        Some(move |height: f32| {
            let top = if is_above {
                field.top() - GAP - height
            } else {
                field.bottom() + GAP
            };
            Rect::from_min_size(pos2(left, top), vec2(width, height))
        })
    }
}

/// Shows the search in the top bar.
pub fn field(ui: &mut Ui, rect: Rect, view: &View, state: &mut State) {
    let find = |input: &mut InputState| input.consume_key(Modifiers::COMMAND, Key::F);
    if state.menu.is_none() && ui.input_mut(find) {
        start(ui.ctx(), &mut state.search);
    }
    let field = Field {
        id: id(Finder::Search),
        name: SEARCH,
        hint: SEARCH,
        style: look::FRAME_CONTROL,
        color: look::TEXT,
        sides: [32.0, 10.0],
        end: Align::Min,
        most_letters: MOST_LETTERS,
    };
    let search = &mut state.search;
    let from = search.from;
    let (control, is_done) = search.field(ui, rect, &field, view, &mut state.asks);
    if is_done {
        ui.memory_mut(|memory| {
            memory.surrender_focus(field.id);
            from.iter().for_each(|from| memory.request_focus(*from));
        });
    }
    parts::glass(ui.painter(), pos2(rect.left() + 17.5, rect.center().y));
    ui.ctx()
        .accesskit_node_builder(field.id, |node| node.set_role(Role::SearchInput));
    // Its menu is in the same place
    if !state.search.is_open(ui.ctx()) {
        let details = || facts::search(ui.ctx().os().is_mac());
        state.hover.explain_control(ui, &control, details);
    }
}

/// Shows the field that puts an item on the watchlist. Esc empties it, and the keyboard stays there.
pub fn add_field(ui: &mut Ui, rect: Rect, view: &View, state: &mut State) {
    let field = Field {
        id: id(Finder::Watchlist),
        name: ADD,
        hint: ADD,
        style: look::BODY,
        color: look::TEXT,
        sides: [11.0, 11.0],
        end: Align::Min,
        most_letters: MOST_LETTERS,
    };
    let add = &mut state.settings.add;
    add.field(ui, rect, &field, view, &mut state.asks);
}

/// Goes to the search, and selects what's there. Typing starts again then.
fn start(ctx: &Context, search: &mut Search) {
    let id = id(Finder::Search);
    fields::select_all(ctx, id, &search.text);
    let from = ctx.memory(|memory| memory.focused());
    if from != Some(id) {
        search.from = from;
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
}

/// Shows the menu of a field, while the user is in it and typed something.
pub fn show(ctx: &Context, by: Finder, view: &View, facts: Option<&Facts>, state: &mut State) {
    let search = match by {
        Finder::Search => &mut state.search,
        Finder::Watchlist => &mut state.settings.add,
    };
    search.menu = None;
    let is_open = search.is_open(ctx);
    let found = search.found(view).filter(|_| is_open);
    let (Some(found), Some(place)) = (found, search.menu_place(ctx.content_rect())) else {
        return;
    };
    // An item that the user moved to is the right one. The first one may still change.
    let is_ready = search.moved_to(found).is_some() || search.text == found.text;
    let is_picked = is_ready && std::mem::take(&mut search.is_picked);
    let mut picked = is_picked.then(|| search.row(found));

    let nothing = found.items.is_empty().then(|| {
        let words = format!(
            "No item called “{}”.\nCheck the spelling, or use its ID.",
            found.text.trim()
        );
        let painter = ctx.layer_painter(LayerId::background());
        let width = place(0.0).width() - 2.0 * (2.0 + SIDE);
        let (style, soft) = (look::BODY, look::TEXT_SOFT);
        let text = parts::paragraph(&painter, width, style, soft, &words);
        (text, words)
    });
    let rows = found.items.len() as f32 * ROW_HEIGHT;
    let inside = match &nothing {
        Some((text, _)) => 7.0 + text.size().y + 5.0,
        None if by == Finder::Search => rows + ROW_HEIGHT,
        None => rows,
    };
    let menu = place(inside + 2.0 * EDGE);
    search.menu = Some(menu);
    let area = Area::new(Id::unique("search menu")).order(Layer::Foreground);
    let area = area.fixed_pos(menu.min).constrain(false).fade_in(false);
    area.show(ctx, |ui| {
        // Nothing under it gets the pointer
        ui.allocate_rect(menu, Sense::CLICK);
        parts::on_top(ui.painter(), menu);
        let inside = menu.shrink2(vec2(2.0, EDGE));
        if let Some((text, words)) = nothing {
            let at = inside.min + vec2(SIDE, 7.0);
            let place = Rect::from_min_size(at, text.size());
            parts::lines(ui.painter(), at, look::BODY, text);
            let words = words.replace('\n', " ");
            return parts::say(ui, "found", place, Role::Status, &words);
        }
        let mut list = Rows {
            by,
            facts,
            hover: &mut state.hover,
            asks: &mut state.asks,
        };
        for (n, item) in found.items.iter().enumerate() {
            let top = inside.top() + n as f32 * ROW_HEIGHT;
            let row = Rect::from_x_y_ranges(inside.x_range(), top..=top + ROW_HEIGHT);
            if list.hover.is_on(ui, row) {
                search.on = Some(item.id);
            }
            if list.show(ui, row, search.row(found) == n, item) {
                picked = Some(n);
            }
        }
        // What's under the rows is for a screen reader too: it says which one the user is on
        let below = inside.with_min_y(inside.top() + rows);
        if by == Finder::Search {
            note(ui, below);
        }
        let on = search.row(found);
        let count = found.items.len();
        let words = format!("{}. {} of {count}", list.name(&found.items[on]), on + 1);
        parts::say(ui, "found", below, Role::Status, &words);
    });

    let Some(item) = picked.and_then(|n| found.items.get(n)) else {
        return;
    };
    match by {
        Finder::Search => {
            // On an item's page, what had the keyboard is gone when that page is
            let from = search.from.filter(|_| state.page.is_none());
            page::open(ctx, item.id, from, state);
            // Only now, because the search is what loaded the item
            state.search.clear(ctx, &mut state.asks);
            ctx.memory_mut(|memory| memory.surrender_focus(id(by)));
        }
        Finder::Watchlist => {
            if !item.is_watched {
                state.asks.push(Ask::Order(Order::Watch(item.id)));
            }
            state.settings.add.clear(ctx, &mut state.asks);
        }
    }
}

/// The last line of the search's menu says what the keys and the star do.
fn note(ui: &Ui, place: Rect) {
    let painter = ui.painter();
    parts::line(painter, place.x_range(), place.top(), look::LINE);
    let (at, muted) = (place.min + vec2(SIDE, 17.5), look::TEXT_MUTED);
    let words = "Enter opens it. The star watches it.";
    let text = parts::text(painter, at, Align::Min, look::SMALL, muted, words);
    parts::say(ui, "keys", text, Role::Label, words);
}

/// What a screen reader calls an item
pub fn name(item: &Item) -> String {
    let price = match (item.numbers.price_now(), item.numbers.price) {
        (Some(price), _) => format!("Price now: {}", money(price)),
        (None, Some(last)) => format!("Last price: {}", money(last)),
        (None, None) => "No price yet".into(),
    };
    match number(item) {
        Some(number) => format!("{}. Item {number}. {price}", item.name),
        None => format!("{}. {price}", item.name),
    }
}

/// An item without a name is called by its number already
fn number(item: &Item) -> Option<String> {
    let has_name = item.name != format!("Item {}", item.id);
    has_name.then(|| item.id.to_string())
}

/// What the rows of a menu need
struct Rows<'a> {
    by: Finder,
    facts: Option<&'a Facts<'a>>,
    hover: &'a mut Hover,
    asks: &'a mut Vec<Ask>,
}

impl Rows<'_> {
    /// What a screen reader calls a row
    fn name(&self, item: &Item) -> String {
        let name = name(item);
        if self.has_already(item) {
            format!("{name}. {ALREADY}")
        } else {
            name
        }
    }

    /// If there's nothing left to do for an item
    fn has_already(&self, item: &Item) -> bool {
        self.by == Finder::Watchlist && item.is_watched
    }

    /// Shows one of the items, and says if the user picked it.
    fn show(&mut self, ui: &Ui, row: Rect, is_on: bool, item: &Item) -> bool {
        let id = ui.scope_id().with(("found", item.id));
        // The keyboard stays in the field
        let control = ui.interact(row, id, Sense::CLICK);
        control.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, self.name(item)));
        let control = control.on_hover_cursor(CursorIcon::PointingHand);
        let painter = ui.painter();
        if is_on {
            painter.rect_filled(row, 0.0, look::BUTTON);
        }

        let y = row.center().y;
        let (small, muted) = (look::SMALL, look::TEXT_MUTED);
        let mut right = match self.by {
            Finder::Search => self.star(ui, row, id, item),
            Finder::Watchlist => row.right() - SIDE,
        };
        if self.has_already(item) {
            let at = pos2(right, y);
            let words = parts::text(painter, at, Align::Max, look::CONTROL, muted, ALREADY);
            right = words.left() - 10.0;
        } else if let Some((style, color, words)) = table::price(&item.numbers) {
            let price = parts::text(painter, pos2(right, y), Align::Max, style, color, &words);
            right = price.left() - 10.0;
            if let Some(facts) = self.facts {
                let place = price.intersect(row);
                self.hover.explain_on(ui, place, || facts.price(item));
            }
        }
        // The name gets what the rest leaves
        let number = number(item);
        let width = |number: &String| 10.0 + parts::width(painter, small, number);
        let number_width = number.as_ref().map_or(0.0, width);
        let at = pos2(row.left() + SIDE, y);
        let room = right - number_width - at.x;
        let (style, strong) = (look::ITEM, look::TEXT_STRONG);
        let is_cut_off = parts::text_within(painter, at, room, style, strong, &item.name);
        let name = parts::width(painter, style, &item.name).min(room);
        if is_cut_off {
            let name = Rect::from_x_y_ranges(at.x..=at.x + name, row.y_range());
            let details = || facts::named(&item.name, item.id);
            self.hover.explain_on(ui, name, details);
        }
        if let Some(number) = number {
            let at = pos2(at.x + name + 10.0, y);
            parts::text(painter, at, Align::Min, small, muted, &number);
        }
        parts::is_pressed(&control)
    }

    /// The star at the right, which only the search has. It says where the rest of the row ends.
    fn star(&mut self, ui: &Ui, row: Rect, id: Id, item: &Item) -> f32 {
        let middle = pos2(row.right() - SIDE - 7.5, row.center().y);
        // The space around the star belongs to it too
        let place = row.with_min_x(middle.x - 7.5 - 7.0);
        let (order, words) = if item.is_watched {
            (Order::StopWatching(item.id), "Stop watching")
        } else {
            (Order::Watch(item.id), "Watch")
        };
        let star = ui.interact(place, id.with("star"), Sense::CLICK);
        let words = format!("{words} {}", item.name);
        star.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
        let star = star.on_hover_cursor(CursorIcon::PointingHand);
        if parts::is_pressed(&star) {
            self.asks.push(Ask::Order(order));
        }
        let line = if item.is_watched || star.hovered() {
            look::GOLD_VALUE
        } else {
            look::OUTLINE
        };
        parts::star(ui.painter(), middle, item.is_watched, line);
        middle.x - 7.5 - 14.0
    }
}
