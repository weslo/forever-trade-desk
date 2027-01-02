//! What the window paints besides its words: lines, colours and marks

use eframe::egui::Mesh;
use eframe::egui::epaint::{ColorMode, PathShape};

use super::super::settings::WRONG_FOLDER;
use super::*;

/// How far the days are under the lines of the chart
const DAYS_HEIGHT: f32 = 24.0;

/// A place on the chart: how many days ago, and how far from normal, in percent
type Place = (f32, f32);

/// A line on the chart, with its colour and width
type Line = (Color32, f32, Vec<Place>);

impl Screen {
    /// Every text with its place and colour
    pub fn colors(&self) -> Vec<(String, Rect, Color32)> {
        let shapes = self.shapes().into_iter();
        let texts = shapes.filter_map(|(clip, shape)| match shape {
            Shape::Text(text) => {
                let place = text.visual_bounding_rect().intersect(clip);
                let color = text.galley.job.sections[0].format.color;
                Some((text.galley.text().into(), place, color))
            }
            _ => None,
        });
        texts.filter(|(_, place, _)| place.is_positive()).collect()
    }

    /// The colour of a text in some part of the window
    pub fn color(&self, part: Rect, words: &str) -> Color32 {
        let texts = self.colors();
        let mut found = texts
            .iter()
            .filter(|(text, place, _)| text == words && part.contains(place.center()));
        found.next().unwrap_or_else(|| panic!("no {words:?}")).2
    }

    /// If a text in some part of the window is bold
    pub fn is_bold(&self, part: Rect, words: &str) -> bool {
        let mut texts = self
            .shapes()
            .into_iter()
            .filter_map(|(_, shape)| match shape {
                Shape::Text(text) if text.galley.text() == words => Some(text),
                _ => None,
            });
        let text = texts.find(|text| part.contains(text.visual_bounding_rect().center()));
        let font = &text.unwrap().galley.job.sections[0].format.font_id;
        *font == look::BODY_BOLD.font()
    }

    /// The places that have this colour
    pub fn filled(&self, color: Color32) -> Vec<Rect> {
        let shapes = self.shapes().into_iter();
        let filled = shapes.filter_map(|(_, shape)| match shape {
            Shape::Rect(rect) if rect.fill == color => Some(rect.rect),
            _ => None,
        });
        filled.collect()
    }

    /// If the lines behind these words stop around them, or there are none
    pub fn is_clear_around(&self, words: &str) -> bool {
        let shapes = self.shapes();
        let is_it = |shape: &Shape| match shape {
            Shape::Text(text) => text.galley.text() == words,
            _ => false,
        };
        let words = shapes.iter().position(|(_, shape)| is_it(shape)).unwrap();
        let place = shapes[words].1.visual_bounding_rect();
        let mut behind = shapes[..words].iter().rev();
        let last = behind.find(|(_, shape)| {
            let is_over = shape.visual_bounding_rect().intersects(place);
            is_over && !matches!(shape, Shape::Text(_))
        });
        match last.unwrap().1 {
            Shape::Rect(rect) => {
                let place = place.expand2(vec2(2.0, 0.0));
                rect.fill == look::PANEL && rect.rect.contains_rect(place)
            }
            _ => false,
        }
    }

    /// If there's a full star in this place
    pub fn has_full_star(&self, place: Rect) -> bool {
        self.shapes().into_iter().any(|(_, shape)| match shape {
            Shape::Mesh(mesh) => {
                let is_gold = mesh.vertices[0].color == look::GOLD_VALUE;
                is_gold && place.contains_rect(shape.visual_bounding_rect())
            }
            _ => false,
        })
    }

    /// The color of a star's line
    pub fn star_line(&self, place: Rect) -> Option<Color32> {
        self.shapes()
            .into_iter()
            .find_map(|(_, shape)| match shape {
                Shape::Path(path) if place.contains_rect(shape.visual_bounding_rect()) => {
                    match path.stroke.color {
                        ColorMode::Solid(color) => Some(color),
                        ColorMode::UV(_) => None,
                    }
                }
                _ => None,
            })
    }

    /// Where each panel is, and how large
    pub fn panels(&self) -> Vec<[f32; 4]> {
        let shapes = self.shapes().into_iter();
        let panels = shapes.filter_map(|(_, shape)| match shape {
            Shape::Rect(rect) if rect.stroke.width == 2.0 && rect.fill == look::PANEL => {
                let (at, size) = (rect.rect.min, rect.rect.size());
                Some([at.x, at.y, size.x, size.y])
            }
            _ => None,
        });
        panels.collect()
    }

    /// Where the lines of the chart are
    fn plot(&self) -> Rect {
        let chart = self.thing("Day on the chart").rect;
        chart.with_max_y(chart.bottom() - DAYS_HEIGHT)
    }

    /// What a place on the chart means, if the chart shows this many days
    fn on_chart(&self, days: i64, at: Pos2) -> Place {
        let plot = self.plot();
        let ago = (plot.right() - at.x) / plot.width() * (days - 1) as f32;
        (ago, 30.0 - (at.y - plot.top()) / plot.height() * 60.0)
    }

