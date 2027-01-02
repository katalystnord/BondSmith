//! The first page: what one can do here, and examples to start from.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::app::{BondSmith, Mode};
use crate::icons::{self, Icon};
use crate::shell::{Do, not_yet};
use crate::theme::{self, Extra, Face, Look, button, button_with};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

struct Card {
    icon: Icon,
    /// Of the icon, and the tint behind it.
    /// Of the icon and behind it, in light.
    colors: (u32, u32),
    title: &'static str,
    text: &'static str,
    /// What a click on the card does, and the key for it. `None`: not in this version.
    go: Option<Do>,
    key: &'static str,
    chips: &'static [(&'static str, Option<Do>)],
}

const CARDS: [Card; 6] = [
    Card {
        icon: icons::CARD_DRAW,
        colors: (0x00a3_172a, 0x00f4_e2e1),
        title: "Draw & Reaction Schemes",
        text: "Hover-key organic CAD, arrows, brackets and stamps, ACS/RSC/Nature styles, and lossless `.cdx` / `.mol` / `.sdf`.",
        go: Some(Do::Draw),
        key: "1",
        chips: &[
            ("Open Canvas", Some(Do::Draw)),
            ("Name / SMILES Insert", Some(Do::Insert)),
            ("Open .cdx/.mol", Some(Do::Open)),
        ],
    },
    Card {
        icon: icons::CARD_SPECTRA,
        colors: (0x0025_63eb, 0x00e1_e8f6),
        title: "NMR & LC-MS Spectroscopy",
        text: "1D & 2D NMR (Bruker, Varian, JEOL, `.jdx`), also non-uniformly sampled, qNMR, Fulmer impurities, plus `.mzML` with ion traces and isotope check.",
        go: Some(Do::Spectra),
        key: "2",
        chips: &[
            ("Open Spectrum", Some(Do::OpenFolder)),
            ("Series & Kinetics...", Some(Do::Series)),
            ("Batch Folder", Some(Do::Batch)),
            ("Open .mzML", Some(Do::Open)),
        ],
    },
    Card {
        icon: icons::CARD_LOOKUP,
        colors: (0x000d_9488, 0x00df_eeea),
        title: "Open Lookup (Precedents & Patents)",
        text: "Search proven flask & HTE reaction conditions, patent novelty, and BMRB reference `\u{b9}H`/`\u{b9}\u{b3}C` NMR.",
        go: Some(Do::Lookup),
        key: "4",
        chips: &[("Find Conditions", Some(Do::Lookup)), ("Novelty & Ref NMR", Some(Do::Known))],
    },
    Card {
        icon: icons::CARD_ASSIGN,
        colors: (0x0093_33ea, 0x00ee_e2f6),
        title: "Assign & Elucidation (CASE)",
        text: "Split structure-to-spectrum assignment, 1-click Hungarian peak matching, and shift prediction.",
        go: Some(Do::Assign),
        key: "3",
        chips: &[("Assign View", Some(Do::Assign)), ("Rank Isomers (CASE)", Some(Do::Case))],
    },
    Card {
        icon: icons::CARD_REPORT,
        colors: (0x00d9_7706, 0x00f7_e9d9),
        title: "Supporting Info & Reviewer #2",
        text: "Compile publication-ready SI PDFs, experimental `.docx` text, and NMReData with automated pre-flight checks.",
        go: Some(Do::Supporting),
        key: "",
        chips: &[("Build Supporting Info", Some(Do::Supporting))],
    },
    Card {
        icon: icons::CARD_AI,
        colors: (0x0016_a34a, 0x00e0_efe3),
        title: "AI Chemistry Copilot",
        text: "Ask about structures and spectra with a Claude, ChatGPT or Gemini account, or offline with Ollama.",
        go: Some(Do::Copilot),
        key: "5",
        chips: &[("Open AI Copilot", Some(Do::Copilot))],
    },
];

struct Example {
    id: &'static str,
    tag: &'static str,
    meta: &'static str,
    title: &'static str,
    text: &'static str,
    go: &'static str,
}

