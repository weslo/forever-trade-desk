//! Uses the window like people do, but without a screen: with the pointer, with the keyboard, and through what it tells
//! a screen reader.

mod details;
mod drawing;
mod finding;
mod item_page;
mod page_drawing;
mod privacy;
mod settings;
mod tabs;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui::accesskit::{
    Action, ActionData, ActionRequest, AriaCurrent, Live, NodeId, Toggled, TreeId,
};
use eframe::egui::epaint::{ClippedShape, RectShape, TextShape};
use eframe::egui::{
    FullOutput, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand, PointerButton, Pos2,
    Rangef, RawInput, Role, Shape, Stroke, TouchPhase, ViewportCommand, ViewportId,
};

use super::*;
use crate::dashboard::{Dashboard, Item};
use crate::desk::{Gone, Settings};
use crate::market::{Kind, Market, Source};
use crate::signals::{Numbers, Threshold, Thresholds};
use crate::storage::{self, Files, KnownMarket, Now, Saved, Update};
use crate::watch::{Game, Problem, Status};

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
/// The market's newest day, when it was scanned, and what time it is. Shortly after noon UTC, all of these are on the
/// same date in every time zone.
const TODAY: i64 = 20_815;
const SCANNED: i64 = TODAY * DAY + 12 * HOUR + 5 * 60;
const NOW: i64 = SCANNED + 12 * 60;
/// The scan before it, which was the last one to look for an item that nobody has ever sold
const LOOKED: i64 = SCANNED - HOUR;

/// Where the user keeps what they download
const DOWNLOADS: &str = "secret/Downloads";

const BIG: Vec2 = vec2(1280.0, 900.0);
const SMALL: Vec2 = SMALLEST;

// The items of the made-up market, the busiest first
const FALLING: u32 = 1;
const RISING: u32 = 2;
const MANY: u32 = 3;
const GONE: u32 = 4;
const DOUBTED: u32 = 5;
const NEW: u32 = 6;
const STEADY: u32 = 7;
const CHEAP: u32 = 8;
/// These two aren't among the busiest. Nobody ever saw the last one.
const WATCHED: u32 = 9;
const UNSEEN: u32 = 10;

fn name(item: u32) -> &'static str {
    [
        "Falling Leaf",
        "Rising Bread",
        "Many Buttons",
        "Gone Fishing Rod",
        "Doubtful Gem",
        "new Hat",
        "Steady Table",
        "Cheap Trick",
        "Watched Pot",
        "Unseen Dagger",
    ][item as usize - 1]
}

/// What an item cost some days ago, in copper, and how many were listed
fn price(item: u32, ago: i64) -> Option<(i64, u32)> {
    let is_last_week = ago < 7;
    Some(match item {
        FALLING if ago == 0 => (500_000, 400),
        FALLING if is_last_week => (500_000, 100),
        FALLING => (1_000_000, 100),
        RISING if is_last_week => (900_000, 100),
        RISING => (600_000, 100),
        MANY if ago == 0 => (300_000, 520),
        MANY => (300_000, 100),
        GONE if ago < 2 => return None,
        GONE => (200_000, 90),
        DOUBTED => (100_000, 100),
        NEW if ago > 2 => return None,
        NEW => (90_000, 100),
        STEADY => (80_000 + ago * 40, 100),
        CHEAP if ago == 0 => (50_000, 100),
        CHEAP => (70_000, 100),
        WATCHED => (840, 40),
        _ => return None,
    })
}

/// A price from ForeverTrading's scan some days ago
fn scanned(item: u32, ago: i64, (price, listed): (i64, u32)) -> Saved {
    Saved {
        item,
        time: SCANNED - ago * DAY,
        kind: Kind::Seen,
        quantity: Some(listed),
        price,
        source: Source::ForeverTrading,
    }
}

/// Undermine only says the day
fn by_day(item: u32, ago: i64, price: (i64, u32)) -> Saved {
    Saved {
        time: (TODAY - ago) * DAY + DAY - 1,
        kind: Kind::Daily,
        source: Source::Undermine,
        ..scanned(item, ago, price)
    }
}

/// A made-up market with prices from the last days. Undermine has all but the last one.
fn dashboard(days: i64, price: impl Fn(u32, i64) -> Option<(i64, u32)>) -> Dashboard {
    dashboard_of(days, |id, ago| {
        let saved = if ago == 0 { scanned } else { by_day };
        Some(saved(id, ago, price(id, ago)?))
    })
}

fn dashboard_of(days: i64, saved: impl Fn(u32, i64) -> Option<Saved>) -> Dashboard {
    let items = (FALLING..=UNSEEN).map(|id| {
        let daily: Vec<_> = (0..days).rev().filter_map(|ago| saved(id, ago)).collect();
        let now = daily.last().map(|last| Now {
            item: id,
            state: match id {
                GONE => storage::State::Gone,
                DOUBTED => storage::State::Doubted {
                    since: SCANNED - 3 * 60,
                },
                _ => storage::State::Listed,
            },
            source: Source::ForeverTrading,
            time: SCANNED,
            quantity: if id == GONE { Some(0) } else { last.quantity },
            prices: vec![*last],
        });
        let numbers = now.as_ref().map(|now| Numbers::new(now, &daily));
        let numbers = numbers.unwrap_or_default();
        Item {
            id,
            name: name(id).into(),
            is_watched: matches!(id, STEADY | WATCHED | UNSEEN),
            is_hidden: false,
            is_key: id < WATCHED,
            now,
            daily,
            levels: None,
            flags: numbers.flags(&Thresholds::default()),
            numbers,
        }
    });
    let items: Vec<_> = items.collect();
    let last = items.iter().filter_map(|item| item.daily.last());
    let looks = last.filter(|price| price.day() == TODAY && price.kind != Kind::Daily);
    let looks = looks.map(Saved::dated);
    Dashboard {
        market: market("eu-normal-alliance"),
        newest: SCANNED,
        last_look: looks.max(),
        first_day: TODAY - days + 1,
        today: TODAY,
        days: days.min(30) as usize,
        items,
        scans: vec![(Source::ForeverTrading, SCANNED)],
        thresholds: Thresholds::default(),
    }
}

/// The same items, but this one never had a price that's kept
fn never_sold(mut market: Dashboard, id: u32) -> Dashboard {
    let item = market.items.iter_mut().find(|item| item.id == id).unwrap();
    item.daily.clear();
    let now = item.now.as_mut().unwrap();
    now.prices.clear();
    now.time = LOOKED;
    item.numbers = Numbers::new(now, &[]);
    item.flags = item.numbers.flags(&Thresholds::default());
    market
}

/// The same prices, but all from more than a year ago, so their dates have a year
fn long_ago(mut market: Dashboard) -> Dashboard {
    const AGO: i64 = 400;
    let back = |time: &mut i64| *time -= AGO * DAY;
    market.first_day -= AGO;
    market.today -= AGO;
    back(&mut market.newest);
    market.last_look.iter_mut().for_each(back);
    market.scans.iter_mut().for_each(|(_, time)| back(time));
    for item in &mut market.items {
        item.daily
            .iter_mut()
            .for_each(|price| back(&mut price.time));
        if let Some(now) = &mut item.now {
            back(&mut now.time);
            now.prices
                .iter_mut()
                .for_each(|price| back(&mut price.time));
            if let storage::State::Doubted { since } = &mut now.state {
                back(since);
            }
        }
    }
    market
}

fn market(name: &str) -> Market {
    Market::named(name).unwrap()
}

fn view(days: i64) -> View {
    view_of(dashboard(days, price))
}

fn view_of(dashboard: Dashboard) -> View {
    let known = |name, newest| KnownMarket {
        market: market(name),
        sources: vec![Source::ForeverTrading],
        newest,
    };
    let update = Update {
        source: Source::ForeverTrading,
        time: SCANNED + 6 * 60,
        prices: 7412,
    };
    let older = Update {
        source: Source::Undermine,
        time: SCANNED,
        prices: 100,
    };
    let status = Status {
        game: found(),
        installed: vec![Source::ForeverTrading],
        files_read: 1,
        updates: vec![update, older],
        ..Status::default()
    };
    let watched = dashboard.items.iter().filter(|item| item.is_watched);
    let settings = Settings {
        watched: watched.map(|item| (item.id, item.name.clone())).collect(),
        ..Settings::default()
    };
    View {
        status,
        markets: vec![
            known("us-pvp-horde", SCANNED - DAY),
            known("eu-normal-alliance", SCANNED),
            known("eu-normal-horde", SCANNED - 2 * DAY),
        ],
        dashboard: Some(Arc::new(dashboard)),
        settings: Some(settings),
        files: Files {
            count: 1,
            size: 6_200_000,
        },
        ..View::default()
    }
}

fn found() -> Game {
    Game::Found {
        folder: "_forever_".into(),
        is_picked: false,
    }
}

/// An item that the user just took out of the table
fn without(id: u32, is_hidden: bool) -> View {
    let mut view = view(40);
    let items = &mut Arc::make_mut(view.dashboard.as_mut().unwrap()).items;
    let place = items.iter().position(|item| item.id == id).unwrap();
    view.gone = Some(Gone {
        item: items.remove(place),
        place,
        is_hidden,
    });
    view
}

/// The keys that go with a letter in a shortcut, on any computer
fn ctrl() -> Modifiers {
    Modifiers::CTRL.plus(Modifiers::COMMAND)
}

fn full_drive() -> Problem {
    Problem::Storage {
        is_full: true,
        why: "database or disk is full".into(),
    }
}

fn damaged() -> Problem {
    Problem::Storage {
        is_full: false,
        why: "It's damaged.".into(),
    }
}

fn no_access() -> Problem {
    Problem::Folder {
        why: "Access is denied. (os error 5)".into(),
    }
}

fn bad_file(is_too_big: bool) -> Problem {
    Problem::File {
        source: Source::ForeverTrading,
        is_too_big,
        why: "It's 312 MB, and the limit is 200 MB.".into(),
        path: "secret/account".into(),
    }
}

/// Something that the window can show
#[derive(Clone, Default)]
struct Case {
    view: View,
    tab: Tab,
    /// The item whose page is open
    page: Option<u32>,
    /// What the user pressed
    pressed: &'static [&'static str],
    /// What came of it
    answer: Option<Answer>,
    /// What the user typed into the search, or into the page's own field for finding an item
    typed: &'static str,
    /// Some words that have to be there. After a "!", it's words that can't be.
    words: &'static [&'static str],
}

/// Everything that the window can show
fn states() -> Vec<Case> {
    let dashboards = dashboards().into_iter().map(|(view, words)| Case {
        view,
        words,
        ..Case::default()
    });
    dashboards
        .chain(item_page::pages())
        .chain(finding::searches())
        .chain(settings::pages())
        .chain(privacy::pages())
        .collect()
}