    /// The shapes that are cut off at the sides of the chart
    fn in_chart(&self) -> impl Iterator<Item = &Shape> {
        let plot = self.plot().expand(0.5);
        let is_inside = move |clip: &Rect| plot.contains_rect(*clip) && clip.width() > 100.0;
        let shapes = self.shapes().into_iter();
        shapes.filter_map(move |(clip, shape)| is_inside(&clip).then_some(shape))
    }

    /// The lines on the chart, from back to front
    fn lines(&self, days: i64) -> Vec<Line> {
        let lines = self.in_chart().filter_map(|shape| match shape {
            Shape::Path(PathShape {
                points,
                closed: false,
                stroke,
                ..
            }) => {
                let ColorMode::Solid(color) = stroke.color else {
                    return None;
                };
                let places = points.iter().map(|at| self.on_chart(days, *at));
                Some((color, stroke.width, places.collect()))
            }
            _ => None,
        });
        lines.collect()
    }

    /// The arrows at the edge of the chart: how many days ago, if they point up, and their colour
    fn arrows(&self, days: i64) -> Vec<(f32, bool, Color32)> {
        let plot = self.plot();
        let mut arrows = vec![];
        for (_, shape) in self.shapes() {
            let Shape::Path(PathShape { points, fill, .. }) = shape else {
                continue;
            };
            let [a, b, tip] = points[..] else {
                continue;
            };
            let is_up = tip.y < a.y;
            let edge = if is_up { plot.top() } else { plot.bottom() };
            if plot.expand(10.0).contains(tip) && (a.y - edge).abs() < 5.0 {
                assert_eq!((tip.x, a.y), (f32::midpoint(a.x, b.x), b.y));
                arrows.push((self.on_chart(days, tip).0, is_up, *fill));
            }
        }
        arrows
    }

    /// The names beside the chart from top to bottom, each with its number and both colours
    fn names(&self) -> Vec<(String, Color32, String, Color32)> {
        let plot = self.plot().expand(12.0);
        let mut texts = self.colors();
        texts.retain(|(_, place, _)| {
            let is_beside = place.left() > plot.right() && place.left() < plot.right() + 180.0;
            is_beside && plot.y_range().contains(place.center().y)
        });
        texts.sort_by(|(_, a, _), (_, b, _)| a.center().y.total_cmp(&b.center().y));
        let mut names = vec![];
        for pair in texts.as_chunks_mut::<2>().0 {
            pair.sort_by(|(_, a, _), (_, b, _)| a.left().total_cmp(&b.left()));
            let [(number, _, shade), (name, _, color)] = pair;
            names.push((number.clone(), *shade, name.clone(), *color));
        }
        names
    }

    /// The days under the chart, from left to right: what each is called, and how many days ago it is
    pub fn days(&self, days: i64) -> Vec<(String, i64)> {
        let plot = self.plot();
        // The end of the scale is beside the lowest line
        let under = plot.bottom() + 4.0..=plot.bottom() + DAYS_HEIGHT;
        let texts = self.colors().into_iter();
        let texts = texts.filter(|(_, place, _)| {
            under.contains(&place.center().y) && plot.expand(40.0).x_range().contains(place.left())
        });
        let mut found: Vec<_> = texts
            .map(|(name, place, _)| {
                let ago = self.on_chart(days, place.center()).0;
                (name, ago.round() as i64)
            })
            .collect();
        found.sort_by_key(|(_, ago)| -ago);
        found
    }

    /// Where the line is that marks a day on the chart
    fn marked_day(&self, days: i64) -> Option<i64> {
        let plot = self.plot();
        let places = self.shapes().into_iter().filter_map(|(_, shape)| {
            let Shape::Rect(rect) = shape else {
                return None;
            };
            let is_line = rect.rect.width() == 1.0 && rect.rect.y_range() == plot.y_range();
            let at = rect.rect.left_top();
            (is_line && rect.fill == look::OUTLINE).then(|| self.on_chart(days, at).0)
        });
        let places: Vec<_> = places.collect();
        assert!(places.len() < 2, "{places:?}");
        places.first().map(|ago| ago.round() as i64)
    }
}

/// Compares places on the chart, except for how exactly a screen can show them.
fn assert_same(found: &[Place], expected: &[Place], what: &str) {
    let is_close = |((ago, percent), (day, against)): (&Place, &Place)| {
        (ago - day).abs() < 0.01 && (percent - against).abs() < 0.1
    };
    let is_same = found.len() == expected.len() && found.iter().zip(expected).all(is_close);
    assert!(is_same, "{what}: {found:?}, not {expected:?}");
}

/// How far an item was from its normal price on each of the last days
fn line_of(market: &Dashboard, item: u32, days: i64) -> Vec<Place> {
    let item = market.items.iter().find(|other| other.id == item).unwrap();
    let place = |ago| Some((ago as f32, item.against_normal(TODAY - ago)? as f32 * 100.0));
    (0..days).rev().filter_map(place).collect()
}

fn middle_of(market: &Dashboard, days: i64) -> Vec<Place> {
    let place = |ago| Some((ago as f32, market.middle(TODAY - ago)? as f32 * 100.0));
    (0..days).rev().filter_map(place).collect()
}

