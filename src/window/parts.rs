//! What every part of the window is made of: text, panels, buttons, icons and hover details.

use std::f32::consts::PI;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

use eframe::egui::accesskit::Live;
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::epaint::RectShape;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align, Color32, Context, CursorIcon, Event, FocusDirection, Galley, Id, IdSalt, Key, LayerId,
    Mesh, Order, Painter, Pos2, Rangef, Rect, Response, Role, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, pos2, scroll_area, vec2,
};

use super::frame::STATUS_HEIGHT;
use super::look::{self, Type};

/// The corners of a panel, and of a control
pub const PANEL_RADIUS: f32 = 6.0;
pub const RADIUS: f32 = 4.0;

/// The height of a button
pub const BUTTON_HEIGHT: f32 = 32.0;

/// How wide hover details are
const DETAILS_WIDTH: f32 = 300.0;

pub fn job(style: Type, color: Color32, text: &str) -> LayoutJob {
    let format = TextFormat {
        font_id: style.font(),
        color,
        line_height: Some(style.line),
        ..TextFormat::default()
    };
    if style.word_space == 0.0 {
        return LayoutJob::single_section(text.into(), format);
    }
    let mut job = LayoutJob::default();
    for (n, word) in text.split_inclusive(' ').enumerate() {
        let space = if n == 0 { 0.0 } else { style.word_space };
        job.append(word, space, format.clone());
    }
    job
}

/// Paints one line of text. `at` is its left end, its middle or its right end, halfway up.
pub fn text(
    painter: &Painter,
    at: Pos2,
    end: Align,
    style: Type,
    color: Color32,
    text: &str,
) -> Rect {
    let text = painter.layout_job(job(style, color, text));
    paint(painter, at, end, style, text)
}

/// Paints one line of text from its left end. Where there's no more room, it ends in "…", and this says so.
pub fn text_within(
    painter: &Painter,
    at: Pos2,
    width: f32,
    style: Type,
    color: Color32,
    text: &str,
) -> bool {
    let mut job = job(style, color, text);
    job.wrap = TextWrapping::truncate_at_width(width);
    let text = painter.layout_job(job);
    let is_cut_off = text.elided;
    paint(painter, at, Align::Min, style, text);
    is_cut_off
}

/// Paints pieces of text one after another, and says where the last one ends. `at` is the left end, halfway up.
pub fn pieces(painter: &Painter, at: Pos2, pieces: &[(Type, Color32, &str)]) -> f32 {
    let mut left = at.x;
    for (style, color, words) in pieces {
        let at = pos2(left, at.y);
        left = text(painter, at, Align::Min, *style, *color, words).right();
    }
    left
}

fn paint(painter: &Painter, at: Pos2, end: Align, style: Type, text: Arc<Galley>) -> Rect {
    let size = vec2(text.size().x, style.line);
    let left = at.x - size.x * end.to_factor();
    let rect = Rect::from_min_size(pos2(left, at.y - size.y / 2.0), size);
    lines(painter, rect.min, style, text);
    rect
}

/// Paints text that's laid out already, with its top left corner at `at`.
pub fn lines(painter: &Painter, at: Pos2, style: Type, text: Arc<Galley>) {
    let scale = painter.pixels_per_point();
    let stands = baseline(&text).round_to_pixels(scale);
    let top = (at.y + style.baseline()).round_to_pixels(scale) - stands;
    painter.galley(pos2(at.x, top), text, look::TEXT);
}

/// How far under its top text stands that's laid out already
pub fn baseline(text: &Galley) -> f32 {
    let row = text.rows.first();
    let first = row.and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y));
    first.unwrap_or_default()
}

/// Lays out text over as many lines as it needs.
pub fn paragraph(
    painter: &Painter,
    width: f32,
    style: Type,
    color: Color32,
    text: &str,
) -> Arc<Galley> {
    let mut job = job(style, color, text);
    job.wrap = TextWrapping::wrap_at_width(width);
    painter.layout_job(job)
}

/// The line under a link. `text` is where its text is.
pub fn underline(painter: &Painter, text: Rect, style: Type, color: Color32) {
    let top = (text.top() + style.baseline()).round() + 2.0;
    line(painter, text.x_range(), top, color);
}

/// How wide a line of text is
pub fn width(painter: &Painter, style: Type, text: &str) -> f32 {
    painter.layout_job(job(style, look::TEXT, text)).size().x
}

