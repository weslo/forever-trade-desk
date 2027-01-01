//! The design system in code: its colours, fonts and text sizes. A test compares the colours with the design.

use std::sync::Arc;

use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, FontTweak};
use eframe::egui::{Stroke, Theme, Visuals, style};

pub const PAGE: Color32 = hex(0x15_18_1c);
pub const PANEL: Color32 = hex(0x0d_10_14);
pub const PANEL_BORDER: Color32 = hex(0x3d_43_4d);
pub const TOOLTIP: Color32 = hex(0x08_0a_12);
pub const TOOLTIP_BORDER: Color32 = hex(0x56_5c_68);
pub const LINE: Color32 = hex(0x2c_31_39);
pub const ROW_LINE: Color32 = hex(0x1f_24_2b);
pub const FIELD: Color32 = hex(0x15_19_1f);
pub const BUTTON: Color32 = hex(0x2a_2f_37);
pub const BUTTON_HOVER: Color32 = hex(0x35_3b_45);
pub const CONTROL_BORDER: Color32 = hex(0x4b_52_5d);
pub const OUTLINE: Color32 = hex(0x63_6b_77);
pub const TEXT_STRONG: Color32 = hex(0xf2_f4_f6);
pub const TEXT: Color32 = hex(0xe6_e9_ed);
pub const TEXT_SOFT: Color32 = hex(0xc9_ce_d6);
pub const TEXT_MUTED: Color32 = hex(0xa3_ac_b6);
pub const GOLD: Color32 = hex(0xe8_c2_5a);
pub const GOLD_VALUE: Color32 = hex(0xf2_c9_4c);
pub const CORAL: Color32 = hex(0xff_8c_6e);
pub const CORAL_HOVER: Color32 = hex(0xff_a1_89);
pub const ON_CORAL: Color32 = hex(0x1d_0f_0a);
pub const BLUE: Color32 = hex(0x8f_b8_ff);
pub const BLUE_HOVER: Color32 = hex(0xb8_d2_ff);
pub const REMOVE: Color32 = hex(0x2e_1a_18);
pub const REMOVE_HOVER: Color32 = hex(0x43_23_1f);
pub const REMOVE_BORDER: Color32 = hex(0x6b_38_30);
pub const REMOVE_TEXT: Color32 = hex(0xff_d9_d2);
pub const PRICE_BELOW: Color32 = BLUE;
pub const PRICE_ABOVE: Color32 = CORAL;
pub const FOCUS: Color32 = TEXT_STRONG;
/// How much of its colour the fill between a chart's thick line and normal has
pub const WASH: f32 = 0.26;

