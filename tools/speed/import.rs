//! Times how long prices take to get from ForeverTrading's file onto the screen. REQ-051 says under a second for a new
//! scan. It also times how soon the saved ones are there after a start, which is a part of REQ-047, and how long a search
//! takes.
//!
//!   cargo bench --bench import
//!
//! It makes up a file like one after 90 days with 5 scans a day: 7,700 items, and every look at the 220 that the player
//! follows.

#![forbid(unsafe_code)]

use std::fmt::Write;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{Context, Pos2, RawInput, Rect, vec2};
use forever_trade_desk::clock::Clock;
use forever_trade_desk::dashboard::Dashboard;
use forever_trade_desk::desk::Desk;
use forever_trade_desk::market::Source;
use forever_trade_desk::signals::Thresholds;
use forever_trade_desk::storage::Storage;
use forever_trade_desk::window::Window;
use forever_trade_desk::{forever_trading, saved_file, search};

const ITEMS: i64 = 7_700;
const FOLLOWED: i64 = 220;
const DAYS: i64 = 90;

const MINUTE: i64 = 60;
const DAY: i64 = 24 * 60 * MINUTE;
const BETWEEN_SCANS: i64 = DAY / 5;

/// The addon counts minutes and days from these times.
const MINUTES_FROM: i64 = 1_704_067_200;
const DAYS_FROM: i64 = 1_577_836_800;

/// The newest scan in the first file
const START: i64 = DAYS_FROM + 2_600 * DAY + DAY / 2;

fn main() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("import");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("made-up.lua");

    let contents = file(START);
    let size = contents.len() as f64 / 1024.0 / 1024.0;
    println!("A file of {size:.1} MB");
    fs::write(&path, contents).unwrap();
    let import = |storage: &mut Storage, now| {
        let file = saved_file::load(&path).unwrap();
        let report = forever_trading::read(&file, now).unwrap();
        storage.add(Source::ForeverTrading, report).unwrap()
    };

    let mut run = 0;
    let first = median(5, || {
        run += 1;
        let mut storage = Storage::open(&folder.join(run.to_string())).unwrap();
        time(|| assert!(import(&mut storage, START) >= (ITEMS * DAYS) as usize))
    });
    println!("The first time: {first:.0} ms");

    let mut storage = Storage::open(&folder.join("1")).unwrap();
    let again = median(11, || time(|| assert_eq!(import(&mut storage, START), 0)));
    println!("Again, with nothing new: {again:.0} ms");

    let mut now = START;
    let one_more = median(11, || {
        now += BETWEEN_SCANS;
        fs::write(&path, file(now)).unwrap();
        time(|| assert!(import(&mut storage, now) >= ITEMS as usize))
    });
    println!("With one more scan: {one_more:.0} ms");

    let market = storage.markets().unwrap().remove(0);
    let watched: Vec<_> = (0..26).map(|n| item(n * 150) as u32).collect();
    let load = || Dashboard::load(&storage, &market, &watched, &[], &Thresholds::default());
    let show = median(21, || time(|| assert!(load().unwrap().items.len() > 40)));
    println!("Loading the dashboard, with the 24 busiest items and 26 watched ones: {show:.0} ms");
    let dashboard = load().unwrap();
    for text in ["i", "item 2", "made-up item 77"] {
        let find = median(21, || {
            time(|| {
                let found = search::find(&storage, text, &watched).unwrap();
                let items = dashboard.load_items(&storage, &found, &watched, &[]);
                assert_eq!(items.unwrap().len(), search::MOST);
            })
        });
        println!("Looking for \"{text}\": {find:.1} ms");
    }

    drop(storage);

    // By itself, from the file to the screen
    let game = folder.join("World of Warcraft/_forever_");
    let account = game.join("WTF").join("Account").join("1#1");
    let path = account.join("SavedVariables").join("ForeverTrading.lua");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let today = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let mut now = today.as_secs() as i64 / MINUTE * MINUTE - 20 * BETWEEN_SCANS;
    fs::write(&path, file(now)).unwrap();
    let mut app = App::start(&folder, &game);
    app.show_prices_from(now);
    let mut slowest: f64 = 0.0;
    let mut run = 0;
    let by_itself = median(11, || {
        now += BETWEEN_SCANS;
        run += 1;
        let contents = file(now);
        // It looks every half second, and the game can save at any moment in between
        thread::sleep(Duration::from_millis(run * 45));
        fs::write(&path, contents).unwrap();
        let time = time(|| app.show_prices_from(now));
        slowest = slowest.max(time);
        time
    });
    println!("From the game's file to the screen: {by_itself:.0} ms (slowest {slowest:.0})");
    let draw = median(101, || time(|| app.draw()));
    println!("Drawing it again: {draw:.1} ms");
    app.desk.close();

    let start = median(11, || {
        let mut app = None;
        let time = time(|| {
            let app = app.insert(App::start(&folder, &game));
            app.show_prices_from(now);
        });
        app.unwrap().desk.close();
        time
    });
    println!("From a start to the saved prices, without opening a real window: {start:.0} ms");

    fs::remove_dir_all(folder).unwrap();
}