const THIN: (Color32, f32) = (look::OUTLINE, 1.0);
const NAMED: (Color32, f32) = (look::TEXT_MUTED, 1.2);
const MIDDLE: (Color32, f32) = (look::TEXT_STRONG, 2.4);
const PICKED: (Color32, f32) = (look::GOLD_VALUE, 2.0);

#[test]
fn each_key_item_has_a_line() {
    let market = dashboard(40, price);
    let mut screen = Screen::new(view(40));
    for (key, days) in [(Key::Num1, 7), (Key::Num2, 30), (Key::Num3, 90)] {
        screen.press(key);
        for picked in [None, Some(STEADY), Some(RISING), Some(WATCHED)] {
            match picked {
                Some(item) => screen.point(screen.cell(item, "Listed")),
                None => screen.point(Pos2::ZERO),
            }
            // The two furthest above normal and the two furthest below have a name, so they stand out
            let mut expected: Vec<_> = [GONE, DOUBTED, NEW, STEADY].map(|item| (THIN, item)).into();
            expected.extend([RISING, MANY, CHEAP, FALLING].map(|item| (NAMED, item)));
            let mut expected: Vec<_> = expected
                .into_iter()
                .map(|(style, item)| (style, line_of(&market, item, days)))
                .collect();
            expected.push((MIDDLE, middle_of(&market, days)));
            // Only the key items have a line
            if let Some(item) = picked.filter(|item| *item != WATCHED) {
                expected.push((PICKED, line_of(&market, item, days)));
            }
            let lines = screen.lines(days);
            assert_eq!(lines.len(), expected.len(), "{days}, {picked:?}");
            for (n, (line, (style, places))) in lines.iter().zip(expected).enumerate() {
                assert_eq!((line.0, line.1), style, "line {n}, {days}, {picked:?}");
                assert_same(&line.2, &places, &format!("line {n}, {days}, {picked:?}"));
            }
        }
    }
}

#[test]
fn the_lines_that_stand_out_have_their_names_beside_them() {
    let (soft, blue, coral) = (look::TEXT_SOFT, look::PRICE_BELOW, look::PRICE_ABOVE);
    let expected = |picked: u32| {
        let color = |item| {
            if item == picked {
                look::GOLD_VALUE
            } else {
                soft
            }
        };
        let item = |number: &str, shade, item| -> (String, Color32, String, Color32) {
            (number.into(), shade, name(item).into(), color(item))
        };
        let strong = look::TEXT_STRONG;
        let middle = ("0%".into(), soft, "Middle of all 8".into(), strong);
        let mut names = vec![
            item("+50%", coral, RISING),
            item("0%", soft, MANY),
            middle,
            item("−29%", blue, CHEAP),
            item("−50%", blue, FALLING),
        ];
        if picked == STEADY {
            names.insert(3, item("−1%", soft, STEADY));
        }
        names
    };
    let mut screen = Screen::new(view(40));
    assert_eq!(screen.names(), expected(0));
    for item in [STEADY, RISING, CHEAP] {
        screen.point(screen.cell(item, "Listed"));
        assert_eq!(screen.names(), expected(item));
    }
    // A name shows its line too
    let texts = screen.colors();
    let mut cheap = texts.iter().filter(|(text, ..)| text == name(CHEAP));
    screen.point(cheap.next().unwrap().1.center());
    assert_eq!(screen.names(), expected(CHEAP));
    // So does the row that the keyboard is on
    for item in [STEADY, CHEAP] {
        screen.tab_to(name(item));
        assert_eq!(screen.names(), expected(item));
    }
}

#[test]
fn an_arrow_shows_where_a_line_leaves_the_chart() {
    let mut screen = Screen::new(view(40));
    let muted = look::TEXT_MUTED;
    // From 0% a week ago to 50% above or below the day after. The scale ends at 30%.
    let there = |ago| vec![(ago, true, muted), (ago, false, muted)];
    let round =
        |(ago, is_up, color): (f32, bool, Color32)| ((ago * 100.0).round() / 100.0, is_up, color);
    let arrows =
        |screen: &Screen, days| -> Vec<_> { screen.arrows(days).into_iter().map(round).collect() };
    assert_eq!(arrows(&screen, 30), there(6.4));
    screen.press(Key::Num3);
    assert_eq!(arrows(&screen, 90), there(6.4));
    // Here it was outside all the time
    screen.press(Key::Num1);
    assert_eq!(arrows(&screen, 7), there(6.0));

    // The middle of them all has one too
    let falling = |_, ago| Some((1000 + 70 * ago, 100));
    screen.open(view_of(dashboard(40, falling)));
    let mut expected = vec![(5.86, false, muted); 4];
    expected.push((5.86, false, look::TEXT_STRONG));
    assert_eq!(arrows(&screen, 30), expected);
}

