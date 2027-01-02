//! What is around the workspaces: menus, the bars at the top and bottom, the compounds at the left,
//! and the commands that all of them share. Places and names are those of BondSmith's desktop program.

use std::collections::BTreeMap;

use egui::{Align, Color32, Context, Key, Layout, Modifiers, Sense, Stroke, Ui, vec2};

use crate::app::{BondSmith, Leaving, Mode, Tool, spectrum_name};
use crate::icons;
use crate::panels::Tab;
use crate::scale::nucleus;
use crate::theme::{self, Extra, Face, Look, button, button_with, icon_button, keys};

pub const NOT_YET: &str = "Not in this version yet. It is in BondSmith's desktop program.";
pub const GUIDE: &str = "https://jameshyojaelee.github.io/BondSmith/guide/";

const SAMPLES: [(&str, &str); 5] = [
    ("Aspirin", "CC(=O)Oc1ccccc1C(=O)O"),
    ("Ibuprofen", "CC(C)Cc1ccc(cc1)C(C)C(=O)O"),
    ("Caffeine", "Cn1cnc2c1c(=O)n(C)c(=O)n2C"),
    ("Paracetamol", "CC(=O)Nc1ccc(O)cc1"),
    ("Naphthalene", "c1ccc2ccccc2c1"),
];

/// Journal styles: the name on the button, and the id in the engine.
pub const STYLES: [(&str, &str); 5] = [
    ("ACS", "acs_journal_14_4pt"),
    ("RSC", "rsc_journal_12_2pt"),
    ("Wiley", "wiley_angewandte"),
    ("Nature", "nature_research"),
    ("Slide", "slide_16_9_hd"),
];

/// Something that can be done from a menu, with a key, or from the list of commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Open,
    OpenFolder,
    NewStudy,
    NewCompound,
    Save,
    SaveAs,
    ExportFigure,
    ExportStructure,
    Supporting,
    Quit,
    Undo,
    Redo,
    Home,
    Draw,
    Spectra,
    Assign,
    Insert,
    Examples,
    Commands,
    Tree,
    Inspector,
    Whole,
    Back,
    AutoPhase,
    LockRef,
    AutoPick,
    Report,
    CleanUp,
    Solid,
    Series,
    Batch,
    Case,
    Amounts,
    Adducts,
    Lookup,
    Known,
    Copilot,
    CopilotBeside,
    Guide,
}

impl Do {
    pub const ALL: [Self; 39] = [
        Self::Open,
        Self::OpenFolder,
        Self::NewStudy,
        Self::NewCompound,
        Self::Save,
        Self::SaveAs,
        Self::ExportFigure,
        Self::ExportStructure,
        Self::Supporting,
        Self::Quit,
        Self::Undo,
        Self::Redo,
        Self::Home,
        Self::Draw,
        Self::Spectra,
        Self::Assign,
        Self::Insert,
        Self::Examples,
        Self::Commands,
        Self::Tree,
        Self::Inspector,
        Self::Whole,
        Self::Back,
        Self::AutoPhase,
        Self::LockRef,
        Self::AutoPick,
        Self::Report,
        Self::CleanUp,
        Self::Solid,
        Self::Series,
        Self::Batch,
        Self::Case,
        Self::Amounts,
        Self::Adducts,
        Self::Lookup,
        Self::Known,
        Self::Copilot,
        Self::CopilotBeside,
        Self::Guide,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "Open File / Study...",
            Self::OpenFolder => "Open NMR Folder...",
            Self::NewStudy => "New Study",
            Self::NewCompound => "New Compound",
            Self::Save => "Save Study",
            Self::SaveAs => "Save Study As...",
            Self::ExportFigure => "Export Spectrum...",
            Self::ExportStructure => "Export Structure...",
            Self::Supporting => "Supporting Information...",
            Self::Quit => "Quit",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Home => "Home",
            Self::Draw => "Draw",
            Self::Spectra => "Spectra",
            Self::Assign => "Assign",
            Self::Insert => "Insert by Name or SMILES...",
            Self::Examples => "Lab Examples",
            Self::Commands => "All Commands...",
            Self::Tree => "Compounds Panel",
            Self::Inspector => "Inspector Panel",
            Self::Whole => "Full Spectrum",
            Self::Back => "Previous View",
            Self::AutoPhase => "Auto-Phase",
            Self::LockRef => "Lock Solvent Reference",
            Self::AutoPick => "Auto-Pick Multiplets",
            Self::Report => "Experimental Text",
            Self::CleanUp => "Clean Up Structure",
            Self::Solid => "3D View...",
            Self::Series => "Series & Kinetics...",
            Self::Batch => "Batch NMR...",
            Self::Case => "Compare Structures (CASE)...",
            Self::Amounts => "Amounts (Stoichiometry)...",
            Self::Adducts => "Covalent Adducts...",
            Self::Lookup => "Find Conditions (Open Lookup)...",
            Self::Known => "Is It Known? (Open Lookup)...",
            Self::Copilot => "AI Copilot",
            Self::CopilotBeside => "AI Assistant Panel",
            Self::Guide => "Guide Book",
        }
    }

    /// The key for it, with the command key and perhaps shift.
    fn combined(self) -> Option<(Key, &'static str, bool)> {
        Some(match self {
            Self::Open => (Key::O, "O", false),
            Self::OpenFolder => (Key::O, "O", true),
            Self::NewCompound => (Key::N, "N", false),
            Self::Insert => (Key::N, "N", true),
            Self::Save => (Key::S, "S", false),
            Self::SaveAs => (Key::S, "S", true),
            Self::Undo => (Key::Z, "Z", false),
            Self::Redo => (Key::Z, "Z", true),
            Self::Home => (Key::H, "H", true),
            Self::Draw => (Key::Num1, "1", false),
            Self::Spectra => (Key::Num2, "2", false),
            Self::Assign => (Key::Num3, "3", false),
            Self::Copilot => (Key::Num5, "5", false),
            Self::CopilotBeside => (Key::I, "I", true),
            Self::Commands => (Key::K, "K", false),
            Self::Tree => (Key::B, "B", true),
            Self::Inspector => (Key::Backslash, "\\", false),
            _ => return None,
        })
    }

    /// The key for it in a 1D spectrum, and whether with shift.
    fn plain(self) -> Option<(Key, &'static str, bool)> {
        Some(match self {
            Self::AutoPhase => (Key::P, "\u{21e7}P", true),
            Self::LockRef => (Key::L, "L", false),
            Self::AutoPick => (Key::M, "M", false),
            Self::Whole => (Key::F, "F", false),
            Self::Report => (Key::E, "\u{21e7}E", true),
            _ => return None,
        })
    }

    #[must_use]
    pub fn keys(self) -> String {
        match (self.combined(), self.plain()) {
            (Some((_, name, shift)), _) => keys(name, shift),
            (_, Some((_, name, _))) => name.into(),
            _ => String::new(),
        }
    }
}

