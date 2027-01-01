//! The bar at the top of the window, and the line at the bottom.

use eframe::egui::{Align, Rect, Role, Ui, pos2, vec2};

use super::look;
use super::menu::Menu;
use super::parts::{self, BUTTON_HEIGHT};
use super::{State, page, search};
use crate::clock::Clock;
use crate::desk::View;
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

    let at = pos2(name.right() + 34.0, y);
    let gold = look::GOLD_VALUE;
    let words = "Dashboard";
    let text = parts::text(painter, at, Align::Min, look::TAB, gold, words);
    let tab = Rect::from_x_y_ranges(text.expand(10.0).x_range(), rect.top()..=bottom);
    painter.rect_filled(tab.with_min_y(bottom - 2.0), 0.0, gold);
    if state.page.is_some() {
        let id = ui.scope_id().with("dashboard");
        let control = parts::control(ui, id, tab, Role::Link, words);
        if parts::is_pressed(&control) {
            page::close(ui.ctx(), state);
        }
        parts::focus_ring(ui, &control, true);
    } else {
        parts::say(ui, "page", tab, Role::Label, words);
    }

    if let Some(dashboard) = &view.dashboard {
        let name = words::market(&dashboard.market);
        let width = parts::width(painter, look::FRAME_CONTROL, &name) + 46.0;
        let place = |right: f32, width: f32| {
            let corner = pos2(right - width, y - BUTTON_HEIGHT / 2.0);
            Rect::from_min_size(corner, vec2(width, BUTTON_HEIGHT))
        };
        let market = place(rect.right() - SIDE, width);
        let field = place(market.left() - 24.0, search::WIDTH);
        search::field(ui, field, view, state);
        market_button(ui, market, &name, view, state);
    }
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