/// A line from left to right, 1px high, with its top at `y`
pub fn line(painter: &Painter, x: impl Into<Rangef>, y: f32, color: Color32) {
    painter.rect_filled(Rect::from_x_y_ranges(x, y..=y + 1.0), 0.0, color);
}

/// A line from top to bottom, 1px wide, with its left side at `x`
pub fn upright(painter: &Painter, x: f32, y: impl Into<Rangef>, color: Color32) {
    painter.rect_filled(Rect::from_x_y_ranges(x..=x + 1.0, y), 0.0, color);
}

/// Paints a panel, and gives the space inside its border.
pub fn panel(painter: &Painter, rect: Rect) -> Rect {
    painter.add(panel_face(rect));
    rect.shrink(2.0)
}

/// The box of a panel
pub fn panel_face(rect: Rect) -> RectShape {
    let border = Stroke::new(2.0, look::PANEL_BORDER);
    RectShape::new(rect, PANEL_RADIUS, look::PANEL, border, StrokeKind::Inside)
}

/// Splits the space inside a panel into columns that are equally wide, with a line between two of them.
pub fn columns(painter: &Painter, inner: Rect, count: usize, line: Rangef) -> Vec<Rect> {
    let width = (inner.width() + 1.0) / count as f32 - 1.0;
    let columns = (0..count).map(|n| {
        let left = inner.left() + (width + 1.0) * n as f32;
        if n > 0 {
            upright(painter, (left - 1.0).round(), line, look::LINE);
        }
        Rect::from_x_y_ranges(left..=left + width, inner.y_range())
    });
    columns.collect()
}

/// Paints the box of a menu or of hover details, which are on top of everything else.
pub fn on_top(painter: &Painter, rect: Rect) {
    let border = Stroke::new(2.0, look::TOOLTIP_BORDER);
    let (radius, kind) = (PANEL_RADIUS, StrokeKind::Inside);
    painter.rect(rect, radius, look::TOOLTIP, border, kind);
}

/// Tells a screen reader what's written somewhere. News is read out by itself. `id` is only for telling places apart.
pub fn say(ui: &Ui, id: impl Hash + Debug, rect: Rect, role: Role, words: &str) {
    let place = ui.interact(rect, ui.scope_id().with(("words", id)), Sense::hover());
    place.widget_info(|| WidgetInfo::labeled(role, true, words));
    let live = match role {
        Role::Alert => Live::Assertive,
        Role::Status => Live::Polite,
        _ => return,
    };
    ui.ctx()
        .accesskit_node_builder(place.id, |node| node.set_live(live));
}

/// A bar that's filled up to a part between 0 and 1
pub fn bar(painter: &Painter, rect: Rect, part: f32) {
    painter.rect_filled(rect, 0.0, look::LINE);
    let full = Rect::from_min_size(rect.min, vec2(rect.width() * part.min(1.0), rect.height()));
    painter.rect_filled(full, 0.0, look::TEXT_SOFT);
}

/// The golden heading of a panel. `at` is its left end, halfway up.
pub fn heading(ui: &Ui, at: Pos2, words: &str) -> Rect {
    let painter = ui.painter();
    let rect = text(painter, at, Align::Min, look::SECTION, look::GOLD, words);
    say(ui, words, rect, Role::Heading, words);
    rect
}

/// The heading of a panel, with a short note at the right. `top` is where its line of text starts.
pub fn panel_head(ui: &Ui, inner: Rect, top: f32, side: f32, words: &str, note: &str) {
    heading(ui, pos2(inner.left() + side, top + 11.0), words);
    if note.is_empty() {
        return;
    }
    // It stands on the same line as the heading, which is a little larger
    let at = pos2(inner.right() - side, top + 12.0);
    let muted = look::TEXT_MUTED;
    let rect = text(ui.painter(), at, Align::Max, look::SMALL, muted, note);
    say(ui, (words, "note"), rect, Role::Label, note);
}

/// A part of the window with its own space, such as a list that scrolls
pub fn part_of(ui: &mut Ui, id: impl Hash + Debug, rect: Rect) -> Ui {
    let mut part = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
    part.spacing_mut().item_spacing = Vec2::ZERO;
    part
}

