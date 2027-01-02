//! The Settings page: what it says in each state, and what comes of every change there

use super::super::settings::WRONG_FOLDER;
use super::finding::answer_to;
use super::*;

/// The field that puts an item on the watchlist
pub const ADD: &str = "Add an item by name or ID";

/// No flag is on that has a threshold.
pub const NONE: Thresholds = Thresholds {
    trend: off(20),
    many: off(30),
};
/// No item gets these flags.
const FAR: Thresholds = Thresholds {
    trend: Threshold::on(999),
    many: Threshold::on(9990),
};
/// With one of them off
const FAR_TREND: Thresholds = Thresholds {
    many: off(25),
    ..FAR
};
const FAR_MANY: Thresholds = Thresholds {
    trend: off(20),
    ..FAR
};

/// The same view, but the user picked other settings
fn with(mut view: View, change: impl FnOnce(&mut Settings)) -> View {
    let mut settings = view.settings.take().unwrap_or_default();
    change(&mut settings);
    view.settings = Some(settings);
    view
}

/// The same view, with other items on the lists
pub fn with_lists(view: View, watched: &[u32], hidden: &[u32]) -> View {
    let named = |ids: &[u32]| ids.iter().map(|id| (*id, name(*id).into())).collect();
    let mut view = with(view, |settings| {
        (settings.watched, settings.hidden) = (named(watched), named(hidden));
    });
    if let Some(dashboard) = &mut view.dashboard {
        let items = &mut Arc::make_mut(dashboard).items;
        items.retain(|item| !hidden.contains(&item.id));
        for item in items {
            item.is_watched = watched.contains(&item.id);
        }
    }
    view
}

/// The same view, with the flags that go by these thresholds
pub fn flagged_by(view: View, thresholds: Thresholds) -> View {
    let mut view = with(view, |settings| settings.thresholds = thresholds);
    let dashboard = Arc::make_mut(view.dashboard.as_mut().unwrap());
    dashboard.thresholds = thresholds;
    for item in &mut dashboard.items {
        item.flags = item.numbers.flags(&thresholds);
    }
    view
}

const fn off(number: i64) -> Threshold {
    Threshold {
        number,
        is_on: false,
    }
}

/// The same view, with what the field for the watchlist found
fn adding(view: View, text: &str, items: &[u32]) -> View {
    let mut view = answer_to(view, text, items);
    view.found.as_mut().unwrap().by = Finder::Watchlist;
    view
}

/// Settings without any prices
pub fn empty(game: Game) -> View {
    let status = Status {
        game,
        ..Status::default()
    };
    View {
        status,
        settings: Some(Settings::default()),
        ..View::default()
    }
}

/// The same view, but the newest price is older
pub fn from_days_ago(mut view: View, days: i64) -> View {
    Arc::make_mut(view.dashboard.as_mut().unwrap()).newest = NOW - days * DAY;
    view
}

/// The user left out the only source.
pub fn without_source(view: View) -> View {
    with(view, |settings| {
        settings.left_out = vec![Source::ForeverTrading];
    })
}

/// What the page can show
pub fn pages() -> Vec<Case> {
    let case = |view, words| Case {
        view,
        tab: Tab::Settings,
        words,
        ..Case::default()
    };
    let many: Vec<_> = [WATCHED, UNSEEN, STEADY, FALLING, RISING, MANY, GONE].into();
    let other = [DOUBTED, NEW, CHEAP];
    let long = |view| {
        with(view, |settings| {
            for (_, name) in settings.watched.iter_mut().chain(&mut settings.hidden) {
                *name += " With a Name That Is Too Long for Every Place, Even in a Large Window";
            }
        })
    };
    let mut far = view(40);
    far.status.game = Game::Found {
        folder: "G:/Games/Warcraft and everything else that is a game/World of Warcraft/_forever_"
            .into(),
        is_picked: true,
    };
    let mut yesterday = view(40);
    yesterday.status.updates[0].time -= DAY;
    let mut unread = view(40);
    unread.status.updates.clear();
    let mut uninstalled = unread.clone();
    uninstalled.status.installed.clear();
    vec![
        case(
            view(40),
            &[
                "Settings",
                "Changes are saved as you make them.",
                "Watchlist",
                "Stop watching Steady Table",
                "Steady Table. Item 7. Price now: 8g 00s",
                "Unseen Dagger. Item 10. No price yet",
                ADD,
                "Hidden from the dashboard",
                "Nothing is hidden.",
                "Where prices come from",
                "ForeverTrading. The price right now. 7,412 prices, read at ",
                "Game folder, found automatically",
                "_forever_",
                "Change the game’s folder",
                "Signals",
                "Falling and Rising",
                "Falling and Rising: percent the fair price moved in 7 days",
                "Many listed: times the usual number",
                "2 now. Falling Leaf: −50%. Rising Bread: +50%",
                "2 now. Many Buttons: 5.2×. Falling Leaf: 4.0×",
                "!Nothing yet",
                "!No source is on",
                "!World of Warcraft: Forever isn’t",
                "!Off",
            ],
        ),
        case(
            with_lists(view(40), &[], &[RISING, GONE, UNSEEN]),
            &[
                "Nothing yet. Star an item, or add one here.",
                "Show Rising Bread on the dashboard again",
                "Show Gone Fishing Rod on the dashboard again",
                "!Nothing is hidden.",
            ],
        ),
        // More than there's room for
        case(with_lists(view(40), &many, &other), &["Signals"]),
        case(
            long(with_lists(view(40), &[FALLING, UNSEEN], &[RISING])),
            &["Stop watching Falling Leaf With a Name"],
        ),
        // Without prices, there's nothing to open
        case(
            empty(found()),
            &[
                "Nothing yet. Star an item, or add one here.",
                "ForeverTrading. The price right now. Not installed",
                "!2 now",
                "!0 now",
            ],
        ),
        case(
            with_lists(empty(Game::Missing), &[STEADY], &[RISING]),
            &[
                "ForeverTrading. The price right now. Needs the game’s folder",
                "Not found",
                "Choose the game’s folder",
                "No game folder yet",
            ],
        ),
        // It's still looking
        case(
            empty(Game::Unknown),
            &[
                "ForeverTrading. The price right now. No prices yet",
                "Game folder",
                "!Not found",
            ],
        ),
        case(
            unread,
            &["ForeverTrading. The price right now. No prices yet"],
        ),
        case(
            uninstalled,
            &["ForeverTrading. The price right now. Not installed"],
        ),
        case(
            yesterday,
            &["ForeverTrading. The price right now. 7,412 prices, read on "],
        ),
        Case {
            answer: Some(Answer::WrongFolder),
            ..case(far, &["Game folder, picked by you", WRONG_FOLDER])
        },
        Case {
            tab: Tab::Dashboard,
            answer: Some(Answer::WrongFolder),
            ..case(empty(Game::Missing), &["Choose the folder", WRONG_FOLDER])
        },
        case(
            without_source(view(40)),
            &[
                "ForeverTrading. The price right now. Left out",
                "No source is on, so prices won’t update.",
                "ForeverTrading is left out",
            ],
        ),
        // Leaving it out has something to do with why there are no prices
        Case {
            tab: Tab::Dashboard,
            ..case(
                without_source(empty(found())),
                &[
                    "Tick ForeverTrading in Settings.",
                    "Open Settings",
                    "!Get ForeverTrading",
                ],
            )
        },
        Case {
            tab: Tab::Dashboard,
            ..case(
                from_days_ago(without_source(view(40)), 3),
                &[
                    "These prices are 3 days old. ForeverTrading is left out, so there are no new ones. Tick it in Settings.",
                    "Not now",
                    "Open Settings",
                ],
            )
        },
        case(
            flagged_by(view(40), FAR_TREND),
            &["Off", "Reset", "0 now", "!2 now"],
        ),
        case(
            flagged_by(view(40), FAR_MANY),
            &["Off", "Reset", "0 now", "!2 now"],
        ),
        // What other pages show of them
        Case {
            tab: Tab::Dashboard,
            ..case(
                flagged_by(view(40), NONE),
                &[
                    "1 of 10 items",
                    "Gone Fishing Rod. None listed. ",
                    "!Falling Leaf. Falling",
                ],
            )
        },
        Case {
            tab: Tab::Dashboard,
            ..case(
                flagged_by(view(3), NONE),
                &["Falling, Rising: Off", "Many listed: Off"],
            )
        },
        Case {
            page: Some(FALLING),
            ..case(
                flagged_by(view(40), NONE),
                &["Fair price, 7 days: −50%", "!Signal"],
            )
        },
        // The longest ones that the user can type
        Case {
            page: Some(FALLING),
            ..case(
                flagged_by(view(40), FAR),
                &["Listed vs usual: 4.0×", "!Signal"],
            )
        },
        Case {
            tab: Tab::Dashboard,
            ..case(flagged_by(view(40), FAR), &["1 of 10 items"])
        },
        case(
            view(6),
            &["From day 7", "!From day 2", "!0 now", "!1 now", "!2 now"],
        ),
        case(view(7), &["2 now. ", "!From day 7"]),
        // The field that puts an item on the watchlist
        Case {
            typed: "o",
            ..case(
                adding(view(40), "o", &[WATCHED, GONE, UNSEEN]),
                &[
                    "Watched Pot. Item 9. Price now: 8s 40c. Already on your watchlist",
                    "Gone Fishing Rod. Item 4. Last price: 20g 00s",
                    "Watched Pot. Item 9. Price now: 8s 40c. Already on your watchlist. 1 of 3",
                    "!Enter opens it",
                ],
            )
        },
        Case {
            typed: "glove",
            ..case(
                adding(view(40), "glove", &[]),
                &["No item called “glove”. Check the spelling, or use its ID."],
            )
        },
        // This one is near the bottom of the window, so its menu is above it
        Case {
            typed: "a",
            ..case(
                adding(
                    with_lists(view(40), &(FALLING..=UNSEEN).collect::<Vec<_>>(), &[]),
                    "a",
                    &[1, 2, 3, 4, 5, 6, 7, 8],
                ),
                &["Falling Leaf. Item 1. Price now: 50g 00s. "],
            )
        },
        Case {
            typed: "o",
            ..case(adding(empty(found()), "o", &[]), &["No item called “o”. "])
        },
        // It's still looking
        Case {
            typed: "o",
            ..case(view(40), &[ADD, "!No item"])
        },
        // If the saved data can't be opened, nothing here can be changed
        case(
            View {
                problem: Some(damaged()),
                status: Status {
                    game: found(),
                    ..Status::default()
                },
                ..View::default()
            },
            &["Can’t open your saved data. ", "!Watchlist", "!No prices"],
        ),
        // An item that was opened from here
        Case {
            page: Some(WATCHED),
            ..case(
                with_lists(view(40), &[WATCHED], &[]),
                &[
                    "Back to Settings",
                    "Price levels",
                    "!Where prices come from",
                ],
            )
        },
    ]
}

