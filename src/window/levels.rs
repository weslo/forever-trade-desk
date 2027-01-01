//! The panel with an item's price levels: how many are for sale at each price, the cheapest first.

use eframe::egui::{Align, Color32, Rangef, Rect, Role, ScrollArea, Shape, Stroke, Ui, pos2, vec2};

use super::State;
use super::facts::Facts;
use super::look;
use super::parts;
use crate::dashboard::Item;
use crate::market::{PriceLevels, Source};
use crate::words::{count, money};

const HEADING_HEIGHT: f32 = 40.0;
const COLUMNS_HEIGHT: f32 = 32.0;
const ROW_HEIGHT: f32 = 28.0;
/// The panel's border, at the top and the bottom
const BORDERS: f32 = 4.0;

/// How far the text is from the sides of the panel, and of its own column
const SIDE: f32 = 18.0;
const SPACE: f32 = 10.0;

/// What to do when no source has looked at the item that closely
const STEP: &str = "Open the item in ForeverTrading, then type /reload.";

/// What's listed at a price
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub price: i64,
    pub listed: i64,
    /// How many are listed at this price or less, and what all of those cost
    pub up_to: i64,
    pub cost: i64,
    /// If it's the price that the app uses. Cheaper ones aren't: there are too few of them. It's nothing for the ones
    /// above it, and if the levels are from another time than the price.
    pub is_used: Option<bool>,
}

enum Row {
    Level(Level),
    /// The fair price, between the levels that it's between
    Fair(i64),
    /// How many more there are than the source's levels have, and the price that they're above
    Higher(i64, i64),
}

fn rows(item: &Item, levels: &PriceLevels, source: Source) -> Vec<Row> {
    let price = item.last().filter(|price| {
        let is_same_look = price.source == source && price.time == levels.time;
        is_same_look && price.has_time() && item.numbers.price_now().is_some()
    });
    let mut fair = item.numbers.fair;
    let (mut up_to, mut cost) = (0_i64, 0_i64);
    let mut rows = vec![];
    for &(level, listed) in &levels.levels {
        if let Some(fair) = fair.take_if(|fair| *fair < level) {
            rows.push(Row::Fair(fair));
        }
        let listed = i64::from(listed);
        up_to += listed;
        cost = cost.saturating_add(level.saturating_mul(listed));
        rows.push(Row::Level(Level {
            price: level,
            listed,
            up_to,
            cost,
            is_used: price.and_then(|used| (level <= used.price).then_some(level == used.price)),
        }));
    }
    let listed = price.and_then(|price| price.quantity);
    let more = listed.map_or(0, |listed| i64::from(listed) - up_to);
    if let Some((highest, _)) = levels.levels.last().filter(|_| more > 0) {
        rows.push(Row::Higher(more, *highest));
    }
    rows
}

/// How high the panel is with all its rows
pub fn height(item: &Item) -> f32 {
    let rows = match &item.levels {
        Some((source, levels)) if !levels.levels.is_empty() => {
            COLUMNS_HEIGHT + ROW_HEIGHT * rows(item, levels, *source).len() as f32
        }
        // A line and some words
        _ => 1.0 + 10.0 + 22.0 * 2.0 + 12.0,
    };
    BORDERS + HEADING_HEIGHT + rows
}

pub fn show(ui: &mut Ui, rect: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let note = item
        .levels
        .as_ref()
        .map_or(String::new(), |(source, levels)| {
            let clock = facts.clock;
            let when = if clock.is_today(levels.time) {
                clock.time(levels.time)
            } else {
                clock.date(levels.time)
            };
            format!("{}, {when}", source.name())
        });
    let words = "Price levels";
    parts::panel_head(ui, inner, inner.top() + 12.0, SIDE, words, &note);
    let body = inner.with_min_y(inner.top() + HEADING_HEIGHT);
    match &item.levels {
        Some((source, levels)) if !levels.levels.is_empty() => {
            table(ui, body, item, *source, levels, facts, state);
        }
        // The source looked, and nobody was selling any
        Some(_) => words_only(ui, body, "None listed"),
        None => words_only(ui, body, STEP),
    }
}

