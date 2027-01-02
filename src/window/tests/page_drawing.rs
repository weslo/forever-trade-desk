//! What an item's page paints besides its words: the chart, the gauges, the price levels and the panels

use eframe::egui::epaint::{CircleShape, ColorMode, PathShape, RectShape};

use super::drawing::beside;
use super::item_page::{falling, item_in, levels, with, with_a_gap};
use super::settings::{NONE, flagged_by};
use super::*;
use crate::fair_price;
use crate::words::{change, count, money};

/// How far the days are under the chart
const DAYS_HEIGHT: f32 = 24.0;

/// A day, counted back from today, and a price in copper
type Price = (f32, f64);

/// A bar with a mark on it
#[derive(Debug, PartialEq)]
struct Gauge {
    /// Where it has another colour: from one part of it to another
    zones: Vec<(f32, f32, Color32)>,
    /// Where the line in it is, and the mark
    middle: f32,
    mark: Option<f32>,
}

/// How much copper a text says, such as "2g 07s"
fn copper(words: &str) -> Option<i64> {
    let parts = words.split(' ').map(|part| {
        let (number, coin) = part.split_at_checked(part.len().checked_sub(1)?)?;
        let worth = match coin {
            "g" => 10_000,
            "s" => 100,
            "c" => 1,
            _ => return None,
        };
        Some(number.replace(',', "").parse::<i64>().ok()? * worth)
    });
    parts.sum()
}

impl Screen {
    pub fn rects(&self) -> Vec<&RectShape> {
        let shapes = self.shapes().into_iter();
        let rects = shapes.filter_map(|(_, shape)| match shape {
            Shape::Rect(rect) => Some(rect),
            _ => None,
        });
        rects.collect()
    }

    /// The chart of an item's page: the prices, and under them how many were listed
    fn chart(&self) -> Rect {
        let chart = self.thing("Day on the chart").rect.shrink2(vec2(6.0, 0.0));
        chart.with_max_y(chart.bottom() - DAYS_HEIGHT)
    }

    /// The lines behind the chart: how high each is, and its price
    fn ticks(&self) -> Vec<(f32, i64)> {
        let chart = self.chart();
        let texts = self.texts();
        let lines = self
            .rects()
            .into_iter()
            .filter(|line| line.fill == look::ROW_LINE && line.rect.x_range() == chart.x_range());
        let ticks = lines.map(|line| {
            let y = line.rect.center().y;
            let mut prices = texts.iter().filter(|(_, place)| {
                place.y_range().contains(y)
                    && (chart.left() - 12.0..chart.left()).contains(&place.right())
            });
            (y, copper(&prices.next().unwrap().0).unwrap())
        });
        ticks.collect()
    }

    /// Says what a place on the chart means, if it shows this many days.
    fn reader(&self, days: i64) -> impl Fn(Pos2) -> Price + use<> {
        let (chart, ticks) = (self.chart(), self.ticks());
        let (&(y, price), &(y2, price2)) = (ticks.first().unwrap(), ticks.last().unwrap());
        let of_one = (price2 - price) as f64 / f64::from(y2 - y);
        move |at| {
            let ago = (chart.right() - at.x) / chart.width() * (days - 1) as f32;
            (ago, price as f64 + of_one * f64::from(at.y - y))
        }
    }

    fn priced(&self, days: i64, at: Pos2) -> Price {
        self.reader(days)(at)
    }

    /// The thick line with the item's prices
    fn price_line(&self, days: i64) -> Vec<Price> {
        let mut lines = self
            .shapes()
            .into_iter()
            .filter_map(|(_, shape)| match shape {
                Shape::Path(PathShape {
                    points,
                    closed: false,
                    stroke,
                    ..
                }) if stroke.width == 2.4 => {
                    assert_eq!(stroke.color, ColorMode::Solid(look::TEXT_STRONG));
                    Some(points)
                }
                _ => None,
            });
        let line = lines.next().unwrap();
        assert!(lines.next().is_none());
        line.iter().copied().map(self.reader(days)).collect()
    }

    /// Both ends of each dash in the line with the fair prices
    fn dashes(&self, days: i64) -> Vec<[Price; 2]> {
        let (chart, reader) = (self.chart(), self.reader(days));
        let shapes = self.shapes().into_iter();
        let dashes = shapes.filter_map(|(_, shape)| match shape {
            Shape::LineSegment { points, stroke } if chart.expand(1.0).contains(points[0]) => {
                assert_eq!(*stroke, Stroke::new(1.5, look::TEXT_MUTED));
                Some(points.map(&reader))
            }
            _ => None,
        });
        dashes.collect()
    }

    /// The dots on the chart
    fn dots(&self) -> Vec<&CircleShape> {
        let chart = self.chart();
        let shapes = self.shapes().into_iter();
        let dots = shapes.filter_map(|(_, shape)| match shape {
            Shape::Circle(dot) if chart.expand(5.0).contains(dot.center) => Some(dot),
            _ => None,
        });
        dots.collect()
    }

    /// The bars under the chart: how many days ago, and how large each is
    fn bars(&self, days: i64) -> Vec<(f32, Vec2)> {
        let chart = self.chart();
        let bars = self.rects().into_iter().filter(|bar| {
            let is_on_ground = (bar.rect.bottom() - chart.bottom()).abs() < 0.01;
            bar.fill == look::OUTLINE && is_on_ground && bar.rect.width() > 1.5
        });
        let bars = bars.map(|bar| {
            let ago = (chart.right() - bar.rect.center().x) / chart.width() * (days - 1) as f32;
            (ago, bar.rect.size())
        });
        bars.collect()
    }

    /// Where the three gauges are
    fn tracks(&self) -> Vec<Rect> {
        let rects = self.rects().into_iter();
        let tracks = rects.filter(|rect| rect.fill == look::LINE && rect.rect.height() == 8.0);
        tracks.map(|track| track.rect).collect()
    }

    fn gauges(&self) -> Vec<Gauge> {
        let rects = self.rects();
        let gauges = self.tracks().into_iter().map(|track| {
            let part = |x: f32| (x - track.left()) / track.width();
            let inside = || {
                rects
                    .iter()
                    .filter(|rect| track.expand2(vec2(0.1, 5.0)).contains_rect(rect.rect))
            };
            let is_zone = |color: Color32| [look::CONTROL_BORDER, look::TEXT_SOFT].contains(&color);
            let zones = inside().filter(|zone| is_zone(zone.fill));
            let zones = zones.map(|zone| {
                assert_eq!(zone.rect.y_range(), track.y_range());
                (part(zone.rect.left()), part(zone.rect.right()), zone.fill)
            });
            let middle = inside().find(|line| line.fill == look::TEXT_MUTED).unwrap();
            assert_eq!(middle.rect.size(), vec2(1.0, 8.0));
            let mark = inside().find(|mark| mark.fill == look::TEXT_STRONG);
            let mark = mark.map(|mark| {
                assert_eq!(mark.rect.size(), vec2(3.0, 16.0));
                part(mark.rect.center().x)
            });
            Gauge {
                zones: zones.collect(),
                middle: part(middle.rect.center().x),
                mark,
            }
        });
        gauges.collect()
    }
}

