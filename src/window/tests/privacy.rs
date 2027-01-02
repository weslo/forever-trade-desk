//! The Privacy page: what it says, and how a copy and deleting everything go

use super::settings::key_event;
use super::*;

const COPY: &str = "Export my data";
const DELETE: &str = "Delete everything";
const KEEP: &str = "Keep my data";

fn copied(folder: &str) -> Answer {
    Answer::Copied {
        path: format!("{folder}/forever-trade-desk-2026-12-29.json").into(),
        size: 400_000,
    }
}

fn not_copied(folder: Option<&str>, why: &str) -> Answer {
    Answer::NotCopied {
        folder: folder.map(Into::into),
        why: why.into(),
    }
}

fn deleted() -> View {
    View {
        is_deleted: true,
        ..View::default()
    }
}

/// What the page can show
pub fn pages() -> Vec<Case> {
    let case = |view, words| Case {
        view,
        tab: Tab::Privacy,
        words,
        ..Case::default()
    };
    let answered = |answer, words| Case {
        answer: Some(answer),
        ..case(view(40), words)
    };
    let mut pages = vec![
        case(
            view(40),
            &[
                "Privacy",
                "Your prices, lists and settings stay on this computer. There’s no account, no tracking and no ads.",
                "What the app can contact",
                "Nothing. This version never goes online.",
                "What it keeps",
                "Open the folder",
                "Lists and settings. Where: One file in your ",
                "Addon prices and item names. Where: The same file. How long: The newest scan, and one price a day, until you delete them",
                "Your data",
                "Take a copy",
                COPY,
                DELETE,
                "What it leaves alone",
                "It only reads the game’s folder.",
                "!Delete everything?",
                "!Saved to",
                "!Couldn’t",
            ],
        ),
        // Nothing is known yet
        case(
            View::default(),
            &["Lists and settings. Where: One file in your ", "!0 MB"],
        ),
        // The app had to start again with a new one
        case(
            View {
                files: Files {
                    count: 2,
                    size: 12_400_000,
                },
                ..view(40)
            },
            &[
                "Lists and settings. Where: 2 files in your ",
                "Addon prices and item names. Where: The same files. ",
            ],
        ),
        // A file that can't be opened can still be deleted
        case(
            View {
                problem: Some(damaged()),
                ..View::default()
            },
            &["Can’t open your saved data. ", DELETE],
        ),
        answered(
            copied(DOWNLOADS),
            &[
                "Saved to your Downloads folder",
                "forever-trade-desk-2026-12-29.json, 0.4 MB",
                "Show it",
                "!Take a copy",
            ],
        ),
        answered(
            copied("secret/Copies of everything"),
            &["Saved to Copies of everything"],
        ),
        // A whole drive
        answered(copied(""), &["Saved to /"]),
        answered(
            not_copied(Some(DOWNLOADS), "Access is denied. (os error 5)"),
            &[
                "Couldn’t save the copy in your Downloads folder. Access is denied.",
                "Choose a folder",
                COPY,
            ],
        ),
        answered(
            not_copied(
                Some("secret/_forever_"),
                "It's in the game's folder, and the app never changes anything there.",
            ),
            &[
                "Couldn’t save the copy in _forever_. It’s in the game’s folder, and the app never changes",
            ],
        ),
        answered(
            not_copied(None, "It's damaged."),
            &[
                "Couldn’t read your saved data. It’s damaged.",
                "Try again",
                "!Choose a folder",
            ],
        ),
        Case {
            pressed: &[DELETE],
            ..case(
                view(40),
                &[
                    "Delete everything?",
                    "This can’t be undone. ",
                    DELETE,
                    KEEP,
                    "!Removes the app’s file",
                ],
            )
        },
        answered(
            Answer::NotDeleted {
                is_in_use: true,
                why: "Another program is using it.".into(),
            },
            &[
                "Couldn’t delete the app’s file. Another program is using it. Close that, then try again.",
                "Try again",
                DELETE,
            ],
        ),
        answered(
            Answer::NotDeleted {
                is_in_use: false,
                why: "Access is denied. (os error 5)".into(),
            },
            &[
                "Couldn’t delete the app’s file. Access is denied.",
                "!Couldn’t delete the app’s file. Access is denied. Close",
            ],
        ),
        Case {
            page: Some(WATCHED),
            ..case(view(40), &["Back to Privacy", "!What it keeps"])
        },
    ];
    for tab in Tab::ALL {
        pages.push(Case {
            tab,
            ..case(
                deleted(),
                &[
                    "Everything’s deleted",
                    "The app’s file is gone from this computer. Nothing is read again until you choose.",
                    "Start fresh",
                    "Close the app",
                    "Nothing is saved on this computer",
                    "!What it keeps",
                ],
            )
        });
    }
    pages
}