/// What scrolls in a part of the window. A new one starts at its top, also if the last one was still on its way to
/// something further down when the user left it.
pub fn list(ui: &Ui, is_new: bool) -> ScrollArea {
    let name = "list";
    if is_new {
        let id = ui.make_persistent_id(IdSalt::new(name));
        scroll_area::State::default().store(ui.ctx(), id);
    }
    ScrollArea::vertical().id_salt(name).auto_shrink(false)
}

/// Something to press. Its name is for screen readers.
pub fn control(ui: &Ui, id: Id, rect: Rect, role: Role, name: &str) -> Response {
    let control = ui.interact(rect, id, Sense::click());
    control.widget_info(|| WidgetInfo::labeled(role, true, name));
    control.on_hover_cursor(CursorIcon::PointingHand)
}

/// A control that there's nothing to do for now. Nobody can press it, and a screen reader says so.
pub fn off(ui: &Ui, id: Id, rect: Rect, info: impl Fn() -> WidgetInfo) -> Response {
    let control = ui.interact(rect, id, Sense::hover());
    control.widget_info(|| WidgetInfo {
        enabled: false,
        ..info()
    });
    control
}

/// If the user pressed a control
pub fn is_pressed(control: &Response) -> bool {
    let is_pressed = is_clicked(control);
    if is_pressed {
        let now = control.ctx.input(|input| input.time);
        let this = (control.id, now);
        control
            .ctx
            .data_mut(|data| data.insert_temp(last_press(), this));
    }
    is_pressed
}

/// If the user clicked on something that isn't a control, such as what's around a menu. Some people double-click
/// everything, and what the first click opened can be in the same place. So if that one pressed something else, the
/// second one doesn't count, here or on a control.
pub fn is_clicked(part: &Response) -> bool {
    let now = part.ctx.input(|input| input.time);
    let last: Option<(Id, f64)> = part.ctx.data(|data| data.get_temp(last_press()));
    let options = part.ctx.options(|options| options.input_options);
    let is_second = part.double_clicked() || part.triple_clicked();
    let was_on_another = |(id, time)| id != part.id && now - time < options.max_double_click_delay;
    part.clicked() && !(is_second && last.is_some_and(was_on_another))
}

/// Where the control is kept that the user pressed last, and when that was
fn last_press() -> Id {
    Id::unique("last press")
}

/// Where the keyboard goes back to, after a control opened something. If the pointer pressed it, that's nowhere. A
/// screen reader can press it too, from anywhere.
pub fn way_back(control: &Response) -> Option<Id> {
    (!has_clicked(&control.ctx)).then_some(control.id)
}

pub fn has_clicked(ctx: &Context) -> bool {
    ctx.input(|input| input.pointer.any_click())
}

/// Moves the keyboard on to another control. The key that led there is only for the one before. Otherwise it would
/// press both, if this one is drawn later.
pub fn go_on(ctx: &Context, to: Id) {
    ctx.memory_mut(|memory| memory.request_focus(to));
    let is_press = |event: &Event| match event {
        Event::Key { key, pressed, .. } => *pressed && matches!(key, Key::Enter | Key::Space),
        _ => false,
    };
    ctx.input_mut(|input| input.events.retain(|event| !is_press(event)));
}

/// The same after something was pressed that goes away or turns off. A click doesn't bring the keyboard along.
pub fn go_on_from(pressed: &Response, to: Id) {
    if way_back(pressed).is_some() {
        go_on(&pressed.ctx, to);
    }
}

/// Something that only explains itself, under the pointer and for the keyboard. A screen reader says what it is, and
/// then the facts behind it. egui knows it by `id` alone, so the keyboard stays on it wherever it moves.
pub fn explained(
    ui: &Ui,
    id: impl Hash + Debug,
    rect: Rect,
    words: &str,
    hover: &mut Hover,
    details: impl Fn() -> Details,
) {
    let id = Id::unique(("explained", id));
    let place = ui.interact(rect, id, Sense::focusable_noninteractive());
    place.widget_info(|| {
        let title = words.into();
        let words = Details { title, ..details() }.words();
        WidgetInfo::labeled(Role::Label, true, words)
    });
    if hover.is_on(ui, rect) || hover.has_keyboard(ui, &place) {
        hover.explain(rect, Align::Max, details());
    }
    focus_ring(ui, &place, true);
}