/// An item's prices, each with its day, counted back from today
fn prices(item: &Item) -> Vec<(i64, i64)> {
    let prices = item.daily.iter();
    prices
        .map(|price| (TODAY - price.day(), price.price))
        .collect()
}

fn item(view: &View, id: u32) -> &Item {
    view.item(id).unwrap()
}

/// An item that cost 50g, and 120g on some of the days, which are counted back from today
fn dear_on(days: std::ops::RangeInclusive<i64>) -> View {
    with(40, STEADY, |item| {
        for price in &mut item.daily {
            let is_dear = days.contains(&(TODAY - price.day()));
            price.price = if is_dear { 1_200_000 } else { 500_000 };
        }
        item.numbers = Numbers::new(item.now.as_ref().unwrap(), &item.daily);
    })
}

/// Compares places on the chart, except for how exactly a screen can show them.
fn assert_same(found: &[Price], expected: &[Price], what: &str) {
    let most = expected.iter().map(|(_, price)| *price).fold(0.0, f64::max);
    let is_close = |((ago, price), (day, other)): (&Price, &Price)| {
        (ago - day).abs() < 0.01 && (price - other).abs() < most / 1000.0
    };
    let is_same = found.len() == expected.len() && found.iter().zip(expected).all(is_close);
    assert!(is_same, "{what}: {found:?}, not {expected:?}");
}

/// The days that the keys 1, 2 and 3 show
const VIEWS: [(Key, i64); 3] = [(Key::Num1, 7), (Key::Num2, 30), (Key::Num3, 90)];

#[test]
fn the_line_has_the_price_of_each_day() {
    let mut screen = Screen::new(View::default());
    for size in [BIG, SMALL] {
        screen.size = size;
        for view in [view(40), with_a_gap(STEADY, 3..=6), view(400), view(2)] {
            for id in FALLING..=WATCHED {
                screen.open(view.clone());
                screen.open_page(id);
                let prices = prices(item(&view, id));
                if prices.is_empty() {
                    continue;
                }
                for (key, days) in VIEWS {
                    screen.press(key);
                    // On a day without a price, it stays the same. It ends with the last one.
                    let (first, last) = (prices[0].0, prices.last().unwrap().0);
                    let expected = (last..days).rev().filter(|ago| *ago <= first).map(|day| {
                        let mut before = prices.iter().rev().filter(|(ago, _)| *ago >= day);
                        (day as f32, before.next().unwrap().1 as f64)
                    });
                    let expected: Vec<_> = expected.collect();
                    let what = format!("{}, {days} days, {size:?}", name(id));
                    assert_same(&screen.price_line(days), &expected, &what);

                    // A gold dot is the price now. Nobody sells the item if it's open.
                    let dots = screen.dots();
                    assert_eq!(dots.len(), 1, "{what}");
                    let end = screen.priced(days, dots[0].center);
                    assert_same(&[end], &expected[expected.len() - 1..], &what);
                    let (fill, edge) = if id == GONE {
                        (look::PANEL, Stroke::new(2.0, look::TEXT_STRONG))
                    } else {
                        (look::GOLD_VALUE, Stroke::NONE)
                    };
                    assert_eq!((dots[0].fill, dots[0].stroke), (fill, edge), "{what}");
                }
            }
        }
    }
}

#[test]
fn the_dashed_line_has_the_fair_price_of_each_day() {
    let mut screen = Screen::new(View::default());
    for (view, id) in [
        (view(40), FALLING),
        (view(40), RISING),
        (view(40), GONE),
        (view(40), NEW),
        (with_a_gap(STEADY, 3..=6), STEADY),
        // After this one, there's no fair price for a day
        (with_a_gap(STEADY, 4..=15), STEADY),
        // Over 7 days, it starts higher than all that the item cost then
        (dear_on(7..=9), STEADY),
    ] {
        screen.open(view.clone());
        screen.open_page(id);
        let prices: Vec<_> = prices(item(&view, id))
            .into_iter()
            .map(|(ago, price)| (-ago, price))
            .collect();
        // On a day without a price, it stays the same too
        let fair = |ago: i64| {
            let day = prices.iter().rev().find(|(day, _)| *day <= -ago)?.0;
            fair_price::on(day, &prices).map(|fair| fair as f64)
        };
        let most = prices.iter().map(|(_, price)| *price).max().unwrap() as f64;
        for (key, days) in VIEWS {
            screen.press(key);
            let mut is_covered = BTreeSet::new();
            for dash in screen.dashes(days) {
                for (ago, price) in dash {
                    // Between two days, it's between their fair prices
                    let after = (ago + 0.005).floor();
                    let part = (ago - after).max(0.0);
                    let now = fair(after as i64);
                    // Right at a day, it doesn't matter if the one before has none
                    let before = fair(after as i64 + 1).or(now.filter(|_| part < 0.01));
                    let (Some(now), Some(before)) = (now, before) else {
                        panic!("{}: a dash without a fair price, {ago} days ago", name(id));
                    };
                    let expected = now + (before - now) * f64::from(part);
                    let is_close = (price - expected).abs() < most / 200.0;
                    assert!(is_close, "{}, {ago}: {price}, not {expected}", name(id));
                    is_covered.insert(after as i64);
                }
            }
            // It's there wherever two days have one
            let last = -prices.last().unwrap().0;
            let both =
                (last..days - 1).filter(|ago| fair(*ago).is_some() && fair(ago + 1).is_some());
            let both: BTreeSet<_> = both.collect();
            is_covered.retain(|ago| both.contains(ago));
            assert_eq!(is_covered, both, "{}, {days} days", name(id));
        }
    }
}

