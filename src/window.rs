//! The app's window: what it shows, and what the user does there. It paints everything where the design has it, and
//! never waits for the saved data. What it can't do by itself, it asks for.

mod chart;
mod facts;
mod first;
mod frame;
mod look;
mod menu;
mod notices;
mod parts;
mod signal_list;
mod table;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use eframe::egui::{Color32, Context, Event, Key, Rect, Ui, Vec2, pos2, vec2};

use crate::clock::Clock;
use crate::dashboard::NEAR;
use crate::desk::{Order, View};
use crate::signals::{MONTH, WEEK};
use facts::Facts;
use frame::{SIDE, STATUS_HEIGHT, TOP_HEIGHT};
use menu::Menu;
use parts::Hover;
use table::Sort;

/// The window behind the panels
pub const PAGE: Color32 = look::PAGE;

/// The space between panels
const GAP: f32 = 14.0;

/// Everything has room in a window of this size, so it's the smallest one.
pub const SMALLEST: Vec2 = vec2(960.0, 640.0);

/// What the user asked for that the window can't do by itself
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// For the thread that works for the window
    Order(Order),
    /// Lets the user pick the game's folder.
    ChooseFolder,
    /// Opens the page of the addon in the browser.
    GetForeverTrading,
    /// Shows where a file is.
    ShowFile(PathBuf),
}

pub struct Window {
    clock: Clock,
    /// It's nothing until the first one is there.
    view: Option<View>,
    state: State,
}

/// What the user picked in the window, and what they're on. None of it is saved.
struct State {
    /// How many days the chart and the table show
    days: i64,
    sort: Option<Sort>,
    menu: Option<Menu>,
    /// The day on the chart that the keyboard is on
    day: Option<i64>,
    hover: Hover,
    /// The item that the user was on when the window was last drawn. The chart shows its line.
    item: Option<u32>,
    /// The newest price of the market when the user closed the notice about its age
    known_age: Option<i64>,
    /// If there's less room than in the design's own window
    is_small: bool,
    asks: Vec<Ask>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            days: 30,
            sort: None,
            menu: None,
            day: None,
            hover: Hover::default(),
            item: None,
            known_age: None,
            is_small: false,
            asks: vec![],
        }
    }
}

impl Window {
    pub fn new(ctx: &Context, clock: Clock) -> Self {
        look::apply(ctx);
        Self {
            clock,
            view: None,
            state: State::default(),
        }
    }

    pub fn set(&mut self, view: View) {
        self.view = Some(view);
    }

    /// What the user asked for since the last time
    pub fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.state.asks)
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let window = ui.max_rect();
        // If it's smaller than this, the rest is cut off
        let window = Rect::from_min_size(window.min, window.size().max(vec2(800.0, 480.0)));
        let ctx = ui.ctx().clone();
        limit_zoom(&ctx);
        let state = &mut self.state;
        state.is_small = window.width() < 1200.0 || window.height() < 800.0;
        let (days, sort) = (state.days, state.sort);
        listen(&ctx, state);
        let empty = View::default();
        let view = self.view.as_ref().unwrap_or(&empty);
        menu::step(&ctx, view, state);

        let top = Rect::from_min_size(window.min, vec2(window.width(), TOP_HEIGHT));
        frame::top(ui, top, view, state);
        let bottom = window.with_min_y(window.bottom() - STATUS_HEIGHT);
        let mut space = Rect::from_min_max(
            pos2(window.left() + SIDE, top.bottom() + 16.0),
            pos2(window.right() - SIDE, bottom.top() - GAP),
        );
        let notice = notices::show(ui, space, view, &self.clock, state);
        if let Some(height) = notice {
            space.min.y += height + GAP;
        }
        if let Some(dashboard) = &view.dashboard {
            let facts = Facts {
                dashboard,
                clock: &self.clock,
                view: state.days,
            };
            dashboard_in(ui, space, view, &facts, state);
        } else if view.problem.is_none() {
            let above = if notice.is_some() { 0.0 } else { 16.0 };
            let space = Rect::from_x_y_ranges(window.x_range(), space.top() - above..=bottom.top());
            first::show(ui, space, view, state);
        }
        frame::status(ui, bottom, view, &self.clock);
        menu::show(&ctx, view, state);
        state.hover.show(&ctx);

        // The chart comes before the table, so what the user did there takes one more pass
        let item = state.hover.item;
        if state.item != item || (state.days, state.sort) != (days, sort) {
            state.item = item;
            ctx.request_discard("something above it changed");
        }
    }
}

/// Ctrl with + or − makes everything larger or smaller. egui does that by itself, in steps of 10%, and this stops it
/// where a part of the window would no longer have room.
fn limit_zoom(ctx: &Context) {
    let zoom = ctx.zoom_factor();
    let fits = ctx.content_rect().size() * zoom / SMALLEST;
    // The window's size isn't exact after a zoom, so a little less still counts
    let most = (fits.min_elem() * 10.0 + 0.01).floor().max(10.0) / 10.0;
    if zoom > most {
        ctx.set_zoom_factor(most);
        ctx.request_discard("it was too large");
    }
}

/// Reads what the pointer and the keyboard did.
fn listen(ctx: &Context, state: &mut State) {
    let mut by_keyboard = state.hover.by_keyboard;
    ctx.input(|input| {
        for event in &input.events {
            match event {
                Event::PointerMoved(_) | Event::PointerButton { .. } => by_keyboard = false,
                Event::Key { pressed: true, .. } => by_keyboard = true,
                _ => {}
            }
        }
        let views = [Key::Num1, Key::Num2, Key::Num3]
            .into_iter()
            .zip(chart::VIEWS);
        for (key, days) in views {
            if input.key_pressed(key) && input.modifiers.is_none() && state.menu.is_none() {
                state.days = days;
            }
        }
    });
    state.hover = Hover::new(by_keyboard, state.menu.is_some());
}

fn dashboard_in(ui: &mut Ui, space: Rect, view: &View, facts: &Facts, state: &mut State) {
    let height = match (facts.dashboard.days, state.is_small) {
        (..2, _) => chart::FIRST_DAY_HEIGHT,
        (_, true) => 256.0,
        (_, false) => 336.0,
    };
    let part = if state.is_small {
        540.0 / 906.0
    } else {
        762.0 / 1226.0
    };
    let width = ((space.width() - GAP) * part).round();
    let row = Rect::from_min_size(space.min, vec2(space.width(), height));
    chart::show(ui, row.with_max_x(row.left() + width), facts, state);
    signal_list::show(ui, row.with_min_x(row.left() + width + GAP), facts, state);
    let below = space.with_min_y(row.bottom() + GAP);
    table::show(ui, below, view, facts, state);
}

const _: () = assert!(
    WEEK == 7 && MONTH == 30 && NEAR == 5,
    "the window has these numbers in its words too"
);
