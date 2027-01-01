//! The Privacy page: what the app contacts, what it keeps and where, and the ways to take that along or delete it.

use std::mem;
use std::path::{Path, PathBuf};

use eframe::egui::{
    Align, Color32, Context, Id, Rect, Response, Role, Ui, ViewportCommand, pos2, vec2,
};

use super::flow::{self, Flow, INSIDE};
use super::look;
use super::notices::reason;
use super::parts::{self, BUTTON_HEIGHT, Button};
use super::{Ask, GAP, State, Tab};
use crate::desk::{Answer, Order, View};
use crate::words::size;

/// How wide the buttons beside the user's data are at least. So they're all in the same place.
const WIDE: f32 = 140.0;

/// How far the user is with their data, until they leave the page
pub struct Page {
    copy: Copying,
    delete: Deleting,
    /// If the app just asked or answered something. It can be out of sight.
    is_talking: bool,
    is_new: bool,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            copy: Copying::Nothing,
            delete: Deleting::Nothing,
            is_talking: false,
            is_new: true,
        }
    }
}

#[derive(PartialEq)]
enum Copying {
    Nothing,
    /// The desk is saving it.
    Asked,
    Saved {
        path: PathBuf,
        size: u64,
    },
    /// Without a folder, it's the saved data that can't be read.
    Failed {
        folder: Option<PathBuf>,
        why: String,
    },
}

#[derive(PartialEq)]
enum Deleting {
    Nothing,
    /// The app asked if they're sure.
    Asking,
    /// They are, and the desk is deleting everything.
    Asked,
    Failed {
        is_in_use: bool,
        why: String,
    },
}

impl Page {
    pub fn answer(&mut self, answer: Answer) {
        self.is_talking = true;
        match answer {
            Answer::WrongFolder => {}
            Answer::Copied { path, size } => self.copy = Copying::Saved { path, size },
            Answer::NotCopied { folder, why } => self.copy = Copying::Failed { folder, why },
            Answer::NotDeleted { is_in_use, why } => {
                self.delete = Deleting::Failed { is_in_use, why };
            }
        }
    }

    /// Takes back the question if the user is sure. It says if there was one. The keyboard goes back to the button that
    /// led there.
    pub fn take_back(&mut self, ctx: &Context, has_keyboard: bool) -> bool {
        if self.delete != Deleting::Asking {
            return false;
        }
        self.delete = Deleting::Nothing;
        if has_keyboard {
            parts::go_on(ctx, id("delete"));
        }
        true
    }
}

/// What egui knows a button by. Each has its own, even where one takes the place of another, so a second click or a
/// second press of a key never does something else.
fn id(button: &str) -> Id {
    Id::unique(("privacy", button))
}

/// If the keyboard is on one of these buttons, which aren't there any more, it goes on to this one.
fn go_on(ui: &Ui, from: &[&str], to: &str) {
    let focus = ui.memory(|memory| memory.focused());
    if focus.is_some_and(|focus| from.iter().any(|from| id(from) == focus)) {
        parts::go_on(ui.ctx(), id(to));
    }
}

/// `space` is everything between the top bar and the status line, or under a notice. `above` is how far down the page
/// starts there. `downloads` is where a copy goes.
pub fn show(
    ui: &mut Ui,
    space: Rect,
    above: f32,
    view: &View,
    downloads: Option<&Path>,
    state: &mut State,
) {
    let words = "Your prices, lists and settings stay on this computer. There’s no account, no tracking and no ads.";
    let is_new = mem::take(&mut state.privacy.is_new);
    let title = ("Privacy", words);
    flow::page(ui, "privacy", space, above, is_new, title, |page| {
        contacts(page);
        page.gap(GAP);
        keeps(page, view, state);
        page.gap(GAP);
        let is_talking = mem::take(&mut state.privacy.is_talking);
        let mut left = page.half(false);
        let top = left.y;
        left.panel(|panel| {
            panel.head("Your data", "");
            copy(panel, downloads, state);
            delete(panel, state);
        });
        if is_talking {
            let panel = Rect::from_x_y_ranges(left.x, top..=left.y + GAP);
            left.ui.scroll_to_rect(panel, None);
        }
        let left = left.y;
        let mut right = page.half(true);
        leaves_alone(&mut right);
        page.y = left.max(right.y);
    });
}

