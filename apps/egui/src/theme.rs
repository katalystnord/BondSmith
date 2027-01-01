//! Colors and controls.

use std::cell::Cell;

use egui::{Color32, CornerRadius, FontId, RichText, Stroke, Ui, vec2};

thread_local! {
    /// The window is drawn by one thread, and by each of the tests in a thread of its own.
    static DARK: Cell<bool> = const { Cell::new(false) };
}

#[must_use]
pub fn is_dark() -> bool {
    DARK.get()
}

const fn rgb(c: u32) -> Color32 {
    let [_, r, g, b] = c.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn pick(light: u32, dark: u32) -> Color32 {
    rgb(if is_dark() { dark } else { light })
}

/// Colors in light and in dark, as in BondSmith's desktop program (`styles/tokens.css` and
/// `theme.ts` in `apps/desktop/src`).
macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident $light:literal $dark:literal;)*) => {
        $($(#[$doc])* #[must_use] pub fn $name() -> Color32 { pick($light, $dark) })*
    };
}

colors! {
    /// What to do next, and what is chosen in the panels. Never used for marks in a picture.
    primary 0x00c8_1e32 0x00d9_2d3a;
    /// Text on a tint of it.
    primary_ink 0x00a3_172a 0x00ff_7a85;
    /// Marks under the mouse in a picture. Red there means a peak, or something that goes away.
    selection 0x0025_63eb 0x0060_a5fa;
    chrome 0x00f7_f6f2 0x000c_0d10;
    panel 0x00fb_faf7 0x0013_161c;
    /// Under the mouse.
    light 0x00ec_eae4 0x001f_232c;
    line 0x00e4_e2db 0x0022_2630;
    strong_line 0x00cf_ccc3 0x0034_3a47;
    text 0x0011_1214 0x00ec_eef2;
    gray 0x0059_5c64 0x0087_8d9a;
    error 0x00b9_1c1c 0x00f8_7171;
    trace 0x0011_1214 0x00ec_eef2;
    /// [`primary`] as a tint on the panels.
    tint 0x00f6_e1e1 0x0033_1a21;
    tint_line 0x00e3_9aa3 0x007c_2931;
    /// Text of less weight than [`text`], such as on buttons.
    ink2 0x0045_474d 0x00b6_bbc6;
    /// What buttons that exclude each other lie in.
    trough 0x00eb_e9e3 0x000c_0d10;
    ok 0x0015_7347 0x004a_de80;
    warning 0x00b4_5309 0x00fb_bf24;
    /// Lines and text of the axes in a picture.
    axis 0x008a_8f99 0x005b_6170;
    axis_text 0x004a_4f58 0x00a9_afbb;
    grid 0x00ea_eaea 0x001d_1e21;
    peak 0x00c8_1e32 0x00f2_5562;
    integral 0x000f_766e 0x002d_d4bf;
    multiplet 0x006a_3d9a 0x00c4_a5ec;
    /// Shifts that are estimated, not measured.
    estimate 0x005b_4fcf 0x00a5_a0f5;
    positive 0x0000_72b2 0x0000_9e73;
    negative 0x00d5_5e00 0x00e6_9f00;
    /// What the drawing and the spectra are on.
    paper 0x00ff_ffff 0x000c_0d10;
    /// Buttons, fields and windows in front of others.
    raised 0x00ff_ffff 0x001a_1e26;
}

/// A pale color for a background, given as it is in light. In dark it is as faint a hint of it.
#[must_use]
pub fn soft(pale: u32) -> Color32 {
    let light = rgb(pale);
    if !is_dark() {
        return light;
    }
    let less = [light.r(), light.g(), light.b()].map(|c| 255.0 - f32::from(c));
    let most = less.iter().copied().fold(1.0, f32::max);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [r, g, b] = less.map(|c| (255.0 - c / most * 255.0) as u8);
    raised().lerp_to_gamma(Color32::from_rgb(r, g, b), 0.22 * (most / 40.0).clamp(0.25, 1.0))
}

/// A strong color for an icon, given as it is in light.
#[must_use]
pub fn vivid(c: u32) -> Color32 {
    if is_dark() { rgb(c).lerp_to_gamma(Color32::WHITE, 0.35) } else { rgb(c) }
}

/// A color that the engine gives to lines and text of a drawing. Black is white on dark paper; all
/// other colors mean something and stay.
#[must_use]
pub fn ink(c: Color32) -> Color32 {
    if is_dark() && c.r() < 32 && c.g() < 32 && c.b() < 32 { text().gamma_multiply_u8(c.a()) } else { c }
}

/// As [`ink`], for what lies behind them: pale colors become hints.
#[must_use]
pub fn back(c: Color32) -> Color32 {
    let bright = 0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b());
    if is_dark() && bright > 0.72 * 255.0 { c.gamma_multiply(0.3) } else { ink(c) }
}