/// The window without an item's page, and without a search
fn dashboards() -> Vec<(View, &'static [&'static str])> {
    let without_prices = |status| View {
        status,
        ..View::default()
    };
    let missing = Status {
        game: Game::Missing,
        ..Status::default()
    };
    let nothing_yet = Status {
        game: found(),
        ..Status::default()
    };
    let with = |days, problems: Vec<Problem>| {
        let mut view = view(days);
        view.status.problems = problems;
        view
    };
    let cannot_open = |problem| View {
        problem: Some(problem),
        ..without_prices(nothing_yet.clone())
    };
    let mut nothing_watched = view(40);
    for item in &mut Arc::make_mut(nothing_watched.dashboard.as_mut().unwrap()).items {
        item.is_watched = false;
    }
    let mut nothing_special = view(40);
    for item in &mut Arc::make_mut(nothing_special.dashboard.as_mut().unwrap()).items {
        item.flags.clear();
    }
    let mut first_scan = view(1);
    for item in &mut Arc::make_mut(first_scan.dashboard.as_mut().unwrap()).items {
        item.is_watched = false;
    }
    let mut nothing_busy = view(40);
    let items = &mut Arc::make_mut(nothing_busy.dashboard.as_mut().unwrap()).items;
    items.retain(|item| item.is_watched);
    items.iter_mut().for_each(|item| item.is_key = false);
    let mut no_items = view(3);
    let items = &mut Arc::make_mut(no_items.dashboard.as_mut().unwrap()).items;
    items.clear();
    let mut old = view(40);
    Arc::make_mut(old.dashboard.as_mut().unwrap()).newest = NOW - 3 * DAY;
    let mut long_names = view(40);
    for item in &mut Arc::make_mut(long_names.dashboard.as_mut().unwrap()).items {
        item.name = format!("{} With a Name That Is Too Long for Every Place", item.name);
    }
    // Three names are at the top of the chart, and three at its bottom
    let crowded = view_of(dashboard(40, |item, ago| {
        let times = [2, 2, 2, 1, 1][(item as usize - 1).min(4)];
        let price = if ago == 0 { 1000 * times } else { 1000 };
        Some((
            if item > 5 && ago == 0 {
                price / 2
            } else {
                price
            },
            100,
        ))
    }));
    vec![
        // Until the first view is there, and until the app has looked for the game
        (View::default(), &["Forever Trade Desk", "!Can’t find"]),
        (
            without_prices(missing),
            &[
                "Can’t find World of Warcraft: Forever",
                "Choose the folder",
                "No game folder yet",
            ],
        ),
        (
            without_prices(nothing_yet.clone()),
            &[
                "No prices yet",
                "Install ForeverTrading.",
                "Get ForeverTrading",
                "Found the game",
            ],
        ),
        (
            without_prices(Status {
                installed: vec![Source::ForeverTrading],
                ..nothing_yet.clone()
            }),
            &["No prices yet", "ForeverTrading is installed."],
        ),
        (
            without_prices(Status {
                reading: Some(Source::ForeverTrading),
                ..nothing_yet.clone()
            }),
            &["Reading new prices from ForeverTrading"],
        ),
        (
            first_scan,
            &[
                "Days of prices: 1",
                "Day 1 of 7",
                "From day 7",
                "From day 2",
                "!Watchlist",
                "!Busiest items",
            ],
        ),
        (
            view(1),
            &[
                "Watchlist",
                "Busiest items",
                "From day 2",
                "!Day on the chart",
            ],
        ),
        (
            view(2),
            &["Day 2 of 7", "Days in the normal price: 2 of 30"],
        ),
        (
            view(6),
            &[
                "Day 6 of 7",
                "From day 7",
                "Built-in list of 8, until day 7",
                "!7 days",
                "!Within 5%",
                "!From day 2",
            ],
        ),
        (
            view(7),
            &[
                "Within 5%: 7",
                "3 of 10 items",
                "8 busiest, busiest first",
                "!From day",
                "!Day 7",
            ],
        ),
        (view(40), &["Signals", "Middle of all 8: 0%"]),
        (view(400), &["Signals"]),
        (nothing_watched, &["Star an item to add it here."]),
        (nothing_special, &["0 of 10 items", "Many listed: 3× usual"]),
        (
            nothing_busy,
            &[
                "Middle of all 0: –",
                "Open the auction house in the game and let it scan. Then type /reload",
                "!Star an item",
                "!0 busiest",
            ],
        ),
        (
            no_items,
            &[
                "Star an item to add it here.",
                "Open the auction house",
                "!Built-in list",
            ],
        ),
        (
            view_of(never_sold(dashboard(40, price), GONE)),
            &["Gone Fishing Rod. None listed. Listed: 0. ForeverTrading "],
        ),
        (
            view_of(never_sold(dashboard(3, price), DOUBTED)),
            &["Doubtful Gem. Signal: Doubted. Doubted low price: Today, "],
        ),
        (without(RISING, true), &["Rising Bread is hidden", "Undo"]),
        (
            without(WATCHED, false),
            &["Watched Pot isn’t watched any more", "Undo"],
        ),
        (
            with(40, vec![bad_file(false)]),
            &["Can’t read ForeverTrading’s file. ", "Show the file"],
        ),
        (
            with(3, vec![no_access(), bad_file(true)]),
            &["Can’t look in the game’s folder. Access is denied. Check that "],
        ),
        (
            with(1, vec![bad_file(true)]),
            &["ForeverTrading’s file is too big to read. It’s 312 MB"],
        ),
        (
            with(40, vec![full_drive()]),
            &["The drive is full. ", "Try again"],
        ),
        (
            cannot_open(damaged()),
            &[
                "Can’t open your saved data. It’s damaged. ",
                "Use a new file",
                "!No prices yet",
            ],
        ),
        (
            cannot_open(full_drive()),
            &["The drive is full. ", "!No prices yet"],
        ),
        (old, &["These prices are 3 days old. ", "Not now"]),
        (long_names, &["Watch Falling Leaf With a Name"]),
        (crowded, &["Above normal: 3", "Below normal: 3"]),
        (
            view(1),
            &["Found the game and ForeverTrading. Read 7,412 prices"],
        ),
        (without_game(1), &["Read 7,412 prices from ForeverTrading"]),
        (without_game(40), &["Read 7,412 prices from ForeverTrading"]),
    ]
}

fn without_game(days: i64) -> View {
    let mut view = view(days);
    view.status.game = Game::Missing;
    view
}

/// Something in the window, as a screen reader knows it
#[derive(Clone, Debug)]
struct Thing {
    id: NodeId,
    name: String,
    value: String,
    rect: Rect,
    /// If the keyboard can get there
    is_reachable: bool,
    /// If something happens when it's pressed
    is_button: bool,
    /// If it's the chosen one
    is_on: bool,
    /// If it leads to the page that's open
    is_current: bool,
    role: Role,
    /// How a screen reader reads it out by itself when it changes
    live: Option<Live>,
}

/// What's written somewhere, and where
type Text = (String, Rect);

struct Screen {
    ctx: Context,
    window: Window,
    size: Vec2,
    scale: f32,
    /// If the window gets the keys
    is_in_front: bool,
    /// What the window last showed
    output: FullOutput,
    /// What it asked for since it was opened, what it copied, and if it's closing
    asks: Vec<Ask>,
    copied: Vec<String>,
    is_closed: bool,
}

impl Screen {
    fn new(view: View) -> Self {
        Self::of_size(BIG, view)
    }

