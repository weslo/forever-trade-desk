//! The Settings page: the watchlist, the hidden items, where prices come from, and where the flags start. What the user
//! changes counts at once.

use std::mem;

use eframe::egui::{Align, Color32, Event, Id, Rangef, Rect, Response, Role, Ui, Vec2, pos2, vec2};

use super::facts::{self, Facts, with_name};
use super::fields::{self, Field};
use super::flow::{self, Flow, INSIDE};
use super::look::{self, Type};
use super::parts::{self, BUTTON_HEIGHT, Button};
use super::search::{self, Search};
use super::{Ask, State, Tab, page};
use crate::clock::Clock;
use crate::dashboard::Item;
use crate::desk::{Finder, Order, Settings, View};
use crate::market::Source;
use crate::signals::{Flag, Threshold, Thresholds, WEEK};
use crate::watch::{self, Game};
use crate::words::{money, number_of, tenths};

/// The height of an item, and of a flag
const ROW_HEIGHT: f32 = 42.0;

/// What the app says to a folder without the game
pub const WRONG_FOLDER: &str =
    "World of Warcraft: Forever isn’t in that folder. Pick the one called World of Warcraft.";

/// What the user did on the page, until they leave it
pub struct Page {
    /// The items that were on the watchlist since the page opened. One that isn't any more stays, without its star, so
    /// a wrong click can be taken back.
    rows: Vec<Row>,
    pub add: Search,
    /// What's in the field of a threshold, as long as it has the keyboard. It doesn't have to be a number.
    typed: Option<(Limit, String)>,
    /// The thresholds that the user picked, until the desk has them. The next change goes by these, so a quick one
    /// doesn't undo the one before.
    picked: Option<Thresholds>,
    is_new: bool,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            rows: vec![],
            add: Search::by(Finder::Watchlist),
            typed: None,
            picked: None,
            is_new: true,
        }
    }
}

struct Row {
    id: u32,
    name: String,
    /// What the window knew about the item, if it isn't on the dashboard any more
    last: Option<Item>,
}

impl Page {
    /// Forgets what the user did here. What they picked still counts, also if the desk doesn't have it yet.
    pub fn leave(&mut self) {
        *self = Self {
            picked: self.picked,
            ..Self::default()
        };
    }

    /// Goes on with a new view, and keeps the prices of the items on the page that it doesn't have any more. `old` is the
    /// view before, if it was of the same market.
    pub fn keep(&mut self, old: Option<&View>, new: &View) {
        let has = new.settings.as_ref().map(|settings| settings.thresholds);
        self.picked = self.picked.filter(|_| has.is_some() && has != self.picked);
        for row in &mut self.rows {
            let has_item = new.item(row.id).is_some();
            let last = old.filter(|_| !has_item).and_then(|old| {
                let last = old.item(row.id).cloned();
                last.or_else(|| row.last.take())
            });
            row.last = last;
        }
    }
}

/// One of the numbers that the user can change
#[derive(Clone, Copy, Debug, PartialEq)]
enum Limit {
    Trend,
    Many,
}

impl Limit {
    const ALL: [Self; 2] = [Self::Trend, Self::Many];

    fn flags(self) -> &'static [Flag] {
        match self {
            Self::Trend => &[Flag::Falling, Flag::Rising],
            Self::Many => &[Flag::ManyListed],
        }
    }

    /// What a screen reader calls its field
    fn name(self) -> &'static str {
        match self {
            Self::Trend => "Falling and Rising: percent the fair price moved in 7 days",
            Self::Many => "Many listed: times the usual number",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Trend => "% in 7 days",
            Self::Many => "× usual",
        }
    }

    fn of(self, thresholds: &mut Thresholds) -> &mut Threshold {
        match self {
            Self::Trend => &mut thresholds.trend,
            Self::Many => &mut thresholds.many,
        }
    }

    /// The number in its field
    fn words(self, number: i64) -> String {
        match self {
            Self::Trend => number.to_string(),
            Self::Many => tenths(number),
        }
    }

    /// Takes out what can't be in a number.
    fn clean(self, text: &mut String) {
        let mut has_point = self == Self::Trend;
        *text = text.replace(',', ".");
        text.retain(|letter| {
            letter.is_ascii_digit() || letter == '.' && !mem::replace(&mut has_point, true)
        });
    }

    /// It's nothing if the field is empty or has a 0.
    fn number(self, text: &str) -> Option<i64> {
        let number = match self {
            Self::Trend => text.parse().ok()?,
            Self::Many => {
                let (whole, rest) = text.split_once('.').unwrap_or((text, ""));
                let whole: i64 = whole.parse().unwrap_or_default();
                let tenth = rest.chars().next().and_then(|digit| digit.to_digit(10));
                whole * 10 + i64::from(tenth.unwrap_or_default())
            }
        };
        (number > 0).then_some(number)
    }
}