/// A window in front of the others with one field to type in.
#[derive(Debug)]
pub struct Typing {
    pub text: String,
    pub fresh: bool,
    /// Which line of the list below is chosen.
    pub at: usize,
}

impl Default for Typing {
    fn default() -> Self {
        Self { text: String::new(), fresh: true, at: 0 }
    }
}

impl BondSmith {
    /// Whether this can be done now.
    #[must_use]
    pub fn can(&self, what: Do) -> bool {
        let on_screen = matches!(self.mode, Mode::Spectra | Mode::Assign) && self.current.is_some();
        let one = on_screen && !self.two && !self.lcms && self.one.is_some();
        match what {
            Do::Save | Do::SaveAs | Do::Supporting => self.something(),
            Do::ExportFigure => on_screen && !self.lcms,
            Do::ExportStructure | Do::CleanUp | Do::Solid => self.has_structure(),
            Do::Undo => self.can_undo(),
            Do::Redo => self.can_redo(),
            Do::Back => on_screen && !self.lcms && self.has_earlier(),
            Do::Whole => on_screen,
            Do::AutoPhase => one || on_screen && self.two,
            Do::LockRef | Do::AutoPick | Do::Report => one,
            _ => true,
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn run_command(&mut self, what: Do, ctx: &Context) {
        if !self.can(what) {
            return;
        }
        match what {
            Do::Open => self.ask_open(ctx, false),
            Do::OpenFolder => self.ask_open(ctx, true),
            Do::NewStudy => self.new_study(),
            Do::NewCompound => {
                self.new_compound();
                self.go(Mode::Draw);
            }
            Do::Save => self.save(ctx, false),
            Do::SaveAs => self.save(ctx, true),
            Do::ExportFigure => self.ask_figure(ctx),
            Do::ExportStructure => self.ask_structure(),
            Do::Supporting => self.open_report(),
            Do::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Do::Undo => self.step(true),
            Do::Redo => self.step(false),
            Do::Home => {
                self.gallery = false;
                self.go(Mode::Home);
            }
            Do::Draw => self.go(Mode::Draw),
            Do::Spectra => self.go(Mode::Spectra),
            Do::Assign => self.go(Mode::Assign),
            Do::Insert => self.inserting = Some(Typing::default()),
            Do::Examples => {
                self.gallery = true;
                self.go(Mode::Home);
            }
            Do::Commands => self.palette = Some(Typing::default()),
            Do::Tree => self.show_tree = !self.show_tree,
            Do::Inspector => self.show_inspector = !self.show_inspector,
            Do::Whole if self.lcms => self.whole_run(),
            Do::Whole => {
                self.mark_view();
                self.whole();
            }
            Do::Back => self.back(),
            Do::AutoPhase if self.two => self.phase2(),
            Do::AutoPhase => {
                self.act(bondsmith_engine::EngineCore::run_auto_phase);
            }
            Do::LockRef => self.command_line("sref"),
            Do::AutoPick => self.analyze_all(self.forms.protons()),
            Do::Report => {
                self.go(Mode::Spectra);
                self.show_inspector = true;
                self.scroll_to = Some(Tab::Report);
            }
            Do::CleanUp => {
                if let Some(r) = self.act(|e| e.apply_draw_action("structure.cleanup_2d", None)) {
                    self.message = r.message;
                    self.sketch.look = None;
                }
            }
            Do::Solid => self.open_solid(),
            Do::Series => self.open_series(),
            Do::Batch => self.open_batch(),
            Do::Case => self.open_case(),
            Do::Amounts => self.open_amounts(),
            Do::Adducts => self.open_adducts(),
            Do::Lookup => self.open_lookup(crate::lookup::About::Reaction),
            Do::Known => self.open_lookup(crate::lookup::About::Compound),
            Do::Copilot => self.open_copilot(false),
            Do::CopilotBeside if self.copilot.beside => self.copilot.beside = false,
            Do::CopilotBeside => self.open_copilot(true),
            Do::Guide => ctx.open_url(egui::OpenUrl::new_tab(GUIDE)),
        }
    }

    /// Commands by key. Those with more keys first, since fewer also match.
    pub(crate) fn command_keys(&mut self, ctx: &Context) {
        let mut all: Vec<_> = Do::ALL.iter().filter_map(|d| d.combined().map(|c| (*d, c))).collect();
        all.sort_by_key(|(_, (.., shift))| !shift);
        for (what, (key, _, shift)) in all {
            let m = if shift { Modifiers::COMMAND | Modifiers::SHIFT } else { Modifiers::COMMAND };
            if ctx.input_mut(|i| i.consume_key(m, key)) {
                self.run_command(what, ctx);
                return;
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) {
            self.step(false);
        }
        self.selection_keys(ctx);
        let here = matches!(self.mode, Mode::Spectra | Mode::Assign) && !self.lcms;
        if ctx.egui_wants_keyboard_input() || !here {
            return;
        }
        for what in Do::ALL {
            let Some((key, _, shift)) = what.plain() else { continue };
            let hit = ctx.input_mut(|i| i.modifiers.shift == shift && i.consume_key(i.modifiers, key));
            if hit {
                self.run_command(what, ctx);
            }
        }
    }

    fn items(&mut self, ui: &mut Ui, all: &[Option<Do>]) {
        ui.set_min_width(210.0);
        for item in all {
            let Some(what) = *item else {
                ui.separator();
                continue;
            };
            let b = egui::Button::new(what.name()).shortcut_text(what.keys());
            if ui.add_enabled(self.can(what), b).clicked() {
                self.run_command(what, &ui.ctx().clone());
                ui.close();
            }
        }
    }

    const FILE: [Option<Do>; 13] = [
        Some(Do::NewStudy),
        Some(Do::NewCompound),
        None,
        Some(Do::Open),
        Some(Do::OpenFolder),
        None,
        Some(Do::Save),
        Some(Do::SaveAs),
        None,
        Some(Do::ExportFigure),
        Some(Do::ExportStructure),
        Some(Do::Supporting),
        Some(Do::Quit),
    ];

    pub(crate) fn menus(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.items(ui, &Self::FILE));
            ui.menu_button("Edit", |ui| {
                self.items(
                    ui,
                    &[
                        Some(Do::Undo),
                        Some(Do::Redo),
                        None,
                        Some(Do::Insert),
                        Some(Do::CleanUp),
                        None,
                        Some(Do::Solid),
                        Some(Do::Amounts),
                        Some(Do::Series),
                        Some(Do::Batch),
                        Some(Do::Case),
                        Some(Do::Adducts),
                        None,
                        Some(Do::Lookup),
                        Some(Do::Known),
                    ],
                );
            });
            ui.menu_button("View", |ui| {
                let all = [
                    Some(Do::Home),
                    Some(Do::Draw),
                    Some(Do::Spectra),
                    Some(Do::Assign),
                    Some(Do::Copilot),
                    None,
                    Some(Do::Whole),
                    Some(Do::Back),
                    None,
                    Some(Do::Tree),
                    Some(Do::Inspector),
                    Some(Do::CopilotBeside),
                ];
                self.items(ui, &all);
            });
            ui.menu_button("Help", |ui| {
                self.items(ui, &[Some(Do::Guide), Some(Do::Examples), Some(Do::Commands)]);
            });
        });
    }