#[test]
fn the_space_between_the_middle_and_normal_is_blue_or_coral() {
    let mut screen = Screen::new(View::default());
    let falling: fn(i64) -> i64 = |ago| 1000 + 70 * ago;
    for price in [falling, |ago| 10_000 - 250 * ago] {
        let market = dashboard(40, |_, ago| Some((price(ago), 100)));
        let middle = middle_of(&market, 30);
        screen.open(view_of(market));
        let mut meshes = screen.in_chart().filter_map(|shape| match shape {
            Shape::Mesh(mesh) => Some(mesh),
            _ => None,
        });
        let mesh: &Mesh = meshes.next().unwrap();
        assert!(meshes.next().is_none());
        assert!(mesh.is_valid() && mesh.indices.len() % 3 == 0);
        let mut colors = [0; 2];
        for corner in &mesh.vertices {
            let (ago, percent) = screen.on_chart(30, corner.pos);
            // It's either on normal, or on the middle's line
            let day = middle.iter().find(|(day, _)| (day - ago).abs() < 0.01);
            let is_on_line = day.is_some_and(|(_, against)| (against - percent).abs() < 0.1);
            assert!(is_on_line || percent.abs() < 0.1, "{ago}: {percent}");
            if percent.abs() > 0.1 {
                let is_above = percent > 0.0;
                let color = [look::PRICE_BELOW, look::PRICE_ABOVE][usize::from(is_above)];
                assert_eq!(corner.color, color.gamma_multiply(look::WASH));
                colors[usize::from(is_above)] += 1;
            }
        }
        // It's there on all days, and has both colours
        let (left, right) = (mesh.calc_bounds().left(), mesh.calc_bounds().right());
        let sides = [left, right].map(|x| screen.on_chart(30, pos2(x, 0.0)).0.round());
        assert_eq!(sides, [29.0, 0.0]);
        assert!(colors[0] > 20 && colors[1] > 20, "{colors:?}");
    }
}

#[test]
fn a_chart_with_few_days_says_when_they_start() {
    let clock = Clock::stopped(NOW);
    let mut screen = Screen::new(View::default());
    for size in [BIG, SMALL] {
        screen.size = size;
        // Until day 7, the chart starts with the first one
        screen.open(view(6));
        assert!(!screen.has("Prices start on "));
        for days in [7, 10, 24, 27, 29, 40, 89, 90] {
            screen.open(view(days));
            for (key, shown) in [(Key::Num1, 7), (Key::Num2, 30), (Key::Num3, 90)] {
                screen.press(key);
                let words = format!(
                    "Prices start on {}",
                    clock.date((TODAY - days + 1) * DAY + DAY / 2)
                );
                let texts = screen.texts().into_iter();
                let mut places = texts.filter_map(|(text, place)| (text == words).then_some(place));
                let place = places.next();
                assert_eq!(place.is_some(), days < shown, "{days} of {shown}");
                assert_eq!((places.next(), screen.has(&words)), (None, days < shown));
                // It's before the lines, or else at the left side
                let Some(place) = place else {
                    continue;
                };
                let plot = screen.plot();
                let start = plot.right() - plot.width() * (days - 1) as f32 / (shown - 1) as f32;
                assert!(plot.contains_rect(place));
                assert!(screen.is_clear_around(&words), "{days} of {shown}");
                let is_before = (start - 12.0 - place.right()).abs() < 1.5;
                assert!(is_before || (place.left() - plot.left() - 8.0).abs() < 1.5);
                let has_room = start - plot.left() > place.width() + 22.0;
                assert!(is_before || !has_room, "{days} of {shown}");
            }
        }
    }
}

#[test]
fn the_days_are_under_the_chart() {
    let clock = Clock::stopped(NOW);
    let name = |ago| match ago {
        0 => "Today".into(),
        _ => clock.short_date((TODAY - ago) * DAY + DAY / 2),
    };
    let mut screen = Screen::new(View::default());
    for (days, key, shown, expected, is_empty) in [
        (40, Key::Num1, 7, vec![6, 5, 4, 3, 2, 1, 0], false),
        (40, Key::Num2, 30, vec![28, 21, 14, 7, 0], false),
        // The chart is wider than its prices
        (40, Key::Num3, 90, vec![28, 14, 0], true),
        (10, Key::Num2, 30, vec![7, 0], true),
        (400, Key::Num3, 90, vec![84, 70, 56, 42, 28, 14, 0], false),
        // The first few days fill it
        (4, Key::Num2, 4, vec![3, 2, 1, 0], false),
    ] {
        screen.open(view(days));
        screen.press(key);
        let expected: Vec<_> = expected.into_iter().map(|ago| (name(ago), ago)).collect();
        assert_eq!(screen.days(shown), expected, "{days} days");
        let start = clock.date((TODAY - days + 1) * DAY + DAY / 2);
        let has_start = screen.shows(&format!("Prices start on {start}"));
        assert_eq!(has_start, is_empty, "{days} days");
    }
}