const TREND: &str = "Falling and Rising: percent the fair price moved in 7 days";
const MANY_LISTED: &str = "Many listed: times the usual number";
pub const SOURCE: &str = "ForeverTrading. The price right now. ";

fn set(thresholds: Thresholds) -> Ask {
    Ask::Order(Order::SetThresholds(thresholds))
}

fn watch(item: u32) -> Ask {
    Ask::Order(Order::Watch(item))
}

fn look_for(text: &str) -> Ask {
    Ask::Order(Order::Find(Finder::Watchlist, text.into()))
}

/// The Settings page with this to show
fn settings_page(view: View) -> Screen {
    let mut screen = Screen::new(view);
    screen.go_to(Tab::Settings);
    screen
}

impl Screen {
    /// The same as a new one, but faster
    fn open_settings(&mut self, view: View) {
        self.open(view);
        self.go_to(Tab::Settings);
    }

    /// The items on the page that have a star, from top to bottom, and if it's full
    fn starred(&self) -> Vec<(String, bool)> {
        let things = self.things().into_iter();
        let stars = things.filter_map(|thing| {
            let watched = thing.name.strip_prefix("Stop watching ");
            let name = watched.or_else(|| thing.name.strip_prefix("Watch "))?;
            let top = thing.rect.top() as i32;
            Some((top, name.to_owned(), watched.is_some()))
        });
        let mut stars: Vec<_> = stars.collect();
        stars.sort_unstable();
        stars
            .into_iter()
            .map(|(_, name, is_watched)| (name, is_watched))
            .collect()
    }

    /// What the bar at the top says is open
    pub fn open_tab(&self) -> String {
        let mut things = self.things();
        things.retain(|thing| thing.is_current);
        assert_eq!(things.len(), 1);
        assert_eq!(things[0].role, Role::Link);
        things.remove(0).name
    }

    pub fn focus_name(&self) -> String {
        self.focus().map(|focus| focus.name).unwrap_or_default()
    }

