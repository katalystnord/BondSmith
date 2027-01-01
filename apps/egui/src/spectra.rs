//! The workspace for spectra: the bars above and below the spectrum, and the inspector beside it.

use bondsmith_engine::backend::UpdateRecipeRequest;
use egui::{
    Align, Color32, CornerRadius, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2,
};

use crate::app::{BondSmith, Together, Tool, spectrum_name};
use crate::home::no_spectrum;
use crate::panels::Tab;
use crate::scale::nucleus;
use crate::shell::Do;
use crate::theme::{self, Extra, Face, Look, button, button_with, fact, rule, segmented, title, wide};
use crate::{view1d, view2d};

/// What can be in the bar below a spectrum. For 1D the order is that of BondSmith's desktop program,
/// with the tools that only this window has after Box Zoom.
#[derive(Clone, Copy)]
enum Action {
    Take(Tool),
    Do(Do, &'static str),
    FitHeight,
    Contours(bool),
}

const ONE: [Action; 17] = [
    Action::Take(Tool::Phase),
    Action::Do(Do::AutoPhase, "Auto-Phase"),
    Action::Take(Tool::Baseline),
    Action::Do(Do::LockRef, "Lock-Ref"),
    Action::Take(Tool::Reference),
    Action::Do(Do::AutoPick, "Auto-Pick"),
    Action::Take(Tool::Peaks),
    Action::Take(Tool::Integrals),
    Action::Do(Do::Whole, "Full"),
    Action::Take(Tool::Zoom),
    Action::Take(Tool::Multiplets),
    Action::Take(Tool::Fit),
    Action::Take(Tool::Measure),
    Action::Take(Tool::Pan),
    Action::Do(Do::Report, "Exp. Text"),
    Action::FitHeight,
    Action::Do(Do::Back, "Back"),
];

impl BondSmith {
    pub(crate) fn spectra_space(&mut self, ui: &mut Ui, free: bool) {
        let bar = egui::Frame::new().fill(theme::panel()).inner_margin(egui::Margin::symmetric(10, 5));
        egui::Panel::top("spectra-bar").frame(bar).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.spectra_bar(ui));
        });
        if self.current.is_some() {
            let white = egui::Frame::new().fill(theme::paper());
            egui::Panel::top("badges")
                .frame(white.inner_margin(egui::Margin { left: 14, right: 14, top: 9, bottom: 3 }))
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.badges(ui);
                });
            egui::Panel::bottom("actions").frame(white.inner_margin(8.0)).show_separator_line(false).show(
                ui,
                |ui| {
                    ui.add_enabled_ui(free, |ui| self.actions(ui));
                },
            );
        }
        let white = egui::Frame::new().fill(theme::paper());
        egui::CentralPanel::default().frame(white).show(ui, |ui| {
            let seen = self.run().is_some() || self.two && self.contours.session.is_some();
            if let (Some((what, _)), false) = (self.working(), seen) {
                busy(ui, what);
            } else if self.current.is_none() {
                no_spectrum(self, ui);
            } else if self.lcms {
                self.show_run(ui);
            } else if self.two {
                view2d::show(self, ui);
            } else {
                view1d::show(self, ui);
            }
        });
    }

    fn spectra_bar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        ui.horizontal(|ui| {
            let ctx = ui.ctx().clone();
            for (kind, name) in [("1d", "1D NMR"), ("2d", "2D NMR"), ("lcms", "LC-MS")] {
                let first = self.spectra.iter().find(|s| s.dimension == kind).map(|s| s.id.clone());
                let on = self.current.is_some()
                    && kind
                        == if self.lcms {
                            "lcms"
                        } else if self.two {
                            "2d"
                        } else {
                            "1d"
                        };
                let r = ui.add_enabled_ui(on || first.is_some(), |ui| theme::toggle(ui, name, on)).inner;
                if r.on_disabled_hover_text("There is none in this compound").clicked()
                    && let (Some(id), false) = (first, on)
                {
                    self.select(&id);
                }
            }
            mark(ui);
            for (name, what) in [("Open NMR Folder...", Do::OpenFolder), ("Open NMR ZIP / File...", Do::Open)]
            {
                if button(ui, name, Look::option()).clicked() {
                    self.run_command(what, &ctx);
                }
            }
            mark(ui);
            let only = !self.show_tree && !self.show_inspector;
            if theme::toggle(ui, "Spectra-Only", only)
                .on_hover_text("The spectrum without the panels beside it")
                .clicked()
            {
                (self.show_tree, self.show_inspector) = (only, only);
            }
            if ui.available_width() > 190.0 && button(ui, "Series & Kinetics...", Look::option()).clicked() {
                self.run_command(Do::Series, &ctx);
            }
            if ui.available_width() > 100.0 && button(ui, "Batch NMR...", Look::option()).clicked() {
                self.run_command(Do::Batch, &ctx);
            }
        });
    }

    /// What this spectrum is, above it.
    fn badges(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let Some(s) = self.spectra.iter().find(|s| Some(&s.id) == self.current.as_ref()) else { return };
        ui.horizontal_wrapped(|ui| {
            let badge = |ui: &mut Ui, text: String| {
                theme::badge(ui, text, Face::Medium.size(11.0), theme::text(), theme::line());
            };
            badge(ui, spectrum_name(s));
            let what = s.experiment.clone().filter(|_| self.two).unwrap_or_else(|| nucleus(&s.nucleus));
            if s.spectrometer_mhz > 0.0 {
                let solvent = s.solvent.as_ref().map(|v| format!(" \u{b7} {v}")).unwrap_or_default();
                let reference = match &self.one {
                    Some(o) if o.solvent_ref_matched => {
                        o.solvent_ref_ppm.map_or(String::new(), |p| format!(" ({p:.2} ppm)"))
                    }
                    Some(_) => " (unreferenced)".into(),
                    None => String::new(),
                };
                badge(ui, format!("{what} {:.1} MHz{solvent}{reference}", s.spectrometer_mhz));
            } else {
                badge(ui, what);
            }
            if let Some(o) = &self.one {
                let mut all = vec![o.pulprog.clone()];
                all.extend(o.d1_s.map(|v| format!("D1 = {v:.2} s")));
                all.extend(o.aq_s.map(|v| format!("AQ = {v:.2} s")));
                all.extend(o.ns.map(|v| format!("NS = {v}")));
                all.retain(|t| !t.trim().is_empty());
                theme::badge(ui, all.join(" \u{b7} "), Face::Mono.size(10.5), theme::ink2(), theme::line());
            }
        });
    }

    /// Everything to do with the spectrum, each with its key.
    fn actions(&mut self, ui: &mut Ui) {
        let all = ui.available_width();
        let frame = egui::Frame::new()
            .fill(theme::raised())
            .stroke(Stroke::new(1.0, theme::strong_line()))
            .corner_radius(16);
        frame.inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
            ui.set_width(all - 26.0);
            ui.spacing_mut().item_spacing = vec2(GAP, 3.0);
            if self.lcms {
                ui.horizontal_wrapped(|ui| self.grips(ui));
                return;
            }
            let list: Vec<Action> = if self.two {
                let rest = [
                    Action::Do(Do::Whole, "Full"),
                    Action::Contours(false),
                    Action::Contours(true),
                    Action::Do(Do::Back, "Back"),
                ];
                Tool::TWO.into_iter().map(Action::Take).chain(rest).collect()
            } else {
                ONE.to_vec()
            };
            // Every row is in the middle, by the widths that the buttons had in the last frame.
            let id = ui.id().with(("actions", self.two));
            let old: Vec<f32> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            let starts = rows(&old, ui.available_width());
            let mut new = Vec::with_capacity(list.len());
            ui.horizontal_wrapped(|ui| {
                for (i, action) in list.into_iter().enumerate() {
                    if let Some((_, space)) = starts.iter().find(|s| s.0 == i) {
                        if i > 0 {
                            ui.end_row();
                        }
                        ui.add_space(*space);
                    }
                    new.push(self.action(ui, action).rect.width());
                }
            });
            if new != old {
                ui.data_mut(|d| d.insert_temp(id, new));
                ui.ctx().request_repaint();
            }
        });
    }

    fn action(&mut self, ui: &mut Ui, action: Action) -> egui::Response {
        match action {
            Action::Take(tool) => {
                let on = self.tool == tool;
                let extra = Extra { key: tool.key().name(), framed: true, on, ..Extra::default() };
                let r =
                    button_with(ui, tool.name(), if on { Look::action_on() } else { Look::action() }, extra);
                let r = r.on_hover_text(tool.hint(self.two));
                if r.clicked() {
                    self.take(tool);
                }
                r
            }
            Action::Do(what, name) => {
                let keys = what.keys();
                let extra = Extra { key: &keys, framed: true, ..Extra::default() };
                let r = ui
                    .add_enabled_ui(self.can(what), |ui| button_with(ui, name, Look::action(), extra))
                    .inner;
                let tip = match what {
                    Do::Back => "The view before (Backspace)",
                    Do::Whole => "The whole spectrum (Home)",
                    _ => what.name(),
                };
                let r = r.on_hover_text(tip);
                if r.clicked() {
                    self.run_command(what, &ui.ctx().clone());
                }
                r
            }
            Action::FitHeight => {
                let r = button(ui, "Fit Height", Look::action())
                    .on_hover_text("As high as what is on screen allows");
                if r.clicked()
                    && let Some(s) = self.engine.bruker.as_ref()
                {
                    self.view1.fit_height(&s.processed);
                }
                r
            }
            Action::Contours(more) => {
                let r = button(ui, if more { "More Contours" } else { "Fewer Contours" }, Look::action());
                if r.clicked() {
                    self.view2.level *= if more { 1.0 / view2d::STEP } else { view2d::STEP };
                }
                r
            }
        }
    }

    /// The panel at the right: every part below the other, as in the desktop program.
    pub(crate) fn inspector(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 10.0);
            self.input_part(ui);
            if self.current.is_none() {
                return;
            }
            rule(ui);
            if self.lcms {
                self.run_panel(ui);
                return;
            }
            self.nucleus_part(ui);
            rule(ui);
            self.acquisition_part(ui);
            rule(ui);
            if self.two {
                self.process2(ui);
                rule(ui);
                let n = self.session2().map_or(0, |s| s.cross_peaks.len());
                self.part(ui, Tab::Peaks, &format!("Cross Peaks ({n})"));
                self.peaks2(ui);
            } else {
                self.stack_part(ui);
                rule(ui);
                self.part(ui, Tab::Process, "Processing & Apodization");
                self.process1(ui);
                rule(ui);
                self.part(ui, Tab::Multiplets, &format!("Peaks & Multiplets ({})", self.multiplets.len()));
                self.multiplets1(ui);
                ui.add_space(6.0);
                self.part(ui, Tab::Peaks, &format!("Manual Peaks ({})", self.peaks.len()));
                self.peaks1(ui);
                rule(ui);
                self.part(ui, Tab::Analyze, "Analysis");
                self.analyze(ui);
                rule(ui);
                self.part(ui, Tab::Report, "Experimental & Figure Export");
                self.report(ui);
            }
            ui.add_space(20.0);
        });
    }

    /// Heading of a part, which comes into view when asked for.
    fn part(&mut self, ui: &mut Ui, which: Tab, name: &str) {
        let r = title(ui, name);
        if self.scroll_to == Some(which) {
            self.scroll_to = None;
            ui.scroll_to_rect(r.rect.expand(6.0), Some(Align::TOP));
        }
    }

    fn input_part(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        title(ui, "NMR Input (Auto-Detect 1D & 2D)");
        if wide(ui, "Open NMR Folder...", Look::main()).clicked() {
            self.run_command(Do::OpenFolder, &ctx);
        }
        if wide(ui, "Open NMR ZIP / File...", Look::plain()).clicked() {
            self.run_command(Do::Open, &ctx);
        }
        if let Some(o) = self.one.as_ref().filter(|o| o.topspin_available) {
            let shown = o.topspin_shown;
            if let Some(v) =
                segmented(ui, shown, &[(true, "TopSpin result"), (false, "Reprocess FID")], false)
            {
                self.reprocess(UpdateRecipeRequest { use_topspin: Some(v), ..Default::default() });
            }
        }
        ui.label(theme::small("Or drop a Bruker folder, .zip, .jdx/.dx, Varian .fid, .csv/.tsv, or .mzML anywhere in the window."));
    }

    fn nucleus_part(&mut self, ui: &mut Ui) {
        let Some(now) = self.spectra.iter().find(|s| Some(&s.id) == self.current.as_ref()).cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            title(ui, "Nucleus");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = format!("{} \u{b7} {:.1} MHz", nucleus(&now.nucleus), now.spectrometer_mhz);
                theme::pill(
                    ui,
                    text,
                    Face::MonoBold.size(9.5),
                    theme::ink2(),
                    theme::trough(),
                    theme::line(),
                    99,
                );
            });
        });
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for kind in ["1H", "13C", "19F", "31P", "11B", "15N", "29Si"] {
                let on = now.dimension == "1d" && now.nucleus == kind;
                let first = self
                    .spectra
                    .iter()
                    .find(|s| s.dimension == "1d" && s.nucleus == kind)
                    .map(|s| s.id.clone());
                let plain = Look {
                    font: Face::MonoBold,
                    size: 10.0,
                    radius: 5,
                    high: 19.0,
                    pad: vec2(6.0, 0.0),
                    line: theme::line(),
                    ink: theme::ink2(),
                    ..Look::plain()
                };
                let look = if on {
                    Look { ink: theme::primary_ink(), fill: theme::tint(), line: theme::primary(), ..plain }
                } else {
                    plain
                };
                let r = ui
                    .add_enabled_ui(first.is_some(), |ui| {
                        button_with(ui, kind, look, Extra { on, ..Extra::default() })
                    })
                    .inner;
                if r.on_disabled_hover_text("This compound has no such spectrum").clicked() && !on {
                    go = first;
                }
            }
        });
        if let Some(id) = go {
            self.select(&id);
        }
    }

    fn acquisition_part(&mut self, ui: &mut Ui) {
        title(ui, "Acquisition Parameters");
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 17.0;
            fact(ui, "Title", &self.name());
            if let Some(s) = self.session2().filter(|_| self.two) {
                fact(ui, "Experiment", &s.experiment_type);
                fact(ui, "Pulse Program", &s.pulprog);
                fact(ui, "Frequency", &format!("{:.2} MHz", s.f2_freq_mhz));
                fact(ui, "Points", &format!("{} \u{d7} {}", s.processed.cols_f2, s.processed.rows_f1));
            }
            let Some(o) = &self.one else { return };
            fact(ui, "Pulse Program", &o.pulprog);
            fact(ui, "Solvent", &o.solvent);
            fact(ui, "Frequency", &format!("{:.2} MHz", o.spectrometer_mhz));
            let seconds = |v: Option<f64>| v.map_or_else(|| "?".into(), |v| format!("{v:.2} s"));
            fact(ui, "D1 / AQ", &format!("{} / {}", seconds(o.d1_s), seconds(o.aq_s)));
            fact(ui, "Scans (NS)", &o.ns.map_or_else(|| "?".into(), |n| n.to_string()));
            fact(ui, "Points", &o.num_points.to_string());
        });
    }

    /// Other 1D spectra with this one.
    fn stack_part(&mut self, ui: &mut Ui) {
        title(ui, "Stack & Overlay");
        let others: Vec<(String, String)> = self
            .spectra
            .iter()
            .filter(|s| s.dimension == "1d" && Some(&s.id) != self.current.as_ref())
            .map(|s| (s.id.clone(), format!("{} \u{b7} {}", spectrum_name(s), nucleus(&s.nucleus))))
            .collect();
        ui.add_enabled_ui(!others.is_empty(), |ui| {
            let any = self.shown.iter().any(|id| others.iter().any(|o| o.0 == *id));
            let now = any.then_some(self.together);
            let all = [
                (None, "Single"),
                (Some(Together::Overlay), "Overlay"),
                (Some(Together::Stacked), "Stacked"),
            ];
            match segmented(ui, now, &all, false) {
                Some(None) => self.shown.clear(),
                Some(Some(how)) => {
                    self.together = how;
                    if !any {
                        self.shown.extend(others.iter().map(|o| o.0.clone()));
                    }
                }
                None => {}
            }
        });
        if others.is_empty() {
            ui.label(theme::small("With more 1D spectra in this compound, they can be shown together."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let mut i = 0;
            for (id, name) in &others {
                let on = self.shown.contains(id);
                i += usize::from(on);
                let dot = on.then(|| theme::series()[i % theme::series().len()]);
                let look = if on {
                    Look {
                        ink: theme::text(),
                        fill: theme::raised(),
                        line: theme::strong_line(),
                        ..Look::chip()
                    }
                } else {
                    Look::chip()
                };
                // A long title would make the panel wider.
                let short: String = if name.chars().count() > 30 {
                    name.chars().take(29).chain(['\u{2026}']).collect()
                } else {
                    name.clone()
                };
                let text = if on { short } else { format!("+ {short}") };
                let tip = if on {
                    "Shown with this one. Click to hide it."
                } else {
                    "Click to show it with this one"
                };
                if button_with(ui, &text, look, Extra { dot, on, ..Extra::default() })
                    .on_hover_text(tip)
                    .clicked()
                {
                    if on {
                        self.shown.remove(id);
                    } else {
                        self.shown.insert(id.clone());
                    }
                }
            }
        });
    }

    // ---- Assign -------------------------------------------------------------------------------

    pub(crate) fn assign_space(&mut self, ui: &mut Ui, free: bool) {
        let bar = egui::Frame::new().fill(theme::panel()).inner_margin(egui::Margin::symmetric(12, 7));
        egui::Panel::top("assign-bar").frame(bar).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.assign_bar(ui));
        });
        egui::Panel::top("auto-assign").frame(bar.fill(theme::chrome())).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.auto_assign_bar(ui));
        });
        if !self.sketch.suggestions.is_empty() {
            let rows = self.sketch.suggestions.len().min(4);
            #[allow(clippy::cast_precision_loss)]
            let high = 46.0 + 35.0 * rows as f32;
            egui::Panel::top("matches").exact_size(high).frame(bar).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| self.matches(ui));
            });
        }
        let low =
            egui::Panel::bottom("assignments").default_size(210.0).size_range(90.0..=420.0).resizable(true);
        low.frame(bar).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.assignments(ui));
        });
        let white = egui::Frame::new().fill(theme::paper());
        let half = ui.available_width() * 0.5;
        egui::Panel::left("assign-structure")
            .default_size(half)
            .size_range(220.0..=half * 1.6)
            .frame(white)
            .show(ui, |ui| {
                let bar =
                    egui::Frame::new().fill(theme::panel()).inner_margin(egui::Margin::symmetric(10, 5));
                egui::Panel::top("structure-head").frame(bar).show(ui, |ui| {
                    ui.label(Face::Regular.text("Structure \u{b7} Click atom to link", 11.0, theme::ink2()));
                });
                if self.predicted && self.has_structure() {
                    egui::Panel::top("predicted").frame(bar).show(ui, |ui| self.prediction_chips(ui));
                }
                egui::CentralPanel::default().frame(white).show(ui, |ui| {
                    ui.add_enabled_ui(free, |ui| self.picture(ui));
                });
            });
        egui::CentralPanel::default().frame(white).show(ui, |ui| {
            let bar = egui::Frame::new().fill(theme::panel()).inner_margin(egui::Margin::symmetric(10, 5));
            egui::Panel::top("spectrum-head").frame(bar).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| self.multiplet_chips(ui));
            });
            egui::CentralPanel::default().frame(white).show(ui, |ui| match self.working() {
                Some((what, _)) => busy(ui, what),
                None if self.current.is_none() || self.two || self.lcms => {
                    let text = "Assigning needs a 1D spectrum. Open one in Spectra.";
                    ui.centered_and_justified(|ui| ui.label(Face::Regular.text(text, 12.5, theme::gray())));
                }
                None => view1d::show(self, ui),
            });
        });
    }

    fn assign_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let label = self.compounds.iter().find(|c| c.active).map_or(String::new(), |c| c.label.clone());
            ui.label(Face::Bold.text(label, 12.5, theme::text()));
            ui.label(Face::Mono.text(self.engine.properties.formula.clone(), 12.5, theme::gray()));
            let all: u32 = self.engine.scene.atoms.iter().map(|a| u32::from(a.implicit_h) + u32::from(a.explicit_h)).sum();
            let found: f64 = self.multiplets.iter().filter_map(|m| m.n_h).sum();
            if self.has_structure() && self.one.as_ref().is_some_and(|o| o.nucleus == "1H") {
                let good = (found - f64::from(all)).abs() < 0.5;
                let ink = if good { theme::ok() } else { theme::ink2() };
                let text = format!("\u{3a3} n_H = {found:.1} / {all} H{}", if good { " \u{2713}" } else { "" });
                let r = theme::badge(ui, text, Face::MonoBold.size(11.0), ink, if good { ink } else { theme::strong_line() });
                r.on_hover_text("Hydrogens in the integrals, and in the structure. Those that the solvent exchanges may be missing.");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for what in [Do::Spectra, Do::Draw] {
                    let key = what.keys();
                    if button_with(ui, what.name(), Look::plain(), Extra { key: &key, ..Extra::default() }).clicked() {
                        self.run_command(what, &ctx);
                    }
                }
                ui.add_enabled_ui(self.can(Do::AutoPick), |ui| {
                    if button(ui, "Copy Experimental", Look::main()).clicked() {
                        self.copy_report(ui.ctx());
                    }
                    self.report_style(ui);
                    if button(ui, "Auto-Pick Multiplets", Look::plain()).clicked() {
                        self.run_command(Do::AutoPick, &ctx);
                    }
                });
            });
        });
    }

    fn auto_assign_bar(&mut self, ui: &mut Ui) {
        let ready = self.has_structure() && self.can(Do::AutoPick);
        ui.horizontal(|ui| {
            title(ui, "Auto-Assign");
            let on = self.predicted;
            let blue = theme::soft(0x00e8_eefa);
            let look = if on { Look { font: Face::Semibold, ink: theme::selection(), fill: blue, line: theme::selection(), ..Look::plain() } } else { Look::plain() };
            let dot = Some(if on { theme::selection() } else { theme::strong_line() });
            let r = ui.add_enabled_ui(self.has_structure(), |ui| button_with(ui, "Predicted \u{3b4}", look, Extra { dot, on, ..Extra::default() })).inner;
            if r.on_hover_text("Show shifts estimated with increments at the atoms and in the spectrum").clicked() {
                self.predicted = !on;
            }
            let pill = |ui: &mut Ui, text: String| theme::badge(ui, text, Face::Mono.size(10.5), theme::gray(), theme::line());
            if self.predicted {
                let n = self.predictions().len();
                pill(ui, format!("{} \u{b7} {n} predicted", self.one.as_ref().map_or_else(|| "\u{b9}H".into(), |o| nucleus(&o.nucleus))));
            }
            if !self.sketch.suggestions.is_empty() {
                pill(ui, format!("{} matches proposed", self.sketch.suggestions.len()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add_enabled_ui(ready, |ui| button(ui, "Auto-Assign (Hungarian)", Look::main())).inner;
                let r = r.on_hover_text("Pairs each signal with the atoms whose estimated shift fits best, over all pairs at once");
                if r.on_disabled_hover_text("Needs a structure and a 1D spectrum").clicked() {
                    self.suggest();
                }
            });
        });
    }

    /// The estimated shifts in one line.
    fn prediction_chips(&mut self, ui: &mut Ui) {
        let all = self.predictions();
        ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(Face::Bold.text("PREDICTED \u{3b4}", 10.5, theme::selection()));
                for e in &all {
                    let name = e.environment.as_deref().unwrap_or(&e.atom_label);
                    let text =
                        format!("{name}  {:.2} {}", e.shift_ppm, e.multiplicity.as_deref().unwrap_or(""));
                    let blue = theme::soft(0x00e8_eefa);
                    theme::pill(
                        ui,
                        text.trim(),
                        Face::Mono.size(10.5),
                        theme::text(),
                        blue,
                        theme::soft(0x00b5_c8f3),
                        99,
                    );
                }
            });
        });
    }

    fn multiplet_chips(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.label(Face::Regular.text(
            "1D NMR \u{b7} Click a multiplet band to arm assignment",
            11.0,
            theme::ink2(),
        ));
        let all = self.multiplets.clone();
        if self.one.is_none() {
            return;
        }
        ScrollArea::vertical().max_height(68.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if button(ui, "Full", Look { high: 20.0, ..Look::link() }).clicked() {
                    self.run_command(Do::Whole, &ui.ctx().clone());
                }
                for m in &all {
                    let on = self.selected.as_ref() == Some(&m.id);
                    let done = self.links.iter().any(|l| l.multiplet_id == m.id);
                    let look = Look {
                        font: Face::Mono,
                        size: 10.5,
                        ink: theme::text(),
                        fill: theme::raised(),
                        line: theme::strong_line(),
                        pad: vec2(8.0, 0.0),
                        ..Look::chip()
                    };
                    let look = match (on, done) {
                        (true, _) => Look { ink: theme::selection(), line: theme::selection(), ..look },
                        (_, true) => Look { ink: theme::ok(), line: theme::ok(), ..look },
                        _ => look,
                    };
                    let text = format!("{} {:.2}", m.label.as_deref().unwrap_or("?"), m.ppm_center);
                    if button_with(ui, &text, look, Extra { on, ..Extra::default() })
                        .on_hover_text(&m.text)
                        .clicked()
                    {
                        self.selected = (!on).then(|| m.id.clone());
                    }
                }
            });
        });
    }
}

