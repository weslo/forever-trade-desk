//! Works for the window, on a thread of its own: it loads what the window shows, and saves what the user picks there. So
//! the window never waits for the saved data.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use crate::dashboard::{Dashboard, Item};
use crate::market::Market;
use crate::signals::Thresholds;
use crate::storage::{Error, KnownMarket, List, Storage};
use crate::watch::{Problem, Status, Watcher};

/// The setting for the market that the user picked
const MARKET: &str = "market";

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
    /// Brings back the last item that was taken out of the table.
    Undo,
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
}

impl Worker {
    fn run(mut self, todo: &Receiver<Job>) {
        self.view.problem = self.load().err().map(Problem::from);
        (self.tell)(&self.view);
        while let Ok(job) = todo.recv() {
            let is_closed = self.work([job].into_iter().chain(todo.try_iter()));
            (self.tell)(&self.view);
            if is_closed {
                return;
            }
        }
    }

    /// Does everything that waits, and then loads the numbers once. It says if this was the last of it.
    fn work(&mut self, jobs: impl Iterator<Item = Job>) -> bool {
        let mut saved = Ok(());
        let (mut is_old, mut is_closed) = (false, false);
        for job in jobs {
            match job {
                Job::News(status) => {
                    // The number of files starts again with each watcher, but not the times
                    let read = |status: &Status| (status.files_read, status.updates.clone());
                    // After a problem, maybe the saved data can be opened now
                    is_old |=
                        read(&status) != read(&self.view.status) || self.view.problem.is_some();
                    self.view.status = status;
                }
                Job::Order(order) => {
                    is_old = true;
                    saved = saved.and(self.follow(order));
                }
                Job::Close => is_closed = true,
            }
        }
        if is_old && !is_closed {
            let loaded = self.load();
            self.view.problem = saved.and(loaded).err().map(Problem::from);
        }
        is_closed
    }

    fn follow(&mut self, order: Order) -> Result<(), Error> {
        let (item, list) = match order {
            Order::Watch(item) => (item, Some(List::Watchlist)),
            Order::StopWatching(item) => (item, None),
            Order::Hide(item) => (item, Some(List::Hidden)),
            Order::Undo => match self.view.gone.take() {
                Some(gone) => self.bring_back(gone),
                None => return Ok(()),
            },
            Order::Show(market) => return self.open()?.set(MARKET, market.name()),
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
                self.stop();
                let new = Storage::open_new(&self.folder);
                self.watcher = Some((self.watch)());
                self.storage = Some(new?);
                return Ok(());
            }
        };
        // The window shows what the user picked before it's saved
        self.move_to(list, item);
        (self.tell)(&self.view);
        let storage = self.open()?;
        match list {
            Some(list) => storage.put_on(list, item),
            None => storage.take_off(item),
        }
    }

    /// Shows an item as it is on a list, or on none.
    fn move_to(&mut self, list: Option<List>, id: u32) {
        let Some(dashboard) = &mut self.view.dashboard else {
            return;
        };
        let items = &mut Arc::make_mut(dashboard).items;
        let Some(place) = items.iter().position(|item| item.id == id) else {
            return;
        };
        let is_hidden = list == Some(List::Hidden);
        let is_watched = list == Some(List::Watchlist);
        if is_hidden || !(is_watched || items[place].is_key) {
            self.view.gone = Some(Gone {
                item: items.remove(place),
                place,
                is_hidden,
            });
        } else {
            items[place].is_watched = is_watched;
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

    fn open(&mut self) -> Result<&Storage, Error> {
        let storage = match self.storage.take() {
            Some(storage) => storage,
            None => Storage::open(&self.folder)?,
        };
        Ok(self.storage.insert(storage))
    }

    /// Loads what the window shows. If that fails, it keeps what it had.
    fn load(&mut self) -> Result<(), Error> {
        let loaded = self.open().and_then(|storage| {
            let markets = storage.markets()?;
            let picked = storage.setting(MARKET)?;
            let is_picked = |known: &&KnownMarket| Some(known.market.name()) == picked.as_deref();
            let newest = markets.iter().max_by_key(|known| known.newest);
            let market = markets.iter().find(is_picked).or(newest);
            let thresholds = Thresholds::default();
            let load = |market| Dashboard::load(storage, market, &thresholds);
            let dashboard = market.map(load).transpose()?;
            Ok((markets, dashboard))
        });
        let (markets, dashboard) = loaded.inspect_err(|_| self.storage = None)?;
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
        };
        worker.load().unwrap();
        worker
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
    fn if_saving_fails_the_window_shows_what_is_saved_and_says_why() {
        let folder = Folder::new("desk-refuse");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut app = App::start(&folder);
        let saved_data = saved_data(&folder);
        saved_data.execute_batch(REFUSE).unwrap();
        app.desk.ask(Order::Watch(1));
        app.wait(|view| view.problem.is_some());
        assert_eq!(app.items(), [(1, false), (2, false)]);
        assert!(matches!(
            app.view.problem,
            Some(Problem::Storage { is_full: false, .. })
        ));

        saved_data.execute_batch(ALLOW).unwrap();
        app.desk.ask(Order::Watch(1));
        app.wait(|view| {
            let items = &view.dashboard.as_ref().unwrap().items;
            view.problem.is_none() && items[0].is_watched
        });
        let app = app.restart(&folder);
        assert_eq!(app.items(), [(1, true), (2, false)]);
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
        assert!(worker.view.problem.is_some());
        saved_data.execute_batch(ALLOW).unwrap();
        // It tries again with any news, even if there are no new prices
        worker.work([Job::News(Status::default())].into_iter());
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
        worker.work([Job::News(Status::default())].into_iter());
        assert_eq!(worker.view.problem, None);
    }

    #[test]
    fn the_watchers_problems_are_gone_when_it_starts_again() {
        let folder = Folder::new("desk-again");
        let mut worker = worker(&folder);
        for order in [Order::TryAgain, Order::StartNewFile] {
            worker.view.status.problems = vec![Problem::Folder { why: "No".into() }];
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
        let woken = Arc::new(AtomicU32::new(0));
        let wake = {
            let woken = Arc::clone(&woken);
            move || {
                thread::sleep(Duration::from_millis(50));
                woken.fetch_add(1, Ordering::Relaxed);
            }
        };
        let mut desk = Desk::start(folder.0.join("App"), || None, wake);
        desk.close();
        let woken = woken.load(Ordering::Relaxed);
        assert!(woken >= 2);
        assert_eq!(desk.views.try_iter().count(), woken as usize);
    }

    #[test]
    fn a_new_file_only_has_what_the_addons_know() {
        let folder = Folder::new("desk-new-file");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        fs::create_dir_all(addon(&folder).parent().unwrap()).unwrap();
        fs::write(addon(&folder), file("[2589] = \"xjgh,2i,28,5;\",")).unwrap();
        let mut app = App::start(&folder);
        app.wait(|view| view.markets.len() == 2 && view.status.reading.is_none());
        // The whole app has the old one open. On Windows, it can only be set aside when nobody does.
        app.desk.ask(Order::StartNewFile);
        app.wait(|view| view.markets.len() == 1);
        assert_eq!(
            (app.market(), &app.view.problem),
            ("eu-normal-alliance", &None)
        );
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