fn words_only(ui: &Ui, body: Rect, words: &str) {
    let painter = ui.painter();
    parts::line(painter, body.x_range(), body.top(), look::LINE);
    let (width, soft) = (body.width() - 2.0 * SIDE, look::TEXT_SOFT);
    let text = parts::paragraph(painter, width, look::BODY, soft, words);
    let at = body.min + vec2(SIDE, 11.0);
    let place = Rect::from_min_size(at, text.size());
    parts::lines(painter, at, look::BODY, text);
    parts::say(ui, "no levels", place, Role::Label, words);
}

/// Where the columns are: the prices, how many there are, the bars, and how many up to there
fn columns(body: Rect) -> [Rangef; 4] {
    let mut left = 0.0;
    [25.0, 19.0, 27.0, 29.0].map(|part| {
        let x = |part: f32| body.left() + body.width() * part / 100.0;
        let column = Rangef::new(x(left), x(left + part));
        left += part;
        column
    })
}

fn table(
    ui: &mut Ui,
    body: Rect,
    item: &Item,
    source: Source,
    levels: &PriceLevels,
    facts: &Facts,
    state: &mut State,
) {
    let columns = columns(body);
    let [price, listed, _, up_to] = columns;
    let (painter, muted) = (ui.painter(), look::TEXT_MUTED);
    for (right, words) in [
        (price.max - SPACE, "Price"),
        (listed.max - SPACE, "Listed"),
        (up_to.max - SIDE, "Up to here"),
    ] {
        let at = pos2(right, body.top() + 15.5);
        parts::text(painter, at, Align::Max, look::HEAD, muted, words);
    }
    let list = body.with_min_y(body.top() + COLUMNS_HEIGHT);
    parts::line(painter, body.x_range(), list.top() - 1.0, look::LINE);

    let most = levels.levels.iter().map(|(_, listed)| *listed).max();
    let most = most.unwrap_or_default().max(1) as f32;
    let rows = rows(item, levels, source);
    let has_room = rows.len() as f32 * ROW_HEIGHT < list.height() + 1.0;
    let mut ui = parts::part_of(ui, "levels", list);
    let mut show = |ui: &mut Ui| {
        for (n, row) in rows.iter().enumerate() {
            let (_, rect) = ui.allocate_space(vec2(list.width(), ROW_HEIGHT));
            let bottom = rect.bottom() - 1.0;
            parts::line(ui.painter(), rect.x_range(), bottom, look::ROW_LINE);
            let inside = rect.with_max_y(bottom);
            match row {
                Row::Fair(fair) => {
                    fair_price(ui, inside, *fair);
                    state.hover.explain_on(ui, rect, || facts.fair(item));
                }
                Row::Level(level) => {
                    let words = money(level.price);
                    let details = || facts.level(level, source, levels);
                    highlight(ui, rect, state);
                    let hover = &mut state.hover;
                    parts::explained(ui, ("level", n), rect, &words, hover, details);
                    level_in(ui, inside, columns, level, most);
                }
                Row::Higher(more, above) => {
                    let details = || facts.higher(item, *more, *above);
                    let words = details().title;
                    highlight(ui, rect, state);
                    let hover = &mut state.hover;
                    parts::explained(ui, ("level", n), rect, &words, hover, details);
                    let all = item.numbers.listed.map_or(*more, i64::from);
                    let words = ["Higher".into(), count(*more), count(all)];
                    let muted = look::TEXT_MUTED;
                    numbers(ui, inside, columns, [muted; 3], false, &words);
                }
            }
        }
    };
    // With room for all of them, it's the page that scrolls. It only follows the keyboard if nothing in it could.
    if has_room {
        show(&mut ui);
    } else {
        let scroll = ScrollArea::vertical().auto_shrink(false);
        scroll.show(&mut ui, show);
    }
}

