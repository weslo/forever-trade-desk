//! Finding an item: the field in the top bar, and the menu under it

use eframe::egui::os::OperatingSystem;

use super::*;
use crate::desk::Found;

const FIELD: &str = "Find an item by name or ID";
const ALL: [u32; 3] = [WATCHED, GONE, UNSEEN];

/// The same view, but with what the search found
pub fn answer_to(mut view: View, text: &str, items: &[u32]) -> View {
    let all = view.dashboard.iter().flat_map(|dashboard| &dashboard.items);
    let item = |id: &u32| all.clone().find(|item| item.id == *id).unwrap().clone();
    view.found = Some(Found {
        by: Finder::Search,
        text: text.into(),
        items: items.iter().map(item).collect(),
    });
    view
}

/// What the search can show
pub fn searches() -> Vec<Case> {
    let case = |view, typed, words| Case {
        view,
        typed,
        words,
        ..Case::default()
    };
    let mut long_names = answer_to(view(40), "a", &[1, 2, 3, 4, 5, 6, 7, 8]);
    for item in &mut long_names.found.as_mut().unwrap().items {
        item.name = format!("{} With a Name That Goes On and On and On", item.name);
    }
    let mut nameless = answer_to(view(40), "7", &[STEADY]);
    nameless.found.as_mut().unwrap().items[0].name = "Item 7".into();
    let long =
        "a long text that nothing is called like, and that goes on and on until the field is full";
    vec![
        case(
            answer_to(view(40), "o", &ALL),
            "o",
            &[
                "Watched Pot. Item 9. Price now: 8s 40c",
                "Stop watching Watched Pot",
                "Gone Fishing Rod. Item 4. Last price: 20g 00s",
                "Watch Gone Fishing Rod",
                "Unseen Dagger. Item 10. No price yet",
                "Watched Pot. Item 9. Price now: 8s 40c. 1 of 3",
                "Enter opens it. The star watches it.",
            ],
        ),
        case(
            answer_to(view(40), "glove", &[]),
            "glove",
            &[
                "No item called “glove”. Check the spelling, or use its ID.",
                "!Enter opens it",
            ],
        ),
        case(
            answer_to(view(40), long, &[]),
            long,
            &["No item called “a long "],
        ),
        case(long_names, "a", &["Falling Leaf With a Name"]),
        case(
            nameless,
            "7",
            &["Item 7. Price now: 8g 00s. 1 of 1", "!Item 7. Item 7"],
        ),
        // It's still looking, and here there's nothing to look for
        case(view(40), "o", &[FIELD, "!Enter opens it", "!No item"]),
        case(
            answer_to(view(40), "  ", &[]),
            "  ",
            &[FIELD, "!Enter opens it", "!No item"],
        ),
        case(
            answer_to(view(1), "o", &ALL),
            "o",
            &["Enter opens it. The star watches it.", "Day 1 of 7"],
        ),
        Case {
            page: Some(FALLING),
            ..case(
                answer_to(view(40), "o", &ALL),
                "o",
                &["Enter opens it. The star watches it.", "Price levels"],
            )
        },
    ]
}

/// A window with these answers to what's typed
fn screen(text: &str, items: &[u32]) -> Screen {
    Screen::new(answer_to(view(40), text, items))
}

fn find(text: &str) -> Ask {
    Ask::Order(Order::Find(Finder::Search, text.into()))
}