#[test]
fn a_line_marks_the_normal_price() {
    let mut screen = Screen::new(View::default());
    for (view, id, normal) in [
        (view(40), FALLING, Some(1_000_000)),
        (view(40), GONE, Some(200_000)),
        // The middle of the last 30 days, from 8g 00s to 9g 16s
        (view(40), STEADY, Some(80_580)),
        // Over 7 days, it's higher than all that the item cost then
        (dear_on(10..=29), STEADY, Some(1_200_000)),
        (view(1), STEADY, None),
    ] {
        screen.open(view);
        screen.open_page(id);
        for (key, days) in VIEWS {
            screen.press(key);
            let chart = screen.chart();
            let lines = screen.rects().into_iter().filter(|line| {
                let is_across = line.rect.x_range() == chart.x_range() && line.rect.height() == 1.0;
                is_across && line.fill == look::OUTLINE
            });
            let lines: Vec<_> = lines.map(|line| line.rect.center()).collect();
            assert_eq!(lines.len(), usize::from(normal.is_some()), "{}", name(id));
            for (line, normal) in lines.into_iter().zip(normal) {
                assert!(chart.contains(line), "{}, {days} days", name(id));
                let (price, normal) = (screen.priced(days, line).1, f64::from(normal));
                let is_close = (price - normal).abs() < normal / 200.0;
                assert!(is_close, "{price}, not {normal}");
            }
        }
    }
}

#[test]
fn the_bars_show_how_many_were_listed() {
    let mut screen = Screen::new(View::default());
    for (size, highest) in [(BIG, 52.0), (SMALL, 44.0)] {
        screen.size = size;
        for (view, id) in [
            (view(40), FALLING),
            (view(40), MANY),
            (view(40), GONE),
            (with_a_gap(STEADY, 3..=6), STEADY),
            (view(1), CHEAP),
            (view(40), WATCHED),
        ] {
            screen.open(view.clone());
            screen.open_page(id);
            for (key, days) in VIEWS {
                screen.press(key);
                let daily = item(&view, id).daily.iter();
                let listed = daily.filter_map(|price| {
                    let ago = TODAY - price.day();
                    Some((ago, price.quantity.filter(|_| ago < days)?))
                });
                let listed: Vec<_> = listed.collect();
                let most = listed.iter().map(|(_, listed)| *listed).max().unwrap();
                let bars = screen.bars(days);
                let what = format!("{}, {days} days, {size:?}", name(id));
                assert_eq!(bars.len(), listed.len(), "{what}");
                // There's room between them
                let chart = screen.chart();
                let width = (chart.width() / (days - 1) as f32 * 0.66).min(14.0);
                for ((ago, found), (day, listed)) in bars.into_iter().zip(listed) {
                    assert!((ago - day as f32).abs() < 0.01, "{what}: {ago}, not {day}");
                    let size = vec2(width, highest * listed as f32 / most as f32);
                    assert!(
                        (found - size).length() < 0.01,
                        "{what}: {found}, not {size}"
                    );
                }
                // The number beside them is how many the highest one means
                let at = pos2(chart.left() - 9.0, chart.bottom() - highest);
                let mut texts = screen.texts().into_iter();
                let number = texts.find(|(_, place)| {
                    place.y_range().contains(at.y) && (place.right() - at.x).abs() < 3.0
                });
                assert_eq!(number.unwrap().0, count(most), "{what}");
            }
        }
    }
}

