//! The app's window: what it shows, and what the user does there. It paints everything where the design has it, and
//! never waits for the saved data. What it can't do by itself, it asks for.

mod axis;
mod chart;
mod facts;
mod fields;
mod first;
mod flow;
mod frame;
mod gauges;
mod levels;
mod look;
mod menu;
mod notices;
mod page;
mod parts;
mod price_chart;
mod privacy;
mod search;
mod settings;
mod signal_list;
mod sources;
mod table;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use eframe::egui::{Color32, Context, Event, Id, Key, Rect, Ui, Vec2, pos2, vec2};

use crate::clock::Clock;
use crate::dashboard::NEAR;
use crate::desk::{Answer, Finder, Order, View};
use crate::signals::{MONTH, WEEK};
use facts::Facts;
use frame::{SIDE, STATUS_HEIGHT, TOP_HEIGHT};
use menu::Menu;
use page::Page;
use parts::Hover;
use search::Search;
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
    /// Lets the user pick a folder, and saves a copy of everything there.
    ChooseCopyFolder,
    /// Opens the page of the addon in the browser.
    GetForeverTrading,
    /// Shows where a file is.
    ShowFile(PathBuf),
    /// Shows where the app's own file is.
    ShowOwnFile,
}

/// The pages that the bar at the top leads to
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Tab {
    #[default]
    Dashboard,
    Settings,
    Privacy,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Dashboard, Self::Settings, Self::Privacy];

    fn name(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Settings => "Settings",
            Self::Privacy => "Privacy",
        }
    }

    /// What the way there from an item's page is called
    fn back(self) -> &'static str {
        match self {
            Self::Dashboard => "Back to the dashboard",
            Self::Settings => "Back to Settings",
            Self::Privacy => "Back to Privacy",
        }
    }
}

pub struct Window {
    clock: Clock,
    /// The user's own folder for what they download, where a copy goes
    downloads: Option<PathBuf>,
    /// It's nothing until the first one is there.
    view: Option<View>,
    state: State,
}

/// What the user picked in the window, and what they're on. None of it is saved.
struct State {
    /// How many days the chart and the table show
    days: i64,
    sort: Option<Sort>,
    search: Search,
    menu: Option<Menu>,
    tab: Tab,
    /// What the keyboard goes back to on the dashboard, if it opened the page that took its place
    from: Option<Id>,
    settings: settings::Page,
    privacy: privacy::Page,
    /// The item's page that's open, over everything else
    page: Option<Page>,
    /// The day on the chart that the keyboard is on
    day: Option<i64>,
    hover: Hover,
    /// The item that the user was on when the window was last drawn. The chart shows its line.
    item: Option<u32>,
    /// What had the keyboard then
    keyboard: Option<Id>,
    /// The newest price of the market when the user closed the notice about its age
    known_age: Option<i64>,
    /// If the game isn't in the folder that the user just picked
    is_wrong_folder: bool,
    /// If there's less room than in the design's own window
    is_small: bool,
    asks: Vec<Ask>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            days: 30,
            sort: None,
            search: Search::default(),
            menu: None,
            tab: Tab::default(),
            from: None,
            settings: settings::Page::default(),
            privacy: privacy::Page::default(),
            page: None,
            day: None,
            hover: Hover::default(),
            item: None,
            keyboard: None,
            known_age: None,
            is_wrong_folder: false,
            is_small: false,
            asks: vec![],
        }
    }
}

impl State {
    /// Opens one of the pages in the bar at the top. The one before forgets what the user did there, but not what they
    /// changed. `from` is what had the keyboard, if that opened it.
    fn go_to(&mut self, tab: Tab, from: Option<Id>) {
        self.page = None;
        if tab == self.tab {
            return;
        }
        match self.tab {
            Tab::Dashboard => {}
            Tab::Settings => self.settings.leave(),
            Tab::Privacy => self.privacy = privacy::Page::default(),
        }
        self.is_wrong_folder = false;
        (self.tab, self.from) = (tab, from);
    }

    /// Lets the user pick the game's folder.
    fn choose_folder(&mut self) {
        self.is_wrong_folder = false;
        self.asks.push(Ask::ChooseFolder);
    }

    /// What's on screen. If it's something else the next time, the window is drawn once more.
    fn shown(&self) -> (i64, Option<Sort>, Tab, Option<u32>) {
        let item = self.page.map(|page| page.item);
        (self.days, self.sort, self.tab, item)
    }
}

impl Window {
    /// `downloads` is where a copy goes. Without it, the user picks a folder.
    pub fn new(ctx: &Context, clock: Clock, downloads: Option<PathBuf>) -> Self {
        look::apply(ctx);
        Self {
            clock,
            downloads,
            view: None,
            state: State::default(),
        }
    }

    pub fn set(&mut self, mut view: View) {
        let market = |view: &View| {
            view.dashboard
                .as_ref()
                .map(|dashboard| dashboard.market.clone())
        };
        // Only the same market has the same prices
        let old = self.view.take();
        let old = old.filter(|old| market(old) == market(&view));
        // The desk may not know yet what the user just opened. Until then, the page keeps what it has.
        if let (Some(page), Some(old)) = (self.state.page, &old)
            && view.item(page.item).is_none()
        {
            view.opened = old.item(page.item).cloned();
        }
        self.state.settings.keep(old.as_ref(), &view);
        self.view = Some(view);
    }