/// What egui knows the box by that turns a flag on and off
fn flag_id(limit: Limit) -> Id {
    Id::unique(("flag is on", limit.name()))
}

/// The same, for the box that leaves out a source
fn source_id(source: Source) -> Id {
    Id::unique(("source is on", source.name()))
}

/// What other pages lead to here
#[derive(Clone, Copy)]
pub enum Part {
    Sources,
    Thresholds,
}

/// Opens the page for one of its parts. From the keyboard, it goes on there. `control` is what was pressed.
pub fn open_at(part: Part, control: &Response, state: &mut State) {
    let to = match part {
        Part::Sources => watch::sources().next().map(source_id),
        Part::Thresholds => Some(flag_id(Limit::Trend)),
    };
    if let Some(to) = to {
        parts::go_on_from(control, to);
    }
    state.go_to(Tab::Settings, parts::way_back(control));
}

/// What the page is about
struct Shown<'a> {
    view: &'a View,
    settings: &'a Settings,
    thresholds: Thresholds,
    /// Without prices, there are none.
    facts: Option<&'a Facts<'a>>,
    clock: &'a Clock,
}

/// `space` is everything between the top bar and the status line, or under a notice. `above` is how far down the page
/// starts there. Without the saved data there's nothing to change, and a notice says why.
pub fn show(
    ui: &mut Ui,
    space: Rect,
    above: f32,
    view: &View,
    facts: Option<&Facts>,
    clock: &Clock,
    state: &mut State,
) {
    let Some(settings) = &view.settings else {
        return;
    };
    let shown = Shown {
        view,
        settings,
        thresholds: state.settings.picked.unwrap_or(settings.thresholds),
        facts,
        clock,
    };
    let title = ("Settings", "Changes are saved as you make them.");
    let is_new = mem::take(&mut state.settings.is_new);
    flow::page(ui, "settings", space, above, is_new, title, |page| {
        let mut left = page.half(false);
        watchlist(&mut left, &shown, state);
        left.gap(super::GAP);
        hidden(&mut left, &shown, state);
        let left = left.y;
        let mut right = page.half(true);
        sources(&mut right, &shown, state);
        right.gap(super::GAP);
        signals(&mut right, &shown, state);
        page.y = left.max(right.y);
    });
}

fn watchlist(page: &mut Flow, shown: &Shown, state: &mut State) {
    let mut rows = mem::take(&mut state.settings.rows);
    for (id, name) in &shown.settings.watched {
        match rows.iter_mut().find(|row| row.id == *id) {
            Some(row) => row.name.clone_from(name),
            None => rows.push(Row {
                id: *id,
                name: name.clone(),
                last: None,
            }),
        }
    }
    page.panel(|panel| {
        let words = "The items you star. They come first on the dashboard.";
        panel.head("Watchlist", words);
        panel.line(look::LINE);
        for row in &rows {
            watched(panel, row, shown, state);
        }
        if rows.is_empty() {
            panel.gap(9.0);
            let words = "Nothing yet. Star an item, or add one here.";
            panel.text(look::BODY, look::TEXT_SOFT, words, Role::Label);
            panel.gap(9.0);
            panel.line(look::ROW_LINE);
        }
        panel.gap(12.0);
        let field = panel.row(32.0).shrink2(vec2(INSIDE, 0.0));
        search::add_field(panel.ui, field, shown.view, state);
        panel.gap(14.0);
    });
    state.settings.rows = rows;
}