#[test]
fn a_line_marks_the_day_that_the_user_is_on() {
    let mut screen = Screen::new(view(10));
    assert_eq!(screen.marked_day(30), None);
    let plot = screen.plot();
    // Before the first price, it's the day of the first one
    for (part, ago) in [(1.0, 0), (0.86, 4), (0.83, 5), (0.5, 9), (0.0, 9)] {
        let x = plot.left() + plot.width() * part;
        screen.point(pos2(x, plot.center().y));
        assert_eq!(screen.marked_day(30), Some(ago), "{part}");
    }
    screen.point(Pos2::ZERO);
    assert_eq!(screen.marked_day(30), None);

    screen.tab_to("Day on the chart");
    screen.press(Key::ArrowLeft);
    assert_eq!(screen.marked_day(30), Some(1));
    screen.press(Key::Tab);
    assert_eq!(screen.marked_day(30), None);
    let slider = screen.thing("Day on the chart");
    assert!(slider.value.starts_with("Today"));
}

#[test]
fn the_panels_are_where_the_design_has_them() {
    let mut screen = Screen::new(View::default());
    for (days, size, expected) in [
        (
            40,
            BIG,
            [
                [20.0, 64.0, 762.0, 336.0],
                [796.0, 64.0, 464.0, 336.0],
                [20.0, 414.0, 1240.0, 444.0],
            ],
        ),
        (
            40,
            SMALL,
            [
                [20.0, 64.0, 540.0, 256.0],
                [574.0, 64.0, 366.0, 256.0],
                [20.0, 334.0, 920.0, 264.0],
            ],
        ),
        (
            1,
            BIG,
            [
                [20.0, 64.0, 762.0, 136.0],
                [796.0, 64.0, 464.0, 136.0],
                [20.0, 214.0, 1240.0, 644.0],
            ],
        ),
    ] {
        screen.size = size;
        screen.open(view(days));
        assert_eq!(screen.panels(), expected, "{days} days, {size:?}");
    }
}

/// The texts beside each other at some height, from left to right, with their colours
pub fn beside(screen: &Screen, x: Rangef, y: f32) -> Vec<(String, Color32)> {
    let mut texts = screen.colors();
    texts.retain(|(_, place, _)| x.contains(place.left()) && place.y_range().contains(y));
    texts.sort_by(|(_, a, _), (_, b, _)| a.left().total_cmp(&b.left()));
    let texts = texts.into_iter().map(|(text, _, color)| (text, color));
    texts.collect()
}

#[test]
fn each_row_has_its_numbers_in_their_colours() {
    let (strong, text) = (look::TEXT_STRONG, look::TEXT);
    let (soft, muted) = (look::TEXT_SOFT, look::TEXT_MUTED);
    let (gold, blue) = (look::GOLD_VALUE, look::PRICE_BELOW);
    let mut screen = Screen::new(view(40));
    let row = |screen: &Screen, item| {
        let star = screen.star(item).unwrap();
        beside(screen, Rangef::new(20.0, 1260.0), star.center().y)
    };
    for (item, expected) in [
        (
            FALLING,
            &[
                ("Falling Leaf", strong),
                ("Falling", text),
                ("50g 00s", gold),
                ("50g 00s", soft),
                ("0%", soft),
                ("−50%", soft),
                ("400", soft),
            ] as &[_],
        ),
        (
            MANY,
            &[
                ("Many Buttons", strong),
                ("Many listed", text),
                ("30g 00s", gold),
                ("30g 00s", soft),
                ("0%", soft),
                ("0%", soft),
                // That's what the flag is about
                ("520", strong),
            ],
        ),
        (
            CHEAP,
            &[
                ("Cheap Trick", strong),
                ("5g 00s", gold),
                ("7g 00s", soft),
                ("−29%", blue),
                ("−29%", soft),
                ("100", soft),
            ],
        ),
        (
            GONE,
            &[
                ("Gone Fishing Rod", strong),
                ("None listed", text),
                ("Last 20g 00s", muted),
                ("20g 00s", soft),
                ("0", soft),
            ],
        ),
        (UNSEEN, &[("Unseen Dagger", strong), ("0 of 7 days", text)]),
    ] {
        let expected = expected
            .iter()
            .map(|(text, color)| (text.to_string(), *color));
        assert_eq!(row(&screen, item), expected.collect::<Vec<_>>());
    }

    // While there are no flags yet, the price says that nobody is selling it
    screen.open(view(6));
    let texts = row(&screen, GONE);
    assert_eq!(texts[1], ("None listed".into(), muted));
    // On the first day, there's nothing to say about the columns that start later
    screen.open(view(1));
    let texts = row(&screen, CHEAP);
    assert_eq!(texts.last(), Some(&("100".into(), soft)));
    let prices: Vec<_> = texts
        .iter()
        .filter(|(text, _)| text.contains('g'))
        .collect();
    assert_eq!(prices, [&("5g 00s".to_string(), gold)]);
    let later = screen
        .colors()
        .into_iter()
        .filter(|(text, ..)| text == "From day 2");
    let later: Vec<_> = later.map(|(_, place, _)| place.center()).collect();
    // Both the watchlist and the busiest items say it
    assert_eq!(later.len(), 2);
    screen.point(later[1] + vec2(0.0, 40.0));
    assert_eq!(screen.details(), "");
}