fn open(item: u32) -> Ask {
    Ask::Order(Order::Open(item))
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

impl Screen {
    /// What's in the field
    fn typed(&self) -> String {
        self.thing(FIELD).value
    }

    fn is_in_field(&self) -> bool {
        self.focus().is_some_and(|focus| focus.name == FIELD)
    }

    /// The row that the user is on, as a screen reader hears it: the item, and its place in the menu
    fn picked(&self) -> Option<(String, String)> {
        let things = self.things().into_iter();
        let mut news = things.filter(|thing| thing.live == Some(Live::Polite));
        let row = news.find(|thing| thing.name.contains(" of "))?;
        let (words, place) = row.name.rsplit_once(". ").unwrap();
        let (name, _) = words.split_once(". ").unwrap();
        Some((name.into(), place.into()))
    }

    fn is_on(&self, item: u32, place: &str) -> bool {
        self.picked() == Some((name(item).into(), place.into()))
    }
}

#[test]
fn ctrl_f_goes_to_the_search() {
    let mut screen = screen("o", &ALL);
    assert!(screen.shows(FIELD) && !screen.is_in_field());
    screen.press_with(ctrl(), Key::F);
    let field = screen.focus().unwrap();
    assert_eq!((&*field.name, field.role), (FIELD, Role::SearchInput));
    assert!(screen.has_ring(&field));
    // It says what to type until that's there, and nothing else opens
    assert!(screen.shows(FIELD) && screen.on_top().is_empty());
    assert_eq!(screen.asks, []);

    screen.type_in("o");
    assert_eq!(
        (screen.asks.clone(), screen.typed()),
        (vec![find("o")], "o".into())
    );
    assert!(screen.shows("o") && !screen.shows(FIELD));
    // The same key again selects what's there, so typing starts again
    screen.press_with(ctrl(), Key::F);
    screen.type_in("glo");
    assert_eq!(screen.typed(), "glo");
    screen.type_in("ve");
    assert_eq!(screen.typed(), "glove");
    assert_eq!(screen.asks, ["o", "glo", "glove"].map(find));
    // It's the key with Ctrl, and only that one
    screen.press(Key::Escape);
    screen.press(Key::F);
    assert!(!screen.is_in_field());
}

#[test]
fn a_click_goes_to_the_search_too() {
    let mut screen = screen("o", &ALL);
    screen.click_on(FIELD);
    assert!(screen.is_in_field());
    screen.type_in("o");
    assert!(screen.is_on(WATCHED, "1 of 3"));
    // Somewhere else, a click closes the menu, and what was typed stays
    screen.click(pos2(300.0, 90.0), PointerButton::Primary);
    assert!(!screen.is_in_field() && screen.picked().is_none());
    assert_eq!((screen.typed(), screen.asks.len()), ("o".into(), 1));
    screen.click_on(FIELD);
    assert!(screen.is_on(WATCHED, "1 of 3"));
}

#[test]
fn what_was_found_stays_until_there_is_something_newer() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    screen.press(Key::ArrowDown);
    assert!(screen.is_on(GONE, "2 of 3"));
    // Another letter goes to the first one again
    screen.type_in("t");
    assert!(screen.is_on(WATCHED, "1 of 3"));
    screen.set(answer_to(view(40), "ot", &[CHEAP, WATCHED]));
    assert!(screen.is_on(CHEAP, "1 of 2"));
    // There can be fewer, such as after a market without one of them
    screen.press(Key::ArrowDown);
    assert!(screen.is_on(WATCHED, "2 of 2"));
    screen.set(answer_to(view(40), "ot", &[CHEAP]));
    assert!(screen.is_on(CHEAP, "1 of 1"));
    screen.set(answer_to(view(40), "ot", &[]));
    assert!(screen.picked().is_none() && screen.has("No item called “ot”. "));
}