/// It has no code that goes online yet. From then on, each address has a row here.
fn contacts(page: &mut Flow) {
    page.panel(|panel| {
        panel.head("What the app can contact", "");
        panel.line(look::LINE);
        panel.gap(9.0);
        let words = "Nothing. This version never goes online.";
        panel.text(look::BODY, look::TEXT_SOFT, words, Role::Label);
        panel.gap(9.0);
        panel.line(look::ROW_LINE);
        panel.gap(9.0);
        let words = "Get ForeverTrading opens a page in your own browser.";
        panel.text(look::CONTROL, look::TEXT_MUTED, words, Role::Label);
        panel.gap(11.0);
    });
}

fn keeps(page: &mut Flow, view: &View, state: &mut State) {
    page.panel(|panel| {
        // The heading is as high as the button beside it
        let top = panel.y;
        panel.gap(2.0);
        panel.head("What it keeps", "");
        panel.gap(-2.0);
        let button = Button::new("Open the folder");
        let left = panel.x.max - INSIDE - button.width(panel.ui.painter());
        let button = button.show(panel.ui, pos2(left, top + 9.0));
        if parts::is_pressed(&button) {
            state.asks.push(Ask::ShowOwnFile);
        }

        let folder = if cfg!(windows) {
            "app-data folder"
        } else {
            "Application Support folder"
        };
        let size = match view.files.size {
            0 => String::new(),
            bytes => format!(", {}", size(bytes)),
        };
        let (files, same) = match view.files.count {
            0 | 1 => ("One file".into(), "The same file"),
            count => (format!("{count} files"), "The same files"),
        };
        let files = format!("{files} in your {folder}{size}");
        let rows = [
            ["Lists and settings", &files, "Until you delete them"],
            [
                "Addon prices and item names",
                same,
                "The newest scan, and one price a day, until you delete them",
            ],
        ];
        let parts = if state.is_small {
            [0.28, 0.4, 0.32]
        } else {
            [0.26, 0.42, 0.32]
        };
        table(panel, parts, ["What", "Where", "How long"], &rows);
    });
}

/// A table with text that can take several lines. `parts` is how much of the width each column has.
fn table(panel: &mut Flow, parts: [f32; 3], heads: [&str; 3], rows: &[[&str; 3]]) {
    let (ui, left, width) = (&*panel.ui, panel.x.min, panel.x.span());
    let painter = ui.painter();
    // Where the text of each column starts, and how wide it can be
    let [first, second, _] = parts.map(|part| (width * part).round());
    let columns = [
        (left + INSIDE, first - INSIDE - 10.0),
        (left + first + 10.0, second - 20.0),
        (
            left + first + second + 10.0,
            width - first - second - 10.0 - INSIDE,
        ),
    ];
    let mut y = panel.y;
    for ((x, _), head) in columns.iter().zip(heads) {
        let at = pos2(*x, y + 15.5);
        let muted = look::TEXT_MUTED;
        parts::text(painter, at, Align::Min, look::HEAD, muted, head);
    }
    y += 32.0;
    parts::line(painter, panel.x, y - 1.0, look::LINE);
    for (n, row) in rows.iter().enumerate() {
        if n > 0 {
            parts::line(painter, panel.x, y, look::ROW_LINE);
            y += 1.0;
        }
        let top = y + 9.0;
        let mut bottom = top;
        for (column, ((x, width), words)) in columns.iter().zip(row).enumerate() {
            let (style, color) = match column {
                0 => (look::BODY_BOLD, look::TEXT_STRONG),
                _ => (look::BODY, look::TEXT_SOFT),
            };
            let text = parts::paragraph(painter, *width, style, color, words);
            bottom = bottom.max(top + text.size().y);
            parts::lines(painter, pos2(*x, top), style, text);
        }
        let [what, place, how_long] = row;
        let words = format!("{what}. {}: {place}. {}: {how_long}", heads[1], heads[2]);
        let place = Rect::from_x_y_ranges(panel.x, y..=bottom + 9.0);
        parts::say(ui, *what, place, Role::Label, &words);
        y = place.bottom();
    }
    panel.y = y;
}