#[test]
fn each_signal_has_its_number_in_the_list() {
    let (strong, text) = (look::TEXT_STRONG, look::TEXT);
    let (gold, muted) = (look::GOLD_VALUE, look::TEXT_MUTED);
    let gone_since = |last: i64| {
        let price = move |item, ago| match item {
            GONE if ago < last => None,
            GONE => Some((200_000, 90)),
            _ => price(item, ago),
        };
        view_of(dashboard(40, price))
    };
    let none_listed = |number: &'static str, unit| {
        let mut texts = vec![
            ("None listed", text),
            ("Gone Fishing Rod", strong),
            ("Last 20g 00s", muted),
        ];
        texts.extend((!number.is_empty()).then_some((number, strong)));
        texts.push((unit, muted));
        texts
    };
    let signal = |flag, item, price, number, unit| {
        let item = (name(item), strong);
        vec![
            (flag, text),
            item,
            (price, gold),
            (number, strong),
            (unit, muted),
        ]
    };
    let mut screen = Screen::new(View::default());
    for (view, item, expected) in [
        (view(40), GONE, none_listed("2", "days ago")),
        (gone_since(1), GONE, none_listed("1", "day ago")),
        (gone_since(0), GONE, none_listed("", "today")),
        (
            view(40),
            FALLING,
            signal("Falling", FALLING, "50g 00s", "−50%", "in 7 days"),
        ),
        (
            view(40),
            RISING,
            signal("Rising", RISING, "90g 00s", "+50%", "in 7 days"),
        ),
        (
            view(40),
            MANY,
            signal("Many listed", MANY, "30g 00s", "5.2×", "usual"),
        ),
    ] {
        screen.open(view);
        let texts = screen.colors().into_iter();
        let mut names = texts.filter(|(text, place, _)| text == name(item) && place.left() > 796.0);
        let at = names.next().unwrap().1.center();
        let expected = expected
            .iter()
            .map(|(text, color)| (text.to_string(), *color));
        let row = beside(&screen, Rangef::new(796.0, 1260.0), at.y);
        assert_eq!(row, expected.collect::<Vec<_>>());
        // It shows the item's line too
        screen.point(at);
        let golden = |screen: &Screen| {
            let lines = screen.lines(30);
            lines.last().map(|(color, ..)| *color) == Some(look::GOLD_VALUE)
        };
        assert!(golden(&screen), "{}", name(item));
        screen.point(Pos2::ZERO);
        assert!(!golden(&screen));
        screen.tab_to(&format!("{}. ", name(item)));
        assert!(golden(&screen), "{}", name(item));
        assert!(screen.details().contains(", "));
    }
}

#[test]
fn a_bar_shows_how_far_a_price_is_from_fair() {
    // What each item costs today, when its fair price is 1000. A bar is full at 50%.
    let bars = [
        (FALLING, 200, -51.0, look::PRICE_BELOW),
        (RISING, 500, -51.0, look::PRICE_BELOW),
        (MANY, 750, -25.5, look::PRICE_BELOW),
        (DOUBTED, 1000, 0.0, look::TEXT_SOFT),
        (NEW, 1050, 5.1, look::TEXT_SOFT),
        (STEADY, 1250, 25.5, look::PRICE_ABOVE),
        (CHEAP, 3000, 51.0, look::PRICE_ABOVE),
    ];
    let price = |item, ago| {
        let today = bars.iter().find(|(id, ..)| *id == item)?.1;
        Some((if ago == 0 { today } else { 1000 }, 100))
    };
    let screen = Screen::new(view_of(dashboard(40, price)));
    for (item, price, length, color) in bars {
        let y = screen.star(item).unwrap().center().y;
        let rects = screen
            .shapes()
            .into_iter()
            .filter_map(|(_, shape)| match shape {
                Shape::Rect(rect) if (rect.rect.center().y - y).abs() < 2.0 => Some(rect),
                _ => None,
            });
        let rects: Vec<_> = rects.collect();
        // The line that the bar starts at is higher
        let middle = rects.iter().find(|rect| rect.rect.height() == 12.0);
        let middle = middle.unwrap().rect.left();
        let bar = rects.iter().find(|rect| rect.rect.height() == 8.0).unwrap();
        let (left, right) = (bar.rect.left() - middle, bar.rect.right() - middle);
        let found = if length < 0.0 { left } else { right };
        assert!((found - length).abs() < 1.1, "{length}: {left} to {right}");
        assert!((right - left - length.abs()).abs() < 0.1);
        assert_eq!(bar.fill, color, "{length}");
        let change = crate::words::change(price / 10 - 100);
        let row = beside(&screen, Rangef::new(20.0, 1260.0), y);
        assert!(row.contains(&(change, color)), "{row:?}");
    }
}