/// An item that's on the watchlist, or was until just now
fn watched(panel: &mut Flow, row: &Row, shown: &Shown, state: &mut State) {
    let place = panel.row(ROW_HEIGHT);
    let ui = &*panel.ui;
    let painter = ui.painter();
    let bottom = place.bottom() - 1.0;
    parts::line(painter, place.x_range(), bottom, look::ROW_LINE);
    let y = place.top() + 20.5;
    let middle = place.top()..=place.top() + 41.0;

    let is_watched = shown.settings.watched.iter().any(|(id, _)| *id == row.id);
    let (order, words) = if is_watched {
        (Order::StopWatching(row.id), "Stop watching")
    } else {
        (Order::Watch(row.id), "Watch")
    };
    let corner = pos2(place.left() + 11.0, place.top() + 5.0);
    let star = Rect::from_min_size(corner, Vec2::splat(32.0));
    let id = ui.scope_id().with(("star", row.id));
    let words = format!("{words} {}", row.name);
    let star = parts::control(ui, id, star, Role::Button, &words);
    if parts::is_pressed(&star) {
        state.asks.push(Ask::Order(order));
    }
    let line = if is_watched || star.hovered() {
        look::GOLD_VALUE
    } else {
        look::OUTLINE
    };
    parts::star(painter, pos2(star.rect.center().x, y), is_watched, line);
    parts::focus_ring(ui, &star, true);

    let item = shown.view.item(row.id).or(row.last.as_ref());
    let mut right = place.right() - INSIDE;
    if let Some((style, mut color, words)) = item.and_then(price) {
        if !is_watched {
            color = look::TEXT_MUTED;
        }
        let words = parts::text(painter, pos2(right, y), Align::Max, style, color, &words);
        right = words.left() - 14.0;
        if let (Some(item), Some(facts)) = (item, shown.facts) {
            let place = Rect::from_x_y_ranges(words.x_range(), middle.clone());
            state.hover.explain_on(ui, place, || facts.price(item));
        }
    }
    let color = if is_watched {
        look::TEXT_STRONG
    } else {
        look::TEXT_MUTED
    };
    let name = Rect::from_x_y_ranges(star.rect.right() + 4.0..=right, middle);
    let of = ("watchlist", row.id, &*row.name);
    show_name(ui, name, color, of, item, shown, state);
}

/// What an item costs now. When nobody is selling it, there's no flag here to say so.
fn price(item: &Item) -> Option<(Type, Color32, String)> {
    if let Some(price) = item.numbers.price_now() {
        return Some((look::NUMBER, look::GOLD_VALUE, money(price)));
    }
    let is_gone = item.flags.contains(&Flag::NoneListed);
    let words = Flag::NoneListed.name().into();
    is_gone.then_some((look::BODY_BOLD, look::TEXT_MUTED, words))
}

/// The name of an item, which opens its page. Without prices, there's none. `list` is where it is, because an item that
/// was just hidden is still on the watchlist too.
fn show_name(
    ui: &Ui,
    place: Rect,
    color: Color32,
    (list, id, name): (&str, u32, &str),
    item: Option<&Item>,
    shown: &Shown,
    state: &mut State,
) {
    let painter = ui.painter();
    let at = pos2(place.left(), place.top() + 20.5);
    let is_cut_off = parts::text_within(painter, at, place.width(), look::ITEM, color, name);
    let Some(facts) = shown.facts else {
        return parts::say(ui, (list, id), place, Role::Label, name);
    };
    let words = item.map_or_else(|| name.into(), search::name);
    let control_id = ui.scope_id().with((list, id));
    let control = parts::control(ui, control_id, place, Role::Link, &words);
    if control.hovered() {
        let width = parts::width(painter, look::ITEM, name).min(place.width());
        let text = at - vec2(0.0, look::ITEM.line / 2.0);
        let text = Rect::from_min_size(text, vec2(width, look::ITEM.line));
        parts::underline(painter, text, look::ITEM, color);
    }
    if parts::is_pressed(&control) {
        page::open_from(ui, id, &control, state);
    }
    if is_cut_off {
        let details = || facts::named(name, id);
        state.hover.explain_on(ui, place, details);
    }
    let details = match item {
        Some(item) => Some(with_name(facts.price(item), item)),
        None => is_cut_off.then(|| facts::named(name, id)),
    };
    if let Some(details) = details
        && state.hover.has_keyboard(ui, &control)
    {
        state.hover.explain(place, Align::Max, details);
    }
    parts::focus_ring(ui, &control, true);
}