/// If the keyboard is on something, even while another window is in front. egui's `has_focus` is only for what's painted:
/// it says no then, and the user would have to start again.
pub fn is_focused(ctx: &Context, id: Id) -> bool {
    ctx.memory(|memory| memory.has_focus(id))
}

/// Shows that a control has the keyboard, and scrolls to it in a list, also after it moved there. The ring goes around
/// it, or just inside where there's no room.
pub fn focus_ring(ui: &Ui, control: &Response, is_inside: bool) {
    focus_ring_at(ui, control, control.rect, is_inside);
}

/// The same, for a control that's larger than what the ring is for
pub fn focus_ring_at(ui: &Ui, control: &Response, rect: Rect, is_inside: bool) {
    if !control.has_focus() {
        return;
    }
    let ring = Stroke::new(2.0, look::FOCUS);
    let (around, radius, kind) = if is_inside {
        (0.0, 0.0, StrokeKind::Inside)
    } else {
        (2.0, RADIUS + 2.0, StrokeKind::Outside)
    };
    let rect = rect.expand(around);
    ui.painter().rect_stroke(rect, radius, ring, kind);
    // How far down its list it is, whatever part of that is in sight
    let place = (rect.top() - ui.min_rect().top()).round() as i64;
    let now = Some((control.id, place));
    let last = ui.data_mut(|data| {
        let last = data.get_temp_mut_or_default(Id::unique("what has the keyboard"));
        std::mem::replace(last, now)
    });
    if last != now || control.gained_focus() {
        ui.scroll_to_rect(rect.expand(around), None);
    }
}

/// The box of a button, or of something that looks like one
pub fn button_face(painter: &Painter, rect: Rect, is_hovered: bool) {
    let fill = if is_hovered {
        look::BUTTON_HOVER
    } else {
        look::BUTTON
    };
    face(painter, rect, fill, look::CONTROL_BORDER);
}

/// The box of any control
pub fn face(painter: &Painter, rect: Rect, fill: Color32, border: Color32) {
    let border = Stroke::new(1.0, border);
    painter.rect(rect, RADIUS, fill, border, StrokeKind::Inside);
}

/// What's in front of a button's label
#[derive(Clone, Copy)]
enum Icon {
    Nothing,
    Back,
    /// It's full if the item is watched.
    Star(bool),
}

impl Icon {
    /// How much wider it makes the button
    fn width(self) -> f32 {
        match self {
            Self::Nothing => 0.0,
            Self::Back => 16.0,
            Self::Star(_) => 21.0,
        }
    }
}

/// What a button looks like
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    /// The one thing to do on a screen without prices
    Main,
    /// It removes or deletes something.
    Remove,
}

