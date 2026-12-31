//! What every part of the window is made of: text, panels, buttons, icons and hover details.

use std::f32::consts::PI;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align, Color32, Context, CursorIcon, Galley, Id, LayerId, Mesh, Order, Painter, Pos2, Rect,
    Response, Role, Sense, Shape, Stroke, StrokeKind, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo,
    pos2, vec2,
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

fn job(style: Type, color: Color32, text: &str) -> LayoutJob {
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

/// Paints one line of text from its left end. Where there's no more room, it ends in "…".
pub fn text_within(
    painter: &Painter,
    at: Pos2,
    width: f32,
    style: Type,
    color: Color32,
    text: &str,
) -> Rect {
    let mut job = job(style, color, text);
    job.wrap = TextWrapping::truncate_at_width(width);
    paint(painter, at, Align::Min, style, painter.layout_job(job))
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
    let row = text.rows.first();
    let stands = row.and_then(|row| Some(row.pos.y + row.glyphs.first()?.pos.y));
    let stands = stands.unwrap_or_default().round_to_pixels(scale);
    let top = (at.y + style.baseline()).round_to_pixels(scale) - stands;
    painter.galley(pos2(at.x, top), text, look::TEXT);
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

/// How wide a line of text is
pub fn width(painter: &Painter, style: Type, text: &str) -> f32 {
    painter.layout_job(job(style, look::TEXT, text)).size().x
}

/// A line from left to right, 1px high, with its top at `y`
pub fn line(painter: &Painter, x: impl Into<eframe::egui::Rangef>, y: f32, color: Color32) {
    painter.rect_filled(Rect::from_x_y_ranges(x, y..=y + 1.0), 0.0, color);
}

/// A line from top to bottom, 1px wide, with its left side at `x`
pub fn upright(painter: &Painter, x: f32, y: impl Into<eframe::egui::Rangef>, color: Color32) {
    painter.rect_filled(Rect::from_x_y_ranges(x..=x + 1.0, y), 0.0, color);
}

/// Paints a panel, and gives the space inside its border.
pub fn panel(painter: &Painter, rect: Rect) -> Rect {
    let border = Stroke::new(2.0, look::PANEL_BORDER);
    painter.rect(rect, PANEL_RADIUS, look::PANEL, border, StrokeKind::Inside);
    rect.shrink(2.0)
}

/// Tells a screen reader what's written somewhere. `id` is only for telling places apart.
pub fn say(ui: &Ui, id: impl Hash + Debug, rect: Rect, role: Role, words: &str) {
    let place = ui.interact(rect, ui.scope_id().with(("words", id)), Sense::hover());
    place.widget_info(|| WidgetInfo::labeled(role, true, words));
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
    // It stands on the same line as the heading, which is a little larger
    let at = pos2(inner.right() - side, top + 12.0);
    let muted = look::TEXT_MUTED;
    let rect = text(ui.painter(), at, Align::Max, look::SMALL, muted, note);
    say(ui, (words, "note"), rect, Role::Label, note);
}

/// A part of the window with its own space, such as a list that scrolls
pub fn part_of(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut part = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
    part.spacing_mut().item_spacing = Vec2::ZERO;
    part
}

/// Scrolls to a control when it gets the keyboard.
pub fn keep_in_sight(control: &Response) {
    if control.gained_focus() {
        control.scroll_to_me(None);
    }
}

/// Something to press. Its name is for screen readers.
pub fn control(ui: &Ui, id: Id, rect: Rect, role: Role, name: &str) -> Response {
    let control = ui.interact(rect, id, Sense::click());
    control.widget_info(|| WidgetInfo::labeled(role, true, name));
    keep_in_sight(&control);
    control.on_hover_cursor(CursorIcon::PointingHand)
}

/// Shows that a control has the keyboard. The ring goes around it, or just inside where there's no room.
pub fn focus_ring(ui: &Ui, control: &Response, is_inside: bool) {
    if !control.has_focus() {
        return;
    }
    let ring = Stroke::new(2.0, look::FOCUS);
    if is_inside {
        let rect = control.rect;
        ui.painter()
            .rect_stroke(rect, 0.0, ring, StrokeKind::Inside);
    } else {
        let rect = control.rect.expand(2.0);
        ui.painter()
            .rect_stroke(rect, RADIUS + 2.0, ring, StrokeKind::Outside);
    }
}

/// The box of a button, or of something that looks like one
pub fn button_face(painter: &Painter, rect: Rect, is_hovered: bool) {
    let fill = if is_hovered {
        look::BUTTON_HOVER
    } else {
        look::BUTTON
    };
    let edge = Stroke::new(1.0, look::CONTROL_BORDER);
    painter.rect(rect, RADIUS, fill, edge, StrokeKind::Inside);
}

pub struct Button<'a> {
    label: &'a str,
    /// The one thing to do on a screen without prices
    is_main: bool,
    /// Opens a page in the browser. An arrow says so.
    is_page: bool,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            is_main: false,
            is_page: false,
        }
    }

    pub fn main(label: &'a str) -> Self {
        Self {
            is_main: true,
            ..Self::new(label)
        }
    }

    pub fn page(label: &'a str) -> Self {
        Self {
            is_page: true,
            ..Self::new(label)
        }
    }

    fn style(&self) -> Type {
        if self.is_main {
            look::CONTROL_BOLD
        } else {
            look::CONTROL
        }
    }

    pub fn width(&self, painter: &Painter) -> f32 {
        let arrow = if self.is_page { 20.0 } else { 0.0 };
        width(painter, self.style(), self.label).ceil() + 30.0 + arrow
    }

    /// Paints it with its top left corner at `at`.
    pub fn show(&self, ui: &Ui, at: Pos2) -> Response {
        let painter = ui.painter();
        let size = vec2(self.width(painter), BUTTON_HEIGHT);
        let rect = Rect::from_min_size(at.round(), size);
        let id = ui.scope_id().with(("button", self.label));
        let button = control(ui, id, rect, Role::Button, self.label);
        let color = if self.is_main {
            let fill = if button.hovered() {
                look::CORAL_HOVER
            } else {
                look::CORAL
            };
            painter.rect_filled(rect, RADIUS, fill);
            look::ON_CORAL
        } else {
            button_face(painter, rect, button.hovered());
            look::TEXT
        };
        let at = pos2(rect.left() + 15.0, rect.center().y);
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
fn flag_width(painter: &Painter, name: &str) -> f32 {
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

pub fn tick(painter: &Painter, middle: Pos2, color: Color32) {
    let way = [(3.2, 8.4), (6.4, 11.6), (12.8, 4.6)];
    icon(painter, middle, 16.0, Stroke::new(1.5, color), &way);
}

pub fn chevron(painter: &Painter, middle: Pos2) {
    let line = Stroke::new(1.5, look::TEXT_MUTED);
    let way = [(4.0, 6.2), (8.0, 10.2), (12.0, 6.2)];
    icon(painter, middle, 14.0, line, &way);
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
    /// Nothing explains itself while a menu is open.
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

    /// If the keyboard is on this
    pub fn has_keyboard(&self, control: &Response) -> bool {
        !self.is_off && self.by_keyboard && control.has_focus()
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
    /// Labels with their values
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
        let line = look::DETAILS.line;
        let facts = self.lines.len() as f32 * line;
        let source_height = if self.source.is_empty() {
            0.0
        } else {
            5.0 + source.size().y
        };
        let height = 11.0 + title.size().y + facts + source_height + 13.0;

        let side = what.left() + what.width() * end.to_factor();
        let left = side - DETAILS_WIDTH * end.to_factor();
        let left = left.min(window.right() - DETAILS_WIDTH - 8.0).max(8.0);
        let mut top = what.bottom() + 4.0;
        if top + height > window.bottom() - STATUS_HEIGHT {
            top = what.top() - 4.0 - height;
        }
        let rect = Rect::from_min_size(pos2(left, top), vec2(DETAILS_WIDTH, height));
        let border = Stroke::new(2.0, look::TOOLTIP_BORDER);
        painter.rect(
            rect,
            PANEL_RADIUS,
            look::TOOLTIP,
            border,
            StrokeKind::Inside,
        );

        let (left, right) = (rect.left() + 15.0, rect.right() - 15.0);
        let mut y = rect.top() + 11.0;
        lines(
            &painter,
            pos2(left, y),
            look::DETAILS_TITLE,
            Arc::clone(&title),
        );
        y += title.size().y;
        for (label, value) in &self.lines {
            let middle = y + line / 2.0;
            let soft = look::TEXT_SOFT;
            text(
                &painter,
                pos2(left, middle),
                Align::Min,
                look::CONTROL,
                soft,
                label,
            );
            let strong = look::TEXT_STRONG;
            text(
                &painter,
                pos2(right, middle),
                Align::Max,
                look::DETAILS,
                strong,
                value,
            );
            y += line;
        }
        lines(&painter, pos2(left, y + 5.0), look::SMALL, source);
    }
}
