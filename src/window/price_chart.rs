//! The chart on an item's page: what the item cost each day, its fair price then, and how many were listed.

use eframe::egui::{Align, Color32, Painter, Pos2, Rect, Role, Shape, Stroke, Ui, pos2, vec2};

use super::State;
use super::axis::{Axis, DAYS_HEIGHT};
use super::chart::spread_out;
use super::facts::Facts;
use super::look::{self, Type};
use super::parts::{self, Details};
use crate::dashboard::Item;
use crate::fair_price;
use crate::words::{count, money};

/// How many lines there are behind the chart at most, each with its price
const MOST_TICKS: i64 = 5;

/// How far the names at the right are from the chart
const NAMES_GAP: f32 = 12.0;

pub fn show(ui: &Ui, rect: Rect, item: &Item, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let (top, sources) = (inner.top() + 12.0, facts.sources_shown(item));
    parts::panel_head(ui, inner, top, 18.0, "Daily price", &sources);
    Chart::new(inner, item, facts, state.is_small).show(ui, state);
}

struct Chart<'a> {
    facts: &'a Facts<'a>,
    item: &'a Item,
    days: Axis<'a>,
    /// Where the prices are, and under them how many were listed
    plot: Rect,
    bars: Rect,
    /// The last day that has a price. It's nothing if that's before the left side, or if there's none at all.
    last: Option<i64>,
    scale: Scale,
    /// What the item cost on each day that has a price, for working out the fair price
    prices: Vec<(i64, i64)>,
}

impl<'a> Chart<'a> {
    fn new(inner: Rect, item: &'a Item, facts: &'a Facts<'a>, is_small: bool) -> Self {
        let (left, right, gap, height) = if is_small {
            (70.0, 136.0, 26.0, 44.0)
        } else {
            (72.0, 146.0, 24.0, 52.0)
        };
        let x = inner.left() + left..=inner.right() - right;
        let bottom = inner.bottom() - 30.0;
        let bars = Rect::from_x_y_ranges(x.clone(), bottom - height..=bottom);
        let plot = Rect::from_x_y_ranges(x, inner.top() + 50.0..=bars.top() - gap);

        let start = facts.first_day();
        let first = item.daily.first().map(|price| price.day());
        let last = item.last().map(|price| price.day());
        let days = Axis {
            facts,
            item: Some(item),
            x: plot.x_range(),
            start,
            first: first.map_or(start, |first| first.clamp(start, facts.dashboard.today)),
        };
        let prices = item.daily.iter().map(|price| (price.day(), price.price));
        let mut chart = Self {
            facts,
            item,
            days,
            plot,
            bars,
            last: last.filter(|last| *last >= start),
            scale: Scale::default(),
            prices: prices.collect(),
        };
        let shown = chart.shown();
        let all = shown
            .iter()
            .flat_map(|&(_, price, fair)| [Some(price), fair]);
        chart.scale = Scale::of(all.chain([item.numbers.normal]).flatten());
        chart
    }

    /// The days that the lines go along, with the price and the fair price. On a day without a price, both stay the
    /// same.
    fn shown(&self) -> Vec<(i64, i64, Option<i64>)> {
        let Some(last) = self.last else {
            return vec![];
        };
        let days = self.days.first..=last;
        let shown = days.filter_map(|day| {
            let price = self.item.on(day)?;
            let fair = fair_price::on(price.day(), &self.prices);
            Some((day, price.price, fair))
        });
        shown.collect()
    }

    fn y(&self, price: i64) -> f32 {
        let Scale { low, high, .. } = self.scale;
        let part = (price - low) as f64 / (high - low).max(1) as f64;
        self.plot.bottom() - self.plot.height() * part as f32
    }

    fn show(&self, ui: &Ui, state: &mut State) {
        let painter = ui.painter();
        // The pointer doesn't have to be on a line, and at the sides not quite on the chart
        let area = Rect::from_min_max(
            self.plot.min - vec2(6.0, 0.0),
            self.bars.max + vec2(6.0, DAYS_HEIGHT),
        );
        self.bars(painter);
        self.days.names(ui, self.bars.bottom());
        let Some(last) = self.last else {
            let words = match self.item.last() {
                Some(price) => format!("Last price {}", self.facts.on(price.dated())),
                None => "No prices yet".into(),
            };
            self.days.note(ui, self.plot.top(), 0.0, &words);
            return;
        };

        self.ticks(ui);
        self.days.starts_on(ui, self.plot.top());
        let shown = self.shown();
        let line = |price: i64, color| {
            let y = self.y(price) - 0.5;
            parts::line(painter, self.plot.x_range(), y, color);
        };
        if let Some(normal) = self.item.numbers.normal {
            line(normal, look::OUTLINE);
        }
        self.fair_price(painter, &shown);
        let place = |(day, price, _): &(i64, i64, _)| pos2(self.days.x(*day), self.y(*price));
        let prices: Vec<_> = shown.iter().map(place).collect();
        let end = prices.last().copied();
        painter.add(Shape::line(prices, Stroke::new(2.4, look::TEXT_STRONG)));
        if let Some(end) = end {
            self.end(painter, end);
        }
        self.names(ui, last, state);

        let pointer = self.days.under_pointer(ui, area, state);
        let day = pointer.map(|(day, _)| day);
        if let Some(day) = day.or(state.day) {
            let y = self.plot.top()..=self.bars.bottom();
            parts::upright(painter, self.days.x(day), y, look::OUTLINE);
        }
        let details = |day| self.facts.on_day(self.item, day);
        let keyboard = self
            .days
            .slider(ui, area, |day| details(day).words(), state);
        if let Some(day) = day.or(keyboard) {
            let x = self.days.x(day);
            let what = Rect::from_x_y_ranges(x..=x, area.y_range());
            state.hover.explain(what, Align::Center, details(day));
        }
    }

