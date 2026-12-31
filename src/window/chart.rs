//! The panel with the chart: how far the key commodities are from their normal prices, day by day. While there are too
//! few prices for that, it says when things start.

use eframe::egui::{
    Align, Color32, EventFilter, Key, Mesh, Painter, Pos2, Rect, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::State;
use super::facts::{Facts, percent, shade, strong_shade, with_name};
use super::look;
use super::parts::{self, RADIUS};
use crate::dashboard::Item;
use crate::signals::{MONTH, WEEK};
use crate::words::{change, compared};

/// How many days the chart and the table can show
pub const VIEWS: [i64; 3] = [7, 30, 90];

/// The scale ends this far from normal. 0.3 is 30%.
const SCALE: f64 = 0.3;

/// How far under the lines the days are, and the pointer still counts
const DAYS_HEIGHT: f32 = 24.0;

/// The names at the right: how far from the lines, how wide and how far apart
const NAMES_GAP: f32 = 22.0;
const NAMES_WIDTH: f32 = 164.0;
const NAMES_HEIGHT: f32 = 16.0;
const NAMES_APART: f32 = 18.0;

/// How high the panel is on the first day, when there's no chart yet
pub const FIRST_DAY_HEIGHT: f32 = 136.0;

pub fn show(ui: &Ui, rect: Rect, facts: &Facts, state: &mut State) {
    let inner = parts::panel(ui.painter(), rect);
    let words = "Key commodities compared to normal";
    let days = facts.dashboard.days;
    if days < WEEK {
        parts::heading(ui, inner.min + vec2(18.0, 23.0), words);
        if days < 2 {
            first_day(ui, inner);
        } else {
            let start = facts.dashboard.today - MONTH + 1;
            let start = start.max(facts.dashboard.first_day);
            let bottom = inner.top() + 42.0 + if state.is_small { 124.0 } else { 202.0 };
            let chart = Chart::new(facts, inner, inner.top() + 50.0..bottom, start);
            chart.show(ui, state);
            days_so_far(ui, inner, bottom + 30.0, days);
        }
        return;
    }
    let heading = parts::heading(ui, inner.min + vec2(18.0, 26.0), words);
    state
        .hover
        .explain_on(ui, heading.expand2(vec2(0.0, 5.0)), || facts.normal());
    views(ui, inner, facts, state);
    let top = inner.top() + if state.is_small { 95.0 } else { 99.0 };
    figures(ui, inner, facts, state);
    let bottom = top + if state.is_small { 124.0 } else { 202.0 };
    Chart::new(facts, inner, top + 8.0..bottom, facts.first_day()).show(ui, state);
}

/// The switch for how many days to show
fn views(ui: &Ui, inner: Rect, facts: &Facts, state: &mut State) {
    let painter = ui.painter();
    let labels = VIEWS.map(|days| format!("{days} days"));
    let width = |label: &String| {
        // A chosen one is bold. The others don't move because of that.
        let bold = parts::width(painter, look::CONTROL_BOLD, label);
        bold.max(parts::width(painter, look::CONTROL, label)).ceil() + 28.0
    };
    let widths = labels.each_ref().map(width);
    let size = vec2(widths.iter().sum::<f32>() + 4.0, 32.0);
    let right_top = pos2(inner.right() - 12.0, inner.top() + 10.0);
    let group = Rect::from_min_size(right_top - vec2(size.x, 0.0), size);
    let mut left = group.left() + 1.0;
    for ((days, label), width) in VIEWS.into_iter().zip(&labels).zip(widths) {
        let button = Rect::from_min_size(pos2(left, group.top() + 1.0), vec2(width, 30.0));
        left += width + 1.0;
        let id = ui.scope_id().with(("view", days));
        let is_on = state.days == days;
        let control = parts::control(ui, id, button, Role::Button, label);
        control.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, label));
        if control.clicked() {
            state.days = days;
        }
        if state.hover.has_keyboard(ui, &control) {
            state.hover.explain(group, Align::Max, facts.views());
        }
        let (style, color) = if is_on {
            painter.rect_filled(button, 0.0, look::BUTTON);
            (look::CONTROL_BOLD, look::GOLD_VALUE)
        } else if control.hovered() {
            (look::CONTROL, look::TEXT_STRONG)
        } else {
            (look::CONTROL, look::TEXT_SOFT)
        };
        let middle = button.center();
        parts::text(painter, middle, Align::Center, style, color, label);
        if days != VIEWS[2] {
            parts::upright(
                painter,
                button.right(),
                button.y_range(),
                look::CONTROL_BORDER,
            );
        }
        parts::focus_ring(ui, &control, true);
    }
    let border = Stroke::new(1.0, look::CONTROL_BORDER);
    painter.rect_stroke(group, RADIUS, border, StrokeKind::Inside);
    state.hover.explain_on(ui, group, || facts.views());
}

