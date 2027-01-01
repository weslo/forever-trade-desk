//! The search in the top bar: a field, and a menu under it with the items that fit what the user types.

use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Align2, Area, Context, CursorIcon, EventFilter, Frame, Id, InputState, Key, Margin,
    Modifiers, Options, Order as Layer, Pos2, Rect, Role, Sense, SurrenderFocusOn, TextEdit, Ui,
    WidgetInfo, pos2, vec2,
};

use super::facts::{self, Facts};
use super::look;
use super::menu::{EDGE, ROW_HEIGHT};
use super::parts;
use super::table;
use super::{Ask, State, page};
use crate::dashboard::Item;
use crate::desk::{Finder, Found, Order, View};
use crate::words::money;

/// How wide the field is
pub const WIDTH: f32 = 248.0;

/// How wide the menu is at most. With a price and an ID, there's room for nearly every name then. It's narrower if the
/// field is too far right for that, because both start at the same place.
const WIDEST: f32 = 450.0;
const NARROWEST: f32 = 380.0;
/// How far the text in the menu is from its border
const SIDE: f32 = 12.0;
/// From the field to its menu. The ring around the field needs more room than other menus have.
const GAP: f32 = 6.0;

/// More than any item's name needs
const MOST_LETTERS: usize = 100;

const LABEL: &str = "Find an item by name or ID";

#[derive(Default)]
pub struct Search {
    /// What's in the field
    text: String,
    /// The item that the user moved to. Without one, they're on the first.
    on: Option<u32>,
    /// If the user pressed Enter. What they typed just before that may not be looked for yet.
    is_picked: bool,
    /// What had the keyboard before Ctrl+F. It goes back there.
    from: Option<Id>,
    /// Where the menu opens
    at: Pos2,
    /// Where the menu was when the window was last drawn
    menu: Option<Rect>,
}

fn id() -> Id {
    Id::unique("search")
}

impl Search {
    /// If the pointer is on the menu. It's nothing while that's closed.
    pub fn is_on_menu(&self, ctx: &Context) -> Option<bool> {
        let menu = self.menu?;
        let pointer = ctx.input(|input| input.pointer.interact_pos());
        Some(pointer.is_some_and(|pointer| menu.contains(pointer)))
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
}

/// If what the user types goes into the field
pub fn has_keyboard(ctx: &Context) -> bool {
    parts::is_focused(ctx, id())
}

/// Shows the field. While it has the keyboard, it gets the keys for its menu too.
pub fn field(ui: &mut Ui, rect: Rect, view: &View, state: &mut State) {
    let find = |input: &mut InputState| input.consume_key(Modifiers::COMMAND, Key::F);
    if state.menu.is_none() && ui.input_mut(find) {
        start(ui.ctx(), &mut state.search);
    }
    let mut is_entered = false;
    if has_keyboard(ui.ctx()) {
        let keys = [Key::Escape, Key::Enter, Key::ArrowDown, Key::ArrowUp];
        let count = |input: &mut InputState| {
            keys.map(|key| input.count_and_consume_key(Modifiers::NONE, key))
        };
        let [escape, enter, down, up] = ui.input_mut(count);
        let steps = down + up;
        if let Some(found) = view.found.as_ref().filter(|_| steps > 0) {
            let rows = found.items.len();
            let row = state.search.row(found) + down + up * rows.saturating_sub(1);
            let item = row.checked_rem(rows).map(|row| found.items[row].id);
            state.search.on = item;
        }
        is_entered = enter > 0;
        if escape > 0 {
            let from = end(ui.ctx(), state);
            ui.memory_mut(|memory| from.iter().for_each(|from| memory.request_focus(*from)));
        }
    }

    let (painter, y) = (ui.painter(), rect.center().y);
    parts::field_face(painter, rect);
    parts::glass(painter, pos2(rect.left() + 17.5, y));
    let search = &mut state.search;
    let style = look::FRAME_CONTROL;
    if search.text.is_empty() {
        let (at, muted) = (pos2(rect.left() + 32.0, y), look::TEXT_MUTED);
        parts::text(painter, at, Align::Min, style, muted, LABEL);
    }
    let margin = Margin {
        left: 32,
        right: 10,
        ..Margin::ZERO
    };
    let keys = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        escape: true,
        tab: false,
    };
    let is_in_menu = search.is_on_menu(ui.ctx()) == Some(true);
    let mut part = parts::part_of(ui, "search", rect);
    let field = TextEdit::singleline(&mut search.text)
        .id(id())
        .font(style.font())
        .text_color(look::TEXT)
        .frame(Frame::new().inner_margin(margin))
        .min_size(rect.size())
        .desired_width(rect.width())
        .align(Align2::LEFT_CENTER)
        .char_limit(MOST_LETTERS)
        .event_filter(keys)
        .return_key(None);
    // A press in its menu doesn't leave the field
    let leave_on = |when| {
        let set = |options: &mut Options| {
            std::mem::replace(&mut options.input_options.surrender_focus_on, when)
        };
        ui.ctx().options_mut(set)
    };
    let before = is_in_menu.then(|| leave_on(SurrenderFocusOn::Never));
    let field = field.show(&mut part).response.response;
    before.map(leave_on);