    fn of_size(size: Vec2, view: View) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut screen = Self {
            window: Window::new(&ctx, Clock::stopped(NOW), Some(DOWNLOADS.into())),
            ctx,
            size,
            scale: 1.0,
            is_in_front: true,
            output: FullOutput::default(),
            asks: vec![],
            copied: vec![],
            is_closed: false,
        };
        screen.open(view);
        screen
    }

    /// Starts again with something else to show. That's faster than a new one, which has to load the fonts.
    fn open(&mut self, view: View) {
        self.window.state = State::default();
        self.window.set(view);
        self.ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
            // How far each list was scrolled
            memory.data.clear();
        });
        self.asks.clear();
        self.copied.clear();
        self.is_closed = false;
        // egui only knows where things are after the first one
        self.draw(vec![Event::PointerGone]);
        self.draw(vec![]);
    }

    /// Shows something else in the same window, such as after new prices.
    fn set(&mut self, view: View) {
        self.window.set(view);
        self.draw(vec![]);
        self.settle();
    }

    fn open_case(&mut self, case: &Case) {
        self.open(case.view.clone());
        self.go_to(case.tab);
        if let Some(item) = case.page {
            self.open_page(item);
        }
        for name in case.pressed {
            // It can be out of sight
            self.assist(Action::Click, self.thing(name).id, None);
            self.settle();
        }
        if let Some(answer) = &case.answer {
            self.answer(answer.clone());
        }
        if !case.typed.is_empty() {
            if case.tab == Tab::Settings && case.page.is_none() {
                self.focus_on(settings::ADD);
                self.type_in(case.typed);
            } else {
                self.find(case.typed);
            }
        }
        self.asks.clear();
    }

    /// Opens one of the pages in the bar at the top, like a click does.
    fn go_to(&mut self, tab: Tab) {
        self.window.state.go_to(tab, None);
        self.draw(vec![]);
        self.settle();
    }

    fn answer(&mut self, answer: Answer) {
        self.window.answer(answer);
        self.draw(vec![]);
        self.settle();
    }

    /// Opens an item's page, wherever its row is.
    fn open_page(&mut self, item: u32) {
        page::open(&self.ctx, item, None, &mut self.window.state);
        self.draw(vec![]);
        self.settle();
    }

    /// Goes to the search with its key, and types something.
    fn find(&mut self, text: &str) {
        self.press_with(ctrl(), Key::F);
        self.type_in(text);
    }

    fn type_in(&mut self, text: &str) {
        self.draw(vec![Event::Text(text.into())]);
        self.settle();
    }

    fn draw(&mut self, events: Vec<Event>) {
        let mut input = RawInput {
            screen_rect: Some(self.inside()),
            events,
            focused: self.is_in_front,
            ..RawInput::default()
        };
        let window = input.viewports.entry(ViewportId::ROOT).or_default();
        window.native_pixels_per_point = Some(self.scale);
        let mut output = self.ctx.run_ui(input, |ui| self.window.show(ui));
        output.textures_delta.clear();
        for command in &output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.copied.push(text.clone());
            }
        }
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        self.is_closed |= commands.contains(&ViewportCommand::Close);
        self.output = output;
        self.asks.extend(self.window.asks());
    }

    /// The whole window. If everything in it is larger, it has less room.
    fn inside(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size / self.ctx.zoom_factor())
    }

    /// Goes to another window, such as the game's, and comes back.
    fn go_away(&mut self) {
        for is_in_front in [false, true] {
            self.is_in_front = is_in_front;
            self.draw(vec![Event::WindowFocused(is_in_front)]);
            self.settle();
        }
    }

    fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
    }

    /// Holds a key down for a while.
    fn hold(&mut self, key: Key) {
        for pressed in [true, true, true, true, false] {
            self.draw(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            self.settle();
        }
    }

    fn press_with(&mut self, modifiers: Modifiers, key: Key) {
        let press = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.draw(vec![Event::ModifiersChanged(modifiers), press(true)]);
        let up = Event::ModifiersChanged(Modifiers::NONE);
        self.draw(vec![press(false), up]);
        self.settle();
    }

    /// Draws as long as egui wants one more, like the app does.
    fn settle(&mut self) {
        let mut times = 0;
        while !self.is_idle() {
            self.draw(vec![]);
            times += 1;
            assert!(times < 5, "it never stops");
        }
    }

    fn is_idle(&self) -> bool {
        self.output.viewport_output[&ViewportId::ROOT].repaint_delay == Duration::MAX
    }

    fn point(&mut self, at: Pos2) {
        self.draw(vec![Event::PointerMoved(at)]);
        self.draw(vec![]);
    }

    /// Turns the wheel, and lets the pointer rest.
    fn scroll(&mut self, by: f32) {
        self.draw(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, by),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }]);
        // It's smooth
        for _ in 0..60 {
            self.draw(vec![]);
        }
        assert!(self.is_idle());
    }

    fn click(&mut self, at: Pos2, button: PointerButton) {
        self.point(at);
        self.click_here(at, button);
    }

    /// The pointer is there already. Right after another click, it's the second one of a double click.
    fn click_here(&mut self, at: Pos2, button: PointerButton) {
        for pressed in [true, false] {
            self.draw(vec![Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.draw(vec![]);
    }

    fn click_on(&mut self, name: &str) {
        self.click(self.thing(name).rect.center(), PointerButton::Primary);
    }

    /// The same, but after a while. So it's never the second one of a double click.
    fn then_click_on(&mut self, name: &str) {
        (0..30).for_each(|_| self.draw(vec![]));
        self.click_on(name);
    }

    /// Everything in the window
    fn things(&self) -> Vec<Thing> {
        let tree = self.output.platform_output.accesskit_update.as_ref();
        let nodes = tree.unwrap().nodes.iter();
        // People know a scroll bar by what it is, and the text in a field by the field
        let without_name = [
            Role::Window,
            Role::GenericContainer,
            Role::ScrollBar,
            Role::TextRun,
        ];
        let nodes = nodes.filter(|(_, node)| !without_name.contains(&node.role()));
        let things = nodes.map(|(id, node)| {
            let bounds = node.bounds().unwrap_or_default();
            let (min, max) = ((bounds.x0, bounds.y0), (bounds.x1, bounds.y1));
            let corner = |(x, y): (f64, f64)| pos2(x as f32, y as f32);
            let value = node.value().unwrap_or_default();
            Thing {
                id: *id,
                // The words of a label are its value
                name: node.label().unwrap_or(value).into(),
                value: value.into(),
                rect: Rect::from_min_max(corner(min), corner(max)),
                is_reachable: node.supports_action(Action::Focus),
                is_button: matches!(node.role(), Role::Button | Role::MenuItem | Role::CheckBox)
                    && !node.is_disabled(),
                is_on: node.toggled() == Some(Toggled::True),
                is_current: node.aria_current() == Some(AriaCurrent::Page),
                role: node.role(),
                live: node.live(),
            }
        });
        things.collect()
    }

    /// The thing with this name, or else the first one with a name that starts like this
    fn thing(&self, name: &str) -> Thing {
        let things = self.things();
        // A button can be called like the text beside it
        let same = || things.iter().filter(|thing| thing.name == name);
        let same = same().find(|thing| thing.is_button).or(same().next());
        let found = same.or_else(|| things.iter().find(|thing| thing.name.starts_with(name)));
        let names: Vec<_> = things.iter().map(|thing| &thing.name).collect();
        found
            .unwrap_or_else(|| panic!("no {name:?} in {names:#?}"))
            .clone()
    }

    /// The names of everything, in the order that a screen reader goes through it
    fn read_out(&self) -> Vec<&str> {
        let tree = self.output.platform_output.accesskit_update.as_ref();
        let tree = tree.unwrap();
        let mut names = vec![];
        let mut next = vec![tree.tree.as_ref().unwrap().root];
        while let Some(id) = next.pop() {
            let (_, node) = tree.nodes.iter().find(|(other, _)| *other == id).unwrap();
            names.extend(node.label().or(node.value()));
            next.extend(node.children().iter().rev());
        }
        names
    }

    fn has(&self, name: &str) -> bool {
        self.things()
            .iter()
            .any(|thing| thing.name.starts_with(name))
    }

    /// What has the keyboard
    fn focus(&self) -> Option<Thing> {
        let focus = self.output.platform_output.accesskit_update.as_ref()?.focus;
        self.things().into_iter().find(|thing| thing.id == focus)
    }

    /// If there's a ring around something or just inside, and nothing of it is cut off
    fn has_ring(&self, thing: &Thing) -> bool {
        self.shapes().into_iter().any(|(clip, shape)| match shape {
            Shape::Rect(ring) if ring.stroke == Stroke::new(2.0, look::FOCUS) => {
                let (ring, place) = (ring.rect, thing.rect);
                let is_there = if thing.role == Role::CheckBox {
                    // It's only around the box, not around its label
                    ring.size() == vec2(22.0, 22.0) && place.expand(2.0).contains_rect(ring)
                } else {
                    ring == place || ring == place.expand(2.0)
                };
                let painted = shape.visual_bounding_rect();
                is_there && clip.expand(0.5).contains_rect(painted)
            }
            _ => false,
        })
    }

    /// Does what a screen reader asks for. It takes one frame.
    fn assist(&mut self, action: Action, target_node: NodeId, data: Option<ActionData>) {
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data,
        };
        self.draw(vec![Event::AccessKitActionRequest(request)]);
    }

    fn focus_on(&mut self, name: &str) {
        let id = self.thing(name).id;
        // The keyboard test shows that people can get there too
        self.assist(Action::Focus, id, None);
        self.draw(vec![]);
        assert_eq!(self.focus().map(|focus| focus.id), Some(id), "{name}");
    }

    /// Goes on with the Tab key until it's there.
    fn tab_to(&mut self, name: &str) -> Thing {
        for _ in 0..200 {
            self.press(Key::Tab);
            if let Some(thing) = self.focus().filter(|thing| thing.name.starts_with(name)) {
                return thing;
            }
        }
        panic!("the keyboard can't get to {name:?}");
    }

    /// The star of an item in the table. It says where the row is.
    fn star(&self, item: u32) -> Option<Rect> {
        let (watch, stop) = (
            format!("Watch {}", name(item)),
            format!("Stop watching {}", name(item)),
        );
        let mut things = self.things().into_iter();
        let star = things.find(|thing| {
            thing.is_button && (thing.name.starts_with(&watch) || thing.name.starts_with(&stop))
        });
        star.map(|star| star.rect)
    }

    /// The items in the table, from top to bottom
    fn items(&self) -> Vec<u32> {
        let items = FALLING..=UNSEEN;
        let mut found: Vec<_> = items
            .filter_map(|id| Some((self.star(id)?.top() as i32, id)))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// Where an item's number is in the table
    fn cell(&self, item: u32, column: &str) -> Pos2 {
        let (texts, _) = self.layers();
        let head = texts.iter().rev().find(|(text, _)| text == column);
        let (_, head) = head.unwrap_or_else(|| panic!("no {column:?} in the table"));
        pos2(head.center().x, self.star(item).unwrap().center().y)
    }

    /// Everything that's painted, from back to front, and where each is cut off
    fn shapes(&self) -> Vec<(Rect, &Shape)> {
        fn add<'a>(clip: Rect, shape: &'a Shape, shapes: &mut Vec<(Rect, &'a Shape)>) {
            match shape {
                Shape::Vec(group) => group.iter().for_each(|shape| add(clip, shape, shapes)),
                _ => shapes.push((clip, shape)),
            }
        }
        let mut shapes = vec![];
        for ClippedShape {
            clip_rect, shape, ..
        } in &self.output.shapes
        {
            add(*clip_rect, shape, &mut shapes);
        }
        shapes
    }

    /// Every text on the screen that isn't cut off, with its place and its order: details and menus come later
    fn texts(&self) -> Vec<Text> {
        texts_in(&self.shapes())
    }

    fn shows(&self, words: &str) -> bool {
        self.texts().iter().any(|(text, _)| text == words)
    }

    /// What's painted of the window itself, and what's on top of it: the hover details, or a menu
    fn painted(&self) -> [Vec<(Rect, &Shape)>; 2] {
        let mut shapes = self.shapes();
        // The status line is painted after the rest of the window
        let status = self.inside().bottom() - STATUS_HEIGHT;
        let is_status =
            |shape: &(Rect, &Shape)| text_in(shape).is_some_and(|(_, rect)| rect.top() > status);
        let last = shapes.iter().rposition(is_status);
        let on_top = shapes.split_off(last.map_or(shapes.len(), |last| last + 1));
        [shapes, on_top]
    }

    /// The texts of both
    fn layers(&self) -> (Vec<Text>, Vec<Text>) {
        self.painted().map(|shapes| texts_in(&shapes)).into()
    }

    fn on_top(&self) -> Vec<String> {
        self.layers().1.into_iter().map(|(text, _)| text).collect()
    }

    /// The hover details in one line: the title, the numbers with their labels, and the source
    fn details(&self) -> String {
        let (_, texts) = self.layers();
        let mut details = String::new();
        let mut last = Rect::NOTHING;
        for (text, place) in texts {
            // A number is at the right side of its label
            let is_number = place.left() > last.right() && place.center().y - last.center().y < 6.0;
            details += match (details.is_empty(), is_number) {
                (true, _) => "",
                (_, true) => ": ",
                _ => ", ",
            };
            details += &text;
            last = place;
        }
        details
    }
}

/// Checks everything that the window can show, with a few windows at once.
fn in_every_state(size: Vec2, scale: f32, check: impl Fn(&mut Screen, &Case) + Sync) {
    let (states, check) = (states(), &check);
    thread::scope(|threads| {
        for states in states.chunks(7) {
            threads.spawn(move || {
                let mut screen = Screen::of_size(size, View::default());
                screen.scale = scale;
                for case in states {
                    screen.open_case(case);
                    check(&mut screen, case);
                }
            });
        }
    });
}

#[test]
fn every_state_says_what_it_should() {
    for size in [BIG, SMALL] {
        in_every_state(size, 1.0, |screen, case| {
            for words in case.words {
                match words.strip_prefix('!') {
                    Some(words) => assert!(!screen.has(words), "{words}"),
                    None => drop(screen.thing(words)),
                }
            }
            // The account's name can be in the path of a file
            let is_secret = |words: &String| words.contains("secret");
            assert!(!screen.things().iter().any(|thing| is_secret(&thing.name)));
            assert!(!screen.texts().iter().any(|(text, _)| is_secret(text)));
        });
    }
}

/// A text with its place, if it isn't cut off
fn text_in((clip, shape): &(Rect, &Shape)) -> Option<Text> {
    let Shape::Text(TextShape { pos, galley, .. }) = shape else {
        return None;
    };
    let rect = galley.mesh_bounds.translate(pos.to_vec2()).intersect(*clip);
    rect.is_positive().then(|| (galley.text().into(), rect))
}

fn texts_in(shapes: &[(Rect, &Shape)]) -> Vec<Text> {
    shapes.iter().filter_map(text_in).collect()
}

/// Checks that the window has room for each text, and that its menu does.
fn check_texts(screen: &Screen) {
    for shapes in screen.painted() {
        let texts = texts_in(&shapes);
        // There isn't always something on top
        if !shapes.is_empty() {
            check_room(screen.inside(), &texts);
        }
        check_edges(&shapes, &texts);
    }
}

/// Checks that no text crosses the edge of a box. Every button, field and panel is in one.
fn check_edges(shapes: &[(Rect, &Shape)], texts: &[Text]) {
    for (clip, shape) in shapes {
        let Shape::Rect(RectShape { rect, stroke, .. }) = shape else {
            continue;
        };
        if stroke.width == 0.0 || stroke.color == look::FOCUS {
            continue;
        }
        let rect = rect.intersect(*clip);
        for (text, place) in texts {
            let both = rect.intersect(*place);
            let is_outside = both.width() <= 1.0 || both.height() <= 1.0;
            let is_inside = rect.expand(1.0).contains_rect(*place);
            assert!(
                is_outside || is_inside,
                "{text:?} at {place:?} crosses the edge of {rect:?}"
            );
        }
    }
}

fn check_room(window: Rect, texts: &[Text]) {
    assert!(!texts.is_empty());
    for (n, (text, rect)) in texts.iter().enumerate() {
        assert!(window.contains_rect(*rect), "{text:?} sticks out");
        for (other, place) in &texts[n + 1..] {
            let both = rect.intersect(*place);
            let is_covered = both.width() > 1.0 && both.height() > 1.0;
            assert!(
                !is_covered,
                "{text:?} and {other:?} at {rect:?}, {window:?}"
            );
        }
    }
}

#[test]
fn no_text_covers_another() {
    for (size, scale) in [
        (BIG, 1.0),
        (BIG, 1.5),
        (SMALL, 1.0),
        (SMALL, 1.25),
        (vec2(1920.0, 1080.0), 1.0),
    ] {
        in_every_state(size, scale, |screen, _| {
            for key in [Key::Num1, Key::Num2, Key::Num3] {
                screen.press(key);
                check_texts(screen);
            }
        });
    }
}

#[test]
fn the_keyboard_gets_everywhere_and_everything_has_a_name() {
    let window = Rect::from_min_size(Pos2::ZERO, SMALL);
    in_every_state(SMALL, 1.0, |screen, _| {
        // The menu of the search closes when the keyboard goes on
        for thing in screen.things() {
            assert!(!thing.name.is_empty(), "{thing:?}");
        }
        let mut reached = BTreeSet::new();
        loop {
            screen.press(Key::Tab);
            let Some(focus) = screen.focus() else {
                break;
            };
            if !reached.insert(focus.id) {
                break;
            }
            // Lists scroll to it, and it has a ring
            assert!(window.contains_rect(focus.rect), "{focus:?}");
            assert!(screen.has_ring(&focus), "{focus:?}");
        }
        for thing in screen.things() {
            assert!(!thing.name.is_empty(), "{thing:?}");
            let can_be_used = thing.is_reachable || thing.is_button;
            assert_eq!(can_be_used, reached.contains(&thing.id), "{thing:?}");
        }
        // It's the same way back
        for _ in &reached {
            screen.press_with(Modifiers::SHIFT, Key::Tab);
            let focus = screen.focus().unwrap();
            assert!(reached.contains(&focus.id));
            assert!(screen.has_ring(&focus), "{focus:?}");
        }
    });
}

#[test]
fn every_button_works_with_the_keyboard() {
    let mut screen = Screen::new(View::default());
    let mut kinds = BTreeSet::new();
    for case in states() {
        screen.open_case(&case);
        // The ones in the menu of the search have their own keys
        let is_it = |thing: &Thing| thing.is_button && thing.is_reachable;
        for thing in screen.things().into_iter().filter(is_it) {
            // One star is like another
            let kind = match thing.name.split_once(' ') {
                Some((star @ ("Watch" | "Stop"), _)) => star.into(),
                _ => thing.name.clone(),
            };
            let is_chosen = thing.is_on && thing.role != Role::CheckBox;
            if is_chosen || !kinds.insert(kind) {
                continue;
            }
            for key in [Key::Enter, Key::Space] {
                screen.open_case(&case);
                screen.focus_on(&thing.name);
                let before = screen.things();
                screen.press(key);
                let has_changed = format!("{:?}", screen.things()) != format!("{before:?}");
                let has_asked = !screen.asks.is_empty() || screen.is_closed;
                assert!(has_changed || has_asked, "{thing:?} {key:?}");
            }
        }
    }
    let found = [
        "Back to the dashboard",
        "Change the game’s folder",
        "Choose a folder",
        "Choose the folder",
        "Choose the game’s folder",
        "Close the app",
        "Compared to fair",
        "Delete everything",
        "Export my data",
        "Fair price",
        "Falling and Rising",
        "ForeverTrading. The price right now. Left out",
        "Get ForeverTrading",
        "Hide from the dashboard",
        "Item",
        "Keep my data",
        "Listed",
        "Many listed",
        "Market: EU Normal, Alliance. Change market",
        "Not now",
        "Open Settings",
        "Open the folder",
        "Price",
        "Reset",
        "Show Rising Bread on the dashboard again",
        "Show it",
        "Show on the dashboard",
        "Show the file",
        "Signal",
        "Start fresh",
        "Stop",
        "Try again",
        "Undo",
        "Use a new file",
        "Watch",
    ];
    let is_missing = |kind: &&str| !kinds.contains(*kind);
    assert_eq!(found.iter().find(|kind| is_missing(kind)), None);
}

/// The first line is the title, and the last one says where it's from.
#[test]
fn every_number_in_the_table_has_its_details() {
    let clock = Clock::stopped(NOW);
    let day = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let undermine = "Undermine, busiest hour each day";
    let mut screen = Screen::new(view(40));
    for (item, column, expected) in [
        (
            STEADY,
            "Price",
            format!("8g 00s, Fair price: 8g 00s, Normal price: 8g 05s, {scan}"),
        ),
        (
            FALLING,
            "Fair price",
            format!(
                "Fair price 50g 00s, Middle of: 3 days, {}: 50g 00s, {}: 50g 00s, {}: 50g 00s, 7 days ago: 100g, {undermine}",
                day(3),
                day(2),
                day(1)
            ),
        ),
        (
            NEW,
            "Fair price",
            format!(
                "Fair price 9g 00s, Middle of: 2 days, {}: 9g 00s, {}: 9g 00s, {undermine}",
                day(2),
                day(1)
            ),
        ),
        (
            CHEAP,
            "Compared to fair",
            format!("29% below fair, Price now: 5g 00s, Fair price: 7g 00s, {scan}"),
        ),
        (
            RISING,
            "Last 30 days",
            format!(
                "50% above normal, Price now: 90g 00s, Normal price: 60g 00s, 30-day low: 60g 00s, 30-day high: 90g 00s, {scan}"
            ),
        ),
        (
            CHEAP,
            "30-day change",
            format!(
                "−29% in 30 days, {}: 7g 00s, Today: 5g 00s, Then: Undermine. Now: ForeverTrading",
                day(29)
            ),
        ),
        (
            WATCHED,
            "Listed",
            format!(
                "40 listed, Usually listed: 40, Compared to usual: 1.0×, Many listed at: 3×, {scan}"
            ),
        ),
        // Every flag
        (
            GONE,
            "Signal",
            format!(
                "None listed, Last price: 20g 00s, Fair price then: 20g 00s, Usually listed: 90, Undermine, last listed on {}",
                day(2)
            ),
        ),
        (
            FALLING,
            "Signal",
            format!(
                "Falling, Fair price now: 50g 00s, 7 days ago: 100g, Change: −50%, Threshold: −20%, Undermine, to {}",
                day(1)
            ),
        ),
        (
            RISING,
            "Signal",
            format!(
                "Rising, Fair price now: 90g 00s, 7 days ago: 60g 00s, Change: +50%, Threshold: +20%, Undermine, to {}",
                day(1)
            ),
        ),
        (
            MANY,
            "Signal",
            format!(
                "Many listed, Listed: 520, Usually listed: 100, Compared to usual: 5.2×, Threshold: 3×, {scan}"
            ),
        ),
        (
            DOUBTED,
            "Signal",
            format!(
                "Doubted, Low price first seen: Today, {}, Price in use: 10g 00s, Settled by: The next price, {scan}",
                clock.time(SCANNED - 3 * 60)
            ),
        ),
        (
            NEW,
            "Signal",
            format!("3 of 7 days, Days of prices: 3, Signals need: 7, {scan}"),
        ),
        (
            CHEAP,
            "Signal",
            format!("No signal, Compared to fair: −29%, Fair price, 7 days: 0%, {scan}"),
        ),
        // Nobody is selling this one, so its own columns say when that was different
        (
            GONE,
            "Last 30 days",
            format!(
                "None listed, Last price: 20g 00s, Normal price: 20g 00s, Undermine, last listed on {}",
                day(2)
            ),
        ),
        (
            GONE,
            "Listed",
            format!(
                "0 listed, Usually listed: 90, Compared to usual: 0×, Many listed at: 3×, {scan}"
            ),
        ),
    ] {
        screen.point(screen.cell(item, column));
        assert_eq!(screen.details(), expected, "{column} of {}", name(item));
    }

    // Where there's no number, the flag says why
    for (item, columns) in [
        (
            GONE,
            &["Price", "Compared to fair", "30-day change"] as &[_],
        ),
        (NEW, &["30-day change"]),
        (
            UNSEEN,
            &[
                "Price",
                "Fair price",
                "Compared to fair",
                "Last 30 days",
                "30-day change",
                "Listed",
            ],
        ),
    ] {
        screen.point(screen.cell(item, "Signal"));
        let flag = screen.details();
        for column in columns {
            screen.point(screen.cell(item, column));
            assert_eq!(screen.details(), flag, "{column} of {}", name(item));
        }
    }
}

#[test]
fn the_rest_of_the_numbers_have_their_details_too() {
    let clock = Clock::stopped(NOW);
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let sources = "Past days: Undermine. Today: ForeverTrading";
    let normal = format!(
        "Normal price, Middle of: Last 30 days, Blue: Below normal, Coral: Above normal, {sources}"
    );
    let middle = format!(
        "Same as normal, Middle of: 8 items, 7 days ago: 0%, 30 days ago: 0%, Normal price: Middle of 30 days, {sources}"
    );
    let spread = format!(
        "8 items compared to normal, More than 5% below: 2, Within 5%: 5, More than 5% above: 1, {scan}"
    );
    let thresholds = "Thresholds, Falling, Rising: 20% in 7 days, Many listed: 3× usual, Change them in Settings";
    let keys = "Days shown, Keys: 1, 2 and 3, Normal is always the last 30 days";
    let mut screen = Screen::new(view(40));
    for (thing, expected) in [
        ("Key commodities compared to normal", &normal),
        ("Middle of all 8: 0%", &middle),
        ("7 days ago: 0%", &middle),
        ("Below normal: 2", &spread),
        ("Within 5%: 5", &spread),
        ("Above normal: 1", &spread),
        ("90 days", &keys.into()),
        ("Thresholds. ", &thresholds.into()),
    ] {
        screen.point(screen.thing(thing).rect.center());
        assert_eq!(&screen.details(), expected, "{thing}");
    }
    // The keyboard needs that one the most
    for days in ["7 days", "30 days", "90 days"] {
        screen.tab_to(days);
        assert_eq!(screen.details(), keys, "{days}");
    }

    // The list of signals and the names beside the chart say the same as the table
    for (item, column) in [
        (GONE, "Signal"),
        (FALLING, "Signal"),
        (RISING, "Signal"),
        (MANY, "Signal"),
        (RISING, "Last 30 days"),
        (CHEAP, "Last 30 days"),
    ] {
        screen.point(screen.cell(item, column));
        let expected = screen.details();
        let (texts, _) = screen.layers();
        let mut places = texts.iter().filter(|(text, _)| text == name(item));
        let place = places.find(|(_, place)| {
            let is_signal = place.left() > 780.0;
            place.top() < 430.0 && is_signal == (column == "Signal")
        });
        screen.point(place.unwrap().1.center());
        assert_eq!(screen.details(), expected, "{}", name(item));
    }
}

#[test]
fn the_table_can_be_sorted_both_ways() {
    let mut screen = Screen::new(view(40));
    let busiest = vec![
        STEADY, WATCHED, UNSEEN, FALLING, RISING, MANY, GONE, DOUBTED, NEW, CHEAP,
    ];
    assert_eq!(screen.items(), busiest);
    // The watchlist stays above the rest, and what has no number stays last
    for (column, order, once, twice) in [
        (
            "Item",
            "by name",
            [
                STEADY, UNSEEN, WATCHED, CHEAP, DOUBTED, FALLING, GONE, MANY, NEW, RISING,
            ],
            [
                WATCHED, UNSEEN, STEADY, RISING, NEW, MANY, GONE, FALLING, DOUBTED, CHEAP,
            ],
        ),
        (
            "Signal",
            "by signal",
            [
                UNSEEN, STEADY, WATCHED, GONE, FALLING, RISING, MANY, DOUBTED, NEW, CHEAP,
            ],
            [
                UNSEEN, STEADY, WATCHED, NEW, DOUBTED, MANY, RISING, FALLING, GONE, CHEAP,
            ],
        ),
        (
            "Price",
            "by price",
            [
                STEADY, WATCHED, UNSEEN, RISING, FALLING, MANY, DOUBTED, NEW, CHEAP, GONE,
            ],
            [
                WATCHED, STEADY, UNSEEN, CHEAP, NEW, DOUBTED, MANY, FALLING, RISING, GONE,
            ],
        ),
        (
            "Fair price",
            "by fair price",
            [
                STEADY, WATCHED, UNSEEN, RISING, FALLING, MANY, GONE, DOUBTED, NEW, CHEAP,
            ],
            [
                WATCHED, STEADY, UNSEEN, CHEAP, NEW, DOUBTED, GONE, MANY, FALLING, RISING,
            ],
        ),
        (
            "Compared to fair",
            "by compared to fair",
            [
                STEADY, WATCHED, UNSEEN, FALLING, RISING, MANY, DOUBTED, NEW, CHEAP, GONE,
            ],
            [
                STEADY, WATCHED, UNSEEN, CHEAP, FALLING, RISING, MANY, DOUBTED, NEW, GONE,
            ],
        ),
        (
            "30-day change",
            "by change",
            [
                WATCHED, STEADY, UNSEEN, RISING, MANY, DOUBTED, CHEAP, FALLING, GONE, NEW,
            ],
            [
                STEADY, WATCHED, UNSEEN, FALLING, CHEAP, MANY, DOUBTED, RISING, GONE, NEW,
            ],
        ),
        (
            "Listed",
            "by listed",
            [
                STEADY, WATCHED, UNSEEN, MANY, FALLING, RISING, DOUBTED, NEW, CHEAP, GONE,
            ],
            [
                WATCHED, STEADY, UNSEEN, GONE, RISING, DOUBTED, NEW, CHEAP, FALLING, MANY,
            ],
        ),
    ] {
        // Names and signals start at the top, and numbers with the largest
        let ways = (", sorted upwards", ", sorted downwards");
        let (first, second) = match column {
            "Item" | "Signal" => ways,
            _ => (ways.1, ways.0),
        };
        let clicks = [
            (order, once.to_vec(), first),
            (order, twice.to_vec(), second),
            ("busiest first", busiest.clone(), ""),
        ];
        for (order, items, way) in clicks {
            screen.click_on(column);
            assert_eq!(screen.items(), items, "{column}, {order}");
            assert!(screen.shows(&format!("8 busiest, {order}")), "{order}");
            assert_eq!(screen.thing(column).name, format!("{column}{way}"));
        }
    }
    // Another column starts in its own way
    screen.click_on("Price");
    screen.click_on("Item");
    assert_eq!(screen.thing("Item").name, "Item, sorted upwards");
}

#[test]
fn the_table_says_how_many_days_it_is_about() {
    let mut screen = Screen::new(View::default());
    for (size, days, key, expected) in [
        (BIG, 1, Key::Num2, ["Last 30 days", "30-day change"]),
        (BIG, 2, Key::Num2, ["Last 2 days", "2-day change"]),
        (BIG, 40, Key::Num1, ["Last 7 days", "7-day change"]),
        (BIG, 40, Key::Num3, ["Last 40 days", "40-day change"]),
        (SMALL, 40, Key::Num1, ["Last 7 days", "Change"]),
    ] {
        screen.size = size;
        screen.open(view(days));
        screen.press(key);
        for words in expected {
            assert!(screen.shows(words), "{size:?}, {days}: {words}");
        }
    }
}

#[test]
fn a_change_is_on_screen_at_once() {
    let mut screen = Screen::new(view(40));
    let seen = |screen: &Screen| format!("{:?} {:?}", screen.things(), screen.texts());
    for name in [
        "7 days",
        "Listed",
        "90 days",
        "Item",
        "Rising Bread. Signal: Rising. ",
        "Back to the dashboard",
        "Rising Bread. Rising. ",
        "Dashboard",
    ] {
        let at = screen.thing(name).rect.center();
        screen.point(at);
        let before = seen(&screen);
        for pressed in [true, false] {
            screen.draw(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        let after = seen(&screen);
        assert_ne!(after, before, "{name}");
        screen.draw(vec![]);
        assert_eq!(seen(&screen), after, "{name}");
    }
    // A page is gone before the user lets go of the key
    screen.open_page(RISING);
    screen.draw(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(screen.has("Signals") && !screen.has("Price levels"));
}

#[test]
fn another_window_can_be_in_front_for_a_while() {
    let mut screen = Screen::new(view(40));
    let rising = "Rising Bread. Signal: Rising. ";
    for (from, keys) in [
        ("Day on the chart", vec![Key::ArrowLeft; 3]),
        ("Market: ", vec![Key::Enter, Key::ArrowDown]),
        (rising, vec![]),
        (rising, vec![Key::Enter]),
    ] {
        screen.open(view(40));
        screen.tab_to(from);
        for key in &keys {
            screen.press(*key);
        }
        let now = |screen: &Screen| (screen.focus().map(|focus| focus.name), screen.texts());
        let before = now(&screen);
        screen.go_away();
        assert_eq!(now(&screen), before, "{from}, {keys:?}");
    }

    // A screen reader can press things then too
    screen.is_in_front = false;
    for (from, to) in [
        ("Market: ", "EU Normal, Alliance"),
        (rising, "Back to the dashboard"),
    ] {
        screen.open(view(40));
        screen.focus_on(from);
        let button = screen.thing(from).id;
        screen.assist(Action::Click, button, None);
        screen.settle();
        assert_eq!(screen.focus().unwrap().name, to);
        screen.press(Key::Escape);
        assert!(screen.focus().unwrap().name.starts_with(from));
    }
}

#[test]
fn the_pointer_or_the_keyboard_decides_whichever_was_used_last() {
    let mut screen = Screen::new(view(40));
    screen.tab_to("Falling Leaf. Signal: ");
    assert!(screen.details().starts_with("Falling Leaf, Signal: "));
    screen.point(screen.cell(CHEAP, "Price"));
    assert!(screen.details().starts_with("5g 00s, "));
    // The pointer is still there, but the keyboard is on the next star
    screen.press(Key::Tab);
    assert_eq!(screen.focus().unwrap().name, "Watch Rising Bread");
    assert_eq!(screen.details(), "");
    screen.press(Key::Tab);
    assert!(screen.details().starts_with("Rising Bread, Signal: "));
    // Now the keyboard is still there, but the pointer isn't on anything
    screen.point(Pos2::ZERO);
    assert_eq!(screen.details(), "");
}

#[test]
fn a_star_changes_the_watchlist() {
    let mut screen = Screen::new(view(40));
    screen.click_on("Watch Falling Leaf");
    screen.click_on("Stop watching Steady Table");
    let orders = [Order::Watch(FALLING), Order::StopWatching(STEADY)];
    assert_eq!(screen.asks, orders.map(Ask::Order));
}

#[test]
fn a_row_has_a_menu() {
    let mut screen = Screen::new(view(40));
    for (item, watch) in [
        (FALLING, ("Watch", Order::Watch(FALLING))),
        (STEADY, ("Stop watching", Order::StopWatching(STEADY))),
    ] {
        for (choice, order) in [
            watch.clone(),
            ("Hide from the dashboard", Order::Hide(item)),
        ] {
            screen.open(view(40));
            screen.click(screen.cell(item, "Listed"), PointerButton::Secondary);
            let choices = [watch.0, "Hide from the dashboard", "Copy the name"];
            assert_eq!(screen.on_top(), choices);
            screen.click_on(choice);
            assert_eq!(screen.asks, [Ask::Order(order)]);
            assert!(!screen.has("Copy the name"));
        }
    }
    // The star is part of the row
    let star = screen.thing("Watch Many Buttons").rect.center();
    screen.click(star, PointerButton::Secondary);
    assert_eq!(screen.on_top()[2], "Copy the name");
    screen.press(Key::Escape);
    assert_eq!(screen.asks, [Ask::Order(Order::Hide(STEADY))]);
    screen.click(screen.cell(MANY, "Item"), PointerButton::Secondary);
    screen.click_on("Copy the name");
    assert_eq!(screen.copied, ["Many Buttons"]);
    assert!(!screen.has("Copy the name"));

    // It's inside the window wherever the click was
    let window = Rect::from_min_size(Pos2::ZERO, SMALL);
    let mut screen = Screen::of_size(SMALL, view(40));
    let lowest_row = pos2(900.0, 590.0);
    screen.click(lowest_row, PointerButton::Secondary);
    assert_eq!(screen.on_top().len(), 3);
    for choice in screen.on_top() {
        assert!(window.contains_rect(screen.thing(&choice).rect), "{choice}");
    }
    // Also if the window gets smaller while it's open
    let mut screen = Screen::new(view(40));
    screen.click(screen.cell(CHEAP, "Listed"), PointerButton::Secondary);
    screen.size = SMALL;
    screen.draw(vec![]);
    for choice in ["Watch", "Hide from the dashboard", "Copy the name"] {
        assert!(window.contains_rect(screen.thing(choice).rect), "{choice}");
    }
}

#[test]
fn a_menu_works_with_the_pointer_and_the_keyboard_at_once() {
    let mut screen = Screen::new(view(40));
    screen.click(screen.cell(FALLING, "Listed"), PointerButton::Secondary);
    let choice = |screen: &Screen| screen.focus().unwrap().name;
    assert_eq!(choice(&screen), "Watch");
    screen.point(screen.thing("Copy the name").rect.center());
    assert_eq!(choice(&screen), "Copy the name");
    // The pointer stays where it is
    screen.press(Key::ArrowUp);
    assert_eq!(choice(&screen), "Hide from the dashboard");
    screen.point(screen.thing("Watch").rect.center());
    assert_eq!(choice(&screen), "Watch");
}

#[test]
fn a_menu_works_with_the_keyboard() {
    let mut screen = Screen::new(view(40));
    let row = screen.tab_to("Falling Leaf. Signal: Falling. Price now: 50g 00s");
    let is_on = |screen: &Screen, name: &str| {
        let focus = screen.focus().unwrap();
        assert_eq!(focus.name, name);
    };
    screen.press(Key::Menu);
    for (key, choice) in [
        (Key::ArrowDown, "Hide from the dashboard"),
        (Key::ArrowDown, "Copy the name"),
        (Key::ArrowDown, "Watch"),
        (Key::ArrowUp, "Copy the name"),
        (Key::ArrowUp, "Hide from the dashboard"),
        (Key::Num1, "Hide from the dashboard"),
    ] {
        screen.press(key);
        is_on(&screen, choice);
    }
    // A key for the window does nothing while it's open
    assert!(screen.has("30-day change"));
    // It closes without doing anything, and the keyboard is where it was
    for key in [Key::Escape, Key::Tab] {
        screen.press(key);
        assert!(!screen.has("Copy the name"));
        is_on(&screen, &row.name);
        screen.press_with(Modifiers::SHIFT, Key::F10);
        is_on(&screen, "Watch");
    }
    assert_eq!(screen.asks, []);
    screen.press(Key::ArrowDown);
    screen.press(Key::Enter);
    assert_eq!(screen.asks, [Ask::Order(Order::Hide(FALLING))]);
    is_on(&screen, &row.name);

    let press = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // The arrow keys can't get out of it sideways, not even for one frame
    screen.press_with(Modifiers::SHIFT, Key::F10);
    for key in [Key::ArrowLeft, Key::ArrowRight] {
        screen.draw(vec![press(key)]);
        is_on(&screen, "Watch");
    }
    // Two keys can be in the same frame
    screen.draw(vec![
        press(Key::ArrowDown),
        press(Key::ArrowDown),
        press(Key::Enter),
    ]);
    assert_eq!(screen.copied, ["Falling Leaf"]);
    // A screen reader picks a choice without going there first
    screen.press_with(Modifiers::SHIFT, Key::F10);
    screen.asks.clear();
    let hide = screen.thing("Hide from the dashboard").id;
    screen.assist(Action::Click, hide, None);
    assert_eq!(screen.asks, [Ask::Order(Order::Hide(FALLING))]);

    // The star has the same one, and gets the keyboard back
    for (modifiers, key) in [(Modifiers::NONE, Key::Menu), (Modifiers::SHIFT, Key::F10)] {
        screen.tab_to("Watch Rising Bread");
        screen.press_with(modifiers, key);
        is_on(&screen, "Watch");
        screen.press(Key::Escape);
        is_on(&screen, "Watch Rising Bread");
    }
}

#[test]
fn the_line_at_the_bottom_says_that_the_game_is_gone() {
    let screen = Screen::new(view(40));
    let words = "Read 7,412 prices from ForeverTrading at ";
    let before = screen.thing(words).name;
    for days in [1, 40] {
        let after = Screen::new(without_game(days)).thing(words).name;
        assert_eq!(after, format!("{before}. Can’t find the game any more"));
    }
}

#[test]
fn a_long_menu_scrolls_to_the_choice() {
    let mut view = view(40);
    let known = view.markets.remove(0);
    let rulesets = ["normal", "pvp", "roleplay", "hardcore"];
    let names = rulesets.iter().flat_map(|rules| {
        let regions = ["us", "eu", "kr", "tw", "cn"];
        regions.map(|region| format!("{region}-{rules}-horde"))
    });
    let markets = names.map(|name| KnownMarket {
        market: Market::named(&name).unwrap(),
        ..known.clone()
    });
    view.markets = markets.collect();
    let mut screen = Screen::of_size(SMALL, view);
    screen.tab_to("Market: ");
    screen.press(Key::Enter);
    let menu = Rect::from_min_size(Pos2::ZERO, SMALL).shrink(8.0);
    for _ in 0..20 {
        let choice = screen.focus().unwrap();
        assert!(menu.contains_rect(choice.rect), "{choice:?}");
        screen.press(Key::ArrowDown);
    }
}

#[test]
fn the_market_can_be_picked() {
    let mut screen = Screen::new(view(40));
    let button = "Market: EU Normal, Alliance. Change market";
    screen.click_on(button);
    let from = "ForeverTrading";
    let markets = ["US PvP, Horde", "EU Normal, Alliance", "EU Normal, Horde"];
    assert_eq!(
        screen.on_top(),
        markets.map(|market| [market, from]).concat()
    );
    let is_on = markets.map(|market| screen.thing(market).is_on);
    assert_eq!(is_on, [false, true, false]);
    screen.click_on("US PvP, Horde");
    let show = |name| Ask::Order(Order::Show(market(name)));
    assert_eq!(screen.asks, [show("us-pvp-horde")]);

    // With the keyboard, it starts at the one that's shown
    screen.open(view(40));
    screen.tab_to(button);
    screen.press(Key::Space);
    screen.press(Key::ArrowDown);
    screen.press(Key::Enter);
    assert_eq!(screen.asks, [show("eu-normal-horde")]);
    assert_eq!(screen.focus().unwrap().name, button);
}

#[test]
fn a_click_outside_a_menu_only_closes_it() {
    let mut screen = Screen::new(view(40));
    let star = screen.thing("Watch Cheap Trick").rect.center();
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        screen.click(screen.cell(FALLING, "Listed"), PointerButton::Secondary);
        // Nothing explains itself under it
        screen.point(screen.cell(CHEAP, "Price"));
        assert_eq!(screen.on_top().len(), 3);
        screen.click(star, button);
        assert!(!screen.has("Copy the name"));
        assert_eq!(screen.asks, []);
    }
    screen.click(star, PointerButton::Primary);
    assert_eq!(screen.asks, [Ask::Order(Order::Watch(CHEAP))]);
}

#[test]
fn a_double_click_only_presses_what_was_there_first() {
    type Open = fn(&mut Screen);
    let found = finding::answer_to(view(40), "o", &[WATCHED, GONE, UNSEEN]);
    let search: Open = |screen| screen.find("o");
    // What the first click opens or brings back can be in the same place, and something can be under a menu
    let cases: [(&View, Open, &str, Option<View>); 7] = [
        (&found, search, "Watched Pot. Item 9. ", None),
        (&found, search, "Unseen Dagger. Item 10. ", None),
        (
            &view(40),
            |screen| {
                screen.open_page(FALLING);
                screen.click_on("Market: ");
            },
            "US PvP, Horde",
            None,
        ),
        (
            &view(40),
            |screen| {
                let row = screen.cell(FALLING, "Price");
                screen.click(row, PointerButton::Secondary);
            },
            "Watch",
            None,
        ),
        (&without(FALLING, true), |_| {}, "Undo", Some(view(40))),
        (&view(40), |_| {}, "Falling Leaf. Falling. ", None),
        // Its menu stays open
        (&view(40), |_| {}, "Market: ", None),
    ];
    let mut screen = Screen::new(View::default());
    let now = |screen: &Screen| {
        let names = screen.things().into_iter().map(|thing| thing.name);
        (screen.asks.clone(), names.collect::<Vec<_>>())
    };
    for (before, open, thing, after) in cases {
        for part in [0.1, 0.3, 0.5, 0.7, 0.9] {
            screen.open(before.clone());
            open(&mut screen);
            let (before, place) = (now(&screen), screen.thing(thing).rect);
            let at = pos2(place.left() + place.width() * part, place.center().y);
            screen.click(at, PointerButton::Primary);
            if let Some(after) = &after {
                screen.set(after.clone());
            }
            let first = now(&screen);
            assert_ne!(first, before, "{thing}");
            screen.click_here(at, PointerButton::Primary);
            assert_eq!(now(&screen), first, "{thing}, {part}");
        }
    }

    // On the same thing, both of them count
    screen.open(view(40));
    let star = screen.star(CHEAP).unwrap().center();
    screen.click(star, PointerButton::Primary);
    screen.click_here(star, PointerButton::Primary);
    assert_eq!(screen.asks.len(), 2);
    // Half a second later, it's another click
    screen.open_page(WATCHED);
    let hide = screen.thing("Hide from the dashboard").rect.center();
    for (frames, asks) in [(20, 0), (30, 1)] {
        screen.open(found.clone());
        screen.find("o");
        screen.click(hide, PointerButton::Primary);
        assert_eq!(screen.thing(name(WATCHED)).role, Role::Heading);
        screen.asks.clear();
        (0..frames).for_each(|_| screen.draw(vec![]));
        screen.click_here(hide, PointerButton::Primary);
        assert_eq!(screen.asks.len(), asks, "{frames}");
    }
    // A first click right beside a button pressed nothing, and what was pressed before that is long ago
    for (frames, asks) in [(10, 0), (40, 1)] {
        screen.open(view(40));
        screen.open_page(WATCHED);
        screen.click_on("7 days");
        (0..frames).for_each(|_| screen.draw(vec![]));
        let hide = screen.thing("Hide from the dashboard").rect.center_top();
        let count = screen.asks.len();
        // A click counts for what's less than 5px away
        for (up, asks) in [(5.5, 0), (-0.4, asks)] {
            screen.click_here(hide - vec2(0.0, up), PointerButton::Primary);
            assert_eq!(screen.asks.len() - count, asks, "{frames}, {up}");
        }
    }
}

#[test]
fn holding_a_key_down_presses_something_once() {
    let mut screen = Screen::new(View::default());
    for key in [Key::Enter, Key::Space] {
        screen.open(view(40));
        screen.tab_to("Rising Bread. Signal: Rising. ");
        screen.hold(key);
        // The button that leads back would have been next
        assert_eq!(screen.asks, [Ask::Order(Order::Open(RISING))], "{key:?}");
        assert!(screen.has("Back to the dashboard"));
    }
    screen.open(finding::answer_to(view(40), "o", &[WATCHED]));
    screen.find("o");
    screen.hold(Key::Enter);
    assert!(screen.has("Back to the dashboard"));
    screen.click_on("Market: ");
    screen.hold(Key::Escape);
    assert!(!screen.has("US PvP, Horde") && screen.has("Back to the dashboard"));
    // Other keys go on
    screen.tab_to("Day on the chart");
    screen.hold(Key::ArrowLeft);
    assert_eq!(screen.window.state.day, Some(TODAY - 4));
}

#[test]
fn the_days_change_with_a_click_or_a_key() {
    let mut screen = Screen::new(view(40));
    // There are only 40 days of prices
    let views = [
        ("7 days", Key::Num1, 7),
        ("90 days", Key::Num3, 40),
        ("30 days", Key::Num2, 30),
    ];
    for (label, _, days) in views {
        screen.click_on(label);
        assert!(screen.has(&format!("{days}-day change")) && screen.thing(label).is_on);
    }
    for (label, key, days) in views {
        screen.press(key);
        assert!(screen.has(&format!("{days}-day change")) && screen.thing(label).is_on);
        assert!(screen.shows(&format!("Last {days} days")));
    }
    // With Ctrl or another key, it means something else
    screen.press_with(Modifiers::CTRL, Key::Num1);
    assert!(screen.thing("30 days").is_on);
}

#[test]
fn the_arrow_keys_move_along_the_chart() {
    let clock = Clock::stopped(NOW);
    let date = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let mut screen = Screen::new(view(40));
    let slider = screen.tab_to("Day on the chart");
    assert_eq!(slider.value, "Today. Middle of all 8: Same as normal");
    for (key, presses, day) in [
        (Key::ArrowRight, 1, "Today".into()),
        (Key::ArrowLeft, 1, date(1)),
        (Key::ArrowLeft, 2, date(3)),
        (Key::ArrowLeft, 50, date(29)),
        (Key::ArrowRight, 1, date(28)),
        (Key::ArrowRight, 50, "Today".into()),
    ] {
        for _ in 0..presses {
            screen.press(key);
        }
        let words = screen.thing("Day on the chart").value;
        assert_eq!(words.split_once(". ").unwrap().0, day);
        assert!(screen.details().starts_with(&day), "{}", screen.details());
    }
    // The keyboard can go on from here
    screen.press(Key::Tab);
    assert_ne!(screen.focus().unwrap().id, slider.id);
}

#[test]
fn the_chart_shows_the_item_under_the_pointer() {
    let clock = Clock::stopped(NOW);
    let mut screen = Screen::new(view(40));
    let chart = screen.thing("Day on the chart").rect;
    let scan = format!("ForeverTrading at {}", clock.time(SCANNED));
    // Both ends of the scale are at the edge of the chart, and these two are beyond it
    for (item, y, expected) in [
        (
            RISING,
            chart.top(),
            format!("Today, Middle of all 8: 0%, Rising Bread: +50%, Its price: 90g 00s, {scan}"),
        ),
        (
            FALLING,
            chart.bottom() - 24.0,
            format!("Today, Middle of all 8: 0%, Falling Leaf: −50%, Its price: 50g 00s, {scan}"),
        ),
    ] {
        screen.point(pos2(chart.right() - 1.0, y));
        assert_eq!(screen.details(), expected);
        assert_eq!(screen.window.state.item, Some(item));
    }
    // Between the lines, it's only about the day
    screen.point(pos2(chart.right() - 1.0, chart.top() + 40.0));
    let expected = format!("Today, Middle of all 8: 0%, {scan}, 12 minutes ago");
    assert_eq!(screen.details(), expected);
    assert_eq!(screen.window.state.item, None);
}

#[test]
fn the_figures_say_where_the_market_is() {
    let mut screen = Screen::new(View::default());
    for (name, price, figures, month_ago) in [
        (
            "flat",
            (|_| 1000) as fn(i64) -> i64,
            ["0%", "0%", "0", "8", "0"],
            "0%",
        ),
        (
            "falling",
            |ago| 1000 + 70 * ago,
            ["−50%", "−26%", "8", "0", "0"],
            "+54%",
        ),
        (
            "rising",
            |ago| 10_000 - 250 * ago,
            ["+57%", "+29%", "0", "0", "8"],
            "−61%",
        ),
        (
            "spiking",
            |ago| if ago == 0 { 200 } else { 100 },
            ["+100%", "0%", "0", "0", "8"],
            "0%",
        ),
    ] {
        let price = |_, ago| Some((price(ago), 100));
        screen.open(view_of(dashboard(40, price)));
        let labels = [
            "Middle of all 8",
            "7 days ago",
            "Below normal",
            "Within 5%",
            "Above normal",
        ];
        for (label, figure) in labels.into_iter().zip(figures) {
            let words = format!("{label}: {figure}");
            assert_eq!(screen.thing(label).name, words, "{name}");
        }
        // The thick line has its name at its end, also if that's outside the scale
        let chart = screen.thing("Day on the chart").rect;
        let texts = screen.texts();
        let line = texts.iter().rfind(|(text, _)| text == labels[0]).unwrap().1;
        assert!(line.left() > chart.right() && chart.y_range().contains(line.center().y));

        screen.point(screen.thing(labels[0]).rect.center());
        let month_ago = format!("30 days ago: {month_ago}");
        assert!(screen.details().contains(&month_ago), "{name}");
    }
}

#[test]
fn a_problem_has_a_reason_that_ends_like_a_sentence() {
    let mut screen = Screen::new(View::default());
    for (why, reason) in [
        // On Windows, on a Mac, and from the app itself
        ("Access is denied. (os error 5)", "Access is denied."),
        ("Permission denied (os error 13)", "Permission denied."),
        ("It can't be opened.", "It can’t be opened."),
    ] {
        let mut view = view(40);
        view.status.problems = vec![Problem::Folder { why: why.into() }];
        screen.open(view.clone());
        let words = format!("Can’t look in the game’s folder. {reason} Check that ");
        assert!(screen.has(&words), "{why}");
        view.status.problems = vec![Problem::Storage {
            is_full: false,
            why: why.into(),
        }];
        screen.open(view);
        let words = format!("Can’t open your saved data. {reason} A new file ");
        assert!(screen.has(&words), "{why}");
    }
}

#[test]
fn news_is_read_out_by_itself() {
    let mut view = without(RISING, true);
    view.status.problems = vec![bad_file(false)];
    let screen = Screen::new(view);
    let mut news = screen.things();
    news.retain(|thing| thing.live.is_some());
    for (words, role, live) in [
        (
            "Can’t read ForeverTrading’s file. ",
            Role::Alert,
            Live::Assertive,
        ),
        ("Rising Bread is hidden", Role::Status, Live::Polite),
        ("Read 7,412 prices", Role::Status, Live::Polite),
    ] {
        let place = news.iter().position(|thing| thing.name.starts_with(words));
        let thing = news.remove(place.unwrap());
        assert_eq!((thing.role, thing.live), (role, Some(live)));
    }
    assert!(news.is_empty(), "{news:?}");
}

#[test]
fn a_problem_comes_with_a_way_out() {
    let mut screen = Screen::new(View::default());
    let no_prices = |problem| View {
        problem,
        status: Status {
            game: Game::Missing,
            ..Status::default()
        },
        ..View::default()
    };
    let mut full = view(40);
    full.status.problems = vec![bad_file(false)];
    let installing = Status {
        game: found(),
        ..Status::default()
    };
    let installing = View {
        status: installing,
        ..View::default()
    };
    for (view, button, ask) in [
        (
            full,
            "Show the file",
            Ask::ShowFile("secret/account".into()),
        ),
        (no_prices(None), "Choose the folder", Ask::ChooseFolder),
        (installing, "Get ForeverTrading", Ask::GetForeverTrading),
        (
            no_prices(Some(full_drive())),
            "Try again",
            Ask::Order(Order::TryAgain),
        ),
        (
            no_prices(Some(damaged())),
            "Try again",
            Ask::Order(Order::TryAgain),
        ),
        (
            no_prices(Some(damaged())),
            "Use a new file",
            Ask::Order(Order::StartNewFile),
        ),
        (without(RISING, true), "Undo", Ask::Order(Order::Undo)),
    ] {
        screen.open(view);
        screen.click_on(button);
        assert_eq!(screen.asks, [ask]);
    }
}

#[test]
fn the_buttons_of_a_notice_are_in_reading_order() {
    let mut view = view(40);
    view.problem = Some(damaged());
    let mut screen = Screen::new(view);
    let first = screen.tab_to("Try again").rect;
    screen.press(Key::Tab);
    let second = screen.focus().unwrap();
    assert_eq!(second.name, "Use a new file");
    assert_eq!(first.right() + 8.0, second.rect.left());
    // The notice ends 12 from the side of the window, and its last button 17 before that
    let end = screen.thing("Can’t open your saved data").rect.right();
    assert_eq!(second.rect.right(), end - 17.0);
}

#[test]
fn the_worst_problem_comes_first() {
    let mut screen = Screen::new(View::default());
    let mut view = view(40);
    Arc::make_mut(view.dashboard.as_mut().unwrap()).newest = NOW - 3 * DAY;
    let all = [bad_file(false), no_access(), damaged()];
    let titles = [
        "These prices are 3 days old",
        "Can’t read ForeverTrading’s file",
        "Can’t look in the game’s folder",
        "Can’t open your saved data",
    ];
    for (n, title) in titles.into_iter().enumerate() {
        view.status.problems = all[..n].to_vec();
        screen.open(view.clone());
        assert!(screen.shows(title), "{title}");
        assert_eq!(screen.shows(&format!("1 of {}", n + 1)), n > 0);
    }
    // The window's own thread and the one that reads can have the same one, and not notice the same
    view.problem = Some(full_drive());
    screen.open(view.clone());
    assert!(screen.shows("1 of 4"));
}

#[test]
fn a_problem_says_when_the_prices_on_screen_are_from() {
    let clock = Clock::stopped(NOW);
    let yesterday = NOW - DAY;
    let mut screen = Screen::new(View::default());
    for (newest, when) in [
        (SCANNED, clock.time(SCANNED)),
        (yesterday, clock.date(yesterday)),
    ] {
        for is_too_big in [true, false] {
            let mut view = view(40);
            Arc::make_mut(view.dashboard.as_mut().unwrap()).newest = newest;
            view.status.problems = vec![bad_file(is_too_big)];
            screen.open(view);
            let words = screen.texts().into_iter().map(|(text, _)| text);
            let sentence = format!(" These prices are from {when}.");
            let found = words.filter(|words| words.ends_with(&sentence)).count();
            assert_eq!(found, 1, "{when}");
        }
    }
}

#[test]
fn a_notice_about_old_prices_can_wait() {
    let from = |newest| {
        let mut view = view(40);
        Arc::make_mut(view.dashboard.as_mut().unwrap()).newest = newest;
        view
    };
    let mut screen = Screen::new(from(NOW - 2 * DAY + 1));
    assert!(!screen.has("These prices are"));
    screen.open(from(NOW - 2 * DAY));
    assert!(screen.has("These prices are 2 days old"));
    screen.click_on("Not now");
    assert!(!screen.has("These prices are"));
    // Newer prices can get old too
    screen.window.set(from(NOW - 2 * DAY - 1));
    screen.draw(vec![]);
    assert!(screen.has("These prices are 2 days old"));
}

#[test]
fn an_item_that_left_the_table_keeps_its_place() {
    let mut screen = Screen::new(View::default());
    for (item, is_hidden, words, above, below) in [
        (RISING, true, "Rising Bread is hidden", FALLING, MANY),
        (WATCHED, true, "Watched Pot is hidden", STEADY, UNSEEN),
        (
            WATCHED,
            false,
            "Watched Pot isn’t watched any more",
            STEADY,
            UNSEEN,
        ),
    ] {
        screen.open(without(item, is_hidden));
        let row = screen.thing(words).rect.center().y;
        let y = |item| screen.cell(item, "Price").y;
        assert!(y(above) < row && row < y(below), "{words}");
        // It goes where it was, whatever the table is sorted by
        screen.click_on("Item");
        assert!(screen.has(words));
    }
}

#[test]
fn the_keyboard_goes_on_where_an_item_left_or_came_back() {
    let mut screen = Screen::new(View::default());
    let change = |screen: &mut Screen, view: View| {
        screen.set(view);
        screen.focus().unwrap()
    };
    for (item, thing, is_hidden) in [
        (RISING, "Watch Rising Bread", true),
        (RISING, "Rising Bread. Signal: Rising. Price", true),
        (RISING, "Rising Bread. Rising. ", true),
        (WATCHED, "Stop watching Watched Pot", false),
    ] {
        screen.open(view(40));
        screen.focus_on(thing);
        let undo = change(&mut screen, without(item, is_hidden));
        assert_eq!(undo.name, "Undo", "{thing}");
        assert!(screen.has_ring(&undo));
        let row = change(&mut screen, view(40));
        assert_eq!(row.rect.y_range(), screen.star(item).unwrap().y_range());
        assert_eq!(row.role, Role::Link);
    }
    // Only the item's signal can go too
    screen.open(view(40));
    screen.focus_on("Rising Bread. Rising. ");
    let calm = item_page::with(40, RISING, |item| item.flags.clear());
    let row = change(&mut screen, calm);
    assert!(row.name.starts_with("Rising Bread. Price now: "));
    // It stays where it is if that wasn't the item
    screen.focus_on("Watch Cheap Trick");
    for view in [without(RISING, true), view(40)] {
        assert_eq!(change(&mut screen, view).name, "Watch Cheap Trick");
    }
}

#[test]
fn a_row_with_the_keyboard_stays_in_sight() {
    let mut screen = Screen::of_size(SMALL, view(40));
    // The list of items ends above the status line
    let list = |screen: &Screen| {
        let head = screen.thing("Item").rect.bottom();
        Rangef::new(head, SMALL.y - STATUS_HEIGHT)
    };
    let is_in_sight = |screen: &Screen| {
        let row = screen.focus().unwrap().rect;
        list(screen).contains(row.top()) && list(screen).contains(row.bottom())
    };
    screen.point(pos2(400.0, 560.0));
    screen.tab_to("Falling Leaf. Signal: Falling. Price");
    assert!(is_in_sight(&screen));
    assert!(screen.details().starts_with("Falling Leaf, "));
    // The wheel can turn it away, and then it doesn't explain what isn't there
    screen.scroll(-1000.0);
    assert!(!is_in_sight(&screen));
    assert_eq!(screen.details(), "");
    screen.scroll(1000.0);
    assert!(screen.details().starts_with("Falling Leaf, "));

    // After new prices, it's the last one in the list
    let mut later = view(40);
    let items = &mut Arc::make_mut(later.dashboard.as_mut().unwrap()).items;
    let place = items.iter().position(|item| item.id == FALLING).unwrap();
    let falling = items.remove(place);
    items.push(falling);
    screen.set(later);
    assert!(is_in_sight(&screen));
    assert!(screen.details().starts_with("Falling Leaf, "));

    // A click elsewhere takes the keyboard away, and the wheel the row. Then a screen reader goes back to it.
    let row = screen.focus().unwrap().id;
    screen.click(pos2(300.0, 90.0), PointerButton::Primary);
    assert!(screen.focus().is_none());
    screen.point(pos2(400.0, 560.0));
    screen.scroll(1000.0);
    screen.assist(Action::Focus, row, None);
    screen.settle();
    assert!(is_in_sight(&screen));
}

#[test]
fn everything_can_be_larger_if_there_is_room() {
    let is_close = |a: f32, b: f32| (a - b).abs() < 0.001;
    let mut screen = Screen::new(view(40));
    for (size, most) in [
        (SMALL, 1.0),
        (vec2(3000.0, 700.0), 1.0),
        (BIG, 1.3),
        (vec2(1920.0, 1280.0), 2.0),
    ] {
        screen.size = size;
        screen.draw(vec![]);
        // One step less fits too
        screen.ctx.set_zoom_factor(most - 0.1);
        screen.draw(vec![]);
        assert!(is_close(screen.output.pixels_per_point, most - 0.1));
        for _ in 0..3 {
            screen.press_with(ctrl(), Key::Plus);
            assert!(is_close(screen.output.pixels_per_point, most), "{size:?}");
        }
        for key in [Key::Num1, Key::Num2, Key::Num3] {
            screen.press(key);
            check_texts(&screen);
        }
    }
    // The window gets smaller
    screen.size = SMALL;
    screen.draw(vec![]);
    assert_eq!(screen.output.pixels_per_point, 1.0);
    check_texts(&screen);
}

#[test]
fn a_name_that_is_cut_off_is_whole_in_the_details() {
    let long = |item| {
        format!(
            "{} With a Name That Is Too Long for Every Place",
            name(item)
        )
    };
    let rising = long(RISING);
    for size in [BIG, SMALL] {
        let mut view = view(40);
        for item in &mut Arc::make_mut(view.dashboard.as_mut().unwrap()).items {
            item.name = long(item.id);
        }
        let mut screen = Screen::of_size(size, view);
        let signal = screen.thing(&format!("{rising}. Rising. "));
        let right = screen.thing("Day on the chart").rect.right();
        let (texts, _) = screen.layers();
        let beside_the_chart = texts.iter().find(|(text, place)| {
            *text == rising && (right..right + 200.0).contains(&place.left())
        });
        // In the table, it's the title
        for (at, expected) in [
            (
                signal.rect.center(),
                format!("Rising, {rising}, Fair price now: "),
            ),
            (
                beside_the_chart.unwrap().1.center(),
                format!("50% above normal, {rising}, Price now: "),
            ),
            (screen.cell(STEADY, "Item"), long(STEADY)),
        ] {
            screen.point(at);
            let details = screen.details();
            assert!(details.starts_with(&expected), "{details}");
        }
    }
    // A short one isn't there again
    let mut screen = Screen::new(view(40));
    screen.point(screen.cell(STEADY, "Item"));
    assert_eq!(screen.details(), "");
}

#[test]
fn one_price_is_one() {
    let mut view = view(40);
    view.status.updates[0].prices = 1;
    assert!(Screen::new(view).has("Read 1 price from ForeverTrading at "));
}

#[test]
fn an_idle_window_is_not_drawn_again() {
    in_every_state(BIG, 1.0, |screen, case| {
        screen.settle();
        // Also with the keyboard somewhere, with hover details, and with a menu
        screen.press(Key::Tab);
        if case.tab == Tab::Dashboard && screen.star(CHEAP).is_some() {
            screen.point(screen.cell(CHEAP, "Price"));
            screen.settle();
            screen.click(screen.cell(CHEAP, "Price"), PointerButton::Secondary);
            screen.settle();
        }
        screen.draw(vec![]);
        assert!(screen.is_idle());
    });
}

/// The window can be open for days, and nobody touches it. Each time it's drawn, it has to go by the time it is then.
#[test]
fn another_day_it_says_what_a_new_window_would() {
    in_every_state(BIG, 1.0, |screen, case| {
        let before = screen.texts();
        // By then, there's a notice about old prices too
        screen.window.clock = Clock::stopped(NOW + 2 * DAY);
        screen.draw(vec![]);
        screen.settle();
        let after = screen.texts();
        if case.tab == Tab::Dashboard {
            assert_eq!(before != after, case.view.dashboard.is_some());
        }

        screen.open_case(case);
        assert_eq!(after, screen.texts());
        screen.window.clock = Clock::stopped(NOW);
    });
}

#[test]
fn it_works_at_any_size() {
    for (size, scale) in [
        (vec2(1.0, 1.0), 1.0),
        (vec2(300.0, 900.0), 1.5),
        (SMALL, 3.0),
        (vec2(5000.0, 3000.0), 0.5),
    ] {
        in_every_state(size, scale, |screen, _| {
            screen.press(Key::Num1);
            screen.press(Key::Tab);
            for part in [0.2, 0.8] {
                screen.click((size * part).to_pos2(), PointerButton::Secondary);
            }
        });
    }
}

#[test]
fn details_are_never_cut_off() {
    let mut long_names = view(40);
    for item in &mut Arc::make_mut(long_names.dashboard.as_mut().unwrap()).items {
        item.name = format!("{} With a Name That Goes On and On and On", item.name);
    }
    // The last one is narrower than the window can be, so there the chart is near the right edge
    for (size, view) in [
        (BIG, view(40)),
        (BIG, long_names.clone()),
        (SMALL, view(40)),
        (SMALL, long_names),
        (vec2(340.0, 900.0), view(40)),
    ] {
        let mut screen = Screen::of_size(size, view);
        let row = screen.star(FALLING).unwrap().center().y;
        let chart = screen.thing("Day on the chart").rect;
        let mut details = |at| {
            screen.point(at);
            let details = screen.shapes().into_iter().find_map(|(_, shape)| {
                let Shape::Rect(details) = shape else {
                    return None;
                };
                (details.fill == look::TOOLTIP).then_some(details.rect)
            })?;
            assert!(screen.inside().contains_rect(details), "{details:?}");
            let (_, texts) = screen.layers();
            check_room(details.shrink(9.0), &texts);
            Some(screen.details())
        };
        for y in [200.0, row] {
            let across = (1..20).map(|part| pos2(size.x * part as f32 / 20.0, y));
            let found = across.filter_map(&mut details).count();
            assert!(found > 5, "{size:?}, {y}: {found}");
        }
        // Where an item's line ends, its name is in them too
        let down = (1..40).map(|part| chart.top() + chart.height() * part as f32 / 40.0);
        let found = down.filter_map(|y| details(pos2(chart.right() - 1.0, y)));
        let of_items = found.filter(|details| details.contains("Its price"));
        assert!(of_items.count() > 0, "{size:?}");
    }
}
