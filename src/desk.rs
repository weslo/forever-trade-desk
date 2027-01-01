//! Works for the window, on a thread of its own: it loads what the window shows, and saves what the user picks there. So
//! the window never waits for the saved data.

use std::collections::BTreeMap;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::dashboard::{Dashboard, Item};
use crate::market::Market;
use crate::search;
use crate::signals::Thresholds;
use crate::storage::{Error, KnownMarket, List, Storage};
use crate::watch::{Problem, Status, Watcher};

/// The setting for the market that the user picked
const MARKET: &str = "market";

/// How long it waits before it tries again to save or load something. The tests don't have that much time.
const LATER: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 10_000 });

/// Everything the window shows
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub status: Status,
    /// Why the saved data can't be shown or changed. The watcher has its own problems, in its status.
    pub problem: Option<Problem>,
    /// The markets that have prices
    pub markets: Vec<KnownMarket>,
    /// It's nothing if there are no prices.
    pub dashboard: Option<Arc<Dashboard>>,
    /// The last item that the user took out of the table
    pub gone: Option<Gone>,
    /// The item that the user opened last, if it isn't in the table
    pub opened: Option<Item>,
    /// It's nothing while the user isn't looking for an item.
    pub found: Option<Found>,
}

impl View {
    /// An item that's in the table, that was opened or that the search found
    pub fn item(&self, id: u32) -> Option<&Item> {
        let shown = self.dashboard.iter().flat_map(|dashboard| &dashboard.items);
        let found = self.found.iter().flat_map(|found| &found.items);
        let mut all = shown.chain(&self.opened).chain(found);
        all.find(|item| item.id == id)
    }
}

/// What a search found
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// What the user typed
    pub text: String,
    /// The best ones come first.
    pub items: Vec<Item>,
}

/// An item that the user took out of the table. It can still come back.
#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    pub item: Item,
    /// Its place among the dashboard's items
    pub place: usize,
    /// If it's hidden. Otherwise it was only there because it was watched.
    pub is_hidden: bool,
}

/// What the window can ask for
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Watch(u32),
    StopWatching(u32),
    Hide(u32),
    /// Puts a hidden item back on the dashboard.
    Unhide(u32),
    /// Brings back the last item that was taken out of the table.
    Undo,
    /// Loads an item that isn't in the table, and keeps it up to date.
    Open(u32),
    /// Looks for items by their name or number. Without a text, it stops looking.
    Find(String),
    Show(Market),
    /// Looks for the game in a folder that the user picked.
    UseFolder(PathBuf),
    /// Tries to open the saved data once more.
    TryAgain,
    /// Starts again with a new file, and sets the old one aside.
    StartNewFile,
}

enum Job {
    Order(Order),
    News(Status),
    Close,
}

pub struct Desk {
    jobs: Sender<Job>,
    views: Receiver<View>,
    thread: Option<JoinHandle<()>>,
}

impl Desk {
    /// `folder` is the app's own. `find` looks for the game's folder, and `wake` is called whenever there's a new view.
    pub fn start(
        folder: PathBuf,
        find: impl Fn() -> Option<PathBuf> + Clone + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (jobs, todo) = mpsc::channel();
        let (send, views) = mpsc::channel();
        let news = jobs.clone();
        let watch = {
            let folder = folder.clone();
            move || {
                let news = news.clone();
                Watcher::start(folder.clone(), find.clone(), move |status| {
                    let _ = news.send(Job::News(status.clone()));
                })
            }
        };
        let worker = Worker {
            folder,
            storage: None,
            watcher: Some(watch()),
            watch: Box::new(watch),
            tell: Box::new(move |view| {
                let _ = send.send(view.clone());
                wake();
            }),
            view: View::default(),
            told: None,
            unsaved: vec![],
            unhidden: vec![],
            was_shown: BTreeMap::new(),
            picked: None,
            opened: None,
            text: String::new(),
        };
        Self {
            jobs,
            views,
            thread: Some(thread::spawn(move || worker.run(&todo))),
        }
    }

    pub fn ask(&self, order: Order) {
        let _ = self.jobs.send(Job::Order(order));
    }

    /// The newest view, if there's one that the window doesn't have yet
    pub fn news(&self) -> Option<View> {
        self.views.try_iter().last()
    }