const EXAMPLES: [Example; 4] = [
    Example {
        id: "suzuki_scheme",
        tag: "Draw + Scheme",
        meta: "Pd(PPh\u{2083})\u{2084} cross-coupling",
        title: "Suzuki Cross-Coupling Scheme",
        text: "4-Bromoanisole and phenylboronic acid to 4-methoxybiphenyl, with the conditions at the arrow.",
        go: "Open Suzuki Scheme",
    },
    Example {
        id: "paclitaxel_plate",
        tag: "Draw",
        meta: "C\u{2084}\u{2087}H\u{2085}\u{2081}NO\u{2081}\u{2084} \u{b7} 11 Stereocenters",
        title: "Paclitaxel ACS 14.4 pt Publication Plate",
        text: "Complex polycyclic taxane with 11 stereocenters and zero label collisions, in the geometry of the ACS journals.",
        go: "Open Paclitaxel Plate",
    },
    Example {
        id: "phenylacetaldehyde_nmr",
        tag: "Spectra + Live Auto-Assign",
        meta: "BMRB bmse000427",
        title: "Phenylacetaldehyde \u{b9}H Experimental NMR",
        text: "The \u{b9}H spectrum with its structure and multiplets, ready for shift prediction and 1-click Hungarian Auto-Assign.",
        go: "Open Experimental NMR Study",
    },
    Example {
        id: "ibuprofen_stereo",
        tag: "Draw + Structure Check",
        meta: "C\u{2081}\u{2083}H\u{2081}\u{2088}O\u{2082} \u{b7} Chiral (S)-Isomer",
        title: "(S)-Ibuprofen Stereocenter & Live Structure Check",
        text: "Chiral active pharmaceutical ingredient, ready for wedge inspection and exact masses.",
        go: "Open (S)-Ibuprofen",
    },
];

/// Text in which parts between backquotes are set as code.
fn prose(text: &str, size: f32, color: Color32, width: f32, line: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    for (i, part) in text.split('`').enumerate() {
        let font = if i % 2 == 0 { Face::Regular.size(size) } else { Face::Mono.size(size - 1.0) };
        job.append(
            part,
            0.0,
            TextFormat {
                font_id: font,
                color,
                line_height: Some(line),
                valign: Align::Center,
                ..Default::default()
            },
        );
    }
    job
}

fn room_in(ui: &mut Ui, rect: Rect) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)))
}