    /// What's asked for since the last time
    pub fn new_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

#[test]
fn each_change_counts_at_once() {
    let lists = || with_lists(view(40), &[WATCHED, STEADY], &[RISING, GONE]);
    let start = Thresholds::default();
    let other = Thresholds {
        trend: off(35),
        many: Threshold::on(45),
    };
    let trend = |is_on| Threshold {
        is_on,
        ..other.trend
    };
    let leave_out = |is_left_out| Order::LeaveOut(Source::ForeverTrading, is_left_out);
    let show_again = "Show Gone Fishing Rod on the dashboard again";
    let mut screen = Screen::new(View::default());
    for (view, button, order) in [
        (
            lists(),
            "Stop watching Watched Pot",
            Order::StopWatching(WATCHED),
        ),
        (lists(), show_again, Order::Unhide(GONE)),
        (lists(), SOURCE, leave_out(true)),
        (without_source(view(40)), SOURCE, leave_out(false)),
        // A flag that's off keeps its number
        (
            flagged_by(view(40), other),
            "Falling and Rising",
            Order::SetThresholds(Thresholds {
                trend: trend(true),
                ..other
            }),
        ),
        (
            flagged_by(view(40), other),
            "Many listed",
            Order::SetThresholds(Thresholds {
                many: off(45),
                ..other
            }),
        ),
        (
            flagged_by(view(40), other),
            "Reset",
            Order::SetThresholds(start),
        ),
    ] {
        screen.open_settings(view);
        screen.click_on(button);
        assert_eq!(screen.asks, [Ask::Order(order)], "{button}");
    }
    screen.open_settings(view(40));
    screen.click_on("Change the game’s folder");
    assert_eq!(screen.asks, [Ask::ChooseFolder]);
    // There's nothing to reset
    let reset = screen.thing("Reset");
    assert!(!reset.is_button && !reset.is_reachable);
    screen.asks.clear();
    screen.click_on("Reset");
    assert_eq!(screen.asks, []);
}

#[test]
fn an_item_stays_on_the_page_without_its_star() {
    let named = |is_watched: bool| {
        let all = [(STEADY, true), (WATCHED, is_watched), (UNSEEN, true)];
        all.map(|(item, is_watched)| (name(item).to_owned(), is_watched))
    };
    let without_it = || {
        with(without(WATCHED, false), |settings| {
            settings.watched.retain(|(item, _)| *item != WATCHED);
        })
    };
    let price = |screen: &Screen| {
        let texts = screen.texts().into_iter();
        let mut prices = texts.filter(|(text, _)| text == "8s 40c");
        prices.next().map(|(_, place)| place)
    };
    // If its star is full, and the color of its name
    let looks = |screen: &Screen, star: &str| {
        let star = screen.has_full_star(screen.thing(star).rect);
        let link = screen.thing("Watched Pot. Item 9").rect;
        (star, screen.color(link, "Watched Pot"))
    };
    let mut screen = settings_page(view(40));
    assert_eq!(screen.starred(), named(true));
    let on = (true, look::TEXT_STRONG);
    assert_eq!(looks(&screen, "Stop watching Watched Pot"), on);
    let place = price(&screen).unwrap();
    assert_eq!(screen.color(place, "8s 40c"), look::GOLD_VALUE);
    screen.point(place.center());
    let details = screen.details();
    assert!(details.contains("ForeverTrading at "));

    screen.click_on("Stop watching Watched Pot");
    // The dashboard doesn't have it any more either, but what it costs is still there
    screen.set(without_it());
    assert_eq!(screen.starred(), named(false));
    let off = (false, look::TEXT_MUTED);
    assert_eq!(looks(&screen, "Watch Watched Pot"), off);
    // Its line says what a press does
    let star = screen.thing("Watch Watched Pot").rect;
    assert_eq!(screen.star_line(star), Some(look::GOLD_VALUE));
    screen.point(pos2(5.0, 400.0));
    assert_eq!(screen.star_line(star), Some(look::OUTLINE));
    assert_eq!(price(&screen), Some(place));
    assert_eq!(screen.color(place, "8s 40c"), look::TEXT_MUTED);
    screen.point(place.center());
    assert_eq!(screen.details(), details);
    // Also after something else is new
    screen.set(without_it());
    assert_eq!(price(&screen), Some(place));

    // The same place takes it back
    screen.asks.clear();
    screen.click_on("Watch Watched Pot");
    assert_eq!(screen.asks, [watch(WATCHED)]);
    screen.set(view(40));
    assert_eq!(screen.starred(), named(true));

    // In another market it would cost something else
    let mut other = without_it();
    Arc::make_mut(other.dashboard.as_mut().unwrap()).market = market("us-pvp-horde");
    screen.set(other);
    assert_eq!(screen.starred(), named(false));
    assert_eq!(price(&screen), None);

    // It's gone once the user has been somewhere else
    screen.go_to(Tab::Privacy);
    screen.go_to(Tab::Settings);
    assert_eq!(
        screen.starred(),
        [&named(true)[..1], &named(true)[2..]].concat()
    );
}

/// An item's page is over the one that it was opened from, and that one goes on where it was.
#[test]
fn coming_back_from_an_item_is_not_leaving_the_page() {
    let mut screen = settings_page(view(40));
    screen.click_on("Stop watching Watched Pot");
    let without_it = with(without(WATCHED, false), |settings| {
        settings.watched.retain(|(item, _)| *item != WATCHED);
    });
    screen.set(from_days_ago(without_source(without_it), 3));
    let starred = screen.starred();
    assert_eq!(starred.len(), 3);
    // The last one is in the notice about the old prices
    for back in ["", "Back to Settings", "Open Settings"] {
        screen.then_click_on("Steady Table. Item 7");
        assert!(screen.has("Price levels"));
        if back.is_empty() {
            screen.press(Key::Escape);
        } else {
            screen.click_on(back);
        }
        assert!(screen.has("Changes are saved as you make them."));
        assert_eq!(screen.starred(), starred, "{back}");
    }
}

/// A scan can know what an item is called that the user added by its ID.
#[test]
fn an_item_on_the_page_gets_its_name() {
    let named = |name: &str| {
        with(view(40), |settings| {
            settings.watched = vec![(77, name.into())];
        })
    };
    let mut screen = settings_page(named("Item 77"));
    assert!(screen.has("Stop watching Item 77"));
    screen.set(named("Copper Bar"));
    assert!(screen.has("Stop watching Copper Bar") && screen.has("Copper Bar"));
    assert!(!screen.has("Item 77"));
}

#[test]
fn what_an_item_costs_is_at_the_end_of_its_row() {
    let screen = settings_page(with_lists(view(40), &[STEADY, GONE, UNSEEN], &[]));
    let [left, _, width, _] = screen.panels()[0];
    for (item, price) in [
        (STEADY, vec!["8g 00s"]),
        (GONE, vec!["None listed"]),
        (UNSEEN, vec![]),
    ] {
        let name = screen.thing(&format!("{}. Item {item}. ", name(item))).rect;
        let mut texts = screen.texts();
        texts.retain(|(_, text)| {
            let is_right = text.left() > name.right() && text.right() < left + width;
            is_right && name.y_range().contains(text.center().y)
        });
        let texts: Vec<_> = texts.iter().map(|(text, _)| &**text).collect();
        assert_eq!(texts, price, "{item}");
    }
}

#[test]
fn a_name_has_a_line_under_it_while_the_pointer_is_there() {
    let long = format!("Watched Pot {}", "With a Name That Is Long ".repeat(4));
    let mut named = with_lists(view(40), &[WATCHED, CHEAP], &[]);
    named.settings.as_mut().unwrap().watched[0].1 = long.clone();
    let mut screen = settings_page(named);
    for (link, name) in [
        ("Cheap Trick. Item ", "Cheap Trick"),
        ("Watched Pot. Item 9", &*long),
    ] {
        let link = screen.thing(link).rect;
        let lines = |screen: &Screen| {
            let mut lines = screen.filled(look::TEXT_STRONG);
            lines.retain(|line| line.height() == 1.0 && link.y_range().contains(line.top()));
            lines
        };
        assert_eq!(lines(&screen), []);
        screen.point(link.left_center() + vec2(5.0, 0.0));
        let [line] = lines(&screen)[..] else {
            panic!("{name}: {:?}", lines(&screen));
        };
        let mut texts = screen.texts().into_iter();
        let is_it = |(text, place): &Text| text == name && link.contains(place.center());
        let (_, text) = texts.find(is_it).unwrap();
        assert!((line.left() - text.left()).abs() < 1.5);
        // A name that's cut off can end a letter before its place does
        let most = if name == long { 12.0 } else { 1.5 };
        let more = line.right() - text.right();
        assert!((-1.0..most).contains(&more), "{name}: {more}");
        assert!(line.right() <= link.right());
    }
}

#[test]
fn an_item_on_the_page_opens_its_own_page() {
    let lists = || with_lists(view(40), &[WATCHED], &[RISING]);
    let mut screen = Screen::new(View::default());
    // Nobody knows the price of a hidden one until it's open
    for (item, words) in [
        (WATCHED, "Watched Pot. Item 9. Price now: 8s 40c"),
        (RISING, "Rising Bread"),
    ] {
        for is_by_keyboard in [true, false] {
            screen.open_settings(lists());
            if is_by_keyboard {
                let link = screen.tab_to(words);
                assert_eq!((&*link.name, link.role), (words, Role::Link));
                screen.press(Key::Enter);
            } else {
                screen.click_on(words);
            }
            assert_eq!(screen.asks, [Ask::Order(Order::Open(item))]);
            let mut items = view(40).dashboard.unwrap().items.clone().into_iter();
            screen.set(View {
                opened: items.find(|opened| opened.id == item),
                ..lists()
            });
            assert!(screen.has("Price levels"));
            let focus = if is_by_keyboard {
                "Back to Settings"
            } else {
                ""
            };
            assert_eq!(screen.focus_name(), focus);
            // It goes back to where it was
            screen.press(Key::Escape);
            assert!(screen.has("Changes are saved as you make them."));
            let focus = if is_by_keyboard { name(item) } else { "" };
            assert!(screen.focus_name().starts_with(focus));
            assert_eq!(screen.focus().is_some(), is_by_keyboard);
        }
    }
    // Without prices, there's nothing to open
    screen.open_settings(with_lists(empty(found()), &[WATCHED], &[RISING]));
    for item in [WATCHED, RISING] {
        let thing = screen.thing(name(item));
        assert_eq!((thing.role, thing.is_reachable), (Role::Label, false));
    }
}

/// The user opens an item from the watchlist and hides it there. Its row stays, without the star.
#[test]
fn an_item_can_be_on_both_lists() {
    let mut screen = settings_page(with_lists(view(40), &[WATCHED, CHEAP], &[]));
    screen.tab_to("Watched Pot. ");
    screen.press(Key::Enter);
    screen.click_on("Hide from the dashboard");
    let mut items = view(40).dashboard.unwrap().items.clone().into_iter();
    let mut opened = items.find(|item| item.id == WATCHED).unwrap();
    (opened.is_hidden, opened.is_watched) = (true, false);
    let hidden = View {
        opened: Some(opened),
        ..with_lists(view(40), &[CHEAP], &[WATCHED])
    };
    screen.set(hidden.clone());
    screen.press(Key::Escape);
    // The keyboard is back where it was, and gets to everything after that
    let rows = |screen: &Screen| {
        let mut rows = screen.things();
        rows.retain(|thing| thing.name.starts_with("Watched Pot. "));
        rows.sort_by_key(|row| row.rect.top() as i32);
        rows
    };
    let both = rows(&screen);
    assert_eq!(both.len(), 2);
    assert_eq!(screen.focus().unwrap().id, both[0].id);
    let on = screen.tab_to("Watched Pot. ");
    assert_eq!(on.id, both[1].id);
    screen.tab_to("Change the game’s folder");
    // Each of them opens the item
    for n in [0, 1] {
        screen.asks.clear();
        let place = rows(&screen)[n].rect;
        screen.click(place.center(), PointerButton::Primary);
        assert_eq!(screen.new_asks(), [Ask::Order(Order::Open(WATCHED))]);
        assert!(screen.has("Price levels"));
        screen.press(Key::Escape);
    }
    // Without prices, it's also there twice
    screen.set(with_lists(empty(found()), &[CHEAP], &[WATCHED]));
    let things = screen.things().into_iter();
    assert_eq!(
        things.filter(|thing| thing.name == "Watched Pot").count(),
        2
    );
}

#[test]
fn a_threshold_counts_while_it_is_typed() {
    let start = Thresholds::default();
    let trend = |number| Thresholds {
        trend: Threshold::on(number),
        ..start
    };
    let many = |number| Thresholds {
        many: Threshold::on(number),
        ..start
    };
    let mut screen = Screen::new(View::default());
    // What's typed, what's in the field then, the number that counts, and what's there after the user has left it
    for (field, typed, text, thresholds, after) in [
        (TREND, "35", "35", trend(35), "35"),
        (TREND, "5", "5", trend(5), "5"),
        (TREND, "007", "007", trend(7), "7"),
        (TREND, "999", "999", trend(999), "999"),
        (TREND, "1234", "123", trend(123), "123"),
        // Only what can be in a number
        (TREND, "4%x", "4", trend(4), "4"),
        (TREND, "1.5", "15", trend(15), "15"),
        (TREND, "0", "0", start, "20"),
        (MANY_LISTED, "4", "4", many(40), "4"),
        (MANY_LISTED, "4.5", "4.5", many(45), "4.5"),
        (MANY_LISTED, "4,5", "4.5", many(45), "4.5"),
        (MANY_LISTED, "4.", "4.", many(40), "4"),
        (MANY_LISTED, ".5", ".5", many(5), "0.5"),
        (MANY_LISTED, "1..", "1.", many(10), "1"),
        (MANY_LISTED, "×2", "2", many(20), "2"),
        (MANY_LISTED, "0.0", "0.0", start, "3"),
        (MANY_LISTED, ".", ".", start, "3"),
        (MANY_LISTED, "999", "999", many(9990), "999"),
    ] {
        let what = format!("{field}, {typed:?}");
        for is_slow in [false, true] {
            screen.open_settings(view(40));
            // Typing replaces what was there
            screen.focus_on(field);
            screen.type_in(typed);
            assert_eq!(screen.thing(field).value, text, "{what}");
            assert_eq!(screen.new_asks(), [set(thresholds)], "{what}");
            if !is_slow {
                screen.set(flagged_by(view(40), thresholds));
            }
            assert_eq!(screen.thing(field).value, text, "{what}");
            // The other one stays
            let other = [(TREND, "20"), (MANY_LISTED, "3")];
            let (other, number) = other
                .into_iter()
                .find(|(other, _)| *other != field)
                .unwrap();
            assert_eq!(screen.thing(other).value, number);
            screen.press(Key::Tab);
            assert_eq!(screen.thing(field).value, after, "{what}");
            assert_eq!(screen.new_asks(), [], "{what}");
        }
    }

    // An empty field shows the number that the app starts with
    screen.open_settings(flagged_by(view(40), trend(35)));
    screen.focus_on(TREND);
    screen.press(Key::Delete);
    assert_eq!(screen.new_asks(), [set(start)]);
    assert_eq!(screen.thing(TREND).value, "");
    assert_eq!(
        screen.color(screen.thing(TREND).rect, "20"),
        look::TEXT_MUTED
    );
    // And Esc goes back to the dashboard from there too
    screen.press(Key::Escape);
    assert!(screen.has("Signals") && !screen.has("Changes are saved"));
    assert_eq!(screen.new_asks(), []);
}

#[test]
fn what_was_picked_is_gone_with_the_saved_data() {
    let mut screen = settings_page(view(40));
    screen.focus_on(TREND);
    screen.type_in("45");
    assert_eq!(screen.thing(TREND).value, "45");
    // Everything is deleted before the desk can say that it has the number
    screen.set(View {
        is_deleted: true,
        ..View::default()
    });
    screen.set(view(40));
    screen.go_to(Tab::Settings);
    assert_eq!(screen.thing(TREND).value, "20");
}

#[test]
fn a_click_puts_the_cursor_where_it_is() {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut screen = settings_page(view(40));
    let field = screen.thing(TREND).rect;
    let (left, right) = (field.left_center(), field.right_center());
    let (left, right) = (left + vec2(3.0, 0.0), right - vec2(3.0, 0.0));
    let mut check = |clicks: &dyn Fn(&mut Screen), expected: &str| {
        screen.open_settings(view(40));
        // Otherwise it's the second one of a double click
        (0..30).for_each(|_| screen.draw(vec![]));
        clicks(&mut screen);
        screen.type_in("5");
        assert_eq!(screen.thing(TREND).value, expected);
    };
    // Where it's pressed, where it's let go, and what "20" is after a 5
    for (from, to, expected) in [
        (right, right, "205"),
        (left, left, "520"),
        (right, left, "5"),
        (left, right, "5"),
    ] {
        // However long it's held
        for frames in 0..3 {
            let drag = |screen: &mut Screen| {
                for (at, pressed) in [(from, true), (to, false)] {
                    screen.point(at);
                    screen.draw(vec![button(at, pressed)]);
                    (0..frames).for_each(|_| screen.draw(vec![]));
                }
            };
            check(&drag, expected);
        }
    }
    // A quick one can be over before the window is drawn
    let click = |screen: &mut Screen| {
        screen.point(right);
        screen.draw(vec![button(right, true), button(right, false)]);
    };
    check(&click, "205");
}

#[test]
fn what_cannot_be_in_a_number_changes_nothing() {
    let mut screen = Screen::new(View::default());
    for (field, number) in [(TREND, "20"), (MANY_LISTED, "3")] {
        screen.open_settings(view(40));
        // All of it is selected, and stays
        screen.focus_on(field);
        for letter in ["x", " ", "-"] {
            screen.type_in(letter);
        }
        assert_eq!(screen.thing(field).value, number);
        assert_eq!(screen.new_asks(), []);
        // It doesn't move the place for the next one either
        screen.type_in("45");
        screen.press(Key::ArrowLeft);
        screen.type_in("x");
        screen.type_in("1");
        assert_eq!(screen.thing(field).value, "415");
        // Spaces don't take the room of digits
        for (pasted, text) in [("  25%", "25"), ("± 35 %", "35"), ("dust", "35")] {
            screen.press_with(ctrl(), Key::A);
            screen.draw(vec![Event::Paste(pasted.into())]);
            screen.settle();
            assert_eq!(screen.thing(field).value, text, "{pasted:?}");
        }
    }
    screen.press(Key::End);
    screen.press(Key::Backspace);
    for letter in [".", ".", "5"] {
        screen.type_in(letter);
    }
    assert_eq!(screen.thing(MANY_LISTED).value, "3.5");
    // Every number counts already, so Enter has nothing to do
    screen.press(Key::Enter);
    assert_eq!(screen.focus_name(), MANY_LISTED);
}

#[test]
fn letters_and_digits_go_into_the_field_of_a_threshold() {
    let mut screen = settings_page(view(40));
    screen.click_on(TREND);
    assert!(screen.focus_name() == TREND);
    // These are also keys that change the days on other pages
    let days = screen.window.state.days;
    for (key, text) in [(Key::Num1, "1"), (Key::Num3, "3")] {
        screen.draw(vec![key_event(key), Event::Text(text.into())]);
        screen.settle();
    }
    screen.go_to(Tab::Dashboard);
    assert_eq!(screen.window.state.days, days);
}

pub fn key_event(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_quick_change_keeps_the_one_before() {
    let start = Thresholds::default();
    let one = Thresholds {
        trend: off(20),
        ..start
    };
    let both = Thresholds {
        many: off(30),
        ..one
    };
    let is_on = |screen: &Screen| {
        ["Falling and Rising", "Many listed"].map(|flag| screen.thing(flag).is_on)
    };
    let mut screen = settings_page(view(40));
    screen.click_on("Falling and Rising");
    assert_eq!(is_on(&screen), [false, true]);
    // The desk hasn't heard of the first one yet
    screen.click_on("Many listed");
    assert_eq!(screen.asks, [set(one), set(both)]);
    assert_eq!(is_on(&screen), [false, false]);
    // Nor has it when the user comes back
    screen.go_to(Tab::Dashboard);
    screen.go_to(Tab::Settings);
    assert_eq!(is_on(&screen), [false, false]);
    for (view, expected) in [
        // What it says to the first one is old already
        (flagged_by(view(40), one), [false, false]),
        (flagged_by(view(40), both), [false, false]),
        // From then on, it's up to the desk again
        (view(40), [true, true]),
    ] {
        screen.set(view);
        assert_eq!(is_on(&screen), expected);
    }
}

#[test]
fn a_flag_that_is_off_has_no_number_to_change() {
    let mut screen = settings_page(flagged_by(view(40), NONE));
    for (field, number) in [(TREND, "20"), (MANY_LISTED, "3")] {
        let thing = screen.thing(field);
        assert_eq!((&*thing.value, thing.is_reachable), (number, false));
        assert_eq!(screen.color(thing.rect, number), look::TEXT_MUTED);
        screen.click(thing.rect.center(), PointerButton::Primary);
        screen.type_in("5");
    }
    assert_eq!(screen.asks, []);
    // A screen reader can turn it off while the keyboard is in the field
    screen.open_settings(view(40));
    screen.focus_on(MANY_LISTED);
    screen.assist(Action::Click, screen.thing("Many listed").id, None);
    screen.settle();
    assert!(!screen.thing(MANY_LISTED).is_reachable);
    let focus = screen.focus().unwrap();
    assert_eq!((&*focus.name, focus.role), ("Settings", Role::Link));
}

#[test]
fn an_item_can_be_added_by_its_name() {
    let found = || adding(view(40), "o", &[WATCHED, GONE, UNSEEN]);
    let mut screen = Screen::new(View::default());
    // How many rows down it goes, and the item there. The first and the last one are on the watchlist already.
    for (rows, item) in [(0, None), (1, Some(GONE)), (2, None), (3, None)] {
        screen.open_settings(found());
        screen.focus_on(ADD);
        screen.type_in("o");
        assert_eq!(screen.new_asks(), [look_for("o")]);
        for _ in 0..rows {
            screen.press(Key::ArrowDown);
        }
        screen.press(Key::Enter);
        let mut expected: Vec<_> = item.map(watch).into_iter().collect();
        expected.push(look_for(""));
        assert_eq!(screen.new_asks(), expected, "{rows}");
        // The next one can be typed at once
        assert_eq!(
            (screen.thing(ADD).value, screen.focus_name()),
            ("".into(), ADD.into())
        );
        assert!(!screen.has("Gone Fishing Rod. Item "));
        screen.type_in("r");
        assert_eq!(screen.new_asks(), [look_for("r")]);
    }

    // The pointer does the same, and the field keeps the keyboard
    for (item, asks) in [
        (GONE, vec![watch(GONE), look_for("")]),
        (WATCHED, vec![look_for("")]),
    ] {
        screen.open_settings(with_lists(found(), &[], &[]));
        screen.click_on(ADD);
        screen.type_in("o");
        screen.asks.clear();
        let row = screen.thing(&format!("{}. Item {item}. ", name(item)));
        assert_eq!(row.role, Role::MenuItem);
        // The whole row adds the item, so there's no star
        assert!(!screen.has("Watch "));
        screen.click(row.rect.center(), PointerButton::Primary);
        assert_eq!(screen.new_asks(), asks);
        assert_eq!(screen.focus_name(), ADD);
        // A click beside the menu leaves the field
        screen.type_in("o");
        screen.point(row.rect.center());
        screen.click(pos2(5.0, 400.0), PointerButton::Primary);
        assert!(screen.focus().is_none());
    }

    // Enter waits for the answer to what was typed last
    screen.open_settings(found());
    screen.focus_on(ADD);
    screen.type_in("g");
    screen.press(Key::Enter);
    assert_eq!(screen.new_asks(), [look_for("g")]);
    screen.set(adding(view(40), "g", &[GONE]));
    assert_eq!(screen.new_asks(), [watch(GONE), look_for("")]);
}

#[test]
fn esc_empties_the_field_before_it_leaves_the_page() {
    let mut screen = settings_page(adding(view(40), "o", &[GONE]));
    screen.focus_on(ADD);
    screen.type_in("o");
    assert!(screen.has("Gone Fishing Rod. Item "));
    screen.asks.clear();
    screen.press(Key::Escape);
    assert_eq!(screen.new_asks(), [look_for("")]);
    assert_eq!(
        (screen.thing(ADD).value, screen.focus_name()),
        ("".into(), ADD.into())
    );
    assert!(!screen.has("Gone Fishing Rod. Item "));
    screen.press(Key::Escape);
    assert!(screen.has("Signals") && !screen.has(ADD));
    assert_eq!(screen.asks, []);
}

#[test]
fn each_field_has_its_own_menu() {
    let search = "Find an item by name or ID";
    let mut screen = settings_page(adding(view(40), "o", &[GONE]));
    screen.focus_on(ADD);
    screen.type_in("o");
    assert!(screen.has("Gone Fishing Rod. Item "));
    // The search has something else in it
    screen.press_with(ctrl(), Key::F);
    assert_eq!(
        (screen.focus_name(), screen.thing(ADD).value),
        (search.into(), "o".into())
    );
    assert!(!screen.has("Gone Fishing Rod. Item "));
    screen.type_in("x");
    screen.asks.clear();
    // What was found for one of them isn't for the other, so it's looked for again
    screen.set(answer_to(view(40), "x", &[]));
    assert!(screen.has("No item called “x”. "));
    screen.focus_on(ADD);
    assert!(!screen.has("No item called"));
    assert_eq!(screen.new_asks(), [look_for("o")]);
    screen.set(adding(view(40), "o", &[GONE]));
    assert!(screen.has("Gone Fishing Rod. Item "));
    // While it's there, nothing else is asked
    screen.press(Key::Tab);
    assert!(!screen.has("Gone Fishing Rod. Item "));
    screen.focus_on(ADD);
    assert!(screen.has("Gone Fishing Rod. Item "));
    assert_eq!(screen.new_asks(), []);
}

#[test]
fn nothing_beside_the_fields_menu_explains_itself() {
    let mut screen = settings_page(adding(view(40), "o", &[GONE]));
    let count = screen.thing("2 now").rect.center();
    screen.point(count);
    assert!(screen.details().starts_with("2 now"));
    screen.focus_on(ADD);
    screen.type_in("o");
    let menu = screen.on_top();
    let has = |wanted| menu.iter().any(|text| text == wanted);
    assert!(has("Gone Fishing Rod") && !has("2 now"));
    for moved in [1.0, 2.0] {
        screen.point(count - vec2(moved, 0.0));
        assert_eq!(screen.on_top(), menu);
    }
    // Without the menu, it does again
    screen.press(Key::Escape);
    screen.point(count);
    assert!(screen.details().starts_with("2 now"));
}

#[test]
fn the_menu_of_the_field_is_on_the_side_with_room() {
    let menu = |screen: &Screen| {
        let shapes = screen.shapes().into_iter();
        let mut menus = shapes.filter_map(|(_, shape)| match shape {
            Shape::Rect(menu) if menu.fill == look::TOOLTIP => Some(menu.rect),
            _ => None,
        });
        menus.next()
    };
    let all: Vec<_> = (FALLING..=UNSEEN).collect();
    let rows = |count: usize| count as f32 * 32.0 + 12.0;
    let mut screen = Screen::new(View::default());
    for (size, watched, is_above) in [
        (BIG, &all[..8], false),
        (BIG, &all, true),
        (SMALL, &all[..1], false),
        (SMALL, &all, true),
    ] {
        for found in [8, 2] {
            screen.size = size;
            let lists = with_lists(view(40), watched, &[]);
            screen.open_settings(adding(lists, "a", &all[..found]));
            screen.focus_on(ADD);
            screen.type_in("a");
            let (field, menu) = (screen.thing(ADD).rect, menu(&screen).unwrap());
            assert_eq!(menu.x_range(), field.x_range());
            assert_eq!(menu.height(), rows(found));
            let gap = if is_above {
                field.top() - menu.bottom()
            } else {
                menu.top() - field.bottom()
            };
            assert_eq!(gap, 6.0, "{size:?}, {found}");
            assert!(screen.inside().shrink(8.0).contains_rect(menu));
            // Nothing beside it explains itself, and what's under it does nothing
            screen.asks.clear();
            screen.click(menu.center_top() + vec2(0.0, 4.0), PointerButton::Primary);
            assert_eq!(screen.asks, []);
        }
    }
    // In a very low window there's no room for a whole one on either side, so it's where there's more
    screen.size = vec2(960.0, 550.0);
    let lists = with_lists(view(40), &all[..1], &[]);
    screen.open_settings(adding(lists, "a", &all[..2]));
    screen.focus_on(ADD);
    screen.type_in("a");
    let (field, place) = (screen.thing(ADD).rect, menu(&screen).unwrap());
    let (above, below) = (field.top(), screen.size.y - field.bottom());
    assert!(above < below && below < rows(8), "{above}, {below}");
    assert_eq!(place.top() - field.bottom(), 6.0);

    // Once the field is scrolled out of sight, its menu is gone too
    screen.size = SMALL;
    screen.open_settings(adding(with_lists(view(40), &all, &[]), "a", &all[..2]));
    screen.focus_on(ADD);
    screen.type_in("a");
    assert!(screen.has("Falling Leaf. Item 1. Price now: 50g 00s. Already"));
    screen.point(pos2(700.0, 300.0));
    screen.scroll(1000.0);
    assert!(!screen.has("Falling Leaf. Item 1. Price now: 50g 00s. Already"));
    assert_eq!(menu(&screen), None);
}

#[test]
fn the_keyboard_goes_on_after_an_item_is_shown_again() {
    let button = |item| format!("Show {} on the dashboard again", name(item));
    let hidden = [RISING, GONE, CHEAP];
    let mut screen = Screen::new(View::default());
    for (pressed, key, next) in [
        (RISING, Key::Enter, button(GONE)),
        (GONE, Key::Space, button(CHEAP)),
        (CHEAP, Key::Enter, button(GONE)),
    ] {
        let left: Vec<_> = hidden.into_iter().filter(|item| *item != pressed).collect();
        screen.open_settings(with_lists(view(40), &[], &hidden));
        screen.tab_to(&button(pressed));
        screen.press(key);
        assert_eq!(screen.new_asks(), [Ask::Order(Order::Unhide(pressed))]);
        assert_eq!(screen.focus_name(), next);
        screen.set(with_lists(view(40), &[], &left));
        assert_eq!(screen.focus_name(), next);
        assert!(!screen.has(&button(pressed)));
    }
    // After the last one, it's at the field above
    screen.open_settings(with_lists(view(40), &[], &[RISING]));
    screen.tab_to(&button(RISING));
    screen.press(Key::Space);
    screen.set(with_lists(view(40), &[], &[]));
    assert_eq!(screen.focus_name(), ADD);
    // The pointer doesn't bring the keyboard along
    for pressed in [CHEAP, RISING] {
        screen.open_settings(with_lists(view(40), &[], &hidden));
        screen.click_on(&button(pressed));
        assert!(screen.focus().is_none());
    }
    // The button under the pointer is another item's then, and a double click is about the first one
    let place = screen.thing(&button(RISING)).rect.center();
    screen.asks.clear();
    screen.set(with_lists(view(40), &[], &hidden[1..]));
    assert!(screen.thing(&button(GONE)).rect.contains(place));
    screen.click_here(place, PointerButton::Primary);
    assert_eq!(screen.asks, []);
}

#[test]
fn reset_goes_back_to_the_start() {
    let start = Thresholds::default();
    let other = Thresholds {
        trend: Threshold::on(35),
        ..start
    };
    let mut screen = settings_page(flagged_by(view(40), other));
    let looks = |screen: &Screen| {
        let place = screen.thing("Reset").rect;
        let mut faces = screen.rects().into_iter();
        let face = faces.find(|face| face.rect == place).unwrap();
        (face.fill, face.stroke.color, screen.color(place, "Reset"))
    };
    let on = (look::BUTTON, look::CONTROL_BORDER, look::TEXT);
    assert_eq!(looks(&screen), on);
    screen.tab_to("Reset");
    // It says what the start is
    let details = "Back to the start, Falling, Rising: 20% in 7 days, Many listed: 3× usual";
    assert_eq!(screen.details(), details);
    screen.press(Key::Enter);
    assert_eq!(screen.asks, [set(start)]);
    // The button has nothing left to do, so the keyboard goes on to the first flag
    assert_eq!(screen.focus_name(), "Falling and Rising");
    assert!(!screen.thing("Reset").is_button);
    assert_eq!(looks(&screen), (look::PAGE, look::LINE, look::TEXT_MUTED));
    assert_eq!(screen.thing(TREND).value, "20");
    screen.point(screen.thing("Reset").rect.center());
    assert_eq!(screen.details(), "");
    // The pointer doesn't bring the keyboard along
    screen.open_settings(flagged_by(view(40), other));
    screen.click_on("Reset");
    assert_eq!(screen.thing(TREND).value, "20");
    assert!(screen.focus().is_none());
}

#[test]
fn a_folder_without_the_game_is_only_said_once() {
    let mut screen = Screen::new(View::default());
    let missing = empty(Game::Missing);
    for (view, tab, button) in [
        (view(40), Tab::Settings, "Change the game’s folder"),
        (missing.clone(), Tab::Settings, "Choose the game’s folder"),
        (missing, Tab::Dashboard, "Choose the folder"),
    ] {
        screen.open(view);
        screen.go_to(tab);
        screen.click_on(button);
        assert_eq!(screen.new_asks(), [Ask::ChooseFolder]);
        assert!(!screen.has(WRONG_FOLDER));
        screen.answer(Answer::WrongFolder);
        assert!(screen.has(WRONG_FOLDER));
        // The next try can be right, and another page is about something else
        screen.click_on(button);
        assert!(!screen.has(WRONG_FOLDER));
        screen.answer(Answer::WrongFolder);
        screen.go_to(Tab::Privacy);
        assert!(!screen.has(WRONG_FOLDER));
        screen.go_to(tab);
        assert!(!screen.has(WRONG_FOLDER));
    }
}

#[test]
fn the_way_to_settings_ends_at_what_it_is_about() {
    let old = from_days_ago(without_source(view(40)), 3);
    let mut screen = Screen::new(View::default());
    for (view, page, link, to) in [
        (view(40), None, "Thresholds. ", "Falling and Rising"),
        (
            without_source(empty(found())),
            None,
            "Open Settings",
            SOURCE,
        ),
        (old.clone(), None, "Open Settings", SOURCE),
        (old, Some(WATCHED), "Open Settings", SOURCE),
    ] {
        for is_by_keyboard in [true, false] {
            screen.open(view.clone());
            page.iter().for_each(|item| screen.open_page(*item));
            if is_by_keyboard {
                screen.tab_to(link);
                screen.press(Key::Enter);
                assert!(screen.focus_name().starts_with(to), "{link}");
            } else {
                screen.click_on(link);
                assert!(screen.focus().is_none(), "{link}");
            }
            assert_eq!(screen.open_tab(), "Settings");
            assert!(screen.has("Changes are saved as you make them."));
            // It goes back to the dashboard, and to what was pressed there
            screen.press(Key::Escape);
            assert_eq!(screen.open_tab(), "Dashboard");
            assert!(!screen.has("Price levels"));
            let focus = if is_by_keyboard { link } else { "" };
            assert!(screen.focus_name().starts_with(focus), "{link}");
            assert_eq!(screen.focus().is_some(), is_by_keyboard, "{link}");
        }
    }
}

/// Where something is, and how large
fn place(screen: &Screen, name: &str) -> [f32; 4] {
    let rect = screen.thing(name).rect;
    [rect.left(), rect.top(), rect.width(), rect.height()]
}

#[test]
fn the_page_is_where_the_design_has_it() {
    let mut screen = Screen::new(View::default());
    let watched = [FALLING, RISING, GONE, STEADY, WATCHED];
    for (size, width, right) in [(BIG, 613.0, 647.0), (SMALL, 453.0, 487.0)] {
        screen.size = size;
        screen.open_settings(with_lists(view(40), &watched, &[CHEAP]));
        let left = 20.0;
        assert_eq!(
            screen.panels(),
            [
                [left, 134.0, width, 335.0],
                [left, 483.0, width, 91.0],
                [right, 134.0, width, 192.0],
                [right, 340.0, width, 151.0],
            ]
        );
        // What's in a panel is 20 from its sides
        let inside = width - 40.0;
        let star = place(&screen, "Stop watching Rising Bread");
        assert_eq!(star, [left + 13.0, 246.0, 32.0, 32.0]);
        let name = screen.thing("Rising Bread. Item 2. ").rect;
        assert_eq!((name.left(), name.center().y.round()), (left + 49.0, 262.0));
        assert_eq!(place(&screen, ADD), [left + 20.0, 421.0, inside, 32.0]);
        let show_again = screen.thing("Show Cheap Trick").rect;
        let end = (show_again.right(), show_again.top(), show_again.height());
        assert_eq!(end, (left + 20.0 + inside, 533.0, 32.0));
        let source = place(&screen, SOURCE);
        assert_eq!(source, [right + 20.0, 207.0, inside, 42.0]);
        let change = screen.thing("Change the game’s folder").rect;
        assert_eq!(change.right(), right + 20.0 + inside);
        for (flag, field, top) in [
            ("Falling and Rising", TREND, 410.0),
            ("Many listed", MANY_LISTED, 452.0),
        ] {
            assert_eq!(place(&screen, flag), [right + 20.0, top, 176.0, 32.0]);
            assert_eq!(place(&screen, field), [right + 206.0, top, 52.0, 32.0]);
        }

        // Numbers and words at the right side end at the same place as the rest
        let texts = screen.texts();
        for (words, end) in [
            ("50g 00s", left),
            ("None listed", left),
            ("The price right now", right),
            ("2 now", right),
        ] {
            let same = texts.iter().filter(|(text, _)| text == words);
            let spaces = same.map(|(_, text)| end + 20.0 + inside - text.right());
            let spaces: Vec<_> = spaces.collect();
            assert!(!spaces.is_empty());
            assert!(
                spaces.iter().all(|space| space.abs() < 1.6),
                "{words}: {spaces:?}"
            );
        }
    }
}

#[test]
fn the_page_ends_after_its_longer_side() {
    let all: Vec<_> = (FALLING..=UNSEEN).collect();
    let mut long = with_lists(without_source(view(40)), &[], &[]);
    long.status.game = Game::Found {
        folder: "G:/Games/Warcraft and everything else/".repeat(9).into(),
        is_picked: true,
    };
    let mut screen = Screen::of_size(SMALL, View::default());
    for view in [with_lists(view(40), &all, &[]), long] {
        screen.open_settings(view);
        let end = |screen: &Screen| {
            let ends = screen.panels().into_iter();
            ends.fold(0.0, |end, [_, top, _, height]| f32::max(end, top + height))
        };
        let most = SMALL.y - STATUS_HEIGHT - GAP;
        assert!(end(&screen) > most);
        screen.point(pos2(300.0, 300.0));
        screen.scroll(-1000.0);
        assert_eq!(end(&screen).round(), most);
    }
}

#[test]
fn a_line_is_only_between_two_hidden_items() {
    let mut screen = Screen::new(View::default());
    for hidden in [&[][..], &[RISING], &[RISING, GONE, CHEAP]] {
        screen.open_settings(with_lists(view(40), &[], hidden));
        let [left, top, width, height] = screen.panels()[1];
        let panel = Rect::from_min_size(pos2(left, top), vec2(width, height));
        let mut lines = screen.filled(look::ROW_LINE);
        lines.retain(|line| panel.contains_rect(*line));
        let mut rows = hidden.iter().map(|item| {
            let button = format!("Show {} on the dashboard again", name(*item));
            screen.thing(&button).rect
        });
        // Each is at the same place under its item, and the last one has none
        let mut last = rows.next_back();
        let rows = rows.map(|row| row.bottom() + 4.0).collect::<Vec<_>>();
        let tops: Vec<_> = lines.iter().map(|line| line.top()).collect();
        assert_eq!(tops, rows, "{hidden:?}");
        assert!(
            last.take()
                .is_none_or(|last| last.bottom() < panel.bottom())
        );
    }
}

#[test]
fn the_page_says_when_a_source_was_read() {
    let clock = Clock::stopped(NOW);
    for (days, today) in [(0, " today"), (2, "")] {
        let time = NOW - days * DAY;
        let mut view = view(40);
        view.status.updates[0].time = time;
        let screen = settings_page(view);
        let words = format!("7,412 prices, read {}{today}", clock.when(time));
        let texts = screen.texts();
        assert!(texts.iter().any(|(text, _)| *text == words), "{words}");
    }
}

#[test]
fn a_threshold_has_its_flags_its_unit_and_its_count() {
    let screen = settings_page(view(40));
    for (flags, words) in [
        (
            "Falling and Rising",
            &["Falling", "Rising", "20", "% in 7 days", "2 now"][..],
        ),
        ("Many listed", &["Many listed", "3", "× usual", "2 now"]),
    ] {
        let row = screen.thing(flags).rect;
        let mut texts = screen.texts();
        texts.retain(|(_, text)| {
            text.left() > row.left() && row.y_range().contains(text.center().y)
        });
        texts.sort_by_key(|(_, text)| text.left() as i32);
        let texts: Vec<_> = texts.iter().map(|(text, _)| &**text).collect();
        assert_eq!(texts, words);
    }
}

#[test]
fn the_button_for_the_folder_is_in_the_middle_of_its_words() {
    let long = "G:/Games/Warcraft and everything else that is a game/World of Warcraft/_forever_";
    let mut screen = Screen::of_size(SMALL, View::default());
    for folder in ["C:/_forever_", long] {
        let mut view = view(40);
        view.status.game = Game::Found {
            folder: folder.into(),
            is_picked: true,
        };
        screen.open_settings(view);
        let texts = screen.texts();
        let place = |words: &str| {
            let mut texts = texts.iter().filter(|(text, _)| text == words);
            texts.next().unwrap().1
        };
        let words = place("Game folder, picked by you").union(place(folder));
        let button = screen.thing("Change the game’s folder").rect;
        let away = button.center().y - words.center().y;
        assert!(away.abs() < 3.0, "{folder}: {away}");
    }
}

#[test]
fn a_box_has_a_tick_while_its_part_is_on() {
    let both = |is_on| {
        let change = move |settings: &mut Settings| {
            if !is_on {
                settings.left_out = vec![Source::ForeverTrading];
            }
        };
        let thresholds = if is_on { Thresholds::default() } else { NONE };
        with(flagged_by(view(40), thresholds), change)
    };
    let mut screen = Screen::new(View::default());
    for is_on in [true, false] {
        screen.open_settings(both(is_on));
        let boxes = [
            (SOURCE, vec2(0.0, 2.0)),
            ("Falling and Rising", vec2(0.0, 7.0)),
            ("Many listed", vec2(0.0, 7.0)),
        ];
        let expected = boxes.map(|(name, corner)| {
            let thing = screen.thing(name);
            assert_eq!((thing.role, thing.is_on), (Role::CheckBox, is_on));
            Rect::from_min_size(thing.rect.min + corner, vec2(18.0, 18.0))
        });
        let color = if is_on { look::GOLD } else { look::FIELD };
        let mut found = screen.filled(color);
        found.retain(|place| place.size() == vec2(18.0, 18.0));
        assert_eq!(found, expected);
        for place in expected {
            let ticks = screen.shapes().into_iter().filter(|(_, shape)| {
                let is_line = matches!(shape, Shape::Path(_));
                is_line && place.contains_rect(shape.visual_bounding_rect())
            });
            assert_eq!(ticks.count(), usize::from(is_on));
        }
    }
}

#[test]
fn the_dashboard_says_where_the_flags_start() {
    let start = Thresholds::default();
    let other = Thresholds {
        trend: Threshold::on(35),
        many: Threshold::on(45),
    };
    let mut screen = Screen::new(View::default());
    for (thresholds, [trend, many], footer) in [
        (start, ["20% in 7 days", "3× usual"], ["±20%", "3×"]),
        (other, ["35% in 7 days", "4.5× usual"], ["±35%", "4.5×"]),
        (FAR, ["999% in 7 days", "999× usual"], ["±999%", "999×"]),
        (NONE, ["Off", "Off"], ["", ""]),
        (
            Thresholds {
                trend: off(20),
                ..other
            },
            ["Off", "4.5× usual"],
            ["", "4.5×"],
        ),
    ] {
        screen.open(flagged_by(view(40), thresholds));
        let words = format!("Falling, Rising: {trend}, Many listed: {many}");
        let link = screen.thing("Thresholds. ");
        screen.point(link.rect.center());
        let details = format!("Thresholds, {words}, Change them in Settings");
        assert_eq!(screen.details(), details);
        // The line under the list leaves out what's off
        let mut texts = screen.texts();
        texts.retain(|(_, place)| link.rect.contains_rect(*place));
        let texts: Vec<_> = texts.iter().map(|(text, _)| &**text).collect();
        let parts = ["7 days ", "Listed "].into_iter().zip(footer);
        let parts = parts.filter(|(_, number)| !number.is_empty());
        let mut expected = vec!["Thresholds"];
        expected.extend(parts.flat_map(|(label, number)| [label, number]));
        assert_eq!(texts, expected);
        // The details of a number say it too
        screen.point(screen.cell(WATCHED, "Listed"));
        let start = if many == "Off" { many } else { footer[1] };
        let details = screen.details();
        assert!(
            details.contains(&format!("Many listed at: {start}, ")),
            "{details}"
        );

        // So do the first days
        screen.open(flagged_by(view(3), thresholds));
        for (flags, starts) in [("Falling, Rising", trend), ("Many listed", many)] {
            assert!(screen.has(&format!("{flags}: {starts}")));
        }
        // And an item's page
        let (trend, many) = (footer[0], footer[1]);
        for (gauge, label, start) in [
            ("Fair price, 7 days: ", "Falling, Rising at", trend),
            ("Listed vs usual: ", "Many listed at", many),
        ] {
            let start = if start.is_empty() { "Off" } else { start };
            screen.open(flagged_by(view(40), thresholds));
            screen.open_page(WATCHED);
            let words = screen.thing(gauge).name;
            assert!(words.contains(&format!("{label}: {start}. ")), "{words}");
        }
    }
}

#[test]
fn the_link_to_the_thresholds_looks_like_one() {
    let mut screen = Screen::new(view(40));
    for is_on in [false, true] {
        let link = screen.thing("Thresholds. ").rect;
        if is_on {
            screen.point(link.left_center() + vec2(5.0, 0.0));
        }
        let color = if is_on { look::BLUE_HOVER } else { look::BLUE };
        assert_eq!(screen.color(link, "Thresholds"), color);
        let mut texts = screen.texts().into_iter();
        let is_it = |(text, place): &Text| text == "Thresholds" && link.contains_rect(*place);
        let (_, text) = texts.find(is_it).unwrap();
        let lines = screen.filled(color).into_iter();
        let mut lines = lines.filter(|line| line.height() == 1.0 && link.contains_rect(*line));
        let line = lines.next().unwrap();
        assert!((line.left() - text.left()).abs() < 1.0);
        assert!((line.right() - text.right()).abs() < 1.0);
        let gap = line.top() - text.bottom();
        assert!((1.0..3.0).contains(&gap), "{gap}");
    }
    let link = screen.tab_to("Thresholds. ");
    assert!(screen.has_ring(&link));
}

#[test]
fn what_is_cut_off_or_counted_has_its_details() {
    let long = format!("Watched Pot {}", "With a Name That Is Long ".repeat(4));
    let mut named = with_lists(view(40), &[WATCHED, CHEAP], &[RISING]);
    let settings = named.settings.as_mut().unwrap();
    settings.watched[0].1 = long.clone();
    settings.hidden[0].1 = long.clone();
    let mut screen = settings_page(named);
    for (place, item) in [("Watched Pot. Item 9", WATCHED), (&*long, RISING)] {
        let link = screen.thing(place).rect;
        screen.point(link.left_center() + vec2(20.0, 0.0));
        assert_eq!(screen.details(), format!("{long}, Item {item}"));
    }
    // Nobody knows the price of a hidden one
    screen.tab_to(&long);
    assert_eq!(screen.details(), format!("{long}, Item {RISING}"));
    // A whole name needs none, but the keyboard gets the ones of its price
    let link = screen.thing("Cheap Trick. Item ");
    screen.point(link.rect.left_center() + vec2(20.0, 0.0));
    assert_eq!(screen.details(), "");
    screen.tab_to("Cheap Trick. Item ");
    let details = screen.details();
    assert!(
        details.starts_with("5g 00s, Cheap Trick, Fair price: 7g 00s, "),
        "{details}"
    );

    // An item counts for each of its flags. The falling one is listed more than usual too.
    for count in [
        "1 now. Falling Leaf: −50%",
        "2 now. Many Buttons: 5.2×. Falling Leaf: 4.0×",
    ] {
        assert_eq!(screen.thing(count).name, count);
    }

    // A list of every item would be as long as the dashboard's own
    let all = |item, ago| {
        Some((
            if ago < 7 {
                1000 - i64::from(item)
            } else {
                3000
            },
            100,
        ))
    };
    let mut many = view_of(dashboard(40, all));
    for item in &mut Arc::make_mut(many.dashboard.as_mut().unwrap()).items {
        item.now.as_mut().unwrap().state = storage::State::Listed;
        item.numbers = Numbers::new(item.now.as_ref().unwrap(), &item.daily);
        item.flags = item.numbers.flags(&Thresholds::default());
    }
    screen.open_settings(many);
    screen.point(screen.thing("10 now").rect.center());
    let details = screen.details();
    let lines: Vec<_> = details.split(", ").collect();
    assert_eq!(
        (lines.len(), lines[0], lines[9]),
        (10, "10 now", "And 2 more")
    );
    assert_eq!(lines[1], "Falling Leaf: −67%");
}

/// A field's text doesn't jump when the user starts to type, or when its flag goes off.
#[test]
fn what_is_typed_stands_where_the_hint_was() {
    let search = "Find an item by name or ID";
    let mut screen = Screen::new(View::default());
    for scale in [1.0, 1.25, 1.5, 2.0] {
        screen.scale = scale;
        let place = |screen: &Screen, field: &str, text: &str| {
            let field = screen.thing(field).rect;
            let mut texts = screen.texts().into_iter();
            let is_it = |(other, place): &Text| other == text && field.contains_rect(*place);
            texts.find(is_it).unwrap().1
        };
        // Each of them is at a whole pixel, and the nearest one can be another
        let is_near = |one: Rect, other: Rect| {
            let away = (one.min - other.min).abs().max((one.max - other.max).abs());
            away.max_elem() * scale < 1.1
        };
        for field in [search, ADD] {
            screen.open_settings(view(40));
            let hint = place(&screen, field, field);
            screen.focus_on(field);
            screen.type_in(field);
            assert_eq!(screen.thing(field).value, field);
            let typed = place(&screen, field, field);
            assert!(
                is_near(hint, typed),
                "{field}, {scale}: {hint:?}, {typed:?}"
            );
        }
        for (field, number) in [(TREND, "20"), (MANY_LISTED, "3")] {
            screen.open_settings(flagged_by(view(40), NONE));
            let off = place(&screen, field, number);
            screen.open_settings(view(40));
            let on = place(&screen, field, number);
            screen.focus_on(field);
            screen.press(Key::Delete);
            for other in [off, place(&screen, field, number)] {
                assert!(is_near(on, other), "{field}, {scale}: {on:?}, {other:?}");
            }
        }
    }
}

#[test]
fn what_is_typed_is_gone_after_leaving_the_page() {
    let mut screen = settings_page(adding(view(40), "o", &[GONE]));
    screen.focus_on(ADD);
    screen.type_in("o");
    assert!(screen.has("Gone Fishing Rod. Item "));
    screen.go_to(Tab::Dashboard);
    assert!(!screen.has("Gone Fishing Rod. Item "));
    screen.go_to(Tab::Settings);
    assert_eq!(screen.thing(ADD).value, "");
    assert!(!screen.has("Gone Fishing Rod. Item "));
    // So is a number that doesn't count, and the page then shows what does
    screen.focus_on(TREND);
    screen.type_in("0");
    assert_eq!(screen.thing(TREND).value, "0");
    screen.go_to(Tab::Privacy);
    screen.go_to(Tab::Settings);
    assert_eq!(screen.thing(TREND).value, "20");
}