#[test]
fn the_keyboard_picks_an_item_and_opens_it() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    for (key, item, place) in [
        (Key::ArrowDown, GONE, "2 of 3"),
        (Key::ArrowDown, UNSEEN, "3 of 3"),
        (Key::ArrowDown, WATCHED, "1 of 3"),
        (Key::ArrowUp, UNSEEN, "3 of 3"),
        (Key::ArrowUp, GONE, "2 of 3"),
    ] {
        screen.press(key);
        assert!(screen.is_on(item, place), "{:?}", screen.picked());
        assert!(screen.is_in_field());
    }
    // The cursor in the field can still be moved
    screen.press(Key::ArrowLeft);
    screen.type_in("x");
    assert_eq!(screen.typed(), "xo");
    screen.press(Key::Backspace);
    screen.press(Key::End);
    screen.press(Key::ArrowDown);
    screen.asks.clear();
    screen.press(Key::Enter);
    // The item is opened before the search ends, so it's always there
    assert_eq!(screen.asks, [open(GONE), find("")]);
    assert_eq!(screen.thing(name(GONE)).role, Role::Heading);
    assert_eq!(screen.typed(), "");
    assert_eq!(screen.focus().unwrap().name, "Back to the dashboard");

    // Several keys can be in one frame
    screen.open(answer_to(view(40), "o", &ALL));
    screen.press_with(ctrl(), Key::F);
    let down = key(Key::ArrowDown);
    screen.draw(vec![Event::Text("o".into())]);
    screen.draw(vec![down.clone(), down, key(Key::Enter)]);
    assert_eq!(screen.asks, [find("o"), open(UNSEEN), find("")]);
}

#[test]
fn enter_waits_for_the_answer() {
    let mut screen = screen("o", &ALL);
    for is_at_once in [false, true] {
        screen.open(answer_to(view(40), "o", &ALL));
        screen.press_with(ctrl(), Key::F);
        if is_at_once {
            screen.draw(vec![Event::Text("ot".into()), key(Key::Enter)]);
            screen.settle();
        } else {
            screen.type_in("ot");
            screen.press(Key::Enter);
        }
        assert_eq!(screen.asks, [find("ot")]);
        screen.set(answer_to(view(40), "ot", &[CHEAP, WATCHED]));
        assert_eq!(screen.asks, [find("ot"), open(CHEAP), find("")]);
    }
    // Typing on is a change of mind
    screen.open(view(40));
    screen.find("o");
    screen.press(Key::Enter);
    screen.type_in("t");
    for text in ["o", "ot"] {
        screen.set(answer_to(view(40), text, &ALL));
    }
    assert_eq!(screen.asks, [find("o"), find("ot")]);
    // So is going somewhere else
    screen.open(view(40));
    screen.find("o");
    screen.press(Key::Enter);
    screen.press(Key::Tab);
    screen.set(answer_to(view(40), "o", &ALL));
    screen.press_with(Modifiers::SHIFT, Key::Tab);
    assert!(screen.is_on(WATCHED, "1 of 3"));
    assert_eq!(screen.asks, [find("o")]);
}

#[test]
fn enter_opens_the_item_that_the_user_moved_to() {
    let mut screen = screen("o", &ALL);
    let moved = |screen: &mut Screen, text: &str| {
        screen.open(answer_to(view(40), "o", &ALL));
        screen.find("o");
        screen.type_in(text);
        screen.press(Key::ArrowDown);
        assert!(screen.is_on(GONE, "2 of 3"));
        screen.asks.clear();
    };
    // The answer to the last letter isn't there yet, and it doesn't have that item
    moved(&mut screen, "t");
    screen.press(Key::Enter);
    assert_eq!(screen.asks, [open(GONE), find("")]);
    screen.set(answer_to(view(40), "ot", &[CHEAP, WATCHED]));
    assert_eq!(screen.thing(name(GONE)).role, Role::Heading);

    // It stays picked in a newer answer that has it, wherever it is there
    moved(&mut screen, "t");
    screen.set(answer_to(view(40), "ot", &[CHEAP, WATCHED, GONE]));
    assert!(screen.is_on(GONE, "3 of 3"));
    // Without it, Enter goes by the text again, and that's still looked for
    moved(&mut screen, "tx");
    screen.set(answer_to(view(40), "ot", &[CHEAP, WATCHED]));
    screen.press(Key::Enter);
    assert_eq!(screen.asks, []);
    screen.set(answer_to(view(40), "otx", &[STEADY]));
    assert_eq!(screen.asks, [open(STEADY), find("")]);
}