/// The market in five numbers
fn figures(ui: &Ui, inner: Rect, facts: &Facts, state: &mut State) {
    let dashboard = facts.dashboard;
    let middle = dashboard.middle(dashboard.today).map(percent);
    let week_ago = dashboard.middle_a_week_ago();
    let week_ago = week_ago.map(|(_, middle)| percent(middle));
    let [below, near, above] = dashboard.spread();
    let known = |percent: Option<i64>| percent.map_or("\u{2013}".into(), change);
    let strong = look::TEXT_STRONG;
    let color = middle.map_or(strong, strong_shade);
    let at = if state.is_small {
        inner.min + vec2(4.0, 44.0)
    } else {
        inner.min + vec2(0.0, 46.0)
    };
    let space = if state.is_small { 14.0 } else { 18.0 };
    let (blue, coral) = (look::PRICE_BELOW, look::PRICE_ABOVE);
    let figures = [
        (facts.middle_name(), known(middle), color),
        (facts.week_ago_name(), known(week_ago), strong),
        ("Below normal".into(), below.to_string(), blue),
        ("Within 5%".into(), near.to_string(), strong),
        ("Above normal".into(), above.to_string(), coral),
    ];
    let places = row_of_figures(ui, at, space, &figures);
    for (n, place) in places.into_iter().enumerate() {
        state.hover.explain_on(ui, place, || {
            if n < 2 {
                facts.middle()
            } else {
                facts.spread()
            }
        });
    }
}

/// Paints labels with a number under each. It says where they are.
fn row_of_figures(
    ui: &Ui,
    at: Pos2,
    space: f32,
    figures: &[(String, String, Color32)],
) -> Vec<Rect> {
    let painter = ui.painter();
    let mut left = at.x;
    let mut places = vec![];
    for (n, (label, number, color)) in figures.iter().enumerate() {
        if n > 0 {
            parts::upright(painter, left, at.y..=at.y + 47.0, look::LINE);
            left += 1.0;
        }
        let text = |y, style, color, words| {
            let at = pos2(left + space, at.y + y);
            parts::text(painter, at, Align::Min, style, color, words).width()
        };
        let label_width = text(9.5, look::SMALL, look::TEXT_MUTED, label);
        let width = label_width.max(text(33.0, look::FIGURE, *color, number));
        let place = Rect::from_min_size(pos2(left, at.y), vec2(width + 2.0 * space, 47.0));
        parts::say(ui, label, place, Role::Label, &format!("{label}: {number}"));
        left = place.right();
        places.push(place);
    }
    places
}

/// Until the second day, there's nothing to compare.
fn first_day(ui: &Ui, inner: Rect) {
    let soft = look::TEXT_SOFT;
    let figures = [
        ("Days of prices".into(), "1".into(), look::TEXT_STRONG),
        ("Chart starts on".into(), "Day 2".into(), soft),
        ("Signals start on".into(), format!("Day {WEEK}"), soft),
        ("Normal price uses".into(), format!("{MONTH} days"), soft),
    ];
    row_of_figures(ui, inner.min + vec2(0.0, 42.0), 18.0, &figures);
    let bar = Rect::from_min_size(
        inner.min + vec2(18.0, 101.0),
        vec2(inner.width() - 36.0, 8.0),
    );
    let part = |days: usize| days as f32 / MONTH as f32;
    parts::bar(ui.painter(), bar, part(1));
    for day in [2, WEEK] {
        let x = bar.left() + bar.width() * part(day);
        let y = bar.top() - 3.0..=bar.bottom() + 3.0;
        parts::upright(ui.painter(), x.round(), y, look::TEXT_MUTED);
    }
}

