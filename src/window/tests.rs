//! Uses the window like people do, but without a screen: with the pointer, with the keyboard, and through what it tells
//! a screen reader.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::accesskit::{Action, ActionRequest, NodeId, Toggled, TreeId};
use eframe::egui::epaint::{ClippedShape, TextShape};
use eframe::egui::{
    FullOutput, Modifiers, OutputCommand, PointerButton, Pos2, RawInput, Role, Shape, Vec2,
    ViewportId,
};

use super::*;
use crate::dashboard::{Dashboard, Item};
use crate::desk::Gone;
use crate::market::{Kind, Market, Source};
use crate::signals::{Numbers, Thresholds};
use crate::storage::{self, KnownMarket, Now, Saved, Update};
use crate::watch::{Game, Problem, Status};

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
/// The market's newest day, when it was scanned, and what time it is
const TODAY: i64 = 20_815;
const SCANNED: i64 = TODAY * DAY + 11 * HOUR;
const NOW: i64 = SCANNED + 12 * 60;

const BIG: Vec2 = vec2(1280.0, 900.0);
const SMALL: Vec2 = vec2(960.0, 640.0);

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
        "New Hat",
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

/// A made-up market with prices from the last days. Undermine has all but the last one.
fn dashboard(days: i64, price: impl Fn(u32, i64) -> Option<(i64, u32)>) -> Dashboard {
    let items = (FALLING..=UNSEEN).map(|id| {
        let price = |ago| {
            let (price, listed) = price(id, ago)?;
            let is_scan = ago == 0;
            Some(Saved {
                item: id,
                time: if is_scan {
                    SCANNED
                } else {
                    (TODAY - ago) * DAY + DAY - 1
                },
                kind: if is_scan { Kind::Seen } else { Kind::Daily },
                quantity: Some(listed),
                price,
                source: if is_scan {
                    Source::ForeverTrading
                } else {
                    Source::Undermine
                },
            })
        };
        let daily: Vec<_> = (0..days).rev().filter_map(price).collect();
        let now = daily.last().map(|last| Now {
            item: id,
            state: match id {
                GONE => storage::State::Gone,
                DOUBTED => storage::State::Doubted {
                    since: SCANNED - HOUR,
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
            is_key: id < WATCHED,
            now,
            daily,
            flags: numbers.flags(&Thresholds::default()),
            numbers,
        }
    });
    Dashboard {
        market: market("eu-normal-alliance"),
        newest: SCANNED,
        first_day: TODAY - days + 1,
        today: TODAY,
        days: days.min(30) as usize,
        items: items.collect(),
        thresholds: Thresholds::default(),
    }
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
    let status = Status {
        game: found(),
        installed: vec![Source::ForeverTrading],
        files_read: 1,
        updates: vec![update],
        ..Status::default()
    };
    View {
        status,
        markets: vec![
            known("us-pvp-horde", SCANNED - DAY),
            known("eu-normal-alliance", SCANNED),
            known("eu-normal-horde", SCANNED - 2 * DAY),
        ],
        dashboard: Some(Arc::new(dashboard)),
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

/// Everything that the window can show, and some words that have to be there
fn states() -> Vec<(View, &'static [&'static str])> {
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
    let mut old = view(40);
    Arc::make_mut(old.dashboard.as_mut().unwrap()).newest = NOW - 3 * DAY;
    vec![
        // Until the first view is there, and until the app has looked for the game
        (View::default(), &["Forever Trade Desk"]),
        (
            without_prices(missing.clone()),
            &[
                "Can’t find World of Warcraft: Forever",
                "Choose the folder",
                "No game folder yet",
            ],
        ),
        (
            without_prices(Status {
                is_wrong_folder: true,
                ..missing
            }),
            &[
                "World of Warcraft: Forever isn’t in that folder. Pick the one called World of Warcraft.",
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
            ],
        ),
        (view(1), &["Watchlist", "Busiest items", "From day 2"]),
        (
            view(2),
            &["Day 2 of 7", "Days in the normal price: 2 of 30"],
        ),
        (view(6), &["Day 6 of 7", "From day 7"]),
        (view(7), &["Signals", "Within 5%: 7", "2 of 10 items"]),
        (view(40), &["Signals", "Middle of all 8: 0%"]),
        (view(400), &["Signals"]),
        (nothing_watched, &["Star an item to add it here."]),
        (nothing_special, &["0 of 10 items", "Many listed: 3× usual"]),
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
            &["Can’t look in the game’s folder. Access is denied. "],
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
            ],
        ),
        (cannot_open(full_drive()), &["The drive is full. "]),
        (old, &["These prices are 3 days old. ", "Not now"]),
    ]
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
}

/// What's written somewhere, and where
type Text = (String, Rect);

struct Screen {
    ctx: Context,
    window: Window,
    size: Vec2,
    scale: f32,
    /// What the window last showed
    output: FullOutput,
    /// What it asked for since it was opened, and what it copied
    asks: Vec<Ask>,
    copied: Vec<String>,
}

impl Screen {
    fn new(view: View) -> Self {
        Self::of_size(BIG, view)
    }

    fn of_size(size: Vec2, view: View) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut screen = Self {
            window: Window::new(&ctx, Clock::stopped(NOW)),
            ctx,
            size,
            scale: 1.0,
            output: FullOutput::default(),
            asks: vec![],
            copied: vec![],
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
        // egui only knows where things are after the first one
        self.draw(vec![Event::PointerGone]);
        self.draw(vec![]);
    }

    fn draw(&mut self, events: Vec<Event>) {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            focused: true,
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
        self.output = output;
        self.asks.extend(self.window.asks());
    }

    fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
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
    }

    fn point(&mut self, at: Pos2) {
        self.draw(vec![Event::PointerMoved(at)]);
        self.draw(vec![]);
    }

    fn click(&mut self, at: Pos2, button: PointerButton) {
        self.point(at);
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

    /// Everything in the window
    fn things(&self) -> Vec<Thing> {
        let tree = self.output.platform_output.accesskit_update.as_ref();
        let nodes = tree.unwrap().nodes.iter();
        // People know a scroll bar by what it is
        let without_name = [Role::Window, Role::GenericContainer, Role::ScrollBar];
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
                is_button: matches!(node.role(), Role::Button | Role::MenuItem),
                is_on: node.toggled() == Some(Toggled::True),
            }
        });
        things.collect()
    }

    /// The thing with this name, or else the first one with a name that starts like this
    fn thing(&self, name: &str) -> Thing {
        let things = self.things();
        let same = things.iter().find(|thing| thing.name == name);
        let found = same.or_else(|| things.iter().find(|thing| thing.name.starts_with(name)));
        let names: Vec<_> = things.iter().map(|thing| &thing.name).collect();
        found
            .unwrap_or_else(|| panic!("no {name:?} in {names:#?}"))
            .clone()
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

    fn focus_on(&mut self, name: &str) {
        let id = self.thing(name).id;
        // The keyboard test shows that people can get there too
        let request = ActionRequest {
            action: Action::Focus,
            target_tree: TreeId::ROOT,
            target_node: id,
            data: None,
        };
        self.draw(vec![Event::AccessKitActionRequest(request)]);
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

    /// The items in the table, from top to bottom
    fn items(&self) -> Vec<u32> {
        let mut found = vec![];
        for thing in self.things().iter().filter(|thing| thing.is_button) {
            let star = |id: &u32| {
                let (watch, stop) = (
                    format!("Watch {}", name(*id)),
                    format!("Stop watching {}", name(*id)),
                );
                thing.name == watch || thing.name == stop
            };
            found.extend(
                (FALLING..=UNSEEN)
                    .find(star)
                    .map(|id| (thing.rect.top() as i32, id)),
            );
        }
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// Where an item's number is in the table
    fn cell(&self, item: u32, column: &str) -> Pos2 {
        let (texts, _) = self.layers();
        let place = |words: &str| {
            let text = texts.iter().rev().find(|(text, _)| text == words);
            text.unwrap_or_else(|| panic!("no {words:?} in the table"))
                .1
        };
        pos2(place(column).center().x, place(name(item)).center().y)
    }

    /// Every text on the screen that isn't cut off, with its place and its order: details and menus come later
    fn texts(&self) -> Vec<Text> {
        fn add(shape: &Shape, clip: Rect, texts: &mut Vec<Text>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| add(shape, clip, texts)),
                Shape::Text(TextShape { pos, galley, .. }) => {
                    let rect = galley.mesh_bounds.translate(pos.to_vec2()).intersect(clip);
                    if rect.is_positive() {
                        texts.push((galley.text().into(), rect));
                    }
                }
                _ => {}
            }
        }
        let mut texts = vec![];
        for ClippedShape {
            clip_rect, shape, ..
        } in &self.output.shapes
        {
            add(shape, *clip_rect, &mut texts);
        }
        texts
    }

    fn shows(&self, words: &str) -> bool {
        self.texts().iter().any(|(text, _)| text == words)
    }

    /// The texts of the window itself, and those on top of it: in the hover details, or in a menu
    fn layers(&self) -> (Vec<Text>, Vec<Text>) {
        let mut texts = self.texts();
        // The status line is painted after the rest of the window
        let status = self.size.y - STATUS_HEIGHT;
        let last = texts.iter().rposition(|(_, rect)| rect.top() > status);
        let on_top = texts.split_off(last.map_or(0, |last| last + 1));
        (texts, on_top)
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

#[test]
fn every_state_says_what_it_should() {
    for size in [BIG, SMALL] {
        let mut screen = Screen::of_size(size, View::default());
        for (view, words) in states() {
            screen.open(view);
            for words in words {
                screen.thing(words);
            }
            // The account's name is in the path of its file
            let is_secret = |words: &String| words.contains("secret") || words.contains("account");
            assert!(!screen.things().iter().any(|thing| is_secret(&thing.name)));
            assert!(!screen.texts().iter().any(|(text, _)| is_secret(text)));
        }
    }
}

#[test]
fn no_text_covers_another() {
    for size in [BIG, SMALL, vec2(1920.0, 1080.0)] {
        let window = Rect::from_min_size(Pos2::ZERO, size);
        let mut screen = Screen::of_size(size, View::default());
        for (view, _) in states() {
            screen.open(view);
            for key in [Key::Num1, Key::Num2, Key::Num3] {
                screen.press(key);
                let texts = screen.texts();
                assert!(!texts.is_empty());
                for (n, (text, rect)) in texts.iter().enumerate() {
                    assert!(window.contains_rect(*rect), "{text:?} sticks out");
                    for (other, place) in &texts[n + 1..] {
                        let both = rect.intersect(*place);
                        let is_covered = both.width() > 1.0 && both.height() > 1.0;
                        assert!(!is_covered, "{text:?} and {other:?} at {rect:?}, {size:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_keyboard_gets_everywhere_and_everything_has_a_name() {
    let window = Rect::from_min_size(Pos2::ZERO, SMALL);
    let mut screen = Screen::of_size(SMALL, View::default());
    for (view, _) in states() {
        screen.open(view);
        let mut reached = BTreeSet::new();
        loop {
            screen.press(Key::Tab);
            let Some(focus) = screen.focus() else {
                break;
            };
            if !reached.insert(focus.id) {
                break;
            }
            // Lists scroll to it
            assert!(window.contains_rect(focus.rect), "{focus:?}");
        }
        for thing in screen.things() {
            assert!(!thing.name.is_empty(), "{thing:?}");
            let can_be_used = thing.is_reachable || thing.is_button;
            assert_eq!(can_be_used, reached.contains(&thing.id), "{thing:?}");
        }
    }
}

#[test]
fn every_button_works_with_the_keyboard() {
    let mut screen = Screen::new(View::default());
    let mut kinds = BTreeSet::new();
    for (view, _) in states() {
        screen.open(view.clone());
        for thing in screen.things().into_iter().filter(|thing| thing.is_button) {
            // One star is like another
            let kind = match thing.name.split_once(' ') {
                Some((star @ ("Watch" | "Stop"), _)) => star.into(),
                _ => thing.name.clone(),
            };
            if thing.is_on || !kinds.insert(kind) {
                continue;
            }
            for key in [Key::Enter, Key::Space] {
                screen.open(view.clone());
                screen.focus_on(&thing.name);
                let before = screen.things();
                screen.press(key);
                let has_changed = format!("{:?}", screen.things()) != format!("{before:?}");
                assert!(has_changed || !screen.asks.is_empty(), "{thing:?} {key:?}");
            }
        }
    }
    let found = [
        "Choose the folder",
        "Compared to fair",
        "Fair price",
        "Get ForeverTrading",
        "Item",
        "Listed",
        "Market: EU Normal, Alliance. Change market",
        "Not now",
        "Price",
        "Show the file",
        "Signal",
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
    let undermine = "Undermine, last scan each day";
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
                clock.time(SCANNED - HOUR)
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
                "0 listed, Usually listed: 90, Compared to usual: 0.0×, Many listed at: 3×, {scan}"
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
    let thresholds = "Thresholds, Falling, Rising: 20% in 7 days, Many listed: 3× usual";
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
                WATCHED, STEADY, UNSEEN, GONE, FALLING, RISING, DOUBTED, NEW, CHEAP, MANY,
            ],
        ),
    ] {
        let clicks = [
            (order, once.to_vec(), ", sorted "),
            (order, twice.to_vec(), ", sorted "),
            ("busiest first", busiest.clone(), ""),
        ];
        for (order, items, way) in clicks {
            screen.click_on(column);
            assert_eq!(screen.items(), items, "{column}, {order}");
            assert!(screen.shows(&format!("8 busiest, {order}")), "{order}");
            assert!(screen.thing(column).name.contains(way));
        }
    }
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
    screen.click(screen.cell(MANY, "Item"), PointerButton::Secondary);
    screen.click_on("Copy the name");
    assert_eq!(screen.copied, ["Many Buttons"]);
    assert!(!screen.has("Copy the name"));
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
    assert!(
        screen
            .details()
            .starts_with("Today, Middle of all 8: 0%, Forever")
    );
    assert_eq!(screen.window.state.item, None);
}

#[test]
fn the_figures_say_where_the_market_is() {
    let mut screen = Screen::new(View::default());
    for (name, price, figures) in [
        (
            "flat",
            (|_| 1000) as fn(i64) -> i64,
            ["0%", "0%", "0", "8", "0"],
        ),
        (
            "falling",
            |ago| 1000 + 70 * ago,
            ["−50%", "−26%", "8", "0", "0"],
        ),
        (
            "rising",
            |ago| 10_000 - 250 * ago,
            ["+57%", "+29%", "0", "0", "8"],
        ),
        (
            "spiking",
            |ago| if ago == 0 { 200 } else { 100 },
            ["+100%", "0%", "0", "0", "8"],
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
            assert_eq!(
                screen.thing(label).name,
                format!("{label}: {figure}"),
                "{name}"
            );
        }
        // The thick line has its name at its end, also if that's outside the scale
        let chart = screen.thing("Day on the chart").rect;
        let texts = screen.texts();
        let line = texts.iter().rfind(|(text, _)| text == labels[0]).unwrap().1;
        assert!(line.left() > chart.right() && chart.y_range().contains(line.center().y));
    }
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
    // The window's own thread and the one that reads can have the same one
    view.problem = Some(damaged());
    screen.open(view.clone());
    assert!(screen.shows("1 of 4"));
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
fn an_idle_window_is_not_drawn_again() {
    let mut screen = Screen::new(View::default());
    let is_idle = |screen: &mut Screen| {
        // egui draws a few more after something happened
        for _ in 0..3 {
            screen.draw(vec![]);
        }
        let window = &screen.output.viewport_output[&ViewportId::ROOT];
        assert_eq!(window.repaint_delay, Duration::MAX);
    };
    for (view, _) in states() {
        let has_prices = view.dashboard.is_some();
        screen.open(view);
        is_idle(&mut screen);
        // Also with the keyboard somewhere, with hover details, and with a menu
        screen.press(Key::Tab);
        is_idle(&mut screen);
        if has_prices {
            screen.point(screen.cell(CHEAP, "Price"));
            is_idle(&mut screen);
            screen.click(screen.cell(CHEAP, "Price"), PointerButton::Secondary);
            is_idle(&mut screen);
        }
    }
}

#[test]
fn it_works_at_any_size() {
    for (size, scale) in [
        (vec2(1.0, 1.0), 1.0),
        (vec2(300.0, 900.0), 1.5),
        (SMALL, 3.0),
        (vec2(5000.0, 3000.0), 0.5),
    ] {
        let mut screen = Screen::new(View::default());
        (screen.size, screen.scale) = (size, scale);
        for (view, _) in states() {
            screen.open(view);
            screen.press(Key::Num1);
            screen.press(Key::Tab);
            for part in [0.2, 0.8] {
                screen.click((size * part).to_pos2(), PointerButton::Secondary);
            }
        }
    }
}