    if field.changed() {
        (search.on, search.is_picked) = (None, false);
        let order = Order::Find(Finder::Search, search.text.clone());
        state.asks.push(Ask::Order(order));
        // A screen reader can write there from anywhere
        field.request_focus();
    }
    search.is_picked |= is_entered;
    if !has_keyboard(ui.ctx()) {
        (search.from, search.is_picked) = (None, false);
    }
    search.at = rect.left_bottom() + vec2(0.0, GAP);
    let is_open = search.menu.is_some();

    let field = field.accessible_name(LABEL);
    ui.ctx()
        .accesskit_node_builder(id(), |node| node.set_role(Role::SearchInput));
    parts::focus_ring(ui, &field, false);
    if !is_open {
        let details = || facts::search(ui.ctx().os().is_mac());
        state.hover.explain_control(ui, &field, details);
    }
}

/// Goes to the field, and selects what's there. Typing starts again then.
fn start(ctx: &Context, search: &mut Search) {
    let mut field = TextEditState::load(ctx, id()).unwrap_or_default();
    let all = CCursorRange::select_all_str(&search.text);
    field.cursor.set_char_range(Some(all));
    field.store(ctx, id());
    let from = ctx.memory(|memory| memory.focused());
    if from != Some(id()) {
        search.from = from;
        ctx.memory_mut(|memory| memory.request_focus(id()));
    }
}

/// Empties the field and leaves it. It says what had the keyboard before.
fn end(ctx: &Context, state: &mut State) -> Option<Id> {
    ctx.memory_mut(|memory| memory.surrender_focus(id()));
    TextEditState::default().store(ctx, id());
    let search = std::mem::take(&mut state.search);
    if !search.text.is_empty() {
        let order = Order::Find(Finder::Search, String::new());
        state.asks.push(Ask::Order(order));
    }
    search.from
}

/// Opens the page of an item that was found.
fn open(ctx: &Context, item: u32, state: &mut State) {
    // On an item's page, what had the keyboard is gone when that page is
    let from = state.search.from.filter(|_| state.page.is_none());
    page::open(ctx, item, from, state);
    // Only now, because the search is what loaded the item
    end(ctx, state);
}

/// Shows the menu, while the user is in the field and typed something.
pub fn show(ctx: &Context, view: &View, facts: &Facts, state: &mut State) {
    let search = &mut state.search;
    let is_open = has_keyboard(ctx) && !search.text.trim().is_empty();
    let Some(found) = view.found.as_ref().filter(|_| is_open) else {
        search.menu = None;
        return;
    };
    // An item that the user moved to is the right one. The first one may still change.
    let is_ready = search.moved_to(found).is_some() || search.text == found.text;
    let is_picked = is_ready && std::mem::take(&mut search.is_picked);
    let mut opened = is_picked.then(|| search.row(found));

    let right = ctx.content_rect().right() - 8.0;
    let width = (right - search.at.x).clamp(NARROWEST, WIDEST);
    let left = search.at.x.min(right - width).max(8.0);
    let place = Rect::from_min_size(pos2(left, search.at.y), vec2(width, 0.0));
    let area = Area::new(Id::unique("search menu")).order(Layer::Foreground);
    let area = area.fixed_pos(place.min).constrain(false).fade_in(false);
    area.show(ctx, |ui| {
        if found.items.is_empty() {
            state.search.menu = Some(nothing(ui, place, &found.text));
            return;
        }
        let rows = found.items.len() as f32 * ROW_HEIGHT;
        let menu = face(ui, place, rows + ROW_HEIGHT);
        state.search.menu = Some(menu);
        let inside = menu.shrink2(vec2(2.0, EDGE));
        for (n, item) in found.items.iter().enumerate() {
            let top = inside.top() + n as f32 * ROW_HEIGHT;
            let row = Rect::from_x_y_ranges(inside.x_range(), top..=top + ROW_HEIGHT);
            if state.hover.is_on(ui, row) {
                state.search.on = Some(item.id);
            }
            let is_on = state.search.row(found) == n;
            if show_item(ui, row, is_on, item, facts, state) {
                opened = Some(n);
            }
        }
        note(ui, inside.with_min_y(inside.top() + rows), found, state);
    });
    if let Some(item) = opened.and_then(|n| found.items.get(n)) {
        open(ctx, item.id, state);
    }
}