/// Something to do with the data: what it's called, what it does, and the buttons for it. In a small window, those are
/// under the words. `role` is for a screen reader, which reads out news and questions by itself.
fn choice<const N: usize>(
    panel: &mut Flow,
    line: Color32,
    role: Role,
    (title, words): (&str, &str),
    buttons: [Button; N],
    is_small: bool,
) -> [Response; N] {
    panel.line(line);
    panel.gap(12.0);
    let top = panel.y;
    let widths = buttons
        .iter()
        .map(|button| button.width(panel.ui.painter()) + 8.0);
    let left = panel.x.max - INSIDE - (widths.sum::<f32>() - 8.0);
    let mut about = Flow {
        ui: &mut *panel.ui,
        x: panel.x,
        y: top,
        side: INSIDE,
    };
    if !is_small {
        about.x.max = left;
    }
    about.text(look::BODY_BOLD, look::TEXT_STRONG, title, role);
    about.text(look::BODY, look::TEXT_SOFT, words, role);
    let bottom = about.y;
    let buttons_top = if is_small { bottom + 10.0 } else { top };
    panel.y = bottom.max(buttons_top + BUTTON_HEIGHT) + 12.0;
    let mut left = left;
    buttons.map(|button| {
        let button = button.show(panel.ui, pos2(left, buttons_top));
        left = button.rect.right() + 8.0;
        button
    })
}

fn copy(panel: &mut Flow, downloads: Option<&Path>, state: &mut State) {
    let (is_small, page) = (state.is_small, &mut state.privacy);
    let name = |folder: &Path| match folder.file_name() {
        _ if Some(folder) == downloads => "your Downloads folder".into(),
        Some(name) => name.to_string_lossy().into_owned(),
        None => folder.display().to_string(),
    };
    if let Copying::Saved { path, size: bytes } = &page.copy {
        go_on(panel.ui, &["copy", "choose", "read again"], "show");
        let folder = path.parent().map(name).unwrap_or_default();
        let title = format!("Saved to {folder}");
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let words = format!("{file}, {}", size(*bytes));
        let button = Button::new("Show it").known_as(id("show")).at_least(WIDE);
        let (role, about) = (Role::Status, (&*title, &*words));
        let [show] = choice(panel, look::LINE, role, about, [button], is_small);
        if parts::is_pressed(&show) {
            state.asks.push(Ask::ShowFile(path.clone()));
        }
        return;
    }

    let (title, role) = if page.copy == Copying::Asked {
        go_on(panel.ui, &["read again"], "copy");
        ("Saving a copy", Role::Status)
    } else {
        ("Take a copy", Role::Label)
    };
    let words =
        "Your lists, settings and addon prices, in one file. The app can’t read it back in yet.";
    let button = Button::new("Export my data")
        .known_as(id("copy"))
        .at_least(WIDE);
    let about = (title, words);
    let [export] = choice(panel, look::LINE, role, about, [button], is_small);
    let mut is_wanted = parts::is_pressed(&export);
    let mut is_elsewhere = downloads.is_none();
    if let Copying::Failed { folder, why } = &page.copy {
        let (what, label, key) = match folder {
            Some(folder) => {
                let what = format!("Couldn’t save the copy in {}.", name(folder));
                (what, "Choose a folder", "choose")
            }
            None => {
                let what = "Couldn’t read your saved data.".into();
                (what, "Try again", "read again")
            }
        };
        let words = format!("{what} {}", reason(why));
        let button = Button::new(label).known_as(id(key));
        let button = panel.warning(&words, Some(button));
        panel.gap(12.0);
        if button.is_some_and(|button| parts::is_pressed(&button)) {
            is_wanted = true;
            is_elsewhere |= folder.is_some();
        }
    }
    if is_wanted && page.copy != Copying::Asked {
        match downloads.filter(|_| !is_elsewhere) {
            Some(downloads) => {
                page.copy = Copying::Asked;
                let order = Order::Export(downloads.into());
                state.asks.push(Ask::Order(order));
            }
            // The user can also close the picker, and then there's no answer to wait for
            None => state.asks.push(Ask::ChooseCopyFolder),
        }
    }
}