#[test]
fn a_very_long_number_is_there_without_its_bar() {
    let mut screen = Screen::new(View::default());
    // How many times its fair price an item costs today
    for (times, has_bar) in [(2, true), (10, true), (11, false), (12_000, false)] {
        for size in [BIG, SMALL] {
            screen.size = size;
            let price = |_, ago| Some((if ago == 0 { 1000 * times } else { 1000 }, 100));
            screen.open(view_of(dashboard(40, price)));
            let row = screen.star(STEADY).unwrap();
            let words = crate::words::change((times - 1) * 100);
            let mut texts = screen.texts().into_iter();
            let is_it = |(text, place): &(String, Rect)| {
                *text == words && row.y_range().contains(place.center().y)
            };
            let number = texts.find(is_it).unwrap().1;
            let mut shapes = screen.shapes().into_iter();
            let bar = shapes.find_map(|(_, shape)| match shape {
                Shape::Rect(bar) => (bar.rect.height() == 8.0
                    && row.y_range().contains(bar.rect.center().y))
                .then_some(bar.rect),
                _ => None,
            });
            assert_eq!(bar.is_some(), has_bar, "{words}, {size:?}");
            assert!(
                bar.is_none_or(|bar| bar.right() + 3.0 < number.left()),
                "{words}"
            );
        }
    }
}

#[test]
fn a_step_that_is_done_has_a_tick() {
    let mut screen = Screen::new(View::default());
    for (is_installed, is_left_out) in [(false, false), (true, false), (true, true)] {
        let addons = [Source::ForeverTrading].into_iter();
        let status = Status {
            game: found(),
            installed: addons.clone().filter(|_| is_installed).collect(),
            ..Status::default()
        };
        let settings = Settings {
            left_out: addons.filter(|_| is_left_out).collect(),
            ..Settings::default()
        };
        screen.open(View {
            status,
            settings: Some(settings),
            ..View::default()
        });
        let steps = [
            "ForeverTrading is installed.",
            "Install ForeverTrading.",
            "Tick ForeverTrading in Settings.",
            "Open the auction house in the game and let it scan.",
            "Type /reload, or log out.",
        ];
        let steps = steps.into_iter().filter(|words| screen.has(words));
        for (n, words) in steps.enumerate() {
            let row = screen.thing(words).rect;
            let place =
                Rect::from_center_size(row.left_center() + vec2(11.0, 0.0), vec2(22.0, 22.0));
            let is_done = n == 0 && is_installed && !is_left_out;
            let shapes = screen.shapes();
            let line = shapes.iter().find_map(|(_, shape)| match shape {
                Shape::Rect(step) if step.rect == place => Some(step.stroke),
                _ => None,
            });
            let color = if is_done {
                look::GOLD
            } else {
                look::CONTROL_BORDER
            };
            assert_eq!(line, Some(Stroke::new(1.0, color)), "{words}");
            let has_tick = shapes.iter().any(|(_, shape)| match shape {
                Shape::Path(tick) => {
                    let color = ColorMode::Solid(look::GOLD_VALUE);
                    tick.stroke.color == color && place.contains_rect(shape.visual_bounding_rect())
                }
                _ => false,
            });
            assert_eq!(has_tick, is_done, "{words}");
            let number = beside(&screen, place.x_range(), place.center().y);
            let expected = [(format!("{}", n + 1), look::GOLD_VALUE)];
            assert_eq!(number, if is_done { &[] } else { &expected[..] });
        }
    }
}

#[test]
fn the_small_charts_go_up_and_down_with_the_price() {
    let market = dashboard(40, price);
    let mut screen = Screen::new(view(40));
    for (key, days) in [(Key::Num1, 7), (Key::Num2, 30), (Key::Num3, 40)] {
        screen.press(key);
        for item in [STEADY, FALLING, RISING, NEW] {
            let row = screen.star(item).unwrap();
            let shapes = screen.shapes().into_iter();
            let mut lines = shapes.filter_map(|(_, shape)| match shape {
                Shape::Path(path) if !path.closed && path.stroke.width == 1.4 => {
                    let is_in_row = |at: &Pos2| row.y_range().contains(at.y);
                    path.points.iter().all(is_in_row).then_some(&path.points)
                }
                _ => None,
            });
            let line = lines.next().unwrap();
            let prices = market.items.iter().find(|other| other.id == item).unwrap();
            let prices = (0..days).rev().filter_map(|ago| prices.on(TODAY - ago));
            let prices: Vec<_> = prices.map(|price| price.price).collect();
            assert_eq!(line.len(), prices.len(), "{days}, {}", name(item));
            for (points, prices) in line.windows(2).zip(prices.windows(2)) {
                assert!(points[0].x < points[1].x);
                // Higher on the screen is a smaller number
                let is_up = points[1].y.total_cmp(&points[0].y);
                assert_eq!(is_up, prices[0].cmp(&prices[1]), "{}", name(item));
            }
        }
    }
}

#[test]
fn a_full_star_means_that_an_item_is_watched() {
    let screen = Screen::new(view(40));
    for (item, is_watched) in [(STEADY, true), (UNSEEN, true), (FALLING, false)] {
        let star = screen.star(item).unwrap();
        assert_eq!(screen.has_full_star(star), is_watched, "{}", name(item));
    }
}

/// Only what's in a panel says how high it is, so the panel is made after that, but painted before it.
#[test]
fn nothing_is_painted_over_a_text() {
    in_every_state(BIG, 1.0, |screen, _| {
        // A menu is over the page
        if !screen.on_top().is_empty() {
            return;
        }
        let shapes = screen.shapes();
        for (n, painted) in shapes.iter().enumerate() {
            let Some((text, place)) = text_in(painted) else {
                continue;
            };
            let is_over_it = |(clip, shape): &(Rect, &Shape)| match shape {
                Shape::Rect(face) => {
                    let face_place = face.rect.intersect(*clip);
                    face.fill.is_opaque() && face_place.contains(place.center())
                }
                _ => false,
            };
            assert!(!shapes[n + 1..].iter().any(is_over_it), "{text:?}");
        }
    });
}