/// Shows which row the pointer is on.
fn highlight(ui: &Ui, row: Rect, state: &State) {
    if state.hover.is_on(ui, row) {
        ui.painter()
            .rect_filled(row.with_max_y(row.bottom() - 1.0), 0.0, look::FIELD);
    }
}

fn level_in(ui: &Ui, row: Rect, columns: [Rangef; 4], level: &Level, most: f32) {
    let muted = look::TEXT_MUTED;
    let colors = match level.is_used {
        Some(true) => [look::GOLD_VALUE, look::TEXT, look::TEXT_SOFT],
        Some(false) => [muted; 3],
        None => [look::TEXT_SOFT, look::TEXT, look::TEXT_SOFT],
    };
    let words = [money(level.price), count(level.listed), count(level.up_to)];
    let is_bold = level.is_used == Some(true);
    numbers(ui, row, columns, colors, is_bold, &words);

    let space = columns[2].shrink(SPACE);
    let part = (level.listed as f32 / most).max(0.02);
    let bar = vec2(space.span() * part, 8.0);
    let bar = Rect::from_min_size(pos2(space.min, row.center().y - 4.0), bar);
    ui.painter().rect_filled(bar, 0.0, look::OUTLINE);
}

/// The price, how many there are, and how many up to there
fn numbers(
    ui: &Ui,
    row: Rect,
    columns: [Rangef; 4],
    colors: [Color32; 3],
    is_bold: bool,
    words: &[String; 3],
) {
    let [price, listed, _, up_to] = columns;
    let price_style = if is_bold {
        look::NUMBER
    } else {
        look::OTHER_PRICE
    };
    let places = [
        (price.max - SPACE, price_style),
        (listed.max - SPACE, look::BODY),
        (up_to.max - SIDE, look::BODY),
    ];
    for (((right, style), color), words) in places.into_iter().zip(colors).zip(words) {
        let at = pos2(right, row.center().y);
        parts::text(ui.painter(), at, Align::Max, style, color, words);
    }
}