fn delete(panel: &mut Flow, state: &mut State) {
    let (is_small, page) = (state.is_small, &mut state.privacy);
    let everything = |key| {
        let button = Button::remove("Delete everything");
        button.known_as(id(key)).at_least(WIDE)
    };
    let mut is_sure = false;
    if let Deleting::Asking | Deleting::Asked = &page.delete {
        go_on(panel.ui, &["delete"], "keep");
        go_on(panel.ui, &["delete again"], "sure");
        let about = (
            "Delete everything?",
            "This can’t be undone. Prices can come back from your addon. Your lists and settings can’t.",
        );
        // The safe one is where the button was that led here
        let keep = Button::new("Keep my data")
            .known_as(id("keep"))
            .at_least(WIDE);
        let (role, buttons) = (Role::Alert, [everything("sure"), keep]);
        let [sure, keep] = choice(panel, look::ROW_LINE, role, about, buttons, is_small);
        if page.delete != Deleting::Asked {
            is_sure = parts::is_pressed(&sure);
            if parts::is_pressed(&keep) {
                page.delete = Deleting::Nothing;
            }
        }
    } else {
        go_on(panel.ui, &["keep"], "delete");
        let about = (
            "Delete everything",
            "Removes the app’s file. The game’s folder and your addons stay as they are.",
        );
        let (role, buttons) = (Role::Label, [everything("delete")]);
        let [ask] = choice(panel, look::ROW_LINE, role, about, buttons, is_small);
        if let Deleting::Failed { is_in_use, why } = &page.delete {
            go_on(panel.ui, &["sure"], "delete again");
            let next = if *is_in_use {
                " Close that, then try again."
            } else {
                ""
            };
            let words = format!("Couldn’t delete the app’s file. {}{next}", reason(why));
            let button = Button::new("Try again").known_as(id("delete again"));
            let button = panel.warning(&words, Some(button));
            panel.gap(12.0);
            is_sure = button.is_some_and(|button| parts::is_pressed(&button));
        }
        if parts::is_pressed(&ask) {
            (page.delete, page.is_talking) = (Deleting::Asking, true);
        }
    }
    if is_sure {
        page.delete = Deleting::Asked;
        state.asks.push(Ask::Order(Order::DeleteEverything));
    }
}

fn leaves_alone(page: &mut Flow) {
    page.panel(|panel| {
        panel.head("What it leaves alone", "");
        panel.line(look::LINE);
        panel.gap(12.0);
        for (n, words) in [
            "Addon files can also hold the names of characters, sellers and guilds, and what you own and sold. The app skips all of it.",
            "It only reads the game’s folder. It never changes anything in it, and never touches the running game.",
        ]
        .into_iter()
        .enumerate()
        {
            if n > 0 {
                panel.gap(12.0);
            }
            panel.text(look::BODY, look::TEXT_SOFT, words, Role::Label);
        }
        panel.gap(14.0);
    });
}

/// What every page shows after everything was deleted, until the user decides what's next
pub fn deleted(ui: &mut Ui, space: Rect, state: &mut State) {
    go_on(ui, &["sure", "delete again"], "start");
    let inside = space.shrink2(vec2(40.0, 30.0));
    let mut page = Flow::new(ui, inside);
    let words =
        "The app’s file is gone from this computer. Nothing is read again until you choose.";
    page.title("Everything’s deleted", words);
    page.gap(18.0);
    let at = pos2(inside.left(), page.y);
    let start = Button::main("Start fresh").known_as(id("start"));
    let start = start.show(page.ui, at);
    if parts::is_pressed(&start) {
        state.asks.push(Ask::Order(Order::StartFresh));
        state.go_to(Tab::Dashboard, None);
    }
    let at = pos2(start.rect.right() + 8.0, page.y);
    let close = Button::new("Close the app").known_as(id("close"));
    if parts::is_pressed(&close.show(page.ui, at)) {
        page.ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
}
