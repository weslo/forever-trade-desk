//! An item's page: how it opens, how the user gets back, and what it says about each kind of item

use super::*;
use crate::market::PriceLevels;
use crate::signals::Flag;

/// How many of the falling item are for sale at each price, the cheapest first. It costs 50g 00s, which is also its fair
/// price. The source has only the cheapest ones, so 20 more are for sale.
const LEVELS: [(i64, u32); 5] = [
    (450_000, 3),
    (500_000, 57),
    (520_000, 200),
    (999_999, 100),
    (1_200_000, 20),
];

/// The same market, but something about this item is different.
pub fn with(days: i64, id: u32, change: impl FnOnce(&mut Item)) -> View {
    let mut view = view(days);
    change(item_in(&mut view, id));
    view
}

fn item_in(view: &mut View, id: u32) -> &mut Item {
    let dashboard = Arc::make_mut(view.dashboard.as_mut().unwrap());
    let mut items = dashboard.items.iter_mut();
    items.find(|item| item.id == id).unwrap()
}

/// Price levels from ForeverTrading's newest scan
pub fn levels(item: u32, levels: &[(i64, u32)]) -> Option<(Source, PriceLevels)> {
    let levels = PriceLevels {
        item,
        time: SCANNED,
        levels: levels.to_vec(),
    };
    Some((Source::ForeverTrading, levels))
}

pub fn falling() -> View {
    with(40, FALLING, |item| item.levels = levels(FALLING, &LEVELS))
}

/// A market where nobody sold an item for a while, up to some days ago
pub fn with_a_gap(id: u32, gap: std::ops::RangeInclusive<i64>) -> View {
    view_of(dashboard(40, |other, ago| {
        price(other, ago).filter(|_| other != id || !gap.contains(&ago))
    }))
}