/// Names of the heavier weights of the window's typefaces.
const MEDIUM: &str = "medium";
const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";
const MONO_BOLD: &str = "mono-bold";

/// For spectra shown together; told apart with any color vision (Okabe and Ito).
#[must_use]
pub fn series() -> [Color32; 7] {
    [
        trace(),
        rgb(0x00d5_5e00),
        rgb(0x0000_9e73),
        rgb(0x00cc_79a7),
        pick(0x0000_72b2, 0x003b_9fd6),
        rgb(0x00e6_9f00),
        rgb(0x0056_b4e9),
    ]
}

pub fn install(ctx: &egui::Context) {
    use egui::TextStyle::{Body, Button, Heading, Small};
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [
        ("inter", &include_bytes!("../../../assets/fonts/inter/Inter-Regular.ttf")[..]),
        (MEDIUM, &include_bytes!("../../../assets/fonts/inter/Inter-Medium.ttf")[..]),
        (SEMIBOLD, &include_bytes!("../../../assets/fonts/inter/Inter-SemiBold.ttf")[..]),
        (BOLD, &include_bytes!("../../../assets/fonts/inter/Inter-Bold.ttf")[..]),
        ("mono", &include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf")[..]),
        (MONO_BOLD, &include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Bold.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(data).into());
    }
    // The fonts of egui stay behind them, for signs that they do not have.
    let usual = fonts.families[&egui::FontFamily::Proportional].clone();
    let with =
        |first: &str| std::iter::once(first.to_owned()).chain(usual.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(egui::FontFamily::Proportional, with("inter"));
    fonts.families.insert(egui::FontFamily::Monospace, with("mono"));
    for name in [MEDIUM, SEMIBOLD, BOLD, MONO_BOLD] {
        fonts.families.insert(egui::FontFamily::Name(name.into()), with(name));
    }
    let arimo = include_bytes!("../../../assets/fonts/arimo/Arimo-Regular.ttf");
    let name = crate::structure::LABELS;
    fonts.font_data.insert(name.into(), egui::FontData::from_static(arimo).into());
    // Signs that it does not have come from the font of the window.
    let mut family = vec![name.to_owned()];
    family.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name(name.into()), family);
    ctx.set_fonts(fonts);
    look(ctx, false);
    ctx.all_styles_mut(|s| {
        for (style, size) in [(Body, 12.5), (Button, 12.5), (Heading, 15.0), (Small, 11.0)] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.spacing.button_padding = vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.item_spacing = vec2(6.0, 6.0);
    });
}

/// Change to the light or the dark colors.
pub fn look(ctx: &egui::Context, dark: bool) {
    DARK.set(dark);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = self::panel();
    v.window_fill = self::raised();
    v.extreme_bg_color = self::raised();
    v.window_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = self::tint();
    v.selection.stroke = Stroke::new(1.0, self::primary_ink());
    v.faint_bg_color = self::chrome();
    v.hyperlink_color = self::primary_ink();
    v.error_fg_color = self::error();
    v.widgets.noninteractive.fg_stroke.color = self::text();
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self::line());
    for (look, fill, line) in [
        (&mut v.widgets.inactive, self::raised(), self::strong_line()),
        (&mut v.widgets.hovered, self::light(), self::strong_line()),
        (&mut v.widgets.active, self::light(), self::strong_line()),
        (&mut v.widgets.open, self::raised(), self::gray()),
    ] {
        (look.bg_fill, look.weak_bg_fill) = (fill, fill);
        look.bg_stroke = Stroke::new(1.0, line);
        look.fg_stroke = Stroke::new(1.2, self::text());
        look.corner_radius = CornerRadius::same(6);
        look.expansion = 0.0;
    }
    // Tracks of sliders; buttons have the weak fill.
    v.widgets.inactive.bg_fill = pick(0x00dd_dad1, 0x0034_3a47);
    v.slider_trailing_fill = true;
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, v.clone());
    }
}

