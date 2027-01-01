//! The bar at the top: the pages that it opens, and the way back from them

use super::finding::answer_to;
use super::settings::{ADD, SOURCE, from_days_ago, with_lists, without_source};
use super::*;
use crate::words;

/// Words that are only on one of the pages
const TITLES: [(Tab, &str); 3] = [
    (Tab::Dashboard, "Signals"),
    (Tab::Settings, "Changes are saved as you make them."),
    (Tab::Privacy, "What the app can contact"),
];

impl Screen {
    /// The page that's open, by what the bar says and by what's there
    fn open_page_in_bar(&self) -> Tab {
        let name = self.open_tab();
        let mut tabs = TITLES.into_iter().filter(|(tab, _)| tab.name() == name);
        let (tab, title) = tabs.next().unwrap();
        for (_, other) in TITLES {
            let is_there = self.has(other);
            // The Settings page has a part with the same name as one of the dashboard's
            assert!(
                is_there == (other == title) || other == "Signals",
                "{name}, {other}"
            );
        }
        tab
    }

    /// The link in the bar. The title of a page can have the same name.
    fn link(&self, tab: Tab) -> Thing {
        let mut things = self.things().into_iter();
        let is_it = |thing: &Thing| thing.name == tab.name() && thing.role == Role::Link;
        things.find(is_it).unwrap()
    }
}

#[test]
fn each_page_opens_from_the_bar() {
    let mut screen = Screen::new(view(40));
    assert_eq!(screen.open_page_in_bar(), Tab::Dashboard);
    for tab in [Tab::Privacy, Tab::Settings] {
        // With the pointer, the keyboard stays where it is: nowhere
        screen.open(view(40));
        screen.click(screen.link(tab).rect.center(), PointerButton::Primary);
        assert_eq!(screen.open_page_in_bar(), tab);
        assert!(screen.focus().is_none());
        screen.press(Key::Escape);
        assert_eq!(screen.open_page_in_bar(), Tab::Dashboard);
        assert!(screen.focus().is_none());

        for key in [Key::Enter, Key::Space] {
            screen.open(view(40));
            while screen
                .focus()
                .is_none_or(|focus| focus.id != screen.link(tab).id)
            {
                screen.press(Key::Tab);
            }
            screen.press(key);
            assert_eq!(screen.open_page_in_bar(), tab);
            assert_eq!(screen.focus().unwrap().id, screen.link(tab).id);
            // It's open already
            screen.press(key);
            assert_eq!(screen.open_page_in_bar(), tab);
            screen.press(Key::Escape);
            assert_eq!(screen.open_page_in_bar(), Tab::Dashboard);
            assert_eq!(screen.focus().unwrap().id, screen.link(tab).id);
        }
        // There's no page without the way back
        screen.click(screen.link(tab).rect.center(), PointerButton::Primary);
        let dashboard = screen.link(Tab::Dashboard).rect.center();
        screen.click(dashboard, PointerButton::Primary);
        assert_eq!(screen.open_page_in_bar(), Tab::Dashboard);
    }
    assert_eq!(screen.asks, []);
}

#[test]
fn the_open_tab_is_gold_with_a_line_under_it() {
    let mut screen = Screen::new(view(40));
    for open in Tab::ALL {
        screen.go_to(open);
        let lines = screen.filled(look::GOLD_VALUE);
        for tab in Tab::ALL {
            let place = screen.link(tab).rect;
            let line = place.with_min_y(place.bottom() - 2.0);
            let has_line = lines.contains(&line);
            let color = if tab == open {
                look::GOLD_VALUE
            } else {
                look::TEXT_SOFT
            };
            let looks = (screen.color(place, tab.name()), has_line);
            assert_eq!(looks, (color, tab == open), "{}", tab.name());
        }
    }
}