/// The Privacy page in a window of this size
fn privacy(size: Vec2) -> Screen {
    let mut screen = Screen::of_size(size, view(40));
    screen.go_to(Tab::Privacy);
    screen
}

impl Screen {
    /// The same as a new one, but faster
    fn open_privacy(&mut self) {
        self.open(view(40));
        self.go_to(Tab::Privacy);
    }

    /// What the page calls the two things that the user can do there
    fn choices(&self) -> [bool; 2] {
        [self.has("Take a copy"), self.has("Removes the app’s file.")]
    }
}

fn export(folder: &str) -> Ask {
    Ask::Order(Order::Export(folder.into()))
}

const DELETE_IT: Ask = Ask::Order(Order::DeleteEverything);

#[test]
fn a_copy_goes_where_the_user_keeps_downloads() {
    let mut screen = privacy(BIG);
    let Answer::Copied { path, .. } = copied(DOWNLOADS) else {
        unreachable!()
    };
    for is_by_keyboard in [true, false] {
        let press = |screen: &mut Screen, button: &str| {
            if is_by_keyboard {
                assert_eq!(screen.focus_name(), button);
                screen.press(Key::Enter);
            } else {
                screen.then_click_on(button);
            }
        };
        screen.open_privacy();
        if is_by_keyboard {
            screen.tab_to(COPY);
        }
        press(&mut screen, COPY);
        assert_eq!(screen.new_asks(), [export(DOWNLOADS)]);
        // It's on its way
        let news = |screen: &Screen, words: &str| {
            let thing = screen.thing(words);
            assert_eq!((thing.role, thing.live), (Role::Status, Some(Live::Polite)));
        };
        news(&screen, "Saving a copy");
        press(&mut screen, COPY);
        assert_eq!(screen.new_asks(), []);
        screen.answer(copied(DOWNLOADS));
        news(&screen, "Saved to your Downloads folder");
        press(&mut screen, "Show it");
        assert_eq!(screen.new_asks(), [Ask::ShowFile(path.clone())]);
        // Another time, there can be another copy
        screen.go_to(Tab::Dashboard);
        screen.go_to(Tab::Privacy);
        assert_eq!(screen.choices(), [true, true]);
    }
}

#[test]
fn a_copy_can_go_somewhere_else() {
    let mut screen = privacy(BIG);
    for (folder, button, ask) in [
        (Some(DOWNLOADS), "Choose a folder", Ask::ChooseCopyFolder),
        (
            Some("secret/Other"),
            "Choose a folder",
            Ask::ChooseCopyFolder,
        ),
        // That's not about the folder
        (None, "Try again", export(DOWNLOADS)),
    ] {
        screen.open_privacy();
        screen.click_on(COPY);
        screen.answer(not_copied(folder, "It's full."));
        screen.asks.clear();
        // The first button still does the same
        screen.click_on(COPY);
        assert_eq!(screen.new_asks(), [export(DOWNLOADS)]);
        screen.answer(not_copied(folder, "It's full."));
        screen.tab_to(button);
        screen.press(Key::Space);
        assert_eq!(screen.new_asks(), [ask]);
        screen.answer(copied("secret/Other"));
        assert_eq!(screen.focus_name(), "Show it");
        assert!(!screen.has("Couldn’t"));
    }

    // Without a place for downloads, the user picks one each time. They can also close the picker.
    screen.window.downloads = None;
    screen.open_privacy();
    for _ in 0..2 {
        screen.click_on(COPY);
        assert_eq!(screen.new_asks(), [Ask::ChooseCopyFolder]);
    }
    screen.answer(not_copied(None, "It's damaged."));
    screen.click_on("Try again");
    assert_eq!(screen.new_asks(), [Ask::ChooseCopyFolder]);
}