    /// Saves what's still to be saved, and stops.
    pub fn close(&mut self) {
        let _ = self.jobs.send(Job::Close);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    /// The app's own
    folder: PathBuf,
    storage: Option<Storage>,
    /// Starts the watcher
    watch: Box<dyn Fn() -> Watcher + Send>,
    watcher: Option<Watcher>,
    tell: Box<dyn Fn(&View) + Send>,
    view: View,
    /// What the window knows. It's nothing if it still waits for the first view.
    told: Option<View>,
    /// The items that the user put on a list or took off, until that's saved. The last one is at the end.
    unsaved: Vec<(u32, Option<List>)>,
    /// The items that the user wants back on the dashboard, until that's loaded
    unhidden: Vec<u32>,
    /// The items that the user hid, and if they were on the dashboard until then. Only those that were go back there.
    was_shown: BTreeMap<u32, bool>,
    /// The market that the user picked, until that's saved
    picked: Option<Market>,
    /// The item that the user opened last
    opened: Option<u32>,
    /// What the user is looking for
    text: String,
}

impl Worker {
    fn run(mut self, todo: &Receiver<Job>) {
        self.view.problem = self.load().err().map(Problem::from);
        self.tell();
        loop {
            let has_problem = self.view.problem.is_some();
            let pause = if has_problem { LATER } else { Duration::MAX };
            let job = match todo.recv_timeout(pause) {
                Ok(job) => Some(job),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let is_closed = self.work(job.into_iter().chain(todo.try_iter()));
            self.tell();
            if is_closed {
                return;
            }
        }
    }

    /// Does everything that waits, and then loads the numbers once. It says if this was the last of it.
    fn work(&mut self, jobs: impl Iterator<Item = Job>) -> bool {
        let mut followed = Ok(());
        // After a problem, maybe it works now
        let mut is_old = self.view.problem.is_some();
        let mut is_looking = false;
        let mut is_closed = false;
        for job in jobs {
            match job {
                Job::News(status) => {
                    // The number of files starts again with each watcher, but not the times
                    let read = |status: &Status| (status.files_read, status.updates.clone());
                    is_old |= read(&status) != read(&self.view.status);
                    self.view.status = status;
                }
                Job::Order(order) => {
                    // These change nothing on the dashboard
                    if matches!(order, Order::Open(_) | Order::Find(_)) {
                        is_looking = true;
                    } else {
                        is_old = true;
                    }
                    followed = followed.and(self.follow(order));
                }
                Job::Close => is_closed = true,
            }
        }
        if is_closed {
            let _ = self.save();
        } else if is_old {
            self.save_and_load(followed);
            // Only the busiest items are on the dashboard without a star
            if self.view.problem.is_none() {
                for item in mem::take(&mut self.unhidden) {
                    if !self.is_on_dashboard(item) {
                        let followed = self.follow(Order::Watch(item));
                        self.save_and_load(followed);
                    }
                }
            }
        } else if is_looking {
            self.view.problem = self.look().err().map(Problem::from);
        }
        is_closed
    }

    fn save_and_load(&mut self, followed: Result<(), Error>) {
        let saved = followed.and_then(|()| self.save());
        self.view.problem = saved.and(self.load()).err().map(Problem::from);
    }

    fn is_on_dashboard(&self, id: u32) -> bool {
        let mut items = self
            .view
            .dashboard
            .iter()
            .flat_map(|dashboard| &dashboard.items);
        items.any(|item| item.id == id)
    }

    fn follow(&mut self, order: Order) -> Result<(), Error> {
        let is_back = matches!(order, Order::Unhide(_));
        let (item, list) = match order {
            Order::Watch(item) => (item, Some(List::Watchlist)),
            Order::StopWatching(item) => (item, None),
            Order::Hide(item) => (item, Some(List::Hidden)),
            Order::Unhide(item) => {
                let is_it = |gone: &mut Gone| gone.item.id == item;
                match self.view.gone.take_if(is_it) {
                    Some(gone) => self.bring_back(gone),
                    None => (item, None),
                }
            }
            Order::Undo => match self.view.gone.take() {
                Some(gone) => self.bring_back(gone),
                None => return Ok(()),
            },
            Order::Open(item) => {
                self.opened = Some(item);
                return Ok(());
            }
            Order::Find(text) => {
                self.text = text;
                return Ok(());
            }
            Order::Show(market) => {
                self.picked = Some(market);
                return Ok(());
            }
            Order::UseFolder(folder) => {
                if let Some(watcher) = &self.watcher {
                    watcher.use_folder(folder);
                }
                return Ok(());
            }
            Order::TryAgain => {
                self.stop();
                self.watcher = Some((self.watch)());
                return Ok(());
            }
            Order::StartNewFile => {
                let mut problems = self.view.problem.iter().chain(&self.view.status.problems);
                if !problems.any(|problem| matches!(problem, Problem::Storage { .. })) {
                    // It works again, such as after the first of two clicks
                    return Ok(());
                }
                self.stop();
                let new = Storage::open_new(&self.folder);
                self.watcher = Some((self.watch)());
                self.storage = Some(new?);
                self.view.problem = None;
                // The lists start again too. With an item on the watchlist, the addon's wouldn't come back.
                self.unsaved.clear();
                self.unhidden.clear();
                self.was_shown.clear();
                return Ok(());
            }
        };
        let was_shown = if list == Some(List::Hidden) {
            // A second click can come before the window hears of the first. By then, it isn't there any more.
            let is_shown = self.is_on_dashboard(item);
            *self.was_shown.entry(item).or_insert(is_shown)
        } else {
            self.was_shown.remove(&item).unwrap_or(true)
        };
        // The window shows what the user picked before it's saved
        self.move_to(list, item);
        self.tell();
        self.unsaved.retain(|(other, _)| *other != item);
        self.unsaved.push((item, list));
        self.unhidden.retain(|other| *other != item);
        if is_back && was_shown {
            self.unhidden.push(item);
        }
        Ok(())
    }

    /// Tells the window, but only if there's something new to show.
    fn tell(&mut self) {
        if self.told.as_ref() != Some(&self.view) {
            (self.tell)(&self.view);
            self.told = Some(self.view.clone());
        }
    }

    /// Shows an item as it is on a list, or on none.
    fn move_to(&mut self, list: Option<List>, id: u32) {
        let is_hidden = list == Some(List::Hidden);
        let is_watched = list == Some(List::Watchlist);
        let View {
            dashboard: Some(dashboard),
            gone,
            opened,
            found,
            ..
        } = &mut self.view
        else {
            return;
        };
        let items = &mut Arc::make_mut(dashboard).items;
        if let Some(place) = items.iter().position(|item| item.id == id) {
            if is_hidden || !(is_watched || items[place].is_key) {
                let item = items.remove(place);
                if self.opened == Some(id) {
                    *opened = Some(item.clone());
                }
                *gone = Some(Gone {
                    item,
                    place,
                    is_hidden,
                });
            } else {
                items[place].is_watched = is_watched;
            }
        }
        let found = found.iter_mut().flat_map(|found| &mut found.items);
        for item in found.chain(opened).filter(|item| item.id == id) {
            (item.is_hidden, item.is_watched) = (is_hidden, is_watched);
        }
    }

    /// Puts an item back in the table. It says which one, and the list that it was on.
    fn bring_back(&mut self, gone: Gone) -> (u32, Option<List>) {
        let id = gone.item.id;
        let list = gone.item.is_watched.then_some(List::Watchlist);
        if let Some(dashboard) = &mut self.view.dashboard {
            let items = &mut Arc::make_mut(dashboard).items;
            items.insert(gone.place.min(items.len()), gone.item);
        }
        (id, list)
    }

    /// Closes the saved data everywhere in the app, so that its file can be moved.
    fn stop(&mut self) {
        self.storage = None;
        if let Some(watcher) = self.watcher.take() {
            watcher.stop();
        }
        // The next one starts to count again, and the problems were this one's
        self.view.status = Status::default();
    }

    /// Does something with the saved data. After a problem, it's opened again the next time, because the user can put
    /// back another file. But while another program is changing it, it can often still be read.
    fn with_storage<T>(
        &mut self,
        work: impl FnOnce(&Storage) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let storage = match self.storage.take() {
            Some(storage) => storage,
            None => Storage::open(&self.folder)?,
        };
        let result = work(&storage);
        if matches!(result, Ok(_) | Err(Error::InUse)) {
            self.storage = Some(storage);
        }
        result
    }

    /// Saves what the user picked. It stops at the first thing that can't be saved, and keeps the rest for the next
    /// time.
    fn save(&mut self) -> Result<(), Error> {
        while let Some((item, list)) = self.unsaved.first().copied() {
            self.with_storage(|storage| match list {
                Some(list) => storage.put_on(list, item),
                None => storage.take_off(item),
            })?;
            self.unsaved.remove(0);
        }
        if let Some(market) = self.picked.clone() {
            self.with_storage(|storage| storage.set(MARKET, market.name()))?;
            self.picked = None;
        }
        Ok(())
    }

    /// Loads what the window shows. If that fails, it keeps what it had.
    fn load(&mut self) -> Result<(), Error> {
        let (unsaved, picked) = (self.unsaved.clone(), self.picked.clone());
        let asked = self.asked();
        let (markets, dashboard, looked) = self.with_storage(|storage| {
            let _held = storage.hold()?;
            let markets = storage.markets()?;
            let picked = match picked {
                Some(market) => Some(market.name().to_owned()),
                None => storage.setting(MARKET)?,
            };
            let is_picked = |known: &&KnownMarket| Some(known.market.name()) == picked.as_deref();
            let newest = markets.iter().max_by_key(|known| known.newest);
            let market = markets.iter().find(is_picked).or(newest);

            let lists = lists(storage, unsaved)?;
            let [watched, hidden] = &lists;
            let thresholds = Thresholds::default();
            let load = |market| Dashboard::load(storage, market, watched, hidden, &thresholds);
            let dashboard = market.map(load).transpose()?;
            let look = |dashboard| look(storage, dashboard, &lists, asked);
            let looked = dashboard.as_ref().map(look).transpose()?;
            Ok((markets, dashboard, looked))
        })?;
        (self.view.opened, self.view.found) = looked.unwrap_or_default();
        self.view.markets = markets;
        let market = |dashboard: &Dashboard| dashboard.market.clone();
        let is_same_market =
            self.view.dashboard.as_deref().map(market) == dashboard.as_ref().map(market);
        let is_back = |gone: &Gone| {
            let mut items = dashboard.iter().flat_map(|dashboard| &dashboard.items);
            items.any(|item| item.id == gone.item.id)
        };
        self.view.gone = self
            .view
            .gone
            .take()
            .filter(|gone| is_same_market && !is_back(gone));
        self.view.dashboard = dashboard.map(Arc::new);
        Ok(())
    }

    /// Loads only the item that the user opened, and what the search finds.
    fn look(&mut self) -> Result<(), Error> {
        let Some(dashboard) = self.view.dashboard.clone() else {
            return Ok(());
        };
        let (unsaved, asked) = (self.unsaved.clone(), self.asked());
        let looked = self.with_storage(|storage| {
            let _held = storage.hold()?;
            let lists = lists(storage, unsaved)?;
            look(storage, &dashboard, &lists, asked)
        })?;
        (self.view.opened, self.view.found) = looked;
        Ok(())
    }

    fn asked(&self) -> Asked {
        let text = self.text.clone();
        let found = self.view.found.iter().filter(|found| found.text == text);
        Asked {
            opened: self.opened,
            found: found
                .flat_map(|found| &found.items)
                .map(|item| item.id)
                .collect(),
            text,
        }
    }
}

/// What the user wants to see besides the dashboard
struct Asked {
    /// The item that was opened last
    opened: Option<u32>,
    /// The text to look for
    text: String,
    /// The items that it already found
    found: Vec<u32>,
}

/// The items on the watchlist and the hidden ones, with what isn't saved yet
fn lists(storage: &Storage, unsaved: Vec<(u32, Option<List>)>) -> Result<[Vec<u32>; 2], Error> {
    let mut watched = storage.items_on(List::Watchlist)?;
    let mut hidden = storage.items_on(List::Hidden)?;
    for (item, list) in unsaved {
        for (one, items) in [(List::Watchlist, &mut watched), (List::Hidden, &mut hidden)] {
            if list != Some(one) {
                items.retain(|other| *other != item);
            } else if !items.contains(&item) {
                items.push(item);
            }
        }
    }
    Ok([watched, hidden])
}

/// The item that was opened, if it isn't on the dashboard, and the ones that fit the text
fn look(
    storage: &Storage,
    dashboard: &Dashboard,
    [watched, hidden]: &[Vec<u32>; 2],
    asked: Asked,
) -> Result<(Option<Item>, Option<Found>), Error> {
    let Asked {
        opened,
        text,
        mut found,
    } = asked;
    let shown: Vec<_> = dashboard.items.iter().map(|item| item.id).collect();
    let load = |ids: &[u32]| dashboard.load_items(storage, ids, watched, hidden);
    let opened = opened.filter(|id| !shown.contains(id));
    let opened = load(opened.as_slice())?.pop();
    if text.trim().is_empty() {
        return Ok((opened, None));
    }
    // The same text keeps what it found. Otherwise, a click on a star could move the items under the pointer.
    if found.is_empty() {
        found = search::find(storage, &text, &shown)?;
    }
    let items = load(&found)?;
    Ok((opened, Some(Found { text, items })))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use rusqlite::Connection;

    use super::*;
    use crate::market::{Kind, MarketReport, Price, Report, Source};
    use crate::storage::Update;
    use crate::test_folder::{Folder, file, file_of};
    use crate::watch::Game;

    const DAY: i64 = 24 * 60 * 60;
    /// 28 December 2026
    const LAST_DAY: i64 = 20_815;

    /// Makes the saved data refuse everything that's put on a list.
    const REFUSE: &str =
        "CREATE TRIGGER refuse BEFORE INSERT ON lists BEGIN SELECT raise(ABORT, 'no'); END";
    const ALLOW: &str = "DROP TRIGGER refuse";

    /// The app without its window, on a computer with a made-up game
    struct App {
        desk: Desk,
        /// What the window would show
        view: View,
    }

    impl App {
        fn start(folder: &Folder) -> Self {
            let game = folder.0.join("_forever_");
            fs::create_dir_all(addon(folder).parent().unwrap()).unwrap();
            let find = move || Some(game.clone());
            let desk = Desk::start(folder.0.join("App"), find, || {});
            let view = desk.views.recv().unwrap();
            Self { desk, view }
        }

        /// Waits until the window would show this.
        fn wait(&mut self, what: impl Fn(&View) -> bool) {
            let start = Instant::now();
            while !what(&self.view) {
                let left = Duration::from_secs(20).saturating_sub(start.elapsed());
                self.view = self.desk.views.recv_timeout(left).unwrap();
            }
        }

        /// Closes the app and opens it again.
        fn restart(mut self, folder: &Folder) -> Self {
            self.desk.close();
            Self::start(folder)
        }

        /// What's in the table, and if it's watched
        fn items(&self) -> Vec<(u32, bool)> {
            let dashboard = self.view.dashboard.as_ref().unwrap();
            let items = dashboard.items.iter();
            items.map(|item| (item.id, item.is_watched)).collect()
        }

        fn market(&self) -> &str {
            self.view.dashboard.as_ref().unwrap().market.name()
        }
    }

    impl Drop for App {
        /// Otherwise it goes on without the test, and Windows can't delete its folder.
        fn drop(&mut self) {
            self.desk.close();
        }
    }

    /// The file that the addon saves in the game
    fn addon(folder: &Folder) -> PathBuf {
        file_of(&folder.0.join("_forever_"), "TEST")
    }

    /// Saves a week of prices for a market. The first of these items is the busiest one, and there's too little of the
    /// last one to be a key item.
    fn save(folder: &Folder, market: &str, items: &[u32], last_day: i64) {
        let last = items.len() - 1;
        let prices = items.iter().enumerate().flat_map(|(n, item)| {
            (0..7).map(move |ago| Price {
                item: *item,
                time: (last_day - ago) * DAY,
                kind: Kind::Daily,
                price: 100_000 - 1000 * n as i64,
                quantity: Some(if n == last { 1 } else { 100 }),
            })
        });
        let report = MarketReport {
            prices: prices.collect(),
            ..MarketReport::default()
        };
        let report = Report {
            markets: [(Market::named(market).unwrap(), report)].into(),
            ..Report::default()
        };
        let mut storage = Storage::open(&folder.0.join("App")).unwrap();
        storage.add(Source::Undermine, report).unwrap();
    }

    fn market(name: &str) -> Market {
        Market::named(name).unwrap()
    }

    /// Another program that has the saved data open
    fn saved_data(folder: &Folder) -> Connection {
        Connection::open(folder.0.join("App/forever-trade-desk.db")).unwrap()
    }

    /// Only the part that works for the window. It has loaded what's saved.
    fn worker(folder: &Folder) -> Worker {
        let app = folder.0.join("App");
        let mut worker = Worker {
            folder: app.clone(),
            storage: None,
            watch: Box::new(move || Watcher::start(app.clone(), || None, |_| {})),
            watcher: None,
            tell: Box::new(|_| {}),
            view: View::default(),
            told: None,
            unsaved: vec![],
            unhidden: vec![],
            was_shown: BTreeMap::new(),
            picked: None,
            opened: None,
            text: String::new(),
        };
        worker.load().unwrap();
        worker
    }

    /// What's saved on both lists, and the market that the user picked
    fn picks(folder: &Folder) -> ([Vec<u32>; 2], Option<String>) {
        let storage = Storage::open(&folder.0.join("App")).unwrap();
        let lists = [List::Watchlist, List::Hidden];
        let lists = lists.map(|list| storage.items_on(list).unwrap());
        (lists, storage.setting(MARKET).unwrap())
    }

    #[test]
    fn it_shows_what_is_saved_and_then_what_is_new() {
        let folder = Folder::new("desk-news");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut app = App::start(&folder);
        // Everything that was saved is in the first view
        assert_eq!((app.market(), app.view.markets.len()), ("us-pvp-horde", 1));
        assert_eq!(app.items(), [(1, false), (2, false)]);
        assert_eq!(app.view.problem, None);

        // The addon saves something, for another market
        fs::write(addon(&folder), file("[2589] = \"xjgh,2i,28,5;\",")).unwrap();
        app.wait(|view| view.markets.len() == 2);
        // The newest price is still from the first one
        assert_eq!(app.market(), "us-pvp-horde");
        app.wait(|view| view.status.reading.is_none());
        assert_eq!(app.view.status.updates.last().unwrap().prices, 1);
        app.desk.close();
    }

    #[test]
    fn what_the_user_picks_survives_a_restart() {
        let folder = Folder::new("desk-picks");
        save(&folder, "us-pvp-horde", &[1, 2, 3, 4], LAST_DAY);
        save(&folder, "eu-normal-alliance", &[1, 5, 4], LAST_DAY - 1);
        let mut app = App::start(&folder);
        assert_eq!(app.items(), [(1, false), (2, false), (3, false)]);
        for order in [Order::Watch(3), Order::Hide(1), Order::Watch(2)] {
            app.desk.ask(order);
        }
        app.wait(|view| {
            let items = &view.dashboard.as_ref().unwrap().items;
            items.len() == 2 && items.iter().all(|item| item.is_watched)
        });
        app.desk.ask(Order::StopWatching(2));
        app.wait(|view| !view.dashboard.as_ref().unwrap().items[0].is_watched);
        app.desk.ask(Order::Show(market("eu-normal-alliance")));
        app.wait(|view| view.markets.len() == 2 && view.gone.is_none());
        // It's hidden in every market
        assert_eq!(
            (app.market(), app.items()),
            ("eu-normal-alliance", vec![(5, false), (3, true)])
        );

        let mut app = app.restart(&folder);
        assert_eq!(
            (app.market(), app.items()),
            ("eu-normal-alliance", vec![(5, false), (3, true)])
        );
        app.desk.ask(Order::Show(market("us-pvp-horde")));
        app.wait(|view| view.dashboard.as_ref().unwrap().market.name() == "us-pvp-horde");
        assert_eq!(app.items(), [(2, false), (3, true)]);

        // Without prices for the market that was picked, it's the one with the newest price
        app.desk.ask(Order::Show(market("tw-pvp-horde")));
        let app = app.restart(&folder);
        assert_eq!(app.market(), "us-pvp-horde");
    }

    #[test]
    fn an_item_that_left_the_table_can_come_back() {
        let folder = Folder::new("desk-undo");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut app = App::start(&folder);
        // Nothing left it yet
        app.desk.ask(Order::Undo);
        app.desk.ask(Order::Watch(3));
        app.wait(|view| view.dashboard.as_ref().unwrap().items.len() == 3);
        let before = app.items();
        assert_eq!(before, [(1, false), (2, false), (3, true)]);

        for (order, item, place, is_hidden) in [
            (Order::Hide(2), 2, 1, true),
            // It isn't one of the busiest
            (Order::StopWatching(3), 3, 2, false),
            (Order::Hide(3), 3, 2, true),
        ] {
            app.desk.ask(order);
            app.wait(|view| view.gone.is_some());
            let gone = app.view.gone.as_ref().unwrap();
            assert_eq!(
                (gone.item.id, gone.place, gone.is_hidden),
                (item, place, is_hidden)
            );
            // New prices don't change that
            save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
            app.desk.ask(Order::Show(market("us-pvp-horde")));
            app.desk.ask(Order::Undo);
            app.wait(|view| view.gone.is_none());
            assert_eq!(app.items(), before);
            app = app.restart(&folder);
            assert_eq!(app.items(), before);
        }

        // What's hidden also comes back when it gets a star
        app.desk.ask(Order::Hide(1));
        app.wait(|view| view.gone.is_some());
        app.desk.ask(Order::Watch(1));
        app.wait(|view| view.gone.is_none());
        assert_eq!(app.items(), [(1, true), (2, false), (3, true)]);
    }

    #[test]
    fn what_was_hidden_long_ago_can_come_back() {
        let folder = Folder::new("desk-unhide");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut app = App::start(&folder);
        for order in [Order::Watch(2), Order::Hide(3), Order::Hide(1)] {
            app.desk.ask(order);
        }
        app.wait(|view| view.dashboard.as_ref().unwrap().items.len() == 1);
        let mut app = app.restart(&folder);
        assert_eq!(
            (app.items(), app.view.gone.is_none()),
            (vec![(2, true)], true)
        );

        // One of the busiest is back as it was. The other one isn't, so it needs a star to be there.
        app.desk.ask(Order::Unhide(1));
        app.wait(|view| view.dashboard.as_ref().unwrap().items.len() == 2);
        app.desk.ask(Order::Unhide(3));
        app.wait(|view| view.dashboard.as_ref().unwrap().items.len() == 3);
        let all = [(1, false), (2, true), (3, true)];
        assert_eq!(app.items(), all);
        let app = app.restart(&folder);
        assert_eq!(app.items(), all);

        // If the user only just hid it, it gets its place and its star back
        for order in [Order::Hide(2), Order::Unhide(2)] {
            app.desk.ask(order);
        }
        assert_eq!(app.restart(&folder).items(), all);
    }

    #[test]
    fn only_the_last_thing_that_the_user_picks_for_an_item_counts() {
        let folder = Folder::new("desk-last-pick");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let mut picked = |orders: &[Order]| {
            worker.work([Job::Order(Order::Hide(3))].into_iter());
            // As if that was long ago
            worker.view.gone = None;
            worker.was_shown.clear();
            worker.work(orders.iter().cloned().map(Job::Order));
            picks(&folder).0
        };
        let unhide = || Order::Unhide(3);
        assert_eq!(picked(&[unhide()]), [vec![3], vec![]]);
        assert_eq!(picked(&[unhide(), Order::Hide(3)]), [vec![], vec![3]]);
        assert_eq!(
            picked(&[unhide(), Order::StopWatching(3)]),
            [vec![], vec![]]
        );
        assert_eq!(picked(&[unhide(), Order::Hide(1)]), [vec![3], vec![1]]);
        // Another one that has only just left stays where it is
        assert_eq!(picked(&[Order::Hide(1), unhide()]), [vec![3], vec![1]]);
    }

    #[test]
    fn what_was_not_on_the_dashboard_does_not_go_there() {
        let folder = Folder::new("desk-elsewhere");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let worker = &mut worker(&folder);
        let picked = |worker: &mut Worker, orders: &[Order]| {
            for order in orders {
                worker.work([Job::Order(order.clone())].into_iter());
            }
            picks(&folder).0
        };
        let (hide, unhide) = (|| Order::Hide(3), || Order::Unhide(3));
        // This one isn't one of the busiest, so the user hides it on its own page
        assert_eq!(picked(worker, &[Order::Open(3), hide()]), [vec![], vec![3]]);
        assert_eq!(picked(worker, &[unhide()]), [[]; 2]);
        assert_eq!(picked(worker, &[hide(), unhide()]), [[]; 2]);
        // Now it's on the dashboard when the user hides it, and then another one
        let orders = [hide(), Order::Watch(3), hide(), Order::Hide(1)];
        assert_eq!(picked(worker, &orders), [vec![], vec![3, 1]]);
        assert_eq!(picked(worker, &[unhide()]), [vec![3], vec![1]]);
        // A second click can come before the window hears of the first
        let orders = [hide(), hide(), Order::Hide(2)];
        assert_eq!(picked(worker, &orders), [vec![], vec![1, 3, 2]]);
        assert_eq!(picked(worker, &[unhide()]), [vec![3], vec![1, 2]]);

        // With a new file, where it was before doesn't count any more
        assert_eq!(picked(worker, &[hide()]), [vec![], vec![1, 2, 3]]);
        worker.view.problem = Some(Problem::Storage {
            is_full: false,
            why: "No".into(),
        });
        assert_eq!(picked(worker, &[Order::StartNewFile]), [[]; 2]);
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        assert_eq!(picked(worker, &[Order::Open(3), hide(), unhide()]), [[]; 2]);
        worker.stop();
    }

    #[test]
    fn any_item_can_be_opened_and_stays_up_to_date() {
        let folder = Folder::new("desk-open");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        save(&folder, "eu-normal-alliance", &[3, 4, 1], LAST_DAY - 1);
        let mut worker = worker(&folder);
        let dashboard = worker.view.dashboard.clone().unwrap();
        let mut work = |order: Order| {
            worker.work([Job::Order(order)].into_iter());
            worker.view.clone()
        };
        // It's in the table already
        let view = work(Order::Open(1));
        assert_eq!((&view.opened, view.item(1).unwrap().id), (&None, 1));
        assert_eq!(view.item(3), None);

        let view = work(Order::Open(3));
        let item = view.item(3).unwrap();
        assert_eq!(Some(item), view.opened.as_ref());
        assert_eq!((item.daily.len(), item.numbers.listed), (7, Some(1)));
        assert!(!item.is_key && !item.is_watched && !item.is_hidden);
        // The dashboard wasn't loaded again for that
        assert!(Arc::ptr_eq(view.dashboard.as_ref().unwrap(), &dashboard));

        // It follows what the user picks, and it's the same item in another market
        let view = work(Order::Watch(3));
        assert_eq!(
            (&view.opened, view.item(3).unwrap().is_watched),
            (&None, true)
        );
        let view = work(Order::Hide(3));
        let item = view.opened.as_ref().unwrap();
        assert_eq!((item.id, item.is_hidden, item.is_watched), (3, true, false));
        let view = work(Order::Show(market("eu-normal-alliance")));
        assert_eq!(view.opened.unwrap().numbers.listed, Some(100));

        // New prices
        save(&folder, "eu-normal-alliance", &[4, 3], LAST_DAY);
        let status = Status {
            files_read: 1,
            ..Status::default()
        };
        worker.work([Job::News(status)].into_iter());
        let item = worker.view.item(3).unwrap();
        assert_eq!((item.daily.len(), item.numbers.listed), (8, Some(1)));
    }

    #[test]
    fn a_search_finds_any_item_and_shows_what_the_user_picks() {
        let folder = Folder::new("desk-find");
        // "Arcane Crystal" and "Arcanite Bar" are built in, and only the second one is busy
        save(&folder, "us-pvp-horde", &[1, 12_360, 12_363], LAST_DAY);
        let mut worker = worker(&folder);
        let mut find = |order: Order| {
            let (is_search, before) = (
                matches!(order, Order::Find(_)),
                worker.view.dashboard.clone().unwrap(),
            );
            worker.work([Job::Order(order)].into_iter());
            // A search changes nothing on the dashboard, so that isn't loaded again
            let dashboard = worker.view.dashboard.as_ref().unwrap();
            assert_eq!(Arc::ptr_eq(&before, dashboard), is_search);
            let found = worker.view.found.clone().unwrap();
            let items = found.items.iter();
            let items: Vec<_> = items
                .map(|item| (item.id, item.is_watched, item.is_hidden))
                .collect();
            (found.text, items)
        };
        let text = "  arcan".to_owned();
        let both = vec![(12_360, false, false), (12_363, false, false)];
        assert_eq!(find(Order::Find(text.clone())), (text.clone(), both));
        let picked = vec![(12_360, false, true), (12_363, true, false)];
        find(Order::Hide(12_360));
        assert_eq!(find(Order::Watch(12_363)), (text, picked));
        assert_eq!(find(Order::Find("arcanit bar".into())).1, []);
        assert_eq!(find(Order::Find("1".into())).1[0].0, 1);

        let view = |worker: &mut Worker, text: &str| {
            worker.work([Job::Order(Order::Find(text.into()))].into_iter());
            worker.view.clone()
        };
        // An item that was found has everything that its page shows
        let shown = view(&mut worker, "12360");
        assert_eq!(shown.item(12_360).unwrap().daily.len(), 7);
        assert_eq!(view(&mut worker, "  ").found, None);
    }

    #[test]
    fn a_pick_shows_at_once_wherever_the_item_is() {
        let folder = Folder::new("desk-everywhere");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        for order in [Order::Open(3), Order::Find("3".into())] {
            worker.work([Job::Order(order)].into_iter());
        }
        saved_data(&folder)
            .execute_batch("ALTER TABLE names RENAME TO others")
            .unwrap();
        // Nothing can be loaded any more
        let mut shown = |order: Order| {
            worker.work([Job::Order(order)].into_iter());
            assert!(worker.view.problem.is_some());
            let found = &worker.view.found.as_ref().unwrap().items[0];
            let opened = worker.view.opened.as_ref().unwrap();
            assert_eq!(found, opened);
            (opened.id, opened.is_watched, opened.is_hidden)
        };
        assert_eq!(shown(Order::Watch(3)), (3, true, false));
        assert_eq!(shown(Order::Hide(3)), (3, false, true));
        assert_eq!(shown(Order::Unhide(3)), (3, false, false));
        // Another item that leaves the table doesn't take its place
        assert_eq!(shown(Order::Hide(1)), (3, false, false));
        worker.opened = Some(2);
        worker.work([Job::Order(Order::Hide(2))].into_iter());
        let opened = worker.view.opened.as_ref().unwrap();
        assert_eq!((opened.id, opened.is_hidden), (2, true));
        assert!(!worker.view.gone.as_ref().unwrap().item.is_hidden);
    }

    #[test]
    fn an_order_just_before_the_window_closes_is_saved() {
        let folder = Folder::new("desk-close");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let app = App::start(&folder);
        app.desk.ask(Order::Watch(2));
        let mut app = app.restart(&folder);
        assert_eq!(app.items(), [(1, false), (2, true)]);
        // The window only needs the newest view
        for order in [Order::Watch(1), Order::StopWatching(2)] {
            app.desk.ask(order);
        }
        app.desk.close();
        app.view = app.desk.news().unwrap();
        assert_eq!(app.items(), [(1, true), (2, false)]);
        // Closing it again does nothing
        app.desk.close();
        app.desk.ask(Order::Watch(2));
        assert_eq!(app.desk.news(), None);
    }

    #[test]
    fn what_cannot_be_saved_stays_on_screen_and_is_saved_later() {
        let folder = Folder::new("desk-refuse");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        save(&folder, "eu-normal-alliance", &[1, 5, 4], LAST_DAY - 1);
        let mut app = App::start(&folder);
        let saved_data = saved_data(&folder);
        saved_data.execute_batch(REFUSE).unwrap();
        for order in [Order::Watch(1), Order::Hide(2)] {
            app.desk.ask(order);
        }
        // Each of them can have a view of its own
        app.wait(|view| view.problem.is_some() && view.gone.is_some());
        assert!(matches!(
            app.view.problem,
            Some(Problem::Storage { is_full: false, .. })
        ));
        assert_eq!(app.items(), [(1, true)]);
        assert_eq!(app.view.gone.as_ref().unwrap().item.id, 2);

        // New prices and the other market still show, and nothing that was picked is lost
        save(&folder, "us-pvp-horde", &[6, 1, 2, 3], LAST_DAY + 1);
        app.wait(|view| view.dashboard.as_ref().unwrap().items.len() == 2);
        assert_eq!(app.items(), [(1, true), (6, false)]);
        app.desk.ask(Order::Show(market("eu-normal-alliance")));
        app.wait(|view| view.dashboard.as_ref().unwrap().market.name() == "eu-normal-alliance");
        assert_eq!(app.items(), [(1, true), (5, false)]);
        assert!(app.view.problem.is_some());
        assert_eq!(picks(&folder), ([vec![], vec![]], None));

        // It tries again by itself
        saved_data.execute_batch(ALLOW).unwrap();
        app.wait(|view| view.problem.is_none());
        assert_eq!(app.items(), [(1, true), (5, false)]);
        let market = Some("eu-normal-alliance".to_owned());
        assert_eq!(picks(&folder), ([vec![1], vec![2]], market));
        app.desk.close();
    }

    #[test]
    fn what_the_user_picks_shows_before_it_is_saved() {
        let folder = Folder::new("desk-at-once");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let (tell, told) = mpsc::channel();
        let app = folder.0.join("App");
        worker.tell = Box::new(move |view| {
            let shown = view.dashboard.as_ref().unwrap().items[0].is_watched;
            let saved = Storage::open(&app).unwrap().items_on(List::Watchlist);
            tell.send((shown, saved.unwrap())).unwrap();
        });
        worker.work([Job::Order(Order::Watch(1))].into_iter());
        assert_eq!(told.try_iter().collect::<Vec<_>>(), [(true, vec![])]);
        assert_eq!(picks(&folder).0, [vec![1], vec![]]);
    }

    #[test]
    fn picks_are_saved_in_their_order() {
        let folder = Folder::new("desk-order");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let shown = |worker: &Worker| -> Vec<_> {
            let items = &worker.view.dashboard.as_ref().unwrap().items;
            items
                .iter()
                .map(|item| (item.id, item.is_watched))
                .collect()
        };
        let orders = |orders: Vec<Order>| orders.into_iter().map(Job::Order);
        worker.work(orders(vec![Order::Watch(3), Order::Watch(2)]));
        worker.work(orders(vec![Order::Hide(3)]));
        let before = ([vec![2], vec![3]], None);
        assert_eq!(picks(&folder), before);

        // Closing also saves what couldn't be saved before
        for is_closing in [false, true] {
            let saved_data = saved_data(&folder);
            saved_data.execute_batch(REFUSE).unwrap();
            let order = Order::Show(market("us-pvp-horde"));
            worker.work(orders(vec![Order::Undo, order, Order::StopWatching(2)]));
            assert!(worker.view.problem.is_some());
            assert_eq!(shown(&worker), [(1, false), (2, false), (3, true)]);
            // The others wait for the first one
            assert_eq!(picks(&folder), before);

            saved_data.execute_batch(ALLOW).unwrap();
            worker.work(is_closing.then_some(Job::Close).into_iter());
            assert_eq!(worker.view.problem.is_some(), is_closing);
            assert_eq!(shown(&worker), [(1, false), (2, false), (3, true)]);
            let after = ([vec![3], vec![]], Some("us-pvp-horde".to_owned()));
            assert_eq!(picks(&folder), after);

            // Back to where it was
            worker.work(orders(vec![Order::Watch(2), Order::Hide(3)]));
            saved_data.execute_batch("DELETE FROM settings").unwrap();
            assert_eq!(
                (picks(&folder), worker.view.problem.is_some()),
                (before.clone(), false)
            );
        }
    }

    #[test]
    fn a_problem_stays_until_the_saved_data_works_again() {
        let folder = Folder::new("desk-problem");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let saved_data = saved_data(&folder);
        saved_data.execute_batch(REFUSE).unwrap();
        // The second one works
        let orders = [Order::Watch(1), Order::Undo].map(Job::Order);
        assert!(!worker.work(orders.into_iter()));
        for _ in 0..2 {
            assert!(worker.view.problem.is_some());
            worker.work([].into_iter());
        }
        saved_data.execute_batch(ALLOW).unwrap();
        worker.work([].into_iter());
        assert_eq!(worker.view.problem, None);

        saved_data
            .execute_batch("ALTER TABLE names RENAME TO others")
            .unwrap();
        worker.work([Job::Order(Order::Undo)].into_iter());
        assert!(worker.view.problem.is_some());
        // The window keeps what it had, and the user can put back another file
        assert!(worker.view.dashboard.is_some());
        assert!(worker.storage.is_none());
        saved_data
            .execute_batch("ALTER TABLE others RENAME TO names")
            .unwrap();
        worker.work([].into_iter());
        assert_eq!(worker.view.problem, None);
    }

    #[test]
    fn while_another_program_changes_the_saved_data_it_can_still_be_read() {
        let folder = Folder::new("desk-in-use");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        save(&folder, "eu-normal-alliance", &[1, 5, 4], LAST_DAY - 1);
        let mut worker = worker(&folder);
        let waits = Arc::new(AtomicU32::new(0));
        let count = {
            let waits = Arc::clone(&waits);
            move || {
                waits.fetch_add(1, Ordering::Relaxed);
            }
        };
        worker.storage.as_mut().unwrap().instead_of_waiting(count);
        let other = saved_data(&folder);
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        let show = Order::Show(market("eu-normal-alliance"));
        worker.work(
            [show, Order::Watch(1), Order::Hide(5)]
                .map(Job::Order)
                .into_iter(),
        );
        assert!(worker.view.problem.is_some());
        let dashboard = worker.view.dashboard.as_ref().unwrap();
        assert_eq!(dashboard.market, market("eu-normal-alliance"));
        // It waits once each time, and not once for each of them
        assert_eq!(waits.load(Ordering::Relaxed), 1);
        worker.work([Job::Close].into_iter());
        assert_eq!(waits.load(Ordering::Relaxed), 2);

        other.execute_batch("ROLLBACK").unwrap();
        worker.work([].into_iter());
        assert_eq!(worker.view.problem, None);
        let market = Some("eu-normal-alliance".to_owned());
        assert_eq!(picks(&folder), ([vec![1], vec![5]], market));
    }

    #[test]
    fn everything_it_shows_is_from_one_moment() {
        let folder = Folder::new("desk-moment");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let other = saved_data(&folder);
        // Another copy of the app moves the busiest item from one list to the other, again and again
        let start = "PRAGMA synchronous = off; INSERT INTO lists (item, list) VALUES (1, 1)";
        other.execute_batch(start).unwrap();
        let moves = thread::spawn(move || {
            for _ in 0..600 {
                let to_the_other = "UPDATE lists SET list = 3 - list";
                other.execute(to_the_other, []).unwrap();
                thread::sleep(Duration::from_micros(100));
            }
        });
        let mut found = [0; 2];
        while !moves.is_finished() {
            worker.load().unwrap();
            let items = &worker.view.dashboard.as_ref().unwrap().items;
            let item = items.iter().find(|item| item.id == 1);
            // It's watched, or it's hidden, but never both or neither
            assert!(item.is_none_or(|item| item.is_watched && item.is_key));
            found[usize::from(item.is_some())] += 1;
        }
        moves.join().unwrap();
        assert!(found.iter().all(|times| *times > 0));
    }

    #[test]
    fn the_watchers_problems_are_gone_when_it_starts_again() {
        let folder = Folder::new("desk-again");
        let mut worker = worker(&folder);
        for order in [Order::TryAgain, Order::StartNewFile] {
            worker.view.status.problems = vec![Problem::Storage {
                is_full: false,
                why: "No".into(),
            }];
            worker.work([Job::Order(order)].into_iter());
            assert_eq!(worker.view.status, Status::default());
        }
        worker.stop();
    }

    #[test]
    fn it_only_loads_what_can_have_changed() {
        let folder = Folder::new("desk-load");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let update = |time| Update {
            source: Source::ForeverTrading,
            time,
            prices: 1,
        };
        let status = Status {
            files_read: 1,
            updates: vec![update(1)],
            ..Status::default()
        };
        worker.work([Job::News(status.clone())].into_iter());
        save(&folder, "eu-normal-alliance", &[1, 2, 3], LAST_DAY + 1);
        let mut news = |status: &Status| {
            assert!(!worker.work([Job::News(status.clone())].into_iter()));
            assert_eq!(&worker.view.status, status);
            worker.view.markets.len()
        };
        let reading = Status {
            reading: Some(Source::ForeverTrading),
            ..status.clone()
        };
        assert_eq!(news(&reading), 1);
        let tomorrow = Status {
            today: 1,
            ..status.clone()
        };
        assert_eq!(news(&tomorrow), 1);
        // A new watcher has also read its first file
        let updates = vec![update(2)];
        assert_eq!(news(&Status { updates, ..status }), 2);

        // The window is closing
        assert_eq!(worker.view.markets.len(), 2);
        let shown = |worker: &Worker| worker.view.dashboard.as_ref().unwrap().market.clone();
        assert_eq!(shown(&worker), market("eu-normal-alliance"));
        let order = Order::Show(market("us-pvp-horde"));
        assert!(worker.work([Job::Order(order), Job::Close].into_iter()));
        assert_eq!(shown(&worker), market("eu-normal-alliance"));
        worker.load().unwrap();
        assert_eq!(shown(&worker), market("us-pvp-horde"));
    }

    #[test]
    fn each_view_wakes_the_window_and_closing_waits_for_the_last_one() {
        let folder = Folder::new("desk-wake");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let woken = Arc::new(AtomicU32::new(0));
        let wake = {
            let woken = Arc::clone(&woken);
            move || {
                thread::sleep(Duration::from_millis(50));
                woken.fetch_add(1, Ordering::Relaxed);
            }
        };
        let mut desk = Desk::start(folder.0.join("App"), || None, wake);
        desk.ask(Order::Watch(1));
        desk.close();
        let woken = woken.load(Ordering::Relaxed);
        let views: Vec<_> = desk.views.try_iter().collect();
        assert!(woken >= 2);
        assert_eq!(views.len(), woken as usize);
        let last = views.last().unwrap().dashboard.as_ref().unwrap();
        assert!(last.items[0].is_watched);
    }

    #[test]
    fn the_window_only_hears_about_what_is_new() {
        let folder = Folder::new("desk-quiet");
        fs::create_dir_all(folder.0.join("App")).unwrap();
        fs::write(folder.0.join("App/forever-trade-desk.db"), [7; 10_000]).unwrap();
        let mut app = App::start(&folder);
        assert!(app.view.problem.is_some());
        app.wait(|view| !view.status.problems.is_empty());
        // It tries again and again
        thread::sleep(LATER * 6);
        assert_eq!(app.desk.news(), None);
    }

    #[test]
    fn a_new_file_only_has_what_the_addons_know() {
        let folder = Folder::new("desk-new-file");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        fs::create_dir_all(addon(&folder).parent().unwrap()).unwrap();
        let watch = "[\"watch\"] = {\n[7] = {\n[\"added\"] = 1,\n},\n},\n[\"realms\"]";
        let prices = file("[2589] = \"xjgh,2i,28,5;\",").replace("[\"realms\"]", watch);
        fs::write(addon(&folder), prices).unwrap();
        let mut app = App::start(&folder);
        app.wait(|view| view.markets.len() == 2 && view.status.reading.is_none());
        // It isn't set aside as long as nothing is wrong
        app.desk.ask(Order::StartNewFile);
        app.desk.ask(Order::StopWatching(7));
        app.wait(|view| view.gone.is_some());
        assert_eq!(app.view.markets.len(), 2);

        saved_data(&folder).execute_batch(REFUSE).unwrap();
        app.desk.ask(Order::Watch(1));
        app.wait(|view| view.problem.is_some());
        app.desk.ask(Order::Unhide(8));
        // The whole app has the old one open. On Windows, it can only be set aside when nobody does. A second click
        // doesn't do the same to the new one.
        for _ in 0..2 {
            app.desk.ask(Order::StartNewFile);
        }
        app.wait(|view| view.markets.len() == 1 && view.status.reading.is_none());
        assert_eq!(
            (app.market(), &app.view.problem),
            ("eu-normal-alliance", &None)
        );
        // The lists start again too
        assert_eq!(app.items(), [(7, true)]);
        app.desk.close();
        assert_eq!(picks(&folder), ([vec![7], vec![]], None));
        let files = fs::read_dir(folder.0.join("App")).unwrap();
        assert_eq!(files.count(), 2);
    }

    #[test]
    fn it_can_start_again_with_a_new_file() {
        let folder = Folder::new("desk-damaged");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let saved_data = folder.0.join("App/forever-trade-desk.db");
        let good = fs::read(&saved_data).unwrap();
        let damaged = vec![7; 10_000];
        fs::write(&saved_data, &damaged).unwrap();
        fs::create_dir_all(addon(&folder).parent().unwrap()).unwrap();
        fs::write(addon(&folder), file("[2589] = \"xjgh,2i,28,5;\",")).unwrap();

        let mut app = App::start(&folder);
        let is_damaged = |problem: &Problem| matches!(problem, Problem::Storage { why, .. } if why == "It's damaged.");
        assert!(app.view.problem.as_ref().is_some_and(is_damaged));
        assert_eq!(app.view.dashboard, None);
        // The one that reads new prices has the same problem
        app.wait(|view| view.status.problems.iter().any(is_damaged));

        // The user puts back a good one
        fs::write(&saved_data, good).unwrap();
        app.desk.ask(Order::TryAgain);
        app.wait(|view| view.markets.len() == 2);
        assert_eq!((app.market(), &app.view.problem), ("us-pvp-horde", &None));
        app.desk.ask(Order::Watch(1));
        app.desk.close();

        fs::write(&saved_data, &damaged).unwrap();
        let mut app = App::start(&folder);
        assert!(app.view.problem.as_ref().is_some_and(is_damaged));
        app.desk.ask(Order::StartNewFile);
        // The addon's prices come back by themselves
        app.wait(|view| view.dashboard.is_some());
        assert_eq!(
            (app.market(), app.view.markets.len()),
            ("eu-normal-alliance", 1)
        );
        app.wait(|view| view.status.reading.is_none());
        assert_eq!(
            (&app.view.problem, app.view.status.problems.len()),
            (&None, 0)
        );
        app.desk.close();
        let aside = folder.0.join("App/forever-trade-desk (set aside 1).db");
        assert_eq!(fs::read(aside).unwrap(), damaged);
    }

    #[test]
    fn why_a_new_file_cannot_start_is_not_lost() {
        let folder = Folder::new("desk-no-new-file");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        worker.storage = None;
        let saved_data = folder.0.join("App/forever-trade-desk.db");
        fs::write(&saved_data, [7; 10_000]).unwrap();
        // Something in the way of its journal, so it can't be set aside
        fs::create_dir(saved_data.with_extension("db-journal")).unwrap();
        let mut problem = |orders: Vec<Order>| {
            worker.work(orders.into_iter().map(Job::Order));
            worker.view.problem.clone()
        };
        let old = problem(vec![Order::TryAgain]);
        let new = problem(vec![Order::StartNewFile]);
        assert!(old.is_some() && new.is_some() && new != old);
        // Another click before it's shown
        assert_eq!(problem(vec![Order::StartNewFile, Order::Hide(1)]), new);
    }

    #[test]
    fn the_user_can_say_where_the_game_is() {
        let folder = Folder::new("desk-folder");
        let game = folder.0.join("Elsewhere/_forever_");
        fs::create_dir_all(&game).unwrap();
        let desk = Desk::start(folder.0.join("App"), || None, || {});
        let view = desk.views.recv().unwrap();
        let mut app = App { desk, view };
        app.wait(|view| view.status.game == Game::Missing);
        app.desk.ask(Order::UseFolder(folder.0.join("App")));
        app.wait(|view| view.status.is_wrong_folder);
        app.desk.ask(Order::UseFolder(folder.0.join("Elsewhere")));
        app.wait(|view| {
            matches!(
                view.status.game,
                Game::Found {
                    is_picked: true,
                    ..
                }
            )
        });
        assert!(!app.view.status.is_wrong_folder);
    }
}