#[test]
fn a_page_is_there_as_soon_as_its_tab_is_pressed() {
    let mut screen = Screen::new(view(40));
    for tab in [Tab::Settings, Tab::Privacy, Tab::Dashboard] {
        let pos = screen.link(tab).rect.center();
        screen.point(pos);
        // Nothing else happens after this, so the window wouldn't be drawn again
        for pressed in [true, false] {
            screen.draw(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        assert_eq!(screen.open_page_in_bar(), tab);
    }
}

#[test]
fn the_open_tab_changes_nothing() {
    let mut screen = Screen::new(view(40));
    let press = |screen: &mut Screen, tab: Tab| {
        // So it's never the second one of a double click
        (0..30).for_each(|_| screen.draw(vec![]));
        screen.click(screen.link(tab).rect.center(), PointerButton::Primary);
    };
    press(&mut screen, Tab::Settings);
    screen.focus_on(ADD);
    screen.type_in("o");
    press(&mut screen, Tab::Settings);
    assert_eq!(screen.thing(ADD).value, "o");
    press(&mut screen, Tab::Privacy);
    screen.answer(Answer::Copied {
        path: "secret/copy.json".into(),
        size: 400_000,
    });
    press(&mut screen, Tab::Privacy);
    assert!(screen.has("Saved to secret"));
}

#[test]
fn an_items_page_is_over_the_page_that_it_was_opened_from() {
    let found = answer_to(view(40), "o", &[WATCHED]);
    let mut screen = Screen::new(View::default());
    for (tab, back) in [
        (Tab::Dashboard, "Back to the dashboard"),
        (Tab::Settings, "Back to Settings"),
        (Tab::Privacy, "Back to Privacy"),
    ] {
        for way in ["Esc", "button", "bar"] {
            screen.open(found.clone());
            screen.go_to(tab);
            screen.find("o");
            screen.press(Key::Enter);
            assert!(screen.has("Price levels") && screen.open_tab() == tab.name());
            assert_eq!(screen.focus_name(), back);
            screen.point(screen.thing(back).rect.center());
            assert!(screen.details().starts_with(back));
            screen.press(Key::Num1);
            assert!(screen.has("7-day change"));
            match way {
                "Esc" => screen.press(Key::Escape),
                "button" => screen.click_on(back),
                _ => screen.click(screen.link(tab).rect.center(), PointerButton::Primary),
            }
            assert!(!screen.has("Price levels"));
            assert_eq!(screen.open_page_in_bar(), tab, "{way}");
        }
        // Another one in the bar leaves the page and the item's page at once
        screen.open_page(WATCHED);
        let other = if tab == Tab::Privacy {
            Tab::Settings
        } else {
            Tab::Privacy
        };
        screen.click(screen.link(other).rect.center(), PointerButton::Primary);
        assert!(!screen.has("Price levels"));
        assert_eq!(screen.open_page_in_bar(), other);
    }
}

#[test]
fn the_keys_for_the_days_only_work_where_there_are_days() {
    let mut screen = Screen::new(view(40));
    for tab in [Tab::Settings, Tab::Privacy] {
        screen.go_to(tab);
        for key in [Key::Num1, Key::Num2, Key::Num3] {
            screen.press(key);
        }
        assert_eq!(screen.window.state.days, 30);
    }
}

#[test]
fn a_page_starts_at_its_top_each_time() {
    let all: Vec<_> = (FALLING..=UNSEEN).collect();
    let mut screen = Screen::of_size(SMALL, with_lists(view(40), &all, &[]));
    for (tab, title) in [(Tab::Settings, "Settings"), (Tab::Privacy, "Privacy")] {
        screen.go_to(tab);
        let heading = |screen: &Screen| {
            let things = screen.things().into_iter();
            let mut headings = things.filter(|thing| thing.role == Role::Heading);
            headings
                .find(|heading| heading.name == title)
                .unwrap()
                .rect
                .top()
        };
        let top = heading(&screen);
        screen.point(pos2(400.0, 300.0));
        screen.scroll(-60.0);
        assert_eq!(heading(&screen), top - 60.0, "{title}");
        // It stays there while something new comes in
        screen.set(with_lists(view(40), &all, &[]));
        assert_eq!(heading(&screen), top - 60.0);
        screen.go_to(Tab::Dashboard);
        screen.go_to(tab);
        assert_eq!(heading(&screen), top);
    }
}

/// The window can get several keys at once, such as after the computer was busy.
#[test]
fn a_page_starts_at_its_top_after_it_was_left_while_it_scrolled() {
    let all: Vec<_> = (FALLING..=UNSEEN).collect();
    let mut screen = Screen::of_size(SMALL, with_lists(view(40), &all, &[]));
    for (page, title) in [
        (Some(WATCHED), "Back to the dashboard"),
        (
            None,
            "Your prices, lists and settings stay on this computer.",
        ),
    ] {
        let open = |screen: &mut Screen| match page {
            Some(item) => screen.open_page(item),
            None => screen.go_to(Tab::Privacy),
        };
        open(&mut screen);
        let top = screen.thing(title).rect.top();
        // Back to what's last on the page, and away from it
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        screen.click(pos2(955.0, 60.0), PointerButton::Primary);
        screen.draw(vec![
            press(Key::Tab, Modifiers::SHIFT),
            press(Key::Escape, Modifiers::NONE),
        ]);
        (0..60).for_each(|_| screen.draw(vec![]));
        assert!(!screen.has(title));
        open(&mut screen);
        assert_eq!(screen.thing(title).rect.top(), top, "{title}");
        screen.press(Key::Escape);
    }
}

#[test]
fn the_keyboard_goes_on_at_the_open_tab_if_what_it_was_on_is_gone() {
    let mut screen = Screen::new(View::default());
    let left_out = || from_days_ago(without_source(view(40)), 3);
    let shown_again = || with_lists(view(40), &[], &[]);
    let hidden = || {
        let mut items = view(40).dashboard.unwrap().items.clone().into_iter();
        let mut opened = items.find(|item| item.id == RISING).unwrap();
        opened.is_hidden = true;
        View {
            opened: Some(opened),
            ..with_lists(view(40), &[], &[RISING])
        }
    };
    let mut calm = view(40);
    for item in &mut Arc::make_mut(calm.dashboard.as_mut().unwrap()).items {
        item.flags.clear();
    }
    // Where it starts, what's pressed there, what the desk says to that, and if Esc comes after it
    for (start, tab, pressed, after, is_left, goes_on) in [
        // The notice is gone
        (
            left_out(),
            Tab::Dashboard,
            &["Not now"][..],
            None,
            false,
            Tab::Dashboard,
        ),
        // So is the button that led to the other page
        (
            left_out(),
            Tab::Dashboard,
            &["Open Settings", SOURCE],
            Some(view(40)),
            true,
            Tab::Dashboard,
        ),
        // The item isn't on the list any more that it was opened from
        (
            hidden(),
            Tab::Settings,
            &["Rising Bread", "Show on the dashboard"],
            Some(shown_again()),
            true,
            Tab::Settings,
        ),
        // No item has the flag any more
        (
            view(40),
            Tab::Settings,
            &["2 now"],
            Some(calm),
            false,
            Tab::Settings,
        ),
        // There are no prices any more
        (
            view(40),
            Tab::Dashboard,
            &["Cheap Trick"],
            Some(View::default()),
            false,
            Tab::Dashboard,
        ),
    ] {
        for way in ["keys", "screen reader", "pointer"] {
            screen.open(start.clone());
            screen.go_to(tab);
            for name in pressed {
                match way {
                    "keys" => {
                        screen.tab_to(name);
                        screen.press(Key::Enter);
                    }
                    "pointer" => screen.then_click_on(name),
                    _ => {
                        screen.focus_on(name);
                        screen.assist(Action::Click, screen.thing(name).id, None);
                        screen.settle();
                    }
                }
            }
            // That's no reason to lose it
            screen.point(pos2(5.0, 300.0));
            after.iter().for_each(|view| screen.set(view.clone()));
            if is_left {
                screen.press(Key::Escape);
            }
            screen.settle();
            assert_eq!(screen.open_tab(), goes_on.name(), "{pressed:?}, {way}");
            let focus = screen
                .focus()
                .map(|focus| (focus.id, screen.has_ring(&focus)));
            let expected = (way != "pointer").then(|| (screen.link(goes_on).id, true));
            assert_eq!(focus, expected, "{pressed:?}, {way}");
        }
    }
}

/// The pointer led to a page, and the user went on with the keyboard there.
#[test]
fn esc_brings_the_keyboard_along() {
    let mut screen = Screen::new(View::default());
    let click = |screen: &mut Screen, tab| {
        screen.click(screen.link(tab).rect.center(), PointerButton::Primary);
    };
    for (tab, item) in [
        (Tab::Settings, None),
        (Tab::Privacy, None),
        (Tab::Dashboard, Some("Cheap Trick. ")),
    ] {
        for is_used in [true, false] {
            screen.open(view(40));
            click(&mut screen, tab);
            item.iter().for_each(|item| screen.then_click_on(item));
            assert!(screen.focus().is_none());
            if is_used {
                // Past the bar at the top
                (0..7).for_each(|_| screen.press(Key::Tab));
                assert!(screen.focus().is_some());
            }
            screen.press(Key::Escape);
            assert_eq!(screen.open_page_in_bar(), Tab::Dashboard);
            let expected = is_used.then(|| screen.link(Tab::Dashboard).id);
            assert_eq!(screen.focus().map(|focus| focus.id), expected);
        }
    }
    // On the dashboard, there's nothing that it could close
    screen.press(Key::Tab);
    screen.press(Key::Escape);
    assert!(screen.focus().is_none());
}

#[test]
fn old_prices_are_only_a_notice_where_there_are_prices() {
    let mut old = from_days_ago(view(40), 3);
    old.status.problems = vec![bad_file(false)];
    let mut screen = Screen::new(old);
    for (tab, notices) in [
        (Tab::Dashboard, "1 of 2"),
        (Tab::Settings, "Can’t read ForeverTrading’s file"),
        (Tab::Privacy, "Can’t read ForeverTrading’s file"),
    ] {
        screen.go_to(tab);
        assert!(screen.shows(notices) && screen.has("Can’t read ForeverTrading’s file"));
        assert_eq!(screen.shows("1 of 2"), tab == Tab::Dashboard);
        // An item's page has prices, wherever it was opened
        screen.open_page(WATCHED);
        assert!(screen.shows("1 of 2"));
    }
}

#[test]
fn a_page_starts_right_under_a_notice() {
    let mut screen = Screen::new(View::default());
    for (tab, title) in [(Tab::Settings, "Settings"), (Tab::Privacy, "Privacy")] {
        let top = |screen: &Screen| {
            let mut things = screen.things().into_iter();
            let is_title = |thing: &Thing| thing.role == Role::Heading && thing.name == title;
            things.find(is_title).unwrap().rect.top()
        };
        screen.open(view(40));
        screen.go_to(tab);
        assert_eq!(top(&screen), TOP_HEIGHT + 16.0);
        let problem = Some(full_drive());
        screen.set(View {
            problem,
            ..view(40)
        });
        let notice = screen.thing("The drive is full. ").rect;
        assert_eq!(top(&screen), notice.bottom() + GAP);
    }
}

#[test]
fn the_bar_has_room_for_each_market() {
    let mut screen = Screen::new(View::default());
    for (size, region, ruleset) in [
        (BIG, "us", "pvp"),
        (BIG, "kr", "roleplay-pvp"),
        (SMALL, "us", "pvp"),
        (SMALL, "kr", "normal"),
        (SMALL, "tw", "hardcore"),
        (SMALL, "cn", "roleplay-pvp"),
    ] {
        for faction in ["alliance", "horde", "neutral"] {
            let mut view = view(40);
            let market = Market::named(&format!("{region}-{ruleset}-{faction}")).unwrap();
            let name = words::market(&market);
            Arc::make_mut(view.dashboard.as_mut().unwrap()).market = market;
            screen.size = size;
            screen.open(view);
            let market = screen.thing("Market: ").rect;
            let search = screen.thing("Find an item by name or ID").rect;
            let mut left = screen.thing("Forever Trade Desk").rect.right();
            for next in
                [Tab::Dashboard, Tab::Settings, Tab::Privacy].map(|tab| screen.link(tab).rect)
            {
                assert!(left < next.left(), "{name}");
                left = next.right();
            }
            assert!(left + 20.0 < search.left(), "{name}: {left}, {search:?}");
            assert!(
                (170.0..=248.0).contains(&search.width()),
                "{name}: {search:?}"
            );
            assert_eq!(search.right() + 24.0, market.left(), "{name}");
            assert_eq!(market.right(), size.x - 20.0, "{name}");
            let texts = screen.texts();
            let (_, text) = texts.iter().find(|(text, _)| *text == name).unwrap();
            assert!(
                market.shrink2(vec2(10.0, 2.0)).contains_rect(*text),
                "{name}"
            );
        }
    }
}
