//! Colors and controls.

use egui::{Color32, CornerRadius, FontId, RichText, Stroke, Ui, vec2};

pub const PRIMARY: Color32 = Color32::from_rgb(0x16, 0x77, 0x82);
pub const LIGHT: Color32 = Color32::from_rgb(0xef, 0xf2, 0xf5);
pub const LINE: Color32 = Color32::from_rgb(0xca, 0xd3, 0xdd);
pub const TEXT: Color32 = Color32::from_rgb(0x2b, 0x2f, 0x33);
pub const GRAY: Color32 = Color32::from_rgb(0x5d, 0x64, 0x6b);
pub const ERROR: Color32 = Color32::from_rgb(0xb4, 0x23, 0x18);
pub const TRACE: Color32 = Color32::from_rgb(0x1b, 0x2a, 0x41);
pub const PEAK: Color32 = Color32::from_rgb(0xb4, 0x23, 0x18);
pub const INTEGRAL: Color32 = Color32::from_rgb(0x1d, 0x7a, 0x3e);
pub const MULTIPLET: Color32 = Color32::from_rgb(0x6a, 0x3d, 0x9a);
pub const POSITIVE: Color32 = Color32::from_rgb(0x00, 0x72, 0xb2);
pub const NEGATIVE: Color32 = Color32::from_rgb(0xd5, 0x5e, 0x00);

/// For spectra shown together; told apart with any color vision (Okabe and Ito).
pub const SERIES: [Color32; 7] = [
    TRACE,
    Color32::from_rgb(0xd5, 0x5e, 0x00),
    Color32::from_rgb(0x00, 0x9e, 0x73),
    Color32::from_rgb(0xcc, 0x79, 0xa7),
    Color32::from_rgb(0x00, 0x72, 0xb2),
    Color32::from_rgb(0xe6, 0x9f, 0x00),
    Color32::from_rgb(0x56, 0xb4, 0xe9),
];

pub fn install(ctx: &egui::Context) {
    use egui::TextStyle::{Body, Button, Heading, Small};
    ctx.set_theme(egui::Theme::Light);
    let mut fonts = egui::FontDefinitions::default();
    let arimo = include_bytes!("../../../assets/fonts/arimo/Arimo-Regular.ttf");
    let name = crate::structure::LABELS;
    fonts.font_data.insert(name.into(), egui::FontData::from_static(arimo).into());
    // Signs that it does not have come from the font of the window.
    let mut family = vec![name.to_owned()];
    family.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name(name.into()), family);
    ctx.set_fonts(fonts);
    let mut v = egui::Visuals::light();
    v.panel_fill = Color32::from_rgb(0xfa, 0xfb, 0xfc);
    v.window_fill = Color32::WHITE;
    v.extreme_bg_color = Color32::WHITE;
    v.window_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = Color32::from_rgb(0xc5, 0xe3, 0xe6);
    v.selection.stroke = Stroke::new(1.0, PRIMARY);
    v.hyperlink_color = PRIMARY;
    v.error_fg_color = ERROR;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (look, fill, line) in [
        (&mut v.widgets.inactive, Color32::WHITE, LINE),
        (&mut v.widgets.hovered, LIGHT, PRIMARY),
        (&mut v.widgets.active, LIGHT, PRIMARY),
        (&mut v.widgets.open, Color32::WHITE, PRIMARY),
    ] {
        (look.bg_fill, look.weak_bg_fill) = (fill, fill);
        look.bg_stroke = Stroke::new(1.0, line);
        look.fg_stroke = Stroke::new(1.2, TEXT);
        look.corner_radius = CornerRadius::same(4);
        look.expansion = 0.0;
    }
    // Tracks of sliders; buttons have the weak fill.
    v.widgets.inactive.bg_fill = Color32::from_rgb(0xdf, 0xe5, 0xea);
    v.slider_trailing_fill = true;
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, v.clone());
    }
    ctx.all_styles_mut(|s| {
        for (style, size) in [(Body, 13.0), (Button, 13.0), (Heading, 15.0), (Small, 11.0)] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.spacing.button_padding = vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.item_spacing = vec2(6.0, 6.0);
    });
}

/// A button that stays down while what it stands for is on.
pub fn toggle(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let ink = if on { Color32::WHITE } else { TEXT };
    let mut b = egui::Button::new(RichText::new(text).color(ink));
    if on {
        b = b.fill(PRIMARY);
    }
    let r = ui.add(b);
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, text));
    r
}

/// The one thing to do next.
pub fn main_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(PRIMARY))
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(GRAY)
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).strong().color(PRIMARY));
}
