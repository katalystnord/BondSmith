//! The list of spectra, and the panel with processing, tables and results.

use bondsmith_engine::backend::{EditMultipletSpec, UpdateRecipeRequest};
use bondsmith_engine::v05_dto::{
    Apodization2DDto, Pick2DPeaksRequestDto, Process2DSpectrumRequestDto, QnmrRequestDto,
};
use bondsmith_engine::v05_engine::{
    nmr_clear_2d_peaks_impl, nmr_compute_qnmr_impl, nmr_pick_2d_peaks_impl,
};
use egui::{DragValue, Grid, ScrollArea, Slider, Ui};
use nmr_dsp::pipeline2d::Apodization2D;
use nmr_dsp::qnmr::{QnmrAnalyteInput, QnmrMode, QnmrResult, QnmrSignal};

use crate::app::{BondSmith, Together, Tool, spectrum_name};
use crate::scale::nucleus;
use crate::theme::{heading, main_button, small};
use crate::view1d;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Process,
    Peaks,
    Multiplets,
    Report,
    Assign,
    Analyze,
}

/// What has been typed into the panel but is not part of the study.
#[derive(Debug)]
pub struct Forms {
    pub projections_1d: bool,
    protons: String,
    style: &'static str,
    /// The multiplet whose fields these are, then label, kind and couplings.
    editing: Option<(String, String, String, String)>,
    marked: Vec<String>,
    pub(crate) phase2: Option<[f64; 4]>,
    qnmr: Qnmr,
    purity: Option<QnmrResult>,
}

impl Default for Forms {
    fn default() -> Self {
        Self {
            projections_1d: true,
            protons: String::new(),
            style: "acs",
            editing: None,
            marked: Vec::new(),
            phase2: None,
            qnmr: Qnmr::default(),
            purity: None,
        }
    }
}

#[derive(Debug)]
struct Qnmr {
    analyte: Option<String>,
    standard: Option<String>,
    mass: f64,
    weight: f64,
    protons: f64,
    std_mass: f64,
    std_weight: f64,
    std_purity: f64,
    std_protons: f64,
}

impl Default for Qnmr {
    fn default() -> Self {
        Self {
            analyte: None,
            standard: None,
            mass: 10.0,
            weight: 200.0,
            protons: 1.0,
            std_mass: 10.0,
            std_weight: 116.07,
            std_purity: 100.0,
            std_protons: 2.0,
        }
    }
}