/// Each kind of item that a page can be about
pub fn pages() -> Vec<Case> {
    let page = |view, item, words| Case {
        view,
        page: Some(item),
        typed: "",
        words,
    };
    // All four sources have a price of it from today
    let many_sources = with(40, STEADY, |item| {
        let now = item.now.as_mut().unwrap();
        let first = now.prices[0];
        for (source, price) in [
            (Source::GoonbergTerminal, 81_000),
            (Source::Auctionator, 79_999),
            (Source::Undermine, 78_000),
        ] {
            let saved = Saved {
                source,
                price,
                ..first
            };
            now.prices.push(saved);
        }
    });
    let many_levels: Vec<_> = (0..30).map(|n| (300_000 + n * 1_000, 17)).collect();
    let many_levels = with(40, MANY, |item| item.levels = levels(MANY, &many_levels));
    let crowded = with(40, FALLING, |item| {
        item.name = "A Name That Goes On and On, and That Is Too Long for Every Window".into();
        item.flags = vec![Flag::Falling, Flag::ManyListed, Flag::Doubted];
        item.levels = levels(FALLING, &[(1_234_567_890, 4_000_000), (1_234_567_899, 1)]);
        let now = item.now.as_mut().unwrap();
        now.state = storage::State::Doubted { since: SCANNED };
        (now.quantity, now.prices[0].price) = (Some(4_000_002), 1_234_567_890);
        item.daily.last_mut().unwrap().price = 1_234_567_890;
        item.numbers = Numbers::new(now, &item.daily);
    });
    let mut elsewhere = view(40);
    let opened = item_in(&mut elsewhere, MANY).clone();
    let market = Arc::make_mut(elsewhere.dashboard.as_mut().unwrap());
    market.items.retain(|item| item.id != MANY);
    elsewhere.opened = Some(Item {
        is_key: false,
        ..opened
    });
    let mut with_a_problem = falling();
    with_a_problem.status.problems = vec![bad_file(false)];
    vec![
        page(
            falling(),
            FALLING,
            &[
                "Falling Leaf",
                "Signal: Falling. Fair price now: 50g 00s. ",
                "Signal: Many listed. Listed: 400. ",
                "Price now: 50g 00s. ForeverTrading, ",
                "Fair price: 50g 00s. Price now 0%. ",
                "Normal price: 100g. Price now −50%. ",
                "30-day change: −50%. From 100g on ",
                "Listed: 400. Usually about 100. ",
                "Compared to fair: 0%. ",
                "Fair price, 7 days: −50%. ",
                "Listed vs usual: 4.0×. ",
                "Past days: Undermine. Today: ForeverTrading",
                "Undermine. Newest price: 50g 00s, ",
                "ForeverTrading. Newest price: 50g 00s, ",
                "45g 00s. Listed here: 3. ",
                "Fair price 50g 00s",
                "Above 120g. Listed: 20. Listed at any price: 400. ",
                "!Signals",
                "!Key commodities",
                "!Prices start on",
            ],
        ),
        page(
            view(40),
            GONE,
            &[
                "Signal: None listed. Last price: 20g 00s. ",
                "Last price: 20g 00s. On ",
                "Fair price: 20g 00s. On ",
                "Normal price: 20g 00s. Middle of 30 days. ",
                "Last listed: 2 days ago. Undermine. ",
                "Listed: 0. Usually about 90. ",
                "Compared to fair: –. ",
                "Fair price, 7 days: 0%. ",
                "Listed vs usual: 0×. ",
                "ForeverTrading. Newest price: Last scan today. Used for: –. ",
                "Open the item in ForeverTrading, then type /reload.",
                "!Price now",
            ],
        ),
        page(
            view(40),
            DOUBTED,
            &[
                "Signal: Doubted. Low price first seen: ",
                "Price now: 10g 00s. ForeverTrading, ",
                "Newest scan: ",
                "Fair price: 10g 00s. Price now 0%. ",
                "!30-day change",
            ],
        ),
        page(
            view(40),
            NEW,
            &[
                "new Hat",
                "Signal: 3 of 7 days. ",
                "30-day change: –. First price on ",
                "Fair price, 7 days: –. ",
                "Prices start on ",
            ],
        ),
        page(
            view(1),
            STEADY,
            &[
                "Stop watching",
                "Signal: 1 of 7 days. ",
                "Price now: 8g 00s. ForeverTrading, ",
                "Fair price: –. Needs 2 days. ",
                "Normal price: –. Needs 2 days. ",
                "Days of prices: 1. Signals need 7. ",
                "Listed: 100. First scan. ",
                "Compared to fair: –. ",
                "Listed vs usual: –. ",
                "ForeverTrading. Newest price: 8g 00s, ",
                "!Undermine",
            ],
        ),
        page(
            view(6),
            CHEAP,
            &[
                "Signal: 6 of 7 days. ",
                "6-day change: −29%. From 7g 00s on ",
                "Prices start on ",
            ],
        ),
        // Nobody has ever seen this one, and the other was never sold
        page(
            view(40),
            UNSEEN,
            &[
                "Unseen Dagger",
                "Price now: –. No price yet. ",
                "No prices yet",
                "!Day on the chart",
            ],
        ),
        page(
            view_of(never_sold(dashboard(40, price), GONE)),
            GONE,
            &[
                "Signal: None listed. Listed: 0. ",
                "Price now: –. No price yet. ",
                "Last listed: –. No price yet. ",
                "Listed: 0. ",
                "No prices yet",
            ],
        ),
        // Its last price is older than what the chart shows
        page(
            with_a_gap(GONE, 0..=34),
            GONE,
            &["Last price on ", "Last listed: 35 days ago. "],
        ),
        page(
            with_a_gap(STEADY, 1..=8),
            STEADY,
            &[
                "Fair price: –. Price before: ",
                "Compared to fair: –. Price before this one: ",
            ],
        ),
        page(
            with(40, CHEAP, |item| item.name = "Item 8".into()),
            CHEAP,
            &["Item 8"],
        ),
        page(
            with(40, WATCHED, |item| {
                (item.is_hidden, item.is_watched) = (true, false);
            }),
            WATCHED,
            &["Show on the dashboard", "!Hide from the dashboard"],
        ),
        page(
            with(40, GONE, |item| item.levels = levels(GONE, &[])),
            GONE,
            &["Price levels", "None listed", "!Open the item"],
        ),
        page(
            many_levels,
            MANY,
            &[
                "30g 00s. Listed here: 17. ",
                "32g 90s. Listed here: 17. Up to here: 510. ",
                "Above 32g 90s. Listed: 10. ",
            ],
        ),
        page(
            many_sources,
            STEADY,
            &[
                "Undermine. Newest price: 7g 80s, ",
                "Goonberg Terminal. Newest price: 8g 10s, ",
                "Auctionator. Newest price: 7g 99s, ",
                "Today: 4% apart. ",
            ],
        ),
        page(crowded, FALLING, &["A Name That Goes On", "Newest scan: "]),
        page(elsewhere, MANY, &["Many Buttons", "Watch"]),
        page(
            with_a_problem,
            FALLING,
            &["Can’t read ForeverTrading’s file. ", "Falling Leaf"],
        ),
        page(view(400), RISING, &["Signal: Rising. ", "!Prices start on"]),
    ]
}

