//! Works for the window, on a thread of its own: it loads what the window shows, and saves what the user picks there. So
//! the window never waits for the saved data.

use std::collections::BTreeMap;
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::clock::Clock;
use crate::dashboard::{Dashboard, Item};
use crate::game;
use crate::items;
use crate::market::{Market, Source};
use crate::search;
use crate::signals::{Threshold, Thresholds};
use crate::storage::{self, Error, Files, KnownMarket, LEFT_OUT, List, Storage};
use crate::watch::{Game, Problem, Status, Watcher};

/// The setting for the market that the user picked
const MARKET: &str = "market";

/// The settings for the thresholds
const TREND: &str = "falling and rising, in percent";
const MANY: &str = "many listed, in tenths of the usual number";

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
    /// It's nothing until the saved data has been read.
    pub settings: Option<Settings>,
    /// What the app keeps on this computer
    pub files: Files,
    /// The user deleted everything. Nothing is read or saved until they want to start again.
    pub is_deleted: bool,
}

impl View {
    /// If the user left out a source
    pub fn leaves_out(&self, source: Source) -> bool {
        let settings = self.settings.as_ref();
        settings.is_some_and(|settings| settings.left_out.contains(&source))
    }

    /// An item that's in the table, that was opened or that the search found
    pub fn item(&self, id: u32) -> Option<&Item> {
        let shown = self.dashboard.iter().flat_map(|dashboard| &dashboard.items);
        let found = self.found.iter().flat_map(|found| &found.items);
        let mut all = shown.chain(&self.opened).chain(found);
        all.find(|item| item.id == id)
    }
}

/// What the user can change on the Settings page
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// The items on the watchlist, with their names, in the order they were put there
    pub watched: Vec<(u32, String)>,
    /// The same for the hidden ones
    pub hidden: Vec<(u32, String)>,
    /// The sources that aren't read
    pub left_out: Vec<Source>,
    pub thresholds: Thresholds,
}

impl Settings {
    /// Puts an item at the end of a list, and takes it off the other one.
    fn put(&mut self, id: u32, name: &str, list: Option<List>) {
        let lists = [
            (List::Watchlist, &mut self.watched),
            (List::Hidden, &mut self.hidden),
        ];
        for (one, items) in lists {
            if list != Some(one) {
                items.retain(|(other, _)| *other != id);
            } else if !items.iter().any(|(other, _)| *other == id) {
                items.push((id, name.into()));
            }
        }
    }

    /// The watched items and the hidden ones, without their names
    fn lists(&self) -> [Vec<u32>; 2] {
        [&self.watched, &self.hidden].map(|items| items.iter().map(|(id, _)| *id).collect())
    }
}

/// What came of something that the user asked for. It's said once, where they asked for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The game isn't in the folder that they picked, so the app still uses the one before.
    WrongFolder,
    /// There's a copy in this file now, and that's how big it is, in bytes.
    Copied { path: PathBuf, size: u64 },
    /// The copy can't be saved in this folder. Without a folder, it's the saved data that can't be read.
    NotCopied {
        folder: Option<PathBuf>,
        why: String,
    },
    /// Nothing could be deleted, and why. The app goes on as before.
    NotDeleted {
        /// If another program has the app's file open
        is_in_use: bool,
        why: String,
    },
}

/// The fields that look for items. Only the last one that asked has what was found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finder {
    /// The search, which opens an item
    #[default]
    Search,
    /// The field that puts an item on the watchlist
    Watchlist,
}

/// What a search found
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Who asked
    pub by: Finder,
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
    Find(Finder, String),
    Show(Market),
    /// Looks for the game in a folder that the user picked.
    UseFolder(PathBuf),
    SetThresholds(Thresholds),
    /// Leaves a source out, or reads it again.
    LeaveOut(Source, bool),
    /// Tries to open the saved data once more.
    TryAgain,
    /// Starts again with a new file, and sets the old one aside.
    StartNewFile,
    /// Saves a copy of everything in this folder.
    Export(PathBuf),
    DeleteEverything,
    /// Starts again after everything was deleted.
    StartFresh,
}

enum Job {
    Order(Order),
    News(Status),
    Close,
}

pub struct Desk {
    jobs: Sender<Job>,
    views: Receiver<View>,
    answers: Receiver<Answer>,
    thread: Option<JoinHandle<()>>,
}