pub struct Button<'a> {
    label: &'a str,
    /// What a screen reader calls it
    name: &'a str,
    /// What egui knows it by
    key: &'a str,
    icon: Icon,
    /// The item it's about, if there's one
    item: Option<u32>,
    /// What egui knows it by, if something else has to know that too
    id: Option<Id>,
    kind: Kind,
    /// Opens a page in the browser. An arrow says so.
    is_page: bool,
    /// There's nothing for it to do now.
    is_off: bool,
    /// Its label is in the middle if it's wider than it has to be.
    least_width: f32,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            name: label,
            key: label,
            icon: Icon::Nothing,
            item: None,
            id: None,
            kind: Kind::Plain,
            is_page: false,
            is_off: false,
            least_width: 0.0,
        }
    }

    /// Goes back to where the user was. It has an arrow.
    pub fn back(label: &'a str, name: &'a str, id: Id) -> Self {
        Self {
            name,
            icon: Icon::Back,
            id: Some(id),
            ..Self::new(label)
        }
    }

    /// The same button, although its label changes. `name` is what it does in full.
    pub fn toggle(key: &'a str, label: &'a str, name: &'a str) -> Self {
        Self {
            name,
            key,
            ..Self::new(label)
        }
    }

    /// With a star in front, like the ones in the table
    pub fn with_star(self, is_on: bool) -> Self {
        let icon = Icon::Star(is_on);
        Self { icon, ..self }
    }

    pub fn about(self, item: u32) -> Self {
        let item = Some(item);
        Self { item, ..self }
    }

    pub fn main(label: &'a str) -> Self {
        Self {
            kind: Kind::Main,
            ..Self::new(label)
        }
    }

    pub fn remove(label: &'a str) -> Self {
        Self {
            kind: Kind::Remove,
            ..Self::new(label)
        }
    }

    /// What egui knows it by, for something else that has to know that too
    pub fn known_as(self, id: Id) -> Self {
        let id = Some(id);
        Self { id, ..self }
    }

    pub fn off_if(self, is_off: bool) -> Self {
        Self { is_off, ..self }
    }

    pub fn at_least(self, least_width: f32) -> Self {
        Self {
            least_width,
            ..self
        }
    }

    pub fn page(label: &'a str) -> Self {
        Self {
            is_page: true,
            ..Self::new(label)
        }
    }

    fn style(&self) -> Type {
        if self.kind == Kind::Main {
            look::CONTROL_BOLD
        } else {
            look::CONTROL
        }
    }

    /// What egui knows it by
    pub fn id(&self, ui: &Ui) -> Id {
        let from_key = || ui.scope_id().with(("button", self.key, self.item));
        self.id.unwrap_or_else(from_key)
    }

    /// How much room what's in it takes
    fn content(&self, painter: &Painter) -> f32 {
        let arrow = if self.is_page { 20.0 } else { 0.0 };
        width(painter, self.style(), self.label).ceil() + 30.0 + self.icon.width() + arrow
    }

    pub fn width(&self, painter: &Painter) -> f32 {
        self.content(painter).max(self.least_width)
    }

    /// Paints it with its top left corner at `at`.
    pub fn show(&self, ui: &Ui, at: Pos2) -> Response {
        let painter = ui.painter();
        let size = vec2(self.width(painter), BUTTON_HEIGHT);
        let rect = Rect::from_min_size(at.round(), size);
        let button = if self.is_off {
            let info = || WidgetInfo::labeled(Role::Button, false, self.name);
            off(ui, self.id(ui), rect, info)
        } else {
            control(ui, self.id(ui), rect, Role::Button, self.name)
        };
        let color = match self.kind {
            _ if self.is_off => {
                face(painter, rect, look::PAGE, look::LINE);
                look::TEXT_MUTED
            }
            Kind::Plain => {
                button_face(painter, rect, button.hovered());
                look::TEXT
            }
            Kind::Main => {
                let fill = if button.hovered() {
                    look::CORAL_HOVER
                } else {
                    look::CORAL
                };
                face(painter, rect, fill, fill);
                look::ON_CORAL
            }
            Kind::Remove => {
                let fill = if button.hovered() {
                    look::REMOVE_HOVER
                } else {
                    look::REMOVE
                };
                face(painter, rect, fill, look::REMOVE_BORDER);
                look::REMOVE_TEXT
            }
        };
        let y = rect.center().y;
        match self.icon {
            Icon::Nothing => {}
            Icon::Back => {
                let line = Stroke::new(1.5, look::TEXT);
                let way = [(9.8, 3.8), (5.6, 8.0), (9.8, 12.2)];
                icon(painter, pos2(rect.left() + 19.0, y), 16.0, line, &way);
            }
            Icon::Star(is_on) => {
                let line = if is_on {
                    look::GOLD_VALUE
                } else {
                    look::TEXT_MUTED
                };
                star(painter, pos2(rect.left() + 22.5, y), is_on, line);
            }
        }
        let extra = ((rect.width() - self.content(painter)) / 2.0).round();
        let at = pos2(rect.left() + extra + 15.0 + self.icon.width(), y);
        text(painter, at, Align::Min, self.style(), color, self.label);
        if self.is_page {
            page_arrow(painter, pos2(rect.right() - 22.0, rect.center().y));
        }
        focus_ring(ui, &button, false);
        button
    }
}

/// The arrow out of a box that means a page in the browser
fn page_arrow(painter: &Painter, middle: Pos2) {
    let line = Stroke::new(1.4 * 14.0 / 16.0, look::TEXT_MUTED);
    let corner = [(9.2, 3.2), (12.8, 3.2), (12.8, 6.8)];
    let arrow = [(12.6, 3.4), (7.4, 8.6)];
    let page = [
        (6.4, 4.4),
        (3.2, 4.4),
        (3.2, 12.8),
        (11.6, 12.8),
        (11.6, 9.6),
    ];
    icon(painter, middle, 14.0, line, &corner);
    icon(painter, middle, 14.0, line, &arrow);
    icon(painter, middle, 14.0, line, &page);
}