impl BondSmith {
    /// The list at the left of Home.
    pub(crate) fn home_nav(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let (logo, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            icons::LOGO.paint(ui.painter(), logo, theme::primary());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(Face::Bold.text("BondSmith", 14.0, theme::text()));
                ui.label(Face::Mono.text(format!("v{}", env!("CARGO_PKG_VERSION")), 10.0, theme::gray()));
            });
        });
        ui.add_space(8.0);
        line(ui);
        ui.add_space(5.0);
        if nav(ui, icons::HOME, "Task Hub", "", !self.gallery, false).clicked() {
            self.gallery = false;
        }
        if nav(ui, icons::GRID, "Lab Examples", "", self.gallery, false).clicked() {
            self.gallery = true;
        }
        let resume = if self.something() {
            let label = self.compounds.iter().find(|c| c.active).map_or("", |c| c.label.as_str());
            format!("Resume \u{b7} {label}")
        } else {
            "Blank Canvas".into()
        };
        if nav(ui, icons::PLAY, &resume, "", false, self.dirty()).clicked() {
            let to = if self.current.is_some() && !self.has_structure() {
                Mode::Spectra
            } else {
                self.before_home
            };
            self.go(to);
        }
        ui.add_space(6.0);
        line(ui);
        ui.add_space(6.0);
        if nav(ui, icons::SEARCH, "Open Lookup", "", false, false).clicked() {
            self.run_command(Do::Lookup, &ui.ctx().clone());
        }
        if nav(ui, icons::SPARK, "AI Copilot", "", false, false).clicked() {
            self.run_command(Do::Copilot, &ui.ctx().clone());
        }
        if nav(ui, icons::BOOK, "Guide Book", "", false, false).clicked() {
            self.run_command(Do::Guide, &ui.ctx().clone());
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.label(Face::Regular.text("Jump back anytime", 11.0, theme::gray()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::pill(
                        ui,
                        Do::Home.keys(),
                        Face::Mono.size(10.0),
                        theme::gray(),
                        theme::raised(),
                        theme::line(),
                        4,
                    );
                });
            });
            let text = Face::Regular.text("Show Home on startup", 11.0, theme::ink2());
            theme::check(ui, &mut self.start_at_home, text);
            ui.add_space(4.0);
            line(ui);
        });
    }

    /// The page itself.
    pub(crate) fn home(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let wide = (ui.available_width() - 56.0).clamp(300.0, 1040.0);
            let left = (ui.available_width() - wide) / 2.0;
            ui.horizontal_top(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(wide);
                    ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
                    ui.add_space(12.0);
                    self.hero(ui);
                    ui.add_space(4.0);
                    if !self.gallery {
                        section(ui, "Choose a Workspace", |ui| {
                            ui.label(Face::Regular.text(
                                "Click any card to jump straight in",
                                11.5,
                                theme::gray(),
                            ));
                        });
                        self.cards(ui);
                        ui.add_space(4.0);
                    }
                    let gallery = self.gallery;
                    let title =
                        if gallery { "Curated Lab Examples" } else { "Or Jump Into a Real Lab Example" };
                    section(ui, title, |ui| {
                        if !gallery
                            && button(
                                ui,
                                "All Examples \u{2192}",
                                Look { size: 11.5, fill: Color32::TRANSPARENT, ..Look::link() },
                            )
                            .clicked()
                        {
                            self.gallery = true;
                        }
                    });
                    self.examples(ui);
                    ui.add_space(24.0);
                });
            });
        });
    }

    fn hero(&mut self, ui: &mut Ui) {
        let wide = ui.available_width();
        let art = wide > 760.0;
        let (rect, _) = ui.allocate_exact_size(vec2(wide, 212.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect(rect, 12.0, theme::panel(), Stroke::new(1.0, theme::line()), StrokeKind::Inside);
        // Crop marks in the corners.
        let inner = rect.shrink(9.0);
        for (x, dx) in [(inner.left(), 10.0), (inner.right(), -10.0)] {
            for (y, dy) in [(inner.top(), 10.0), (inner.bottom(), -10.0)] {
                let stroke = Stroke::new(1.0, theme::tint_line());
                p.line_segment([pos2(x, y), pos2(x + dx, y)], stroke);
                p.line_segment([pos2(x, y), pos2(x, y + dy)], stroke);
            }
        }
        if art {
            let at =
                Rect::from_min_size(pos2(rect.right() - 234.0, rect.center().y - 82.0), vec2(210.0, 150.0));
            icons::hero(&p, at, rgb(0xc9, 0xc9, 0xc7), rgb(0xd8, 0x5e, 0x6b));
        }
        let text_wide = if art { wide - 290.0 } else { wide - 48.0 };
        let mut ui = room_in(ui, Rect::from_min_size(rect.min + vec2(24.0, 22.0), vec2(text_wide, 180.0)));
        let ui = &mut ui;
        ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
        ui.horizontal(|ui| {
            let text = "MIT Open Source \u{b7} 100% Offline";
            theme::pill(
                ui,
                text,
                Face::Semibold.size(10.5),
                theme::primary_ink(),
                theme::tint(),
                theme::tint_line(),
                99,
            );
            let engine = if self.engine.properties.rdkit_ready { "RDKit Ready" } else { "Pure-Rust Engine" };
            theme::badge(ui, engine, Face::Semibold.size(10.5), theme::ink2(), theme::line());
            theme::badge(ui, "Pure-Rust Window", Face::Semibold.size(10.5), theme::ink2(), theme::line());
        });
        ui.label(Face::Bold.text("What are you working on today?", 22.0, theme::text()));
        let text = "Choose a studio module below to start drawing, processing raw NMR & LC-MS data, or assigning signals to atoms.";
        ui.label(prose(text, 13.0, theme::ink2(), text_wide.min(660.0), 19.5));
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let look = Look { size: 12.0, high: 27.0, pad: vec2(13.0, 0.0), ..Look::chrome() };
            let ctx = ui.ctx().clone();
            if button(ui, "New Structure Canvas", Look { high: 27.0, pad: vec2(13.0, 0.0), ..Look::main() })
                .clicked()
            {
                if self.has_structure() {
                    self.new_compound();
                }
                self.go(Mode::Draw);
            }
            for (name, what) in [("Open File / Study...", Do::Open), ("Import NMR Folder...", Do::OpenFolder)]
            {
                if button(ui, name, look).clicked() {
                    self.run_command(what, &ctx);
                }
            }
            if button(ui, "Load Sample Study", look)
                .on_hover_text("Phenylacetaldehyde: structure and \u{b9}H spectrum")
                .clicked()
            {
                self.open_example("phenylacetaldehyde_nmr");
            }
        });
        let tip = "Tip: Drop any `.chemz`, `.cdx`, `.mol`, `.sdf`, `.jdx`, `.mzML`, or Bruker folder anywhere on this window to open directly.";
        ui.label(prose(tip, 11.0, theme::gray(), text_wide, 15.0));
    }

    fn cards(&mut self, ui: &mut Ui) {
        const HIGH: f32 = 214.0;
        for (rect, card) in grid(ui, &CARDS, 300.0, 3, 12.0, HIGH) {
            let on = card.go.is_some();
            let r =
                ui.interact(rect, ui.id().with(card.title), if on { Sense::click() } else { Sense::hover() });
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, card.title));
            let edge = if on && r.hovered() { theme::tint_line() } else { theme::line() };
            ui.painter().rect(rect, 10.0, theme::panel(), Stroke::new(1.0, edge), StrokeKind::Inside);
            let mut inside = room_in(ui, rect.shrink2(vec2(16.0, 15.0)));
            let ui = &mut inside;
            ui.spacing_mut().item_spacing = vec2(5.0, 8.0);
            let wide = ui.available_width();
            ui.horizontal(|ui| {
                let (tile, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                ui.painter().rect_filled(tile, 8.0, theme::soft(card.colors.1));
                card.icon.paint(ui.painter(), tile.shrink(7.0), theme::vivid(card.colors.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = if on { theme::keys(card.key, false) } else { "Not in this version".into() };
                    theme::pill(
                        ui,
                        text,
                        Face::Mono.size(10.0),
                        theme::gray(),
                        theme::raised(),
                        theme::line(),
                        4,
                    );
                });
            });
            ui.add(egui::Label::new(Face::Bold.text(card.title, 14.0, theme::text())).selectable(false));
            ui.allocate_ui(vec2(wide, 54.0), |ui| {
                ui.set_min_height(54.0);
                ui.add(egui::Label::new(prose(card.text, 12.0, theme::ink2(), wide, 17.8)).selectable(false));
            });
            // At the lower edge, as in the cards beside it.
            let low = Rect::from_min_max(
                pos2(
                    rect.left() + 16.0,
                    rect.bottom() - 15.0 - if card.chips.len() > 2 { 53.0 } else { 24.0 },
                ),
                rect.max - vec2(6.0, 15.0),
            );
            let mut low = ui.new_child(
                UiBuilder::new().max_rect(low).layout(Layout::left_to_right(Align::Min).with_main_wrap(true)),
            );
            {
                let ui = &mut low;
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for (i, (name, what)) in card.chips.iter().enumerate() {
                    let look = Look { size: 11.0, high: 24.0, line: theme::line(), ..Look::plain() };
                    let main = Look {
                        font: Face::Semibold,
                        fill: theme::tint(),
                        line: theme::tint_line(),
                        ink: theme::primary_ink(),
                        ..look
                    };
                    let look = if i == 0 { main } else { look };
                    match what {
                        Some(what) => {
                            if button(ui, name, look).clicked() {
                                self.run_command(*what, &ui.ctx().clone());
                            }
                        }
                        None => not_yet(ui, name, look),
                    }
                }
            }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                && let Some(what) = card.go
            {
                self.run_command(what, &ui.ctx().clone());
            }
        }
    }

    fn examples(&mut self, ui: &mut Ui) {
        for (rect, e) in grid(ui, &EXAMPLES, 380.0, 2, 10.0, 130.0) {
            let r = ui.interact(rect, ui.id().with(e.id), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, e.go));
            let edge = if r.hovered() { theme::tint_line() } else { theme::line() };
            ui.painter().rect(rect, 9.0, theme::panel(), Stroke::new(1.0, edge), StrokeKind::Inside);
            let mut inside = room_in(ui, rect.shrink2(vec2(15.0, 13.0)));
            let ui = &mut inside;
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let wide = ui.available_width();
            ui.horizontal(|ui| {
                theme::badge(ui, e.tag, Face::Semibold.size(10.0), theme::ink2(), theme::line());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(Face::Mono.text(e.meta, 10.5, theme::gray()));
                });
            });
            ui.add(
                egui::Label::new(Face::Bold.text(e.title, 12.5, theme::text())).selectable(false).truncate(),
            );
            ui.add(egui::Label::new(prose(e.text, 11.5, theme::ink2(), wide, 16.5)).selectable(false));
            ui.add(
                egui::Label::new(Face::Semibold.text(
                    format!("{} \u{2192}", e.go),
                    11.5,
                    theme::primary_ink(),
                ))
                .selectable(false),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_example(e.id);
            }
        }
    }
}

