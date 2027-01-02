//! What's written from top to bottom: lines of text, panels that are as high as what's in them, and what went wrong
//! there.

use eframe::egui::{Color32, Rangef, Rect, Response, Role, Shape, Ui, pos2};

use super::GAP;
use super::frame::SIDE;
use super::look::{self, Type};
use super::parts::{self, Button, Sign};

/// How far what's in a panel is from its border
pub const INSIDE: f32 = 18.0;

/// A place that fills up from the top
pub struct Flow<'a> {
    pub ui: &'a mut Ui,
    /// How wide it is
    pub x: Rangef,
    /// Where the next part starts
    pub y: f32,
    /// How far text is from both sides. Lines and rows take the whole width.
    pub side: f32,
}

impl<'a> Flow<'a> {
    /// What fills up this space, from the top
    pub fn new(ui: &'a mut Ui, space: Rect) -> Self {
        Self {
            ui,
            x: space.x_range(),
            y: space.top(),
            side: 0.0,
        }
    }
}

impl Flow<'_> {
    pub fn gap(&mut self, height: f32) {
        self.y += height;
    }

    /// The next part, over the whole width
    pub fn row(&mut self, height: f32) -> Rect {
        let top = self.y;
        self.y += height;
        Rect::from_x_y_ranges(self.x, top..=self.y)
    }

    /// A line from one side to the other
    pub fn line(&mut self, color: Color32) {
        let row = self.row(1.0);
        parts::line(self.ui.painter(), row.x_range(), row.top(), color);
    }

    /// Text over as many lines as it needs
    pub fn text(&mut self, style: Type, color: Color32, words: &str, role: Role) {
        let x = self.x.shrink(self.side);
        self.text_in(x, style, color, words, role);
    }

    /// The same, but only this wide
    fn text_in(&mut self, x: Rangef, style: Type, color: Color32, words: &str, role: Role) {
        let text = parts::paragraph(self.ui.painter(), x.span(), style, color, words);
        let at = pos2(x.min, self.y);
        let place = Rect::from_min_size(at, text.size());
        parts::lines(self.ui.painter(), at, style, text);
        parts::say(self.ui, words, place, role, words);
        self.y = place.bottom();
    }

    /// What a page is called, and one line about it
    pub fn title(&mut self, title: &str, words: &str) {
        self.text(look::TITLE, look::TEXT_STRONG, title, Role::Heading);
        self.gap(2.0);
        self.text(look::BODY, look::TEXT_SOFT, words, Role::Label);
    }

    /// A panel over the whole width
    pub fn panel(&mut self, inside: impl FnOnce(&mut Flow)) {
        let (top, x) = (self.y, self.x);
        // It's painted under what's in it, and that says how high it is
        let face = self.ui.painter().add(Shape::Noop);
        let mut panel = Flow {
            ui: &mut *self.ui,
            x: x.shrink(2.0),
            y: top + 2.0,
            side: INSIDE,
        };
        inside(&mut panel);
        self.y = panel.y + 2.0;
        let rect = Rect::from_x_y_ranges(x, top..=self.y);
        self.ui.painter().set(face, parts::panel_face(rect));
    }

    /// The heading of a panel, with what it's for under it if that isn't clear
    pub fn head(&mut self, title: &str, words: &str) {
        self.gap(12.0);
        self.text(look::SECTION, look::GOLD, title, Role::Heading);
        if !words.is_empty() {
            self.text(look::CONTROL, look::TEXT_MUTED, words, Role::Label);
        }
        self.gap(8.0);
    }

    /// The left half of what's left, or the right one
    pub fn half(&mut self, is_right: bool) -> Flow<'_> {
        let width = (self.x.span() - GAP) / 2.0;
        let left = if is_right {
            self.x.max - width
        } else {
            self.x.min
        };
        Flow {
            ui: &mut *self.ui,
            x: Rangef::new(left, left + width),
            y: self.y,
            side: self.side,
        }
    }

    /// What went wrong, where the user just pressed something: a sentence or two, and at most one button. It gives the
    /// button.
    pub fn warning(&mut self, words: &str, button: Option<Button>) -> Option<Response> {
        let x = self.x.shrink(self.side);
        let painter = self.ui.painter();
        Sign::Warning.show(painter, pos2(x.min + 9.0, self.y + 11.0));
        let mut words_x = Rangef::new(x.min + 28.0, x.max);
        let top = self.y;
        let left = button.as_ref().map(|button| x.max - button.width(painter));
        if let Some(left) = left {
            words_x.max = left - 10.0;
            self.gap(1.0);
        }
        self.text_in(words_x, look::BODY, look::TEXT_SOFT, words, Role::Alert);
        let (button, left) = button.zip(left)?;
        let button = button.show(self.ui, pos2(left, top - 3.0));
        self.y = self.y.max(button.rect.bottom());
        Some(button)
    }
}

/// A page that scrolls as one, under its title. `space` is where it can be, and `above` is how far down it starts there.
pub fn page(
    ui: &mut Ui,
    id: &str,
    space: Rect,
    above: f32,
    is_new: bool,
    (title, words): (&str, &str),
    inside: impl FnOnce(&mut Flow),
) {
    let mut ui = parts::part_of(ui, id, space);
    parts::list(&ui, is_new).show(&mut ui, |ui| {
        let top = ui.max_rect().top();
        let x = space.x_range().shrink(SIDE);
        let mut page = Flow::new(ui, Rect::from_x_y_ranges(x, top + above..=space.bottom()));
        page.title(title, words);
        page.gap(GAP);
        inside(&mut page);
        page.gap(GAP);
        let all = Rect::from_x_y_ranges(space.x_range(), top..=page.y);
        page.ui.expand_to_include_rect(all);
    });
}
