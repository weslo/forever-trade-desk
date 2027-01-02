//! The bar at the top of the window, and the line at the bottom.

use std::ops::RangeInclusive;

use eframe::egui::accesskit::{AriaCurrent, Node};
use eframe::egui::{Align, Id, Pos2, Rect, Role, Ui, pos2, vec2};

use super::look;
use super::menu::Menu;
use super::parts::{self, BUTTON_HEIGHT};
use super::{State, Tab, page, search};
use crate::clock::Clock;
use crate::desk::View;
use crate::market::Source;
use crate::watch::Game;
use crate::words::{self, number_of};

pub const TOP_HEIGHT: f32 = 48.0;
pub const STATUS_HEIGHT: f32 = 28.0;
/// How far everything is from the sides of the window
pub const SIDE: f32 = 20.0;

/// The app's name, its pages, the search and the market
pub fn top(ui: &mut Ui, rect: Rect, view: &View, state: &mut State) {
    let painter = ui.painter();
    let bottom = rect.bottom() - 1.0;
    parts::line(painter, rect.x_range(), bottom, look::LINE);
    let y = f32::midpoint(rect.top(), bottom);
    parts::mark(painter, pos2(rect.left() + SIDE + 10.0, y));
    let at = pos2(rect.left() + SIDE + 29.0, y);
    let (style, strong) = (look::NAME, look::TEXT_STRONG);
    let name = parts::text(painter, at, Align::Min, style, strong, "Forever Trade Desk");
    parts::say(ui, "app", name, Role::Heading, "Forever Trade Desk");

    let mut left = name.right() + 34.0;
    for tab in Tab::ALL {
        let is_open = tab == state.tab;
        left = show_tab(ui, pos2(left, y), rect.top()..=bottom, tab, is_open, state) + 26.0;
    }
    // The space that the last one takes, and two gaps
    let tabs_end = left - 26.0 + 10.0 + 48.0;

    let painter = ui.painter();
    if let Some(dashboard) = &view.dashboard {
        let name = words::market(&dashboard.market);
        let width = parts::width(painter, look::FRAME_CONTROL, &name) + 46.0;
        let place = |right: f32, width: f32| {
            let corner = pos2(right - width, y - BUTTON_HEIGHT / 2.0);
            Rect::from_min_size(corner, vec2(width, BUTTON_HEIGHT))
        };
        let market = place(rect.right() - SIDE, width);
        let right = market.left() - 24.0;
        let width = (right - tabs_end).clamp(search::LEAST_WIDTH, search::WIDTH);
        search::field(ui, place(right, width), view, state);
        market_button(ui, market, &name, view, state);
    }
}

/// What egui knows the link to a page by
pub fn tab_id(tab: Tab) -> Id {
    Id::unique(("tab", tab.name()))
}

/// One of the pages that the bar leads to, with its name from `at`. It says where the name ends.
fn show_tab(
    ui: &Ui,
    at: Pos2,
    y: RangeInclusive<f32>,
    tab: Tab,
    is_open: bool,
    state: &mut State,
) -> f32 {
    let painter = ui.painter();
    let color = if is_open {
        look::GOLD_VALUE
    } else {
        look::TEXT_SOFT
    };
    let name = tab.name();
    let text = parts::text(painter, at, Align::Min, look::TAB, color, name);
    let place = Rect::from_x_y_ranges(text.expand(10.0).x_range(), y);
    if is_open {
        let line = place.with_min_y(place.bottom() - 2.0);
        painter.rect_filled(line, 0.0, color);
    }
    let id = tab_id(tab);
    let control = parts::control(ui, id, place, Role::Link, name);
    if is_open {
        let set = |node: &mut Node| node.set_aria_current(AriaCurrent::Page);
        ui.ctx().accesskit_node_builder(id, set);
    }
    if parts::is_pressed(&control) {
        if is_open {
            // It can be under an item's page
            page::close(ui.ctx(), state);
        } else {
            state.go_to(tab, parts::way_back(&control));
        }
    }
    parts::focus_ring(ui, &control, true);
    text.right()
}

/// The button that opens the list of markets
fn market_button(ui: &Ui, place: Rect, name: &str, view: &View, state: &mut State) {
    let painter = ui.painter();
    let id = ui.scope_id().with("market");
    let words = format!("Market: {name}. Change market");
    let button = parts::control(ui, id, place, Role::Button, &words);
    if parts::is_pressed(&button) {
        state.menu = Some(Menu::for_markets(view, &button));
    }
    parts::button_face(painter, place, button.hovered());
    let (y, style, color) = (place.center().y, look::FRAME_CONTROL, look::TEXT);
    let left = pos2(place.left() + 13.0, y);
    parts::text(painter, left, Align::Min, style, color, name);
    parts::chevron(painter, pos2(place.right() - 18.0, y));
    parts::focus_ring(ui, &button, false);
}

/// What the app is doing, or did last
pub fn status(ui: &Ui, rect: Rect, view: &View, clock: &Clock) {
    let painter = ui.painter();
    parts::line(painter, rect.x_range(), rect.top(), look::LINE);
    let y = f32::midpoint(rect.top() + 1.0, rect.bottom());
    let (left, right) = words_about(view, clock);
    for (x, end, words) in [
        (rect.left() + SIDE, Align::Min, left),
        (rect.right() - SIDE, Align::Max, right),
    ] {
        if !words.is_empty() {
            let (style, muted) = (look::STATUS, look::TEXT_MUTED);
            let place = parts::text(painter, pos2(x, y), end, style, muted, &words);
            parts::say(ui, ("status", end), place, Role::Status, &words);
        }
    }
}

fn words_about(view: &View, clock: &Clock) -> (String, String) {
    let status = &view.status;
    if view.is_deleted {
        let words = "Nothing is saved on this computer";
        return (words.into(), String::new());
    }
    let source = Source::ForeverTrading;
    if view.leaves_out(source) {
        return (format!("{} is left out", source.name()), String::new());
    }
    let is_first_day = view
        .dashboard
        .as_ref()
        .is_some_and(|dashboard| dashboard.days < 2);
    if let Some(source) = status.reading {
        let words = format!("Reading new prices from {}", source.name());
        return (words, String::new());
    }
    let is_found = matches!(status.game, Game::Found { .. });
    let last = status.updates.iter().max_by_key(|update| update.time);
    let Some(last) = last else {
        return match status.game {
            Game::Unknown => Default::default(),
            Game::Missing => ("No game folder yet".into(), String::new()),
            Game::Found { .. } => ("Watching for new prices".into(), "Found the game".into()),
        };
    };
    let (prices, source) = (number_of(last.prices, "price"), last.source.name());
    let when = clock.when(last.time);
    if is_first_day && is_found {
        (
            format!("Found the game and {source}. Read {prices} {when}"),
            "Prices update by themselves after /reload or logging out".into(),
        )
    } else {
        let gone = if status.game == Game::Missing {
            ". Can’t find the game any more"
        } else {
            ""
        };
        let words = format!("Read {prices} from {source} {when}{gone}");
        (words, String::new())
    }
}