fn hidden(page: &mut Flow, shown: &Shown, state: &mut State) {
    let items = &shown.settings.hidden;
    page.panel(|panel| {
        panel.head("Hidden from the dashboard", "");
        panel.line(look::LINE);
        for n in 0..items.len() {
            hidden_item(panel, n, shown, state);
        }
        if items.is_empty() {
            panel.gap(10.0);
            let words = "Nothing is hidden.";
            panel.text(look::BODY, look::TEXT_SOFT, words, Role::Label);
            panel.gap(10.0);
        }
        panel.gap(2.0);
    });
}

fn hidden_item(panel: &mut Flow, n: usize, shown: &Shown, state: &mut State) {
    let items = &shown.settings.hidden;
    let (id, name) = &items[n];
    let place = panel.row(ROW_HEIGHT);
    let ui = &*panel.ui;
    let painter = ui.painter();
    if n + 1 < items.len() {
        let bottom = place.bottom() - 1.0;
        parts::line(painter, place.x_range(), bottom, look::ROW_LINE);
    }
    let words = format!("Show {name} on the dashboard again");
    let button = |id, words| Button::toggle("show again", "Show again", words).about(id);
    let show = button(*id, &words);
    let left = place.right() - INSIDE - show.width(painter);
    let x = place.left() + INSIDE..=left - 14.0;
    let words_place = Rect::from_x_y_ranges(x, place.top()..=place.top() + 41.0);
    let (color, item) = (look::TEXT_STRONG, shown.view.item(*id));
    let of = ("hidden", *id, &**name);
    show_name(ui, words_place, color, of, item, shown, state);
    let show = show.show(ui, pos2(left, place.top() + 5.0));
    if parts::is_pressed(&show) {
        state.asks.push(Ask::Order(Order::Unhide(*id)));
        // This row is gone in a moment, so the keyboard goes on to the next one, or to the one before
        let next = items.get(n + 1).or_else(|| items.get(n.checked_sub(1)?));
        let to = next.map(|(id, _)| button(*id, "").id(ui));
        let to = to.unwrap_or_else(|| search::id(Finder::Watchlist));
        parts::go_on_from(&show, to);
    }
}

fn sources(page: &mut Flow, shown: &Shown, state: &mut State) {
    page.panel(|panel| {
        let words = "New prices come in by themselves. Untick a source to leave it out.";
        panel.head("Where prices come from", words);
        panel.line(look::LINE);
        for source in watch::sources() {
            show_source(panel, source, shown, state);
        }
        if watch::sources().all(|source| shown.settings.left_out.contains(&source)) {
            panel.gap(10.0);
            let words = "No source is on, so prices won’t update.";
            panel.warning(words, None);
            panel.gap(10.0);
            panel.line(look::ROW_LINE);
        }
        folder(panel, shown, state);
    });
}

/// A source that can be left out
fn show_source(panel: &mut Flow, source: Source, shown: &Shown, state: &mut State) {
    let place = panel.row(59.0);
    let ui = &*panel.ui;
    let painter = ui.painter();
    let bottom = place.bottom() - 1.0;
    parts::line(painter, place.x_range(), bottom, look::ROW_LINE);
    let is_left_out = shown.settings.left_out.contains(&source);
    let status = &shown.view.status;
    let last = status.updates.iter().find(|update| update.source == source);
    let news = match last {
        _ if is_left_out => "Left out".into(),
        Some(last) => {
            let prices = number_of(last.prices, "price");
            let when = shown.clock.when(last.time);
            let today = if shown.clock.is_today(last.time) {
                " today"
            } else {
                ""
            };
            format!("{prices}, read {when}{today}")
        }
        None if status.installed.contains(&source) => "No prices yet".into(),
        None => match status.game {
            // It's still looking
            Game::Unknown => "No prices yet".into(),
            Game::Missing => "Needs the game’s folder".into(),
            Game::Found { .. } => "Not installed".into(),
        },
    };
    let (name, use_for) = (source.name(), "The price right now");

    let x = place.x_range().shrink(INSIDE);
    let label = Rect::from_x_y_ranges(x, place.top() + 8.0..=place.top() + 50.0);
    let words = format!("{name}. {use_for}. {news}");
    let id = source_id(source);
    let corner = label.min + vec2(0.0, 2.0);
    let control = fields::checkbox(ui, id, label, corner, &words, !is_left_out);
    if parts::is_pressed(&control) {
        let order = Order::LeaveOut(source, !is_left_out);
        state.asks.push(Ask::Order(order));
    }
    let (left, top) = (label.left() + 28.0, label.top());
    let at = pos2(left, top + 11.0);
    let (bold, strong) = (look::BODY_BOLD, look::TEXT_STRONG);
    parts::text(painter, at, Align::Min, bold, strong, name);
    let (style, muted) = (look::CONTROL, look::TEXT_MUTED);
    let at = pos2(label.right(), top + 12.0);
    parts::text(painter, at, Align::Max, style, muted, use_for);
    let at = pos2(left, top + 32.0);
    parts::text(painter, at, Align::Min, style, look::TEXT_SOFT, &news);
}