#[test]
fn everything_is_only_deleted_if_the_user_is_sure() {
    for size in [BIG, SMALL] {
        let mut screen = privacy(size);
        let is_asked = |screen: &Screen| screen.has("Delete everything?");
        for is_by_keyboard in [true, false] {
            screen.open_privacy();
            let press = |screen: &mut Screen, button: &str| {
                if is_by_keyboard {
                    screen.tab_to(button);
                    screen.press(Key::Enter);
                } else {
                    // The button can be out of sight
                    screen.focus_on(button);
                    screen.then_click_on(button);
                }
            };
            press(&mut screen, DELETE);
            assert!(is_asked(&screen));
            for words in ["Delete everything?", "This can’t be undone."] {
                let thing = screen.thing(words);
                assert_eq!(
                    (thing.role, thing.live),
                    (Role::Alert, Some(Live::Assertive))
                );
            }
            assert_eq!(screen.choices(), [true, false]);
            press(&mut screen, KEEP);
            assert!(!is_asked(&screen));
            assert_eq!(screen.choices(), [true, true]);
            assert_eq!(screen.asks, []);

            press(&mut screen, DELETE);
            assert_eq!(screen.asks, []);
            press(&mut screen, DELETE);
            assert_eq!(screen.new_asks(), [DELETE_IT]);
            // There's nothing to do until it's done, and no way back
            for button in [DELETE, KEEP] {
                press(&mut screen, button);
            }
            assert!(is_asked(&screen));
            assert_eq!(screen.new_asks(), []);
            screen.answer(Answer::NotDeleted {
                is_in_use: true,
                why: "Another program is using it.".into(),
            });
            assert!(!is_asked(&screen));
            press(&mut screen, "Try again");
            assert_eq!(screen.new_asks(), [DELETE_IT]);
        }
    }
}

#[test]
fn the_keyboard_goes_on_while_everything_is_deleted() {
    let mut screen = privacy(SMALL);
    screen.tab_to(DELETE);
    screen.press(Key::Enter);
    assert_eq!(screen.focus_name(), KEEP);
    // The safe one is where the button was
    screen.press(Key::Space);
    assert_eq!(
        (screen.focus_name(), screen.choices()),
        (DELETE.into(), [true, true])
    );
    screen.press(Key::Enter);
    screen.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(screen.focus_name(), DELETE);
    screen.press(Key::Enter);
    assert_eq!(screen.new_asks(), [DELETE_IT]);
    screen.answer(Answer::NotDeleted {
        is_in_use: false,
        why: "Access is denied.".into(),
    });
    assert_eq!(screen.focus_name(), "Try again");
    screen.press(Key::Enter);
    screen.set(deleted());
    assert_eq!(screen.focus_name(), "Start fresh");
    screen.asks.clear();
    screen.press(Key::Enter);
    assert_eq!(screen.asks, [Ask::Order(Order::StartFresh)]);
    screen.set(View::default());
    assert_eq!(screen.open_tab(), "Dashboard");

    // Holding a key down never goes further than the question
    for key in [Key::Enter, Key::Space] {
        screen.open_privacy();
        screen.tab_to(DELETE);
        screen.hold(key);
        assert!(screen.has("Delete everything?"));
        assert_eq!(
            (screen.focus_name(), screen.new_asks()),
            (KEEP.into(), vec![])
        );
    }
}

/// The desk can have the answer before the window is drawn again.
#[test]
fn the_keyboard_goes_on_however_fast_the_answer_is() {
    let mut screen = privacy(BIG);
    screen.answer(not_copied(None, "it’s damaged"));
    screen.tab_to("Try again");
    screen.draw(vec![key_event(Key::Enter)]);
    screen.answer(copied(DOWNLOADS));
    assert_eq!(screen.focus_name(), "Show it");

    screen.open_privacy();
    screen.answer(Answer::NotDeleted {
        is_in_use: true,
        why: "another program is using it".into(),
    });
    screen.tab_to("Try again");
    screen.draw(vec![key_event(Key::Enter)]);
    screen.set(deleted());
    assert_eq!(screen.focus_name(), "Start fresh");
}

#[test]
fn only_the_button_that_deletes_is_red() {
    let mut screen = privacy(BIG);
    for is_asking in [false, true] {
        if is_asking {
            screen.click_on(DELETE);
        }
        screen.point(Pos2::ZERO);
        let red = screen.filled(look::REMOVE);
        let [button] = red[..] else {
            panic!("{red:?}");
        };
        assert_eq!(screen.color(button, DELETE), look::REMOVE_TEXT);
        let fills =
            |screen: &Screen| [look::REMOVE, look::REMOVE_HOVER].map(|it| screen.filled(it));
        screen.point(button.center());
        assert_eq!(fills(&screen), [vec![], vec![button]]);
        screen.point(Pos2::ZERO);
        assert_eq!(fills(&screen), [vec![button], vec![]]);
    }
}

