//! The facts behind the numbers in markets of another kind: with one source, with gaps, and with few days

use super::facts::Facts;
use super::*;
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
    // The watched ones aren't in the chart
    assert_eq!(dated(&market, 0), scan(0, CHEAP));
    assert_eq!(dated(&market, 3), scan(3, STEADY));
    // Undermine doesn't say when it was, so it's the middle of the day
    let noon = |ago: i64| (TODAY - ago) * DAY + DAY / 2;
    let both = dashboard(40, price);
    assert_eq!(dated(&both, 0), SCANNED);
    assert_eq!(dated(&both, 1), noon(1));
    // On a day without prices, it isn't the last one's
    let with_gap = |id, ago| Some(scanned(id, ago, price(id, ago).filter(|_| ago != 5)?));
    assert_eq!(dated(&dashboard_of(40, with_gap), 5), noon(5));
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

    // Under the chart, a date is only written once
    let mut screen = Screen::new(view_of(market.clone()));
    screen.window.clock = Clock::stopped(time(0) + 60);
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
    let details = say(&market, &clock, |facts| facts.price(item(&market, STEADY)));
    assert_eq!(details.source, format!("Undermine on {date}"));
}

#[test]
fn a_price_and_a_look_can_be_from_different_times() {
    let clock = Clock::stopped(NOW);
    let mut market = dashboard(40, price);
    for item in &mut market.items {
        // Undermine looked a minute ago, but its price of today isn't there yet
        if let Some(now) = &mut item.now {
            (now.source, now.time) = (Source::Undermine, NOW - 60);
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
