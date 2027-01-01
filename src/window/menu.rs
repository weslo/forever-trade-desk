//! Menus: the markets to pick from, and what can be done with an item.

use eframe::egui::{
    Align, Area, Context, EventFilter, Id, InputState, Key, Modifiers, Order as Layer, Pos2, Rect,
    Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::look;
use super::parts::{self, PANEL_RADIUS};
use super::{Ask, State};
use crate::dashboard::Item;
use crate::desk::{Order, View};
use crate::market::Market;
use crate::words;

const ROW_HEIGHT: f32 = 32.0;
/// The border, and the space above the first row and under the last one
const EDGE: f32 = 6.0;

pub struct Menu {
    about: About,
    /// Its corner: the top left one, or for the markets the top right one
    at: Pos2,
    /// The row that the user is on
    on: usize,
    /// What the keyboard goes back to when it closes
    from: Option<Id>,
}

enum About {
    Markets,
    Item {
        id: u32,
        name: String,
        is_watched: bool,
    },
}

struct Choice {
    words: String,
    /// At the right
    note: String,
    /// If it's the one in use
    is_on: bool,
    pick: Pick,
}

enum Pick {
    Order(Order),
    Copy(String),
}

impl Menu {
    /// Opens under a button, at the market in use. If the keyboard pressed the button, it goes back there.
    pub fn for_markets(view: &View, button: &Response) -> Self {
        let shown = view.dashboard.as_ref().map(|dashboard| &dashboard.market);
        let is_shown = |market: &Market| Some(market) == shown;
        let mut markets = view.markets.iter().map(|known| &known.market);
        Self {
            about: About::Markets,
            at: button.rect.right_bottom() + vec2(0.0, 4.0),
            on: markets.position(is_shown).unwrap_or_default(),
            from: button.has_focus().then_some(button.id),
        }
    }

    pub fn for_item(item: &Item, at: Pos2, from: Option<&Response>) -> Self {
        Self {
            about: About::Item {
                id: item.id,
                name: item.name.clone(),
                is_watched: item.is_watched,
            },
            at,
            on: 0,
            from: from.map(|from| from.id),
        }
    }

    fn choices(&self, view: &View) -> Vec<Choice> {
        match &self.about {
            About::Markets => {
                let shown = view.dashboard.as_ref().map(|dashboard| &dashboard.market);
                let markets = view.markets.iter().map(|known| Choice {
                    words: words::market(&known.market),
                    note: words::sources(known.sources.iter().copied()),
                    is_on: Some(&known.market) == shown,
                    pick: Pick::Order(Order::Show(known.market.clone())),
                });
                markets.collect()
            }
            About::Item {
                id,
                name,
                is_watched,
            } => {
                let (watch, words) = if *is_watched {
                    (Order::StopWatching(*id), "Stop watching")
                } else {
                    (Order::Watch(*id), "Watch")
                };
                let choices = [
                    (words, Pick::Order(watch)),
                    ("Hide from the dashboard", Pick::Order(Order::Hide(*id))),
                    ("Copy the name", Pick::Copy(name.clone())),
                ];
                let choice = |(words, pick): (&str, Pick)| Choice {
                    words: words.into(),
                    note: String::new(),
                    is_on: false,
                    pick,
                };
                choices.map(choice).into()
            }
        }
    }

    /// Where it is: under its corner, or above it if there's no room
    fn place(&self, window: Rect, rows: usize) -> Rect {
        let (width, left) = match self.about {
            About::Markets => (420.0, self.at.x - 420.0),
            About::Item { .. } => (240.0, self.at.x),
        };
        let height = (rows as f32 * ROW_HEIGHT + 2.0 * EDGE).min(window.height() - 16.0);
        let left = left.min(window.right() - 8.0 - width).max(8.0);
        let mut top = self.at.y;
        let lowest = window.bottom() - 8.0 - height;
        if top > lowest {
            // The window can be smaller than when it opened
            top = (top - height).min(lowest).max(8.0);
        }
        Rect::from_min_size(pos2(left, top), vec2(width, height))
    }
}

/// Shows the open menu, if there's one. While it's open, nothing else in the window gets the pointer or the keyboard.
pub fn show(ctx: &Context, view: &View, state: &mut State) {
    let Some(mut menu) = state.menu.take() else {
        return;
    };
    let mut choices = menu.choices(view);
    if choices.is_empty() {
        return;
    }
    let window = ctx.content_rect();
    let place = menu.place(window, choices.len());
    let area = Area::new(Id::unique("menu")).order(Layer::Foreground);
    let area = area.fixed_pos(window.min).constrain(false).fade_in(false);
    let mut picked = None;
    let mut is_closed = false;
    area.show(ctx, |ui| {
        let outside = ui.allocate_rect(window, Sense::CLICK);
        let is_outside = |at: Option<Pos2>| at.is_some_and(|at| !place.contains(at));
        if outside.clicked() || outside.secondary_clicked() {
            is_closed = is_outside(outside.interact_pointer_pos());
        }
        let border = Stroke::new(2.0, look::TOOLTIP_BORDER);
        let kind = StrokeKind::Inside;
        ui.painter()
            .rect(place, PANEL_RADIUS, look::TOOLTIP, border, kind);

        let rows = place.shrink2(vec2(2.0, EDGE));
        let mut ui = parts::part_of(ui, "rows", rows);
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                for (n, choice) in choices.iter().enumerate() {
                    let (_, row) = ui.allocate_space(vec2(rows.width(), ROW_HEIGHT));
                    if show_choice(ui, row, n, choice, &mut menu, state).clicked() {
                        picked = Some(n);
                    }
                }
            });
        let close = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        is_closed |= close(Key::Escape) | close(Key::Tab);
    });
    // A key picks the row that the arrow keys moved to, although egui hears of that one frame later
    let by_key =
        |input: &InputState| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space);
    if picked.is_some() && ctx.input(by_key) {
        picked = Some(menu.on);
    }
    let is_picked = picked.is_some();
    match picked.map(|n| choices.swap_remove(n).pick) {
        Some(Pick::Order(order)) => state.asks.push(Ask::Order(order)),
        Some(Pick::Copy(name)) => ctx.copy_text(name),
        None => {}
    }
    if is_picked || is_closed {
        ctx.memory_mut(|memory| match (menu.from, memory.focused()) {
            (Some(from), _) => memory.request_focus(from),
            (None, Some(row)) => memory.surrender_focus(row),
            (None, None) => {}
        });
    } else {
        state.menu = Some(menu);
    }
}