/// Space between two buttons below the spectrum.
const GAP: f32 = 3.0;

/// Which of these widths start a row, and the space before them that puts the row in the middle.
fn rows(widths: &[f32], room: f32) -> Vec<(usize, f32)> {
    let mut all: Vec<(usize, f32)> = Vec::new();
    for (i, w) in widths.iter().enumerate() {
        match all.last_mut() {
            Some((_, wide)) if *wide + GAP + w <= room => *wide += GAP + w,
            _ => all.push((i, *w)),
        }
    }
    // A point less, so that rounding never makes the last one wrap.
    all.into_iter().map(|(i, wide)| (i, ((room - wide) / 2.0 - 1.0).max(0.0))).collect()
}

pub(crate) fn busy(ui: &mut Ui, what: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.4);
        ui.add(egui::Spinner::new().size(28.0));
        ui.label(format!("{what}..."));
    });
}

/// A short line between groups of buttons.
fn mark(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 15.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(1.0, 15.0)), 0.0, theme::strong_line());
}

/// A white part with a thin edge that floats over a picture, with what `add` puts in it.
pub(crate) fn floating(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    // So that the picture below does not get the clicks between the buttons.
    ui.interact(rect, ui.id().with(("floating", rect.min.x.to_bits())), Sense::click_and_drag());
    ui.painter().rect_filled(rect.translate(vec2(0.0, 2.0)).expand(1.5), 10.0, Color32::from_black_alpha(14));
    ui.painter().rect(
        rect,
        CornerRadius::same(9),
        theme::raised(),
        Stroke::new(1.0, theme::line()),
        StrokeKind::Inside,
    );
    let mut inner = ui
        .new_child(UiBuilder::new().max_rect(rect.shrink(4.0)).layout(Layout::left_to_right(Align::Center)));
    inner.spacing_mut().item_spacing.x = 2.0;
    add(&mut inner);
}

#[cfg(test)]
mod tests {
    use super::rows;

    #[test]
    fn rows_are_filled_and_centered() {
        assert!(rows(&[], 100.0).is_empty());
        let got = rows(&[40.0, 40.0, 30.0], 100.0);
        assert_eq!(got.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 2]);
        assert!((got[0].1 - 7.5).abs() < 1e-4 && (got[1].1 - 34.0).abs() < 1e-4, "{got:?}");
    }
}