const fn hex(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// A size of text, and its font
#[derive(Clone, Copy, Debug)]
pub struct Type {
    font: &'static str,
    size: f32,
    /// The height of a line
    pub line: f32,
    /// What's added to each space. Inside a price, gold and silver need a little more.
    pub word_space: f32,
}

impl Type {
    const fn new(font: &'static str, size: f32, line: f32) -> Self {
        Self {
            font,
            size,
            line,
            word_space: 0.0,
        }
    }

    const fn with_word_space(self, word_space: f32) -> Self {
        Self { word_space, ..self }
    }

    pub fn font(self) -> FontId {
        FontId::new(self.size, FontFamily::Name(self.font.into()))
    }

    /// How far under the top of its line the text stands. The design was drawn in a browser, and this is how one works
    /// it out.
    pub fn baseline(self) -> f32 {
        let (above, below) = if self.font.starts_with("Inter") {
            (0.969, 0.241)
        } else {
            (0.8, 0.2)
        };
        let above = (above * self.size).round();
        let below = (below * self.size).round();
        above + ((self.line - above - below) / 2.0).floor()
    }
}

pub const TITLE: Type = Type::new("Inter 600", 24.0, 32.0);
pub const NAME: Type = Type::new("Inter 600", 14.0, 20.0);
pub const TAB: Type = Type::new("Inter 500", 14.0, 20.0);
pub const FRAME_CONTROL: Type = Type::new("Inter 400", 13.0, 18.0);
pub const STATUS: Type = Type::new("Inter 400", 12.0, 16.0);

pub const FIGURE: Type = Type::new("Alegreya Sans 700", 22.0, 28.0).with_word_space(2.0);
pub const SECTION: Type = Type::new("Alegreya Sans 700", 17.0, 22.0);
pub const NUMBER: Type = BODY_BOLD.with_word_space(2.0);
pub const OTHER_PRICE: Type = BODY.with_word_space(2.0);
pub const ITEM: Type = Type::new("Alegreya Sans 500", 16.0, 22.0);
pub const BODY: Type = Type::new("Alegreya Sans 400", 16.0, 22.0);
pub const BODY_BOLD: Type = Type::new("Alegreya Sans 700", 16.0, 22.0);
pub const CONTROL: Type = Type::new("Alegreya Sans 400", 15.0, 20.0);
pub const CONTROL_BOLD: Type = Type::new("Alegreya Sans 700", 15.0, 20.0);
pub const SMALL: Type = Type::new("Alegreya Sans 400", 14.0, 19.0);
pub const HEAD: Type = Type::new("Alegreya Sans 500", 14.0, 19.0);
pub const SMALL_BOLD: Type = Type::new("Alegreya Sans 700", 14.0, 19.0);
pub const NOTICE: Type = Type::new("Alegreya Sans 400", 16.0, 21.0);
pub const NOTICE_TITLE: Type = Type::new("Alegreya Sans 700", 16.0, 21.0);
/// The names and numbers around the chart
pub const CHART: Type = Type::new("Alegreya Sans 400", 14.0, 16.0);
pub const CHART_BOLD: Type = Type::new("Alegreya Sans 700", 14.0, 16.0);
/// The same, for what has a price in it
pub const CHART_PRICE: Type = CHART.with_word_space(1.5);
pub const CHART_PRICE_BOLD: Type = CHART_BOLD.with_word_space(1.5);
/// A price in the middle of small text
pub const SMALL_PRICE: Type = SMALL.with_word_space(1.5);
pub const SMALL_PRICE_BOLD: Type = SMALL_BOLD.with_word_space(1.5);
pub const DETAILS_TITLE: Type = Type::new("Alegreya Sans 700", 17.0, 23.0).with_word_space(1.5);
pub const DETAILS: Type = CONTROL.with_word_space(1.5);

/// Sets the fonts, and what egui draws by itself.
pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    // The design is always dark, so the window's frame is too.
    ctx.set_theme(Theme::Dark);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = PAGE;
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.inactive.bg_fill = CONTROL_BORDER;
    visuals.widgets.hovered.bg_fill = OUTLINE;
    visuals.widgets.active.bg_fill = OUTLINE;
    visuals.selection.bg_fill = CONTROL_BORDER;
    visuals.selection.stroke.color = TEXT_STRONG;
    // The mark in a field where the next letter goes. If it blinked, an idle window would be drawn all the time.
    visuals.text_cursor.stroke = Stroke::new(1.0, TEXT_STRONG);
    visuals.text_cursor.blink = false;
    ctx.set_visuals_of(Theme::Dark, visuals);
    // As in Windows
    ctx.options_mut(|options| options.input_options.max_double_click_delay = 0.5);
    ctx.style_mut_of(Theme::Dark, |look| {
        // Nothing moves by itself
        look.animation_time = 0.0;
        look.scroll_animation = style::ScrollAnimation::none();
        // A scroll bar floats, and is only there while the pointer is over the list
        look.spacing.scroll = style::ScrollStyle {
            bar_width: 8.0,
            floating_width: 4.0,
            dormant_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_background_opacity: 0.0,
            active_handle_opacity: 1.0,
            interact_background_opacity: 0.0,
            ..style::ScrollStyle::floating()
        };
    });
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let inter = include_bytes!("../../assets/fonts/Inter.ttf");
    for (name, weight) in [
        ("Inter 400", 400.0),
        ("Inter 500", 500.0),
        ("Inter 600", 600.0),
    ] {
        let tweak = FontTweak {
            coords: VariationCoords::new([(b"wght", weight)]),
            ..FontTweak::default()
        };
        add(&mut fonts, name, FontData::from_static(inter).tweak(tweak));
    }
    let alegreya: [(_, &[u8]); 3] = [
        (
            "Alegreya Sans 400",
            include_bytes!("../../assets/fonts/AlegreyaSans-Regular.ttf"),
        ),
        (
            "Alegreya Sans 500",
            include_bytes!("../../assets/fonts/AlegreyaSans-Medium.ttf"),
        ),
        (
            "Alegreya Sans 700",
            include_bytes!("../../assets/fonts/AlegreyaSans-Bold.ttf"),
        ),
    ];
    for (name, file) in alegreya {
        add(&mut fonts, name, FontData::from_static(file));
    }
    fonts
}