/// What kind of notice it is
#[derive(Clone, Copy)]
pub enum Sign {
    /// The app can't go on
    Stop,
    /// Something is wrong
    Warning,
    Info,
}

impl Sign {
    pub fn show(self, painter: &Painter, middle: Pos2) {
        let rect = Rect::from_center_size(middle, Vec2::splat(18.0));
        let scale = 18.0 / 16.0;
        let color = match self {
            Self::Stop => look::REMOVE_TEXT,
            Self::Warning => look::GOLD,
            Self::Info => look::TEXT_MUTED,
        };
        let line = Stroke::new(1.5 * scale, color);
        let edge = Stroke::new(1.4 * scale, color);
        let draw = |way: &[(f32, f32)]| {
            painter.line(points(rect, 16.0, way), line);
        };
        let dot = |at: (f32, f32)| {
            painter.circle_filled(points(rect, 16.0, &[at])[0], 0.9 * scale, color);
        };
        match self {
            Self::Stop => {
                painter.circle_stroke(middle, 6.2 * scale, edge);
                draw(&[(5.8, 5.8), (10.2, 10.2)]);
                draw(&[(10.2, 5.8), (5.8, 10.2)]);
            }
            Self::Warning => {
                let corners = points(rect, 16.0, &[(8.0, 2.2), (14.4, 13.4), (1.6, 13.4)]);
                painter.add(Shape::closed_line(corners, edge));
                draw(&[(8.0, 6.4), (8.0, 9.8)]);
                dot((8.0, 11.6));
            }
            Self::Info => {
                painter.circle_stroke(middle, 6.2 * scale, edge);
                draw(&[(8.0, 7.4), (8.0, 11.0)]);
                dot((8.0, 5.0));
            }
        }
    }
}

/// The arrow beside the column that a table is sorted by
pub fn arrow(painter: &Painter, middle: Pos2, is_upwards: bool, color: Color32) {
    let rect = Rect::from_center_size(middle, Vec2::splat(9.0));
    let corners = if is_upwards {
        [(5.0, 2.0), (9.0, 8.0), (1.0, 8.0)]
    } else {
        [(5.0, 8.0), (1.0, 2.0), (9.0, 2.0)]
    };
    let corners = points(rect, 10.0, &corners);
    painter.add(Shape::convex_polygon(corners, color, Stroke::NONE));
}

/// How wide a flag with this name is
pub fn flag_width(painter: &Painter, name: &str) -> f32 {
    width(painter, look::HEAD, name) + 16.0
}

/// A flag. `at` is its left end, halfway up. A dim one only says what the app looks for.
pub fn flag(painter: &Painter, at: Pos2, name: &str, is_dim: bool) -> Rect {
    let (style, edge, color) = if is_dim {
        (look::SMALL, look::CONTROL_BORDER, look::TEXT_MUTED)
    } else {
        (look::HEAD, look::OUTLINE, look::TEXT)
    };
    let size = vec2(flag_width(painter, name), 20.0);
    let rect = Rect::from_min_size(at - vec2(0.0, 10.0), size);
    painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, edge), StrokeKind::Inside);
    let middle = rect.center() - vec2(0.0, 0.5);
    text(painter, middle, Align::Center, style, color, name);
    rect
}

/// Points of a picture that's drawn on a grid of 16 by 16, or `grid` by `grid`
fn points(rect: Rect, grid: f32, points: &[(f32, f32)]) -> Vec<Pos2> {
    let place = |&(x, y): &(f32, f32)| rect.min + vec2(x, y) * rect.width() / grid;
    points.iter().map(place).collect()
}

/// An icon that's one line
fn icon(painter: &Painter, middle: Pos2, size: f32, line: Stroke, way: &[(f32, f32)]) {
    let rect = Rect::from_center_size(middle, Vec2::splat(size));
    painter.line(points(rect, 16.0, way), line);
}

pub fn tick(painter: &Painter, middle: Pos2, size: f32) {
    let line = Stroke::new(1.5 * size / 16.0, look::GOLD_VALUE);
    tick_in(painter, middle, size, line);
}

