//! The facts behind the numbers in markets of another kind: with one source, with gaps, and with few days

use super::facts::{Facts, percent};
use super::*;
use crate::signals;
use crate::test_zone;

/// What the window says about a market at a moment, when it shows 30 days
fn say<T>(dashboard: &Dashboard, clock: &Clock, words: impl Fn(&Facts) -> T) -> T {
    words(&Facts {
        dashboard,
        clock,
        view: 30,
    })
}

fn item(market: &Dashboard, id: u32) -> &Item {
    market.items.iter().find(|item| item.id == id).unwrap()
}

/// The value beside a label
fn value(details: &parts::Details, label: &str) -> Option<String> {
    let mut lines = details.lines.iter();
    let found = lines.find(|(found, _)| found == label);
    found.map(|(_, value)| value.clone())
}

/// A market that only ForeverTrading has scanned
fn only_scans(days: i64) -> Dashboard {
    dashboard_of(days, |id, ago| Some(scanned(id, ago, price(id, ago)?)))
}

#[test]
fn it_says_where_a_markets_days_are_from() {
    let clock = Clock::stopped(NOW);
    let from = |market: &Dashboard| say(market, &clock, |facts| facts.normal().source);
    assert_eq!(from(&only_scans(40)), "ForeverTrading");
    assert_eq!(from(&only_scans(1)), "ForeverTrading");
    let mixed = dashboard_of(40, |id, ago| {
        let saved = if ago % 7 == 0 { scanned } else { by_day };
        Some(saved(id, ago, price(id, ago)?))
    });
    assert_eq!(
        from(&mixed),
        "Past days: Undermine and ForeverTrading. Today: ForeverTrading"
    );
    let on = |market, ago| say(market, &clock, |facts| facts.day(TODAY - ago, None).source);
    assert_eq!(
        [on(&mixed, 7), on(&mixed, 8)],
        ["ForeverTrading", "Undermine"]
    );
    // One item's last price is from a scan the day before, but that isn't from this day
    let one_scan = dashboard_of(40, |id, ago| {
        let saved = if ago == 2 { scanned } else { by_day };
        Some(saved(id, ago, price(id, ago)?))
    });
    assert_eq!(on(&one_scan, 1), "Undermine");
}

#[test]
fn a_day_has_the_date_of_its_newest_price() {
    let clock = Clock::stopped(NOW);
    // Each item was scanned at another time, and only one of them three days ago
    let market = dashboard_of(40, |id, ago| {
        let price = scanned(id, ago, price(id, ago)?);
        let is_there = ago != 3 || id == STEADY;
        is_there.then_some(Saved {
            time: price.time + i64::from(id) * 60,
            ..price
        })
    });
    let dated = |market, ago| say(market, &clock, |facts| facts.dated(TODAY - ago));
    let scan = |ago: i64, id: u32| SCANNED - ago * DAY + i64::from(id) * 60;
    // The last day goes by any item, and the ones before by those in the chart
    assert_eq!(dated(&market, 0), scan(0, WATCHED));
    assert_eq!(dated(&market, 1), scan(1, CHEAP));
    assert_eq!(dated(&market, 3), scan(3, STEADY));
    // On an item's own page, it's the date of its own price, if there's one from that day
    let own = |id, ago| {
        let item = item(&market, id);
        say(&market, &clock, |facts| {
            facts.dated_by(Some(item), TODAY - ago)
        })
    };
    assert_eq!(own(STEADY, 0), scan(0, STEADY));
    assert_eq!(own(CHEAP, 3), scan(3, STEADY));
    // Undermine doesn't say when it was, so it's the middle of the day
    let noon = |ago: i64| (TODAY - ago) * DAY + DAY / 2;
    let both = dashboard(40, price);
    assert_eq!(dated(&both, 0), SCANNED);
    assert_eq!(dated(&both, 1), noon(1));
    // That's also newer than a scan from right after the day started
    let early = dashboard_of(40, |id, ago| {
        let (time, price) = ((TODAY - ago) * DAY + HOUR, price(id, ago)?);
        let scan = Saved {
            time,
            ..scanned(id, ago, price)
        };
        Some(if id == STEADY {
            scan
        } else {
            by_day(id, ago, price)
        })
    });
    assert_eq!(dated(&early, 1), noon(1));
    // On a day without prices, it isn't the last one's
    let with_gap = |id, ago| Some(scanned(id, ago, price(id, ago).filter(|_| ago != 5)?));
    assert_eq!(dated(&dashboard_of(40, with_gap), 5), noon(5));
}