    /// The bar at the top: 40 points high, with the workspaces in the middle of its right half.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn title_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let home = self.mode == Mode::Home;
        let roomy = ui.available_width() > 1120.0;
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.horizontal_centered(|ui| {
            let tip = |what: Do| format!("{} ({})", what.name(), what.keys());
            let size = vec2(32.0, 26.0);
            let r = icon_button(ui, icons::SIDEBAR, "Compounds Panel", size, self.show_tree && !home);
            if r.on_hover_text(tip(Do::Tree)).clicked() {
                self.run_command(Do::Tree, &ctx);
            }
            let r = icon_button(ui, icons::HOME, "Home", size, home);
            if r.on_hover_text(tip(Do::Home)).clicked() {
                self.run_command(Do::Home, &ctx);
            }
            let r = button_with(ui, "File", Look::chrome(), Extra { menu: true, ..Extra::default() });
            egui::Popup::menu(&r).show(|ui| self.items(ui, &Self::FILE));
            ui.add_space(3.0);
            if self.dirty() {
                let (dot, r) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.5, theme::primary());
                r.on_hover_text("There are changes that are not saved");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let on = self.show_inspector && !home;
                let r = icon_button(ui, icons::INSPECTOR, "Inspector Panel", size, on);
                if r.on_hover_text(tip(Do::Inspector)).clicked() {
                    self.run_command(Do::Inspector, &ctx);
                }
                let (icon, name) =
                    if theme::is_dark() { (icons::MOON, "Light theme") } else { (icons::SUN, "Dark theme") };
                let r = icon_button(ui, icon, name, size, false);
                if r.on_hover_text(format!("{name}\nWith Alt: as the computer's")).clicked() {
                    self.dark = (!ui.input(|i| i.modifiers.alt)).then(|| !theme::is_dark());
                }
                let r = button(ui, &keys("K", false), Look::chrome());
                if r.on_hover_text(Do::Commands.name()).clicked() {
                    self.run_command(Do::Commands, &ctx);
                }
                let r = button(ui, "?", Look { font: Face::Bold, size: 12.5, ..Look::chrome() });
                if r.on_hover_text(Do::Guide.name()).clicked() {
                    self.run_command(Do::Guide, &ctx);
                }
                let (line, _) = ui.allocate_exact_size(vec2(1.0, 16.0), Sense::hover());
                ui.painter().rect_filled(line, 0.0, theme::strong_line());

                let r = button_with(
                    ui,
                    "Export",
                    Look::chrome(),
                    Extra { icon: Some(icons::EXPORT), menu: true, ..Extra::default() },
                );
                egui::Popup::menu(&r).show(|ui| {
                    self.items(
                        ui,
                        &[
                            Some(Do::ExportFigure),
                            Some(Do::ExportStructure),
                            Some(Do::Supporting),
                            None,
                            Some(Do::Report),
                        ],
                    );
                    ui.separator();
                    self.copy_items(ui);
                });
                let now = self.engine.active_style_id.clone();
                let name = STYLES.iter().find(|s| s.1 == now).map_or("Other", |s| s.0);
                let r = button_with(
                    ui,
                    &format!("Style: {name}"),
                    Look::chrome(),
                    Extra { menu: true, ..Extra::default() },
                );
                let r = r.on_hover_text("How structures are drawn, for which journal");
                egui::Popup::menu(&r).show(|ui| {
                    for (name, id) in STYLES {
                        if ui.add(egui::Button::selectable(now == id, name)).clicked() {
                            if let Some(r) = self.act(|e| e.set_style(id)) {
                                self.message = r.message;
                                self.sketch.look = None;
                            }
                            ui.close();
                        }
                    }
                });
                if roomy {
                    if matches!(self.mode, Mode::Draw | Mode::Assign) {
                        let can = self.can(Do::Solid);
                        let r = ui.add_enabled_ui(can, |ui| button(ui, "3D", Look::chrome())).inner;
                        if r.on_hover_text("The molecule in three dimensions").clicked() {
                            self.run_command(Do::Solid, &ctx);
                        }
                    }
                    if button(ui, "Examples", Look { size: 11.0, ..Look::chrome() }).clicked() {
                        self.run_command(Do::Examples, &ctx);
                    }
                    let r = button(ui, "Insert", Look { size: 11.0, ..Look::chrome() });
                    if r.on_hover_text(tip(Do::Insert)).clicked() {
                        self.run_command(Do::Insert, &ctx);
                    }
                }
                ui.add_space(4.0);
                self.mode_tabs(ui);
                ui.add_space(6.0);
                // What is left is for the name, which gives way first.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = Face::Semibold.text(self.study_name(), 12.0, theme::text());
                    ui.add(egui::Label::new(text).truncate());
                    if let Some(c) = self.compounds.iter().find(|c| c.active) {
                        ui.label(Face::Regular.text("/", 12.5, theme::gray()));
                        ui.add(
                            egui::Label::new(Face::Regular.text(&c.label, 12.0, theme::ink2())).truncate(),
                        );
                    }
                });
            });
        });
    }

    fn mode_tabs(&mut self, ui: &mut Ui) {
        theme::behind(ui, (2.0, 26.0), 8, theme::trough(), theme::line(), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // From right to left, as all of this side.
            for (mode, what) in [
                (Mode::Ai, Do::Copilot),
                (Mode::Assign, Do::Assign),
                (Mode::Spectra, Do::Spectra),
                (Mode::Draw, Do::Draw),
            ] {
                let on = self.mode == mode;
                let (fill, ink) =
                    if on { (theme::raised(), theme::text()) } else { (Color32::TRANSPARENT, theme::ink2()) };
                let look =
                    Look { size: 12.0, ink, fill, line: Color32::TRANSPARENT, high: 20.0, ..Look::chrome() };
                let key = what.keys();
                let name = if mode == Mode::Ai { "AI" } else { what.name() };
                if button_with(ui, name, look, Extra { key: &key, on, ..Extra::default() }).clicked() {
                    self.run_command(what, &ui.ctx().clone());
                }
            }
        });
    }

    /// The line at the bottom: 24 points high.
    pub(crate) fn status_bar(&mut self, ui: &mut Ui, free: bool) {
        ui.horizontal_centered(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, ink, back) = match self.working() {
                    Some((what, _)) => (format!("{what}..."), theme::selection(), theme::soft(0x00e3_eafb)),
                    None => ("idle".to_owned(), theme::primary_ink(), theme::tint()),
                };
                theme::behind(ui, (6.0, 16.0), 8, back, back, |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(Face::MonoBold.text(text, 10.5, ink));
                    let (dot, _) = ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.0, ink);
                });
                if self.mode == Mode::Draw {
                    let (name, tip) = if self.sketch.hover_keys { ("Hover keys: On", "Keys such as N, O or Delete change the atom under the mouse") } else { ("Hover keys: Off", "Keys do nothing to atoms") };
                    let look = Look { font: Face::Regular, size: 11.0, high: 17.0, radius: 4, pad: vec2(6.0, 0.0), ..Look::chrome() };
                    if button(ui, name, look).on_hover_text(tip).clicked() {
                        self.sketch.hover_keys = !self.sketch.hover_keys;
                    }
                    let bad = self.engine.properties.warnings.len();
                    let (text, ink) = match bad {
                        0 => ("\u{2713} Valid".to_owned(), theme::ok()),
                        1 => ("1 warning".to_owned(), theme::warning()),
                        n => (format!("{n} warnings"), theme::warning()),
                    };
                    theme::badge(ui, text, Face::Semibold.size(10.5), ink, ink);
                }
                let ready = free && self.can(Do::AutoPhase);
                ui.add_enabled_ui(ready, |ui| self.command_field(ui));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if !self.message.is_empty() {
                        ui.label(Face::Regular.text(self.message.clone(), 11.0, theme::text()));
                        ui.label(theme::small("\u{b7}"));
                    }
                    let hint = match self.mode {
                        Mode::Home => "Ready",
                        Mode::Draw => self.sketch.pen.hint(),
                        Mode::Ai => "Ask about the structure and spectra on screen. Check what it says before you rely on it.",
                        _ if self.current.is_none() => "Open a spectrum, or drop one on the window",
                        Mode::Assign => "Pick a multiplet, then click the atoms that make it. Click an atom again to take it off.",
                        Mode::Spectra if self.lcms => self.ms.grip.hint(),
                        Mode::Spectra => self.tool.hint(self.two),
                    };
                    ui.add(egui::Label::new(theme::small(hint)).truncate());
                });
            });
        });
    }

    /// Processing commands as in TopSpin, such as `lb 0.3; efp; apk`.
    fn command_field(&mut self, ui: &mut Ui) {
        theme::behind(ui, (6.0, 19.0), 5, theme::panel(), theme::line(), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let field = egui::TextEdit::singleline(&mut self.command)
                .font(Face::Mono.size(10.5))
                .frame(egui::Frame::NONE)
                .desired_width(146.0)
                .hint_text(Face::Mono.text("efp; apk; abs; lb 0.3", 10.5, theme::gray()));
            let r = ui.add(field).on_hover_text("Processing commands, one or several with ; between: efp, apk, abs, lb 0.3, sref, pp, int, zf 2, xfb");
            if std::mem::take(&mut self.to_command) {
                r.request_focus();
            }
            ui.label(Face::MonoBold.text(":", 10.5, theme::primary()));
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let text = std::mem::take(&mut self.command);
                self.command_line(&text);
            }
        });
    }

    // ---- Compounds ----------------------------------------------------------------------------

    /// All open studies with their compounds and spectra.
    pub(crate) fn tree(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal(|ui| {
            theme::title(ui, &format!("Compounds \u{b7} {}", self.compounds.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let look = Look {
                    font: Face::Semibold,
                    size: 11.0,
                    line: theme::tint_line(),
                    radius: 6,
                    high: 20.0,
                    pad: vec2(8.0, 0.0),
                    ..Look::link()
                };
                let r = button_with(ui, "New", look, Extra { icon: Some(icons::PLUS), ..Extra::default() });
                if r.on_hover_text(format!("New Compound ({})", Do::NewCompound.keys())).clicked() {
                    self.run_command(Do::NewCompound, &ui.ctx().clone());
                }
            });
        });
        ui.add_space(4.0);
        egui::Panel::bottom("samples")
            .frame(egui::Frame::NONE)
            .resizable(false)
            .show_separator_line(false)
            .show(ui, |ui| self.samples(ui));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let files = self.files.clone();
            for f in &files {
                self.study_head(ui, f);
                if f.active {
                    for (i, c) in f.compounds.iter().enumerate() {
                        self.compound_card(ui, i, c);
                    }
                }
            }
        });
    }

    fn study_head(&mut self, ui: &mut Ui, f: &bondsmith_engine::backend::StudyFileDto) {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
        let name = f.name.trim_end_matches(".chemz");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Study {name}")));
        let back = if f.active {
            theme::soft(0x00f1_ced1)
        } else if r.hovered() {
            theme::light()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 6.0, back);
        let p = ui.painter().with_clip_rect(rect.with_max_x(rect.right() - 22.0));
        theme::triangle(&p, rect.left_center() + vec2(10.0, 0.0), f.active, theme::gray());
        let text = p.text(
            rect.left_center() + vec2(22.0, 0.0),
            egui::Align2::LEFT_CENTER,
            name,
            Face::Semibold.size(12.0),
            theme::text(),
        );
        if f.dirty {
            p.circle_filled(text.right_center() + vec2(9.0, 0.5), 4.0, theme::text());
        }
        let side = egui::Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), vec2(20.0, 20.0));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(side));
        if icon_button(&mut inner, icons::CLOSE, "Close Study", vec2(20.0, 20.0), false).clicked() {
            if f.dirty {
                self.leaving = Some(Leaving::Study(f.id));
            } else {
                self.close_study(f.id);
            }
        } else if r.clicked() && !f.active {
            self.pick_study(f.id);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn compound_card(&mut self, ui: &mut Ui, i: usize, c: &bondsmith_engine::backend::StudyFileCompoundDto) {
        let info = self.compounds.iter().find(|k| k.id == c.id).cloned();
        let active = info.as_ref().is_some_and(|k| k.active);
        let only = self.compounds.len() < 2;
        let (fill, line) = if active {
            (theme::soft(0x00f7_e8e7), theme::tint_line())
        } else {
            (Color32::TRANSPARENT, Color32::TRANSPARENT)
        };
        let mut go = false;
        let frame =
            egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, line)).corner_radius(7).inner_margin(6.0);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
            ui.horizontal(|ui| {
                let (box_, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let (back, ink) =
                    if active { (theme::primary(), Color32::WHITE) } else { (theme::light(), theme::gray()) };
                ui.painter().rect_filled(box_, 5.0, back);
                ui.painter().text(
                    box_.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    Face::Mono.size(10.0),
                    ink,
                );
                let room = ui.available_width() - 48.0;
                ui.allocate_ui_with_layout(vec2(room, 30.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(room);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if let Some((id, text, fresh)) = self.renaming.as_mut().filter(|r| r.0 == c.id) {
                        let r = ui
                            .add(egui::TextEdit::singleline(text).desired_width(room).margin(vec2(2.0, 1.0)));
                        if std::mem::take(fresh) {
                            r.request_focus();
                        }
                        if r.lost_focus() {
                            let (id, text) = (id.clone(), text.clone());
                            self.renaming = None;
                            if !ui.input(|i| i.key_pressed(Key::Escape)) {
                                self.act(|e| e.rename_compound(&id, &text));
                            }
                        }
                        return;
                    }
                    let text = Face::Medium.text(&c.label, 12.0, theme::text());
                    let r = ui.add(egui::Label::new(text).truncate().selectable(false).sense(Sense::click()));
                    let r = r.on_hover_text("Click to open, double-click to rename");
                    if r.double_clicked() {
                        self.renaming = Some((c.id.clone(), c.label.clone(), true));
                    } else {
                        go |= r.clicked();
                    }
                    let formula = info.as_ref().map_or("", |k| k.formula.as_str());
                    let text = if formula.is_empty() { "empty" } else { formula };
                    ui.label(Face::Mono.text(text, 10.0, theme::gray()));
                });
                if icon_button(ui, icons::DUPLICATE, "Duplicate Compound", vec2(20.0, 20.0), false)
                    .on_hover_text("Duplicate compound")
                    .clicked()
                {
                    self.keep_look();
                    self.current = None;
                    self.act(|e| e.duplicate_compound(&c.id));
                    self.show_any();
                }
                ui.add_enabled_ui(!only, |ui| {
                    let r = icon_button(ui, icons::TRASH, "Remove Compound", vec2(20.0, 20.0), false);
                    let r = r
                        .on_hover_text("Remove compound")
                        .on_disabled_hover_text("A study keeps at least one compound");
                    if r.clicked() {
                        self.keep_look();
                        self.current = None;
                        self.act(|e| e.delete_compound(&c.id));
                        self.show_any();
                    }
                });
            });
            ui.horizontal(|ui| {
                for (name, there) in [
                    ("\u{b9}H", c.spectra.iter().any(|s| s.dimension == "1d" && s.nucleus == "1H")),
                    ("\u{b9}\u{b3}C", c.spectra.iter().any(|s| s.dimension == "1d" && s.nucleus == "13C")),
                    ("MS", c.spectra.iter().any(|s| s.dimension == "lcms")),
                ] {
                    let (ink, line) =
                        if there { (theme::ok(), theme::ok()) } else { (theme::gray(), theme::line()) };
                    let tip = if there { "This compound has it" } else { "This compound has none yet" };
                    theme::pill(ui, name, Face::Mono.size(9.0), ink, theme::raised(), line, 4)
                        .on_hover_text(tip);
                }
            });
            for s in &c.spectra {
                self.spectrum_row(ui, s, active, &c.id);
            }
        });
        if go && !active {
            self.pick_compound(&c.id);
        }
    }

    fn spectrum_row(
        &mut self,
        ui: &mut Ui,
        s: &bondsmith_engine::backend::CompoundSpectrumSummaryDto,
        active: bool,
        compound: &str,
    ) {
        let on = active && self.current.as_ref() == Some(&s.id);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
        let kind = match (&s.experiment, s.dimension.as_str()) {
            (Some(e), "2d") => e.clone(),
            _ => nucleus(&s.nucleus),
        };
        let name = spectrum_name(s);
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, format!("{name} {kind}"))
        });
        let (fill, ink, pale) = match (on, r.hovered()) {
            (true, _) => (theme::primary(), Color32::WHITE, Color32::from_rgb(0xf7, 0xd9, 0xdc)),
            (false, true) => (theme::light(), theme::text(), theme::gray()),
            (false, false) => (theme::raised(), theme::text(), theme::gray()),
        };
        ui.painter().rect(
            rect,
            6.0,
            fill,
            Stroke::new(1.0, if on { theme::primary() } else { theme::line() }),
            egui::StrokeKind::Inside,
        );
        let p = ui.painter().with_clip_rect(rect.with_max_x(rect.right() - 24.0));
        p.text(
            rect.left_top() + vec2(7.0, 3.0),
            egui::Align2::LEFT_TOP,
            format!("{name} \u{b7} {kind}"),
            Face::MonoBold.size(9.5),
            ink,
        );
        let more = [
            s.folder_name.clone(),
            (s.spectrometer_mhz > 0.0).then(|| format!("{:.1} MHz", s.spectrometer_mhz)),
            s.solvent.clone(),
        ];
        let more: Vec<String> = more.into_iter().flatten().collect();
        p.text(
            rect.left_top() + vec2(7.0, 15.0),
            egui::Align2::LEFT_TOP,
            more.join(" \u{b7} "),
            Face::Mono.size(9.0),
            pale,
        );
        let side = egui::Rect::from_center_size(rect.right_center() - vec2(13.0, 0.0), vec2(18.0, 18.0));
        if on {
            ui.painter().rect_filled(side, 5.0, theme::raised());
        }
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(side));
        let x = icon_button(&mut inner, icons::CLOSE, "Remove Spectrum", vec2(18.0, 18.0), false);
        if x.on_hover_text("Remove from the study").clicked() {
            self.remove_from(&s.id, compound);
        } else if r.on_hover_text(more.join("\n")).clicked() && !on {
            if !active {
                self.pick_compound(compound);
            }
            self.select(&s.id);
        }
    }

    fn samples(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        theme::title(ui, "Insert sample as new compound");
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for (name, smiles) in SAMPLES {
                if button(ui, name, Look::chip()).clicked() {
                    self.insert_as_compound(name, smiles);
                }
            }
        });
        ui.add_space(4.0);
        theme::title(ui, "Publication schemes");
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for t in &bondsmith_engine::scheme_templates::TEMPLATES {
                let name = t.label.replace('\u{2013}', "-");
                let source = t.citation.replace('\u{2013}', "-");
                let tip = format!("After {source}\ndoi.org/{}\n{}", t.doi, t.license_note);
                if button(ui, &name, Look::chip()).on_hover_text(tip).clicked() {
                    self.keep_look();
                    self.current = None;
                    if self.act(|e| e.insert_scheme_template(t.id)).is_some() {
                        self.message = format!("Inserted {name}");
                    }
                    self.sketch.fresh();
                    self.show_any();
                    self.go(Mode::Draw);
                }
            }
        });
        ui.add_space(6.0);
        let frame = egui::Frame::new()
            .fill(theme::raised())
            .stroke(Stroke::new(1.0, theme::line()))
            .corner_radius(7)
            .inner_margin(8.0);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(Face::Bold.text(self.study_name(), 11.0, theme::ink2())).truncate());
            let text = format!(
                "{} new \u{b7} {} save \u{b7} {} open \u{b7} double-click to rename",
                Do::NewCompound.keys(),
                Do::Save.keys(),
                Do::Open.keys()
            );
            ui.label(Face::Regular.text(text, 11.0, theme::ink2()));
        });
    }

    // ---- Windows in front ---------------------------------------------------------------------

    /// The list of all commands, and the field for a name or SMILES.
    pub(crate) fn typing_windows(&mut self, ctx: &Context) {
        if let Some(mut t) = self.palette.take() {
            let words = t.text.to_lowercase();
            let fits = |d: &Do| words.split_whitespace().all(|w| d.name().to_lowercase().contains(w));
            let mut found: Vec<Do> = Do::ALL.into_iter().filter(|d| *d != Do::Commands && fits(d)).collect();
            found.sort_by_key(|d| !self.can(*d));
            let mut done = None;
            let open =
                typing(ctx, "palette", "Type what you want to do", &mut t, found.len(), |ui, i, on| {
                    let what = found[i];
                    let b = egui::Button::selectable(on, what.name()).shortcut_text(what.keys());
                    let r = ui.add_enabled(self.can(what), b.min_size(vec2(ui.available_width(), 24.0)));
                    if r.clicked() {
                        done = Some(i);
                    }
                });
            match (done.or(open.1), open.0) {
                (Some(i), _) if i < found.len() => self.run_command(found[i], ctx),
                (_, true) => self.palette = Some(t),
                _ => {}
            }
        }
        if let Some(mut t) = self.inserting.take() {
            let hits = if t.text.trim().len() < 2 {
                Vec::new()
            } else {
                self.engine.search_names(t.text.trim(), Some(8))
            };
            let mut done = None;
            let open = typing(
                ctx,
                "insert",
                "Name, CAS number or SMILES, such as ibuprofen",
                &mut t,
                hits.len(),
                |ui, i, on| {
                    let h = &hits[i];
                    let text = format!("{}   {}", h.name, h.formula.as_deref().unwrap_or(""));
                    if ui
                        .add(egui::Button::selectable(on, text).min_size(vec2(ui.available_width(), 24.0)))
                        .clicked()
                    {
                        done = Some(i);
                    }
                },
            );
            // Enter takes what was typed when nothing like it is known: it can be a SMILES.
            let text = match (done.or(open.1), open.0) {
                (Some(i), _) => {
                    Some(hits.get(i).map_or_else(|| t.text.trim().to_owned(), |h| h.smiles.clone()))
                }
                (None, true) => {
                    self.inserting = Some(t);
                    None
                }
                (None, false) => None,
            };
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                self.go(Mode::Draw);
                self.sketch.typed = text;
                self.insert_typed(false);
            }
        }
    }

    /// Study of one of the engine's examples, beside what is open.
    pub fn open_example(&mut self, id: &'static str) {
        self.keep_look();
        self.work("Opening the example", move |engine| {
            let result = engine.open_in_new_file(|e| e.open_lab_example(id));
            Box::new(move |app| {
                app.current = None;
                match result {
                    Err(e) => app.error = Some(e),
                    Ok(r) => {
                        app.sketch.fresh();
                        app.refresh();
                        app.go(if r.mode == "draw" { Mode::Draw } else { Mode::Spectra });
                        app.show_any();
                        app.message = r.toast_message;
                    }
                }
            })
        });
    }

    fn insert_as_compound(&mut self, name: &str, smiles: &str) {
        self.new_compound();
        let id = self.engine.active_compound_id().to_owned();
        self.act(|e| {
            e.load_smiles(smiles)?;
            e.rename_compound(&id, name)
        });
        self.sketch.fresh();
        self.message = format!("Added {name}");
        if self.mode == Mode::Home {
            self.go(Mode::Draw);
        }
    }

    pub fn new_compound(&mut self) {
        if self.working().is_some() {
            return;
        }
        self.keep_look();
        self.current = None;
        self.act(|e| {
            e.new_compound();
            Ok(())
        });
        self.sketch.fresh();
        self.show_any();
    }

    pub fn new_study(&mut self) {
        if self.working().is_some() {
            return;
        }
        self.keep_look();
        self.current = None;
        self.act(|e| {
            e.new_study_file();
            Ok(())
        });
        self.sketch.fresh();
        self.show_any();
    }

    pub fn pick_study(&mut self, id: u32) {
        if self.working().is_some() {
            return;
        }
        self.keep_look();
        self.current = None;
        self.act(|e| e.select_study_file(id));
        self.sketch.fresh();
        self.show_any();
    }

    pub fn close_study(&mut self, id: u32) {
        if self.working().is_some() {
            return;
        }
        self.keep_look();
        self.current = None;
        self.act(|e| e.close_study_file(id));
        self.sketch.fresh();
        self.show_any();
    }

    pub fn pick_compound(&mut self, id: &str) {
        if self.working().is_some() {
            return;
        }
        self.keep_look();
        self.current = None;
        self.act(|e| e.select_compound(id));
        self.sketch.fresh();
        self.show_any();
    }

    /// Name of the study's file.
    #[must_use]
    pub fn study_name(&self) -> String {
        self.files.iter().find(|f| f.active).map_or_else(|| "Untitled Study.chemz".into(), |f| f.name.clone())
    }

    pub(crate) fn tool_of_key(&self, ctx: &Context) -> Option<Tool> {
        let all = if self.two { &Tool::TWO[..] } else { &Tool::ONE[..] };
        let hit = |k: Key| ctx.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, k));
        all.iter().copied().find(|t| hit(t.key()))
    }
}

