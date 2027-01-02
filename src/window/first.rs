//! What the window shows as long as there are no prices: what to do next.

use eframe::egui::{Align, Rect, Response, Role, Stroke, StrokeKind, Ui, pos2, vec2};

use super::flow::{Flow, INSIDE};
use super::look;
use super::parts::{self, BUTTON_HEIGHT, Button, RADIUS};
use super::settings::{self, Part, WRONG_FOLDER};
use super::{Ask, State};
use crate::desk::View;
use crate::market::Source;
use crate::watch::Game;

pub fn show(ui: &mut Ui, rect: Rect, view: &View, state: &mut State) {
    let space = Rect::from_min_max(rect.min + vec2(40.0, 30.0), rect.max - vec2(40.0, 24.0));
    let mut page = Flow::new(ui, space);
    match view.status.game {
        // It says something once it has looked
        Game::Unknown => {}
        Game::Missing => no_game(&mut page, state),
        Game::Found { .. } => no_prices(&mut page, view, state),
    }
}

fn no_prices(page: &mut Flow, view: &View, state: &mut State) {
    let words = "Found World of Warcraft: Forever, but no prices from an addon.";
    page.title("No prices yet", words);
    page.gap(18.0);
    let soft = look::TEXT_SOFT;
    page.half(false).panel(|panel| {
        panel.gap(12.0);
        let (style, gold) = (look::SECTION, look::GOLD);
        panel.text(style, gold, "From an addon", Role::Heading);
        panel.gap(12.0);
        let words = "The price right now, each time you scan.";
        panel.text(look::BODY, soft, words, Role::Label);
        panel.gap(12.0);

        let addon = Source::ForeverTrading;
        let is_left_out = view.leaves_out(addon);
        let is_installed = view.status.installed.contains(&addon);
        let (first, button) = if is_left_out {
            let button = Button::new("Open Settings");
            ("Tick ForeverTrading in Settings.", Some(button))
        } else if is_installed {
            ("ForeverTrading is installed.", None)
        } else {
            let button = Button::page("Get ForeverTrading");
            ("Install ForeverTrading.", Some(button))
        };
        let is_done = button.is_none();
        let first = step(panel, 0, is_done, first, button);
        if let Some(button) = first
            && parts::is_pressed(&button)
        {
            if is_left_out {
                settings::open_at(Part::Sources, &button, state);
            } else {
                state.asks.push(Ask::GetForeverTrading);
            }
        }
        panel.gap(6.0);
        let words = "Open the auction house in the game and let it scan.";
        step(panel, 1, false, words, None);
        panel.gap(6.0);
        step(panel, 2, false, "Type /reload, or log out.", None);
        panel.gap(12.0);
        let words = "Prices then show up here by themselves.";
        panel.text(look::BODY, soft, words, Role::Label);
        panel.gap(14.0);
    });
}

/// One thing to do, with its number in a box. One that's done has a tick. It gives the button that helps with it.
fn step(
    panel: &mut Flow,
    n: usize,
    is_done: bool,
    words: &str,
    button: Option<Button>,
) -> Option<Response> {
    let row = panel.row(32.0).shrink2(vec2(INSIDE, 0.0));
    let (ui, painter) = (&*panel.ui, panel.ui.painter());
    let y = row.center().y;
    let number = Rect::from_center_size(pos2(row.left() + 11.0, y), vec2(22.0, 22.0));
    let (edge, color) = if is_done {
        (look::GOLD, look::TEXT_MUTED)
    } else {
        (look::CONTROL_BORDER, look::TEXT)
    };
    painter.rect_stroke(number, RADIUS, Stroke::new(1.0, edge), StrokeKind::Inside);
    if is_done {
        parts::tick(painter, number.center(), 14.0);
    } else {
        let (at, style, gold) = (number.center(), look::SMALL_BOLD, look::GOLD_VALUE);
        let number = (n + 1).to_string();
        parts::text(painter, at, Align::Center, style, gold, &number);
    }
    let at = pos2(number.right() + 12.0, y);
    parts::text(painter, at, Align::Min, look::BODY, color, words);
    parts::say(ui, ("step", n), row, Role::Label, words);
    button.map(|button| {
        let left = row.right() - button.width(painter);
        button.show(ui, pos2(left, row.top()))
    })
}

fn no_game(page: &mut Flow, state: &mut State) {
    let places = if cfg!(windows) {
        "It isn’t in Battle.net’s list, the Windows registry or the usual folders."
    } else {
        "It isn’t in Battle.net’s list or the usual folders."
    };
    page.title("Can’t find World of Warcraft: Forever", places);
    page.gap(18.0);
    page.panel(|panel| {
        panel.gap(14.0);
        let button = Button::main("Choose the folder");
        let left = panel.x.max - INSIDE - button.width(panel.ui.painter());
        let top = panel.y + (44.0 - BUTTON_HEIGHT) / 2.0;
        let (strong, soft) = (look::TEXT_STRONG, look::TEXT_SOFT);
        let words = "Is the game somewhere else?";
        panel.text(look::BODY_BOLD, strong, words, Role::Label);
        let words = "Pick your World of Warcraft folder. You only do this once.";
        panel.text(look::BODY, soft, words, Role::Label);
        if parts::is_pressed(&button.show(panel.ui, pos2(left, top))) {
            state.choose_folder();
        }
        panel.gap(14.0);
        if state.is_wrong_folder {
            panel.warning(WRONG_FOLDER, None);
            panel.gap(14.0);
        }
    });
    page.gap(14.0);
    let words = "The game’s folder is only ever read. Nothing in it is changed.";
    page.text(look::CONTROL, look::TEXT_MUTED, words, Role::Label);
}
