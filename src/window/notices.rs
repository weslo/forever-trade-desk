//! Notices: something went wrong or is out of date, and the user can do something about it. One shows at a time, above
//! everything else, and the most important one comes first.

use std::path::PathBuf;

use eframe::egui::{Align, Rect, Role, Stroke, StrokeKind, Ui, pos2, vec2};

use super::look;
use super::parts::{self, Button, PANEL_RADIUS, Sign};
use super::settings::{self, Part};
use super::{Ask, State, Tab};
use crate::clock::Clock;
use crate::dashboard::Dashboard;
use crate::desk::{Order, View};
use crate::market::Source;
use crate::watch::Problem;

/// Prices are old after this many seconds: two days. Skipping one day of play is normal.
const OLD: i64 = 48 * 60 * 60;

struct Notice {
    sign: Sign,
    title: String,
    words: String,
    /// The most helpful one comes last.
    buttons: Vec<(&'static str, Answer)>,
}

enum Answer {
    Ask(Ask),
    /// Where the sources are, one of which is left out
    OpenSettings,
    /// Don't show this one again until there are newer prices.
    NotNow,
}

/// Shows the most important notice, if there's one. `space` is where it can be. It says how high it is.
pub fn show(ui: &Ui, space: Rect, view: &View, clock: &Clock, state: &mut State) -> Option<f32> {
    let mut notices = notices(view, clock, state);
    if notices.is_empty() {
        return None;
    }
    let number = notices.len();
    let notice = notices.swap_remove(0);
    let painter = ui.painter();
    let widths = notice
        .buttons
        .iter()
        .map(|(label, _)| Button::new(label).width(painter) + 8.0);
    let buttons = widths.sum::<f32>();
    let left = space.left() + 47.0;
    let right = space.right() - 21.0 - buttons;
    let soft = look::TEXT_SOFT;
    let words = parts::paragraph(
        painter,
        (right - left).max(0.0),
        look::NOTICE,
        soft,
        &notice.words,
    );
    let height = 49.0 + words.size().y;
    let place = Rect::from_min_size(space.min, vec2(space.width(), height));
    let border = Stroke::new(1.0, look::PANEL_BORDER);
    let kind = StrokeKind::Inside;
    painter.rect(place, PANEL_RADIUS, look::PANEL, border, kind);

    let top = place.top() + 13.0;
    notice
        .sign
        .show(painter, pos2(place.left() + 26.0, top + 11.0));
    let at = pos2(left, top + 10.5);
    let (style, strong) = (look::NOTICE_TITLE, look::TEXT_STRONG);
    let title = parts::text(painter, at, Align::Min, style, strong, &notice.title);
    if number > 1 {
        let at = pos2(title.right() + 12.0, top + 11.5);
        let (count, muted) = (format!("1 of {number}"), look::TEXT_MUTED);
        parts::text(painter, at, Align::Min, look::SMALL, muted, &count);
    }
    parts::lines(painter, pos2(left, top + 23.0), look::NOTICE, words);
    let sentence = format!("{}. {}", notice.title, notice.words);
    parts::say(ui, "notice", place, Role::Alert, &sentence);

    let mut left = place.right() - 9.0 - buttons;
    for (label, answer) in notice.buttons {
        let button = Button::new(label).show(ui, pos2(left, top));
        left = button.rect.right() + 8.0;
        if parts::is_pressed(&button) {
            match answer {
                Answer::Ask(ask) => state.asks.push(ask),
                Answer::OpenSettings => settings::open_at(Part::Sources, &button, state),
                Answer::NotNow => {
                    let newest = view.dashboard.as_ref().map(|dashboard| dashboard.newest);
                    state.known_age = newest;
                }
            }
        }
    }
    Some(height)
}

fn notices(view: &View, clock: &Clock, state: &State) -> Vec<Notice> {
    let dashboard = view.dashboard.as_deref();
    let mut problems: Vec<_> = view.problem.iter().chain(&view.status.problems).collect();
    problems.sort_by_key(|problem| match problem {
        Problem::Storage { .. } => 0,
        Problem::Folder { .. } => 1,
        Problem::File { .. } => 2,
    });
    // The window's own thread and the one that reads can have the same problem
    problems.dedup_by_key(|problem| match problem {
        Problem::Storage { .. } => None,
        other => Some(*other),
    });
    let notices = problems.into_iter().map(|problem| match problem {
        Problem::Storage { is_full: true, .. } => full_drive(),
        Problem::Storage { why, .. } => cannot_open(why),
        Problem::Folder { why } => cannot_look(why),
        Problem::File {
            source,
            is_too_big,
            why,
            path,
        } => {
            let from = from_when(dashboard, clock);
            cannot_read(*source, *is_too_big, why, path.clone(), &from)
        }
    });
    let has_prices = state.tab == Tab::Dashboard || state.page.is_some();
    let old = dashboard.filter(|dashboard| {
        let is_old = clock.now() - dashboard.newest >= OLD;
        has_prices && is_old && state.known_age != Some(dashboard.newest)
    });
    let is_left_out = view.leaves_out(Source::ForeverTrading);
    notices
        .chain(old.map(|dashboard| old_prices(dashboard, clock, is_left_out)))
        .collect()
}

/// The reason as the rest of the app writes. The computer's own don't always end like a sentence.
pub fn reason(why: &str) -> String {
    let why = why.split(" (os error").next().unwrap_or_default();
    let end = if why.ends_with('.') { "" } else { "." };
    why.replace('\'', "’") + end
}

fn full_drive() -> Notice {
    Notice {
        sign: Sign::Stop,
        title: "The drive is full".into(),
        words: "Nothing new can be saved. Make some room, and the app tries again by itself."
            .into(),
        buttons: vec![("Try again", Answer::Ask(Ask::Order(Order::TryAgain)))],
    }
}

fn cannot_open(why: &str) -> Notice {
    let why = reason(why);
    Notice {
        sign: Sign::Stop,
        title: "Can’t open your saved data".into(),
        words: format!(
            "{why} A new file starts with empty lists, and the old one is set aside. Prices come back from your addon."
        ),
        buttons: vec![
            ("Try again", Answer::Ask(Ask::Order(Order::TryAgain))),
            (
                "Use a new file",
                Answer::Ask(Ask::Order(Order::StartNewFile)),
            ),
        ],
    }
}

fn cannot_look(why: &str) -> Notice {
    let why = reason(why);
    Notice {
        sign: Sign::Warning,
        title: "Can’t look in the game’s folder".into(),
        words: format!("{why} Check that you can open it yourself. The app tries again by itself."),
        buttons: vec![],
    }
}

fn cannot_read(source: Source, is_too_big: bool, why: &str, path: PathBuf, from: &str) -> Notice {
    let name = source.name();
    let (title, words) = if is_too_big {
        (
            format!("{name}’s file is too big to read"),
            format!(
                "{} In the addon’s settings, keep fewer days of history. Then type /reload.{from}",
                reason(why)
            ),
        )
    } else {
        (
            format!("Can’t read {name}’s file"),
            format!(
                "Type /reload in the game to save it again. If that doesn’t help, look for an update to this app.{from}"
            ),
        )
    };
    Notice {
        sign: Sign::Warning,
        title,
        words,
        buttons: vec![("Show the file", Answer::Ask(Ask::ShowFile(path)))],
    }
}

fn old_prices(dashboard: &Dashboard, clock: &Clock, is_left_out: bool) -> Notice {
    let days = (clock.now() - dashboard.newest) / (OLD / 2);
    let mut buttons = vec![("Not now", Answer::NotNow)];
    let words = if is_left_out {
        buttons.push(("Open Settings", Answer::OpenSettings));
        "ForeverTrading is left out, so there are no new ones. Tick it in Settings."
    } else {
        "Open the auction house and let ForeverTrading scan. Then type /reload, or log out."
    };
    Notice {
        sign: Sign::Info,
        title: format!("These prices are {days} days old"),
        words: words.into(),
        buttons,
    }
}

/// When the prices are from that are still on screen
fn from_when(dashboard: Option<&Dashboard>, clock: &Clock) -> String {
    let Some(newest) = dashboard.map(|dashboard| dashboard.newest) else {
        return String::new();
    };
    let when = if clock.is_today(newest) {
        clock.time(newest)
    } else {
        clock.date(newest)
    };
    format!(" These prices are from {when}.")
}