/// The app, but its window is only drawn in memory
struct App {
    desk: Desk,
    /// Says when there's something new to draw
    wake: Receiver<()>,
    ctx: Context,
    window: Window,
}

impl App {
    fn start(folder: &Path, game: &Path) -> Self {
        let (tell, wake) = mpsc::channel();
        let (own, game) = (folder.join("watched"), game.to_path_buf());
        let find = move || Some(game.clone());
        let desk = Desk::start(own, find, move || tell.send(()).unwrap_or_default());
        let ctx = Context::default();
        let window = Window::new(&ctx, Clock::default(), None);
        Self {
            desk,
            wake,
            ctx,
            window,
        }
    }

    /// Draws whatever is new, until that's the prices from some time.
    fn show_prices_from(&mut self, time: i64) {
        let mut newest = None;
        while newest != Some(time) {
            self.wake.recv().unwrap();
            if let Some(view) = self.desk.news() {
                newest = view.dashboard.as_ref().map(|dashboard| dashboard.newest);
                self.window.set(view);
                self.draw();
            }
        }
    }

    fn draw(&mut self) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0))),
            ..RawInput::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| self.window.show(ui));
        output.textures_delta.clear();
        black_box(self.ctx.tessellate(output.shapes, output.pixels_per_point));
    }
}

/// In milliseconds
fn time(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_secs_f64() * 1000.0
}

fn median(runs: usize, run: impl FnMut() -> f64) -> f64 {
    let mut times: Vec<_> = std::iter::repeat_with(run).take(runs).collect();
    times.sort_by(f64::total_cmp);
    times[runs / 2]
}

/// The addon's file after a scan at some time
fn file(now: i64) -> String {
    let today = (now - DAYS_FROM) / DAY;
    let minute = |time: i64| base_36((time - MINUTES_FROM) / MINUTE);
    let price = |item: i64, time: i64| {
        let seed = item * 7_919 + time / 3_600;
        (100 + seed * 31 % 50_000, 1 + seed * 37 % 3_000)
    };

    let mut file = String::from("\r\nForeverTradingDB = {\r\n[\"realms\"] = {\r\n");
    file += "[\"eu-normal-Alliance\"] = {\r\n[\"days\"] = {\r\n";
    for item in (0..ITEMS).map(item) {
        write!(file, "[{item}] = \"").unwrap();
        for day in today - DAYS..today {
            let (price, quantity) = price(item, day);
            let (day, price, quantity) = (base_36(day), base_36(price), base_36(quantity));
            write!(file, "{day},{price},{price},{price},{price},{quantity},3k;").unwrap();
        }
        file += "\",\r\n";
    }
    file += "},\r\n[\"today\"] = {\r\n";
    for item in (0..ITEMS).map(item) {
        let (price, quantity) = price(item, now);
        let (day, price, quantity) = (base_36(today), base_36(price), base_36(quantity));
        let time = minute(now);
        let record = format!("{day},{price},{price},{price},{price},{quantity},3k,{time}");
        write!(file, "[{item}] = \"{record}\",\r\n").unwrap();
    }
    file += "},\r\n[\"snaps\"] = {\r\n";
    for item in (0..FOLLOWED).map(item) {
        write!(file, "[{item}] = \"").unwrap();
        for time in (0..225).rev().map(|n| now - n * BETWEEN_SCANS) {
            let (price, quantity) = price(item, time);
            let (time, price, quantity) = (minute(time), base_36(price), base_36(quantity));
            write!(file, "{time},{price},{quantity},3k,9;").unwrap();
        }
        file += "\",\r\n";
    }
    file += "},\r\n[\"books\"] = {\r\n";
    for item in (0..FOLLOWED).map(item) {
        let levels = "2n,c,3;2s,s,5;32,1b,7;".repeat(5);
        write!(
            file,
            "[{item}] = \"{},3k,rs,9,full;{levels}\",\r\n",
            minute(now)
        )
        .unwrap();
    }
    file += "},\r\n[\"scans\"] = {\r\n";
    for time in (0..300).rev().map(|n| now - n * BETWEEN_SCANS) {
        write!(
            file,
            "{{\r\n[\"t\"] = {time},\r\n[\"source\"] = \"full\",\r\n}},\r\n"
        )
        .unwrap();
    }
    write!(
        file,
        "}},\r\n[\"meta\"] = {{\r\n[\"lastFull\"] = {now},\r\n}},\r\n}},\r\n}},\r\n"
    )
    .unwrap();
    file += "[\"names\"] = {\r\n[\"enUS\"] = {\r\n";
    for item in (0..ITEMS).map(item) {
        write!(file, "[{item}] = \"Made-up Item {item}\",\r\n").unwrap();
    }
    file + "},\r\n},\r\n}\r\n"
}

/// The game's item numbers are far apart, and an addon saves them in no useful order.
fn item(n: i64) -> i64 {
    2_589 + n * 7_919 % ITEMS * 33
}

fn base_36(mut number: i64) -> String {
    let mut digits = vec![];
    while number > 0 || digits.is_empty() {
        digits.push(char::from_digit((number % 36) as u32, 36).unwrap());
        number /= 36;
    }
    digits.iter().rev().collect()
}