/// Where the game is, and the answer if the user picks a folder without it
fn folder(panel: &mut Flow, shown: &Shown, state: &mut State) {
    let (words, path, label) = match &shown.view.status.game {
        Game::Unknown => ("Game folder", String::new(), "Change"),
        Game::Missing => ("Game folder", "Not found".into(), "Choose the folder"),
        Game::Found { folder, is_picked } => {
            let words = if *is_picked {
                "Game folder, picked by you"
            } else {
                "Game folder, found automatically"
            };
            (words, folder.display().to_string(), "Change")
        }
    };
    let name = if label == "Change" {
        "Change the game’s folder"
    } else {
        "Choose the game’s folder"
    };
    let button = Button::toggle("folder", label, name);
    let left = panel.x.max - INSIDE - button.width(panel.ui.painter());
    panel.gap(11.0);
    let top = panel.y;
    let mut about = Flow {
        ui: &mut *panel.ui,
        x: Rangef::new(panel.x.min, left - 14.0 + INSIDE),
        y: top,
        side: INSIDE,
    };
    about.text(look::CONTROL, look::TEXT_MUTED, words, Role::Label);
    if path.is_empty() {
        about.gap(look::BODY.line);
    } else {
        // A long one goes on in the next line
        about.text(look::BODY, look::TEXT, &path, Role::Label);
    }
    panel.y = about.y;
    let middle = f32::midpoint(top, panel.y);
    let button = button.show(panel.ui, pos2(left, middle - BUTTON_HEIGHT / 2.0));
    if parts::is_pressed(&button) {
        state.choose_folder();
    }
    panel.gap(13.0);
    if state.is_wrong_folder {
        panel.warning(WRONG_FOLDER, None);
        panel.gap(13.0);
    }
}

fn signals(page: &mut Flow, shown: &Shown, state: &mut State) {
    page.panel(|panel| {
        let top = panel.y;
        let words = "A flag shows when a number passes its threshold.";
        panel.head("Signals", words);
        let is_off = shown.thresholds == Thresholds::default();
        let reset = Button::new("Reset").off_if(is_off);
        let left = panel.x.max - INSIDE - reset.width(panel.ui.painter());
        let reset = reset.show(panel.ui, pos2(left, top + 14.0));
        if parts::is_pressed(&reset) {
            set_thresholds(Thresholds::default(), state);
            // There's nothing left to do for this button
            parts::go_on_from(&reset, flag_id(Limit::Trend));
        }
        if !is_off {
            state.hover.explain_control(panel.ui, &reset, facts::reset);
        }
        panel.line(look::LINE);
        for limit in Limit::ALL {
            threshold(panel, limit, shown, state);
        }
    });
}

fn set_thresholds(thresholds: Thresholds, state: &mut State) {
    state.settings.picked = Some(thresholds);
    let order = Order::SetThresholds(thresholds);
    state.asks.push(Ask::Order(order));
}