#[test]
fn the_lines_have_their_names_and_prices_beside_them() {
    let (soft, gold) = (look::TEXT_SOFT, look::GOLD_VALUE);
    let mut screen = Screen::new(View::default());
    for (view, id, expected) in [
        (
            view(40),
            FALLING,
            vec![
                ("Normal 100g", soft),
                ("Fair 50g 00s", soft),
                ("Now 50g 00s", gold),
            ],
        ),
        (
            view(40),
            CHEAP,
            vec![
                ("Normal 7g 00s", soft),
                ("Fair 7g 00s", soft),
                ("Now 5g 00s", gold),
            ],
        ),
        (
            view(40),
            RISING,
            vec![
                ("Fair 90g 00s", soft),
                ("Now 90g 00s", gold),
                ("Normal 60g 00s", soft),
            ],
        ),
        // Nobody sells it now
        (
            view(40),
            GONE,
            vec![
                ("Normal 20g 00s", soft),
                ("Fair 20g 00s", soft),
                ("Last 20g 00s", soft),
            ],
        ),
        (view(1), CHEAP, vec![("Now 5g 00s", gold)]),
    ] {
        for size in [BIG, SMALL] {
            screen.size = size;
            screen.open(view.clone());
            screen.open_page(id);
            let chart = screen.chart();
            let mut names = screen.colors();
            names.retain(|(_, place, _)| {
                let is_beside = (place.left() - chart.right() - 12.0).abs() < 2.0;
                is_beside && chart.y_range().expand(6.0).contains(place.center().y)
            });
            names.sort_by(|(_, a, _), (_, b, _)| a.top().total_cmp(&b.top()));
            let found: Vec<_> = names
                .iter()
                .map(|(text, _, color)| (&**text, *color))
                .collect();
            assert_eq!(found, expected, "{}", name(id));
            // Each is as high as its line, or as close as the others let it be
            let highest = screen.thing("Daily price").rect.bottom();
            for (text, place, _) in &names {
                assert!(
                    place.top() > highest && place.bottom() < chart.bottom(),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn the_user_can_look_at_each_day() {
    let clock = Clock::stopped(NOW);
    let day = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let scan = format!("ForeverTrading at {}, 12 minutes ago", clock.time(SCANNED));
    let undermine = "Undermine, busiest hour that day";
    let mut screen = Screen::new(view(40));
    screen.open_page(FALLING);
    let slider = screen.tab_to("Day on the chart");
    // A line marks the day, down to the bars
    let check_mark = |screen: &Screen, ago: i64| {
        let chart = screen.chart();
        let mut lines = screen.rects().into_iter().filter(|line| {
            line.fill == look::OUTLINE
                && line.rect.width() == 1.0
                && line.rect.y_range() == chart.y_range()
        });
        let at = screen.priced(30, lines.next().unwrap().rect.left_top());
        assert!((at.0 - ago as f32).abs() < 0.01 && lines.next().is_none());
    };
    let today =
        format!("50g 00s today, Fair price: 50g 00s, Compared to fair: 0%, Listed: 400, {scan}");
    for (key, presses, ago, expected) in [
        (Key::ArrowRight, 1, 0, today.clone()),
        (
            Key::ArrowLeft,
            1,
            1,
            format!(
                "50g 00s on {}, Fair price: 50g 00s, Compared to fair: 0%, Listed: 100, {undermine}",
                day(1)
            ),
        ),
        (
            Key::ArrowLeft,
            6,
            7,
            format!(
                "100g on {}, Fair price: 100g, Compared to fair: 0%, Listed: 100, {undermine}",
                day(7)
            ),
        ),
        // The fair price is from the days before
        (
            Key::ArrowRight,
            1,
            6,
            format!(
                "50g 00s on {}, Fair price: 100g, Compared to fair: −50%, Listed: 100, {undermine}",
                day(6)
            ),
        ),
        (
            Key::ArrowLeft,
            50,
            29,
            format!(
                "100g on {}, Fair price: 100g, Compared to fair: 0%, Listed: 100, {undermine}",
                day(29)
            ),
        ),
        (Key::ArrowRight, 50, 0, today),
    ] {
        for _ in 0..presses {
            screen.press(key);
        }
        assert_eq!(screen.details(), expected);
        // A screen reader says the same
        let heard = screen.thing("Day on the chart").value.replace(". ", ", ");
        assert_eq!(heard, expected.replace(". ", ", "));
        check_mark(&screen, ago);
        // The details are under it, if there's room
        let details = screen
            .rects()
            .into_iter()
            .find(|rect| rect.fill == look::TOOLTIP);
        assert_eq!(details.unwrap().rect.top(), slider.rect.bottom() + 4.0);
    }

    // The pointer gets to the same days, and doesn't have to be on a line
    let chart = screen.chart();
    let x = |ago: f32| chart.right() - chart.width() * ago / 29.0;
    for (ago, at) in [
        (0, x(0.4)),
        (1, x(0.6)),
        (1, x(1.0)),
        (29, x(29.0)),
        (29, chart.left() - 5.0),
    ] {
        for y in [chart.top() + 1.0, chart.center().y, chart.bottom() + 20.0] {
            screen.point(pos2(at, y));
            let words = if ago == 0 {
                "50g 00s today, ".into()
            } else {
                format!("on {}, ", day(ago))
            };
            assert!(
                screen.details().contains(&words),
                "{ago}: {}",
                screen.details()
            );
            check_mark(&screen, ago);
        }
    }
    screen.point(pos2(chart.left() - 8.0, chart.center().y));
    assert_eq!(screen.details(), "");
}

#[test]
fn a_day_without_a_price_says_so() {
    let clock = Clock::stopped(NOW);
    let day = |ago: i64| clock.date((TODAY - ago) * DAY + DAY / 2);
    let mut screen = Screen::new(View::default());
    for (view, id, ago, expected) in [
        (
            with_a_gap(STEADY, 3..=6),
            STEADY,
            5,
            format!(
                "No price on {}, Last price: 8g 02s, Undermine on {}",
                day(5),
                day(7)
            ),
        ),
        (
            view(40),
            GONE,
            1,
            format!(
                "No price on {}, Last price: 20g 00s, Undermine on {}",
                day(1),
                day(2)
            ),
        ),
        (
            view(40),
            GONE,
            0,
            format!(
                "No price today, Last price: 20g 00s, Undermine on {}",
                day(2)
            ),
        ),
        // Before the first one, it's about the first one
        (
            view(40),
            NEW,
            20,
            format!(
                "9g 00s on {}, Fair price: –, Listed: 100, Undermine, busiest hour that day",
                day(2)
            ),
        ),
    ] {
        screen.open(view);
        screen.open_page(id);
        let chart = screen.chart();
        let x = chart.right() - chart.width() * ago as f32 / 29.0;
        screen.point(pos2(x, chart.center().y));
        assert_eq!(screen.details(), expected);
    }
}

#[test]
fn the_days_are_under_an_items_chart_too() {
    let clock = Clock::stopped(NOW);
    let name = |ago: i64| match ago {
        0 => "Today".into(),
        _ => clock.short_date((TODAY - ago) * DAY + DAY / 2),
    };
    let mut screen = Screen::new(View::default());
    for (days, key, id, expected) in [
        (40, Key::Num1, FALLING, vec![6, 5, 4, 3, 2, 1, 0]),
        (40, Key::Num2, FALLING, vec![28, 21, 14, 7, 0]),
        (40, Key::Num3, FALLING, vec![28, 14, 0]),
        (400, Key::Num3, FALLING, vec![84, 70, 56, 42, 28, 14, 0]),
        // The chart is as wide as the dashboard's, although the item is new
        (40, Key::Num2, NEW, vec![0]),
        (1, Key::Num2, CHEAP, vec![0]),
    ] {
        screen.open(view(days));
        screen.open_page(id);
        screen.press(key);
        let chart = screen.chart();
        let under = chart.bottom() + 2.0..chart.bottom() + DAYS_HEIGHT + 2.0;
        let mut names = screen.texts();
        names.retain(|(_, place)| {
            under.contains(&place.center().y) && chart.expand(40.0).x_range().contains(place.left())
        });
        names.sort_by(|(_, a), (_, b)| a.left().total_cmp(&b.left()));
        let shown = [7, 30, 90][[Key::Num1, Key::Num2, Key::Num3]
            .iter()
            .position(|other| *other == key)
            .unwrap()];
        let names: Vec<_> = names
            .into_iter()
            .map(|(text, place)| {
                let ago = (chart.right() - place.center().x) / chart.width() * (shown - 1) as f32;
                (text, ago.round() as i64)
            })
            .collect();
        let expected: Vec<_> = expected.into_iter().map(|ago| (name(ago), ago)).collect();
        assert_eq!(names, expected, "{days} days, {key:?}");
    }
}

#[test]
fn a_gauge_shows_how_close_a_number_is_to_a_flag() {
    let (off, on) = (look::CONTROL_BORDER, look::TEXT_SOFT);
    // Where the flags start: 20% below and above, and 3 times as many as usual
    let trend = |is_falling, is_rising| {
        let color = |is_on| if is_on { on } else { off };
        vec![(0.0, 0.3, color(is_falling)), (0.7, 1.0, color(is_rising))]
    };
    // The user can pick thresholds that are further away than a gauge goes
    let far = Thresholds {
        trend: Threshold::on(60),
        many: Threshold::on(60),
    };
    let mut screen = Screen::new(View::default());
    for (view, id, [fair, moved, listed], trend, usual) in [
        (
            flagged_by(view(40), far),
            CHEAP,
            [Some(-29), Some(0), Some(10)],
            vec![(0.0, 0.0, off), (1.0, 1.0, off)],
            vec![(1.0, 1.0, off)],
        ),
        // Where a flag would start that's off, there's nothing
        (
            flagged_by(view(40), NONE),
            FALLING,
            [Some(0), Some(-50), Some(40)],
            vec![],
            vec![],
        ),
        (
            flagged_by(view(40), NONE),
            GONE,
            [None, Some(0), Some(0)],
            vec![],
            vec![(0.0, 0.024, on)],
        ),
        (
            view(40),
            FALLING,
            [Some(0), Some(-50), Some(40)],
            trend(true, false),
            vec![(0.6, 1.0, on)],
        ),
        (
            view(40),
            RISING,
            [Some(0), Some(50), Some(10)],
            trend(false, true),
            vec![(0.6, 1.0, off)],
        ),
        // 5 times as many is the most that it can show
        (
            view(40),
            MANY,
            [Some(0), Some(0), Some(52)],
            trend(false, false),
            vec![(0.6, 1.0, on)],
        ),
        (
            view(40),
            CHEAP,
            [Some(-29), Some(0), Some(10)],
            trend(false, false),
            vec![(0.6, 1.0, off)],
        ),
        (
            view(40),
            GONE,
            [None, Some(0), Some(0)],
            trend(false, false),
            vec![(0.0, 0.024, on), (0.6, 1.0, off)],
        ),
        // Nobody knows how many of this one are usual
        (
            view_of(never_sold(dashboard(40, price), GONE)),
            GONE,
            [None, None, Some(0)],
            trend(false, false),
            vec![(0.0, 0.024, on), (0.6, 1.0, off)],
        ),
        (
            view(40),
            NEW,
            [Some(0), None, Some(10)],
            trend(false, false),
            vec![(0.6, 1.0, off)],
        ),
        // On the first day, there's nothing to compare with
        (
            view(1),
            CHEAP,
            [None; 3],
            trend(false, false),
            vec![(0.6, 1.0, off)],
        ),
    ] {
        for size in [BIG, SMALL] {
            screen.size = size;
            screen.open(view.clone());
            screen.open_page(id);
            let gauges = screen.gauges();
            let expected = [
                // The flags that start at this one aren't there yet
                (
                    vec![],
                    0.5,
                    fair.map(|percent| percent as f32 / 100.0 + 0.5),
                ),
                (
                    trend.clone(),
                    0.5,
                    moved.map(|percent| percent as f32 / 100.0 + 0.5),
                ),
                (
                    usual.clone(),
                    0.2,
                    listed.map(|tenths| tenths as f32 / 50.0),
                ),
            ];
            assert_eq!(gauges.len(), 3);
            for (gauge, (zones, middle, mark)) in gauges.iter().zip(expected) {
                let what = format!("{}, {size:?}: {gauge:?}", name(id));
                let is_near = |a: f32, b: f32| (a - b).abs() < 0.01;
                assert_eq!(gauge.zones.len(), zones.len(), "{what}");
                for (found, (left, right, color)) in gauge.zones.iter().zip(zones) {
                    assert!(is_near(found.0, left) && is_near(found.1, right), "{what}");
                    assert_eq!(found.2, color, "{what}");
                }
                assert!(is_near(gauge.middle, middle), "{what}");
                // All of it is on the gauge, also at its ends
                let mark = mark.map(|mark: f32| mark.clamp(0.0, 1.0));
                assert_eq!(gauge.mark.is_some(), mark.is_some(), "{what}");
                let is_there = gauge
                    .mark
                    .zip(mark)
                    .is_none_or(|(a, b)| (a - b).abs() < 0.02);
                assert!(is_there, "{what}");
            }
        }
    }
}

#[test]
fn a_gauge_says_where_its_flags_start() {
    let is_close = |a: f32, b: f32| (a - b).abs() < 1.6;
    for size in [BIG, SMALL] {
        let mut screen = Screen::of_size(size, view(40));
        screen.open_page(GONE);
        let (tracks, texts) = (screen.tracks(), screen.texts());
        for (gauge, name, number) in [
            (1, "Falling", "−20%"),
            (1, "Rising", "+20%"),
            (2, "None listed", ""),
            (2, "Many listed", "3×"),
        ] {
            let track = tracks[gauge];
            let under = track.translate(vec2(0.0, 20.0)).expand(6.0);
            let place = |words: &str| {
                let mut texts = texts.iter();
                let found =
                    texts.find(|(text, place)| text == words && under.contains_rect(*place));
                found.unwrap().1
            };
            let name_place = place(name);
            let end = if number.is_empty() {
                name_place.right()
            } else {
                let number = place(number);
                let gap = number.left() - name_place.right();
                assert!(is_close(gap, 4.0), "{name}: {gap}");
                number.right()
            };
            // One is at the left side, and the other at the right
            let is_low = ["Falling", "None listed"].contains(&name);
            let is_there = if is_low {
                is_close(name_place.left(), track.left())
            } else {
                is_close(end, track.right())
            };
            assert!(is_there, "{name}, {size:?}");
        }
    }
}

#[test]
fn the_figures_have_their_colours() {
    let (gold, soft, strong) = (look::GOLD_VALUE, look::TEXT_SOFT, look::TEXT_STRONG);
    let (blue, coral, muted) = (look::PRICE_BELOW, look::PRICE_ABOVE, look::TEXT_MUTED);
    let dear = |_, ago| Some((if ago == 0 { 1500 } else { 1000 }, 100));
    let mut screen = Screen::new(View::default());
    for (view, id, expected) in [
        (
            view(40),
            CHEAP,
            vec![
                ("Price now: ", "5g 00s", gold),
                ("Fair price: ", "7g 00s", strong),
                ("Fair price: ", "−29%", blue),
                ("Normal price: ", "−29%", blue),
                ("Compared to fair: ", "−29%", blue),
                ("Listed: ", "100", strong),
            ],
        ),
        (
            view_of(dashboard(40, dear)),
            CHEAP,
            vec![
                ("Price now: ", "15s 00c", gold),
                ("Fair price: ", "+50%", coral),
                ("Normal price: ", "+50%", coral),
                ("30-day change: ", "+50%", strong),
                ("Compared to fair: ", "+50%", coral),
            ],
        ),
        (
            view(40),
            STEADY,
            vec![
                ("Fair price: ", "0%", strong),
                ("Normal price: ", "−1%", strong),
                ("Compared to fair: ", "0%", strong),
            ],
        ),
        // That's not what it costs now
        (
            view(40),
            GONE,
            vec![
                ("Last price: ", "20g 00s", soft),
                ("Last listed: ", "2 days ago", strong),
                ("Compared to fair: ", "–", muted),
            ],
        ),
        (
            view(40),
            UNSEEN,
            vec![("Price now: ", "–", muted), ("Listed: ", "–", muted)],
        ),
    ] {
        screen.open(view);
        screen.open_page(id);
        for (thing, number, color) in expected {
            let place = screen.thing(thing).rect;
            assert_eq!(
                screen.color(place, number),
                color,
                "{thing}{number}, {}",
                name(id)
            );
        }
    }
}

#[test]
fn the_price_levels_show_how_many_cost_as_much() {
    let (gold, text) = (look::GOLD_VALUE, look::TEXT);
    let (soft, muted) = (look::TEXT_SOFT, look::TEXT_MUTED);
    let mut screen = Screen::new(View::default());
    for size in [BIG, SMALL] {
        screen.size = size;
        screen.open(falling());
        screen.open_page(FALLING);
        let [left, _, width, _] = *screen.panels().last().unwrap();
        let inside = Rangef::new(left + 2.0, left + width - 2.0);
        // The ones under the price in use are too few. The bars go by the one with the most.
        for (thing, expected, part) in [
            (
                "45g 00s",
                [("45g 00s", muted), ("3", muted), ("3", muted)],
                Some(3.0),
            ),
            (
                "50g 00s",
                [("50g 00s", gold), ("57", text), ("60", soft)],
                Some(57.0),
            ),
            (
                "52g 00s",
                [("52g 00s", soft), ("200", text), ("260", soft)],
                Some(200.0),
            ),
            (
                "99g 99s",
                [("99g 99s", soft), ("100", text), ("360", soft)],
                Some(100.0),
            ),
            (
                "120g",
                [("120g", soft), ("20", text), ("380", soft)],
                Some(20.0),
            ),
            (
                "Above 120g",
                [("Higher", muted), ("20", muted), ("400", muted)],
                None,
            ),
        ] {
            let words = format!("{thing}. Listed");
            let row = screen.thing(&words).rect;
            assert_eq!((row.x_range(), row.height()), (inside, 28.0), "{thing}");
            let is_used = thing == "50g 00s";
            assert_eq!(screen.is_bold(row, expected[0].0), is_used, "{thing}");
            let texts = beside(&screen, inside, row.center().y - 0.5);
            let expected: Vec<_> = expected
                .map(|(words, color)| (words.to_string(), color))
                .into();
            assert_eq!(texts, expected);
            let bar = screen.rects().into_iter().find(|bar| {
                let is_bar = bar.rect.height() == 8.0 && bar.fill == look::OUTLINE;
                is_bar && row.contains_rect(bar.rect)
            });
            let bar = bar.map(|bar| bar.rect.width());
            let most = inside.span() * 0.27 - 20.0;
            let expected = part.map(|listed: f32| most * (listed / 200.0).max(0.02));
            assert_eq!(bar.is_some(), expected.is_some());
            let is_same = bar.zip(expected).is_none_or(|(a, b)| (a - b).abs() < 0.1);
            assert!(is_same, "{thing}: {bar:?}, not {expected:?}");
        }
        // In the details too, only the price in use is gold
        for (thing, color) in [
            ("45g 00s", look::TEXT_STRONG),
            ("50g 00s", gold),
            ("52g 00s", look::TEXT_STRONG),
            ("Above 120g", look::TEXT_STRONG),
        ] {
            let row = screen.thing(&format!("{thing}. Listed")).rect;
            screen.point(row.center());
            // The row that the pointer is on stands out, down to its line
            let mut lit = screen.filled(look::FIELD);
            lit.retain(|place| place.x_range() == inside);
            assert_eq!(lit, [row.with_max_y(row.bottom() - 1.0)], "{thing}");
            let mut rects = screen.rects().into_iter();
            let details = rects.find(|rect| rect.fill == look::TOOLTIP).unwrap().rect;
            // They're painted last, over the other texts
            let title = screen
                .colors()
                .into_iter()
                .rfind(|(text, _, _)| text == thing);
            let (_, place, found) = title.unwrap();
            assert!(details.contains_rect(place));
            assert_eq!(found, color, "{thing}");
        }
        // The fair price is between the levels that it's between
        let fair = screen.thing("Fair price 50g 00s").rect;
        let after = screen.thing("50g 00s. Listed").rect;
        assert_eq!(fair.top(), after.bottom());
    }
}

#[test]
fn the_price_levels_say_when_they_are_from() {
    let clock = Clock::stopped(NOW);
    let mut screen = Screen::new(View::default());
    for (ago, when) in [
        (0, clock.time(SCANNED)),
        (1, clock.date(SCANNED - DAY)),
        (30, clock.date(SCANNED - 30 * DAY)),
    ] {
        let mut view = falling();
        let (_, levels) = item_in(&mut view, FALLING).levels.as_mut().unwrap();
        levels.time -= ago * DAY;
        screen.open(view);
        screen.open_page(FALLING);
        assert!(screen.shows(&format!("ForeverTrading, {when}")), "{when}");
    }
}

#[test]
fn the_sources_are_in_a_table() {
    let (strong, soft, muted) = (look::TEXT_STRONG, look::TEXT_SOFT, look::TEXT_MUTED);
    let mut screen = Screen::new(View::default());
    for (size, heads, undermines, gives) in [
        (
            BIG,
            [40.0, 172.0, 369.0, 492.0],
            "Past days: busiest hour. Today: newest hour",
            "Cheapest offer, very cheap lots skipped",
        ),
        // High enough for all of the page
        (
            vec2(SMALL.x, BIG.y),
            [40.0, 166.0, 318.0, 402.0],
            "Busiest or newest hour",
            "Cheapest real offer",
        ),
    ] {
        screen.size = size;
        screen.open(view(40));
        screen.open_page(GONE);
        let rows = ["Undermine", "ForeverTrading"]
            .map(|source| screen.thing(&format!("{source}. Newest price: ")).rect);
        // Nobody sells it now. The newest scan didn't find it, so there's no price from there.
        let clock = Clock::stopped(NOW);
        let last = (TODAY - 2) * DAY + DAY / 2;
        let last = if size == BIG {
            clock.date(last)
        } else {
            clock.short_date(last)
        };
        for (row, expected) in rows.iter().zip([
            [
                ("Undermine", strong),
                ("20g 00s", soft),
                (&format!(", {last}"), soft),
                ("All prices", soft),
                (undermines, soft),
            ]
            .as_slice(),
            &[
                ("ForeverTrading", strong),
                ("Last scan today", muted),
                (gives, soft),
            ],
        ]) {
            let found = beside(&screen, row.x_range(), row.center().y - 0.5);
            let found: Vec<_> = found
                .iter()
                .map(|(text, color)| (&**text, *color))
                .collect();
            assert_eq!(found, expected, "{size:?}");
        }
        // The app doesn't use it
        assert_eq!(screen.color(rows[1], "\u{2013}"), muted);
        // The columns start at the same places as their headings
        for (head, x) in ["Source", "Newest price", "Used for", "Price it gives"]
            .into_iter()
            .zip(heads)
        {
            let texts = screen.texts().into_iter();
            let mut texts = texts.filter(|(_, place)| place.left() < rows[0].right());
            let (_, place) = texts.find(|(text, _)| text == head).unwrap();
            assert!((place.left() - x).abs() < 1.6, "{head}: {place:?}");
        }
        // There's a line between two rows, and the one under the pointer stands out
        let mut lines = screen.filled(look::ROW_LINE);
        lines.retain(|line| line.x_range() == rows[0].x_range());
        assert_eq!(lines, [rows[0].with_min_y(rows[0].bottom() - 1.0)]);
        for row in rows {
            screen.point(row.center());
            let mut lit = screen.filled(look::FIELD);
            lit.retain(|place| place.x_range() == row.x_range());
            assert_eq!(lit, [row]);
        }
        screen.point(Pos2::ZERO);
    }
}

#[test]
fn no_line_cuts_through_the_focus_ring() {
    let mut screen = Screen::new(View::default());
    for size in [BIG, SMALL] {
        screen.size = size;
        screen.open(falling());
        screen.open_page(FALLING);
        let count = screen
            .things()
            .iter()
            .filter(|thing| thing.is_reachable)
            .count();
        for _ in 0..count {
            screen.press(Key::Tab);
            let (focus, shapes) = (screen.focus().unwrap(), screen.shapes());
            let is_ring = |shape: &Shape| match shape {
                Shape::Rect(ring) => ring.stroke == Stroke::new(2.0, look::FOCUS),
                _ => false,
            };
            let ring = shapes.iter().position(|(_, shape)| is_ring(shape));
            for (clip, shape) in &shapes[ring.unwrap()..] {
                if let Shape::Rect(line) = shape
                    && [look::LINE, look::ROW_LINE].contains(&line.fill)
                    && line.rect.size().min_elem() == 1.0
                {
                    let line = line.rect.intersect(*clip);
                    let is_inside = focus.rect.shrink(2.0).contains_rect(line);
                    // It can be right beside it
                    let is_over = focus.rect.shrink(0.1).intersects(line);
                    assert!(is_inside || !is_over, "{}", focus.name);
                }
            }
        }
    }
}

#[test]
fn no_line_cuts_through_when_the_prices_start() {
    let (clock, mut screen) = (Clock::stopped(NOW), Screen::new(View::default()));
    // On an item's own chart, the lines are anywhere
    let mut behind = 0;
    for days in [7, 10, 15, 24] {
        let words = clock.date((TODAY - days + 1) * DAY + DAY / 2);
        let words = format!("Prices start on {words}");
        for item in [FALLING, RISING, MANY, CHEAP, WATCHED] {
            screen.open(view(days));
            screen.open_page(item);
            for key in [Key::Num2, Key::Num3] {
                screen.press(key);
                assert!(screen.is_clear_around(&words), "{item}, {days} days");
                let mut texts = screen.texts().into_iter();
                let (_, place) = texts.find(|(text, _)| *text == words).unwrap();
                let lines = screen.ticks().into_iter();
                behind += lines.filter(|(y, _)| place.y_range().contains(*y)).count();
            }
        }
    }
    assert!(behind > 0);
}

#[test]
fn what_a_figure_says_never_goes_into_the_next_one() {
    // Ten million gold, more than a year ago
    let dear = |id, ago| price(id, ago).map(|(price, count)| (price * 100_000, count * 10_000));
    let dear = Case {
        view: view_of(long_ago(dashboard(40, dear))),
        page: Some(FALLING),
        words: &[],
        ..Case::default()
    };
    let mut screen = Screen::new(View::default());
    let (mut figures, mut cut_off) = (0, 0);
    for case in states().into_iter().chain([dear]) {
        let Some(page) = case.page else {
            continue;
        };
        for (size, side) in [(BIG, 18.0), (SMALL, 14.0)] {
            screen.size = size;
            screen.open(case.view.clone());
            screen.open_page(page);
            let first = screen.thing("Normal price: ").rect;
            let is_figure = |place: Rect| {
                let (up, size) = (place.top() - first.top(), place.size() - first.size());
                up.abs() < 0.1 && size.abs().max_elem() < 0.1
            };
            let texts = screen.texts();
            for figure in screen.things().iter().filter(|thing| is_figure(thing.rect)) {
                let room = figure.rect.shrink2(vec2(side - 1.0, 0.0));
                let in_it = |(_, place): &&Text| figure.rect.contains(place.left_center());
                for (words, place) in texts.iter().filter(in_it) {
                    assert!(room.contains_rect(*place), "{words:?} in {}", figure.name);
                }
                figures += 1;
            }
            cut_off += usize::from(screen.shapes().iter().any(|(_, shape)| match shape {
                Shape::Text(text) => {
                    text.galley.elided && text.galley.text().starts_with("From 10,000,000g on ")
                }
                _ => false,
            }));
        }
    }
    assert!(figures > 200 && cut_off > 0, "{figures}, {cut_off}");
}

#[test]
fn a_button_has_room_for_what_is_in_it() {
    let mut screen = Screen::new(View::default());
    for (size, item) in [(BIG, FALLING), (SMALL, WATCHED)] {
        screen.size = size;
        screen.open(view(40));
        screen.open_page(item);
        for (name, icon) in [
            ("Back to the dashboard", 16.0),
            (
                if item == WATCHED {
                    "Stop watching"
                } else {
                    "Watch"
                },
                21.0,
            ),
            ("Hide from the dashboard", 0.0),
        ] {
            let button = screen.thing(name).rect;
            let texts = screen.texts();
            let mut labels = texts
                .iter()
                .filter(|(_, place)| button.contains_rect(*place));
            let (_, label) = labels.next().unwrap();
            assert!(labels.next().is_none());
            // As much room on both sides, and the icon before the words
            let sides = [
                label.left() - button.left() - icon,
                button.right() - label.right(),
            ];
            assert!(
                sides.iter().all(|side| (side - 15.0).abs() < 1.5),
                "{name}: {sides:?}"
            );
            let shapes = screen.shapes().into_iter().filter(|(_, shape)| {
                let place = shape.visual_bounding_rect();
                let is_icon = !matches!(shape, Shape::Rect(_) | Shape::Text(_) | Shape::Noop);
                is_icon && button.contains_rect(place)
            });
            let icons = shapes.fold(Rect::NOTHING, |all, (_, shape)| {
                all.union(shape.visual_bounding_rect())
            });
            assert_eq!(icons.is_positive(), icon > 0.0, "{name}");
            assert!(icon == 0.0 || icons.right() + 2.0 < label.left(), "{name}");
        }
    }
}

#[test]
fn a_page_is_where_the_design_has_it() {
    let many: Vec<_> = (0..30).map(|n| (300_000 + n * 1_000, 17)).collect();
    let many = with(40, MANY, |item| item.levels = levels(MANY, &many));
    let mut screen = Screen::new(View::default());
    for (size, view, id, expected) in [
        (
            BIG,
            falling(),
            FALLING,
            [
                [20.0, 110.0, 1240.0, 93.0],
                [20.0, 217.0, 1240.0, 70.0],
                [20.0, 301.0, 826.0, 398.0],
                [20.0, 713.0, 826.0, 145.0],
                [860.0, 301.0, 400.0, 557.0],
            ],
        ),
        // The chart is lower, so that there's still room for everything
        (
            vec2(BIG.x, 800.0),
            falling(),
            FALLING,
            [
                [20.0, 110.0, 1240.0, 93.0],
                [20.0, 217.0, 1240.0, 70.0],
                [20.0, 301.0, 826.0, 298.0],
                [20.0, 613.0, 826.0, 145.0],
                [860.0, 301.0, 400.0, 457.0],
            ],
        ),
        // Here the page scrolls, and the prices have as much room as they need
        (
            SMALL,
            falling(),
            FALLING,
            [
                [20.0, 110.0, 920.0, 93.0],
                [20.0, 217.0, 920.0, 70.0],
                [20.0, 301.0, 564.0, 346.0],
                [20.0, 661.0, 564.0, 145.0],
                [598.0, 301.0, 342.0, 272.0],
            ],
        ),
        (
            SMALL,
            many,
            MANY,
            [
                [20.0, 110.0, 920.0, 93.0],
                [20.0, 217.0, 920.0, 70.0],
                [20.0, 301.0, 564.0, 346.0],
                [20.0, 661.0, 564.0, 145.0],
                [598.0, 301.0, 342.0, 972.0],
            ],
        ),
        // No source has levels for this one, and the panel only says what to do
        (
            SMALL,
            view(40),
            CHEAP,
            [
                [20.0, 110.0, 920.0, 93.0],
                [20.0, 217.0, 920.0, 70.0],
                [20.0, 301.0, 564.0, 346.0],
                [20.0, 661.0, 564.0, 145.0],
                [598.0, 301.0, 342.0, 111.0],
            ],
        ),
    ] {
        screen.size = size;
        screen.open(view);
        screen.open_page(id);
        assert_eq!(screen.panels(), expected, "{}, {size:?}", name(id));
        let back = screen.thing("Back to the dashboard").rect;
        assert_eq!(back.min, pos2(20.0, 64.0));
        // Each button has as much room after its label as the design gives it, whatever is in front of that
        for (button, label) in [
            ("Back to the dashboard", "Dashboard"),
            ("Watch", "Watch"),
            (
                "Hide from the dashboard",
                if size == SMALL {
                    "Hide"
                } else {
                    "Hide from the dashboard"
                },
            ),
        ] {
            let button = screen.thing(button).rect;
            let mut texts = screen.texts().into_iter();
            let inside = |text: &str, place: Rect| text == label && button.contains_rect(place);
            let (_, place) = texts.find(|(text, place)| inside(text, *place)).unwrap();
            let after = button.right() - place.right();
            assert!((after - 15.0).abs() < 1.6, "{label}: {after}");
        }
        assert_eq!(screen.thing("90 days").rect.right(), size.x - 21.0);
    }
}

#[test]
fn what_the_page_says_is_what_it_shows() {
    // Each number of the figures and of the gauges is on screen like a screen reader says it
    let mut screen = Screen::new(View::default());
    for case in item_page::pages() {
        screen.open_case(&case);
        let item = case.view.item(case.page.unwrap()).unwrap();
        let numbers = &item.numbers;
        let (price, fair) = (numbers.price.map(money), numbers.fair.map(money));
        let normal = numbers.normal.map(money);
        for (thing, number) in [
            ("Fair price: ", fair),
            ("Normal price: ", normal),
            ("Listed: ", numbers.listed.map(count)),
            ("Compared to fair: ", numbers.against_fair().map(change)),
            ("Fair price, 7 days: ", numbers.trend().map(change)),
        ] {
            let thing = screen.thing(thing);
            let number = number.unwrap_or_else(|| "–".into());
            let (_, words) = thing.name.split_once(": ").unwrap();
            assert!(words.starts_with(&number), "{}, not {number}", thing.name);
            screen.color(thing.rect, &number);
        }
        let label = if numbers.price_now().is_none() && price.is_some() {
            "Last price: "
        } else {
            "Price now: "
        };
        let number = price.unwrap_or_else(|| "–".into());
        screen.color(screen.thing(label).rect, &number);
    }
}

#[test]
fn details_on_a_page_are_never_cut_off() {
    let check = |size, cases: &[Case]| {
        let mut screen = Screen::of_size(size, View::default());
        for case in cases {
            screen.open_case(case);
            let things = screen.things().into_iter();
            let mut places: Vec<_> = things.map(|thing| thing.rect.center()).collect();
            if screen.has("Day on the chart") {
                let chart = screen.chart();
                let across = (0..=10).map(|part| chart.left() + chart.width() * part as f32 / 10.0);
                places.extend(across.map(|x| pos2(x, chart.center().y)));
            }
            let mut found = 0;
            for at in places {
                screen.point(at);
                let mut rects = screen.rects().into_iter();
                let Some(details) = rects.find(|rect| rect.fill == look::TOOLTIP) else {
                    continue;
                };
                let details = details.rect;
                assert!(screen.inside().contains_rect(details), "{details:?}");
                let (_, texts) = screen.layers();
                check_room(details.shrink(9.0), &texts);
                found += 1;
            }
            assert!(found > 12, "{found}");
        }
    };
    let (pages, check) = (item_page::pages(), &check);
    thread::scope(|threads| {
        for size in [BIG, SMALL] {
            for cases in pages.chunks(4) {
                threads.spawn(move || check(size, cases));
            }
        }
    });
}

#[test]
fn the_columns_are_where_the_design_has_them() {
    let mut screen = Screen::new(falling());
    for (size, figures, gauges) in [
        (BIG, [268.0, 516.0, 763.0, 1011.0], [433.0, 846.0]),
        (SMALL, [204.0, 388.0, 571.0, 755.0], [327.0, 632.0]),
    ] {
        screen.size = size;
        screen.open_page(FALLING);
        let lines = |top: f32| -> Vec<_> {
            let rects = screen.rects().into_iter();
            let lines = rects.filter(|line| {
                let is_line = line.fill == look::LINE && line.rect.width() == 1.0;
                is_line && line.rect.top() == top
            });
            let lines = lines.map(|line| (line.rect.left(), line.rect.height()));
            lines.collect()
        };
        assert_eq!(lines(123.0), figures.map(|x| (x, 66.0)), "{size:?}");
        assert_eq!(lines(228.0), gauges.map(|x| (x, 47.0)), "{size:?}");
    }
}