#[test]
fn nothing_opens_if_nothing_is_found() {
    let mut screen = screen("glove", &[]);
    screen.find("glove");
    for key in [Key::Enter, Key::ArrowDown, Key::ArrowUp, Key::Enter] {
        screen.press(key);
    }
    assert_eq!(screen.asks, [find("glove")]);
    let news = screen.thing("No item called “glove”. ");
    assert_eq!((news.role, news.live), (Role::Status, Some(Live::Polite)));
    // Later there's one with that name, but that Enter is long gone
    screen.set(answer_to(view(40), "glove", &[CHEAP]));
    assert!(screen.is_on(CHEAP, "1 of 1"));
    assert_eq!(screen.asks, [find("glove")]);
    // An empty field has nothing to open either
    screen.open(answer_to(view(40), "o", &ALL));
    screen.press_with(ctrl(), Key::F);
    screen.press(Key::Enter);
    screen.type_in("o");
    assert!(screen.is_on(WATCHED, "1 of 3"));
    assert_eq!(screen.asks, [find("o")]);
}

#[test]
fn esc_empties_the_field_and_leaves_it() {
    let mut screen = screen("o", &ALL);
    for from in [None, Some("Watch Cheap Trick"), Some("Market: ")] {
        screen.open(answer_to(view(40), "o", &ALL));
        if let Some(from) = from {
            screen.focus_on(from);
        }
        screen.find("o");
        // The same key again isn't from somewhere else, and neither is a look at the game
        screen.press_with(ctrl(), Key::F);
        screen.go_away();
        screen.press(Key::Escape);
        assert_eq!(screen.asks, [find("o"), find("")]);
        assert!(screen.typed().is_empty() && screen.picked().is_none());
        let focus = screen.focus().map(|focus| focus.name);
        assert_eq!(focus.is_some(), from.is_some(), "{focus:?}");
        assert!(focus.is_none_or(|focus| focus.starts_with(from.unwrap())));
        // There's nothing to stop looking for
        screen.press_with(ctrl(), Key::F);
        screen.press(Key::Escape);
        assert!(!screen.is_in_field());
        assert_eq!(screen.asks.len(), 2);
    }
}

#[test]
fn tab_closes_the_menu_and_keeps_the_text() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    screen.press(Key::ArrowDown);
    screen.press(Key::Tab);
    assert!(screen.focus().unwrap().name.starts_with("Market: "));
    assert!(screen.picked().is_none() && !screen.has("Enter opens it"));
    assert_eq!((screen.typed(), screen.asks.len()), ("o".into(), 1));
    screen.press_with(Modifiers::SHIFT, Key::Tab);
    assert!(screen.is_on(GONE, "2 of 3"));
}

#[test]
fn a_click_opens_an_item_or_watches_it() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    // A star changes the list, and the user can go on
    for (star, order) in [
        ("Stop watching Watched Pot", Order::StopWatching(WATCHED)),
        ("Watch Gone Fishing Rod", Order::Watch(GONE)),
    ] {
        screen.asks.clear();
        // The one in the table has the same name, but the keyboard gets there
        let mut things = screen.things().into_iter();
        let star = things.find(|thing| thing.name == star && !thing.is_reachable);
        let star = star.unwrap();
        screen.click(star.rect.center(), PointerButton::Primary);
        assert_eq!(screen.asks, [Ask::Order(order)]);
        assert!(screen.is_in_field() && screen.has("Enter opens it"));
    }
    // So can they after a click on the line at the bottom
    screen.asks.clear();
    screen.click_on("Enter opens it. ");
    assert!(screen.is_in_field());
    assert_eq!(screen.asks, []);

    let row = "Gone Fishing Rod. Item 4. ";
    screen.click_on(row);
    assert_eq!(screen.asks, [open(GONE), find("")]);
    assert_eq!(screen.thing(name(GONE)).role, Role::Heading);
    assert!(screen.focus().is_none());

    // A screen reader can do both too
    screen.open(answer_to(view(40), "o", &ALL));
    screen.find("o");
    screen.asks.clear();
    let row = screen.thing(row).id;
    screen.assist(Action::Click, row, None);
    assert_eq!(screen.asks, [open(GONE), find("")]);
}