#[test]
fn a_row_its_name_and_a_signal_open_the_items_page() {
    let mut screen = Screen::new(view(40));
    let signal = screen.thing("Rising Bread. Rising. ").rect.center();
    let places = [
        screen.cell(RISING, "Item"),
        screen.cell(RISING, "Listed"),
        signal,
    ];
    for at in places {
        screen.open(view(40));
        screen.click(at, PointerButton::Primary);
        assert_eq!(screen.asks, [Ask::Order(Order::Open(RISING))], "{at:?}");
        assert_eq!(screen.thing("Rising Bread").role, Role::Heading);
        assert!(!screen.has("Signals") && !screen.has("Key commodities"));
        // That's not how the keyboard gets there
        assert!(screen.focus().is_none());
    }
    // The star in front of the row doesn't, and neither does the button for the menu
    screen.open(view(40));
    screen.click_on("Watch Rising Bread");
    screen.click(screen.cell(RISING, "Item"), PointerButton::Secondary);
    screen.press(Key::Escape);
    assert!(screen.has("Signals"));
}

#[test]
fn the_keyboard_goes_back_to_where_it_was() {
    let mut screen = Screen::new(view(40));
    let back = "Back to the dashboard";
    for from in ["Rising Bread. Signal: Rising. ", "Rising Bread. Rising. "] {
        for (key, way) in [
            (Key::Enter, "Esc"),
            (Key::Space, "button"),
            (Key::Enter, "tab"),
        ] {
            screen.open(view(40));
            let from = screen.tab_to(from);
            screen.press(key);
            assert_eq!(screen.asks, [Ask::Order(Order::Open(RISING))]);
            // It goes on at the button that leads back, which says nothing by itself
            let focus = screen.focus().unwrap();
            assert_eq!((&*focus.name, &*screen.details()), (back, ""));
            assert!(screen.has_ring(focus.rect));
            match way {
                "Esc" => screen.press(Key::Escape),
                "button" => screen.press(Key::Enter),
                _ => {
                    screen.tab_to("Dashboard");
                    screen.press(Key::Enter);
                }
            }
            assert!(screen.has("Signals") && !screen.has(back), "{way}");
            let focus = screen.focus().unwrap();
            assert_eq!((focus.name, focus.rect), (from.name, from.rect), "{way}");
        }
    }
}

#[test]
fn the_pointer_goes_back_without_the_keyboard() {
    let mut screen = Screen::new(view(40));
    for way in ["Back to the dashboard", "Dashboard", "Esc"] {
        screen.open(view(40));
        // Something else had the keyboard before
        screen.focus_on("Watch Cheap Trick");
        screen.click(screen.cell(RISING, "Listed"), PointerButton::Primary);
        assert_eq!(screen.thing("Dashboard").role, Role::Link);
        if way == "Esc" {
            screen.press(Key::Escape);
        } else {
            screen.click_on(way);
        }
        assert!(screen.has("Signals"), "{way}");
        assert!(screen.focus().is_none(), "{way}");
        // The tab is only for going back
        assert_eq!(screen.thing("Dashboard").role, Role::Label);
    }
}