/// Weights and kinds of type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Medium,
    Semibold,
    Bold,
    Mono,
    MonoBold,
}

impl Face {
    #[must_use]
    pub fn size(self, size: f32) -> FontId {
        let family = match self {
            Self::Regular => egui::FontFamily::Proportional,
            Self::Medium => egui::FontFamily::Name(MEDIUM.into()),
            Self::Semibold => egui::FontFamily::Name(SEMIBOLD.into()),
            Self::Bold => egui::FontFamily::Name(BOLD.into()),
            Self::Mono => egui::FontFamily::Monospace,
            Self::MonoBold => egui::FontFamily::Name(MONO_BOLD.into()),
        };
        FontId::new(size, family)
    }
    #[must_use]
    pub fn text(self, text: impl Into<String>, size: f32, color: Color32) -> RichText {
        RichText::new(text).font(self.size(size)).color(color)
    }
}

/// How a button looks.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub font: Face,
    pub size: f32,
    pub ink: Color32,
    pub fill: Color32,
    pub line: Color32,
    pub radius: u8,
    pub pad: egui::Vec2,
    pub high: f32,
}

const CLEAR: Color32 = Color32::TRANSPARENT;

impl Look {
    /// The one thing to do next.
    #[must_use]
    pub fn main() -> Self {
        Self {
            font: Face::Medium,
            size: 12.0,
            ink: Color32::WHITE,
            fill: primary(),
            line: primary(),
            radius: 6,
            pad: vec2(10.0, 0.0),
            high: 26.0,
        }
    }
    #[must_use]
    pub fn plain() -> Self {
        Self {
            size: 11.5,
            ink: text(),
            fill: raised(),
            line: strong_line(),
            pad: vec2(9.0, 0.0),
            ..Self::main()
        }
    }
    /// In the bar at the top.
    #[must_use]
    pub fn chrome() -> Self {
        Self { size: 11.5, ink: ink2(), fill: CLEAR, line: line(), pad: vec2(8.0, 0.0), ..Self::main() }
    }
    /// One of several tools or kinds in a row.
    #[must_use]
    pub fn option() -> Self {
        Self {
            size: 11.5,
            ink: ink2(),
            fill: CLEAR,
            line: CLEAR,
            high: 22.0,
            pad: vec2(9.0, 0.0),
            ..Self::main()
        }
    }
    #[must_use]
    pub fn option_on() -> Self {
        Self { ink: primary_ink(), fill: tint(), line: tint_line(), ..Self::option() }
    }
    /// A small thing to do, beside a heading.
    #[must_use]
    pub fn link() -> Self {
        Self {
            size: 10.5,
            ink: primary_ink(),
            fill: tint(),
            line: CLEAR,
            radius: 5,
            pad: vec2(6.0, 0.0),
            high: 17.0,
            ..Self::main()
        }
    }
    /// Round at the ends.
    #[must_use]
    pub fn chip() -> Self {
        Self {
            font: Face::Regular,
            size: 11.0,
            ink: ink2(),
            fill: panel(),
            line: line(),
            radius: 99,
            pad: vec2(9.0, 0.0),
            high: 20.0,
        }
    }
    /// In the bar below a spectrum.
    #[must_use]
    pub fn action() -> Self {
        Self {
            size: 11.5,
            ink: text(),
            fill: CLEAR,
            line: CLEAR,
            radius: 99,
            pad: vec2(9.0, 0.0),
            high: 25.0,
            ..Self::main()
        }
    }
    #[must_use]
    pub fn action_on() -> Self {
        Self { ink: primary_ink(), fill: tint(), line: tint_line(), ..Self::action() }
    }
}

