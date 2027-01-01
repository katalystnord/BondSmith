//! The window: what is open, what is shown, menus and keys.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use bondsmith_engine::EngineCore;
use bondsmith_engine::backend::{
    AssignmentLinkDto, CompoundSpectrumSummaryDto, ManualPeakDto, MultipletDto, SpectraLoadedDto,
    SpectrumExportAdvancedOptions, SpectrumOverlayInputDto, Study1DTraceDto, UpdateRecipeRequest,
};
use bondsmith_engine::v05_dto::{
    CrossPeak2DDto, DeconvResultDto, DiscoveredNmrExperimentDto, Export2DFigureRequestDto,
    Process2DSpectrumRequestDto,
};
use bondsmith_engine::v05_engine::{
    Loaded2DSession, nmr_export_2d_figure_impl, nmr_process_2d_spectrum_impl,
};
use egui::{Context, Key, KeyboardShortcut, Modifiers, RichText, Ui};
use nmr_dsp::contour2d::TilePyramid2D;
use nmr_dsp::impurities::ImpurityMatch;
use nmr_dsp::pipeline2d::{DspRecipe2D, Processed2D};

use crate::panels::{Forms, Tab};
use crate::scale::Span;
use crate::theme;
use crate::view1d::{self, View1};
use crate::view2d::{self, View2};

/// What dragging and clicking in the spectrum does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Zoom,
    Pan,
    Phase,
    Baseline,
    Reference,
    Peaks,
    Integrals,
    Multiplets,
    Fit,
    Measure,
}

impl Tool {
    pub const ONE: [Self; 10] = [
        Self::Zoom,
        Self::Pan,
        Self::Phase,
        Self::Baseline,
        Self::Reference,
        Self::Peaks,
        Self::Integrals,
        Self::Multiplets,
        Self::Fit,
        Self::Measure,
    ];
    pub const TWO: [Self; 3] = [Self::Zoom, Self::Pan, Self::Peaks];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zoom => "Zoom",
            Self::Pan => "Pan",
            Self::Phase => "Phase",
            Self::Baseline => "Baseline",
            Self::Reference => "Reference",
            Self::Peaks => "Peaks",
            Self::Integrals => "Integrals",
            Self::Multiplets => "Multiplets",
            Self::Fit => "Fit lines",
            Self::Measure => "Measure",
        }
    }

    #[must_use]
    pub fn key(self) -> Key {
        match self {
            Self::Zoom => Key::Z,
            Self::Pan => Key::H,
            Self::Phase => Key::P,
            Self::Baseline => Key::B,
            Self::Reference => Key::R,
            Self::Peaks => Key::K,
            Self::Integrals => Key::I,
            Self::Multiplets => Key::M,
            Self::Fit => Key::F,
            Self::Measure => Key::D,
        }
    }

    /// What to do with the mouse, for the line below the spectrum.
    #[must_use]
    pub fn hint(self, two: bool) -> &'static str {
        match (self, two) {
            (Self::Zoom, false) => "Drag across a range to zoom in. Double-click for the whole spectrum. Wheel: height. Ctrl+wheel: width.",
            (Self::Zoom, true) => "Drag a box to zoom in. Double-click for the whole spectrum. Wheel: contour level. Ctrl+wheel: zoom.",
            (Self::Pan, _) => "Drag to move the spectrum.",
            (Self::Phase, _) => "Drag up or down: zero order. Drag with the right button: first order. Drag the dashed line to move the pivot.",
            (Self::Baseline, _) => "Click where there is no signal to add a point; two or more make the baseline. Drag to move, right-click to remove.",
            (Self::Reference, _) => "Click the peak whose shift you know.",
            (Self::Peaks, false) => "Click a peak to label it. Drag a box: every peak in it that is taller than its lower edge. Right-click a label to remove it.",
            (Self::Peaks, true) => "Click a cross peak to label it. Right-click a label to remove it.",
            (Self::Integrals, _) => "Drag across a signal to integrate it. Drag an edge to change it. Click a value to set it. Right-click to remove.",
            (Self::Multiplets, _) => "Drag across a signal to analyze it. Click its label to edit it. Right-click to remove.",
            (Self::Fit, _) => "Drag across overlapping peaks to fit a line to each of them.",
            (Self::Measure, _) => "Drag from one peak to another for the distance in ppm and Hz.",
        }
    }
}

/// How several spectra are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Together {
    Overlay,
    Stacked,
}

#[derive(Debug)]
enum Picked {
    Open(Vec<PathBuf>),
    Save(PathBuf),
    Figure(PathBuf),
    Structure(PathBuf),
}

/// Experiments found in what was opened, to choose from.
#[derive(Debug)]
pub struct Choice {
    path: PathBuf,
    found: Vec<(bool, DiscoveredNmrExperimentDto)>,
}

/// How a spectrum was being looked at.
#[derive(Debug, Clone, Copy)]
enum Looked {
    One(View1),
    Two(View2),
}

/// What can change in a 2D spectrum, for undo.
#[derive(Debug, Clone)]
struct State2 {
    recipe: DspRecipe2D,
    processed: Arc<Processed2D>,
    pyramid: Arc<TilePyramid2D>,
    cross_peaks: Vec<CrossPeak2DDto>,
}

impl State2 {
    fn of(s: &Loaded2DSession) -> Self {
        Self {
            recipe: s.recipe.clone(),
            processed: s.processed.clone(),
            pyramid: s.pyramid.clone(),
            cross_peaks: s.cross_peaks.clone(),
        }
    }
}