#[test]
fn esc_closes_one_thing_at_a_time() {
    let mut screen = Screen::new(falling());
    screen.open_page(FALLING);
    screen.click_on("Market: ");
    assert!(screen.has("US PvP, Horde"));
    screen.press(Key::Escape);
    assert!(!screen.has("US PvP, Horde") && screen.has("Price levels"));
    screen.press(Key::Escape);
    assert!(!screen.has("Price levels") && screen.has("Signals"));
    // There's nothing left to close
    screen.press(Key::Escape);
    assert!(screen.has("Signals"));
}

#[test]
fn a_page_shows_as_many_days_as_the_dashboard() {
    let mut screen = Screen::new(view(40));
    screen.press(Key::Num1);
    screen.open_page(CHEAP);
    assert!(screen.thing("7 days").is_on);
    assert!(screen.has("7-day change: −29%. "));
    for (key, button, days) in [
        (Key::Num2, "30 days", 30),
        (Key::Num3, "90 days", 40),
        (Key::Num1, "7 days", 7),
    ] {
        screen.press(key);
        assert!(screen.thing(button).is_on && screen.has(&format!("{days}-day change: ")));
    }
    screen.click_on("90 days");
    assert!(screen.has("40-day change: "));
    screen.press(Key::Escape);
    assert!(screen.thing("90 days").is_on && screen.has("40-day change"));
}

#[test]
fn the_buttons_of_a_page_change_the_lists() {
    let changed = |is_watched, is_hidden| {
        with(40, CHEAP, |item| {
            (item.is_watched, item.is_hidden) = (is_watched, is_hidden);
        })
    };
    let (watch, hide) = (Order::Watch(CHEAP), Order::Hide(CHEAP));
    let (stop, show) = (Order::StopWatching(CHEAP), Order::Unhide(CHEAP));
    let (watch, stop) = (("Watch", watch), ("Stop watching", stop));
    let (hide, show) = (
        ("Hide from the dashboard", hide),
        ("Show on the dashboard", show),
    );
    for size in [BIG, SMALL] {
        let mut screen = Screen::of_size(size, View::default());
        for (is_watched, is_hidden, buttons) in [
            (false, false, [&watch, &hide]),
            (true, false, [&stop, &hide]),
            (false, true, [&watch, &show]),
        ] {
            for (name, order) in buttons {
                let order = [Ask::Order(order.clone())];
                screen.open(changed(is_watched, is_hidden));
                screen.open_page(CHEAP);
                screen.asks.clear();
                screen.click_on(name);
                assert_eq!(screen.asks, order);
                for key in [Key::Enter, Key::Space] {
                    screen.asks.clear();
                    screen.focus_on(name);
                    screen.press(key);
                    assert_eq!(screen.asks, order, "{key:?}");
                }
            }
        }
        // The keyboard stays on a button when it changes
        for (before, after, name) in [
            ((false, false), (true, false), "Stop watching"),
            ((false, false), (false, true), "Show on the dashboard"),
        ] {
            screen.open(changed(before.0, before.1));
            screen.open_page(CHEAP);
            let first = if after.0 { watch.0 } else { hide.0 };
            screen.tab_to(first);
            screen.window.set(changed(after.0, after.1));
            screen.draw(vec![]);
            screen.settle();
            assert_eq!(screen.focus().unwrap().name, name);
        }
    }
}

#[test]
fn a_page_stays_open_when_its_item_leaves_the_dashboard() {
    let mut screen = Screen::new(view(40));
    screen.open_page(RISING);
    let mut hidden = without(RISING, true);
    let item = hidden.gone.as_ref().unwrap().item.clone();
    hidden.opened = Some(Item {
        is_hidden: true,
        ..item
    });
    screen.window.set(hidden.clone());
    screen.draw(vec![]);
    screen.settle();
    assert!(screen.has("Show on the dashboard"));
    // Its row says so when the user goes back
    screen.press(Key::Escape);
    assert!(screen.has("Rising Bread is hidden") && screen.has("Undo"));

    // If there's nothing to show any more, the dashboard is there again
    screen.open(hidden);
    screen.open_page(RISING);
    screen.window.set(View::default());
    screen.draw(vec![]);
    screen.settle();
    assert!(!screen.has("Rising Bread"));
    screen.window.set(view(40));
    screen.draw(vec![]);
    screen.settle();
    assert!(screen.has("Signals") && !screen.has("Price levels"));
}