#[test]
fn the_pointer_only_picks_an_item_when_it_moves() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    let at = screen.thing("Gone Fishing Rod. Item 4. ").rect.center();
    // The pointer is there already when the menu opens
    screen.open(answer_to(view(40), "o", &ALL));
    screen.point(at);
    screen.find("o");
    assert!(screen.is_on(WATCHED, "1 of 3"));
    screen.point(at + vec2(1.0, 0.0));
    assert!(screen.is_on(GONE, "2 of 3"));
    // The keyboard goes on from there
    screen.press(Key::ArrowDown);
    assert!(screen.is_on(UNSEEN, "3 of 3"));
    // Beside the menu, it stays where it is
    screen.point(pos2(10.0, 400.0));
    assert!(screen.is_on(UNSEEN, "3 of 3"));
}

#[test]
fn what_is_under_the_menu_does_nothing() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    let menu = screen.thing("Enter opens it. ").rect;
    // That's over the list of signals
    screen.point(menu.center());
    assert_eq!(screen.window.state.item, None);
    let words = [
        "Watched Pot",
        "9",
        "8s 40c",
        "Gone Fishing Rod",
        "4",
        "Last 20g 00s",
        "Unseen Dagger",
        "10",
        "Enter opens it. The star watches it.",
    ];
    let mut on_top = screen.on_top();
    on_top.sort();
    let mut expected = words.map(String::from);
    expected.sort();
    assert_eq!(on_top, expected);
}

#[test]
fn a_price_in_the_menu_has_its_details() {
    let mut screen = screen("o", &ALL);
    let mut expected = vec![];
    for item in [WATCHED, GONE] {
        screen.point(screen.cell(item, "Price"));
        expected.push(screen.details());
    }
    screen.find("o");
    for (words, expected) in ["8s 40c", "Last 20g 00s"].into_iter().zip(expected) {
        let (_, texts) = screen.layers();
        let place = texts.iter().find(|(text, _)| text == words).unwrap().1;
        screen.point(place.center());
        let on_top = screen.on_top().join(", ").replace(':', "");
        let expected = expected.replace(": ", ", ").replace(':', "");
        assert!(on_top.ends_with(&expected), "{on_top}, not {expected}");
        screen.point(pos2(10.0, 400.0));
    }
}

#[test]
fn a_name_that_is_cut_off_in_the_menu_is_whole_in_its_details() {
    let long = "Falling Leaf With a Name That Goes On and On and On and On";
    let mut found = answer_to(view(40), "o", &[FALLING, CHEAP]);
    found.found.as_mut().unwrap().items[0].name = long.into();
    let mut screen = Screen::new(found);
    screen.find("o");
    let mut details = |row: &str| {
        let row = screen.thing(row).rect;
        screen.point(row.left_center() + vec2(60.0, 0.0));
        let on_top = screen.on_top();
        // The last line of the menu comes before its details
        let note = on_top
            .iter()
            .position(|text| text.starts_with("Enter opens"));
        on_top[note.unwrap() + 1..].to_vec()
    };
    assert_eq!(details("Falling Leaf With"), [long, "Item 1"]);
    assert_eq!(details("Cheap Trick"), [""; 0]);
}

#[test]
fn nothing_beside_the_menu_explains_itself() {
    let mut screen = screen("o", &ALL);
    for page in [None, Some(FALLING)] {
        screen.open(answer_to(view(40), "o", &ALL));
        let at = if let Some(item) = page {
            screen.open_page(item);
            screen.thing("Listed: ").rect.right_center() - vec2(10.0, 0.0)
        } else {
            screen.cell(CHEAP, "Price")
        };
        screen.point(at);
        assert!(!screen.details().is_empty());
        screen.find("o");
        let menu = screen.on_top();
        for moved in [1.0, 2.0] {
            screen.point(at - vec2(moved, 0.0));
            assert_eq!(screen.on_top(), menu);
        }
        assert_eq!(screen.window.state.item, None);
        // Without the menu, it does again
        screen.press(Key::Escape);
        screen.point(at);
        assert!(!screen.details().is_empty());
    }
}