/// The same, with another line
pub fn tick_in(painter: &Painter, middle: Pos2, size: f32, line: Stroke) {
    let way = [(3.2, 8.4), (6.4, 11.6), (12.8, 4.6)];
    icon(painter, middle, size, line, &way);
}

pub fn chevron(painter: &Painter, middle: Pos2) {
    let line = Stroke::new(1.5, look::TEXT_MUTED);
    let way = [(4.0, 6.2), (8.0, 10.2), (12.0, 6.2)];
    icon(painter, middle, 14.0, line, &way);
}

/// The magnifying glass in front of a search
pub fn glass(painter: &Painter, middle: Pos2) {
    let scale = 15.0 / 16.0;
    let line = Stroke::new(1.5 * scale, look::TEXT_MUTED);
    painter.circle_stroke(middle - Vec2::splat(scale), 4.2 * scale, line);
    icon(painter, middle, 15.0, line, &[(10.2, 10.2), (13.5, 13.5)]);
}

/// The star that puts an item on the watchlist
pub fn star(painter: &Painter, middle: Pos2, is_on: bool, line: Color32) {
    let corners = [
        (8.0, 1.9),
        (9.85, 5.85),
        (14.1, 6.4),
        (10.97, 9.35),
        (11.77, 13.6),
        (8.0, 11.5),
        (4.23, 13.6),
        (5.03, 9.35),
        (1.9, 6.4),
        (6.15, 5.85),
    ];
    let corners = points(
        Rect::from_center_size(middle, Vec2::splat(15.0)),
        16.0,
        &corners,
    );
    if is_on {
        // egui can only fill shapes without a dent, so this goes round in triangles
        let mut fill = Mesh::default();
        fill.colored_vertex(middle, look::GOLD_VALUE);
        for corner in &corners {
            fill.colored_vertex(*corner, look::GOLD_VALUE);
        }
        for n in 0..10 {
            fill.add_triangle(0, n + 1, (n + 1) % 10 + 1);
        }
        painter.add(fill);
    }
    painter.add(Shape::closed_line(
        corners,
        Stroke::new(1.4 * 15.0 / 16.0, line),
    ));
}

/// The app's mark: a pair of scales
pub fn mark(painter: &Painter, middle: Pos2) {
    let rect = Rect::from_center_size(middle, Vec2::splat(20.0));
    let fill = |corners: &[(f32, f32)]| {
        let corners = points(rect, 24.0, corners);
        painter.add(Shape::convex_polygon(corners, look::CORAL, Stroke::NONE));
    };
    fill(&[(10.8, 3.6), (13.2, 3.6), (13.2, 19.2), (10.8, 19.2)]);
    fill(&[(6.5, 18.6), (17.5, 18.6), (17.5, 21.2), (6.5, 21.2)]);
    // The beam is 2.4 thick, and sticks out as far
    let (along, across) = (vec2(1.161, -0.305), vec2(0.305, 1.161));
    let (left, right) = (pos2(4.0, 9.2) - along, pos2(20.0, 5.0) + along);
    fill(&[left - across, right - across, right + across, left + across].map(|p| (p.x, p.y)));
    for (x, y) in [(4.2, 13.4), (19.8, 9.2)] {
        let round = (0..=16).map(|n| {
            let angle = PI * n as f32 / 16.0;
            (x + 4.2 * angle.cos(), y + 4.2 * angle.sin())
        });
        fill(&round.collect::<Vec<_>>());
    }
}

/// What the user is on: what's under the pointer, or what has the keyboard. The one that they used last decides.
#[derive(Default)]
pub struct Hover {
    pub by_keyboard: bool,
    /// Nothing explains itself beside an open menu.
    pub is_off: bool,
    /// The item it's about
    pub item: Option<u32>,
    details: Option<(Details, Rect, Align)>,
}

impl Hover {
    pub fn new(by_keyboard: bool, is_off: bool) -> Self {
        Self {
            by_keyboard,
            is_off,
            ..Self::default()
        }
    }

    /// If the pointer is on this
    pub fn is_on(&self, ui: &Ui, rect: Rect) -> bool {
        !self.is_off && !self.by_keyboard && ui.rect_contains_pointer(rect)
    }

    /// If the keyboard is on this. In a list, it has to be in sight.
    pub fn has_keyboard(&self, ui: &Ui, control: &Response) -> bool {
        let is_in_sight = ui.clip_rect().contains(control.rect.center());
        !self.is_off && self.by_keyboard && control.has_focus() && is_in_sight
    }