/// One or two flags: if they're on, where they start, and how many items have one now
fn threshold(panel: &mut Flow, limit: Limit, shown: &Shown, state: &mut State) {
    let place = panel.row(ROW_HEIGHT);
    let ui = &mut *panel.ui;
    if Some(&limit) != Limit::ALL.last() {
        let bottom = place.bottom() - 1.0;
        parts::line(ui.painter(), place.x_range(), bottom, look::ROW_LINE);
    }
    let y = place.top() + 21.0;
    let left = place.left() + INSIDE;
    let mut thresholds = shown.thresholds;
    let Threshold { number, is_on } = *limit.of(&mut thresholds);

    let label = Rect::from_min_size(pos2(left, y - 16.0), vec2(176.0, 32.0));
    let names: Vec<_> = limit.flags().iter().map(|flag| flag.name()).collect();
    let corner = pos2(left, y - 9.0);
    let words = names.join(" and ");
    let control = fields::checkbox(ui, flag_id(limit), label, corner, &words, is_on);
    if parts::is_pressed(&control) {
        limit.of(&mut thresholds).is_on = !is_on;
        set_thresholds(thresholds, state);
    }
    let mut at = pos2(left + 28.0, y);
    for name in &names {
        at.x = parts::flag(ui.painter(), at, name, false).right() + 10.0;
    }

    // An empty field shows the one that counts then
    let number = limit.words(number);
    let field = Field {
        id: Id::unique(("threshold", limit.name())),
        name: limit.name(),
        hint: &number,
        style: look::BODY_BOLD,
        color: look::GOLD_VALUE,
        sides: [11.0, 11.0],
        end: Align::Max,
        most_letters: 3,
    };
    let rect = Rect::from_min_size(pos2(left + 186.0, y - 16.0), vec2(52.0, 32.0));
    if is_on {
        edit(ui, rect, &field, limit, thresholds, state);
    } else {
        field.show_off(ui, rect, &number);
    }
    let painter = ui.painter();
    let at = pos2(rect.right() + 10.0, y);
    parts::text(
        painter,
        at,
        Align::Min,
        look::BODY,
        look::TEXT_SOFT,
        limit.unit(),
    );

    let (style, muted) = (look::CONTROL, look::TEXT_MUTED);
    let at = pos2(place.right() - INSIDE, y);
    let show = |words: &str| parts::text(painter, at, Align::Max, style, muted, words);
    let id = ("how many", limit.name());
    match shown.facts {
        _ if !is_on => parts::say(ui, id, show("Off"), Role::Label, "Off"),
        None => {}
        Some(facts) if facts.dashboard.days < WEEK => {
            let words = format!("From day {WEEK}");
            parts::say(ui, id, show(&words), Role::Label, &words);
        }
        Some(facts) => {
            let details = facts.now(limit.flags());
            let words = details.title.clone();
            let place = show(&words);
            if details.lines.is_empty() {
                parts::say(ui, id, place, Role::Label, &words);
            } else {
                let hover = &mut state.hover;
                parts::explained(ui, id, place, &words, hover, || details.clone());
            }
        }
    }
}

/// The field of a threshold. Each number counts as soon as it's there, and the one that the app started with does while
/// there's none.
fn edit(
    ui: &mut Ui,
    rect: Rect,
    field: &Field,
    limit: Limit,
    mut thresholds: Thresholds,
    state: &mut State,
) -> Response {
    let typed = &mut state.settings.typed;
    let typed = typed.take_if(|(other, _)| *other == limit);
    let typed = typed.filter(|_| parts::is_focused(ui.ctx(), field.id));
    let mut is_typed = typed.is_some();
    let number = limit.of(&mut thresholds).number;
    let mut text = typed.map_or_else(|| limit.words(number), |(_, text)| text);
    if parts::is_focused(ui.ctx(), field.id) {
        // What can't be in a number does nothing. It would take the place of what's selected, or move the cursor.
        ui.input_mut(|input| {
            for event in &mut input.events {
                if let Event::Text(typed) | Event::Paste(typed) = event {
                    limit.clean(typed);
                }
            }
        });
    }
    let control = field.show(ui, rect, &mut text, false);
    if control.changed() {
        is_typed = true;
        limit.clean(&mut text);
        let start = limit.of(&mut Thresholds::default()).number;
        limit.of(&mut thresholds).number = limit.number(&text).unwrap_or(start);
        set_thresholds(thresholds, state);
    }
    if is_typed {
        state.settings.typed = Some((limit, text));
    }
    control
}