/// Places for these, side by side, as many as fit but not more than `most`.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn grid<'a, T>(
    ui: &mut Ui,
    all: &'a [T],
    least: f32,
    most: usize,
    gap: f32,
    high: f32,
) -> Vec<(Rect, &'a T)> {
    let wide = ui.available_width();
    let across = (((wide + gap) / (least + gap)) as usize).clamp(1, most);
    let each = (wide - gap * (across - 1) as f32) / across as f32;
    let rows = all.len().div_ceil(across);
    let (rect, _) = ui.allocate_exact_size(vec2(wide, rows as f32 * (high + gap) - gap), Sense::hover());
    let place = |i: usize| -> Pos2 {
        rect.min + vec2((i % across) as f32 * (each + gap), (i / across) as f32 * (high + gap))
    };
    all.iter().enumerate().map(|(i, t)| (Rect::from_min_size(place(i), vec2(each, high)), t)).collect()
}

fn section(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(Face::Bold.text(title, 14.0, theme::text()));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
}

fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::line());
}

/// One line of the list at the left.
fn nav(ui: &mut Ui, icon: Icon, text: &str, key: &str, on: bool, dot: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, text));
    let (fill, ink, font) = match (on, r.hovered()) {
        (true, _) => (theme::soft(0x00f5_e3e2), theme::primary_ink(), Face::Semibold),
        (_, true) => (theme::light(), theme::text(), Face::Medium),
        _ => (Color32::TRANSPARENT, theme::ink2(), Face::Medium),
    };
    let p = ui.painter().with_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
    p.rect_filled(rect, 7.0, fill);
    if r.has_focus() {
        p.rect_stroke(rect, 7.0, Stroke::new(1.5, theme::selection()), StrokeKind::Inside);
    }
    icon.paint(&p, Rect::from_center_size(rect.left_center() + vec2(17.5, 0.0), vec2(15.0, 15.0)), ink);
    let cut = p.with_clip_rect(rect.with_max_x(rect.right() - 20.0));
    cut.text(rect.left_center() + vec2(34.0, 0.0), egui::Align2::LEFT_CENTER, text, font.size(12.5), ink);
    if !key.is_empty() {
        p.text(
            rect.right_center() - vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            key,
            Face::Mono.size(10.0),
            theme::gray(),
        );
    }
    if dot {
        p.circle_filled(rect.right_center() - vec2(13.0, 0.0), 3.0, theme::primary());
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The card in an empty workspace for spectra.
pub(crate) fn no_spectrum(app: &mut BondSmith, ui: &mut Ui) {
    let all = ui.available_rect_before_wrap();
    let rect = Rect::from_center_size(all.center(), vec2(560.0_f32.min(all.width() - 20.0), 188.0));
    ui.painter().rect(
        rect,
        12.0,
        theme::raised(),
        Stroke::new(1.0, theme::strong_line()),
        StrokeKind::Inside,
    );
    let mut inside = room_in(ui, rect.shrink(17.0));
    let ui = &mut inside;
    ui.spacing_mut().item_spacing = vec2(8.0, 9.0);
    let wide = ui.available_width();
    ui.label(Face::Bold.text("Import 1D or 2D NMR Spectra", 12.0, theme::text()));
    let text = "Auto-detects 1D & 2D experiments from any Bruker folder, multi-experiment sample folder, ZIP archive, JCAMP-DX (`.jdx`/`.dx`), Varian (`.fid`), JEOL (`.jdf`), or CSV/TSV file. LC-MS runs come from `.mzML`.";
    ui.label(prose(text, 12.0, theme::ink2(), wide, 17.4));
    let f = egui::Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::line()))
        .corner_radius(7)
        .inner_margin(8.0);
    f.show(ui, |ui| {
        ui.set_width(wide - 18.0);
        ui.label(Face::Regular.text(
            "Tip: Drop folders or files anywhere on this window.",
            11.0,
            theme::ink2(),
        ));
    });
    ui.horizontal(|ui| {
        let ctx = ui.ctx().clone();
        if button(ui, "Open NMR Folder...", Look::main()).clicked() {
            app.run_command(Do::OpenFolder, &ctx);
        }
        if button(ui, "Open NMR ZIP / File...", Look::plain()).clicked() {
            app.run_command(Do::Open, &ctx);
        }
        if button_with(ui, "Load Sample Study", Look::plain(), Extra::default()).clicked() {
            app.open_example("phenylacetaldehyde_nmr");
        }
    });
}