pub struct BondSmith {
    pub engine: EngineCore,
    pub tool: Tool,
    pub tab: Tab,
    pub forms: Forms,
    pub spectra: Vec<CompoundSpectrumSummaryDto>,
    /// Id of the spectrum on screen.
    pub current: Option<String>,
    pub two: bool,
    /// It is an LC-MS run.
    pub lcms: bool,
    pub ms: crate::lcms::Ms,
    /// The structure is on screen, not a spectrum.
    pub drawing: bool,
    pub sketch: crate::structure::Sketch,
    /// Which atoms make which signal of this spectrum.
    pub links: Vec<AssignmentLinkDto>,
    pub one: Option<SpectraLoadedDto>,
    pub multiplets: Vec<MultipletDto>,
    pub peaks: Vec<ManualPeakDto>,
    /// Shift of the tallest peak.
    pub tallest: f64,
    /// Id of the multiplet picked out in the table and the spectrum.
    pub selected: Option<String>,
    pub view1: View1,
    pub view2: View2,
    looked: BTreeMap<String, Looked>,
    earlier: Vec<Looked>,
    pub hand: view1d::Hand,
    pub contours: view2d::Contours,
    /// 2D spectra as they were left. The engine holds only one at a time.
    kept: BTreeMap<String, Arc<Loaded2DSession>>,
    undo2: Vec<(String, State2)>,
    redo2: Vec<(String, State2)>,
    pub together: Together,
    /// Other 1D spectra drawn with this one.
    pub shown: BTreeSet<String>,
    pub traces: Vec<Study1DTraceDto>,
    pub fit: Option<DeconvResultDto>,
    pub impurities: Vec<ImpurityMatch>,
    pub choice: Option<Choice>,
    pub message: String,
    pub error: Option<String>,
    pub leaving: bool,
    close_now: bool,
    /// Close as soon as what is being done is done.
    close_after: bool,
    pub(crate) work: crate::work::Work,
    pub(crate) ctx: Context,
    send: Sender<Picked>,
    picked: Receiver<Picked>,
    title: String,
}

impl std::fmt::Debug for BondSmith {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BondSmith").field("current", &self.current).finish_non_exhaustive()
    }
}

impl BondSmith {
    #[must_use]
    pub fn new(ctx: &Context) -> Self {
        theme::install(ctx);
        let mut engine = EngineCore::new();
        // The engine starts with a sample molecule.
        engine.new_empty_study();
        let (send, picked) = channel();
        Self {
            engine,
            tool: Tool::Zoom,
            tab: Tab::Process,
            forms: Forms::default(),
            spectra: Vec::new(),
            current: None,
            two: false,
            lcms: false,
            ms: crate::lcms::Ms::default(),
            drawing: false,
            sketch: crate::structure::Sketch::default(),
            links: Vec::new(),
            one: None,
            multiplets: Vec::new(),
            peaks: Vec::new(),
            tallest: 0.0,
            selected: None,
            view1: View1::default(),
            view2: View2::default(),
            looked: BTreeMap::new(),
            earlier: Vec::new(),
            hand: view1d::Hand::default(),
            contours: view2d::Contours::default(),
            kept: BTreeMap::new(),
            undo2: Vec::new(),
            redo2: Vec::new(),
            together: Together::Overlay,
            shown: BTreeSet::new(),
            traces: Vec::new(),
            fit: None,
            impurities: Vec::new(),
            choice: None,
            message: String::new(),
            error: None,
            leaving: false,
            close_now: false,
            close_after: false,
            work: crate::work::Work::default(),
            ctx: ctx.clone(),
            send,
            picked,
            title: String::new(),
        }
    }

    // ---- Opening and saving -------------------------------------------------------------------

    pub fn open_paths(&mut self, paths: &[PathBuf]) {
        for path in paths {
            self.open_path(path);
        }
    }