#[test]
fn a_double_click_never_deletes_anything() {
    for size in [BIG, SMALL] {
        let mut screen = privacy(size);
        for part in [0.02, 0.3, 0.6, 0.98] {
            for clicks in [2, 3] {
                screen.open_privacy();
                screen.focus_on(DELETE);
                screen.draw(vec![]);
                let place = screen.thing(DELETE).rect;
                let at = pos2(place.left() + place.width() * part, place.center().y);
                screen.click(at, PointerButton::Primary);
                (1..clicks).for_each(|_| screen.click_here(at, PointerButton::Primary));
                let what = format!("{size:?}, {part}, {clicks}");
                assert!(screen.has("Delete everything?"), "{what}");
                assert_eq!(screen.asks, [], "{what}");
                // What's there now is the safe one
                let keep = screen.thing(KEEP).rect;
                assert!(keep.x_range().contains(at.x), "{what}");
            }
        }
    }
}

#[test]
fn esc_takes_back_the_question_first() {
    let mut screen = privacy(BIG);
    for is_by_keyboard in [true, false] {
        screen.open_privacy();
        if is_by_keyboard {
            screen.tab_to(DELETE);
            screen.press(Key::Enter);
        } else {
            screen.click_on(DELETE);
        }
        screen.press(Key::Escape);
        assert_eq!(screen.choices(), [true, true]);
        let focus = if is_by_keyboard { DELETE } else { "" };
        assert_eq!(screen.focus_name(), focus);
        screen.press(Key::Escape);
        assert_eq!(screen.open_tab(), "Dashboard");
        assert_eq!(screen.asks, []);
    }
    // Going somewhere else takes it back too
    screen.open_privacy();
    screen.click_on(DELETE);
    screen.go_to(Tab::Settings);
    screen.go_to(Tab::Privacy);
    assert_eq!(screen.choices(), [true, true]);
}

#[test]
fn nothing_happens_after_deleting_until_the_user_decides() {
    let mut screen = Screen::new(View::default());
    for tab in Tab::ALL {
        for (button, is_closed) in [("Start fresh", false), ("Close the app", true)] {
            screen.open(deleted());
            screen.go_to(tab);
            assert_eq!(screen.open_tab(), tab.name());
            assert_eq!(screen.asks, []);
            screen.click_on(button);
            assert_eq!(screen.is_closed, is_closed);
            if !is_closed {
                assert_eq!(screen.asks, [Ask::Order(Order::StartFresh)]);
                assert_eq!(screen.open_tab(), "Dashboard");
            }
        }
    }
}

#[test]
fn an_answer_is_never_out_of_sight() {
    let mut screen = privacy(SMALL);
    let page = screen.inside().with_min_y(TOP_HEIGHT);
    let page = page.with_max_y(page.bottom() - STATUS_HEIGHT);
    let failed = |is_in_use| Answer::NotDeleted {
        is_in_use,
        why: "Another program is using it.".into(),
    };
    // Here the last one is under the rest of the page
    for (pressed, answer, words) in [
        (
            COPY,
            not_copied(Some(DOWNLOADS), "Access is denied."),
            "Couldn’t save the copy in",
        ),
        (
            COPY,
            not_copied(None, "It's damaged."),
            "Couldn’t read your saved data.",
        ),
        (COPY, copied(DOWNLOADS), "Saved to your Downloads folder"),
        (DELETE, failed(true), "Couldn’t delete the app’s file."),
    ] {
        screen.open_privacy();
        screen.focus_on(pressed);
        screen.draw(vec![]);
        screen.click_on(pressed);
        screen.answer(answer.clone());
        let place = screen.thing(words).rect;
        assert!(page.contains_rect(place), "{words} {place:?}");
        // The user can go on from there
        screen.point(page.center());
        screen.scroll(1000.0);
        assert!(screen.shows("What the app can contact"));
    }

    // Nor is the question, also if only a little of the button was there
    screen.open_privacy();
    screen.point(page.center());
    let seen = page.bottom() - 10.0;
    screen.scroll(seen - screen.thing(DELETE).rect.top());
    let button = screen.thing(DELETE).rect;
    assert_eq!(button.top().round(), seen);
    let at = pos2(button.center().x, seen + 5.0);
    screen.click(at, PointerButton::Primary);
    screen.settle();
    for name in ["Delete everything?", KEEP] {
        let place = screen.thing(name).rect;
        assert!(page.contains_rect(place), "{name} {place:?}");
    }
}