#[test]
fn no_day_is_from_tomorrow() {
    // A scan right before midnight UTC, and then the user looked at one item in the game. In America, that's all in one
    // afternoon.
    let (scan, look) = (TODAY * DAY - 10 * 60, TODAY * DAY + 10 * 60);
    let market = dashboard_of(40, |id, ago| {
        let time = match (id, ago) {
            (WATCHED, 0) => look,
            (_, 0) => return None,
            _ => scan - (ago - 1) * DAY,
        };
        let price = scanned(id, ago, price(id, ago)?);
        Some(Saved { time, ..price })
    });
    let clock = Clock::stopped(look + 5 * 60);
    say(&market, &clock, |facts| {
        assert_eq!([facts.dated(TODAY - 1), facts.dated(TODAY)], [scan, look]);
        assert_eq!(facts.day_name(TODAY), "Today");
        let steady = item(&market, STEADY);
        assert_eq!(facts.short_day_name(Some(steady), TODAY), "Today");
        assert_eq!(facts.on_day(steady, TODAY).title, "No price today");
    });
}

#[test]
fn a_past_day_says_what_its_price_is() {
    let clock = Clock::stopped(NOW);
    let of_days = |market: Dashboard| {
        let steady = item(&market, STEADY);
        let source = |ago| {
            say(&market, &clock, |facts| {
                facts.on_day(steady, TODAY - ago).source
            })
        };
        [source(1), source(0)]
    };
    let newest = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    assert_eq!(
        of_days(dashboard(40, price)),
        ["Undermine, busiest hour that day", &newest]
    );
    // Without Undermine, the scans of the days before are still there
    let scans = |id, ago| Some(scanned(id, ago, price(id, ago)?));
    assert_eq!(
        of_days(dashboard_of(40, scans)),
        ["ForeverTrading, last scan that day", &newest]
    );
}

#[test]
fn today_is_what_the_clock_says() {
    // Two days before the newest scan was the last time that someone sold this one
    let market = dashboard(40, price);
    let gone = item(&market, GONE);
    let ages = |now| {
        let clock = Clock::stopped(now);
        let source = say(&market, &clock, |facts| facts.normal().source);
        let ago = say(&market, &clock, |facts| facts.last_listed(gone));
        (source.replace("Past days: Undermine. ", ""), ago)
    };
    let scanned = Clock::stopped(NOW).date(SCANNED);
    let now = |date: &str, ago| (format!("{date}: ForeverTrading"), Some(ago));
    assert_eq!(ages(NOW), now("Today", 2));
    // The app opens again the next morning
    assert_eq!(ages(NOW + DAY), now(&scanned, 3));
    // The computer's clock is behind
    assert_eq!(ages(NOW - 5 * DAY), now(&scanned, 0));
}