#[test]
fn letters_and_digits_go_into_the_field() {
    let mut screen = screen("3", &[MANY]);
    screen.press_with(ctrl(), Key::F);
    for key in [Key::Num1, Key::Num3] {
        screen.press(key);
        assert!(screen.thing("30 days").is_on);
    }
    // More than any item's name needs
    let long = "abcdefghij".repeat(15);
    screen.type_in(&long);
    assert_eq!(screen.typed(), long[..100]);
    screen.press(Key::Escape);
    screen.press(Key::Num1);
    assert!(screen.thing("7 days").is_on);
}

#[test]
fn a_menu_or_a_page_can_be_open_already() {
    let mut screen = screen("o", &ALL);
    // The other menu stays, and has the keyboard
    screen.click_on("Market: ");
    screen.press_with(ctrl(), Key::F);
    assert!(!screen.is_in_field() && screen.has("US PvP, Horde"));
    screen.press(Key::Escape);
    // With a text in the field, it doesn't look for that again either
    screen.find("o");
    screen.press(Key::Tab);
    screen.set(view(40));
    screen.click_on("Market: ");
    screen.new_asks();
    screen.press_with(ctrl(), Key::F);
    assert_eq!(screen.new_asks(), []);
    screen.press(Key::Escape);

    // Esc leaves the search before it leaves the page
    screen.open(answer_to(view(40), "o", &ALL));
    screen.tab_to("Falling Leaf. Signal: ");
    screen.press(Key::Enter);
    screen.tab_to("Price now: ");
    screen.find("o");
    screen.press(Key::Escape);
    assert!(screen.focus().unwrap().name.starts_with("Price now: "));
    assert!(screen.has("Price levels"));
    // Another item takes the page's place, and the way back is the same
    screen.find("o");
    screen.press(Key::Enter);
    assert_eq!(screen.thing(name(WATCHED)).role, Role::Heading);
    assert_eq!(screen.focus().unwrap().name, "Back to the dashboard");
    screen.press(Key::Enter);
    let focus = screen.focus().unwrap().name;
    assert!(focus.starts_with("Falling Leaf. Signal: "), "{focus}");

    // From the dashboard, the way back is to what had the keyboard before the search
    screen.focus_on("Watch Cheap Trick");
    screen.find("o");
    screen.press(Key::Enter);
    screen.press(Key::Escape);
    assert_eq!(screen.focus().unwrap().name, "Watch Cheap Trick");
}

#[test]
fn an_item_from_the_search_stays_when_the_search_ends() {
    // It isn't on the dashboard
    let mut found = answer_to(view(40), "o", &[CHEAP]);
    let dashboard = Arc::make_mut(found.dashboard.as_mut().unwrap());
    dashboard.items.retain(|item| item.id != CHEAP);
    let mut screen = Screen::new(found.clone());
    screen.find("o");
    screen.press(Key::Enter);
    let is_open = |screen: &Screen| screen.thing("Cheap Trick").role == Role::Heading;
    assert!(is_open(&screen));
    // The answers can come one by one
    found.opened = Some(found.found.as_ref().unwrap().items[0].clone());
    screen.set(found.clone());
    assert!(is_open(&screen));
    found.found = None;
    screen.set(found);
    assert!(is_open(&screen) && screen.picked().is_none());
}

#[test]
fn a_screen_reader_can_write_into_the_field() {
    let mut screen = screen("o", &ALL);
    let (field, text) = (screen.thing(FIELD).id, ActionData::Value("o".into()));
    screen.assist(Action::SetValue, field, Some(text));
    screen.settle();
    assert_eq!(
        (screen.asks.clone(), screen.typed()),
        (vec![find("o")], "o".into())
    );
    assert!(screen.is_in_field() && screen.is_on(WATCHED, "1 of 3"));
}