/// Keys as they are written on this kind of computer: `⇧⌘O`, or `Ctrl+Shift+O`.
#[must_use]
pub fn keys(key: &str, shift: bool) -> String {
    match (cfg!(target_os = "macos"), shift) {
        (true, true) => format!("\u{21e7}\u{2318}{key}"),
        (true, false) => format!("\u{2318}{key}"),
        (false, true) => format!("Ctrl+Shift+{key}"),
        (false, false) => format!("Ctrl+{key}"),
    }
}

/// What is on a button besides its text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Extra<'a> {
    pub icon: Option<crate::icons::Icon>,
    /// The key that does the same. It stands first, in a small frame if `framed`.
    pub key: &'a str,
    pub framed: bool,
    /// It opens a menu.
    pub menu: bool,
    pub wide: bool,
    pub on: bool,
    pub dot: Option<Color32>,
}

#[allow(clippy::too_many_lines)]
pub fn button_with(ui: &mut Ui, text: &str, look: Look, x: Extra) -> egui::Response {
    const GAP: f32 = 5.0;
    let lay = |s: &str, font: FontId, color| ui.painter().layout_no_wrap(s.to_owned(), font, color);
    let words = lay(text, look.font.size(look.size), look.ink);
    let key = (!x.key.is_empty())
        .then(|| lay(x.key, Face::Mono.size(10.0), if x.framed { self::ink2() } else { self::gray() }));
    let caret = x.menu.then_some(7.0);
    let mut wide = words.size().x;
    let mut parts = usize::from(!text.is_empty());
    for w in [
        x.dot.map(|_| 7.0),
        x.icon.map(|_| look.size + 2.0),
        key.as_ref().map(|k| k.size().x + if x.framed { 9.0 } else { 0.0 }),
        caret,
    ]
    .into_iter()
    .flatten()
    {
        wide += w;
        parts += 1;
    }
    #[allow(clippy::cast_precision_loss)]
    let inner = wide + GAP * parts.saturating_sub(1) as f32;
    let full = if x.wide { ui.available_width() } else { inner + 2.0 * look.pad.x };
    // Text that does not fit is cut off rather than over the edge.
    let (rect, r) = ui.allocate_exact_size(vec2(full, look.high), egui::Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| {
        if x.on {
            egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, true, text)
        } else {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, text)
        }
    });
    if ui.is_rect_visible(rect) {
        let p = ui.painter().with_clip_rect(rect.expand(3.0).intersect(ui.clip_rect()));
        let pressed = r.is_pointer_button_down_on();
        let fill = if !r.hovered() && !pressed {
            look.fill
        } else if look.fill == self::primary() {
            pick(0x00a3_172a, 0x00b7_1f2c)
        } else if look.fill == self::tint() {
            self::tint_line().gamma_multiply(0.45)
        } else {
            self::light()
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let radius = CornerRadius::same(look.radius.min((rect.height() / 2.0) as u8));
        p.rect(rect, radius, fill, Stroke::new(1.0, look.line), egui::StrokeKind::Inside);
        if r.has_focus() {
            p.rect_stroke(
                rect.expand(1.5),
                radius,
                Stroke::new(1.5, self::selection()),
                egui::StrokeKind::Outside,
            );
        }
        let mut left = rect.center().x - inner / 2.0;
        let middle = rect.center().y;
        if let Some(color) = x.dot {
            p.circle_filled(egui::pos2(left + 3.5, middle), 3.5, color);
            left += 7.0 + GAP;
        }
        if let Some(icon) = x.icon {
            let side = look.size + 2.0;
            icon.paint(
                &p,
                egui::Rect::from_center_size(egui::pos2(left + side / 2.0, middle), vec2(side, side)),
                look.ink,
            );
            left += side + GAP;
        }
        if let Some(k) = key {
            let w = k.size().x + if x.framed { 9.0 } else { 0.0 };
            if x.framed {
                let cap = egui::Rect::from_center_size(egui::pos2(left + w / 2.0, middle), vec2(w, 17.0));
                p.rect(
                    cap,
                    4.0,
                    self::raised(),
                    Stroke::new(1.0, self::strong_line()),
                    egui::StrokeKind::Inside,
                );
            }
            let at = egui::pos2(left + (w - k.size().x) / 2.0, middle - k.size().y / 2.0);
            p.galley(at, k, self::ink2());
            left += w + GAP;
        }
        let w = words.size().x;
        p.galley(egui::pos2(left, middle - words.size().y / 2.0), words, look.ink);
        left += w + GAP;
        if caret.is_some() {
            triangle(&p, egui::pos2(left + 3.5, middle + 1.0), true, look.ink);
        }
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn button(ui: &mut Ui, text: &str, look: Look) -> egui::Response {
    button_with(ui, text, look, Extra::default())
}

/// As wide as there is room.
pub fn wide(ui: &mut Ui, text: &str, look: Look) -> egui::Response {
    button_with(ui, text, look, Extra { wide: true, ..Extra::default() })
}

/// A button with only an icon. `name` is what it is called.
pub fn icon_button(
    ui: &mut Ui,
    icon: crate::icons::Icon,
    name: &str,
    size: egui::Vec2,
    on: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    let fill = if on || r.hovered() { self::light() } else { CLEAR };
    ui.painter().rect_filled(rect, 6.0, fill);
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.5, self::selection()), egui::StrokeKind::Inside);
    }
    let side = (size.y * 0.58).min(15.0);
    icon.paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), vec2(side, side)),
        if on { self::text() } else { self::ink2() },
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One of several in a row that belong together. Gives the one that was clicked.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, now: T, all: &[(T, &str)], mono: bool) -> Option<T> {
    let mut picked = None;
    let room = ui.available_width();
    let frame = egui::Frame::new()
        .fill(self::trough())
        .stroke(Stroke::new(1.0, self::line()))
        .corner_radius(8)
        .inner_margin(3.0);
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            #[allow(clippy::cast_precision_loss)]
            let each = ((room - 8.0) / all.len() as f32 - 2.0).max(20.0);
            for (value, name) in all {
                let on = *value == now;
                let (rect, r) = ui.allocate_exact_size(vec2(each, 20.0), egui::Sense::click());
                let enabled = ui.is_enabled();
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, on, *name)
                });
                let fill = if on {
                    self::raised()
                } else if r.hovered() {
                    self::light()
                } else {
                    CLEAR
                };
                ui.painter().rect_filled(rect, 6.0, fill);
                if r.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        6.0,
                        Stroke::new(1.5, self::selection()),
                        egui::StrokeKind::Inside,
                    );
                }
                let font = match (mono, on) {
                    (true, _) => Face::MonoBold.size(10.0),
                    (_, true) => Face::Semibold.size(11.5),
                    _ => Face::Medium.size(11.5),
                };
                let ink = if on { self::text() } else { self::ink2() };
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, name, font, ink);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    picked = Some(*value);
                }
            }
        });
    });
    picked
}

