//! Colors and controls.

use egui::{Color32, CornerRadius, FontId, RichText, Stroke, Ui, vec2};

// The light colors of BondSmith's desktop program (`apps/desktop/src/styles/tokens.css`).

/// What to do next, and what is chosen in the panels. Never used for marks in a picture.
pub const PRIMARY: Color32 = Color32::from_rgb(0xc8, 0x1e, 0x32);
/// Text on a light tint of it.
pub const PRIMARY_INK: Color32 = Color32::from_rgb(0xa3, 0x17, 0x2a);
/// Marks under the mouse in a picture. Red there means a peak, or something that goes away.
pub const SELECTION: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);
pub const CHROME: Color32 = Color32::from_rgb(0xf7, 0xf6, 0xf2);
pub const PANEL: Color32 = Color32::from_rgb(0xfb, 0xfa, 0xf7);
pub const LIGHT: Color32 = Color32::from_rgb(0xec, 0xea, 0xe4);
pub const LINE: Color32 = Color32::from_rgb(0xe4, 0xe2, 0xdb);
pub const STRONG_LINE: Color32 = Color32::from_rgb(0xcf, 0xcc, 0xc3);
pub const TEXT: Color32 = Color32::from_rgb(0x11, 0x12, 0x14);
pub const GRAY: Color32 = Color32::from_rgb(0x59, 0x5c, 0x64);
pub const ERROR: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c);
pub const TRACE: Color32 = TEXT;
/// [`PRIMARY`] as a light tint on the panels.
pub const TINT: Color32 = Color32::from_rgb(0xf6, 0xe1, 0xe1);
pub const TINT_LINE: Color32 = Color32::from_rgb(0xe3, 0x9a, 0xa3);

/// Text of less weight than [`TEXT`], such as on buttons.
pub const INK2: Color32 = Color32::from_rgb(0x45, 0x47, 0x4d);
pub const SEGMENTED: Color32 = Color32::from_rgb(0xeb, 0xe9, 0xe3);
pub const OK: Color32 = Color32::from_rgb(0x15, 0x73, 0x47);
pub const WARNING: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09);
/// Lines and text of the axes in a picture.
pub const AXIS: Color32 = Color32::from_rgb(0x8a, 0x8f, 0x99);
pub const AXIS_TEXT: Color32 = Color32::from_rgb(0x4a, 0x4f, 0x58);
pub const GRID: Color32 = Color32::from_rgb(0xea, 0xea, 0xea);

/// Names of the heavier weights of the window's typefaces.
const MEDIUM: &str = "medium";
const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";
const MONO_BOLD: &str = "mono-bold";