/// The first line is the title, and the last one says where it's from.
#[test]
fn everything_on_a_page_has_its_details() {
    let clock = Clock::stopped(NOW);
    let day = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let time = clock.time(SCANNED);
    let scan = format!("ForeverTrading at {time}, 12 minutes ago");
    let sources = "Past days: Undermine. Today: ForeverTrading";
    let price = format!("50g 00s, Fair price: 50g 00s, Normal price: 100g, {scan}");
    let fair = format!(
        "Fair price 50g 00s, Middle of: 3 days, {}: 50g 00s, {}: 50g 00s, {}: 50g 00s, 7 days ago: 100g, Undermine, busiest hour each day",
        day(3),
        day(2),
        day(1)
    );
    let normal = format!(
        "Normal price 100g, Compared to normal: −50%, 30-day low: 50g 00s, 30-day high: 100g, Middle of: 30 days, {sources}"
    );
    let falling_flag = format!(
        "Falling, Fair price now: 50g 00s, 7 days ago: 100g, Change: −50%, Threshold: −20%, Undermine, to {}",
        day(1)
    );
    let many_flag = format!(
        "Many listed, Listed: 400, Usually listed: 100, Compared to usual: 4.0×, Threshold: 3×, {scan}"
    );
    let mut screen = Screen::new(falling());
    screen.open_page(FALLING);
    for (thing, expected) in [
        ("Signal: Falling", &falling_flag),
        ("Signal: Many listed", &many_flag),
        ("Price now: ", &price),
        ("Fair price: ", &fair),
        ("Normal price: ", &normal),
        (
            "30-day change: ",
            &format!(
                "−50% in 30 days, {}: 100g, Today: 50g 00s, Then: Undermine. Now: ForeverTrading",
                day(29)
            ),
        ),
        (
            "Listed: 400",
            &format!(
                "400 listed, Usually listed: 100, Compared to usual: 4.0×, Many listed at: 3×, {scan}"
            ),
        ),
        (
            "Compared to fair: ",
            &format!("Same as fair, Price now: 50g 00s, Fair price: 50g 00s, {scan}"),
        ),
        ("Fair price, 7 days: ", &falling_flag),
        ("Listed vs usual: ", &many_flag),
        // The names of the lines on the chart
        ("Now 50g 00s", &price),
        ("Fair 50g 00s", &fair),
        ("Normal 100g", &normal),
        (
            "45g 00s. Listed here",
            &format!(
                "45g 00s, Listed here: 3, Up to here: 3, Cost of all: 135g, Used as the price: No, too few, {scan}"
            ),
        ),
        (
            "50g 00s. Listed here",
            &format!(
                "50g 00s, Listed here: 57, Up to here: 60, Cost of all: 2,985g, Used as the price: Yes, {scan}"
            ),
        ),
        (
            "52g 00s. Listed here",
            &format!(
                "52g 00s, Listed here: 200, Up to here: 260, Cost of all: 13,385g, {scan}"
            ),
        ),
        ("Fair price 50g 00s", &fair),
        (
            "Above 120g",
            &format!("Above 120g, Listed: 20, Listed at any price: 400, {scan}"),
        ),
        (
            "Undermine. Newest price: ",
            &format!(
                "Undermine, Newest price: 50g 00s, Listed: 100, Days used: 29 of 30, Undermine on {}",
                day(1)
            ),
        ),
        (
            "ForeverTrading. Newest price: ",
            &format!(
                "ForeverTrading, Newest price: 50g 00s, Listed: 400, Last scan: Today, {time}, Days used: 1 of 30, {scan}"
            ),
        ),
        (
            "Back to the dashboard",
            &"Back to the dashboard, Key: Esc, It opens where you left it".into(),
        ),
        (
            "Hide from the dashboard",
            &"Hide from the dashboard, Dashboard: Leaves the list, Watchlist: Not on it, New prices: Still come in, Undo it here".into(),
        ),
        (
            "90 days",
            &"Days shown, Keys: 1, 2 and 3, Normal is always the last 30 days".into(),
        ),
    ] {
        screen.point(Pos2::ZERO);
        screen.point(screen.thing(thing).rect.center());
        assert_eq!(&screen.details(), expected, "{thing}");
    }
    // The name is whole, and the button says what it does
    for thing in ["Falling Leaf", "Item 1", "Watch", "Sources"] {
        screen.point(screen.thing(thing).rect.center());
        assert_eq!(screen.details(), "", "{thing}");
    }

    // The keyboard gets to most of these too. A screen reader says the same, after what's on screen.
    screen.point(Pos2::ZERO);
    for (thing, details) in [
        ("Signal: Falling", &falling_flag),
        ("Fair price: ", &fair),
        ("Listed vs usual: ", &many_flag),
    ] {
        let found = screen.tab_to(thing);
        assert_eq!(&screen.details(), details, "{thing}");
        let words = details.split_once(", ").unwrap().1;
        let heard = found.name.replace(". ", ", ");
        assert!(
            heard.ends_with(&words.replace(". ", ", ")),
            "{}",
            found.name
        );
    }
    screen.tab_to("Hide from the dashboard");
    assert!(screen.details().starts_with("Hide from the dashboard, "));
}