#[test]
fn what_went_wrong_has_a_sign_and_is_said_at_once() {
    let check = |screen: &Screen, words: &str| {
        let warning = screen.thing(words);
        let (role, live) = (warning.role, warning.live);
        assert_eq!(
            (role, live),
            (Role::Alert, Some(Live::Assertive)),
            "{words}"
        );
        let middle = warning.rect.left_top() + vec2(-19.0, 11.0);
        let place = Rect::from_center_size(middle, Vec2::splat(18.0));
        let signs = screen
            .shapes()
            .into_iter()
            .filter(|(_, shape)| match shape {
                Shape::Path(path) => {
                    let is_gold = path.stroke.color == ColorMode::Solid(look::GOLD);
                    path.closed && is_gold && place.contains_rect(shape.visual_bounding_rect())
                }
                _ => false,
            });
        assert_eq!(signs.count(), 1, "{words}");
    };
    let mut screen = Screen::new(settings::without_source(view(40)));
    screen.go_to(Tab::Settings);
    check(&screen, "No source is on, so prices won’t update.");
    screen.answer(Answer::WrongFolder);
    check(&screen, WRONG_FOLDER);

    screen.go_to(Tab::Privacy);
    let why = String::from("the drive is full");
    let (folder, is_in_use) = (Some("C:/Made up".into()), true);
    let to = [
        (folder, "Couldn’t save the copy in Made up. "),
        (None, "Couldn’t read your saved data. "),
    ];
    for (folder, words) in to {
        let why = why.clone();
        screen.answer(Answer::NotCopied { folder, why });
        check(&screen, words);
    }
    screen.answer(Answer::NotDeleted { is_in_use, why });
    check(&screen, "Couldn’t delete the app’s file. ");

    screen.open(settings::empty(Game::Missing));
    screen.answer(Answer::WrongFolder);
    check(&screen, WRONG_FOLDER);
}

#[test]
fn an_arrow_shows_how_the_table_is_sorted() {
    let mut screen = Screen::new(view(40));
    let arrow = |screen: &Screen, column: &str| {
        let head = screen.thing(column).rect;
        let shapes = screen.shapes().into_iter();
        let mut arrows = shapes.filter_map(|(_, shape)| match shape {
            Shape::Path(path)
                if path.closed && head.contains_rect(shape.visual_bounding_rect()) =>
            {
                let [tip, a, _] = path.points[..] else {
                    return None;
                };
                Some((tip.y < a.y, path.fill))
            }
            _ => None,
        });
        arrows.next()
    };
    for (column, is_upwards) in [("Price", false), ("Item", true), ("Listed", false)] {
        assert_eq!(arrow(&screen, column), None);
        // Under the pointer, it says what a click does
        screen.point(screen.thing(column).rect.center());
        assert_eq!(arrow(&screen, column), Some((is_upwards, look::TEXT_MUTED)));
        screen.click_on(column);
        assert_eq!(arrow(&screen, column), Some((is_upwards, look::GOLD_VALUE)));
        screen.click_on(column);
        assert_eq!(
            arrow(&screen, column),
            Some((!is_upwards, look::GOLD_VALUE))
        );
        screen.click_on(column);
        screen.point(Pos2::ZERO);
    }
}

#[test]
fn below_is_blue_and_above_is_coral() {
    let (strong, soft) = (look::TEXT_STRONG, look::TEXT_SOFT);
    let (blue, coral) = (look::PRICE_BELOW, look::PRICE_ABOVE);
    for (percent, color, strong_color) in [
        (-50, blue, blue),
        (-6, blue, blue),
        (-5, soft, strong),
        (0, soft, strong),
        (5, soft, strong),
        (6, coral, coral),
        (200, coral, coral),
    ] {
        assert_eq!(facts::shade(percent), color, "{percent}");
        assert_eq!(facts::strong_shade(percent), strong_color, "{percent}");
    }

    let mut screen = Screen::new(View::default());
    let falling: fn(i64) -> i64 = |ago| 1000 + 70 * ago;
    for (price, middle, color) in [
        (falling, "−50%", blue),
        (|ago| 10_000 - 250 * ago, "+57%", coral),
        (|_| 1000, "0%", strong),
    ] {
        screen.open(view_of(dashboard(40, |_, ago| Some((price(ago), 100)))));
        for (label, color) in [
            ("Middle of all 8", color),
            ("7 days ago", strong),
            ("Below normal", blue),
            ("Within 5%", strong),
            ("Above normal", coral),
        ] {
            let figure = screen.thing(label);
            let number = figure.name.rsplit_once(": ").unwrap().1;
            assert_eq!(
                screen.color(figure.rect, number),
                color,
                "{label}, {middle}"
            );
        }
        assert!(screen.thing("Middle of all 8").name.ends_with(middle));
    }
}