pub const PEAK: Color32 = PRIMARY;
pub const INTEGRAL: Color32 = Color32::from_rgb(0x0f, 0x76, 0x6e);
pub const MULTIPLET: Color32 = Color32::from_rgb(0x6a, 0x3d, 0x9a);
/// Shifts that are estimated, not measured.
pub const ESTIMATE: Color32 = Color32::from_rgb(0x5b, 0x4f, 0xcf);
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
    let mut v = egui::Visuals::light();
    v.panel_fill = PANEL;
    v.window_fill = Color32::WHITE;
    v.extreme_bg_color = Color32::WHITE;
    v.window_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = TINT;
    v.selection.stroke = Stroke::new(1.0, PRIMARY_INK);
    v.faint_bg_color = CHROME;
    v.hyperlink_color = PRIMARY_INK;
    v.error_fg_color = ERROR;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (look, fill, line) in [
        (&mut v.widgets.inactive, Color32::WHITE, STRONG_LINE),
        (&mut v.widgets.hovered, LIGHT, STRONG_LINE),
        (&mut v.widgets.active, LIGHT, STRONG_LINE),
        (&mut v.widgets.open, Color32::WHITE, GRAY),
    ] {
        (look.bg_fill, look.weak_bg_fill) = (fill, fill);
        look.bg_stroke = Stroke::new(1.0, line);
        look.fg_stroke = Stroke::new(1.2, TEXT);
        look.corner_radius = CornerRadius::same(6);
        look.expansion = 0.0;
    }
    // Tracks of sliders; buttons have the weak fill.
    v.widgets.inactive.bg_fill = Color32::from_rgb(0xdd, 0xda, 0xd1);
    v.slider_trailing_fill = true;
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, v.clone());
    }
    ctx.all_styles_mut(|s| {
        for (style, size) in [(Body, 12.5), (Button, 12.5), (Heading, 15.0), (Small, 11.0)] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.spacing.button_padding = vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.item_spacing = vec2(6.0, 6.0);
    });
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
    pub const MAIN: Self = Self {
        font: Face::Medium,
        size: 12.0,
        ink: Color32::WHITE,
        fill: PRIMARY,
        line: PRIMARY,
        radius: 6,
        pad: vec2(10.0, 0.0),
        high: 26.0,
    };
    pub const PLAIN: Self = Self {
        size: 11.5,
        ink: TEXT,
        fill: Color32::WHITE,
        line: STRONG_LINE,
        pad: vec2(9.0, 0.0),
        ..Self::MAIN
    };
    /// In the bar at the top.
    pub const CHROME: Self =
        Self { size: 11.5, ink: INK2, fill: CLEAR, line: LINE, pad: vec2(8.0, 0.0), ..Self::MAIN };
    /// One of several tools or kinds in a row.
    pub const OPTION: Self = Self {
        size: 11.5,
        ink: INK2,
        fill: CLEAR,
        line: CLEAR,
        high: 22.0,
        pad: vec2(9.0, 0.0),
        ..Self::MAIN
    };
    pub const OPTION_ON: Self = Self { ink: PRIMARY_INK, fill: TINT, line: TINT_LINE, ..Self::OPTION };
    /// A small thing to do, beside a heading.
    pub const LINK: Self = Self {
        size: 10.5,
        ink: PRIMARY_INK,
        fill: TINT,
        line: CLEAR,
        radius: 5,
        pad: vec2(6.0, 0.0),
        high: 17.0,
        ..Self::MAIN
    };
    /// Round at the ends.
    pub const CHIP: Self = Self {
        font: Face::Regular,
        size: 11.0,
        ink: INK2,
        fill: PANEL,
        line: LINE,
        radius: 99,
        pad: vec2(9.0, 0.0),
        high: 20.0,
    };
    /// In the bar below a spectrum.
    pub const ACTION: Self = Self {
        size: 11.5,
        ink: TEXT,
        fill: CLEAR,
        line: CLEAR,
        radius: 99,
        pad: vec2(9.0, 0.0),
        high: 25.0,
        ..Self::MAIN
    };
    pub const ACTION_ON: Self = Self { ink: PRIMARY_INK, fill: TINT, line: TINT_LINE, ..Self::ACTION };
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
    let key =
        (!x.key.is_empty()).then(|| lay(x.key, Face::Mono.size(10.0), if x.framed { INK2 } else { GRAY }));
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
        let fill = match (r.hovered() || pressed, look.fill) {
            (false, f) => f,
            (true, PRIMARY) => PRIMARY_INK,
            (true, TINT) => TINT_LINE.gamma_multiply(0.45),
            (true, _) => LIGHT,
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let radius = CornerRadius::same(look.radius.min((rect.height() / 2.0) as u8));
        p.rect(rect, radius, fill, Stroke::new(1.0, look.line), egui::StrokeKind::Inside);
        if r.has_focus() {
            p.rect_stroke(rect.expand(1.5), radius, Stroke::new(1.5, SELECTION), egui::StrokeKind::Outside);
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
                p.rect(cap, 4.0, Color32::WHITE, Stroke::new(1.0, STRONG_LINE), egui::StrokeKind::Inside);
            }
            let at = egui::pos2(left + (w - k.size().x) / 2.0, middle - k.size().y / 2.0);
            p.galley(at, k, INK2);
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
    let fill = if on || r.hovered() { LIGHT } else { CLEAR };
    ui.painter().rect_filled(rect, 6.0, fill);
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.5, SELECTION), egui::StrokeKind::Inside);
    }
    let side = (size.y * 0.58).min(15.0);
    icon.paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), vec2(side, side)),
        if on { TEXT } else { INK2 },
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One of several in a row that belong together. Gives the one that was clicked.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, now: T, all: &[(T, &str)], mono: bool) -> Option<T> {
    let mut picked = None;
    let room = ui.available_width();
    let frame =
        egui::Frame::new().fill(SEGMENTED).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(3.0);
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
                    Color32::WHITE
                } else if r.hovered() {
                    LIGHT
                } else {
                    CLEAR
                };
                ui.painter().rect_filled(rect, 6.0, fill);
                if r.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        6.0,
                        Stroke::new(1.5, SELECTION),
                        egui::StrokeKind::Inside,
                    );
                }
                let font = match (mono, on) {
                    (true, _) => Face::MonoBold.size(10.0),
                    (_, true) => Face::Semibold.size(11.5),
                    _ => Face::Medium.size(11.5),
                };
                let ink = if on { TEXT } else { INK2 };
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
        ui.label(Face::Regular.text(name, 11.5, GRAY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = Face::Mono.text(value, 11.5, TEXT);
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
    pill(ui, text, font, ink, Color32::WHITE, line, 99)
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
        (true, false) => (PRIMARY, PRIMARY),
        (true, true) => (PRIMARY_INK, PRIMARY_INK),
        (false, true) => (LIGHT, GRAY),
        (false, false) => (Color32::WHITE, GRAY),
    };
    ui.painter().rect(box_, 2.5, fill, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    if r.has_focus() {
        ui.painter().rect_stroke(
            box_.expand(1.5),
            3.5,
            Stroke::new(1.5, SELECTION),
            egui::StrokeKind::Outside,
        );
    }
    if *on {
        let c = box_.center();
        let line = vec![c + vec2(-3.4, 0.2), c + vec2(-1.0, 2.7), c + vec2(3.5, -2.6)];
        ui.painter().add(egui::Shape::line(line, Stroke::new(1.8, Color32::WHITE)));
    }
    ui.painter().galley(egui::pos2(rect.left() + 21.0, rect.center().y - words.size().y / 2.0), words, TEXT);
    r
}

/// A button that stays down while what it stands for is on.
pub fn toggle(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    button_with(ui, text, if on { Look::OPTION_ON } else { Look::OPTION }, Extra { on, ..Extra::default() })
}

/// The one thing to do next.
pub fn main_button(ui: &mut Ui, text: &str) -> egui::Response {
    button(ui, text, Look::MAIN)
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(GRAY)
}

/// A thin line between parts of a panel.
pub fn rule(ui: &mut Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
    ui.add_space(6.0);
}

/// Heading of a part of a panel, in small capitals. It is read out as it is written here.
pub fn title(ui: &mut Ui, text: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), Face::Semibold.size(10.5), GRAY);
    let (rect, r) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, GRAY);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    r
}

/// Heading of something smaller inside such a part.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(Face::Semibold.text(text, 10.5, GRAY));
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