#[test]
fn there_is_no_search_without_prices() {
    let mut screen = screen("o", &ALL);
    screen.find("o");
    screen.set(View::default());
    assert!(!screen.has(FIELD) && !screen.has("Enter opens it"));
    // The field is gone, and its key does nothing
    screen.settle();
    assert_eq!(screen.focus_name(), "Dashboard");
    screen.press_with(ctrl(), Key::F);
    assert_eq!(screen.focus_name(), "Dashboard");
    // It starts again with the next prices
    screen.set(answer_to(view(40), "o", &ALL));
    assert!(screen.typed().is_empty() && screen.picked().is_none());
}

#[test]
fn the_field_says_which_key_leads_there() {
    let mut screen = screen("o", &ALL);
    let keys = [
        (OperatingSystem::Mac, "Cmd+F"),
        (OperatingSystem::Windows, "Ctrl+F"),
    ];
    for (system, key) in keys {
        screen.ctx.set_os(system);
        let expected = format!("Find an item, By: Name or ID, Keys: {key}");
        screen.point(screen.thing(FIELD).rect.center());
        assert_eq!(screen.details(), expected);
        screen.point(Pos2::ZERO);
        screen.tab_to(FIELD);
        assert_eq!(screen.details(), expected);
        screen.press(Key::Escape);
    }
    screen.tab_to(FIELD);
    // That's in the way while the menu is open
    screen.type_in("o");
    let menu = screen.on_top();
    assert!(menu.contains(&"Watched Pot".into()) && !menu.contains(&"Find an item".into()));
    screen.point(screen.thing(FIELD).rect.center());
    assert_eq!(screen.on_top(), menu);
    // Also if the pointer is on the menu, and the user goes on with the keyboard
    screen.point(
        screen
            .thing("Gone Fishing Rod. Item 4. ")
            .rect
            .left_center()
            + vec2(5.0, 0.0),
    );
    assert_eq!(screen.on_top(), menu);
    screen.press(Key::ArrowDown);
    assert_eq!(screen.on_top(), menu);
    // And when the keyboard comes back and the menu opens, with the pointer beside it or where it will be
    let row = screen.thing("Gone Fishing Rod. Item 4. ").rect;
    for at in [Pos2::ZERO, row.left_center() + vec2(5.0, 0.0)] {
        screen.point(Pos2::ZERO);
        screen.press(Key::Tab);
        assert_eq!(screen.on_top(), [""; 0]);
        screen.point(at);
        let (shift, key) = (Modifiers::SHIFT, Key::Tab);
        screen.draw(vec![
            Event::ModifiersChanged(shift),
            Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shift,
            },
        ]);
        for _ in 0..4 {
            assert!(!screen.on_top().contains(&"Find an item".into()));
            screen.draw(vec![]);
        }
        assert_eq!(screen.on_top(), menu);
    }
}

#[test]
fn the_menu_is_where_the_design_has_it() {
    // In the small window, the tabs leave it a little less room
    for (size, right, [width, menu_width]) in [
        (BIG, 1069.0, [248.0, 450.0]),
        (SMALL, 749.0, [246.0, 449.0]),
    ] {
        let mut screen = Screen::of_size(size, answer_to(view(40), "o", &ALL));
        let market = screen.thing("Market: ").rect;
        let field = screen.thing(FIELD).rect;
        assert_eq!(field.size().floor(), vec2(width, 32.0));
        assert_eq!(
            (field.right(), field.top()),
            (market.left() - 24.0, market.top())
        );
        assert_eq!(field.right().round(), right);
        screen.find("o");
        let menu = screen
            .shapes()
            .into_iter()
            .find_map(|(_, shape)| match shape {
                Shape::Rect(menu) if menu.fill == look::TOOLTIP => Some(menu.rect),
                _ => None,
            });
        let menu = menu.unwrap();
        assert_eq!(menu.min, field.left_bottom() + vec2(0.0, 6.0));
        // A row for each item, and one for the keys
        assert_eq!(menu.size().floor(), vec2(menu_width, 4.0 * 32.0 + 12.0));
        let row = screen.thing("Watched Pot. Item 9. ").rect;
        assert_eq!(row.min, menu.min + vec2(2.0, 6.0));
        assert_eq!(row.size().floor(), vec2(menu_width - 4.0, 32.0));
    }
}