    /// Open a spectrum file, a folder, an archive of them, or a saved study.
    pub fn open_path(&mut self, path: &Path) {
        // The engine refuses links and "..", which are fine when a person chose them.
        let path = &path.canonicalize().unwrap_or_else(|_| path.to_owned());
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("chemz")) {
            let path = path.clone();
            self.work(format!("Opening {}", file_name(&path)), move |engine| {
                let result = engine.open_document(&path).map(|_| ());
                Box::new(move |app| match result {
                    Err(e) => app.error = Some(format!("{} could not be opened: {e}", path.display())),
                    Ok(()) => {
                        app.forget();
                        app.message = format!("Opened {}", path.display());
                        app.reload_list();
                        app.drawing = app.spectra.is_empty();
                        if let Some(id) = app.spectra.first().map(|s| s.id.clone()) {
                            app.select(&id);
                        }
                        app.engine.mark_clean();
                    }
                })
            });
            return;
        }
        let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(kind.as_str(), "mol" | "sdf" | "cdx" | "cdxml" | "rxn" | "smi") {
            if let Some(r) = self.act(|e| e.import_file(path, true)) {
                self.message = r.message;
                self.sketch.fresh();
                self.draw();
            }
            return;
        }
        if kind == "mzml" {
            self.keep_look();
            self.open_mzml(path);
            return;
        }
        match EngineCore::scan_nmr_path(&path.to_string_lossy()) {
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
            Ok(found) if found.is_empty() => {
                self.error = Some(format!("No NMR spectrum was found in {}.", path.display()));
            }
            Ok(found) if found.len() == 1 => self.load(path, None),
            Ok(found) => {
                let found = found.into_iter().map(|f| (true, f)).collect();
                self.choice = Some(Choice { path: path.to_owned(), found });
            }
        }
    }

    fn load(&mut self, path: &Path, ids: Option<&[String]>) {
        self.keep_look();
        let (path, ids) = (path.to_owned(), ids.map(<[String]>::to_vec));
        self.work(format!("Opening {}", file_name(&path)), move |engine| {
            let result = engine.open_detected_nmr(&path.to_string_lossy(), ids.as_deref(), true);
            Box::new(move |app| {
                match result {
                    Err(e) => app.error = Some(format!("{}: {e}", path.display())),
                    Ok(result) => {
                        let n = result.opened_1d.len() + result.opened_2d.len();
                        app.message = format!("{n} opened");
                        if !result.errors.is_empty() {
                            app.error = Some(result.errors.join("\n"));
                        }
                    }
                }
                let before: BTreeSet<String> = app.spectra.iter().map(|s| s.id.clone()).collect();
                app.reload_list();
                let new = app.spectra.iter().find(|s| !before.contains(&s.id)).map(|s| s.id.clone());
                if let Some(id) = new {
                    app.select(&id);
                }
            })
        });
    }

    /// Nothing of an earlier study is left.
    fn forget(&mut self) {
        self.spectra.clear();
        self.current = None;
        self.one = None;
        self.two = false;
        self.lcms = false;
        self.ms = crate::lcms::Ms::default();
        self.drawing = false;
        self.sketch.fresh();
        self.links.clear();
        self.looked.clear();
        self.earlier.clear();
        self.kept.clear();
        self.undo2.clear();
        self.redo2.clear();
        self.shown.clear();
        self.traces.clear();
        self.fit = None;
        self.impurities.clear();
        self.selected = None;
    }

    pub fn save_to(&mut self, path: &Path) {
        self.keep_look();
        let path = if path.extension().is_some() { path.to_owned() } else { path.with_extension("chemz") };
        self.work(format!("Saving {}", file_name(&path)), move |engine| {
            let result = engine.save_study(&path);
            let left_out = engine.lcms_runs_without_data();
            if result.is_ok() {
                engine.document_path = Some(path.clone());
                engine.mark_clean();
            }
            Box::new(move |app| match result {
                Ok(_) => {
                    app.message = format!("Saved {}", path.display());
                    if !left_out.is_empty() {
                        app.error = Some(format!(
                            "The study is saved, but without the data of {}: a study holds LC-MS files of up to 64 MB. \
                             Keep the .mzML file as well.",
                            left_out.join(", ")
                        ));
                    }
                }
                Err(e) => app.error = Some(format!("{} could not be saved: {e}", path.display())),
            })
        });
    }

    fn ask(&self, ctx: &Context, make: impl FnOnce() -> Option<Picked> + Send + 'static) {
        let (send, ctx) = (self.send.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(picked) = make() {
                let _ = send.send(picked);
                ctx.request_repaint();
            }
        });
    }

    pub fn ask_open(&self, ctx: &Context, folder: bool) {
        self.ask(ctx, move || {
            let dialog = rfd::FileDialog::new();
            if folder {
                dialog.set_title("Open spectrum folder").pick_folder().map(|p| Picked::Open(vec![p]))
            } else {
                dialog.set_title("Open spectrum or study").pick_files().map(Picked::Open)
            }
        });
    }

    fn save(&mut self, ctx: &Context, elsewhere: bool) {
        if let (Some(path), false) = (self.engine.document_path.clone(), elsewhere) {
            self.save_to(&path);
            return;
        }
        self.ask(ctx, || {
            let dialog = rfd::FileDialog::new().add_filter("BondSmith study", &["chemz"]);
            dialog.set_file_name("spectra.chemz").save_file().map(Picked::Save)
        });
    }

    fn ask_figure(&self, ctx: &Context) {
        let name = self.name().replace(['/', '\\'], "_");
        self.ask(ctx, move || {
            let dialog = rfd::FileDialog::new();
            let dialog = dialog.add_filter("SVG picture", &["svg"]).add_filter("PDF", &["pdf"]);
            dialog.set_file_name(format!("{name}.svg")).save_file().map(Picked::Figure)
        });
    }

    pub(crate) fn ask_structure(&self) {
        self.ask(&self.ctx, || {
            let dialog = rfd::FileDialog::new().set_title("Export structure");
            let dialog = dialog.add_filter("MDL Molfile", &["mol"]).add_filter("ChemDraw XML", &["cdxml"]);
            let dialog = dialog.add_filter("SVG picture", &["svg"]).add_filter("PDF", &["pdf"]);
            dialog.set_file_name("structure.mol").save_file().map(Picked::Structure)
        });
    }

    /// Write what is on screen as a vector figure.
    pub fn export_figure(&mut self, path: &Path) {
        let format = match path.extension().and_then(|e| e.to_str()) {
            Some(e) if e.eq_ignore_ascii_case("pdf") => "pdf",
            _ => "svg",
        };
        let path = path.with_extension(format);
        let result = if self.two {
            let v = self.view2;
            let request = Export2DFigureRequestDto {
                format: format.into(),
                path: Some(path.to_string_lossy().into_owned()),
                title: Some(self.name()),
                experiment: None,
                transparent_bg: None,
                width_pt: None,
                height_pt: None,
                positive_color: None,
                negative_color: None,
                base_level: Some(v.level),
                level_factor: Some(v.factor),
                num_levels: Some(v.levels),
                include_negative: Some(v.negative),
                f2_min_ppm: Some(v.f2.right),
                f2_max_ppm: Some(v.f2.left),
                f1_min_ppm: Some(v.f1.right),
                f1_max_ppm: Some(v.f1.left),
                include_projections: Some(true),
                include_cross_peak_labels: Some(true),
            };
            nmr_export_2d_figure_impl(&request, &self.engine.v05_session()).map(|_| ())
        } else {
            let others = self.traces.iter().filter(|t| self.shown.contains(&t.spectrum_id));
            let overlay_traces: Vec<_> = others
                .map(|t| SpectrumOverlayInputDto {
                    label: t.label.clone(),
                    color_hex: None,
                    ppm_axis: t.ppm_points.clone(),
                    intensities: t.intensities.clone(),
                    ppm_offset: 0.0,
                    y_scale: 1.0,
                })
                .collect();
            let options = SpectrumExportAdvancedOptions {
                stack_mode: match self.together {
                    _ if overlay_traces.is_empty() => "single",
                    Together::Overlay => "overlay",
                    Together::Stacked => "stacked",
                }
                .into(),
                overlay_traces,
                ppm_min: Some(self.view1.span.right),
                ppm_max: Some(self.view1.span.left),
                title: Some(self.name()),
                ..Default::default()
            };
            self.engine.export_spectrum_figure_advanced(format, &path, &options).map(|_| ())
        };
        match result {
            Ok(()) => self.message = format!("Exported {}", path.display()),
            Err(e) => self.error = Some(format!("The figure could not be exported: {e}")),
        }
    }

    // ---- What is on screen --------------------------------------------------------------------

    /// What to call the spectrum on screen.
    #[must_use]
    pub fn name(&self) -> String {
        let now = self.spectra.iter().find(|s| Some(&s.id) == self.current.as_ref());
        now.map_or_else(|| "Spectrum".into(), spectrum_name)
    }

    pub(crate) fn reload_list(&mut self) {
        self.spectra = self.engine.list_compound_spectra(None).unwrap_or_default();
        let ids: BTreeSet<&String> = self.spectra.iter().map(|s| &s.id).collect();
        self.shown.retain(|id| ids.contains(id));
    }

    fn keep_look(&mut self) {
        let Some(id) = self.current.clone().filter(|_| !self.lcms) else { return };
        let look = if self.two { Looked::Two(self.view2) } else { Looked::One(self.view1) };
        self.looked.insert(id.clone(), look);
        if self.two
            && let Some(session) = self.session2()
        {
            self.engine.keep_2d_state(&id);
            self.kept.insert(id, session);
        }
    }

    /// Show a spectrum of the list.
    pub fn select(&mut self, id: &str) {
        self.drawing = false;
        self.sketch.suggestions.clear();
        self.keep_look();
        self.earlier.clear();
        self.fit = None;
        self.impurities.clear();
        self.selected = None;
        self.hand = view1d::Hand::default();
        self.current = Some(id.to_owned());
        self.two = self.spectra.iter().any(|s| s.id == id && s.dimension == "2d");
        self.lcms = self.spectra.iter().any(|s| s.id == id && s.dimension == "lcms");
        if self.lcms {
            self.engine.active_extra_spectrum_id = Some(id.to_owned());
            self.refresh();
            if !self.ms.runs.contains_key(id) {
                self.read_run(id);
            }
            return;
        }
        let tools: &[Tool] = if self.two { &Tool::TWO } else { &Tool::ONE };
        if !tools.contains(&self.tool) {
            self.tool = Tool::Zoom;
        }
        self.contours.stale();
        if self.two && !self.kept.contains_key(id) {
            let (id, name) = (id.to_owned(), self.name());
            self.work(format!("Opening {name}"), move |engine| {
                let result = engine.select_compound_spectrum(&id);
                if result.is_ok() && !engine.states_2d.contains_key(&id) {
                    // The engine picks hundreds by itself; here peaks are picked when asked for.
                    let _ = view2d::change_peaks(engine, Vec::clear);
                }
                Box::new(move |app| {
                    if let Err(e) = result {
                        app.error = Some(e);
                    }
                    app.selected(&id);
                })
            });
            return;
        }
        if self.two {
            self.engine.active_extra_spectrum_id = Some(id.to_owned());
            if let Ok(mut inner) = self.engine.v05.inner.lock() {
                inner.active_2d = Some((*self.kept[id]).clone());
            }
        } else if let Err(e) = self.engine.select_compound_spectrum(id) {
            self.error = Some(e);
        }
        self.selected(id);
    }

    /// The engine has this spectrum ready.
    fn selected(&mut self, id: &str) {
        self.refresh();
        match self.looked.get(id) {
            Some(Looked::One(v)) => self.view1 = *v,
            Some(Looked::Two(v)) => self.view2 = *v,
            None => self.whole(),
        }
    }

    /// Read again from the engine what is shown of it.
    pub fn refresh(&mut self) {
        if self.working().is_some() {
            return;
        }
        self.reload_list();
        if let Some(id) = self.current.clone()
            && !self.spectra.iter().any(|s| s.id == id)
        {
            self.current = None;
            if let Some(next) = self.spectra.first().map(|s| s.id.clone()) {
                self.select(&next);
                return;
            }
        }
        self.one = match &self.current {
            Some(id) if !self.two && !self.lcms => {
                self.engine.select_compound_spectrum(id).ok().and_then(|r| r.spectra_1d)
            }
            _ => None,
        };
        self.multiplets = self.engine.get_multiplets();
        self.peaks = self.engine.list_manual_peaks();
        self.links = self.engine.list_assignment_links();
        if self.selected.as_ref().is_some_and(|s| !self.multiplets.iter().any(|m| m.id == *s)) {
            self.selected = None;
        }
        let ones = self.spectra.iter().filter(|s| s.dimension == "1d").count();
        self.traces = if ones > usize::from(!self.two) {
            self.engine.get_study_1d_traces(1 << 15)
        } else {
            Vec::new()
        };
        if self.two {
            self.contours.stale();
        } else if let Some(s) = self.engine.bruker.as_ref() {
            self.view1.follow(&s.processed);
            let all = s.processed.real.iter().enumerate();
            let top = all.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
            #[allow(clippy::cast_precision_loss)]
            let top = top.map_or(0.0, |(k, _)| s.processed.ppm_at(k as f64));
            self.tallest = top;
        }
    }

    /// Call the engine, then show what came of it.
    pub fn act<T>(&mut self, call: impl FnOnce(&mut EngineCore) -> Result<T, String>) -> Option<T> {
        if self.working().is_some() {
            return None;
        }
        let result = call(&mut self.engine);
        self.refresh();
        match result {
            Ok(v) => {
                self.error = None;
                Some(v)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    /// Analyze every signal of the spectrum.
    ///
    /// Integrals are scaled to the hydrogens, given or in the structure. Without them the first
    /// signal from the left is 1, as it is for integrals made by hand.
    pub fn analyze_all(&mut self, hydrogens: Option<f64>) {
        self.act(|e| {
            let all = e.analyze_multiplets(hydrogens)?;
            let integrated = all.iter().filter(|m| m.n_h.is_some_and(|h| h > 0.0));
            let first = integrated.max_by(|a, b| a.ppm_center.total_cmp(&b.ppm_center));
            if let (None, true, Some(m)) = (hydrogens, e.scene.atoms.is_empty(), first) {
                e.calibrate_integral(&m.id, 1.0)?;
                // To the user this was one change, so one undo takes it back.
                e.undo_stack.pop();
            }
            Ok(())
        });
        self.message = format!("{} multiplets", self.multiplets.len());
    }

    pub fn reprocess(&mut self, request: UpdateRecipeRequest) {
        self.act(|e| e.reprocess_bruker_recipe(request));
        self.fit = None;
    }

    /// The whole spectrum, as high as fits.
    pub fn whole(&mut self) {
        if self.two {
            if let Some(s) = self.session2() {
                self.view2 = View2::whole(&s);
            }
        } else if let Some(s) = self.engine.bruker.as_ref() {
            self.view1 = View1::whole(&s.processed);
        }
    }

    /// Remember the view, for Back.
    pub fn mark_view(&mut self) {
        let look = if self.two { Looked::Two(self.view2) } else { Looked::One(self.view1) };
        self.earlier.push(look);
        if self.earlier.len() > 50 {
            self.earlier.remove(0);
        }
    }

    pub fn back(&mut self) {
        match self.earlier.pop() {
            Some(Looked::One(v)) if !self.two => self.view1 = v,
            Some(Looked::Two(v)) if self.two => self.view2 = v,
            _ => {}
        }
    }

    /// Show this range, with room beside it.
    pub fn zoom_to(&mut self, a: f64, b: f64) {
        self.mark_view();
        let s = Span::new(a, b);
        let room = s.width() * 0.6 + 0.02;
        self.view1.span = Span::new(s.left + room, s.right - room).within(self.view1.full);
    }

    // ---- The 2D spectrum ----------------------------------------------------------------------

    /// The 2D spectrum on screen, copied from the engine only after a change.
    pub fn session2(&mut self) -> Option<Arc<Loaded2DSession>> {
        if self.contours.session.is_none() {
            let inner = self.engine.v05.inner.lock().ok()?;
            self.contours.session = inner.active_2d.clone().map(Arc::new);
        }
        self.contours.session.clone()
    }

    /// Change the 2D spectrum, so that it can be undone.
    pub fn act2<T>(&mut self, call: impl FnOnce(&EngineCore) -> Result<T, String>) -> Option<T> {
        if self.working().is_some() {
            return None;
        }
        let (id, before) = (self.current.clone()?, State2::of(&*self.session2()?));
        let result = call(&self.engine);
        self.changed2(id, before, result)
    }

    /// As [`Self::act2`], for what takes long.
    pub fn work2(&mut self, what: &str, call: impl FnOnce(&EngineCore) -> Result<(), String> + Send + 'static) {
        if self.working().is_some() {
            return;
        }
        let (Some(id), Some(s)) = (self.current.clone(), self.session2()) else { return };
        let before = State2::of(&s);
        self.work(what, move |engine| {
            let result = call(engine);
            Box::new(move |app| {
                app.changed2(id, before, result);
                app.forms.phase2 = None;
            })
        });
    }

    fn changed2<T>(&mut self, id: String, before: State2, result: Result<T, String>) -> Option<T> {
        self.contours.stale();
        match result {
            Ok(v) => {
                self.undo2.push((id, before));
                if self.undo2.len() > 20 {
                    self.undo2.remove(0);
                }
                self.redo2.clear();
                self.engine.dirty = true;
                self.error = None;
                Some(v)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    /// Process the 2D spectrum again. The peaks stay as they are.
    pub fn reprocess2(&mut self, request: &Process2DSpectrumRequestDto) {
        let request = request.clone();
        self.work2("Processing", move |e| process2(e, &request));
    }

    /// Phase both axes of the 2D spectrum by its peaks.
    pub fn phase2(&mut self) {
        self.work2("Phasing", |e| {
            let request = {
                let mut inner = e.v05.inner.lock().map_err(|e| e.to_string())?;
                let inner = &mut *inner;
                let s = inner.active_2d.as_ref().ok_or("No 2D spectrum is open")?;
                let raw = s.raw.as_ref().ok_or("The raw data is not there")?;
                let pipeline = &mut inner.pipeline_2d;
                let none = "There are no peaks to go by.";
                let f2 = pipeline.estimate_f2_phase(raw, &s.recipe).map_err(|e| e.to_string())?.ok_or(none)?;
                let recipe = DspRecipe2D { f2_ph0_deg: f2, ..s.recipe.clone() };
                let f1 = pipeline.estimate_f1_phase(raw, &recipe).map_err(|e| e.to_string())?.ok_or(none)?;
                Process2DSpectrumRequestDto {
                    f2_ph0_deg: Some(f2),
                    f1_ph0_deg: Some(f1.0),
                    f1_ph1_deg: Some(f1.1),
                    ..Default::default()
                }
            };
            process2(e, &request)
        });
    }

    fn can_undo(&self) -> bool {
        if self.lcms && !self.drawing {
            return false;
        }
        if self.two && !self.drawing {
            self.undo2.iter().any(|(id, _)| Some(id) == self.current.as_ref())
        } else {
            !self.engine.undo_stack.is_empty() || !self.engine.study_undo_stack.is_empty()
        }
    }

    fn can_redo(&self) -> bool {
        if self.lcms && !self.drawing {
            return false;
        }
        if self.two && !self.drawing {
            self.redo2.iter().any(|(id, _)| Some(id) == self.current.as_ref())
        } else {
            !self.engine.redo_stack.is_empty() || !self.engine.study_redo_stack.is_empty()
        }
    }

    pub fn step(&mut self, back: bool) {
        if self.working().is_some() || (self.lcms && !self.drawing) {
            return;
        }
        if !self.two || self.drawing {
            let receipt = self.act(|e| if back { e.undo() } else { e.redo() });
            if let Some(r) = receipt {
                self.message = r.message;
            }
            return;
        }
        let Some(now) = self.session2().map(|s| State2::of(&s)) else { return };
        let current = self.current.clone();
        let (from, to) =
            if back { (&mut self.undo2, &mut self.redo2) } else { (&mut self.redo2, &mut self.undo2) };
        let Some(at) = from.iter().rposition(|(id, _)| Some(id) == current.as_ref()) else { return };
        let (id, state) = from.remove(at);
        to.push((id, now));
        if let Ok(mut inner) = self.engine.v05.inner.lock()
            && let Some(s) = inner.active_2d.as_mut()
        {
            s.recipe = state.recipe;
            s.processed = state.processed;
            s.pyramid = state.pyramid;
            s.cross_peaks = state.cross_peaks;
        }
        self.contours.stale();
        self.message = if back { "Undone" } else { "Done again" }.into();
    }

    pub fn remove(&mut self, id: &str) {
        let Some(compound) = self.spectra.iter().find(|s| s.id == id).map(|s| s.compound_id.clone())
        else {
            return;
        };
        self.act(|e| e.remove_spectrum(id, &compound));
    }

    // ---- The window ---------------------------------------------------------------------------

    fn keys(&mut self, ctx: &Context) {
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || hit(Modifiers::COMMAND, Key::Y) {
            self.step(false);
        } else if hit(Modifiers::COMMAND, Key::Z) {
            self.step(true);
        }
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::O) {
            self.ask_open(ctx, true);
        } else if hit(Modifiers::COMMAND, Key::O) {
            self.ask_open(ctx, false);
        }
        if hit(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.save(ctx, true);
        } else if hit(Modifiers::COMMAND, Key::S) {
            self.save(ctx, false);
        }
        if self.drawing && !ctx.egui_wants_keyboard_input() && hit(Modifiers::NONE, Key::Home) {
            self.sketch.look = None;
        }
        if ctx.egui_wants_keyboard_input() || self.current.is_none() || self.drawing {
            return;
        }
        if self.lcms {
            self.run_keys(|k| hit(Modifiers::NONE, k));
            return;
        }
        for &tool in if self.two { &Tool::TWO[..] } else { &Tool::ONE[..] } {
            if hit(Modifiers::NONE, tool.key()) {
                self.take(tool);
            }
        }
        if hit(Modifiers::NONE, Key::Home) {
            self.mark_view();
            self.whole();
        }
        if hit(Modifiers::NONE, Key::Backspace) {
            self.back();
        }
        if hit(Modifiers::NONE, Key::Escape) {
            self.hand = view1d::Hand::default();
        }
    }

    /// Take a tool in hand, and show the panel that goes with it.
    pub fn take(&mut self, tool: Tool) {
        self.tool = tool;
        self.hand = view1d::Hand::default();
        match tool {
            Tool::Phase | Tool::Baseline | Tool::Reference => self.tab = Tab::Process,
            Tool::Peaks => self.tab = Tab::Peaks,
            Tool::Integrals | Tool::Multiplets => self.tab = Tab::Multiplets,
            Tool::Fit => self.tab = Tab::Analyze,
            Tool::Zoom | Tool::Pan | Tool::Measure => {}
        }
    }

    fn menus(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let open = self.current.is_some();
        let some = open || self.has_structure();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                let item = |ui: &mut Ui, text: &str, keys: &str, on: bool| {
                    ui.add_enabled(on, egui::Button::new(text).shortcut_text(keys)).clicked()
                };
                if item(ui, "Open File...", "Ctrl+O", true) {
                    self.ask_open(&ctx, false);
                }
                if item(ui, "Open Folder...", "Ctrl+Shift+O", true) {
                    self.ask_open(&ctx, true);
                }
                ui.separator();
                if item(ui, "Save", "Ctrl+S", some) {
                    self.save(&ctx, false);
                }
                if item(ui, "Save As...", "Ctrl+Shift+S", some) {
                    self.save(&ctx, true);
                }
                if item(ui, "Export Figure...", "", open && !self.drawing && !self.lcms) {
                    self.ask_figure(&ctx);
                }
                if item(ui, "Export Structure...", "", self.has_structure()) {
                    self.ask_structure();
                }
                ui.separator();
                if item(ui, "Quit", "", true) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                let undo = egui::Button::new("Undo").shortcut_text("Ctrl+Z");
                if ui.add_enabled(self.can_undo(), undo).clicked() {
                    self.step(true);
                }
                let redo = egui::Button::new("Redo").shortcut_text("Ctrl+Shift+Z");
                if ui.add_enabled(self.can_redo(), redo).clicked() {
                    self.step(false);
                }
            });
            ui.menu_button("View", |ui| {
                let button = |text, keys| egui::Button::new(text).shortcut_text(keys);
                if ui.add_enabled(open, button("Whole Spectrum", "Home")).clicked() {
                    self.mark_view();
                    self.whole();
                }
                if ui.add_enabled(open, button("Previous View", "Backspace")).clicked() {
                    self.back();
                }
            });
        });
    }

    fn tools(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open...").on_hover_text("Open a spectrum or study (Ctrl+O)").clicked() {
                self.ask_open(ui.ctx(), false);
            }
            if ui.button("Folder...").on_hover_text("Open a folder of spectra (Ctrl+Shift+O)").clicked() {
                self.ask_open(ui.ctx(), true);
            }
            ui.separator();
            if ui.add_enabled(self.can_undo(), egui::Button::new("Undo")).on_hover_text("Ctrl+Z").clicked() {
                self.step(true);
            }
            if ui.add_enabled(self.can_redo(), egui::Button::new("Redo")).on_hover_text("Ctrl+Shift+Z").clicked() {
                self.step(false);
            }
            if self.drawing {
                ui.separator();
                self.pens(ui);
                return;
            }
            if self.current.is_none() {
                return;
            }
            ui.separator();
            if self.lcms {
                self.grips(ui);
                return;
            }
            for &tool in if self.two { &Tool::TWO[..] } else { &Tool::ONE[..] } {
                let hint = format!("{} ({})", tool.hint(self.two), tool.key().name());
                if theme::toggle(ui, tool.name(), self.tool == tool).on_hover_text(hint).clicked() {
                    self.take(tool);
                }
            }
            ui.separator();
            if ui.button("Whole").on_hover_text("The whole spectrum (Home)").clicked() {
                self.mark_view();
                self.whole();
            }
            let back = egui::Button::new("Back");
            if ui.add_enabled(!self.earlier.is_empty(), back).on_hover_text("The view before (Backspace)").clicked() {
                self.back();
            }
            if self.two {
                if ui.button("\u{2212}").on_hover_text("Fewer contours").clicked() {
                    self.view2.level *= view2d::STEP;
                }
                if ui.button("+").on_hover_text("More contours").clicked() {
                    self.view2.level /= view2d::STEP;
                }
            } else {
                if ui.button("Fit height").on_hover_text("As high as what is on screen allows").clicked()
                    && let Some(s) = self.engine.bruker.as_ref()
                {
                    self.view1.fit_height(&s.processed);
                }
                if ui.button("\u{2212}").on_hover_text("Lower").clicked() {
                    self.view1.top *= 1.5;
                }
                if ui.button("+").on_hover_text("Higher").clicked() {
                    self.view1.top /= 1.5;
                }
            }
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.32);
            ui.label(RichText::new("Drop a spectrum here").size(24.0).color(theme::PRIMARY));
            ui.label("A Bruker folder, a zip of them, JCAMP-DX, Varian, JEOL, NMRPipe or Magritek data, or a saved study.");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 315.0).max(0.0) / 2.0);
                if theme::main_button(ui, "Open File...").clicked() {
                    self.ask_open(ui.ctx(), false);
                }
                if theme::main_button(ui, "Open Folder...").clicked() {
                    self.ask_open(ui.ctx(), true);
                }
                if ui.button("Draw a Structure").clicked() {
                    self.draw();
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &Context) {
        if let Some(mut choice) = self.choice.take() {
            let (mut go, mut cancel) = (false, ctx.input(|i| i.key_pressed(Key::Escape)));
            egui::Modal::new("choice".into()).show(ctx, |ui| {
                ui.set_width(560.0);
                ui.heading(format!("{} spectra found", choice.found.len()));
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    for (on, f) in &mut choice.found {
                        let name = f.title.as_deref().filter(|t| !t.trim().is_empty());
                        let name = name.unwrap_or(&f.folder_name).lines().next().unwrap_or("").trim();
                        let kind = crate::scale::nucleus(&f.nucleus);
                        let kind = if f.dimension == "2d" { format!("{} {kind}", f.experiment) } else { kind };
                        ui.checkbox(on, format!("{}   {kind}   {name}", f.folder_name));
                    }
                });
                ui.horizontal(|ui| {
                    let n = choice.found.iter().filter(|f| f.0).count();
                    ui.add_enabled_ui(n > 0, |ui| {
                        go = theme::main_button(ui, &format!("Open {n}")).clicked()
                            || n > 0 && ui.input(|i| i.key_pressed(Key::Enter));
                    });
                    cancel |= ui.button("Cancel").clicked();
                    if ui.button("All").clicked() {
                        choice.found.iter_mut().for_each(|f| f.0 = true);
                    }
                    if ui.button("None").clicked() {
                        choice.found.iter_mut().for_each(|f| f.0 = false);
                    }
                });
            });
            if go {
                let ids: Vec<_> = choice.found.iter().filter(|f| f.0).map(|f| f.1.id.clone()).collect();
                self.load(&choice.path, Some(&ids));
            } else if !cancel {
                self.choice = Some(choice);
            }
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.working().is_some() {
            // Least of all while saving.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_after = true;
        } else if closing && self.engine.is_dirty() && !self.close_now && (self.current.is_some() || self.has_structure()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = true;
        }
        if self.leaving {
            egui::Modal::new("leaving".into()).show(ctx, |ui| {
                ui.heading("Close without saving?");
                ui.label("There are changes that are not in a file.");
                ui.horizontal(|ui| {
                    if theme::main_button(ui, "Save...").clicked() {
                        self.leaving = false;
                        self.save(ctx, false);
                    }
                    if ui.button("Cancel").clicked() {
                        self.leaving = false;
                    }
                    if ui.button("Close without Saving").clicked() {
                        (self.leaving, self.close_now) = (false, true);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        }
    }

    /// One frame of the whole window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.collect(std::time::Duration::ZERO);
        while let Ok(picked) = self.picked.try_recv() {
            match picked {
                Picked::Open(paths) => self.open_paths(&paths),
                Picked::Save(path) => self.save_to(&path),
                Picked::Figure(path) => self.export_figure(&path),
                Picked::Structure(path) => self.export_structure(&path),
            }
        }
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        self.open_paths(&dropped);
        let free = self.working().is_none();
        if self.close_after && free {
            self.close_after = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if free && self.choice.is_none() && !self.leaving {
            self.keys(&ctx);
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| {
                self.menus(ui);
                self.tools(ui);
            });
            ui.add_space(2.0);
        });
        if let Some(error) = self.error.clone() {
            let frame = egui::Frame::new().fill(egui::Color32::from_rgb(0xfd, 0xec, 0xea)).inner_margin(8.0);
            egui::Panel::top("error").frame(frame).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() {
                        self.error = None;
                    }
                    ui.add(egui::Label::new(RichText::new(error).color(theme::ERROR)).wrap());
                });
            });
        }
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.horizontal(|ui| {
                let hint = match &self.current {
                    _ if self.drawing => self.sketch.pen.hint(),
                    Some(_) if self.lcms => self.ms.grip.hint(),
                    Some(_) => self.tool.hint(self.two),
                    None => "",
                };
                ui.label(theme::small(hint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match self.working() {
                        Some((what, _)) => {
                            ui.label(theme::small(format!("{what}...")));
                            ui.add(egui::Spinner::new().size(14.0));
                        }
                        None => {
                            ui.label(theme::small(self.message.clone()));
                        }
                    }
                });
            });
        });
        if self.current.is_some() || self.drawing {
            egui::Panel::left("spectra").default_size(210.0).size_range(150.0..=400.0).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| self.list(ui));
            });
            egui::Panel::right("panel").default_size(320.0).size_range(280.0..=560.0).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| {
                    if self.drawing {
                        self.structure_panel(ui);
                    } else if self.lcms {
                        self.run_panel(ui);
                    } else {
                        self.panel(ui);
                    }
                });
            });
        }
        let white = egui::Frame::new().fill(egui::Color32::WHITE);
        egui::CentralPanel::default().frame(white).show(ui, |ui| {
            let seen = !self.drawing && (self.run().is_some() || self.two && self.contours.session.is_some());
            if let (Some((what, _)), false) = (self.working(), seen) {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.add(egui::Spinner::new().size(28.0));
                    ui.label(format!("{what}..."));
                });
            } else if self.drawing {
                self.canvas(ui);
            } else if self.current.is_none() {
                self.welcome(ui);
            } else if self.lcms {
                self.show_run(ui);
            } else if self.two {
                view2d::show(self, ui);
            } else {
                view1d::show(self, ui);
            }
        });
        self.dialogs(&ctx);
    }
}