#[test]
fn the_details_of_other_items_say_what_is_different() {
    let clock = Clock::stopped(NOW);
    let day = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let sources = "Past days: Undermine. Today: ForeverTrading";
    let mut screen = Screen::new(View::default());
    let mut check = |view: &View, item, thing: &str, expected: &str| {
        screen.open(view.clone());
        screen.open_page(item);
        screen.point(screen.thing(thing).rect.center());
        assert_eq!(screen.details(), expected, "{thing} of {item}");
    };

    // Nobody sells it
    let market = view(40);
    let flag = format!(
        "None listed, Last price: 20g 00s, Fair price then: 20g 00s, Usually listed: 90, Undermine, last listed on {}",
        day(2)
    );
    for thing in ["Last price: ", "Last listed: ", "Compared to fair: "] {
        check(&market, GONE, thing, &flag);
    }
    check(
        &market,
        GONE,
        "Normal price: ",
        "Normal price 20g 00s, 30-day low: 20g 00s, 30-day high: 20g 00s, Middle of: 30 days, Undermine",
    );
    check(
        &market,
        GONE,
        "Fair price, 7 days: ",
        &format!(
            "0% in 7 days, Fair price now: 20g 00s, 7 days before: 20g 00s, Falling, Rising at: ±20%, Undermine, to {}",
            day(3)
        ),
    );
    check(
        &market,
        GONE,
        "Listed vs usual: ",
        &format!("0.0× usual, Listed: 0, Usually listed: 90, Many listed at: 3×, {scan}"),
    );
    check(
        &market,
        GONE,
        "ForeverTrading. Newest price: ",
        &format!(
            "ForeverTrading, Last scan: Today, {}, Days used: 0 of 30, {scan}",
            clock.time(SCANNED)
        ),
    );

    // The newest price is doubted
    check(
        &market,
        DOUBTED,
        "Newest scan: ",
        &format!(
            "Doubted, Low price first seen: Today, {}, Price in use: 10g 00s, Settled by: The next price, {scan}",
            clock.time(SCANNED - 3 * 60)
        ),
    );
    // It's too new, too old to compare with, or the first day of all
    let few = format!("3 of 7 days, Days of prices: 3, Signals need: 7, {scan}");
    check(&market, NEW, "30-day change: ", &few);
    check(
        &market,
        NEW,
        "Fair price, 7 days: ",
        &format!(
            "No 7-day change, Fair price now: 9g 00s, 7 days ago: –, Undermine, to {}",
            day(1)
        ),
    );
    let first = view(1);
    let few = format!("1 of 7 days, Days of prices: 1, Signals need: 7, {scan}");
    for thing in [
        "Fair price: ",
        "Normal price: ",
        "Days of prices: ",
        "Compared to fair: ",
        "Fair price, 7 days: ",
        "Listed vs usual: ",
    ] {
        check(&first, STEADY, thing, &few);
    }
    let gap = with_a_gap(STEADY, 1..=8);
    let too_old = format!(
        "No fair price, Price before this one: {}, Fair price uses: The 7 days before, {scan}",
        day(9)
    );
    for thing in ["Fair price: ", "Compared to fair: ", "Fair price, 7 days: "] {
        check(&gap, STEADY, thing, &too_old);
    }

    // The numbers without a flag say where one starts
    check(
        &market,
        STEADY,
        "Normal price: ",
        &format!(
            "Normal price 8g 05s, Compared to normal: −1%, 30-day low: 8g 00s, 30-day high: 8g 11s, Middle of: 30 days, {sources}"
        ),
    );
    check(
        &market,
        STEADY,
        "Listed vs usual: ",
        &format!("1.0× usual, Listed: 100, Usually listed: 100, Many listed at: 3×, {scan}"),
    );
    // It was never for sale
    for thing in ["Price now: ", "Listed: ", "Listed vs usual: "] {
        let words = format!("0 of 7 days, Days of prices: 0, Signals need: 7, {scan}");
        check(&market, UNSEEN, thing, &words);
    }

    // What hiding it does
    for (item, dashboard, watchlist) in [
        (WATCHED, "Leaves the list", "Leaves it"),
        (CHEAP, "Leaves the list", "Not on it"),
    ] {
        let words = format!(
            "Hide from the dashboard, Dashboard: {dashboard}, Watchlist: {watchlist}, New prices: Still come in, Undo it here"
        );
        check(&market, item, "Hide from the dashboard", &words);
    }
    let change = |is_hidden| {
        with(40, WATCHED, |item| {
            (item.is_watched, item.is_hidden) = (false, is_hidden);
        })
    };
    let words = "Hide from the dashboard, Dashboard: Stays off it, Watchlist: Not on it, New prices: Still come in, Undo it here";
    check(&change(false), WATCHED, "Hide from the dashboard", words);
    let words = "Hidden from the dashboard, Dashboard: Hidden, Watchlist: Not on it, New prices: Still come in, Undo it here";
    check(&change(true), WATCHED, "Show on the dashboard", words);
}

