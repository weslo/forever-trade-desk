//! The days along a chart: where each one is, its name, and how the pointer and the keyboard move along them.

use eframe::egui::{
    Align, EventFilter, Key, Pos2, Rangef, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};

use super::State;
use super::facts::Facts;
use super::look;
use super::parts;
use crate::dashboard::Item;

/// How far under the chart the names of the days are, and the pointer still counts
pub const DAYS_HEIGHT: f32 = 24.0;

pub struct Axis<'a> {
    pub facts: &'a Facts<'a>,
    /// Whose chart it is. It's nothing for the whole market.
    pub item: Option<&'a Item>,
    /// The left side, and the right side with the market's newest day
    pub x: Rangef,
    /// The day at the left side
    pub start: i64,
    /// The first day of these that has prices
    pub first: i64,
}

impl Axis<'_> {
    pub fn today(&self) -> i64 {
        self.facts.dashboard.today
    }

    pub fn x(&self, day: i64) -> f32 {
        let part = (day - self.start) as f32 / (self.today() - self.start).max(1) as f32;
        self.x.min + self.x.span() * part
    }

    /// The day under the pointer, and where that is
    pub fn under_pointer(&self, ui: &Ui, area: Rect, state: &State) -> Option<(i64, Pos2)> {
        let pointer = ui.input(|input| input.pointer.latest_pos())?;
        if !state.hover.is_on(ui, area) {
            return None;
        }
        let part = (pointer.x - self.x.min) / self.x.span().max(1.0);
        let day = self.start + (part * (self.today() - self.start) as f32).round() as i64;
        Some((day.clamp(self.first, self.today()), pointer))
    }

    /// Writes the names of some of the days under a chart that ends at `bottom`.
    pub fn names(&self, ui: &Ui, bottom: f32) {
        let step = match self.today() - self.start + 1 {
            ..=7 => 1,
            8..=30 => 7,
            _ => 14,
        };
        let mut last = String::new();
        for day in (self.first..=self.today()).rev().step_by(step) {
            let name = self.facts.short_day_name(self.item, day);
            // Two days can have the same date here, which is only written once
            if name != last {
                let (at, muted) = (pos2(self.x(day), bottom + 14.0), look::TEXT_MUTED);
                parts::text(ui.painter(), at, Align::Center, look::CHART, muted, &name);
            }
            last = name;
        }
    }

    /// Says when the prices start, if that's after the left side: before the lines, or under them if there's no room.
    pub fn starts_on(&self, ui: &Ui, top: f32) {
        if self.first > self.start {
            let date = self.facts.dated_by(self.item, self.first);
            let words = format!("Prices start on {}", self.facts.clock.date(date));
            self.note(ui, top, self.x(self.first) - 12.0, &words);
        }
    }

    /// Writes something short where a chart has no lines. It ends at `right` if it has room for that.
    pub fn note(&self, ui: &Ui, top: f32, right: f32, words: &str) {
        let (painter, style) = (ui.painter(), look::CHART);
        let width = parts::width(painter, style, words);
        let at = pos2((right - width).max(self.x.min + 8.0), top + 14.0);
        let soft = look::TEXT_SOFT;
        // The lines behind the chart stop around it
        let behind = Rect::from_min_size(at - vec2(4.0, 8.0), vec2(width + 8.0, 16.0));
        painter.rect_filled(behind, 0.0, look::PANEL);
        let place = parts::text(painter, at, Align::Min, style, soft, words);
        parts::say(ui, "note", place, Role::Label, words);
    }

    /// Lets the keyboard move along the days, and gives the day that it's on. `words` say what's there then, for screen
    /// readers.
    pub fn slider(
        &self,
        ui: &Ui,
        area: Rect,
        words: impl Fn(i64) -> String,
        state: &mut State,
    ) -> Option<i64> {
        let id = ui.scope_id().with("day on the chart");
        let slider = ui.interact(area, id, Sense::focusable_noninteractive());
        if parts::is_focused(ui.ctx(), id) {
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
            info.current_text_value = Some(words(day));
            info
        });
        parts::focus_ring(ui, &slider, true);
        state.hover.has_keyboard(ui, &slider).then_some(day)
    }
}