    /// The lines behind the chart, with their prices
    fn ticks(&self, ui: &Ui) {
        let (painter, muted) = (ui.painter(), look::TEXT_MUTED);
        for price in self.scale.ticks() {
            let y = self.y(price);
            parts::line(painter, self.plot.x_range(), y - 0.5, look::ROW_LINE);
            let at = pos2(self.plot.left() - 8.0, y);
            let style = look::CHART_PRICE;
            parts::text(painter, at, Align::Max, style, muted, &money(price));
        }
    }

    /// The fair price is a dashed line, with a gap where there isn't one.
    fn fair_price(&self, painter: &Painter, shown: &[(i64, i64, Option<i64>)]) {
        let dash = Stroke::new(1.5, look::TEXT_MUTED);
        for piece in shown.split(|(_, _, fair)| fair.is_none()) {
            let place = |&(day, _, fair): &(i64, i64, Option<i64>)| {
                Some(pos2(self.days.x(day), self.y(fair?)))
            };
            let piece: Vec<_> = piece.iter().filter_map(place).collect();
            if piece.len() > 1 {
                painter.extend(Shape::dashed_line(&piece, dash, 5.0, 4.0));
            }
        }
    }

    /// The line ends in a gold dot at the price now, or in an open one if nobody is selling the item any more.
    fn end(&self, painter: &Painter, at: Pos2) {
        if self.item.numbers.price_now().is_some() {
            painter.circle_filled(at, 4.0, look::GOLD_VALUE);
        } else {
            let edge = Stroke::new(2.0, look::TEXT_STRONG);
            painter.circle(at, 4.0, look::PANEL, edge);
        }
    }

    /// How many were listed each day, if the source says
    fn bars(&self, painter: &Painter) {
        let (bars, muted) = (self.bars, look::TEXT_MUTED);
        let listed = self.item.daily.iter().filter_map(|price| {
            let is_shown = price.day() >= self.days.start;
            Some((price.day(), price.quantity.filter(|_| is_shown)?))
        });
        let listed: Vec<_> = listed.collect();
        let most = listed.iter().map(|(_, listed)| *listed).max();
        if let Some(most) = most.filter(|most| *most > 0) {
            let days = (self.facts.view - 1).max(1) as f32;
            let width = (bars.width() / days * 0.66).min(14.0);
            for (day, listed) in listed {
                let height = bars.height() * listed as f32 / most as f32;
                let x = self.days.x(day);
                let bar = Rect::from_x_y_ranges(
                    x - width / 2.0..=x + width / 2.0,
                    bars.bottom() - height..=bars.bottom(),
                );
                painter.rect_filled(bar, 0.0, look::OUTLINE);
            }
            let at = pos2(bars.left() - 8.0, bars.top());
            for (away, words) in [(0.0, &*count(most)), (17.0, "listed")] {
                let at = at + vec2(0.0, away);
                parts::text(painter, at, Align::Max, look::CHART, muted, words);
            }
        }
        parts::line(painter, bars.x_range(), bars.bottom() - 0.5, look::LINE);
    }

    /// Names the lines at the right, with their prices.
    fn names(&self, ui: &Ui, last: i64, state: &mut State) {
        type Name<'a> = (&'a str, i64, Type, Color32, &'a dyn Fn() -> Details);
        let numbers = &self.item.numbers;
        let price = self.item.on(last).map(|price| price.price);
        let (facts, item) = (self.facts, self.item);
        let about_normal = || facts.normal_price(item);
        let about_fair = || facts.fair(item);
        let about_price = || facts.price(item);
        let (style, soft) = (look::CHART_PRICE, look::TEXT_SOFT);
        let mut names: Vec<Name> = vec![];
        names.extend(
            numbers
                .normal
                .map(|normal| ("Normal", normal, style, soft, &about_normal as _)),
        );
        names.extend(
            numbers
                .fair
                .map(|fair| ("Fair", fair, style, soft, &about_fair as _)),
        );
        names.extend(price.map(|price| {
            if numbers.price_now().is_some() {
                let (bold, gold) = (look::CHART_PRICE_BOLD, look::GOLD_VALUE);
                ("Now", price, bold, gold, &about_price as _)
            } else {
                ("Last", price, style, soft, &about_price as _)
            }
        }));
        names.sort_by(|a, b| self.y(a.1).total_cmp(&self.y(b.1)));
        let mut heights: Vec<_> = names.iter().map(|name| self.y(name.1)).collect();
        spread_out(&mut heights, self.plot);
        for ((name, price, style, color, details), y) in names.into_iter().zip(heights) {
            let words = format!("{name} {}", money(price));
            let at = pos2(self.plot.right() + NAMES_GAP, y);
            let place = parts::text(ui.painter(), at, Align::Min, style, color, &words);
            parts::say(ui, name, place, Role::Label, &words);
            state.hover.explain_on(ui, place, details);
        }
    }
}