#[test]
fn two_days_can_have_the_same_date() {
    // A day ends at midnight UTC. That's in the afternoon in California, and in the morning in Sydney.
    let test = "window::tests::details::two_days_can_have_the_same_date";
    let Some(zone) = test_zone::each(test, &["PST8", "AED-11"]) else {
        return;
    };
    let end = if zone == "PST8" { "16:00" } else { "11:00" };

    // Every other day was only scanned right after it started, and the ones before those until right before they ended
    let time = |ago| (TODAY - ago) * DAY + if ago % 2 == 0 { HOUR } else { 23 * HOUR };
    let clock = Clock::stopped(time(0) + 60);
    let market_of = |days| {
        dashboard_of(days, |id, ago| {
            // Nobody has sold this one since the day ended
            let (is_gone, ago_then) = (id == GONE, if id == GONE { ago + 1 } else { ago });
            let price = price(id, ago_then).filter(|_| !is_gone || ago > 0)?;
            Some(Saved {
                time: time(ago),
                ..scanned(id, ago, price)
            })
        })
    };
    let market = market_of(40);
    let name = |ago| say(&market, &clock, |facts| facts.day_name(TODAY - ago));
    let date = |ago| clock.date(time(ago));
    assert_eq!(name(0), "Today");
    assert_eq!(name(1), format!("Today, until {end}"));
    assert_eq!([name(2), name(4)], [date(2), date(4)]);
    assert_eq!(name(3), format!("{}, until {end}", date(2)));

    // The same goes for the days behind a fair price, and for the price that a change is from
    let steady = |market: &Dashboard, details: fn(&Facts, &Item) -> parts::Details| {
        let lines = say(market, &clock, |facts| details(facts, item(market, STEADY))).lines;
        lines
            .into_iter()
            .map(|(label, _)| label)
            .collect::<Vec<_>>()
    };
    let fair = steady(&market, |facts, item| facts.fair(item));
    assert_eq!(fair[1..4], [name(3), name(2), name(1)]);
    // And for each day on an item's own chart
    let titles = |id, days: [i64; 3]| {
        let item = item(&market, id);
        days.map(|ago| {
            say(&market, &clock, |facts| {
                facts.on_day(item, TODAY - ago).title
            })
        })
    };
    let until = format!("today, until {end}");
    assert_eq!(
        titles(STEADY, [0, 1, 3]),
        [
            "8g 00s today".into(),
            format!("8g 00s {until}"),
            format!("8g 01s on {}, until {end}", date(2))
        ]
    );
    assert_eq!(
        titles(GONE, [0, 1, 2])[..2],
        ["No price today".into(), format!("20g 00s {until}")]
    );
    assert_eq!(
        steady(&market_of(2), |facts, item| facts.change(item)),
        [name(1), name(0)]
    );
    // It was for sale this morning
    let gone = item(&market, GONE);
    assert_eq!(gone.numbers.price_now(), None);
    assert_eq!(
        say(&market, &clock, |facts| facts.last_listed(gone)),
        Some(0)
    );

    // This one was only found right after its first day had started, when it was another date here than at that day's
    // last scan
    let first = |ago: i64| {
        let market = dashboard_of(40, |id, other| {
            let price = price(id, other).filter(|_| id != NEW || other <= ago)?;
            let early = (TODAY - other) * DAY + HOUR;
            let time = if id == NEW { early } else { early + 22 * HOUR };
            Some(Saved {
                time,
                ..scanned(id, other, price)
            })
        });
        let mut screen = Screen::new(view_of(market));
        screen.window.clock = Clock::stopped(time(0) + DAY);
        screen.open_page(NEW);
        let words = format!("Prices start on {}", clock.date((TODAY - ago) * DAY + HOUR));
        assert!(screen.has(&words), "{words}");
    };
    first(1);
    first(2);

    let mut screen = Screen::new(view_of(market.clone()));
    screen.window.clock = Clock::stopped(time(0) + 60);
    screen.open_page(GONE);
    assert!(screen.has("Last price: 20g 00s. Today. "));
    assert!(screen.has("Last listed: Today. ForeverTrading. "));
    // The first of two days can also have today's date
    screen.open(view_of(market_of(2)));
    screen.open_page(STEADY);
    assert!(screen.has("2-day change: 0%. From 8g 00s today. "));
    screen.open(view_of(market.clone()));
    // Under the chart, a date is only written once
    screen.press(Key::Num1);
    let short = |ago| (clock.short_date(time(ago)), ago);
    let expected = [short(6), short(4), short(2), ("Today".into(), 0)];
    assert_eq!(screen.days(7), expected);
}

#[test]
fn a_price_without_a_time_only_has_its_date() {
    let clock = Clock::stopped(NOW);
    let market = dashboard_of(40, |id, ago| Some(by_day(id, ago, price(id, ago)?)));
    let date = clock.date(TODAY * DAY + DAY / 2);
    // Nobody knows either when the addon's price for a date is from, if no scan is known from then
    let closing = dashboard_of(40, |id, ago| {
        Some(Saved {
            time: (TODAY - ago) * DAY,
            kind: Kind::Closing,
            ..scanned(id, ago, price(id, ago)?)
        })
    });
    for (market, source) in [
        (&market, format!("Undermine on {date}")),
        (
            &closing,
            format!("ForeverTrading on {}", clock.date(TODAY * DAY)),
        ),
    ] {
        let (steady, many) = (item(market, STEADY), item(market, MANY));
        say(market, &clock, |facts| {
            for details in [
                facts.price(steady),
                facts.listed(steady),
                facts.against_usual(steady),
                facts.row(steady),
                facts.flag(many),
            ] {
                assert_eq!(details.source, source, "{}", details.title);
            }
        });
    }
}