/// How many of the days that the normal price comes from there are already
fn days_so_far(ui: &Ui, inner: Rect, top: f32, days: usize) {
    let (painter, y) = (ui.painter(), top + 9.5);
    let (left, right) = (inner.left() + 18.0, inner.right() - 18.0);
    let (label, number) = ("Days in the normal price", format!("{days} of {MONTH}"));
    let (small, muted) = (look::SMALL, look::TEXT_MUTED);
    parts::text(painter, pos2(left, y), Align::Min, small, muted, label);
    let strong = look::TEXT_STRONG;
    parts::text(painter, pos2(right, y), Align::Max, small, strong, &number);
    let place = Rect::from_x_y_ranges(left..=right, top..=top + 34.0);
    parts::say(ui, label, place, Role::Label, &format!("{label}: {number}"));
    let bar = Rect::from_x_y_ranges(left..=right, top + 26.0..=top + 34.0);
    parts::bar(painter, bar, days as f32 / MONTH as f32);
}

struct Chart<'a> {
    facts: &'a Facts<'a>,
    /// Where the lines are
    plot: Rect,
    /// The day at the left side
    start: i64,
    /// The first day of these that has prices
    first: i64,
}

/// A name at the right side, for a line
struct Name<'a> {
    /// It's nothing for the middle one of them all.
    item: Option<&'a Item>,
    percent: i64,
    /// Where the line ends
    at: f32,
    /// Where the name is, halfway up
    y: f32,
}

impl<'a> Chart<'a> {
    fn new(facts: &'a Facts<'a>, inner: Rect, y: std::ops::Range<f32>, start: i64) -> Self {
        let x = inner.left() + 64.0..=inner.right() - 204.0;
        Self {
            facts,
            plot: Rect::from_x_y_ranges(x, y.start..=y.end),
            start,
            first: start.max(facts.dashboard.first_day),
        }
    }

    fn today(&self) -> i64 {
        self.facts.dashboard.today
    }

    fn x(&self, day: i64) -> f32 {
        let part = (day - self.start) as f32 / (self.today() - self.start).max(1) as f32;
        self.plot.left() + self.plot.width() * part
    }

    fn y(&self, against: f64) -> f32 {
        let part = (SCALE - against) / (2.0 * SCALE);
        self.plot.top() + self.plot.height() * part as f32
    }

    /// The same, but at the edge for what's outside the scale
    fn y_inside(&self, against: f64) -> f32 {
        self.y(against.clamp(-SCALE, SCALE))
    }

    /// The day under the pointer
    fn day_at(&self, x: f32) -> i64 {
        let part = (x - self.plot.left()) / self.plot.width().max(1.0);
        let day = self.start + (part * (self.today() - self.start) as f32).round() as i64;
        day.clamp(self.first, self.today())
    }

    /// A line through the days that have a price, or had one before
    fn line(&self, against: impl Fn(i64) -> Option<f64>) -> Vec<Pos2> {
        let days = self.first..=self.today();
        days.filter_map(|day| Some(pos2(self.x(day), self.y(against(day)?))))
            .collect()
    }

    fn line_of(&self, item: &Item) -> Vec<Pos2> {
        self.line(|day| item.against_normal(day))
    }