/// Process the 2D spectrum again, and keep its peaks.
fn process2(engine: &EngineCore, request: &Process2DSpectrumRequestDto) -> Result<(), String> {
    let peaks = {
        let inner = engine.v05.inner.lock().map_err(|e| e.to_string())?;
        inner.active_2d.as_ref().map(|s| s.cross_peaks.clone()).unwrap_or_default()
    };
    nmr_process_2d_spectrum_impl(request, &engine.v05)?;
    view2d::change_peaks(engine, |all| *all = peaks)
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// What a spectrum is called: the first line of its title, else its folder.
#[must_use]
pub fn spectrum_name(s: &CompoundSpectrumSummaryDto) -> String {
    let title = s.title.as_deref().and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()));
    title.or(s.folder_name.as_deref()).unwrap_or(&s.name).to_owned()
}

impl eframe::App for BondSmith {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
        if self.working().is_some() {
            return;
        }
        let file = self.engine.document_path.as_ref().and_then(|p| p.file_name());
        let file = file.map_or_else(|| self.name(), |f| f.to_string_lossy().into_owned());
        let star = if self.engine.is_dirty() && (self.current.is_some() || self.has_structure()) { "*" } else { "" };
        let title = match &self.current {
            Some(_) => format!("{star}{file}: BondSmith"),
            None => "BondSmith".into(),
        };
        if title != self.title {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}