/// A button for something that only the desktop program has.
pub fn not_yet(ui: &mut Ui, text: &str, look: Look) {
    ui.add_enabled_ui(false, |ui| button(ui, text, look)).inner.on_disabled_hover_text(NOT_YET);
}

/// A field with a list below it. Gives whether it stays open, and the line that Enter took.
fn typing(
    ctx: &Context,
    id: &str,
    hint: &str,
    t: &mut Typing,
    count: usize,
    mut line: impl FnMut(&mut Ui, usize, bool),
) -> (bool, Option<usize>) {
    let mut taken = None;
    let modal = egui::Modal::new(egui::Id::new(id)).show(ctx, |ui| {
        ui.set_width(460.0);
        for (key, by) in [(Key::ArrowDown, 1), (Key::ArrowUp, count.max(1) - 1)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                t.at = (t.at + by) % count.max(1);
            }
        }
        let field = egui::TextEdit::singleline(&mut t.text)
            .desired_width(f32::INFINITY)
            .hint_text(hint)
            .margin(vec2(8.0, 6.0));
        let r = ui.add(field);
        if std::mem::take(&mut t.fresh) {
            r.request_focus();
        }
        if r.changed() {
            t.at = 0;
        }
        t.at = t.at.min(count.saturating_sub(1));
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            taken = Some(t.at);
        }
        egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
            for i in 0..count {
                line(ui, i, i == t.at);
            }
        });
    });
    (!modal.should_close(), taken)
}

/// Things kept for each open study, by its number.
pub type Kept<T> = BTreeMap<u32, T>;