#[test]
fn the_sources_say_what_each_price_is_used_for() {
    let clock = Clock::stopped(NOW);
    let (time, day) = (clock.time(SCANNED), |ago: i64| {
        clock.date((TODAY - ago) * DAY + DAY / 2)
    });
    let mut screen = Screen::new(View::default());
    let mut rows = |market: Dashboard, item| {
        screen.open(view_of(market));
        screen.open_page(item);
        let mut rows = screen.things();
        rows.retain(|thing| thing.name.contains(". Newest price: "));
        rows.sort_by_key(|row| row.rect.top() as i32);
        let words = rows.iter().map(|row| {
            let (words, _) = row.name.split_once(". Price it gives: ").unwrap();
            words
                .replace(". Newest price: ", ": ")
                .replace(" Used for:", "")
        });
        words.collect::<Vec<_>>()
    };
    let mixed = |saved: fn(i64) -> bool| {
        dashboard_of(40, move |id, ago| {
            let of = if saved(ago) { scanned } else { by_day };
            Some(of(id, ago, price(id, ago)?))
        })
    };
    // Undermine has the past, and ForeverTrading has today
    assert_eq!(
        rows(mixed(|ago| ago == 0), STEADY),
        [
            format!("Undermine: 8g 00s, {}. Past days", day(1)),
            format!("ForeverTrading: 8g 00s, {time} today. Price now")
        ]
    );
    // ForeverTrading also has a day that Undermine doesn't
    assert_eq!(
        rows(mixed(|ago| ago % 5 == 0), STEADY),
        [
            format!("Undermine: 8g 00s, {}. Past days", day(1)),
            format!("ForeverTrading: 8g 00s, {time} today. Both")
        ]
    );
    // It has all of them, and no source is there that has nothing
    assert_eq!(
        rows(mixed(|_| true), STEADY),
        [format!("ForeverTrading: 8g 00s, {time} today. All prices")]
    );
    // The newest scan found none, so an older price of the same source isn't there any more
    assert_eq!(
        rows(mixed(|ago| ago == 0 || ago == 4), GONE),
        [
            format!("Undermine: 20g 00s, {}. All prices", day(2)),
            "ForeverTrading: Last scan today. Past days".into()
        ]
        .map(|words: String| words.replace("All prices", "Both"))
    );
}