/// The menu's box, from this place down, with room for something this high. Nothing under it gets the pointer.
fn face(ui: &mut Ui, place: Rect, height: f32) -> Rect {
    let menu = place.with_max_y(place.top() + height + 2.0 * EDGE);
    ui.allocate_rect(menu, Sense::CLICK);
    parts::on_top(ui.painter(), menu);
    menu
}

fn nothing(ui: &mut Ui, place: Rect, text: &str) -> Rect {
    let lines = [
        format!("No item called “{}”.", text.trim()),
        "Check the spelling, or use its ID.".into(),
    ];
    let words = lines.join("\n");
    let (style, soft) = (look::BODY, look::TEXT_SOFT);
    let width = place.width() - 2.0 * (2.0 + SIDE);
    let text = parts::paragraph(ui.painter(), width, style, soft, &words);
    let size = text.size();
    let menu = face(ui, place, 7.0 + size.y + 5.0);
    let at = menu.min + vec2(2.0 + SIDE, EDGE + 7.0);
    parts::lines(ui.painter(), at, style, text);
    let place = Rect::from_min_size(at, size);
    parts::say(ui, "found", place, Role::Status, &lines.join(" "));
    menu
}

/// The last line says what the keys and the star do. For a screen reader, it's the row that the user is on.
fn note(ui: &Ui, place: Rect, found: &Found, state: &State) {
    let painter = ui.painter();
    parts::line(painter, place.x_range(), place.top(), look::LINE);
    let (at, muted) = (place.min + vec2(SIDE, 17.5), look::TEXT_MUTED);
    let words = "Enter opens it. The star watches it.";
    let text = parts::text(painter, at, Align::Min, look::SMALL, muted, words);
    parts::say(ui, "keys", text, Role::Label, words);
    let on = state.search.row(found);
    let (item, count) = (&found.items[on], found.items.len());
    let words = format!("{}. {} of {count}", name(item), on + 1);
    parts::say(ui, "found", place, Role::Status, &words);
}

/// What a screen reader calls a row
fn name(item: &Item) -> String {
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

/// Shows one of the items, and says if the user picked it.
fn show_item(
    ui: &Ui,
    row: Rect,
    is_on: bool,
    item: &Item,
    facts: &Facts,
    state: &mut State,
) -> bool {
    let id = ui.scope_id().with(("found", item.id));
    // The keyboard stays in the field
    let control = ui.interact(row, id, Sense::CLICK);
    control.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, name(item)));
    let control = control.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    if is_on {
        painter.rect_filled(row, 0.0, look::BUTTON);
    }

    let y = row.center().y;
    let middle = pos2(row.right() - SIDE - 7.5, y);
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
        state.asks.push(Ask::Order(order));
    }
    let line = if item.is_watched || star.hovered() {
        look::GOLD_VALUE
    } else {
        look::OUTLINE
    };
    parts::star(painter, middle, item.is_watched, line);

    let mut right = middle.x - 7.5 - 14.0;
    if let Some((style, color, words)) = table::price(&item.numbers) {
        let price = parts::text(painter, pos2(right, y), Align::Max, style, color, &words);
        right = price.left() - 10.0;
        let hover = &mut state.hover;
        hover.explain_on(ui, price.intersect(row), || facts.price(item));
    }
    // The name gets what the rest leaves
    let (small, muted) = (look::SMALL, look::TEXT_MUTED);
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
        state.hover.explain_on(ui, name, || facts.named(item));
    }
    if let Some(number) = number {
        let at = pos2(at.x + name + 10.0, y);
        parts::text(painter, at, Align::Min, small, muted, &number);
    }
    parts::is_pressed(&control)
}