    /// Takes the answer to something that the user asked for. It's shown where they asked.
    pub fn answer(&mut self, answer: Answer) {
        match answer {
            Answer::WrongFolder => self.state.is_wrong_folder = true,
            answer => self.state.privacy.answer(answer),
        }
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
        let before = state.shown();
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
        // Everything under the bar at the top, or under the notice
        let above = if notice.is_some() { GAP } else { 16.0 };
        let whole = Rect::from_x_y_ranges(window.x_range(), space.top() - above..=bottom.top());
        let facts = view.dashboard.as_ref().map(|dashboard| Facts {
            dashboard,
            clock: &self.clock,
            view: state.days,
        });
        let facts = facts.as_ref();
        if facts.is_none() {
            // When there are prices again, no page of an item is open
            (state.page, state.search) = (None, Search::default());
        }
        let item = state.page.and_then(|page| view.item(page.item));
        match (state.tab, facts, item) {
            _ if view.is_deleted => privacy::deleted(ui, whole, state),
            (_, Some(facts), Some(item)) => page::show(ui, whole, above, item, view, facts, state),
            (Tab::Dashboard, Some(facts), None) => dashboard_in(ui, space, view, facts, state),
            (Tab::Dashboard, None, _) => {
                if view.problem.is_none() {
                    let top = if notice.is_some() { space } else { whole };
                    first::show(ui, whole.with_min_y(top.top()), view, state);
                }
            }
            (Tab::Settings, ..) => {
                settings::show(ui, whole, above, view, facts, &self.clock, state);
            }
            (Tab::Privacy, ..) => {
                let downloads = self.downloads.as_deref();
                privacy::show(ui, whole, above, view, downloads, state);
            }
        }
        for field in [Finder::Search, Finder::Watchlist] {
            search::show(&ctx, field, view, facts, state);
        }
        frame::status(ui, bottom, view, &self.clock);
        menu::show(&ctx, view, state);
        let can_go_back = state.page.is_some() || state.tab != Tab::Dashboard;
        if can_go_back && ctx.input(|input| input.key_pressed(Key::Escape)) {
            go_back(&ctx, state);
        }
        state.hover.show(&ctx);
        keep_keyboard(&ctx, state);

        // The chart comes before the table, so what the user did there takes one more pass
        let item = state.hover.item;
        if state.item != item || state.shown() != before {
            state.item = item;
            ctx.request_discard("something above it changed");
        }
    }
}

/// What Esc does if nothing smaller is open
fn go_back(ctx: &Context, state: &mut State) {
    // egui takes it away for Esc
    let had_keyboard = state.keyboard.is_some();
    if state.page.is_some() {
        page::close(ctx, state);
    } else if !state.privacy.take_back(ctx, had_keyboard) {
        let from = state.from;
        state.go_to(Tab::Dashboard, None);
        if let Some(from) = from {
            parts::go_on(ctx, from);
        }
    }
    if had_keyboard && focused(ctx).is_none() {
        // The pointer led there, so there's no way back for the keyboard
        parts::go_on(ctx, frame::tab_id(state.tab));
    }
}

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|memory| memory.focused())
}

/// What has the keyboard can go away, or turn off. Then it goes on at the open tab, unless that was a click. From
/// nowhere, it would start at the top again, and a screen reader has nothing to say.
fn keep_keyboard(ctx: &Context, state: &mut State) {
    let can_have_it = |id| {
        let control = ctx.viewport(|window| window.this_pass.widgets.get(id).copied());
        control.is_some_and(|control| control.sense.is_focusable())
    };
    let (last, now) = (state.keyboard, focused(ctx));
    let has_moved = now.is_some() && now != last;
    if let Some(last) = last.filter(|last| !has_moved && !can_have_it(*last)) {
        if parts::has_clicked(ctx) {
            ctx.memory_mut(|memory| memory.surrender_focus(last));
        } else {
            parts::go_on(ctx, frame::tab_id(state.tab));
            ctx.request_repaint();
        }
    }
    state.keyboard = focused(ctx);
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
    // Holding one of these keys is one press. Otherwise it would press what it opened too.
    let is_held = |event: &Event| match event {
        Event::Key { key, repeat, .. } => {
            *repeat && matches!(key, Key::Enter | Key::Space | Key::Escape)
        }
        _ => false,
    };
    ctx.input_mut(|input| input.events.retain(|event| !is_held(event)));
    let mut by_keyboard = state.hover.by_keyboard;
    // The keys for the days do nothing where there aren't any, or while the user types
    let has_days = state.tab == Tab::Dashboard || state.page.is_some();
    let is_busy = state.menu.is_some() || ctx.text_edit_focused() || !has_days;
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
            if input.key_pressed(key) && input.modifiers.is_none() && !is_busy {
                state.days = days;
            }
        }
    });
    // Nothing beside an open menu explains itself. It could cover the menu.
    let is_beside = |search: &Search| search.is_on_menu(ctx) == Some(false);
    let is_off = state.menu.is_some() || is_beside(&state.search) || is_beside(&state.settings.add);
    state.hover = Hover::new(by_keyboard, is_off);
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