impl BondSmith {
    pub(crate) fn list(&mut self, ui: &mut Ui) {
        if !self.drawing && self.has_structure() {
            egui::Panel::bottom("picture").default_size(210.0).size_range(120.0..=500.0).resizable(true)
                .show(ui, |ui| self.picture(ui));
        }
        ui.add_space(4.0);
        let formula = &self.engine.properties.formula;
        let text = if self.has_structure() { format!("Structure   {formula}") } else { "Structure".into() };
        let r = ui.add(egui::Button::selectable(self.drawing, text).truncate());
        if r.on_hover_text("Draw the compound").clicked() {
            self.draw();
        }
        let ones = self.spectra.iter().filter(|s| s.dimension == "1d").count();
        if ones > 1 && !self.two && !self.lcms && !self.drawing {
            ui.label(small("Tick spectra to show them together."));
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.together, Together::Overlay, "Overlaid");
                ui.radio_value(&mut self.together, Together::Stacked, "Stacked");
            });
            ui.separator();
        }
        let (mut show, mut remove) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for s in &self.spectra {
                let on = !self.drawing && self.current.as_ref() == Some(&s.id);
                let kind = match (&s.experiment, s.dimension.as_str()) {
                    (Some(e), "2d") => e.clone(),
                    _ => nucleus(&s.nucleus),
                };
                ui.horizontal(|ui| {
                    if ones > 1 && !self.two && !self.lcms && !self.drawing && s.dimension == "1d" {
                        let mut ticked = on || self.shown.contains(&s.id);
                        if ui.add_enabled(!on, egui::Checkbox::without_text(&mut ticked)).changed() {
                            if ticked {
                                self.shown.insert(s.id.clone());
                            } else {
                                self.shown.remove(&s.id);
                            }
                        }
                    }
                    let text = format!("{kind}   {}", spectrum_name(s));
                    let r = ui.add(egui::Button::selectable(on, text).truncate());
                    let more = [
                        s.folder_name.clone(),
                        (s.spectrometer_mhz > 0.0).then(|| format!("{:.1} MHz", s.spectrometer_mhz)),
                        s.solvent.clone(),
                        s.pulprog.clone(),
                    ];
                    let more: Vec<String> = more.into_iter().flatten().collect();
                    let r = r.on_hover_text(more.join("\n"));
                    if r.clicked() && !on {
                        show = Some(s.id.clone());
                    }
                    r.context_menu(|ui| {
                        if ui.button("Remove from Study").clicked() {
                            remove = Some(s.id.clone());
                        }
                    });
                });
            }
        });
        if let Some(id) = show {
            self.select(&id);
        }
        if let Some(id) = remove {
            self.remove(&id);
        }
    }

    pub(crate) fn panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        let tabs: &[(Tab, &str)] = if self.two {
            &[(Tab::Process, "Process"), (Tab::Peaks, "Peaks")]
        } else {
            &[
                (Tab::Process, "Process"),
                (Tab::Peaks, "Peaks"),
                (Tab::Multiplets, "Multiplets"),
                (Tab::Report, "Report"),
                (Tab::Assign, "Assign"),
                (Tab::Analyze, "Analyze"),
            ]
        };
        if !tabs.iter().any(|t| t.0 == self.tab) {
            self.tab = Tab::Process;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, name) in tabs {
                ui.selectable_value(&mut self.tab, *tab, *name);
            }
        });
        ui.separator();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match (self.tab, self.two) {
            (Tab::Process, true) => self.process2(ui),
            (_, true) => self.peaks2(ui),
            (Tab::Process, _) => self.process1(ui),
            (Tab::Peaks, _) => self.peaks1(ui),
            (Tab::Multiplets, _) => self.multiplets1(ui),
            (Tab::Report, _) => self.report(ui),
            (Tab::Assign, _) => self.assignments(ui),
            (Tab::Analyze, _) => self.analyze(ui),
        });
    }

    // ---- 1D -----------------------------------------------------------------------------------

    fn process1(&mut self, ui: &mut Ui) {
        let Some(o) = self.one.clone() else { return };
        ui.label(small(format!(
            "{} at {:.1} MHz in {}, {}, {} points",
            nucleus(&o.nucleus), o.spectrometer_mhz, o.solvent, o.pulprog, o.num_points
        )));
        if o.topspin_available {
            let mut topspin = o.topspin_shown;
            ui.horizontal(|ui| {
                ui.radio_value(&mut topspin, false, "Processed here");
                ui.radio_value(&mut topspin, true, "As in TopSpin");
            });
            if topspin != o.topspin_shown {
                self.reprocess(UpdateRecipeRequest { use_topspin: Some(topspin), ..Default::default() });
                return;
            }
        }
        ui.add_enabled_ui(!o.topspin_shown, |ui| {
            heading(ui, "Phase");
            let (mut p0, mut p1, pivot) = view1d::phase_now(self);
            let mut settle = false;
            Grid::new("phase").num_columns(2).show(ui, |ui| {
                for (name, v) in [("Zero order", &mut p0), ("First order", &mut p1)] {
                    ui.label(name);
                    let r = ui.add(DragValue::new(v).speed(0.3).fixed_decimals(1).suffix("\u{b0}"));
                    settle |= r.drag_stopped() || r.lost_focus();
                    ui.end_row();
                }
                ui.label("Pivot");
                let mut at = pivot;
                let r = ui.add(DragValue::new(&mut at).speed(0.0).fixed_decimals(3).suffix(" ppm"));
                if r.changed() && !r.dragged() {
                    self.act(|e| e.set_phase_pivot_ppm(at, true));
                }
                ui.end_row();
            });
            let now = view1d::phase_now(self);
            if (p0, p1) != (now.0, now.1) {
                self.hand.phase = Some((p0, p1));
            }
            if settle && let Some(phase) = self.hand.phase {
                view1d::set_phase(self, phase);
            }
            if ui.button("Phase automatically").clicked() {
                self.act(bondsmith_engine::EngineCore::run_auto_phase);
            }

            heading(ui, "Baseline");
            let by_hand = !o.manual_baseline_knots_ppm.is_empty();
            let mut kind = if by_hand { 2 } else { usize::from(o.arpls_enabled) };
            let before = kind;
            ui.horizontal(|ui| {
                ui.radio_value(&mut kind, 0, "None");
                ui.radio_value(&mut kind, 1, "Automatic");
                ui.radio_value(&mut kind, 2, "By points");
            });
            if kind == 2 && before != 2 {
                self.take(Tool::Baseline);
            } else if kind != before {
                self.reprocess(UpdateRecipeRequest {
                    baseline_method: Some(if kind == 1 { "arpls" } else { "none" }.into()),
                    arpls_enabled: Some(kind == 1),
                    manual_baseline_knots_ppm: Some(Vec::new()),
                    ..Default::default()
                });
            }
            if kind == 1 && o.arpls_enabled {
                let mut stiff = o.arpls_log10_lambda;
                let r = ui.add(Slider::new(&mut stiff, 3.0..=12.0).text("stiffness"));
                if r.drag_stopped() || r.changed() && !r.dragged() {
                    self.reprocess(UpdateRecipeRequest { arpls_log10_lambda: Some(stiff), ..Default::default() });
                } else if r.dragged() {
                    // Shown while moving, and applied at the end.
                    ui.data_mut(|d| d.insert_temp(r.id, stiff));
                }
            }

            heading(ui, "Window function");
            self.window1(ui, &o);
        });
        heading(ui, "Reference");
        let mut shift = o.manual_shift_delta_ppm;
        ui.horizontal(|ui| {
            ui.label("Moved by");
            let r = ui.add(DragValue::new(&mut shift).speed(0.0).fixed_decimals(4).suffix(" ppm"));
            if r.changed() && !r.dragged() {
                self.reprocess(UpdateRecipeRequest { manual_shift_delta_ppm: Some(shift), ..Default::default() });
            }
            if ui.button("Click a peak...").clicked() {
                self.take(Tool::Reference);
            }
        });
        if let (true, Some(ppm)) = (o.solvent_ref_matched, o.solvent_ref_ppm) {
            ui.label(small(format!("First set by the solvent, {} at {ppm:.2} ppm.", o.solvent)));
        }
        ui.add_space(10.0);
        let again = ui.button("Start over").on_hover_text("Process again from the FID, without your changes");
        if again.clicked() {
            self.reprocess(UpdateRecipeRequest { restart: true, ..Default::default() });
        }
    }

    fn window1(&mut self, ui: &mut Ui, o: &bondsmith_engine::backend::SpectraLoadedDto) {
        const KINDS: [(&str, &str); 6] = [
            ("NONE", "None"),
            ("EM", "Exponential"),
            ("GM", "Gaussian"),
            ("SINE", "Sine bell"),
            ("QSINE", "Squared sine bell"),
            ("TRAF", "Traficante"),
        ];
        let mut request = UpdateRecipeRequest::default();
        let now = o.window_fn.to_ascii_uppercase();
        let name = KINDS.iter().find(|k| k.0 == now).map_or("Other", |k| k.1);
        egui::ComboBox::from_id_salt("window").selected_text(name).show_ui(ui, |ui| {
            for (id, name) in KINDS {
                if ui.selectable_label(now == id, name).clicked() && now != id {
                    request.window_fn = Some(id.into());
                }
            }
        });
        // Typed or moved, and then let go of.
        let number = |ui: &mut Ui, name: &str, value: f64, speed: f64| -> Option<f64> {
            ui.horizontal(|ui| {
                ui.label(name);
                let id = ui.id().with(name);
                let mut v = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(value);
                let r = ui.add(DragValue::new(&mut v).speed(speed).max_decimals(3));
                if r.drag_stopped() || r.lost_focus() {
                    ui.data_mut(|d| d.remove::<f64>(id));
                    return ((v - value).abs() > 1e-9).then_some(v);
                }
                if r.changed() {
                    ui.data_mut(|d| d.insert_temp(id, v));
                }
                None
            })
            .inner
        };
        if matches!(now.as_str(), "EM" | "GM" | "TRAF") {
            request.lb_hz = number(ui, "Line broadening (Hz)", o.lb_hz, 0.02);
        }
        if let Some(gb) = o.window_gb {
            request.gb = number(ui, "Gaussian maximum (0 to 1)", gb, 0.01);
        }
        if let Some(ssb) = o.window_ssb {
            request.ssb = number(ui, "Sine shift (SSB)", ssb, 0.02);
        }
        if request.lb_hz.is_some() || request.gb.is_some() || request.ssb.is_some() {
            request.window_fn = Some(now);
        }
        ui.horizontal(|ui| {
            ui.label("Zero filling");
            for n in [1_u32, 2, 4, 8] {
                if ui.selectable_label(o.zf_factor == n, format!("{n}\u{d7}")).clicked() {
                    request.zf_factor = Some(n);
                }
            }
        });
        let asked = request.window_fn.is_some() || request.zf_factor.is_some();
        if asked {
            self.reprocess(request);
        }
        ui.horizontal(|ui| {
            ui.label("Linear prediction");
            let on = o.lp_forward_points > 0;
            let mut want = on;
            if ui.checkbox(&mut want, "extend the FID").changed() {
                let points = if want { 4096 } else { 0 };
                let mode = if want { "forward" } else { "none" };
                self.act(|e| e.set_linear_prediction(mode, 32, points, 0));
            }
        });
    }

    fn peaks1(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if main_button(ui, "Pick peaks on screen").clicked() {
                let span = self.view1.span;
                if let Some(p) = self.engine.bruker.as_ref().map(|b| &b.processed) {
                    let (from, to) = p.frame_range(span.left, span.right, 1);
                    let most = p.real[from..to].iter().fold(0.0_f64, |m, v| m.max(*v));
                    let floor = (10.0 * nmr_dsp::haar_mad_sigma(&p.real)).max(0.02 * most);
                    self.act(|e| e.pick_peaks_in_region(span.left, span.right, floor));
                    self.message = format!("{} peaks", self.peaks.len());
                }
            }
            let some = !self.peaks.is_empty();
            if ui.add_enabled(some, egui::Button::new("Remove all")).clicked() {
                let before = self.engine.undo_stack.len();
                for p in self.peaks.clone() {
                    self.act(|e| e.delete_manual_peak(&p.id));
                }
                // One undo for all of them.
                self.engine.undo_stack.truncate(before + 1);
            }
        });
        if self.peaks.is_empty() {
            ui.label("No peaks yet. Use the button, or the Peaks tool in the spectrum.");
            return;
        }
        let mhz = self.one.as_ref().map_or(0.0, |o| o.spectrometer_mhz);
        let most = self.peaks.iter().fold(1e-12_f64, |m, p| m.max(p.intensity.abs()));
        let (mut gone, mut go) = (None, None);
        Grid::new("peaks").num_columns(4).striped(true).show(ui, |ui| {
            for name in ["ppm", "Hz", "height (%)", ""] {
                ui.label(small(name));
            }
            ui.end_row();
            for p in &self.peaks {
                if ui.link(format!("{:.4}", p.ppm)).on_hover_text("Show it").clicked() {
                    go = Some(p.ppm);
                }
                ui.label(format!("{:.2}", p.ppm * mhz));
                ui.label(format!("{:.1}", p.intensity / most * 100.0));
                if ui.small_button("Remove").clicked() {
                    gone = Some(p.id.clone());
                }
                ui.end_row();
            }
        });
        if let Some(id) = gone {
            self.act(|e| e.delete_manual_peak(&id));
        }
        if let Some(ppm) = go {
            self.zoom_to(ppm + 0.03, ppm - 0.03);
        }
    }

    fn multiplets1(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Protons in all");
            ui.add(egui::TextEdit::singleline(&mut self.forms.protons).desired_width(40.0).hint_text("?"));
            if main_button(ui, "Analyze whole spectrum").clicked() {
                let total = self.forms.protons.trim().parse::<f64>().ok().filter(|v| *v > 0.0);
                self.analyze_all(total);
            }
        });
        if self.multiplets.is_empty() {
            ui.label("None yet. Use the button, or drag across a signal with the Multiplets or Integrals tool.");
            return;
        }
        self.integral_scale(ui);
        let known: Vec<String> = self.multiplets.iter().map(|m| m.id.clone()).collect();
        self.forms.marked.retain(|id| known.contains(id));
        let mut go = None;
        Grid::new("multiplets").num_columns(6).striped(true).show(ui, |ui| {
            for name in ["", "", "ppm", "kind", "J (Hz)", "H"] {
                ui.label(small(name));
            }
            ui.end_row();
            for m in &self.multiplets {
                let mut on = self.forms.marked.contains(&m.id);
                if ui.add(egui::Checkbox::without_text(&mut on)).changed() {
                    self.forms.marked.retain(|id| *id != m.id);
                    if on {
                        self.forms.marked.push(m.id.clone());
                    }
                }
                let picked = self.selected.as_ref() == Some(&m.id);
                let name = m.label.as_deref().unwrap_or("?");
                if ui.selectable_label(picked, name).on_hover_text(&m.text).clicked() {
                    go = Some(m.clone());
                }
                ui.label(format!("{:.2}", m.ppm_center));
                ui.label(&m.multiplicity);
                let j: Vec<String> = m.j_hz.iter().map(|j| format!("{j:.1}")).collect();
                ui.label(j.join(", "));
                ui.label(m.n_h.map_or_else(String::new, |h| format!("{h:.2}")));
                ui.end_row();
            }
        });
        if let Some(m) = go {
            self.selected = Some(m.id.clone());
            if !self.view1.span.contains(m.ppm_center) {
                self.zoom_to(m.ppm_high, m.ppm_low);
            }
        }
        ui.horizontal(|ui| {
            let n = self.forms.marked.len();
            if ui.add_enabled(n > 1, egui::Button::new("Merge ticked")).clicked() {
                let ids = self.forms.marked.clone();
                self.act(|e| e.merge_multiplets(&ids));
            }
            if ui.add_enabled(n > 0, egui::Button::new("Remove ticked")).clicked() {
                let ids = self.forms.marked.clone();
                self.act(|e| Ok(e.delete_multiplets(&ids)));
            }
        });
        self.one_multiplet(ui);
    }

    /// Which integral the others are relative to. The engine goes by the same one.
    fn integral_scale(&mut self, ui: &mut Ui) {
        let integrated: Vec<_> = self.multiplets.iter().filter(|m| m.n_h.is_some()).collect();
        if integrated.is_empty() {
            return;
        }
        let whole = |h: f64| h.round() >= 1.0 && (h / h.round() - 1.0).abs() < 1e-9;
        let now = integrated.iter().find(|m| m.n_h.is_some_and(whole));
        let name = |m: &bondsmith_engine::backend::MultipletDto| {
            format!("{} at {:.2} ppm", m.label.as_deref().unwrap_or("?"), m.ppm_center)
        };
        let mut set = None;
        ui.horizontal(|ui| {
            ui.label("Relative to");
            let text = now.map_or("all protons".into(), |m| name(m));
            egui::ComboBox::from_id_salt("relative").selected_text(text).show_ui(ui, |ui| {
                for m in &integrated {
                    let on = now.is_some_and(|n| n.id == m.id);
                    if ui.selectable_label(on, name(m)).clicked() && !on {
                        set = Some((m.id.clone(), 1.0));
                    }
                }
            });
            if let Some(m) = now {
                ui.label("as");
                let mut v = m.n_h.unwrap_or(1.0);
                let r = ui.add(DragValue::new(&mut v).speed(0.0).range(0.01..=1e4).max_decimals(2));
                if r.changed() {
                    set = Some((m.id.clone(), v));
                }
            }
        });
        if let Some((id, v)) = set {
            self.act(|e| e.calibrate_integral(&id, v));
        }
    }

    /// The fields of the multiplet that is picked out.
    fn one_multiplet(&mut self, ui: &mut Ui) {
        let Some(m) = self.multiplets.iter().find(|m| Some(&m.id) == self.selected.as_ref()).cloned() else {
            ui.label(small("Click a letter to change that multiplet."));
            return;
        };
        heading(ui, &format!("Multiplet {}", m.label.as_deref().unwrap_or("")));
        ui.label(&m.text);
        let list: Vec<String> = m.j_hz.iter().map(|j| format!("{j:.1}")).collect();
        let fresh = (m.id.clone(), m.label.clone().unwrap_or_default(), m.multiplicity.clone(), list.join(", "));
        let mut now = self.forms.editing.take().filter(|e| e.0 == m.id).unwrap_or_else(|| fresh.clone());
        let mut apply = false;
        Grid::new("one").num_columns(2).show(ui, |ui| {
            for (name, text) in [("Label", &mut now.1), ("Kind", &mut now.2), ("J (Hz)", &mut now.3)] {
                ui.label(name);
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(120.0));
                apply |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.end_row();
            }
        });
        let changed = now != fresh;
        apply |= ui.add_enabled(changed, egui::Button::new("Apply")).clicked();
        if apply && changed {
            let j: Result<Vec<f64>, _> = now.3.split([',', ';', ' ']).filter(|t| !t.trim().is_empty()).map(|t| t.trim().parse()).collect();
            if let Ok(j) = j {
                let spec = EditMultipletSpec {
                    id: m.id.clone(),
                    label: Some(now.1.clone()),
                    multiplicity: Some(now.2.clone()),
                    j_hz: Some(j),
                    ..Default::default()
                };
                if self.act(|e| e.edit_multiplet_full(&spec)).is_some() {
                    return;
                }
            } else {
                self.error = Some("Couplings are numbers, such as 8.1, 1.5".into());
            }
        }
        if changed {
            self.forms.editing = Some(now);
        }
        ui.add_space(6.0);
        ui.label(small("Baseline of the integral"));
        let (mut bias, mut slope) = (m.bias, m.slope);
        let a = ui.add(Slider::new(&mut bias, -1.0..=1.0).text("height").fixed_decimals(3));
        let b = ui.add(Slider::new(&mut slope, -1.0..=1.0).text("slope").fixed_decimals(3));
        if a.changed() || b.changed() {
            let started = a.drag_started() || b.drag_started() || !(a.dragged() || b.dragged());
            let before = self.engine.undo_stack.len();
            self.act(|e| e.update_integral_bias(&m.id, bias, slope));
            if !started {
                // All of one drag is one change.
                self.engine.undo_stack.truncate(before);
            }
        }
    }

    fn report(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (id, name) in [("acs", "ACS"), ("rsc", "RSC"), ("nature", "Nature")] {
                ui.radio_value(&mut self.forms.style, id, name);
            }
        });
        match self.engine.draft_experimental(self.forms.style) {
            Ok(text) => {
                if main_button(ui, "Copy").clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.message = "Copied".into();
                }
                ui.add(egui::Label::new(text).wrap().selectable(true));
                if self.multiplets.is_empty() {
                    ui.label(small("Found automatically. Analyze the multiplets to check and correct them."));
                }
            }
            Err(e) => {
                ui.label(e);
            }
        }
    }

    fn analyze(&mut self, ui: &mut Ui) {
        heading(ui, "Solvents and impurities");
        ui.horizontal(|ui| {
            if ui.button("Look for known ones").clicked() {
                let found = self.act(|e| e.detect_active_fulmer_impurities(None));
                self.impurities = found.unwrap_or_default();
                self.message = format!("{} found", self.impurities.len());
            }
            if !self.impurities.is_empty() && ui.button("Clear").clicked() {
                self.impurities.clear();
            }
        });
        for m in self.impurities.clone() {
            let text = format!("{} ({} of {} signals)", m.compound, m.matched_signal_count, m.expected_signal_count);
            if ui.link(text).clicked()
                && let Some(k) = m.matched_peaks.first()
            {
                self.zoom_to(k.observed_ppm + 0.05, k.observed_ppm - 0.05);
            }
        }

        heading(ui, "Line fitting");
        match &self.fit {
            None => {
                if ui.button("Drag across peaks...").clicked() {
                    self.take(Tool::Fit);
                }
            }
            Some(fit) => {
                ui.label(small(format!("R\u{b2} {:.5}", fit.r_squared)));
                Grid::new("fit").num_columns(4).striped(true).show(ui, |ui| {
                    for name in ["ppm", "width (Hz)", "height", "area (%)"] {
                        ui.label(small(name));
                    }
                    ui.end_row();
                    for c in &fit.components {
                        ui.label(format!("{:.4}", c.center_ppm));
                        ui.label(format!("{:.2}", c.fwhm_hz));
                        ui.label(format!("{:.3e}", c.amplitude));
                        ui.label(format!("{:.1}", c.relative_area_pct));
                        ui.end_row();
                    }
                });
                if ui.button("Clear fit").clicked() {
                    self.fit = None;
                }
            }
        }

        heading(ui, "Purity by internal standard");
        if self.multiplets.len() < 2 {
            ui.label("Integrate one signal of your compound and one of the standard first.");
            return;
        }
        ui.label(small("The standard is set for maleic acid. Change it if yours is another."));
        let q = &mut self.forms.qnmr;
        let choose = |ui: &mut Ui, id: &str, which: &mut Option<String>| {
            let now = self.multiplets.iter().find(|m| Some(&m.id) == which.as_ref());
            let text = |m: &bondsmith_engine::backend::MultipletDto| {
                format!("{} {:.2} ppm", m.label.as_deref().unwrap_or("?"), m.ppm_center)
            };
            egui::ComboBox::from_id_salt(id).selected_text(now.map_or("Choose...".into(), text)).show_ui(ui, |ui| {
                for m in &self.multiplets {
                    ui.selectable_value(which, Some(m.id.clone()), text(m));
                }
            });
        };
        Grid::new("qnmr").num_columns(3).show(ui, |ui| {
            ui.label("");
            ui.label(small("compound"));
            ui.label(small("standard"));
            ui.end_row();
            ui.label("Signal");
            choose(ui, "analyte", &mut q.analyte);
            choose(ui, "standard", &mut q.standard);
            ui.end_row();
            let value = |ui: &mut Ui, v: &mut f64, unit: &str| {
                ui.add(DragValue::new(v).speed(0.05).range(0.0..=1e6).max_decimals(3).suffix(unit));
            };
            ui.label("Protons");
            value(ui, &mut q.protons, "");
            value(ui, &mut q.std_protons, "");
            ui.end_row();
            ui.label("Weighed");
            value(ui, &mut q.mass, " mg");
            value(ui, &mut q.std_mass, " mg");
            ui.end_row();
            ui.label("Molar mass");
            value(ui, &mut q.weight, "");
            value(ui, &mut q.std_weight, "");
            ui.end_row();
            ui.label("Purity");
            ui.label("");
            value(ui, &mut q.std_purity, " %");
            ui.end_row();
        });
        let find = |id: &Option<String>| self.multiplets.iter().find(|m| Some(&m.id) == id.as_ref());
        let (a, s) = (find(&q.analyte), find(&q.standard));
        let ready = a.is_some() && s.is_some() && q.analyte != q.standard;
        if ui.add_enabled(ready, egui::Button::new("Calculate")).clicked()
            && let (Some(a), Some(s)) = (a, s)
        {
            let request = QnmrRequestDto {
                mode: QnmrMode::InternalStandard {
                    std_name: "standard".into(),
                    std_mass_mg: q.std_mass,
                    std_mw: q.std_weight,
                    std_purity_pct: q.std_purity,
                    std_protons: q.std_protons,
                    std_integral: s.raw_area,
                },
                analyte: QnmrAnalyteInput {
                    analyte_name: "compound".into(),
                    analyte_mass_mg: q.mass,
                    analyte_mw: q.weight,
                    signals: vec![QnmrSignal {
                        label: a.label.clone().unwrap_or_default(),
                        ppm: a.ppm_center,
                        num_protons: q.protons,
                        integral: a.raw_area,
                    }],
                },
                d1_s: self.one.as_ref().and_then(|o| o.d1_s),
                aq_s: self.one.as_ref().and_then(|o| o.aq_s),
                estimated_t1_s: None,
                flip_angle_deg: None,
            };
            match nmr_compute_qnmr_impl(&request) {
                Ok(r) => self.forms.purity = Some(r),
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(r) = &self.forms.purity {
            ui.label(egui::RichText::new(format!("{:.1} % pure", r.mean_purity_pct)).strong());
            for w in &r.warnings {
                ui.label(small(format!("{w:?}")));
            }
        }
    }

    // ---- 2D -----------------------------------------------------------------------------------

    fn process2(&mut self, ui: &mut Ui) {
        let Some(s) = self.session2() else { return };
        let d = &s.processed;
        ui.label(small(format!(
            "{} at {:.1} MHz, {}, {} \u{d7} {} points",
            s.experiment_type, s.f2_freq_mhz, s.pulprog, d.cols_f2, d.rows_f1
        )));
        let notes: Vec<&String> = s.warnings.iter().chain(&d.f1_folding_warnings).collect();
        if !notes.is_empty() {
            ui.collapsing(format!("Notes ({})", notes.len()), |ui| {
                for w in notes {
                    ui.label(small(w.as_str()));
                }
            });
        }
        heading(ui, "Contours");
        let noise = d.noise_sigma.max(1e-12);
        let mut low = self.view2.level / noise;
        Grid::new("contours").num_columns(2).show(ui, |ui| {
            ui.label("Lowest");
            if ui.add(Slider::new(&mut low, 2.0..=5000.0).logarithmic(true).suffix("\u{d7} noise")).changed() {
                self.view2.level = low * noise;
            }
            ui.end_row();
            ui.label("Spacing");
            ui.add(Slider::new(&mut self.view2.factor, 1.05..=3.0));
            ui.end_row();
            ui.label("Number");
            ui.add(Slider::new(&mut self.view2.levels, 1..=24));
            ui.end_row();
        });
        ui.checkbox(&mut self.view2.negative, "Negative contours");
        heading(ui, "At the edges");
        ui.checkbox(&mut self.forms.projections_1d, "1D spectra of this study, when there are any");
        ui.horizontal(|ui| {
            ui.label("Otherwise");
            ui.radio_value(&mut self.view2.sum, false, "highest");
            ui.radio_value(&mut self.view2.sum, true, "sum");
        });
        if s.raw.is_none() {
            ui.add_space(8.0);
            ui.label("Only the processed spectrum was in the file, so the processing cannot be changed.");
            return;
        }
        let r = &s.recipe;
        let mut request = Process2DSpectrumRequestDto::default();
        let mut go = false;
        heading(ui, "Phase");
        let mut magnitude = r.magnitude_mode;
        if ui.checkbox(&mut magnitude, "Magnitude (no phase)").changed() {
            (request.magnitude_mode, go) = (Some(magnitude), true);
        }
        ui.add_enabled_ui(!r.magnitude_mode, |ui| {
            let now = [r.f2_ph0_deg, r.f2_ph1_deg, r.f1_ph0_deg, r.f1_ph1_deg];
            let mut v = self.forms.phase2.unwrap_or(now);
            let mut settled = false;
            Grid::new("phase2").num_columns(3).show(ui, |ui| {
                for name in ["", "zero order", "first order"] {
                    ui.label(small(name));
                }
                ui.end_row();
                let [a, b, c, d] = &mut v;
                for (name, zero, first) in [("F2", a, b), ("F1", c, d)] {
                    ui.label(name);
                    for x in [zero, first] {
                        let r = ui.add(DragValue::new(x).speed(0.5).fixed_decimals(1).suffix("\u{b0}"));
                        settled |= r.drag_stopped() || r.lost_focus();
                    }
                    ui.end_row();
                }
            });
            // Kept until the spectrum has it.
            self.forms.phase2 = (v != now).then_some(v);
            if settled && v != now {
                request.f2_ph0_deg = Some(v[0]).filter(|x| *x != now[0]);
                request.f2_ph1_deg = Some(v[1]).filter(|x| *x != now[1]);
                request.f1_ph0_deg = Some(v[2]).filter(|x| *x != now[2]);
                request.f1_ph1_deg = Some(v[3]).filter(|x| *x != now[3]);
                go = true;
            }
        });
        if !r.magnitude_mode && ui.button("Phase automatically").clicked() {
            self.phase2();
            return;
        }
        heading(ui, "Window functions");
        for (name, now, slot) in [("F2", r.f2_apod, &mut request.f2_apod), ("F1", r.f1_apod, &mut request.f1_apod)] {
            ui.horizontal(|ui| {
                ui.label(name);
                let choices = [
                    ("None", Apodization2DDto::None),
                    ("Sine bell", Apodization2DDto::Sine { shift_deg: 0.0 }),
                    ("Cosine bell", Apodization2DDto::Sine { shift_deg: 90.0 }),
                    ("Squared sine bell", Apodization2DDto::Qsine { shift_deg: 0.0 }),
                    ("Squared cosine bell", Apodization2DDto::Qsine { shift_deg: 90.0 }),
                    ("Exponential, 1 Hz", Apodization2DDto::Em { lb_hz: 1.0 }),
                    ("Exponential, 5 Hz", Apodization2DDto::Em { lb_hz: 5.0 }),
                ];
                let same = |c: &Apodization2DDto| Apodization2D::from(*c) == now;
                let text = choices.iter().find(|c| same(&c.1)).map_or("Other", |c| c.0);
                egui::ComboBox::from_id_salt(name).selected_text(text).show_ui(ui, |ui| {
                    for (name, c) in choices {
                        if ui.selectable_label(same(&c), name).clicked() && !same(&c) {
                            *slot = Some(c);
                            go = true;
                        }
                    }
                });
            });
        }
        heading(ui, "Size");
        for (name, now, slot) in
            [("F2", d.cols_f2, &mut request.f2_zf_size), ("F1", d.rows_f1, &mut request.f1_zf_size)]
        {
            ui.horizontal(|ui| {
                ui.label(format!("{name}   {now} points"));
                if ui.small_button("half").clicked() {
                    (*slot, go) = (Some(now / 2), true);
                }
                if ui.small_button("double").clicked() {
                    (*slot, go) = (Some(now * 2), true);
                }
            });
        }
        let mut lp = r.f1_lp_enabled;
        if ui.checkbox(&mut lp, "Linear prediction in F1").changed() {
            (request.f1_lp_enabled, go) = (Some(lp), true);
        }
        heading(ui, "Cleaning");
        for (text, now, slot) in [
            ("Baseline in F2", r.baseline_f2, &mut request.baseline_f2),
            ("Baseline in F1", r.baseline_f1, &mut request.baseline_f1),
            ("Remove t\u{2081} noise", r.t1_noise_subtract, &mut request.t1_noise_subtract),
            ("Make symmetric", r.symmetrize_homonuclear, &mut request.symmetrize_homonuclear),
        ] {
            let mut on = now;
            let fits = text != "Make symmetric" || s.f1_nucleus == s.f2_nucleus;
            if ui.add_enabled(fits, egui::Checkbox::new(&mut on, text)).changed() {
                *slot = Some(on);
                go = true;
            }
        }
        if go {
            self.reprocess2(&request);
        }
    }

    fn peaks2(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if main_button(ui, "Pick peaks").on_hover_text("Everything above the lowest contour").clicked() {
                let noise = self.session2().map_or(1.0, |s| s.processed.noise_sigma.max(1e-12));
                let request = Pick2DPeaksRequestDto {
                    spectrum_id: None,
                    noise_sigma: None,
                    min_snr: Some(self.view2.level / noise),
                    include_negative: Some(self.view2.negative),
                    exclude_diagonal_ppm: None,
                    max_peaks: Some(500),
                };
                self.work2("Picking peaks", move |e| nmr_pick_2d_peaks_impl(&request, &e.v05).map(|_| ()));
            }
            if ui.button("Remove all").clicked() {
                self.act2(|e| nmr_clear_2d_peaks_impl(&e.v05));
            }
        });
        let Some(s) = self.session2() else { return };
        ui.label(small(format!("{} cross peaks", s.cross_peaks.len())));
        let mut gone = None;
        Grid::new("peaks2").num_columns(4).striped(true).show(ui, |ui| {
            for name in ["F2 (ppm)", "F1 (ppm)", "\u{d7} noise", ""] {
                ui.label(small(name));
            }
            ui.end_row();
            for p in &s.cross_peaks {
                ui.label(format!("{:.3}", p.f2_ppm));
                ui.label(format!("{:.2}", p.f1_ppm));
                ui.label(format!("{}{:.0}", if p.is_negative { "\u{2212}" } else { "" }, p.snr));
                if ui.small_button("Remove").clicked() {
                    gone = Some(p.id.clone());
                }
                ui.end_row();
            }
        });
        if let Some(id) = gone {
            self.act2(|e| crate::view2d::change_peaks(e, |all| all.retain(|p| p.id != id)));
        }
    }
}