fn show_choice(
    ui: &Ui,
    row: Rect,
    n: usize,
    choice: &Choice,
    menu: &mut Menu,
    state: &State,
) -> Response {
    let id = |n: usize| ui.scope_id().with(("choice", n));
    let control = ui.interact(row, id(n), Sense::click());
    control.widget_info(|| {
        let words = &choice.words;
        match menu.about {
            About::Markets => WidgetInfo::selected(Role::MenuItem, true, choice.is_on, words),
            About::Item { .. } => WidgetInfo::labeled(Role::MenuItem, true, words),
        }
    });
    let was_on = menu.on == n;
    if control.hovered() && !state.hover.by_keyboard {
        menu.on = n;
    }
    if control.has_focus() {
        // The keyboard stays in the menu until it closes
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(control.id, filter));
    }
    if menu.on == n && !(was_on && control.has_focus()) {
        control.request_focus();
        control.scroll_to_me(None);
    }

    let painter = ui.painter();
    if menu.on == n {
        painter.rect_filled(row, 0.0, look::BUTTON);
    }
    let y = row.center().y;
    let mut left = row.left() + 12.0;
    let (mut style, mut color) = (look::BODY, look::TEXT);
    if matches!(menu.about, About::Markets) {
        (style, color) = if choice.is_on {
            parts::tick(painter, pos2(left + 8.0, y), 16.0);
            (look::BODY_BOLD, look::GOLD_VALUE)
        } else {
            (look::ITEM, look::TEXT_STRONG)
        };
        left += 26.0;
    }
    parts::text(
        painter,
        pos2(left, y),
        Align::Min,
        style,
        color,
        &choice.words,
    );
    let (at, muted) = (pos2(row.right() - 12.0, y), look::TEXT_MUTED);
    parts::text(painter, at, Align::Max, look::SMALL, muted, &choice.note);
    control
}

/// Moves along the rows of an open menu with the arrow keys.
pub fn step(ctx: &Context, view: &View, state: &mut State) {
    let Some(menu) = &mut state.menu else {
        return;
    };
    let rows = menu.choices(view).len();
    let (down, up) = ctx.input(|input| {
        (
            input.num_presses(Key::ArrowDown),
            input.num_presses(Key::ArrowUp),
        )
    });
    if rows > 0 {
        menu.on = (menu.on + down + up * (rows - 1)) % rows;
    }
}
