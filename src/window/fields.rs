//! What the user types in or ticks.

use std::sync::Arc;

use eframe::egui::text::{CCursorRange, TextWrapping};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Align2, Color32, Context, CursorIcon, EventFilter, Frame, Galley, Id, Margin, Options,
    Pos2, Rect, Response, Role, Sense, Stroke, SurrenderFocusOn, TextBuffer, TextEdit, Ui, Vec2,
    WidgetInfo, pos2,
};

use super::look::{self, Type};
use super::parts;

/// A line of text that the user can change
pub struct Field<'a> {
    pub id: Id,
    /// What a screen reader calls it
    pub name: &'a str,
    /// What's there as long as it's empty
    pub hint: &'a str,
    pub style: Type,
    pub color: Color32,
    /// How far the text is from both sides
    pub sides: [f32; 2],
    /// The side that it starts at
    pub end: Align,
    pub most_letters: usize,
}

impl Field<'_> {
    /// Shows it. If the pointer is on its menu, a press there doesn't leave the field.
    pub fn show(&self, ui: &mut Ui, rect: Rect, text: &mut String, is_on_menu: bool) -> Response {
        let painter = ui.painter();
        parts::face(painter, rect, look::FIELD, look::CONTROL_BORDER);
        let (left, right) = (rect.left() + self.sides[0], rect.right() - self.sides[1]);
        if text.is_empty() {
            let galley = self.lay_out(ui, self.hint, look::TEXT_MUTED, right - left);
            let x = if self.end == Align::Max {
                right - galley.size().x
            } else {
                left
            };
            let at = pos2(x, rect.center().y - self.style.line / 2.0);
            parts::lines(painter, at, self.style, galley);
        }

        // The design's line of text stands a little higher or lower than egui's
        let sample = self.lay_out(ui, "0", self.color, f32::INFINITY);
        let lower = (self.style.baseline() - parts::baseline(&sample)).round();
        let above = (rect.height() - self.style.line) / 2.0;
        let margin = Margin {
            left: self.sides[0] as i8,
            right: self.sides[1] as i8,
            top: (above + lower) as i8,
            bottom: (above - lower) as i8,
        };
        let keys = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            tab: false,
        };
        let mut layout = |ui: &Ui, text: &dyn TextBuffer, _: f32| {
            self.lay_out(ui, text.as_str(), self.color, f32::INFINITY)
        };
        let mut part = parts::part_of(ui, self.id, rect);
        let field = TextEdit::singleline(text)
            .id(self.id)
            .font(self.style.font())
            .layouter(&mut layout)
            .frame(Frame::new().inner_margin(margin))
            .min_size(rect.size())
            .desired_width(rect.width())
            .align(Align2([self.end, Align::Min]))
            .char_limit(self.most_letters)
            .event_filter(keys)
            .return_key(None);
        let leave_on = |when| {
            let set = |options: &mut Options| {
                std::mem::replace(&mut options.input_options.surrender_focus_on, when)
            };
            ui.ctx().options_mut(set)
        };
        let before = is_on_menu.then(|| leave_on(SurrenderFocusOn::Never));
        let field = field.show(&mut part).response.response;
        before.map(leave_on);

        // A field gets the keyboard as soon as the pointer is pressed on it, and the cursor is where that was
        let is_by_pointer = field.is_pointer_button_down_on() || parts::has_clicked(ui.ctx());
        if field.gained_focus() && !is_by_pointer {
            // As everywhere else, typing replaces what's in a field that the keyboard comes to
            select_all(ui.ctx(), self.id, text);
            ui.ctx()
                .request_discard("everything in the field is selected");
        }
        let field = field.accessible_name(self.name);
        parts::focus_ring(ui, &field, false);
        field
    }

    fn lay_out(&self, ui: &Ui, text: &str, color: Color32, width: f32) -> Arc<Galley> {
        let mut job = parts::job(self.style, color, text);
        job.wrap = TextWrapping::truncate_at_width(width);
        ui.painter().layout_job(job)
    }

    /// The same field while nobody can type in it
    pub fn show_off(&self, ui: &Ui, rect: Rect, text: &str) {
        let info = || WidgetInfo {
            current_text_value: Some(text.into()),
            ..WidgetInfo::labeled(Role::TextInput, false, self.name)
        };
        parts::off(ui, self.id, rect, info);
        let painter = ui.painter();
        parts::face(painter, rect, look::FIELD, look::CONTROL_BORDER);
        let (left, right) = (rect.left() + self.sides[0], rect.right() - self.sides[1]);
        let at = pos2(
            left + (right - left) * self.end.to_factor(),
            rect.center().y,
        );
        parts::text(painter, at, self.end, self.style, look::TEXT_MUTED, text);
    }
}

/// A box to tick. `rect` is everything that ticks it, such as its label, and `at` is the box's top left corner.
pub fn checkbox(ui: &Ui, id: Id, rect: Rect, at: Pos2, name: &str, is_on: bool) -> Response {
    let control = ui.interact(rect, id, Sense::click());
    control.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_on, name));
    let control = control.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let place = Rect::from_min_size(at.round(), Vec2::splat(18.0));
    if is_on {
        parts::face(painter, place, look::GOLD, look::GOLD);
        let line = Stroke::new(2.2, look::PANEL);
        parts::tick_in(painter, place.center(), 16.0, line);
    } else {
        parts::face(painter, place, look::FIELD, look::OUTLINE);
    }
    parts::focus_ring_at(ui, &control, place, false);
    control
}

/// Selects everything in a field. Typing starts again then.
pub fn select_all(ctx: &Context, id: Id, text: &str) {
    let mut field = TextEditState::load(ctx, id).unwrap_or_default();
    let all = CCursorRange::select_all_str(text);
    field.cursor.set_char_range(Some(all));
    field.store(ctx, id);
}