#[test]
fn only_the_sources_of_these_days_are_named() {
    let clock = Clock::stopped(NOW);
    // ForeverTrading has the last month, but for an item that wasn't there for some days before its chart's first one
    let market = dashboard_of(60, |id, ago| {
        let is_there = id != CHEAP || !(28..=33).contains(&ago);
        let saved = if ago < 32 { scanned } else { by_day };
        Some(saved(id, ago, price(id, ago).filter(|_| is_there)?))
    });
    say(&market, &clock, |facts| {
        let steady = item(&market, STEADY);
        for source in [
            facts.normal().source,
            facts.middle().source,
            facts.normal_price(steady).source,
            facts.normal_price(item(&market, CHEAP)).source,
            facts.sources_shown(steady),
        ] {
            assert_eq!(source, "ForeverTrading");
        }
        let both = "Past days: Undermine and ForeverTrading. Today: ForeverTrading";
        assert_eq!(facts.sources_shown(item(&market, CHEAP)), both);
    });
}

#[test]
fn prices_that_are_apart_can_have_two_dates() {
    // They're from one day in UTC. In America, one source can have it from the evening before.
    let clock = Clock::stopped(NOW);
    let market = dashboard(40, price);
    let (now, before) = (
        scanned(STEADY, 0, (80_000, 1)),
        scanned(STEADY, 1, (88_000, 1)),
    );
    let source = |prices: &[Saved]| {
        say(&market, &clock, |facts| {
            facts.apart(prices, "10% apart".into()).source
        })
    };
    assert_eq!(source(&[now, now]), "Newest prices, today");
    let both = format!("Newest prices, {} and today", clock.date(before.time));
    assert_eq!(source(&[now, before, now]), both);
}

#[test]
fn a_price_and_a_look_can_be_from_different_times() {
    let clock = Clock::stopped(NOW);
    let mut market = dashboard(40, price);
    for item in &mut market.items {
        // Undermine looked a minute ago, and its price was too low to believe
        if let Some(now) = &mut item.now {
            (now.source, now.time) = (Source::Undermine, NOW - 60);
            now.state = storage::State::Doubted { since: NOW - 60 };
        }
    }
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let look = format!("Undermine at {}, 1 minute ago", clock.time(NOW - 60));
    let many = item(&market, MANY);
    say(&market, &clock, |facts| {
        assert_eq!(facts.price(many).source, scan);
        assert_eq!(facts.against_fair(many).source, scan);
        assert_eq!(facts.listed(many).source, look);
        assert_eq!(facts.flag(many).source, look);
    });
}

#[test]
fn with_few_days_it_says_how_many_they_are() {
    let clock = Clock::stopped(NOW);
    let market = dashboard(10, price);
    say(&market, &clock, |facts| {
        let normal = value(&facts.middle(), "Normal price");
        assert_eq!(normal.as_deref(), Some("Middle of 10 days"));
        // The market's first day is the one to compare with
        let change = facts.change(item(&market, CHEAP));
        assert_eq!(change.title, "−29% in 10 days");
        let start = clock.date((TODAY - 9) * DAY + DAY / 2);
        assert_eq!(value(&change, &start).as_deref(), Some("7g 00s"));
    });
    // On the first day, there was nothing to work out a fair price from
    let market = dashboard(7, price);
    let details = say(&market, &clock, |facts| facts.fair(item(&market, CHEAP)));
    assert_eq!(value(&details, "5 days ago").as_deref(), Some("7g 00s"));
}