    /// Shows details about `what`: under it, or above it if there's no room. They line up with its right side, or with
    /// its middle.
    pub fn explain(&mut self, what: Rect, end: Align, details: Details) {
        self.details = Some((details, what, end));
    }

    /// The same, but only if the pointer is on it. It says if that's so.
    pub fn explain_on(&mut self, ui: &Ui, what: Rect, details: impl FnOnce() -> Details) -> bool {
        let is_on = self.is_on(ui, what);
        if is_on {
            self.explain(what, Align::Max, details());
        }
        is_on
    }

    /// The same for a control. If it only has the keyboard because of what the user did elsewhere, it stays quiet.
    pub fn explain_control(
        &mut self,
        ui: &Ui,
        control: &Response,
        details: impl FnOnce() -> Details,
    ) {
        let way = control.focused_via().unwrap_or_default();
        let is_there = way != FocusDirection::None && self.has_keyboard(ui, control);
        if is_there || self.is_on(ui, control.rect) {
            self.explain(control.rect, Align::Max, details());
        }
    }

    pub fn show(&self, ctx: &Context) {
        if let Some((details, what, end)) = &self.details {
            details.show(ctx, *what, *end);
        }
    }
}

/// The facts behind a number, where it's from and how old it is
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub title: String,
    pub color: Color32,
    /// Labels with their values. The name of what it's about has no value.
    pub lines: Vec<(String, String)>,
    pub source: String,
}

impl Details {
    /// All of it in words, for screen readers
    pub fn words(&self) -> String {
        let lines = self.lines.iter();
        let lines = lines.map(|(label, value)| format!("{label}: {value}"));
        let parts = [self.title.clone()].into_iter().chain(lines);
        let parts = parts.chain([self.source.clone()]);
        let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
        parts.join(". ")
    }

    fn show(&self, ctx: &Context, what: Rect, end: Align) {
        let window = ctx.content_rect();
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("details")));
        let inner = DETAILS_WIDTH - 30.0;
        let title = paragraph(
            &painter,
            inner,
            look::DETAILS_TITLE,
            self.color,
            &self.title,
        );
        let muted = look::TEXT_MUTED;
        let source = paragraph(&painter, inner, look::SMALL, muted, &self.source);
        let (soft, strong) = (look::TEXT_SOFT, look::TEXT_STRONG);
        let facts = self.lines.iter().map(|(label, value)| {
            let value = painter.layout_job(job(look::DETAILS, strong, value));
            // A long name goes on under itself, and not under the value
            let taken = if value.is_empty() {
                0.0
            } else {
                value.size().x + 14.0
            };
            let room = (inner - taken).max(0.0);
            let label = paragraph(&painter, room, look::CONTROL, soft, label);
            (label, value)
        });
        let facts: Vec<_> = facts.collect();
        let facts_height = facts.iter().map(|(label, _)| label.size().y).sum::<f32>();
        let source_height = if self.source.is_empty() {
            0.0
        } else {
            5.0 + source.size().y
        };
        let height = 11.0 + title.size().y + facts_height + source_height + 13.0;

        let side = what.left() + what.width() * end.to_factor();
        let left = side - DETAILS_WIDTH * end.to_factor();
        let left = left.min(window.right() - DETAILS_WIDTH - 8.0).max(8.0);
        let mut top = what.bottom() + 4.0;
        if top + height > window.bottom() - STATUS_HEIGHT {
            top = (what.top() - 4.0 - height).max(8.0);
        }
        let rect = Rect::from_min_size(pos2(left, top), vec2(DETAILS_WIDTH, height));
        on_top(&painter, rect);

        let (left, right) = (rect.left() + 15.0, rect.right() - 15.0);
        let mut y = rect.top() + 11.0;
        lines(
            &painter,
            pos2(left, y),
            look::DETAILS_TITLE,
            Arc::clone(&title),
        );
        y += title.size().y;
        for (label, value) in facts {
            let height = label.size().y;
            let at = pos2(right - value.size().x, y);
            lines(&painter, pos2(left, y), look::CONTROL, label);
            lines(&painter, at, look::DETAILS, value);
            y += height;
        }
        lines(&painter, pos2(left, y + 5.0), look::SMALL, source);
    }
}