/// The prices at the bottom and the top of a chart, and how far apart the lines between them are
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Scale {
    low: i64,
    high: i64,
    step: i64,
}

impl Scale {
    /// Has room for all of these prices, and a little more.
    fn of(prices: impl Iterator<Item = i64> + Clone) -> Self {
        let (Some(lowest), Some(highest)) = (prices.clone().min(), prices.max()) else {
            return Self::default();
        };
        let (low, high) = (lowest as f64 * 0.98, highest as f64 * 1.01);
        let unit = ((high - low) / 5.0).max(1.0).log10().floor();
        let unit = 10_f64.powf(unit).round();
        let low = ((low / unit).floor() * unit) as i64;
        let high = ((high / unit).ceil() * unit) as i64;
        let mut scale = Self {
            low,
            high: high.max(low + 1),
            step: 0,
        };
        // Silver isn't written from 100g on, and copper isn't from 1g on
        let least = match scale.high {
            1_000_000.. => 10_000,
            10_000.. => 100,
            _ => 1,
        };
        let steps = (0..).flat_map(|zeros| {
            let ten = 10_i64.pow(zeros);
            let quarter = if zeros == 0 { 2 } else { ten * 5 / 2 };
            [ten, quarter, ten * 5]
        });
        for step in steps {
            scale.step = least * step;
            if scale.count() <= MOST_TICKS {
                break;
            }
        }
        scale
    }

    /// How many lines there are. With a small step, that can be a lot.
    fn count(self) -> i64 {
        self.high.div_euclid(self.step) - (self.low - 1).div_euclid(self.step)
    }

    /// Where the lines are
    fn ticks(self) -> impl Iterator<Item = i64> {
        let step = self.step.max(1);
        let first = self.low.div_euclid(step) * step;
        let first = if first < self.low {
            first + step
        } else {
            first
        };
        (first..=self.high).step_by(step as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(prices: &[i64]) -> (i64, i64, Vec<i64>) {
        let scale = Scale::of(prices.iter().copied());
        (scale.low, scale.high, scale.ticks().collect())
    }

    #[test]
    fn the_scale_has_round_prices() {
        for (prices, low, high, ticks) in [
            // 1g 53s to 2g 18s
            (
                &[15_300, 21_800][..],
                14_000,
                23_000,
                &[15_000, 17_500, 20_000, 22_500][..],
            ),
            // 31s to 44s
            (&[3_100, 4_400], 3_000, 4_500, &[3_000, 3_500, 4_000, 4_500]),
            // 84g to 131g, so there's no silver
            (
                &[840_000, 1_310_000],
                820_000,
                1_330_000,
                &[900_000, 1_000_000, 1_100_000, 1_200_000, 1_300_000],
            ),
            // A few copper
            (&[3, 5], 2, 6, &[2, 3, 4, 5, 6]),
            (&[1], 0, 2, &[0, 1, 2]),
        ] {
            let (ticks, expected) = (scale(prices), (low, high, ticks.to_vec()));
            assert_eq!(ticks, expected, "{prices:?}");
        }
    }

    #[test]
    fn every_scale_has_a_few_lines_with_different_prices() {
        let mut price = 1;
        while price < 1_000_000_000_000 {
            for times in [0, 1, 2, 7, 13, 40, 99, 1_000, 100_000] {
                let highest = (price + price * times / 30).min(999_999_999_999);
                let (low, high, ticks) = scale(&[price, highest]);
                let about = format!("{price} to {highest}: {low} to {high}, {ticks:?}");
                assert!(low <= price && high > highest, "{about}");
                assert!((2..=5).contains(&ticks.len()), "{about}");
                let scale = Scale::of([price, highest].into_iter());
                assert_eq!(scale.count(), ticks.len() as i64, "{about}");
                let mut words: Vec<_> = ticks.iter().map(|price| money(*price)).collect();
                words.dedup();
                assert_eq!(words.len(), ticks.len(), "{about}");
                // Nothing of a line's price is cut off
                let least = |price| match price {
                    1_000_000.. => 10_000,
                    10_000.. => 100,
                    _ => 1,
                };
                let is_whole = |price: &i64| price % least(*price) == 0;
                assert!(ticks.iter().all(is_whole), "{about}");
            }
            price = price * 17 / 10 + 1;
        }
    }

    #[test]
    fn a_scale_without_prices_does_not_crash() {
        assert_eq!(Scale::of([].into_iter()), Scale::default());
    }
}