#[test]
fn a_month_is_only_the_last_30_days() {
    let clock = Clock::stopped(NOW);
    let market = dashboard(40, price);
    say(&market, &clock, |facts| {
        // It got a little cheaper each day, and that also before
        let details = facts.against_normal(item(&market, STEADY));
        assert_eq!(value(&details, "30-day low").as_deref(), Some("8g 00s"));
        assert_eq!(value(&details, "30-day high").as_deref(), Some("8g 11s"));
        // From two sources
        let change = facts.change(item(&market, STEADY));
        assert_eq!(change.source, "Then: Undermine. Now: ForeverTrading");
    });
    let market = only_scans(40);
    let change = say(&market, &clock, |facts| facts.change(item(&market, STEADY)));
    assert_eq!(change.source, "ForeverTrading");
}

#[test]
fn an_item_without_a_price_on_a_day_still_has_its_last_one() {
    let clock = Clock::stopped(NOW);
    let market = dashboard(40, price);
    let last = clock.date((TODAY - 2) * DAY + DAY / 2);
    say(&market, &clock, |facts| {
        let gone = item(&market, GONE);
        let today = facts.day(TODAY, Some(gone));
        assert_eq!(value(&today, "Its price"), None);
        assert_eq!(value(&today, "Last price").as_deref(), Some("20g 00s"));
        assert_eq!(today.source, format!("Undermine on {last}"));
        // On the day itself, the title already has the date
        let then = facts.day(TODAY - 2, Some(gone));
        assert_eq!(value(&then, "Its price").as_deref(), Some("20g 00s"));
        assert_eq!(
            (then.title, then.source),
            (last.clone(), "Undermine".into())
        );

        let row = facts.row(gone);
        assert_eq!(value(&row, "Last price").as_deref(), Some("20g 00s"));
        assert_eq!(value(&row, "Price now"), None);
    });
}

#[test]
fn a_screen_reader_hears_all_of_it() {
    let clock = Clock::stopped(NOW);
    let screen = Screen::new(view(40));
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let expected = format!(
        "Many Buttons. Many listed. Listed: 520. Usually listed: 100. Compared to usual: 5.2×. Threshold: 3×. {scan}"
    );
    assert_eq!(screen.thing("Many Buttons. Many listed").name, expected);
}

#[test]
fn an_item_can_be_there_without_ever_having_a_price() {
    let clock = Clock::stopped(NOW);
    let look = format!("ForeverTrading {}, 1 hour ago", clock.when(LOOKED));
    let words = |details: parts::Details| details.words();
    // Nobody sells it
    let market = never_sold(dashboard(40, price), GONE);
    say(&market, &clock, |facts| {
        let gone = item(&market, GONE);
        assert_eq!(facts.last_listed(gone), None);
        let flag = format!("None listed. Listed: 0. {look}");
        for details in [
            facts.flag(gone),
            facts.price(gone),
            facts.fair(gone),
            facts.against_fair(gone),
            facts.against_normal(gone),
            facts.change(gone),
        ] {
            assert_eq!(words(details), flag);
        }
        let listed = format!("0 listed. Many listed at: 3×. {look}");
        assert_eq!(words(facts.listed(gone)), listed);
        let row = format!("Gone Fishing Rod. Signal: None listed. Listed: 0. {look}");
        assert_eq!(words(facts.row(gone)), row);
    });
    // Its first price is doubted
    let market = never_sold(dashboard(40, price), DOUBTED);
    say(&market, &clock, |facts| {
        let doubted = item(&market, DOUBTED);
        let since = format!("Today, {}", clock.time(SCANNED - 3 * 60));
        let flag =
            format!("Doubted. Low price first seen: {since}. Settled by: The next price. {look}");
        assert_eq!(words(facts.flag(doubted)), flag);
        assert_eq!(words(facts.price(doubted)), flag);
        let row = format!(
            "Doubtful Gem. Signal: Doubted. Doubted low price: {since}. Listed: 100. {look}"
        );
        assert_eq!(words(facts.row(doubted)), row);
    });
}

