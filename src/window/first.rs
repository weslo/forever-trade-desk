//! What the window shows as long as there are no prices: what to do next.

use eframe::egui::{Align, Color32, Painter, Pos2, Rect, Role, Stroke, StrokeKind, Ui, pos2, vec2};

use super::look::{self, Type};
use super::parts::{self, BUTTON_HEIGHT, Button, RADIUS, Sign};
use super::{Ask, State};
use crate::desk::View;
use crate::market::Source;
use crate::watch::Game;

pub fn show(ui: &Ui, rect: Rect, view: &View, state: &mut State) {
    let space = Rect::from_min_max(rect.min + vec2(40.0, 30.0), rect.max - vec2(40.0, 24.0));
    match view.status.game {
        // It says something once it has looked
        Game::Unknown => {}
        Game::Missing => no_game(ui, space, view, state),
        Game::Found { .. } => no_prices(ui, space, view, state),
    }
}

fn title(ui: &Ui, space: Rect, title: &str, words: &str) {
    let color = look::TEXT_STRONG;
    let mut page = Page::new(ui, space);
    page.line(look::TITLE, color, title, Role::Heading);
    page.gap(2.0);
    page.line(look::BODY, look::TEXT_SOFT, words, Role::Label);
}

fn no_prices(ui: &Ui, space: Rect, view: &View, state: &mut State) {
    let words = "Found World of Warcraft: Forever, but no prices from an addon.";
    title(ui, space, "No prices yet", words);
    let size = vec2((space.width() - 14.0) / 2.0, 240.0);
    let panel = Rect::from_min_size(space.min + vec2(0.0, 74.0), size);
    let inner = parts::panel(ui.painter(), panel).shrink2(vec2(18.0, 12.0));
    let mut page = Page::new(ui, inner);
    page.line(look::SECTION, look::GOLD, "From an addon", Role::Heading);
    page.gap(12.0);
    let soft = look::TEXT_SOFT;
    let words = "The price right now, each time you scan.";
    page.line(look::BODY, soft, words, Role::Label);
    page.gap(12.0);

    let painter = ui.painter();
    let addon = Source::ForeverTrading;
    let is_installed = view.status.installed.contains(&addon);
    let steps = [
        if is_installed {
            "ForeverTrading is installed."
        } else {
            "Install ForeverTrading."
        },
        "Open the auction house in the game and let it scan.",
        "Type /reload, or log out.",
    ];
    for (n, words) in steps.into_iter().enumerate() {
        let is_done = n == 0 && is_installed;
        let row = Rect::from_min_size(page.at, vec2(inner.width(), 32.0));
        let y = row.center().y;
        let number = Rect::from_center_size(pos2(row.left() + 11.0, y), vec2(22.0, 22.0));
        step(painter, number, (!is_done).then_some(n + 1));
        let color = if is_done {
            look::TEXT_MUTED
        } else {
            look::TEXT
        };
        let at = pos2(number.right() + 12.0, y);
        parts::text(painter, at, Align::Min, look::BODY, color, words);
        parts::say(ui, ("step", n), row, Role::Label, words);
        if n == 0 && !is_installed {
            let button = Button::page("Get ForeverTrading");
            let left = row.right() - button.width(painter);
            if parts::is_pressed(&button.show(ui, pos2(left, row.top()))) {
                state.asks.push(Ask::GetForeverTrading);
            }
        }
        page.gap(if n == 2 { 44.0 } else { 38.0 });
    }
    let words = "Prices then show up here by themselves.";
    page.line(look::BODY, soft, words, Role::Label);
}

/// The number of a step, in a box. One that's done has a tick.
fn step(painter: &Painter, place: Rect, number: Option<usize>) {
    let edge = number.map_or(look::GOLD, |_| look::CONTROL_BORDER);
    painter.rect_stroke(place, RADIUS, Stroke::new(1.0, edge), StrokeKind::Inside);
    let Some(number) = number else {
        return parts::tick(painter, place.center(), 14.0);
    };
    let (style, gold) = (look::SMALL_BOLD, look::GOLD_VALUE);
    let number = number.to_string();
    parts::text(painter, place.center(), Align::Center, style, gold, &number);
}

fn no_game(ui: &Ui, space: Rect, view: &View, state: &mut State) {
    let places = if cfg!(windows) {
        "It isn’t in Battle.net’s list, the Windows registry or the usual folders."
    } else {
        "It isn’t in Battle.net’s list or the usual folders."
    };
    title(ui, space, "Can’t find World of Warcraft: Forever", places);

    let painter = ui.painter();
    let is_wrong = view.status.is_wrong_folder;
    let height = if is_wrong { 112.0 } else { 76.0 };
    let place = Rect::from_min_size(space.min + vec2(0.0, 74.0), vec2(space.width(), height));
    let inner = parts::panel(painter, place).shrink2(vec2(18.0, 14.0));
    let mut page = Page::new(ui, inner);
    let (strong, soft) = (look::TEXT_STRONG, look::TEXT_SOFT);
    let words = "Is the game somewhere else?";
    page.line(look::BODY_BOLD, strong, words, Role::Label);
    let words = "Pick your World of Warcraft folder. You only do this once.";
    page.line(look::BODY, soft, words, Role::Label);
    let button = Button::main("Choose the folder");
    let left = inner.right() - button.width(painter);
    let top = inner.top() + (44.0 - BUTTON_HEIGHT) / 2.0;
    if parts::is_pressed(&button.show(ui, pos2(left, top))) {
        state.asks.push(Ask::ChooseFolder);
    }
    if is_wrong {
        page.gap(14.0);
        Sign::Warning.show(painter, page.at + vec2(9.0, 11.0));
        page.at.x += 28.0;
        let words = "World of Warcraft: Forever isn’t in that folder. Pick the one called World of Warcraft.";
        page.line(look::BODY, soft, words, Role::Alert);
    }
    let mut page = Page::new(ui, space.with_min_y(place.bottom() + 14.0));
    let words = "The game’s folder is only ever read. Nothing in it is changed.";
    page.line(look::CONTROL, look::TEXT_MUTED, words, Role::Label);
}

/// Lines of text from top to bottom
struct Page<'a> {
    ui: &'a Ui,
    at: Pos2,
}

impl<'a> Page<'a> {
    fn new(ui: &'a Ui, space: Rect) -> Self {
        Self { ui, at: space.min }
    }

    fn gap(&mut self, height: f32) {
        self.at.y += height;
    }

    fn line(&mut self, style: Type, color: Color32, words: &str, role: Role) {
        let at = self.at + vec2(0.0, style.line / 2.0);
        let place = parts::text(self.ui.painter(), at, Align::Min, style, color, words);
        parts::say(self.ui, words, place, role, words);
        self.at.y += style.line;
    }
}