impl Desk {
    /// `folder` is the app's own. `find` looks for the game's folder, and `wake` is called whenever there's a new view
    /// or an answer.
    pub fn start(
        folder: PathBuf,
        find: impl Fn() -> Option<PathBuf> + Clone + Send + 'static,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        let (jobs, todo) = mpsc::channel();
        let (send, views) = mpsc::channel();
        let (send_answer, answers) = mpsc::channel();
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
            tell: {
                let wake = wake.clone();
                Box::new(move |view| {
                    let _ = send.send(view.clone());
                    wake();
                })
            },
            answer: Box::new(move |answer| {
                let _ = send_answer.send(answer);
                wake();
            }),
            view: View::default(),
            told: None,
            picks: Picks::default(),
            opened: None,
            looks_for: Default::default(),
        };
        Self {
            jobs,
            views,
            answers,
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

    /// The answers that the window doesn't have yet
    pub fn answers(&self) -> impl Iterator<Item = Answer> {
        self.answers.try_iter()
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
    answer: Box<dyn Fn(Answer) + Send>,
    view: View,
    /// What the window knows. It's nothing if it still waits for the first view.
    told: Option<View>,
    picks: Picks,
    /// The item that the user opened last
    opened: Option<u32>,
    /// What the user is looking for, and where they typed it
    looks_for: (Finder, String),
}

/// What the user picked
#[derive(Clone, Default)]
struct Picks {
    /// The items that they put on a list or took off, until that's saved. The last one is at the end.
    items: Vec<(u32, Option<List>)>,
    /// The settings that they changed, until that's saved. One without a value has its default again.
    settings: BTreeMap<&'static str, Option<String>>,
    /// The items that they want back on the dashboard, until that's loaded
    unhidden: Vec<u32>,
    /// The items that they hid, and if they were on the dashboard or the watchlist until then. Only those that were go
    /// back to the dashboard.
    was_shown: BTreeMap<u32, bool>,
}

impl Picks {
    /// A setting as the user last picked it
    fn setting(&self, storage: &Storage, name: &str) -> Result<Option<String>, Error> {
        match self.settings.get(name) {
            Some(value) => Ok(value.clone()),
            None => storage.setting(name),
        }
    }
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
                Job::News(_) if self.view.is_deleted => {}
                Job::Order(order) if self.view.is_deleted && order != Order::StartFresh => {}
                Job::News(mut status) => {
                    if mem::take(&mut status.is_wrong_folder) {
                        (self.answer)(Answer::WrongFolder);
                    }
                    // The number of files starts again with each watcher, but not the times
                    let read = |status: &Status| (status.files_read, status.updates.clone());
                    is_old |= read(&status) != read(&self.view.status);
                    self.view.status = status;
                }
                Job::Order(order) => {
                    // These change nothing on the dashboard
                    if matches!(order, Order::Open(_) | Order::Find(..)) {
                        is_looking = true;
                    } else {
                        is_old = true;
                    }
                    followed = followed.and(self.follow(order));
                }
                Job::Close => is_closed = true,
            }
        }
        if self.view.is_deleted {
            // Saving or loading would make the file again
        } else if is_closed && self.picks.unhidden.is_empty() {
            let _ = self.save();
        } else if is_closed || is_old {
            self.save_and_load(followed);
            // Only the busiest items are on the dashboard without a star
            if self.view.problem.is_none() {
                for item in mem::take(&mut self.picks.unhidden) {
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
            Order::Find(by, text) => {
                self.looks_for = (by, text);
                return Ok(());
            }
            Order::Show(market) => {
                let name = market.name().to_owned();
                self.picks.settings.insert(MARKET, Some(name));
                return Ok(());
            }
            Order::SetThresholds(thresholds) => {
                self.set_thresholds(thresholds);
                return Ok(());
            }
            Order::LeaveOut(source, is_left_out) => {
                self.leave_out(source, is_left_out);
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
                self.picks = Picks::default();
                return Ok(());
            }
            Order::Export(folder) => {
                let answer = self.export(&folder);
                (self.answer)(answer);
                return Ok(());
            }
            Order::DeleteEverything => {
                self.stop();
                match storage::delete_everything(&self.folder) {
                    Ok(()) => {
                        self.picks = Picks::default();
                        (self.opened, self.looks_for) = Default::default();
                        self.view = View {
                            is_deleted: true,
                            ..View::default()
                        };
                    }
                    Err(error) => {
                        let is_in_use = matches!(error, Error::InUse);
                        let why = error.to_string();
                        (self.answer)(Answer::NotDeleted { is_in_use, why });
                        self.watcher = Some((self.watch)());
                    }
                }
                return Ok(());
            }
            Order::StartFresh => {
                // It can be the second of two clicks
                if mem::take(&mut self.view.is_deleted) {
                    self.watcher = Some((self.watch)());
                }
                return Ok(());
            }
        };
        let was_shown = if list == Some(List::Hidden) {
            let mut settings = self.view.settings.iter();
            let is_watched = settings.any(|settings| settings.lists()[0].contains(&item));
            // A second click can come before the window hears of the first. By then, it isn't there any more.
            let is_shown = is_watched || self.is_on_dashboard(item);
            *self.picks.was_shown.entry(item).or_insert(is_shown)
        } else {
            self.picks.was_shown.remove(&item).unwrap_or(true)
        };
        // The window shows what the user picked before it's saved
        self.move_to(list, item);
        self.tell();
        let Picks {
            items, unhidden, ..
        } = &mut self.picks;
        items.retain(|(other, _)| *other != item);
        items.push((item, list));
        unhidden.retain(|other| *other != item);
        if is_back && was_shown {
            unhidden.push(item);
        }
        Ok(())
    }

    /// Shows the flags by other thresholds.
    fn set_thresholds(&mut self, thresholds: Thresholds) {
        let defaults = Thresholds::default();
        let settings = self.view.settings.as_ref();
        let before = settings.map_or(defaults, |settings| settings.thresholds);
        for (name, threshold, before, default) in [
            (TREND, thresholds.trend, before.trend, defaults.trend),
            (MANY, thresholds.many, before.many, defaults.many),
        ] {
            // Another copy of the app can have changed the other one, or a newer version can know more about it
            if threshold != before {
                // A default isn't saved, so a newer version of the app can have a better one
                let value = (threshold != default).then(|| threshold.text());
                self.picks.settings.insert(name, value);
            }
        }
        let View {
            dashboard,
            gone,
            opened,
            found,
            settings,
            ..
        } = &mut self.view;
        if let Some(settings) = settings {
            settings.thresholds = thresholds;
        }
        let shown = dashboard.as_mut().map(|dashboard| {
            let dashboard = Arc::make_mut(dashboard);
            dashboard.thresholds = thresholds;
            &mut dashboard.items
        });
        let found = found.iter_mut().flat_map(|found| &mut found.items);
        let others = found
            .chain(opened)
            .chain(gone.iter_mut().map(|gone| &mut gone.item));
        for item in shown.into_iter().flatten().chain(others) {
            item.flags = item.numbers.flags(&thresholds);
        }
        self.tell();
    }

    fn leave_out(&mut self, source: Source, is_left_out: bool) {
        let Some(settings) = &mut self.view.settings else {
            return;
        };
        let left_out = &mut settings.left_out;
        left_out.retain(|other| *other != source);
        if is_left_out {
            left_out.push(source);
            left_out.sort_unstable();
        }
        let names: Vec<_> = left_out.iter().map(|source| source.name()).collect();
        let names = (!names.is_empty()).then(|| names.join(", "));
        self.picks.settings.insert(LEFT_OUT, names);
        self.tell();
    }

    /// Saves a copy of everything in a folder, with what the user just picked.
    fn export(&mut self, folder: &Path) -> Answer {
        let not_here = |why| Answer::NotCopied {
            folder: Some(folder.into()),
            why,
        };
        if self.is_in_game(folder) {
            let why = "It's in the game's folder, and the app never changes anything there.";
            return not_here(why.into());
        }
        let path = copy_in(folder, &Clock::default().file_date());
        // What can't be saved now waits for the next time. A copy without it is better than none.
        let _ = self.save();
        // If the saved data can't be opened, that has nothing to do with the copy
        let opened = self.with_storage(|_| Ok(()));
        let copied = opened.map(|()| self.with_storage(|storage| storage.export(&path)));
        match copied {
            Ok(Ok(())) => {
                let size = fs::metadata(&path).map_or(0, |file| file.len());
                Answer::Copied { path, size }
            }
            Ok(Err(Error::System(error))) => not_here(error.to_string()),
            Ok(Err(error)) | Err(error) => Answer::NotCopied {
                folder: None,
                why: error.to_string(),
            },
        }
    }

    /// If this is one of the game's folders. Both this one and the game's can also be a link to another place.
    fn is_in_game(&self, folder: &Path) -> bool {
        let real = |folder: &Path| fs::canonicalize(folder).unwrap_or_else(|_| folder.into());
        let place = real(folder);
        let leads_there = match &self.view.status.game {
            Game::Found { folder, .. } => place.starts_with(real(folder)),
            Game::Unknown | Game::Missing => false,
        };
        leads_there || game::at(folder).is_some() || game::at(&place).is_some()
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
        let shown = self.view.item(id).map(|item| item.name.clone());
        let name = shown.unwrap_or_else(|| {
            let saved = self.with_storage(|storage| storage.name(id));
            saved.unwrap_or_else(|_| items::name(id))
        });
        let View {
            dashboard,
            gone,
            opened,
            found,
            settings,
            ..
        } = &mut self.view;
        if let Some(settings) = settings {
            settings.put(id, &name, list);
        }
        let items = dashboard
            .as_mut()
            .map(|dashboard| &mut Arc::make_mut(dashboard).items);
        if let Some(items) = items
            && let Some(place) = items.iter().position(|item| item.id == id)
        {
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
        while let Some((item, list)) = self.picks.items.first().copied() {
            self.with_storage(|storage| match list {
                Some(list) => storage.put_on(list, item),
                None => storage.take_off(item),
            })?;
            self.picks.items.remove(0);
        }
        while let Some((name, value)) = self.picks.settings.first_key_value() {
            let (name, value) = (*name, value.clone());
            self.with_storage(|storage| match &value {
                Some(value) => storage.set(name, value),
                None => storage.forget(name),
            })?;
            self.picks.settings.remove(name);
        }
        Ok(())
    }

    /// Loads what the window shows. If that fails, it keeps what it had.
    fn load(&mut self) -> Result<(), Error> {
        let (picks, asked) = (self.picks.clone(), self.asked());
        let (files, settings, markets, dashboard, looked) = self.with_storage(|storage| {
            let _held = storage.hold()?;
            let markets = storage.markets()?;
            let picked = picks.setting(storage, MARKET)?;
            let is_picked = |known: &&KnownMarket| Some(known.market.name()) == picked.as_deref();
            let newest = markets.iter().max_by_key(|known| known.newest);
            let market = markets.iter().find(is_picked).or(newest);

            let settings = settings(storage, &picks)?;
            let ([watched, hidden], thresholds) = (settings.lists(), &settings.thresholds);
            let load = |market| Dashboard::load(storage, market, &watched, &hidden, thresholds);
            let dashboard = market.map(load).transpose()?;
            let looked = look(storage, dashboard.as_ref(), &settings, asked)?;
            Ok((storage.files()?, settings, markets, dashboard, looked))
        })?;
        (self.view.opened, self.view.found) = looked;
        (self.view.files, self.view.settings) = (files, Some(settings));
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
        let dashboard = self.view.dashboard.clone();
        let (picks, asked) = (self.picks.clone(), self.asked());
        let looked = self.with_storage(|storage| {
            let _held = storage.hold()?;
            let settings = settings(storage, &picks)?;
            look(storage, dashboard.as_deref(), &settings, asked)
        })?;
        (self.view.opened, self.view.found) = looked;
        Ok(())
    }

    fn asked(&self) -> Asked {
        let (by, text) = self.looks_for.clone();
        let is_same = |found: &&Found| found.by == by && found.text == text;
        let found = self.view.found.iter().filter(is_same);
        Asked {
            opened: self.opened,
            by,
            found: found
                .flat_map(|found| &found.items)
                .map(|item| item.id)
                .collect(),
            text,
        }
    }
}

/// The file for a copy that's made on this date. It never takes the place of another one.
fn copy_in(folder: &Path, date: &str) -> PathBuf {
    let mut names = (1..).map(|n| match n {
        1 => format!("forever-trade-desk-{date}.json"),
        _ => format!("forever-trade-desk-{date} ({n}).json"),
    });
    let is_free = |name: &String| !folder.join(name).exists();
    let name = names.find(is_free);
    folder.join(name.expect("there's always another number"))
}

/// What the user wants to see besides the dashboard
struct Asked {
    /// The item that was opened last
    opened: Option<u32>,
    /// The text to look for, and who wants to know
    by: Finder,
    text: String,
    /// The items that it already found
    found: Vec<u32>,
}

/// What's saved of the settings, with what the user picked since
fn settings(storage: &Storage, picks: &Picks) -> Result<Settings, Error> {
    let items_on = |list| {
        let items = storage.items_on(list)?.into_iter();
        let named = items.map(|item| Ok((item, storage.name(item)?)));
        named.collect::<Result<_, Error>>()
    };
    let threshold = |name, default| {
        let text = picks.setting(storage, name)?;
        let threshold = text.and_then(|text| Threshold::from_text(&text));
        Ok::<_, Error>(threshold.unwrap_or(default))
    };
    let left_out = picks.setting(storage, LEFT_OUT)?.unwrap_or_default();
    let Thresholds { trend, many } = Thresholds::default();
    let mut settings = Settings {
        watched: items_on(List::Watchlist)?,
        hidden: items_on(List::Hidden)?,
        left_out: Source::named_in(&left_out),
        thresholds: Thresholds {
            trend: threshold(TREND, trend)?,
            many: threshold(MANY, many)?,
        },
    };
    for (item, list) in &picks.items {
        settings.put(*item, &storage.name(*item)?, *list);
    }
    Ok(settings)
}

/// The item that was opened, if it isn't on the dashboard, and the ones that fit the text
fn look(
    storage: &Storage,
    dashboard: Option<&Dashboard>,
    settings: &Settings,
    asked: Asked,
) -> Result<(Option<Item>, Option<Found>), Error> {
    let Asked {
        opened,
        by,
        text,
        mut found,
    } = asked;
    let [watched, hidden] = settings.lists();
    let shown = dashboard.iter().flat_map(|dashboard| &dashboard.items);
    let shown: Vec<_> = shown.map(|item| item.id).collect();
    let load = |ids: &[u32]| match dashboard {
        Some(dashboard) => dashboard.load_items(storage, ids, &watched, &hidden),
        // Before there are any prices, only their names are known
        None => ids
            .iter()
            .map(|id| {
                Ok(Item {
                    id: *id,
                    name: storage.name(*id)?,
                    is_watched: watched.contains(id),
                    is_hidden: hidden.contains(id),
                    ..Item::default()
                })
            })
            .collect(),
    };
    let opened = opened.filter(|id| !shown.contains(id));
    let opened = load(opened.as_slice())?.pop();
    if text.trim().is_empty() {
        return Ok((opened, None));
    }
    // The same text keeps what it found. Otherwise, a click on a star could move the items under the pointer.
    if found.is_empty() {
        // Who adds an item to the watchlist most likely doesn't mean one that's there already
        let is_likely = |id: &u32| by == Finder::Search || !watched.contains(id);
        let first: Vec<_> = shown.into_iter().filter(is_likely).collect();
        found = search::find(storage, &text, &first)?;
    }
    let items = load(&found)?;
    Ok((opened, Some(Found { by, text, items })))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use rusqlite::Connection;

    use super::*;
    use crate::market::{Kind, MarketReport, Price, Report};
    use crate::signals::Flag;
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
        #[track_caller]
        fn wait(&mut self, what: impl Fn(&View) -> bool) {
            let start = Instant::now();
            while !what(&self.view) {
                let left = Duration::from_secs(20).saturating_sub(start.elapsed());
                let Ok(view) = self.desk.views.recv_timeout(left) else {
                    let answers: Vec<_> = self.desk.answers().collect();
                    panic!("it still says {:#?}, and {answers:?}", self.view);
                };
                self.view = view;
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

        /// Waits for what the app says to something that the user asked for.
        fn answer(&self) -> Answer {
            let answers = &self.desk.answers;
            answers.recv_timeout(Duration::from_secs(20)).unwrap()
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

    /// Saves prices for a market.
    fn save_prices(folder: &Folder, market: &str, prices: Vec<Price>) {
        let report = MarketReport {
            prices,
            ..MarketReport::default()
        };
        let report = Report {
            markets: [(Market::named(market).unwrap(), report)].into(),
            ..Report::default()
        };
        let mut storage = Storage::open(&folder.0.join("App")).unwrap();
        storage.add(Source::Undermine, report).unwrap();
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
        save_prices(folder, market, prices.collect());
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
            answer: Box::new(|_| {}),
            view: View::default(),
            told: None,
            picks: Picks::default(),
            opened: None,
            looks_for: Default::default(),
        };
        worker.load().unwrap();
        worker
    }

    /// The same, with what it answers
    fn worker_with_answers(folder: &Folder) -> (Worker, Receiver<Answer>) {
        let (send, answers) = mpsc::channel();
        let answer = Box::new(move |answer| send.send(answer).unwrap());
        let worker = worker(folder);
        (Worker { answer, ..worker }, answers)
    }

    /// Makes a folder that leads to another one.
    fn link(from: &Path, to: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, from).unwrap();
        // Windows lets anyone make this kind
        #[cfg(windows)]
        {
            let mut program = std::process::Command::new("cmd");
            program.args(["/C", "mklink", "/J"]).args([from, to]);
            assert!(program.output().unwrap().status.success());
        }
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
            worker.picks.was_shown.clear();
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
        let find_by = |by, text: &str| Order::Find(by, text.into());
        let find_this = |text| find_by(Finder::Search, text);
        let mut find = |order: Order| {
            let (is_search, before) = (
                matches!(order, Order::Find(..)),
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
        assert_eq!(find(find_this(&text)), (text.clone(), both));
        let picked = vec![(12_360, false, true), (12_363, true, false)];
        find(Order::Hide(12_360));
        assert_eq!(find(Order::Watch(12_363)), (text.clone(), picked));
        assert_eq!(find(find_this("arcanit bar")).1, []);
        assert_eq!(find(find_this("1")).1[0].0, 1);

        let view = |worker: &mut Worker, by, text: &str| {
            worker.work([Job::Order(find_by(by, text))].into_iter());
            worker.view.clone()
        };
        // An item that was found has everything that its page shows
        let shown = view(&mut worker, Finder::Search, "12360");
        assert_eq!(shown.item(12_360).unwrap().daily.len(), 7);
        // Another field knows that it isn't the one that asked
        for by in [Finder::Watchlist, Finder::Search] {
            let found = view(&mut worker, by, "12360").found.unwrap();
            assert_eq!((found.by, found.items.len()), (by, 1));
        }
        assert_eq!(view(&mut worker, Finder::Search, "  ").found, None);
    }

    #[test]
    fn what_can_still_be_watched_comes_first() {
        let folder = Folder::new("desk-add");
        // The one that's watched already is the busiest
        save(&folder, "us-pvp-horde", &[12_360, 12_363], LAST_DAY);
        let mut worker = worker(&folder);
        worker.work([Job::Order(Order::Watch(12_360))].into_iter());
        for (by, expected) in [
            (Finder::Search, [12_360, 12_363]),
            (Finder::Watchlist, [12_363, 12_360]),
        ] {
            worker.work([Job::Order(Order::Find(by, "arcan".into()))].into_iter());
            let found = worker.view.found.clone().unwrap().items.into_iter();
            let found: Vec<_> = found.map(|item| item.id).collect();
            assert_eq!(found, expected, "{by:?}");
        }
    }

    #[test]
    fn an_item_can_be_watched_before_there_are_prices() {
        let folder = Folder::new("desk-no-prices");
        let mut worker = worker(&folder);
        let bar = Item {
            id: 12_360,
            name: "Arcanite Bar".into(),
            ..Item::default()
        };
        let mut pick = |order| {
            worker.work([Job::Order(order)].into_iter());
            assert_eq!(
                (&worker.view.problem, &worker.view.dashboard),
                (&None, &None)
            );
            let found = worker.view.found.clone().unwrap();
            (found.items, worker.view.settings.clone().unwrap())
        };
        let (found, settings) = pick(Order::Find(Finder::Watchlist, "arcanite b".into()));
        assert_eq!((found, settings), (vec![bar.clone()], Settings::default()));
        let named = vec![(bar.id, bar.name.clone())];
        let (watched, hidden) = (
            Settings {
                watched: named.clone(),
                ..Settings::default()
            },
            Settings {
                hidden: named,
                ..Settings::default()
            },
        );
        for (order, expected) in [
            (Order::Watch(bar.id), watched),
            (Order::Hide(bar.id), hidden.clone()),
        ] {
            let (found, settings) = pick(order);
            let is_on = |list: &[(u32, String)]| !list.is_empty();
            let lists = (is_on(&settings.watched), is_on(&settings.hidden));
            assert_eq!((found[0].is_watched, found[0].is_hidden), lists);
            assert_eq!(settings, expected);
        }
        assert_eq!(self::worker(&folder).view.settings, Some(hidden));
    }

    #[test]
    fn what_comes_back_just_before_closing_has_its_star_too() {
        let folder = Folder::new("desk-unhide-close");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let work = |worker: &mut Worker, orders: &[Order], is_closing: bool| {
            let orders = orders.iter().cloned().map(Job::Order);
            worker.work(orders.chain(is_closing.then_some(Job::Close)));
        };
        work(
            &mut worker(&folder),
            &[Order::Watch(3), Order::Hide(3)],
            false,
        );
        // Also if nothing could be saved until then
        for is_refused in [false, true] {
            let mut worker = worker(&folder);
            if is_refused {
                let refuse = "ALTER TABLE lists RENAME TO others";
                saved_data(&folder).execute_batch(refuse).unwrap();
                work(&mut worker, &[Order::Unhide(3)], false);
                assert!(worker.view.problem.is_some());
                let allow = "ALTER TABLE others RENAME TO lists";
                saved_data(&folder).execute_batch(allow).unwrap();
                work(&mut worker, &[], true);
            } else {
                work(&mut worker, &[Order::Unhide(3)], true);
            }
            assert_eq!(picks(&folder).0, [vec![3], vec![]]);
            work(&mut worker, &[Order::Hide(3)], false);
            assert_eq!(picks(&folder).0, [vec![], vec![3]]);
        }
    }

    #[test]
    fn a_star_comes_back_too_if_it_was_never_loaded() {
        let folder = Folder::new("desk-unhide-star");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        // There's too little of this one to be there without a star, and the other one has no price
        for item in [3, 12_360] {
            let orders = [Order::Watch(item), Order::Hide(item), Order::Unhide(item)];
            worker.work(orders.map(Job::Order).into_iter());
            worker.work([Job::Order(Order::Hide(item))].into_iter());
            worker.work([Job::Order(Order::Unhide(item))].into_iter());
        }
        assert_eq!(picks(&folder).0, [vec![3, 12_360], vec![]]);
        // This one had no star
        for order in [Order::Hide(14_047), Order::Unhide(14_047)] {
            worker.work([Job::Order(order)].into_iter());
        }
        assert_eq!(picks(&folder).0, [vec![3, 12_360], vec![]]);
    }

    #[test]
    fn an_item_on_a_list_always_has_its_name() {
        let folder = Folder::new("desk-names");
        save(&folder, "us-pvp-horde", &[1, 2, 12_360], LAST_DAY);
        let mut worker = worker(&folder);
        let (tell, told) = mpsc::channel();
        worker.tell = Box::new(move |view| {
            let settings = view.settings.clone().unwrap();
            tell.send([settings.watched, settings.hidden]).unwrap();
        });
        let name = "INSERT INTO names VALUES (13468, 'Another name')";
        saved_data(&folder).execute_batch(name).unwrap();
        for (is_damaged, names) in [
            (false, ["Arcanite Bar", "Another name", "Item 7"]),
            // Then it's the one that the app knows by itself
            (true, ["Arcanite Bar", "Black Lotus", "Item 7"]),
        ] {
            if is_damaged {
                let damage = "ALTER TABLE names RENAME TO others";
                saved_data(&folder).execute_batch(damage).unwrap();
            }
            // Only the first one has a price. The others come back with a star, because they had one.
            for (item, name) in [12_360, 13_468, 7].into_iter().zip(names) {
                for order in [
                    Order::Watch(item),
                    Order::Hide(item),
                    Order::Unhide(item),
                    Order::StopWatching(item),
                    Order::Watch(item),
                    Order::StopWatching(item),
                ] {
                    worker.work([Job::Order(order)].into_iter());
                }
                let named: Vec<_> = told.try_iter().flatten().flatten().collect();
                assert!(named.len() >= 3);
                let expected = (item, name.to_owned());
                assert!(named.iter().all(|named| *named == expected), "{named:?}");
            }
        }
    }

    #[test]
    fn a_star_shows_at_once_before_there_are_prices() {
        let folder = Folder::new("desk-star-without-prices");
        let mut worker = worker(&folder);
        let find = Order::Find(Finder::Watchlist, "arcanite".into());
        worker.work([Job::Order(find)].into_iter());
        let damage = "ALTER TABLE names RENAME TO others";
        saved_data(&folder).execute_batch(damage).unwrap();
        for (order, is_watched) in [
            (Order::Watch(12_360), true),
            (Order::StopWatching(12_360), false),
        ] {
            // Nothing can be loaded any more
            worker.work([Job::Order(order)].into_iter());
            assert!(worker.view.problem.is_some());
            let found = &worker.view.found.as_ref().unwrap().items;
            assert_eq!((found[0].id, found[0].is_watched), (12_360, is_watched));
        }
    }

    #[test]
    fn a_changed_threshold_counts_at_once_and_after_a_restart() {
        let folder = Folder::new("desk-thresholds");
        // It costs half as much as a week ago, and four times as many as usual are listed
        let prices = (0..10).map(|ago| Price {
            item: 1,
            time: (LAST_DAY - ago) * DAY,
            kind: Kind::Daily,
            price: if ago < 5 { 50_000 } else { 100_000 },
            quantity: Some(if ago == 0 { 400 } else { 100 }),
        });
        save_prices(&folder, "us-pvp-horde", prices.collect());
        save(&folder, "us-pvp-horde", &[2, 3], LAST_DAY);
        let saved = || {
            let storage = Storage::open(&folder.0.join("App")).unwrap();
            [TREND, MANY].map(|name| storage.setting(name).unwrap())
        };
        let flags = |view: &View| {
            let dashboard = view.dashboard.as_ref().unwrap();
            let settings = view.settings.as_ref().unwrap();
            assert_eq!(settings.thresholds, dashboard.thresholds);
            dashboard
                .items
                .iter()
                .find(|item| item.id == 1)
                .unwrap()
                .flags
                .clone()
        };
        let (on, off) = (Threshold::on, |number| Threshold {
            number,
            is_on: false,
        });
        let (falling, many) = (Flag::Falling, Flag::ManyListed);
        let mut first = worker(&folder);
        assert_eq!(flags(&first.view), [falling, many]);
        for (trend, many_listed, expected, kept) in [
            (
                on(50),
                on(40),
                vec![falling, many],
                [Some("50"), Some("40")],
            ),
            (on(51), on(40), vec![many], [Some("51"), Some("40")]),
            (on(20), on(41), vec![falling], [None, Some("41")]),
            (off(20), on(30), vec![many], [Some("20, off"), None]),
            (off(50), off(40), vec![], [Some("50, off"), Some("40, off")]),
            (on(20), on(30), vec![falling, many], [None, None]),
        ] {
            let thresholds = Thresholds {
                trend,
                many: many_listed,
            };
            first.work([Job::Order(Order::SetThresholds(thresholds))].into_iter());
            assert_eq!(flags(&first.view), expected);
            assert_eq!(saved(), kept.map(|text| text.map(String::from)));
            assert_eq!(flags(&worker(&folder).view), expected);
        }

        // Also where the item isn't in the table, and before it's saved
        let orders = [
            Order::Hide(1),
            Order::Open(1),
            Order::Find(Finder::Search, "1".into()),
        ];
        first.work(orders.into_iter().map(Job::Order));
        let refuse = "ALTER TABLE settings RENAME TO others";
        saved_data(&folder).execute_batch(refuse).unwrap();
        let thresholds = Thresholds {
            trend: off(20),
            many: on(30),
        };
        first.work([Job::Order(Order::SetThresholds(thresholds))].into_iter());
        let view = &first.view;
        assert!(view.problem.is_some());
        let settings = view.settings.as_ref().unwrap();
        let dashboard = view.dashboard.as_ref().unwrap();
        assert_eq!([settings.thresholds, dashboard.thresholds], [thresholds; 2]);
        let (gone, found) = (view.gone.as_ref().unwrap(), view.found.as_ref().unwrap());
        for item in [&gone.item, view.opened.as_ref().unwrap(), &found.items[0]] {
            assert_eq!((item.id, &item.flags[..]), (1, &[many][..]));
        }
    }

    #[test]
    fn a_changed_threshold_leaves_the_other_one_alone() {
        let folder = Folder::new("desk-one-threshold");
        // Two copies of the app. Neither knows what the other one does, until it has something to load.
        let (mut one, mut two) = (worker(&folder), worker(&folder));
        let change = |worker: &mut Worker, change: fn(&mut Thresholds)| {
            let mut thresholds = worker.view.settings.as_ref().unwrap().thresholds;
            change(&mut thresholds);
            worker.work([Job::Order(Order::SetThresholds(thresholds))].into_iter());
            worker.view.settings.as_ref().unwrap().thresholds
        };
        change(&mut one, |thresholds| thresholds.many = Threshold::on(50));
        let both = Thresholds {
            trend: Threshold::on(25),
            many: Threshold::on(50),
        };
        let trend = |thresholds: &mut Thresholds| thresholds.trend = Threshold::on(25);
        assert_eq!(change(&mut two, trend), both);

        // A newer version of the app can save one that this one can't read
        let storage = Storage::open(&folder.0.join("App")).unwrap();
        storage.set(TREND, "12.5").unwrap();
        change(&mut two, |thresholds| thresholds.many = Threshold::on(40));
        let saved = [TREND, MANY].map(|name| storage.setting(name).unwrap());
        assert_eq!(saved, ["12.5", "40"].map(|text| Some(text.into())));
    }

    #[test]
    fn a_source_can_be_left_out_until_the_user_wants_it_again() {
        let folder = Folder::new("desk-left-out");
        let addons = Source::ForeverTrading;
        let left_out = |view: &View| view.settings.as_ref().unwrap().left_out.clone();
        let app = App::start(&folder);
        assert_eq!(left_out(&app.view), []);
        app.desk.ask(Order::LeaveOut(addons, true));
        // Otherwise it could still read what's new before it hears of that
        drop(app);
        fs::write(addon(&folder), file("[2589] = \"xjgh,2i,28,5;\",")).unwrap();
        let mut app = App::start(&folder);
        // It looked for new prices by the time it says where the game is
        app.wait(|view| matches!(view.status.game, Game::Found { .. }));
        let status = &app.view.status;
        assert_eq!((status.reading, status.files_read), (None, 0));
        assert_eq!(left_out(&app.view), [addons]);

        app.desk.ask(Order::LeaveOut(addons, false));
        app.wait(|view| view.dashboard.is_some() && view.status.reading.is_none());
        assert_eq!(left_out(&app.view), []);
        assert_eq!(app.view.status.files_read, 1);
    }

    #[test]
    fn sources_are_left_out_in_their_own_order() {
        let folder = Folder::new("desk-sources");
        let mut worker = worker(&folder);
        let saved = || {
            let storage = Storage::open(&folder.0.join("App")).unwrap();
            storage.setting(LEFT_OUT).unwrap()
        };
        let (first, second) = (Source::ForeverTrading, Source::Undermine);
        let both = format!("{}, {}", first.name(), second.name());
        for (source, is_left_out, expected, text) in [
            (second, true, vec![second], Some(second.name())),
            (first, true, vec![first, second], Some(&*both)),
            (first, true, vec![first, second], Some(&both)),
            (second, false, vec![first], Some(first.name())),
            // Without one, nothing is saved
            (first, false, vec![], None),
        ] {
            let order = Order::LeaveOut(source, is_left_out);
            worker.work([Job::Order(order)].into_iter());
            let settings = worker.view.settings.as_ref().unwrap();
            assert_eq!(settings.left_out, expected);
            assert_eq!(saved().as_deref(), text);
        }
    }

    #[test]
    fn the_window_knows_how_big_the_saved_data_is_now() {
        let folder = Folder::new("desk-size");
        let mut worker = worker(&folder);
        let before = worker.view.files;
        let items: Vec<_> = (1..100).collect();
        save(&folder, "us-pvp-horde", &items, LAST_DAY);
        let order = Order::Show(market("us-pvp-horde"));
        worker.work([Job::Order(order)].into_iter());
        let after = worker.view.files;
        assert_eq!((before.count, after.count), (1, 1));
        assert!(0 < before.size && before.size < after.size);
    }

    #[test]
    fn the_window_wakes_for_every_view_and_every_answer() {
        let folder = Folder::new("desk-wake");
        let (wake, wakes) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let mut desk = Desk::start(folder.0.join("App"), || None, wake);
        desk.ask(Order::Export(folder.0.join("Nowhere")));
        desk.close();
        let (views, answers) = (desk.views.try_iter().count(), desk.answers().count());
        assert!(views > 0 && answers == 1);
        assert_eq!(wakes.try_iter().count(), views + answers);
    }

    #[test]
    fn a_copy_has_what_the_user_just_picked_in_it() {
        let folder = Folder::new("desk-copy");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let (mut worker, answers) = worker_with_answers(&folder);
        let copies = folder.0.join("Copies");
        fs::create_dir(&copies).unwrap();
        let mut export = |orders: &[Order], to: &Path| {
            let orders = orders.iter().cloned().chain([Order::Export(to.into())]);
            worker.work(orders.map(Job::Order));
            answers.try_recv().unwrap()
        };
        for (orders, expected, files) in [
            (&[][..], "\"watchlist\": []", 1),
            (
                &[Order::Watch(3), Order::Watch(1)],
                "\"watchlist\": [3,1]",
                2,
            ),
        ] {
            let Answer::Copied { path, size } = export(orders, &copies) else {
                panic!("no copy");
            };
            let copy = fs::read_to_string(&path).unwrap();
            assert!(copy.contains(expected));
            assert_eq!((path.parent(), size), (Some(&*copies), copy.len() as u64));
            assert_eq!(fs::read_dir(&copies).unwrap().count(), files);
        }

        // If something can't be saved, the rest is in it
        saved_data(&folder).execute_batch(REFUSE).unwrap();
        let Answer::Copied { path, .. } = export(&[Order::Watch(2)], &copies) else {
            panic!("no copy");
        };
        let copy = fs::read_to_string(path).unwrap();
        assert!(copy.contains("\"watchlist\": [3,1]"));

        let not_copied = |answer| match answer {
            Answer::NotCopied { folder, why } => (folder, why),
            other => panic!("{other:?}"),
        };
        let nowhere = folder.0.join("Nowhere");
        let (place, why) = not_copied(export(&[], &nowhere));
        assert!(place == Some(nowhere) && !why.is_empty());
        // This one has nothing to do with where the copy goes
        let damage = "ALTER TABLE lists RENAME TO others";
        saved_data(&folder).execute_batch(damage).unwrap();
        let (place, why) = not_copied(export(&[], &copies));
        assert!(place.is_none() && !why.is_empty());
        assert_eq!(fs::read_dir(&copies).unwrap().count(), 3);
    }

    #[test]
    fn a_copy_never_takes_the_place_of_another() {
        let folder = Folder::new("desk-copy-names");
        fs::create_dir(&folder.0).unwrap();
        for more in ["", " (2)", " (3)"] {
            let path = copy_in(&folder.0, "2026-12-27");
            let name = format!("forever-trade-desk-2026-12-27{more}.json");
            assert_eq!(path, folder.0.join(name));
            fs::write(path, "").unwrap();
        }
    }

    #[test]
    fn a_copy_never_goes_into_the_games_folder() {
        let folder = Folder::new("desk-copy-in-game");
        let (mut worker, answers) = worker_with_answers(&folder);
        let game = folder.0.join("World of Warcraft");
        let inside = game.join("_forever_").join("Copies");
        fs::create_dir_all(&inside).unwrap();
        // A folder can also lead there, one of the game's can lead out of it, and the game's can lead to one
        let leads_there = folder.0.join("Link");
        link(&leads_there, &inside);
        let outside = folder.0.join("Outside");
        fs::create_dir(&outside).unwrap();
        let leads_out = game.join("_forever_").join("Link");
        link(&leads_out, &outside);
        let elsewhere = folder.0.join("Elsewhere");
        fs::create_dir_all(elsewhere.join("Interface")).unwrap();
        fs::create_dir(folder.0.join("Moved")).unwrap();
        let moved = folder.0.join("Moved").join("_forever_");
        link(&moved, &elsewhere);
        worker.view.status.game = Game::Found {
            folder: moved,
            is_picked: false,
        };
        for place in [
            game.clone(),
            game.join("_forever_"),
            inside.clone(),
            leads_there,
            leads_out,
            elsewhere.join("Interface"),
            elsewhere.clone(),
        ] {
            worker.work([Job::Order(Order::Export(place.clone()))].into_iter());
            let Ok(Answer::NotCopied { folder, why }) = answers.try_recv() else {
                panic!("{place:?}");
            };
            assert_eq!(folder, Some(place));
            assert!(why.contains("the app never changes anything there"));
        }
        let files = [
            &game,
            &game.join("_forever_"),
            &inside,
            &outside,
            &elsewhere,
        ];
        let files = files.map(|folder| fs::read_dir(folder).unwrap().count());
        assert_eq!(files, [1, 2, 0, 0, 1]);
        // Next to it is fine
        worker.work([Job::Order(Order::Export(folder.0.clone()))].into_iter());
        assert!(matches!(answers.try_recv(), Ok(Answer::Copied { .. })));
    }

    #[test]
    fn after_deleting_everything_nothing_is_kept_until_the_user_starts_again() {
        let folder = Folder::new("desk-delete");
        let files = || {
            let files = fs::read_dir(&folder.0).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            names.collect::<Vec<_>>()
        };
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        fs::create_dir_all(addon(&folder).parent().unwrap()).unwrap();
        // The player watches an item in the addon
        let watch = "ForeverTradingDB = {\n[\"watch\"] = {\n[2589] = {\n[\"added\"] = 1,\n},\n},";
        let prices = file("[2589] = \"xjgh,2i,28,5;\",");
        let watched = prices.replace("ForeverTradingDB = {", watch);
        fs::write(addon(&folder), watched).unwrap();
        // Also if the file is damaged
        for is_damaged in [false, true] {
            if is_damaged {
                fs::create_dir(folder.0.join("App")).unwrap();
                fs::write(folder.0.join("App/forever-trade-desk.db"), [7; 10_000]).unwrap();
            }
            let mut app = App::start(&folder);
            assert_eq!(app.view.problem.is_some(), is_damaged);
            app.desk.ask(Order::Watch(3));
            app.desk.ask(Order::DeleteEverything);
            app.wait(|view| view.is_deleted);
            let nothing = View {
                is_deleted: true,
                ..View::default()
            };
            assert_eq!(app.view, nothing);
            assert_eq!(files(), ["_forever_"]);
            for order in [
                Order::Watch(3),
                Order::SetThresholds(Thresholds::default()),
                Order::LeaveOut(Source::ForeverTrading, true),
                Order::UseFolder(folder.0.clone()),
                Order::TryAgain,
                Order::StartNewFile,
                Order::Export(folder.0.clone()),
                Order::DeleteEverything,
            ] {
                app.desk.ask(order);
            }
            app.desk.close();
            assert_eq!(app.desk.views.try_iter().count(), 0);
            assert_eq!(app.desk.answers().count(), 0);
            assert_eq!(files(), ["_forever_"]);
        }

        // Opening the app again starts it, and so does the user. Both times, only what the addon has comes back.
        let mut app = App::start(&folder);
        let settings = Settings {
            watched: vec![(2589, "Item 2589".into())],
            ..Settings::default()
        };
        for _ in 0..2 {
            app.wait(|view| view.dashboard.is_some() && view.status.files_read > 0);
            let view = &app.view;
            assert_eq!((view.markets.len(), view.status.files_read), (1, 1));
            assert_eq!(view.settings.as_ref(), Some(&settings));
            assert!(!view.is_deleted && view.problem.is_none());
            app.desk.ask(Order::Watch(3));
            app.desk.ask(Order::DeleteEverything);
            app.wait(|view| view.is_deleted);
            // A second click changes nothing
            app.desk.ask(Order::StartFresh);
            app.desk.ask(Order::StartFresh);
        }
    }

    #[test]
    fn it_only_starts_again_once() {
        let folder = Folder::new("desk-start-once");
        let mut worker = worker(&folder);
        let starts = Arc::new(AtomicU32::new(0));
        let app = folder.0.join("App");
        worker.watch = {
            let starts = Arc::clone(&starts);
            Box::new(move || {
                starts.fetch_add(1, Ordering::Relaxed);
                Watcher::start(app.clone(), || None, |_| {})
            })
        };
        // Nothing was deleted yet, and the last one is a second click
        for (order, expected) in [
            (Order::StartFresh, 0),
            (Order::DeleteEverything, 0),
            (Order::StartFresh, 1),
            (Order::StartFresh, 1),
        ] {
            worker.work([Job::Order(order)].into_iter());
            assert_eq!(starts.load(Ordering::Relaxed), expected);
        }
        worker.stop();
    }

    #[test]
    fn what_was_on_its_way_is_deleted_too() {
        let folder = Folder::new("desk-delete-late");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        let orders = [
            Order::Open(3),
            Order::Find(Finder::Search, "3".into()),
            Order::DeleteEverything,
        ];
        let news = Status {
            files_read: 1,
            ..Status::default()
        };
        let jobs = orders.map(Job::Order).into_iter();
        worker.work(jobs.chain([Job::News(news)]));
        let nothing = View {
            is_deleted: true,
            ..View::default()
        };
        assert_eq!(worker.view, nothing);

        // Later, nobody looks for anything any more
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        worker.work([Job::Order(Order::StartFresh)].into_iter());
        worker.stop();
        let view = &worker.view;
        assert!(view.dashboard.is_some());
        assert!(view.opened.is_none() && view.found.is_none());
    }

    #[test]
    fn another_program_is_not_to_blame_for_everything() {
        let folder = Folder::new("desk-delete-other");
        let (mut worker, answers) = worker_with_answers(&folder);
        worker.stop();
        // There's a file in the place of its folder
        let app = folder.0.join("App");
        fs::remove_dir_all(&app).unwrap();
        fs::write(&app, "").unwrap();
        worker.work([Job::Order(Order::DeleteEverything)].into_iter());
        let Ok(Answer::NotDeleted { is_in_use, why }) = answers.try_recv() else {
            panic!("no answer");
        };
        assert!(!is_in_use && !why.is_empty());
        assert!(app.is_file() && !worker.view.is_deleted);
        worker.stop();
    }

    /// Windows refuses to delete a file that another program has open.
    #[cfg(windows)]
    #[test]
    fn the_app_goes_on_if_it_cannot_delete_everything() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = Folder::new("desk-delete-later");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut app = App::start(&folder);
        // It lets others read and write, but not delete
        let saved_data = folder.0.join("App/forever-trade-desk.db");
        let busy = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(saved_data);
        app.desk.ask(Order::Watch(3));
        app.desk.ask(Order::DeleteEverything);
        let answer = Answer::NotDeleted {
            is_in_use: true,
            why: "Another program is using it.".into(),
        };
        assert_eq!(app.answer(), answer);
        drop(busy);

        fs::write(addon(&folder), file("[2589] = \"xjgh,2i,28,5;\",")).unwrap();
        app.wait(|view| view.markets.len() == 2);
        assert!(!app.view.is_deleted);
        let all = [(1, false), (2, false), (3, true)];
        assert_eq!(app.items(), all);
        assert_eq!(app.restart(&folder).items(), all);
    }

    #[test]
    fn a_pick_shows_at_once_wherever_the_item_is() {
        let folder = Folder::new("desk-everywhere");
        save(&folder, "us-pvp-horde", &[1, 2, 3], LAST_DAY);
        let mut worker = worker(&folder);
        for order in [Order::Open(3), Order::Find(Finder::Search, "3".into())] {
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
        let settings = app.view.settings.as_ref().unwrap();
        let named = |id| vec![(id, format!("Item {id}"))];
        assert_eq!(
            (&settings.watched, &settings.hidden),
            (&named(1), &named(2))
        );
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
    fn a_wrong_folder_is_only_said_once() {
        let folder = Folder::new("desk-wrong-folder");
        let (mut worker, answers) = worker_with_answers(&folder);
        let status = Status {
            is_wrong_folder: true,
            ..Status::default()
        };
        worker.work([Job::News(status)].into_iter());
        assert_eq!(
            answers.try_iter().collect::<Vec<_>>(),
            [Answer::WrongFolder]
        );
        // The view is for what stays true
        assert_eq!(worker.view.status, Status::default());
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
        assert_eq!(app.answer(), Answer::WrongFolder);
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
        assert_eq!(app.desk.answers().next(), None);
    }
}