    fn show(&self, ui: &Ui, state: &mut State) {
        let painter = ui.painter();
        let today = self.today();
        let area = Rect::from_min_max(self.plot.min, self.plot.max + vec2(0.0, DAYS_HEIGHT));
        let (day, near) = self.under_pointer(ui, area, state);

        let mut order: Vec<_> = self.facts.dashboard.key_items().collect();
        order.retain(|item| item.against_normal(today).is_some());
        let distance = |item: &Item| item.against_normal(today).unwrap_or_default();
        order.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
        // The two furthest above, and the two furthest below
        let above = order.len().min(2);
        let below = order.len().saturating_sub(2).max(above);
        let (named, thin) = (
            [&order[..above], &order[below..]].concat(),
            &order[above..below],
        );
        let mut items = order.iter().copied();
        let on = items.find(|item| Some(item.id) == state.item);
        let mut picked = named.clone();
        picked.extend(on.filter(|on| !named.iter().any(|item| item.id == on.id)));

        self.scale(ui);
        let lines = painter.with_clip_rect(self.plot);
        self.wash(&lines);
        for item in thin {
            lines.line(self.line_of(item), Stroke::new(1.0, look::OUTLINE));
        }
        for item in &named {
            lines.line(self.line_of(item), Stroke::new(1.2, look::TEXT_MUTED));
        }
        parts::line(&lines, self.plot.x_range(), self.y(0.0), look::TEXT_MUTED);
        let middle = self.line(|day| self.facts.dashboard.middle(day));
        lines.line(middle, Stroke::new(2.4, look::TEXT_STRONG));
        if let Some(on) = on {
            lines.line(self.line_of(on), Stroke::new(2.0, look::GOLD_VALUE));
        }
        for item in &picked {
            self.beyond(ui, look::TEXT_MUTED, |day| item.against_normal(day));
        }
        self.beyond(ui, look::TEXT_STRONG, |day| {
            self.facts.dashboard.middle(day)
        });
        self.starts_on(ui);
        self.names(ui, &picked, on, state);
        if let Some(day) = day.or(state.day) {
            parts::upright(painter, self.x(day), self.plot.y_range(), look::OUTLINE);
        }
        self.slider(ui, area, state);
        if let Some(day) = day {
            self.explain(state, day, near);
            state.hover.item = near.map(|item| item.id);
        }
    }