#[test]
fn the_menu_shows_which_item_is_picked_and_which_are_watched() {
    let mut screen = screen("o", &ALL);
    // There's a magnifying glass in the field
    let field = screen.thing(FIELD).rect;
    let glass = Rect::from_min_size(field.min, vec2(32.0, field.height()));
    let is_glass = |(_, shape): (Rect, &Shape)| match shape {
        Shape::Circle(circle) => glass.contains(circle.center),
        _ => false,
    };
    assert!(screen.shapes().into_iter().any(is_glass));

    screen.find("o");
    let rows = [
        "Watched Pot. Item ",
        "Gone Fishing Rod. Item ",
        "Unseen Dagger. Item ",
    ]
    .map(|row| screen.thing(row).rect);
    for (n, row) in rows.iter().enumerate() {
        let mut lit = screen.filled(look::BUTTON);
        lit.retain(|place| place.x_range() == row.x_range());
        assert_eq!(lit, [*row]);
        let star =
            Rect::from_center_size(pos2(row.right() - 19.5, row.center().y), vec2(16.0, 16.0));
        // The first one and the last one have a star already
        let is_watched = n != 1;
        assert_eq!(screen.has_full_star(star), is_watched);
        let (gold, grey) = (look::GOLD_VALUE, look::OUTLINE);
        let line = if is_watched { gold } else { grey };
        assert_eq!(screen.star_line(star), Some(line));
        // The space around it belongs to it too, and its line says so
        let beside = star.center() - vec2(13.0, 12.0);
        screen.point(beside);
        assert_eq!(screen.star_line(star), Some(gold));
        screen.asks.clear();
        screen.click(beside, PointerButton::Primary);
        let order = if is_watched {
            Order::StopWatching
        } else {
            Order::Watch
        };
        assert_eq!(screen.asks, [Ask::Order(order(ALL[n]))]);
        screen.press(Key::ArrowDown);
    }
}

#[test]
fn a_wide_menu_stays_inside_the_window() {
    // The name of this market is long, so the field is narrower
    let mut long = answer_to(view(40), "o", &ALL);
    let dashboard = Arc::make_mut(long.dashboard.as_mut().unwrap());
    dashboard.market = market("us-roleplay-pvp-alliance");
    // This one's is short, so it's further right, and the menu is narrower
    let mut short = answer_to(view(40), "o", &ALL);
    let dashboard = Arc::make_mut(short.dashboard.as_mut().unwrap());
    dashboard.market = market("us-pvp-horde");
    let normal = answer_to(view(40), "o", &ALL);
    for (size, view, is_whole) in [
        (BIG, long.clone(), true),
        (SMALL, long, false),
        (SMALL, short, false),
        // Smaller than the window can be
        (vec2(700.0, 900.0), normal.clone(), false),
        (vec2(300.0, 900.0), normal, false),
    ] {
        let mut screen = Screen::of_size(size, view);
        let field = screen.thing(FIELD).rect;
        screen.find("o");
        let row = screen.thing("Watched Pot. Item 9. ").rect;
        let menu = row.expand2(vec2(2.0, 0.0));
        let width = (size.x - 8.0 - field.left()).clamp(380.0, 450.0);
        assert_eq!(menu.width(), width, "{size:?}");
        assert_eq!(menu.width() == 450.0, is_whole, "{size:?}");
        let left = field.left().min(size.x - 8.0 - width).max(8.0);
        assert_eq!(menu.left(), left, "{size:?}");
    }
}