/// A name at the left and its value at the right.
pub fn fact(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(Face::Regular.text(name, 11.5, self::gray()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = Face::Mono.text(value, 11.5, self::text());
            ui.add(egui::Label::new(text).truncate().selectable(true)).on_hover_text(value);
        });
    });
}

/// A round label that only tells something.
pub fn badge(
    ui: &mut Ui,
    text: impl Into<String>,
    font: FontId,
    ink: Color32,
    line: Color32,
) -> egui::Response {
    pill(ui, text, font, ink, self::raised(), line, 99)
}

/// A few words in a colored frame that is just as high as they need.
pub fn pill(
    ui: &mut Ui,
    text: impl Into<String>,
    font: FontId,
    ink: Color32,
    fill: Color32,
    line: Color32,
    radius: u8,
) -> egui::Response {
    let words = ui.painter().layout_no_wrap(text.into(), font, ink);
    let name = words.text().to_owned();
    let pad = if radius > 9 { vec2(8.0, 2.5) } else { vec2(5.0, 2.0) };
    let (rect, r) = ui.allocate_exact_size(words.size() + 2.0 * pad, egui::Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &name));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let radius = CornerRadius::same(radius.min((rect.height() / 2.0) as u8));
    ui.painter().rect(rect, radius, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    ui.painter().galley(rect.min + pad, words, ink);
    r
}