#[test]
fn a_doubted_price_shows_before_there_are_flags() {
    let clock = Clock::stopped(NOW);
    let since = |now| {
        let clock = Clock::stopped(now);
        let market = dashboard(3, price);
        say(&market, &clock, |facts| {
            let doubted = item(&market, DOUBTED);
            assert_eq!(value(&facts.price(doubted), "Doubted low price"), {
                value(&facts.row(doubted), "Doubted low price")
            });
            assert_eq!(
                value(&facts.price(item(&market, STEADY)), "Doubted low price"),
                None
            );
            value(&facts.price(doubted), "Doubted low price").unwrap()
        })
    };
    let (first, day) = (SCANNED - 3 * 60, clock.date(SCANNED));
    assert_eq!(since(NOW), format!("Today, {}", clock.time(first)));
    assert_eq!(
        since(NOW + 2 * DAY),
        format!("{day}, {}", clock.time(first))
    );
}

#[test]
fn a_change_of_the_market_is_rounded_like_one_of_an_item() {
    for normal in 1..=400 {
        for price in 1..=800 {
            let change = f64::from(price) / f64::from(normal) - 1.0;
            let expected = signals::percent(price.into(), normal.into());
            assert_eq!(percent(change), expected, "{price}, {normal}");
        }
    }
    // Halfway between two items
    for (change, expected) in [
        (0.285, 29),
        (0.2849, 28),
        (-0.285, -29),
        (0.005, 1),
        (0.0, 0),
    ] {
        assert_eq!(percent(change), expected, "{change}");
    }
}

#[test]
fn a_day_without_prices_says_which_day_they_are_from() {
    let clock = Clock::stopped(NOW);
    // The last scan before the break found only some of them
    let market = dashboard_of(40, |id, ago| {
        let is_there = !(5..=8).contains(&ago) && (ago != 9 || id < DOUBTED);
        is_there.then_some(scanned(id, ago, price(id, ago)?))
    });
    let from = |ago| say(&market, &clock, |facts| facts.day(TODAY - ago, None).source);
    let last = clock.date((TODAY - 9) * DAY + DAY / 2);
    assert_eq!(from(4), "ForeverTrading");
    for ago in 5..=8 {
        assert_eq!(from(ago), format!("ForeverTrading on {last}"));
    }
    assert_eq!(from(9), "ForeverTrading");
}

#[test]
fn an_item_that_is_back_says_since_when() {
    let clock = Clock::stopped(NOW);
    let date = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    // One item was gone for 8 days, and one for longer than the chart goes back
    let market = dashboard_of(40, |id, ago| {
        let is_there = match id {
            STEADY => !(1..=8).contains(&ago),
            CHEAP => !(1..=38).contains(&ago),
            _ => true,
        };
        is_there.then_some(scanned(id, ago, price(id, ago)?))
    });
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let words = |details: parts::Details| details.words();
    say(&market, &clock, |facts| {
        let steady = item(&market, STEADY);
        assert_eq!((steady.numbers.fair, steady.flags.len()), (None, 0));
        let why = format!(
            "Price before this one: {}. Fair price uses: The 7 days before",
            date(9)
        );
        let no_fair = format!("No fair price. {why}. {scan}");
        assert_eq!(words(facts.fair(steady)), no_fair);
        assert_eq!(words(facts.against_fair(steady)), no_fair);
        assert_eq!(
            words(facts.flag(steady)),
            format!("No signal. {why}. {scan}")
        );
        let row = words(facts.row(steady));
        assert!(
            row.contains(&format!("Price now: 8g 00s. {why}. 30-day change: ")),
            "{row}"
        );
        // The first day of the view had a price
        assert!(facts.change(steady).title.ends_with(" in 30 days"));

        let cheap = item(&market, CHEAP);
        let few = "1 of 7 days. Days of prices: 1. Signals need: 7";
        assert_eq!(words(facts.change(cheap)), format!("{few}. {scan}"));
        let row = words(facts.row(cheap));
        let why = format!(
            "Price before this one: {}. Fair price uses: The 7 days before",
            date(39)
        );
        assert!(
            row.contains(&format!("{why}. First price in 30 days: Today. ")),
            "{row}"
        );
    });
}