#[test]
fn a_page_says_when_a_source_last_scanned() {
    let clock = Clock::stopped(NOW);
    let mut market = dashboard(40, price);
    market.scans = vec![(Source::ForeverTrading, SCANNED - 2 * DAY)];
    let mut screen = Screen::new(view_of(market));
    screen.open_page(GONE);
    let last = clock.date(SCANNED - 2 * DAY);
    let words = format!("ForeverTrading. Newest price: Last scan {last}. Used for: –. ");
    assert!(screen.has(&words), "{words}");
}

#[test]
fn an_item_is_on_screen_by_its_number_only_once() {
    let count = |screen: &Screen, words: &str| {
        let texts = screen.texts().into_iter();
        texts.filter(|(text, _)| text == words).count()
    };
    let mut screen = Screen::new(view(40));
    screen.open_page(CHEAP);
    assert_eq!(count(&screen, "Item 8"), 1);
    screen.open(with(40, CHEAP, |item| item.name = "Item 8".into()));
    screen.open_page(CHEAP);
    assert_eq!(count(&screen, "Item 8"), 1);
    assert_eq!(screen.thing("Item 8").role, Role::Heading);
}

#[test]
fn a_small_page_scrolls_and_starts_at_the_top() {
    let mut screen = Screen::of_size(SMALL, falling());
    let head = |screen: &Screen| screen.thing("Back to the dashboard").rect.top();
    screen.open_page(FALLING);
    let top = head(&screen);
    screen.point(pos2(300.0, 400.0));
    screen.scroll(-100.0);
    assert_eq!(head(&screen), top - 100.0);
    // All of it can be seen, with some space under it
    screen.scroll(-5000.0);
    let last = screen.thing("Above 120g").rect.bottom();
    let sources = screen.thing("ForeverTrading. Newest price: ").rect.bottom();
    let bottom = SMALL.y - STATUS_HEIGHT;
    assert!(last.max(sources) < bottom - GAP, "{last}, {sources}");
    // The next page starts at the top again
    screen.press(Key::Escape);
    screen.open_page(RISING);
    assert_eq!(head(&screen), top);

    // In the design's own window there's room for everything, so only a long list of levels scrolls
    let long: Vec<_> = (0..30).map(|n| (300_000 + n * 1_000, 17)).collect();
    let mut screen = Screen::new(with(40, MANY, |item| item.levels = levels(MANY, &long)));
    screen.open_page(MANY);
    let top = head(&screen);
    for at in [pos2(300.0, 400.0), pos2(1000.0, 500.0)] {
        screen.point(at);
        screen.scroll(-5000.0);
        assert_eq!(head(&screen), top);
    }
    let last = screen.thing("Above 32g 90s").rect.bottom();
    assert!(last < BIG.y - STATUS_HEIGHT - GAP, "{last}");
}

#[test]
fn the_keyboard_can_see_all_of_a_small_page() {
    let mut screen = Screen::of_size(SMALL, falling());
    screen.open_page(FALLING);
    let inside = Rect::from_min_max(
        pos2(0.0, TOP_HEIGHT),
        pos2(SMALL.x, SMALL.y - STATUS_HEIGHT),
    );
    for thing in [
        "Price now: ",
        "Listed vs usual: ",
        "Day on the chart",
        "ForeverTrading. Newest price: ",
        "Above 120g",
        "Back to the dashboard",
    ] {
        let place = screen.tab_to(thing).rect;
        assert!(inside.contains_rect(place), "{thing}: {place:?}");
    }
}