/// What `add` makes in a row, with a frame of this height behind it. A frame of egui would be as
/// high as the bar.
pub fn behind<T>(
    ui: &mut Ui,
    (pad, high): (f32, f32),
    radius: u8,
    fill: Color32,
    line: Color32,
    add: impl FnOnce(&mut Ui) -> T,
) -> T {
    let place = ui.painter().add(egui::Shape::Noop);
    ui.add_space(pad);
    let all = ui.scope(add);
    ui.add_space(pad);
    let inside = all.response.rect;
    let rect = egui::Rect::from_center_size(inside.center(), vec2(inside.width() + 2.0 * pad, high));
    let frame =
        egui::epaint::RectShape::new(rect, radius, fill, Stroke::new(1.0, line), egui::StrokeKind::Outside);
    ui.painter().set(place, frame);
    all.inner
}

/// A small triangle that points down or to the right, for what folds or opens.
pub fn triangle(p: &egui::Painter, c: egui::Pos2, down: bool, ink: Color32) {
    let points = if down {
        vec![c + vec2(-3.2, -2.0), c + vec2(3.2, -2.0), c + vec2(0.0, 2.6)]
    } else {
        vec![c + vec2(-2.0, -3.2), c + vec2(2.6, 0.0), c + vec2(-2.0, 3.2)]
    };
    p.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
}

/// A box to tick.
pub fn check(ui: &mut Ui, on: &mut bool, text: impl Into<RichText>) -> egui::Response {
    let text: RichText = text.into();
    let name = text.text().to_owned();
    let words = egui::WidgetText::from(text).into_galley(
        ui,
        None,
        ui.available_width() - 22.0,
        egui::TextStyle::Body,
    );
    let size = vec2(words.size().x + 21.0, words.size().y.max(17.0));
    let (rect, mut r) = ui.allocate_exact_size(size, egui::Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, &name));
    let box_ = egui::Rect::from_center_size(rect.left_center() + vec2(7.5, 0.0), vec2(13.0, 13.0));
    let (fill, line) = match (*on, r.hovered()) {
        (true, false) => (self::primary(), self::primary()),
        (true, true) => (self::primary_ink(), self::primary_ink()),
        (false, true) => (self::light(), self::gray()),
        (false, false) => (self::raised(), self::gray()),
    };
    ui.painter().rect(box_, 2.5, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    if r.has_focus() {
        ui.painter().rect_stroke(
            box_.expand(1.5),
            3.5,
            Stroke::new(1.5, self::selection()),
            egui::StrokeKind::Outside,
        );
    }
    if *on {
        let c = box_.center();
        let line = vec![c + vec2(-3.4, 0.2), c + vec2(-1.0, 2.7), c + vec2(3.5, -2.6)];
        ui.painter().add(egui::Shape::line(line, Stroke::new(1.8, Color32::WHITE)));
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 21.0, rect.center().y - words.size().y / 2.0),
        words,
        self::text(),
    );
    r
}

/// A button that stays down while what it stands for is on.
pub fn toggle(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    button_with(
        ui,
        text,
        if on { Look::option_on() } else { Look::option() },
        Extra { on, ..Extra::default() },
    )
}

/// The one thing to do next.
pub fn main_button(ui: &mut Ui, text: &str) -> egui::Response {
    button(ui, text, Look::main())
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(self::gray())
}

/// A thin line between parts of a panel.
pub fn rule(ui: &mut Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, self::line());
    ui.add_space(6.0);
}

/// Heading of a part of a panel, in small capitals. It is read out as it is written here.
pub fn title(ui: &mut Ui, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), Face::Semibold.size(10.5), self::gray());
    let (rect, r) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, self::gray());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    r
}

/// Heading of something smaller inside such a part.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(Face::Semibold.text(text, 10.5, self::gray()));
}

/// One of several that exclude each other.
pub fn choice<T: PartialEq>(ui: &mut Ui, now: &mut T, value: T, text: &str) -> egui::Response {
    let mut r = toggle(ui, text, *now == value);
    if r.clicked() && *now != value {
        *now = value;
        r.mark_changed();
    }
    r
}