/// The fair price, in the middle of a dashed line
fn fair_price(ui: &Ui, row: Rect, fair: i64) {
    let (painter, soft) = (ui.painter(), look::TEXT_SOFT);
    let price = money(fair);
    let label = "Fair price ";
    let (small, number) = (look::SMALL, look::SMALL_PRICE);
    let width = parts::width(painter, small, label) + parts::width(painter, number, &price);
    let at = pos2(row.center().x - width / 2.0, row.center().y);
    let pieces = [(small, soft, label), (number, soft, &*price)];
    let right = parts::pieces(painter, at, &pieces);
    parts::say(
        ui,
        "fair price",
        row,
        Role::Label,
        &format!("{label}{price}"),
    );
    let dash = Stroke::new(1.5, look::TEXT_MUTED);
    for x in [
        row.left() + SIDE..=at.x - 10.0,
        right + 10.0..=row.right() - SIDE,
    ] {
        let ends = [pos2(*x.start(), at.y), pos2(*x.end(), at.y)];
        painter.extend(Shape::dashed_line(&ends, dash, 3.0, 3.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::Kind;
    use crate::signals::Numbers;
    use crate::storage::{Now, Saved, State};

    /// An item that's listed like this, at a price that someone saw at the same time
    fn item(price: i64, listed: u32, fair: Option<i64>, levels: &[(i64, u32)]) -> Item {
        let price = Saved {
            item: 1,
            time: 1000,
            kind: Kind::Seen,
            quantity: Some(listed),
            price,
            source: Source::ForeverTrading,
        };
        let levels = PriceLevels {
            item: 1,
            time: 1000,
            levels: levels.to_vec(),
        };
        Item {
            id: 1,
            name: "Something".into(),
            is_watched: false,
            is_hidden: false,
            is_key: false,
            now: Some(Now {
                item: 1,
                state: State::Listed,
                source: price.source,
                time: price.time,
                quantity: price.quantity,
                prices: vec![price],
            }),
            daily: vec![price],
            levels: Some((Source::ForeverTrading, levels)),
            numbers: Numbers {
                state: Some(State::Listed),
                price: Some(price.price),
                listed: Some(listed),
                fair,
                ..Numbers::default()
            },
            flags: vec![],
        }
    }

    /// The rows in short: each price with how many there are up to it, and `*` for the one in use or `-` for one that
    /// has too few. The fair price is in brackets, and what's higher comes last.
    fn words(item: &Item) -> String {
        let (source, levels) = item.levels.as_ref().unwrap();
        let rows = rows(item, levels, *source)
            .into_iter()
            .map(|row| match row {
                Row::Fair(price) => format!("({price})"),
                Row::Higher(more, above) => format!("{more} above {above}"),
                Row::Level(level) => {
                    let mark = match level.is_used {
                        Some(true) => "*",
                        Some(false) => "-",
                        None => "",
                    };
                    format!("{}{mark}:{}", level.price, level.up_to)
                }
            });
        rows.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_fair_price_is_between_the_levels_it_is_between() {
        let levels = [(10, 1), (20, 2), (30, 3)];
        for (fair, rows) in [
            (5, "(5) 10*:1 20:3 30:6"),
            (15, "10*:1 (15) 20:3 30:6"),
            (20, "10*:1 20:3 (20) 30:6"),
            // All of them are cheaper
            (30, "10*:1 20:3 30:6"),
            (99, "10*:1 20:3 30:6"),
        ] {
            assert_eq!(words(&item(10, 6, Some(fair), &levels)), rows);
        }
        assert_eq!(words(&item(10, 6, None, &levels)), "10*:1 20:3 30:6");
    }

    #[test]
    fn cheaper_ones_than_the_price_are_too_few() {
        let item = item(20, 6, None, &[(5, 1), (10, 1), (20, 2), (30, 2)]);
        assert_eq!(words(&item), "5-:1 10-:2 20*:4 30:6");
    }

    #[test]
    fn levels_from_another_look_do_not_say_which_price_is_used() {
        fn price(item: &mut Item) -> &mut Saved {
            &mut item.now.as_mut().unwrap().prices[0]
        }
        let levels = [(10, 1), (20, 2)];
        let mut older = item(10, 3, None, &levels);
        price(&mut older).time += 1;
        let mut from_elsewhere = item(10, 3, None, &levels);
        price(&mut from_elsewhere).source = Source::Undermine;
        let mut gone = item(10, 3, None, &levels);
        gone.numbers.state = Some(State::Gone);
        for item in [older, from_elsewhere, gone] {
            assert_eq!(words(&item), "10:1 20:3");
        }
    }

    #[test]
    fn it_says_how_many_more_there_are() {
        let levels = [(10, 1), (20, 2)];
        assert_eq!(words(&item(10, 3, None, &levels)), "10*:1 20:3");
        assert_eq!(words(&item(10, 2, None, &levels)), "10*:1 20:3");
        let more = item(10, 12, None, &levels);
        assert_eq!(words(&more), "10*:1 20:3 9 above 20");
    }

    #[test]
    fn a_huge_price_does_not_crash_it() {
        let most = (999_999_999_999, u32::MAX);
        let item = item(most.0, most.1, None, &[most, most, most]);
        let (source, levels) = item.levels.as_ref().unwrap();
        let Some(Row::Level(last)) = rows(&item, levels, *source).pop() else {
            panic!("the last one is a level");
        };
        assert_eq!((last.up_to, last.cost), (3 * i64::from(u32::MAX), i64::MAX));
    }
}