    /// The day under the pointer, and the item whose line is closest to it
    fn under_pointer(&self, ui: &Ui, area: Rect, state: &State) -> (Option<i64>, Option<&'a Item>) {
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let Some(pointer) = pointer.filter(|_| state.hover.is_on(ui, area)) else {
            return (None, None);
        };
        let day = self.day_at(pointer.x);
        let items = self.facts.dashboard.key_items();
        let away = |item: &'a Item| {
            let y = self.y_inside(item.against_normal(day)?);
            Some((item, (y - pointer.y).abs()))
        };
        let closest = items.filter_map(away).min_by(|a, b| a.1.total_cmp(&b.1));
        let near = closest.filter(|(_, away)| *away < 20.0);
        (Some(day), near.map(|(item, _)| item))
    }

    /// The lines for normal and the distances from it, with their names, and the days
    fn scale(&self, ui: &Ui) {
        let painter = ui.painter();
        let small = look::CHART;
        for quarter in -2..=2 {
            let percent = 15 * quarter;
            let y = self.y(percent as f64 / 100.0);
            let at = pos2(self.plot.left() - 8.0, y);
            if quarter == 0 {
                let soft = look::TEXT_SOFT;
                parts::text(painter, at, Align::Max, small, soft, "Normal");
                continue;
            }
            parts::line(painter, self.plot.x_range(), y, look::ROW_LINE);
            let muted = look::TEXT_MUTED;
            parts::text(painter, at, Align::Max, small, muted, &change(percent));
        }
        let days = self.today() - self.start + 1;
        let step = match days {
            ..=7 => 1,
            8..=30 => 7,
            _ => 14,
        };
        let y = self.plot.bottom() + 14.0;
        let mut last = String::new();
        for day in (self.first..=self.today()).rev().step_by(step) {
            let name = self.facts.short_day_name(day);
            // Two days can have the same date here, which is only written once
            if name != last {
                let (at, muted) = (pos2(self.x(day), y), look::TEXT_MUTED);
                parts::text(painter, at, Align::Center, small, muted, &name);
            }
            last = name;
        }
    }

    /// Says when the prices start, if that's after the left side: before the lines, or over them if there's no room.
    fn starts_on(&self, ui: &Ui) {
        if self.first == self.start {
            return;
        }
        let date = self.facts.clock.date(self.facts.dated(self.first));
        let words = format!("Prices start on {date}");
        let (painter, style) = (ui.painter(), look::CHART);
        let left = self.x(self.first) - 12.0 - parts::width(painter, style, &words);
        let at = pos2(left.max(self.plot.left() + 8.0), self.plot.top() + 14.0);
        let soft = look::TEXT_SOFT;
        let place = parts::text(painter, at, Align::Min, style, soft, &words);
        parts::say(ui, "start", place, Role::Label, &words);
    }

    /// Fills the space between the middle line and normal.
    fn wash(&self, painter: &Painter) {
        let normal = self.y(0.0);
        let mut fill = Mesh::default();
        let mut corner = |at: Pos2, color: Color32| {
            fill.colored_vertex(at, color.gamma_multiply(look::WASH));
            fill.vertices.len() as u32 - 1
        };
        let side = |y| {
            if y < normal {
                look::PRICE_ABOVE
            } else {
                look::PRICE_BELOW
            }
        };
        let mut corners = vec![];
        let line = self.line(|day| self.facts.dashboard.middle(day));
        for pair in line.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let mut between = |a: Pos2, b: Pos2| {
                // One of them can be on normal itself
                let color = side(if a.y == normal { b.y } else { a.y });
                let four = [a, b, pos2(a.x, normal), pos2(b.x, normal)];
                let [a, b, under_a, under_b] = four.map(|at| corner(at, color));
                corners.extend([a, b, under_a, b, under_a, under_b]);
            };
            if (a.y - normal) * (b.y - normal) < 0.0 {
                let crossing = a.lerp(b, (a.y - normal) / (a.y - b.y));
                let crossing = pos2(crossing.x, normal);
                between(a, crossing);
                between(crossing, b);
            } else {
                between(a, b);
            }
        }
        fill.indices = corners;
        painter.add(fill);
    }

    /// If a line ends outside the scale, this shows where it left, and goes along the edge from there to its name.
    fn beyond(&self, ui: &Ui, color: Color32, against: impl Fn(i64) -> Option<f64>) {
        let Some(now) = against(self.today()) else {
            return;
        };
        if now.abs() <= SCALE {
            return;
        }
        let is_above = now > 0.0;
        let edge = SCALE.copysign(now);
        let is_beyond = |against: f64| {
            if is_above {
                against > SCALE
            } else {
                against < -SCALE
            }
        };
        let days = (self.first..self.today()).rev();
        let mut left = self.x(self.first);
        for day in days {
            // On a day without a price, it can't have been outside
            let before = against(day).unwrap_or_default();
            if !is_beyond(before) {
                let after = against(day + 1).unwrap_or(now);
                let part = (edge - before) / (after - before);
                left = self.x(day) + (self.x(day + 1) - self.x(day)) * part as f32;
                break;
            }
        }
        let y = self.y(edge);
        let up = if is_above { -1.0 } else { 1.0 };
        let painter = ui.painter();
        let edge = [pos2(left + 6.0, y), pos2(self.plot.right(), y)];
        if edge[0].x < edge[1].x {
            painter.extend(Shape::dashed_line(&edge, Stroke::new(1.2, color), 3.0, 3.0));
        }
        let arrow = [(-4.0, -up), (4.0, -up), (0.0, 6.0 * up)];
        let arrow = arrow.map(|(x, away)| pos2(left + x, y + away)).to_vec();
        painter.add(Shape::convex_polygon(arrow, color, Stroke::NONE));
    }

    /// Names the lines that stand out, and the one that the user is on.
    fn names(&self, ui: &Ui, picked: &[&'a Item], on: Option<&Item>, state: &mut State) {
        let today = self.today();
        let mut names = vec![];
        let name = |item: Option<&'a Item>, against: f64, percent| {
            let at = self.y_inside(against);
            Name {
                item,
                percent,
                at,
                y: at,
            }
        };
        for item in picked {
            let numbers = &item.numbers;
            if let (Some(against), Some(percent)) =
                (item.against_normal(today), numbers.against_normal())
            {
                names.push(name(Some(item), against, percent));
            }
        }
        if let Some(middle) = self.facts.dashboard.middle(today) {
            names.push(name(None, middle, percent(middle)));
        }
        names.sort_by(|a, b| a.at.total_cmp(&b.at));
        spread_out(&mut names, self.plot);

        let painter = ui.painter();
        for name in &names {
            let line = [
                pos2(self.plot.right() + 3.0, name.at),
                pos2(self.plot.right() + 18.0, name.y),
            ];
            painter.line_segment(line, Stroke::new(1.0, look::OUTLINE));
            let left = self.plot.right() + NAMES_GAP;
            let place = Rect::from_min_size(
                pos2(left, name.y - NAMES_HEIGHT / 2.0),
                vec2(NAMES_WIDTH, NAMES_HEIGHT),
            );
            let is_on = name.item.is_some() && name.item.map(|item| item.id) == on.map(|on| on.id);
            let (style, color, words) = match name.item {
                Some(item) if is_on => (look::CHART, look::GOLD_VALUE, item.name.clone()),
                Some(item) => (look::CHART, look::TEXT_SOFT, item.name.clone()),
                None => (
                    look::CHART_BOLD,
                    look::TEXT_STRONG,
                    self.facts.middle_name(),
                ),
            };
            let number = pos2(left + 42.0, name.y);
            let (bold, shade) = (look::CHART_BOLD, shade(name.percent));
            let value = change(name.percent);
            parts::text(painter, number, Align::Max, bold, shade, &value);
            let at = pos2(left + 49.0, name.y);
            let width = NAMES_WIDTH - 49.0;
            let is_cut_off = parts::text_within(painter, at, width, style, color, &words);
            let is_on = state.hover.explain_on(ui, place, || match name.item {
                Some(item) if is_cut_off => with_name(self.facts.against_normal(item), item),
                Some(item) => self.facts.against_normal(item),
                None => self.facts.middle(),
            });
            if is_on {
                state.hover.item = name.item.map(|item| item.id);
            }
        }
    }

    /// Lets the keyboard move along the days.
    fn slider(&self, ui: &Ui, area: Rect, state: &mut State) {
        let id = ui.scope_id().with("day on the chart");
        let slider = ui.interact(area, id, Sense::focusable_noninteractive());
        if slider.has_focus() {
            let today = self.today();
            let filter = EventFilter {
                horizontal_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
            let steps = ui.input(|input| {
                let presses = |key| input.num_presses(key) as i64;
                presses(Key::ArrowRight) - presses(Key::ArrowLeft)
            });
            let day = state.day.unwrap_or(today) + steps;
            state.day = Some(day.clamp(self.first, today));
        } else {
            state.day = None;
        }
        let day = state.day.unwrap_or(self.today());
        slider.widget_info(|| {
            let label = "Day on the chart. Use the left and right arrow keys";
            let mut info = WidgetInfo::slider(true, day as f64, label);
            info.current_text_value = Some(self.words(day));
            info
        });
        parts::focus_ring(ui, &slider, true);
        if state.hover.has_keyboard(ui, &slider) {
            self.explain(state, day, None);
        }
    }

    /// A day in words, for screen readers
    fn words(&self, day: i64) -> String {
        let name = self.facts.day_name(day);
        let middle = self.facts.dashboard.middle(day).map(percent);
        let middle = middle.map_or(String::new(), |middle| compared(middle, "normal"));
        format!("{name}. {}: {middle}", self.facts.middle_name())
    }

    fn explain(&self, state: &mut State, day: i64, item: Option<&Item>) {
        let x = self.x(day);
        let y = self.plot.top()..=self.plot.bottom() + DAYS_HEIGHT;
        let what = Rect::from_x_y_ranges(x..=x, y);
        let details = self.facts.day(day, item);
        state.hover.explain(what, Align::Center, details);
    }
}

/// Moves names apart until none covers another, and up if the last one is too low. Above the chart are the figures, so
/// no name goes there.
fn spread_out(names: &mut [Name], plot: Rect) {
    for _ in 0..40 {
        for n in 1..names.len() {
            let overlap = NAMES_APART - (names[n].y - names[n - 1].y);
            if overlap > 0.0 {
                names[n].y += overlap / 2.0;
                names[n - 1].y -= overlap / 2.0;
            }
        }
    }
    let lowest = plot.bottom() - 4.0;
    let too_low = names.last().map_or(0.0, |last| (last.y - lowest).max(0.0));
    let mut highest = plot.top() - 5.0;
    for name in names {
        name.y = (name.y - too_low).max(highest);
        highest = name.y + NAMES_APART;
    }
}