/// The words of an answer can be in one line, and that isn't as high as its button.
#[test]
fn there_is_room_under_the_button_of_an_answer() {
    let mut screen = privacy(BIG);
    screen.answer(not_copied(None, "It's damaged."));
    let words = screen.thing("Couldn’t read your saved data.").rect;
    let button = screen.thing("Try again").rect;
    assert!(words.height() < button.height());
    let lines = screen.filled(look::ROW_LINE).into_iter();
    let mut under = lines
        .filter(|line| line.top() > words.bottom() && line.x_range().contains(button.center().x));
    let line = under.next().unwrap();
    assert_eq!(line.top() - button.bottom(), 12.0);
}

#[test]
fn the_page_says_how_big_the_file_is() {
    let mut screen = Screen::new(View::default());
    for (size, words) in [
        (0, "folder. How long: "),
        (400_000, "folder, 0.4 MB. How long: "),
        (12_400_000, "folder, 12 MB. How long: "),
    ] {
        screen.open(View {
            files: Files { count: 1, size },
            ..view(40)
        });
        screen.go_to(Tab::Privacy);
        let row = screen.thing("Lists and settings. ").name;
        assert!(row.contains(words), "{row}");
    }
}

#[test]
fn a_screen_reader_meets_the_words_before_their_button() {
    let mut screen = privacy(BIG);
    let failed = Answer::NotDeleted {
        is_in_use: true,
        why: "Another program is using it.".into(),
    };
    for (answer, words, button) in [
        (None, "What it keeps", "Open the folder"),
        (None, "Take a copy", COPY),
        (
            Some(not_copied(None, "It's damaged.")),
            "Couldn’t read your saved data.",
            "Try again",
        ),
        (Some(failed), "Couldn’t delete the app’s file.", "Try again"),
    ] {
        screen.open_privacy();
        if let Some(answer) = answer {
            screen.answer(answer);
        }
        let all = screen.read_out();
        let words = all.iter().position(|name| name.starts_with(words));
        let button = all.iter().position(|name| *name == button);
        assert!(words.is_some() && words < button, "{all:#?}");
    }
}

#[test]
fn an_answer_waits_for_the_user() {
    let mut screen = privacy(BIG);
    screen.click_on(COPY);
    screen.go_to(Tab::Dashboard);
    screen.answer(copied(DOWNLOADS));
    assert!(!screen.has("Saved to"));
    screen.go_to(Tab::Privacy);
    assert!(screen.has("Saved to your Downloads folder"));
}

#[test]
fn the_user_can_look_at_the_apps_own_file() {
    let mut screen = privacy(BIG);
    screen.click_on("Open the folder");
    assert_eq!(screen.asks, [Ask::ShowOwnFile]);
}

#[test]
fn the_page_is_where_the_design_has_it() {
    for (size, expected, columns, buttons) in [
        (
            BIG,
            [
                [20.0, 134.0, 1240.0, 128.0],
                [20.0, 276.0, 1240.0, 159.0],
                [20.0, 449.0, 613.0, 228.0],
                [647.0, 449.0, 613.0, 173.0],
            ],
            [40.0, 353.0, 872.0],
            [506.0, 597.0],
        ),
        (
            SMALL,
            [
                [20.0, 134.0, 920.0, 128.0],
                [20.0, 276.0, 920.0, 181.0],
                [20.0, 471.0, 453.0, 312.0],
                [487.0, 471.0, 453.0, 173.0],
            ],
            [40.0, 288.0, 655.0],
            [604.0, 737.0],
        ),
    ] {
        let screen = privacy(size);
        assert_eq!(screen.panels(), expected);
        let texts = screen.texts();
        for (column, left) in ["What", "Where", "How long"].into_iter().zip(columns) {
            let (_, head) = texts.iter().find(|(text, _)| text == column).unwrap();
            assert!((head.left() - left).abs() < 2.0, "{column}: {head:?}");
        }
        // Both are as wide, and end 20 before the side of the panel. Their labels are in the middle.
        for (name, top) in [COPY, DELETE].into_iter().zip(buttons) {
            let button = screen.thing(name).rect;
            // In the small window, one of them is further down
            let is_it = |(text, place): &&Text| text == name && button.contains_rect(*place);
            for (_, label) in texts.iter().filter(is_it) {
                let aside = label.center().x - button.center().x;
                assert!(aside.abs() < 1.5, "{name}: {aside}");
            }
            let right = expected[2][0] + expected[2][2] - 20.0;
            assert_eq!(
                button,
                Rect::from_x_y_ranges(right - 140.0..=right, top..=top + 32.0)
            );
        }
    }
}