#[test]
fn a_blank_change_says_when_the_prices_start() {
    let clock = Clock::stopped(NOW);
    // This one has been there for 10 days, so there's nothing to compare with
    let market = dashboard(40, |id, ago| {
        price(id, ago).filter(|_| id != CHEAP || ago < 10)
    });
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let start = format!(
        "First price in 30 days: {}",
        clock.date((TODAY - 9) * DAY + DAY / 2)
    );
    say(&market, &clock, |facts| {
        let cheap = item(&market, CHEAP);
        let change = facts.change(cheap).words();
        assert_eq!(change, format!("No 30-day change. {start}. {scan}"));
        assert!(
            facts
                .row(cheap)
                .words()
                .contains(&format!("{start}. Listed: "))
        );
        // The others have a change, or a flag that says why not
        for id in [STEADY, GONE] {
            assert!(!facts.row(item(&market, id)).words().contains("First price"));
        }
        assert!(
            facts
                .change(item(&market, NEW))
                .words()
                .starts_with("3 of 7 days. ")
        );
    });
    // This one's only price is from the first of those days
    let market = dashboard(40, |id, ago| {
        price(id, ago).filter(|_| id != CHEAP || ago == 29)
    });
    let row = say(&market, &clock, |facts| {
        facts.row(item(&market, CHEAP)).words()
    });
    let start = clock.date((TODAY - 29) * DAY + DAY / 2);
    assert!(
        row.contains(&format!("First price in 30 days: {start}. ")),
        "{row}"
    );
    // On the first day, that's so for all of them
    let market = dashboard(1, price);
    let row = say(&market, &clock, |facts| {
        facts.row(item(&market, STEADY)).words()
    });
    assert!(!row.contains("First price"), "{row}");
}

#[test]
fn a_week_is_counted_from_the_newest_price() {
    let labels = |now| {
        let clock = Clock::stopped(now);
        let market = dashboard(40, price);
        let mut screen = Screen::new(View::default());
        screen.window.clock = Clock::stopped(now);
        screen.open(view_of(market.clone()));
        say(&market, &clock, |facts| {
            let middle = facts.middle().lines;
            let labels = middle.into_iter().map(|(label, _)| label);
            let mut labels: Vec<_> = labels.skip(1).take(2).collect();
            let fair = facts.fair(item(&market, FALLING)).lines;
            labels.push(fair.last().unwrap().0.clone());
            // The same words are under the chart
            assert!(screen.shows(&labels[0]) && screen.has(&format!("{}: 0%", labels[0])));
            labels
        })
    };
    assert_eq!(labels(NOW), ["7 days ago", "30 days ago", "7 days ago"]);
    let before = ["7 days before", "30 days before", "7 days before"];
    assert_eq!(labels(NOW + DAY), before);
    // With fewer days, it's the first one
    let clock = Clock::stopped(NOW);
    let name = |days| {
        say(&dashboard(days, price), &clock, |facts| {
            facts.week_ago_name()
        })
    };
    assert_eq!(
        [name(4), name(5), name(8)],
        ["7 days ago", "4 days ago", "7 days ago"]
    );
}

#[test]
fn a_fair_price_says_what_each_source_has_of_a_day() {
    let clock = Clock::stopped(NOW);
    let from = |market: &Dashboard| {
        say(market, &clock, |facts| {
            facts.fair(item(market, STEADY)).source
        })
    };
    let (undermine, scans) = (
        "Undermine, busiest hour each day",
        "ForeverTrading, last scan each day",
    );
    assert_eq!(from(&dashboard(40, price)), undermine);
    assert_eq!(from(&only_scans(40)), scans);
    let mixed = dashboard_of(40, |id, ago| {
        let saved = if ago == 2 { scanned } else { by_day };
        Some(saved(id, ago, price(id, ago)?))
    });
    assert_eq!(from(&mixed), format!("{undermine}. {scans}"));
    // For an item that isn't on the watchlist, Undermine only has what the app saw there
    let looks = dashboard_of(40, |id, ago| {
        Some(Saved {
            source: Source::Undermine,
            ..scanned(id, ago, price(id, ago)?)
        })
    });
    assert_eq!(from(&looks), "Undermine, newest hour each day");
    let day = say(&looks, &clock, |facts| {
        facts.on_day(item(&looks, STEADY), TODAY - 1).source
    });
    assert_eq!(day, "Undermine, newest hour that day");
}