fn add(fonts: &mut FontDefinitions, name: &str, font: FontData) {
    fonts.font_data.insert(name.into(), Arc::new(font));
    let family = FontFamily::Name(name.into());
    fonts.families.insert(family, vec![name.into()]);
    // egui needs these two for what it draws by itself
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push(name.into());
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::RawInput;

    use super::*;
    use crate::market::is_letter;

    const DESIGN: &str =
        include_str!("../../docs/plans/forever-trade-desk/mockup/design-system/tokens.json");

    /// What the design says about something, such as the "value" of a colour
    fn design(name: &str, what: &str) -> &'static str {
        let find = |text: &'static str, words: String| {
            let (_, rest) = text
                .split_once(&words)
                .unwrap_or_else(|| panic!("no {words}"));
            rest
        };
        let about = find(DESIGN, format!("\"name\": \"{name}\""));
        let value = find(about, format!("\"{what}\": ")).trim_start_matches('"');
        value.split(['"', ',', '\r', '\n']).next().unwrap()
    }

    #[test]
    fn it_has_the_colors_of_the_design() {
        for (name, color) in [
            ("page", PAGE),
            ("panel", PANEL),
            ("panel-border", PANEL_BORDER),
            ("tooltip", TOOLTIP),
            ("tooltip-border", TOOLTIP_BORDER),
            ("line", LINE),
            ("row-line", ROW_LINE),
            ("field", FIELD),
            ("button", BUTTON),
            ("button-hover", BUTTON_HOVER),
            ("control-border", CONTROL_BORDER),
            ("outline", OUTLINE),
            ("text-strong", TEXT_STRONG),
            ("text", TEXT),
            ("text-soft", TEXT_SOFT),
            ("text-muted", TEXT_MUTED),
            ("gold", GOLD),
            ("gold-value", GOLD_VALUE),
            ("coral", CORAL),
            ("coral-hover", CORAL_HOVER),
            ("on-coral", ON_CORAL),
            ("blue", BLUE),
            ("blue-hover", BLUE_HOVER),
            ("remove", REMOVE),
            ("remove-hover", REMOVE_HOVER),
            ("remove-border", REMOVE_BORDER),
            ("remove-text", REMOVE_TEXT),
            ("price-below", PRICE_BELOW),
            ("price-above", PRICE_ABOVE),
            ("focus", FOCUS),
        ] {
            let mut value = design(name, "value");
            // One can be the same as another
            if let Some(other) = value.strip_prefix('{') {
                value = design(other.trim_end_matches('}'), "value");
            }
            let [r, g, b, _] = color.to_array();
            assert_eq!(format!("#{r:02x}{g:02x}{b:02x}"), value, "{name}");
        }
        assert_eq!(WASH.to_string(), design("wash", "value"));
    }

    #[test]
    fn it_has_the_text_sizes_of_the_design() {
        for (name, font, style) in [
            ("title", "Inter", TITLE),
            ("tab", "Inter", TAB),
            ("frame-control", "Inter", FRAME_CONTROL),
            ("status", "Inter", STATUS),
            ("figure", "Alegreya Sans", FIGURE),
            ("section", "Alegreya Sans", SECTION),
            ("number", "Alegreya Sans", NUMBER),
            ("body", "Alegreya Sans", BODY),
            ("control", "Alegreya Sans", CONTROL),
            ("small", "Alegreya Sans", SMALL),
        ] {
            let weight = design(name, "fontWeight");
            assert_eq!(style.font, format!("{font} {weight}"), "{name}");
            assert_eq!(format!("{}px", style.size), design(name, "fontSize"));
            assert_eq!(format!("{}px", style.line), design(name, "lineHeight"));
        }
    }

    #[test]
    fn both_fonts_have_every_letter_of_a_name() {
        let ctx = Context::default();
        apply(&ctx);
        let mut output = ctx.run_ui(RawInput::default(), |_| {});
        output.textures_delta.clear();
        let letters: String = ('\0'..'\u{3000}').filter(|c| is_letter(*c)).collect();
        assert!(letters.len() > 600);
        for style in [NAME, ITEM, BODY, BODY_BOLD] {
            assert!(ctx.fonts_mut(|fonts| fonts.has_glyphs(&style.font(), &letters)));
        }
    }
}
