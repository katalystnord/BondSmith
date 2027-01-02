//! The window: what is open, what is shown, menus and keys.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use bondsmith_engine::EngineCore;
use bondsmith_engine::backend::{
    AssignmentLinkDto, CompoundSpectrumSummaryDto, CompoundSummaryDto, ManualPeakDto, MultipletDto,
    SpectraLoadedDto, SpectrumExportAdvancedOptions, SpectrumOverlayInputDto, Study1DTraceDto, StudyFileDto,
    UpdateRecipeRequest,
};
use bondsmith_engine::v05_dto::{
    CrossPeak2DDto, DeconvResultDto, DiscoveredNmrExperimentDto, Export2DFigureRequestDto,
    Process2DSpectrumRequestDto,
};
use bondsmith_engine::v05_engine::{
    Loaded2DSession, nmr_export_2d_figure_impl, nmr_process_2d_spectrum_impl,
};
use bondsmith_engine::v12_ops::{SpectroscopyCliResultDto, exec_spectroscopy_cli};
use egui::{Context, Key, Modifiers, Ui, vec2};
use nmr_dsp::contour2d::TilePyramid2D;
use nmr_dsp::impurities::ImpurityMatch;
use nmr_dsp::pipeline2d::{DspRecipe2D, Processed2D};

use crate::panels::{Forms, Tab};
use crate::scale::Span;
use crate::theme;
use crate::view1d::{self, View1};
use crate::view2d::{self, View2};

/// The workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Home,
    Draw,
    Spectra,
    Assign,
    /// The copilot as a workspace of its own.
    Ai,
}

/// What is about to be closed with changes that are not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    Window,
    Study(u32),
}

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
            Self::Zoom => "Box Zoom",
            Self::Pan => "Pan",
            Self::Phase => "Phase",
            Self::Baseline => "Baseline",
            Self::Reference => "Ref",
            Self::Peaks => "Manual Peak",
            Self::Integrals => "Integrate",
            Self::Multiplets => "Multiplet",
            Self::Fit => "Fit Lines",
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
            Self::Multiplets => Key::J,
            Self::Fit => Key::T,
            Self::Measure => Key::D,
        }
    }

    /// What to do with the mouse, for the line below the spectrum.
    #[must_use]
    pub fn hint(self, two: bool) -> &'static str {
        match (self, two) {
            (Self::Zoom, false) => {
                "Drag across a range to zoom in. Double-click for the whole spectrum. Wheel: height. Ctrl+wheel: width."
            }
            (Self::Zoom, true) => {
                "Drag a box to zoom in. Double-click for the whole spectrum. Wheel: contour level. Ctrl+wheel: zoom."
            }
            (Self::Pan, _) => "Drag to move the spectrum.",
            (Self::Phase, _) => {
                "Drag up or down: zero order. Drag with the right button: first order. Drag the dashed line to move the pivot."
            }
            (Self::Baseline, _) => {
                "Click where there is no signal to add a point; two or more make the baseline. Drag to move, right-click to remove."
            }
            (Self::Reference, _) => "Click the peak whose shift you know.",
            (Self::Peaks, false) => {
                "Click a peak to label it. Drag a box: every peak in it that is taller than its lower edge. Right-click a label to remove it."
            }
            (Self::Peaks, true) => "Click a cross peak to label it. Right-click a label to remove it.",
            (Self::Integrals, _) => {
                "Drag across a signal to integrate it. Drag an edge to change it. Click a value to set it. Right-click to remove."
            }
            (Self::Multiplets, _) => {
                "Drag across a signal to analyze it. Click its label to edit it. Right-click to remove."
            }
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
pub(crate) enum Picked {
    Open(Vec<PathBuf>),
    Save(PathBuf),
    Figure(PathBuf),
    Structure(PathBuf),
    Report(crate::report::Make, PathBuf),
    Solid(PathBuf),
    Batch(PathBuf),
    Racemate(PathBuf),
    Pictures(Vec<PathBuf>),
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

/// What the window keeps of a study that is open but not active.
#[derive(Default)]
struct Parked {
    looked: BTreeMap<String, Looked>,
    kept: BTreeMap<String, Arc<Loaded2DSession>>,
    runs: BTreeMap<String, crate::lcms::Run>,
    undo2: Vec<(String, State2)>,
    redo2: Vec<(String, State2)>,
}

pub struct BondSmith {
    pub engine: EngineCore,
    pub copilot: crate::copilot::Copilot,
    pub tool: Tool,
    pub forms: Forms,
    pub spectra: Vec<CompoundSpectrumSummaryDto>,
    /// Id of the spectrum on screen.
    pub current: Option<String>,
    pub two: bool,
    /// It is an LC-MS run.
    pub lcms: bool,
    pub ms: crate::lcms::Ms,
    pub mode: Mode,
    /// Where to go back to from Home.
    pub before_home: Mode,
    /// Home shows only the examples.
    pub gallery: bool,
    /// The window for the molecule in 3D.
    pub solid: Option<crate::view3d::Solid>,
    /// The window for what to weigh, and what was typed there for each compound.
    pub amounts: Option<crate::amounts::Amounts>,
    pub(crate) weighed: BTreeMap<(u32, String), crate::amounts::Amounts>,
    /// The window for what is known.
    pub lookup: Option<crate::lookup::Lookup>,
    /// Shifts from the literature, over the spectrum.
    pub reference: Option<bondsmith_lookup::LitNmrOverlaySpec>,
    /// The window for covalent adducts.
    pub adducts: Option<crate::adducts::Adducts>,
    /// The window for comparing structures.
    pub case: Option<crate::case::Case>,
    /// The window for the samples of a folder.
    pub batch: Option<crate::batch::Batch>,
    /// The window for spectra measured one after another.
    pub series: Option<crate::series::Series>,
    /// The window for Supporting Information.
    pub report: Option<crate::report::Report>,
    /// The clipboard for structures.
    pub clip: crate::clip::Clip,
    pub start_at_home: bool,
    /// The dark or the light colors. `None`: as the computer's.
    pub dark: Option<bool>,
    pub show_tree: bool,
    pub show_inspector: bool,
    /// All open studies, and the compounds of the one that is active.
    pub files: Vec<StudyFileDto>,
    pub compounds: Vec<CompoundSummaryDto>,
    file: u32,
    parked: crate::shell::Kept<Parked>,
    /// The compound whose name is being typed, and the name.
    pub(crate) renaming: Option<(String, String, bool)>,
    pub(crate) palette: Option<crate::shell::Typing>,
    pub(crate) inserting: Option<crate::shell::Typing>,
    pub(crate) command: String,
    pub(crate) to_command: bool,
    /// The part of the inspector to bring into view.
    pub scroll_to: Option<Tab>,
    /// Estimated shifts are shown in Assign.
    pub predicted: bool,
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
    pub leaving: Option<Leaving>,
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
        let mut app = Self {
            engine,
            tool: Tool::Zoom,
            forms: Forms::default(),
            spectra: Vec::new(),
            current: None,
            two: false,
            lcms: false,
            ms: crate::lcms::Ms::default(),
            mode: Mode::Home,
            before_home: Mode::Draw,
            gallery: false,
            report: None,
            solid: None,
            series: None,
            batch: None,
            case: None,
            adducts: None,
            lookup: None,
            reference: None,
            amounts: None,
            weighed: BTreeMap::new(),
            clip: crate::clip::Clip::default(),
            start_at_home: true,
            dark: None,
            show_tree: true,
            show_inspector: true,
            files: Vec::new(),
            compounds: Vec::new(),
            file: 1,
            parked: BTreeMap::new(),
            renaming: None,
            palette: None,
            inserting: None,
            copilot: crate::copilot::Copilot::default(),
            command: String::new(),
            to_command: false,
            scroll_to: None,
            predicted: false,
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
            leaving: None,
            close_now: false,
            close_after: false,
            work: crate::work::Work::default(),
            ctx: ctx.clone(),
            send,
            picked,
            title: String::new(),
        };
        app.refresh();
        app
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
            self.keep_look();
            self.work(format!("Opening {}", file_name(&path)), move |engine| {
                // Beside what is open, so that nothing of that is lost.
                let result = engine.open_in_new_file(|e| {
                    e.open_document(&path)?;
                    e.mark_clean();
                    Ok(())
                });
                Box::new(move |app| match result {
                    Err(e) => app.error = Some(format!("{} could not be opened: {e}", path.display())),
                    Ok(()) => {
                        app.current = None;
                        app.sketch.fresh();
                        app.message = format!("Opened {}", path.display());
                        app.refresh();
                        app.mode = if app.spectra.is_empty() { Mode::Draw } else { Mode::Spectra };
                        app.show_any();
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
                    app.refresh();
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

    pub(crate) fn ask(&self, ctx: &Context, make: impl FnOnce() -> Option<Picked> + Send + 'static) {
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

    pub(crate) fn save(&mut self, ctx: &Context, elsewhere: bool) {
        if let (Some(path), false) = (self.engine.document_path.clone(), elsewhere) {
            self.save_to(&path);
            return;
        }
        let name = self.study_name();
        self.ask(ctx, move || {
            let dialog = rfd::FileDialog::new().add_filter("BondSmith study", &["chemz"]);
            dialog.set_file_name(name).save_file().map(Picked::Save)
        });
    }

    pub(crate) fn ask_figure(&self, ctx: &Context) {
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
        let file = self.engine.active_file_id();
        if file != self.file {
            let other = self.parked.remove(&file).unwrap_or_default();
            let mine = Parked {
                looked: std::mem::replace(&mut self.looked, other.looked),
                kept: std::mem::replace(&mut self.kept, other.kept),
                runs: std::mem::replace(&mut self.ms.runs, other.runs),
                undo2: std::mem::replace(&mut self.undo2, other.undo2),
                redo2: std::mem::replace(&mut self.redo2, other.redo2),
            };
            self.parked.insert(self.file, mine);
            self.file = file;
            self.shown.clear();
        }
        self.files = self.engine.study_files();
        self.parked.retain(|id, _| self.files.iter().any(|f| f.id == *id));
        self.compounds = self.engine.study_state("").compounds;
        self.spectra = self.engine.list_compound_spectra(None).unwrap_or_default();
        let ids: BTreeSet<&String> = self.spectra.iter().map(|s| &s.id).collect();
        self.shown.retain(|id| ids.contains(id));
    }

    /// The 2D spectra of this compound that were looked at.
    pub(crate) fn sessions2(&mut self) -> Vec<Arc<Loaded2DSession>> {
        let now = if self.two { self.session2() } else { None };
        let on_screen = self.current.as_ref().filter(|_| self.two);
        let old = self.kept.iter().filter(|(id, _)| Some(*id) != on_screen);
        let old = old.filter(|(id, _)| self.spectra.iter().any(|s| s.id == **id)).map(|(_, s)| s.clone());
        old.chain(now).collect()
    }

    pub(crate) fn keep_look(&mut self) {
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

    /// Go to another workspace.
    pub fn go(&mut self, mode: Mode) {
        if mode == Mode::Home && self.mode != Mode::Home {
            self.before_home = self.mode;
        }
        self.mode = mode;
        self.hand = view1d::Hand::default();
        // There is no bar with tools in Assign, so none stays in hand unseen.
        if mode == Mode::Assign {
            self.tool = Tool::Zoom;
        }
        // Only 1D spectra are assigned.
        if mode == Mode::Assign && (self.current.is_none() || self.two || self.lcms) {
            let one = self.spectra.iter().find(|s| s.dimension == "1d").map(|s| s.id.clone());
            if let Some(id) = one {
                self.show_spectrum(&id);
            }
        }
    }

    /// Whether the study has anything in it.
    #[must_use]
    pub fn something(&self) -> bool {
        self.current.is_some()
            || self.has_structure()
            || self.compounds.len() > 1
            || self.engine.document_path.is_some()
    }

    #[must_use]
    pub(crate) fn dirty(&self) -> bool {
        // While work is done the engine is elsewhere.
        if self.working().is_some() {
            self.files.iter().any(|f| f.active && f.dirty)
        } else {
            self.engine.is_dirty() && self.something()
        }
    }

    pub(crate) fn has_earlier(&self) -> bool {
        !self.earlier.is_empty()
    }

    /// After a change of study or compound: a spectrum of it, if there is one.
    pub(crate) fn show_any(&mut self) {
        if self.current.is_some() {
            return;
        }
        (self.two, self.lcms) = (false, false);
        self.contours.stale();
        let assigning = self.mode == Mode::Assign;
        let mut all = self.spectra.iter().filter(|s| !assigning || s.dimension == "1d");
        match all.next().map(|s| s.id.clone()) {
            Some(id) => self.show_spectrum(&id),
            None => self.refresh(),
        }
    }

    /// Show a spectrum of the list.
    pub fn select(&mut self, id: &str) {
        let one = self.spectra.iter().any(|s| s.id == id && s.dimension == "1d");
        if self.mode != Mode::Assign || !one {
            self.mode = Mode::Spectra;
        }
        self.show_spectrum(id);
    }

    fn show_spectrum(&mut self, id: &str) {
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
            (self.two, self.lcms) = (false, false);
            if let Some(next) = self.spectra.first().map(|s| s.id.clone()) {
                self.show_spectrum(&next);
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
        self.traces =
            if ones > usize::from(!self.two) { self.engine.get_study_1d_traces(1 << 15) } else { Vec::new() };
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
    pub fn work2(
        &mut self,
        what: &str,
        call: impl FnOnce(&EngineCore) -> Result<(), String> + Send + 'static,
    ) {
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
                let f2 =
                    pipeline.estimate_f2_phase(raw, &s.recipe).map_err(|e| e.to_string())?.ok_or(none)?;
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

    /// A spectrum is on screen, or would be if there were one.
    fn on_spectrum(&self) -> bool {
        matches!(self.mode, Mode::Spectra | Mode::Assign)
    }

    pub(crate) fn can_undo(&self) -> bool {
        if self.lcms && self.on_spectrum() {
            return false;
        }
        if self.two && self.on_spectrum() {
            self.undo2.iter().any(|(id, _)| Some(id) == self.current.as_ref())
        } else {
            !self.engine.undo_stack.is_empty() || !self.engine.study_undo_stack.is_empty()
        }
    }

    pub(crate) fn can_redo(&self) -> bool {
        if self.lcms && self.on_spectrum() {
            return false;
        }
        if self.two && self.on_spectrum() {
            self.redo2.iter().any(|(id, _)| Some(id) == self.current.as_ref())
        } else {
            !self.engine.redo_stack.is_empty() || !self.engine.study_redo_stack.is_empty()
        }
    }

    pub fn step(&mut self, back: bool) {
        if self.working().is_some() || (self.lcms && self.on_spectrum()) {
            return;
        }
        if !self.two || !self.on_spectrum() {
            let receipt = self.act(|e| if back { e.undo() } else { e.redo() });
            if let Some(r) = receipt {
                self.message = r.message;
            }
            self.show_any();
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

    pub(crate) fn remove_from(&mut self, id: &str, compound: &str) {
        self.act(|e| e.remove_spectrum(id, compound));
        self.show_any();
    }

    /// Carry out a line of processing commands, such as `lb 0.3; efp; apk`.
    pub fn command_line(&mut self, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() || self.working().is_some() {
            return;
        }
        if !self.two {
            let done = self.act(|e| {
                // All of the line is one step to undo.
                let before = e.undo_stack.len();
                let result = exec_spectroscopy_cli(e, &text, None);
                e.undo_stack.truncate((before + 1).min(e.undo_stack.len()));
                result
            });
            self.told(done);
            return;
        }
        let (Some(id), Some(s)) = (self.current.clone(), self.session2()) else { return };
        let before = State2::of(&s);
        self.work("Processing", move |engine| {
            let result = exec_spectroscopy_cli(engine, &text, None);
            Box::new(move |app| {
                let done = app.changed2(id, before, result);
                app.forms.phase2 = None;
                app.told(done);
            })
        });
    }

    fn told(&mut self, done: Option<SpectroscopyCliResultDto>) {
        match done {
            Some(r) if r.ok => self.message = r.summary,
            Some(r) => self.error = Some(r.summary),
            None => {}
        }
    }

    // ---- The window ---------------------------------------------------------------------------

    fn keys(&mut self, ctx: &Context) {
        self.command_keys(ctx);
        let hit = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if self.mode == Mode::Draw && !ctx.egui_wants_keyboard_input() && hit(Key::Home) {
            self.sketch.look = None;
        }
        if ctx.egui_wants_keyboard_input() || self.current.is_none() || !self.on_spectrum() {
            return;
        }
        if self.lcms {
            self.run_keys(hit);
            return;
        }
        if self.mode == Mode::Spectra
            && let Some(tool) = self.tool_of_key(ctx)
        {
            self.take(tool);
        }
        if hit(Key::Colon) || hit(Key::Slash) {
            self.to_command = true;
        }
        if hit(Key::Home) {
            self.mark_view();
            self.whole();
        }
        if hit(Key::Backspace) {
            self.back();
        }
        if hit(Key::Escape) {
            self.hand = view1d::Hand::default();
        }
    }

    /// Take a tool in hand, and show the panel that goes with it.
    pub fn take(&mut self, tool: Tool) {
        self.tool = tool;
        self.hand = view1d::Hand::default();
        match tool {
            Tool::Phase | Tool::Baseline | Tool::Reference => self.scroll_to = Some(Tab::Process),
            Tool::Peaks => self.scroll_to = Some(Tab::Peaks),
            Tool::Integrals | Tool::Multiplets => self.scroll_to = Some(Tab::Multiplets),
            Tool::Fit => self.scroll_to = Some(Tab::Analyze),
            Tool::Zoom | Tool::Pan | Tool::Measure => {}
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        self.report_window(ctx);
        self.solid_window(ctx);
        self.series_window(ctx);
        self.batch_window(ctx);
        self.case_window(ctx);
        self.amounts_window(ctx);
        self.adducts_window(ctx);
        self.lookup_window(ctx);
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
                        let kind =
                            if f.dimension == "2d" { format!("{} {kind}", f.experiment) } else { kind };
                        theme::check(ui, on, format!("{}   {kind}   {name}", f.folder_name));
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
        } else if closing && (self.dirty() || self.engine.has_other_dirty_files()) && !self.close_now {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = Some(Leaving::Window);
        }
        if let Some(what) = self.leaving {
            let unsaved: Vec<&StudyFileDto> = self
                .files
                .iter()
                .filter(|f| f.dirty && (what == Leaving::Window || what == Leaving::Study(f.id)))
                .collect();
            let names: Vec<String> = unsaved.iter().map(|f| f.name.clone()).collect();
            let first = unsaved.first().map(|f| f.id);
            egui::Modal::new("leaving".into()).show(ctx, |ui| {
                ui.heading("Close without saving?");
                ui.label(format!("There are changes that are not in a file: {}.", names.join(", ")));
                ui.horizontal(|ui| {
                    if theme::main_button(ui, "Save...").clicked() {
                        self.leaving = None;
                        if let Some(id) = first {
                            self.pick_study(id);
                        }
                        self.save(ctx, false);
                    }
                    if ui.button("Cancel").clicked() {
                        self.leaving = None;
                    }
                    if ui.button("Close without Saving").clicked() {
                        self.leaving = None;
                        if let Leaving::Study(id) = what {
                            self.close_study(id);
                        } else {
                            self.close_now = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                });
            });
        }
    }

    /// One frame of the whole window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.colors(&ctx);
        self.collect(std::time::Duration::ZERO);
        while let Ok(picked) = self.picked.try_recv() {
            match picked {
                Picked::Open(paths) => self.open_paths(&paths),
                Picked::Save(path) => self.save_to(&path),
                Picked::Figure(path) => self.export_figure(&path),
                Picked::Structure(path) => self.export_structure(&path),
                Picked::Racemate(path) => self.ms.chiral.racemate = Some(path),
                Picked::Batch(path) => self.read_batch(&path),
                Picked::Solid(path) => self.save_xyz(&path),
                Picked::Report(make, path) => self.make_report(make, &path),
                Picked::Pictures(paths) => self.attach_files(&paths),
            }
        }
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        // Pictures are for the copilot; the rest is opened.
        let picture = |p: &PathBuf| {
            let end = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            matches!(end.as_str(), "png" | "jpg" | "jpeg" | "webp")
        };
        let asking = self.copilot.beside || self.mode == Mode::Ai;
        let (pictures, others): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| asking && picture(p));
        self.attach_files(&pictures);
        self.open_paths(&others);
        self.hear_copilot();
        let free = self.working().is_none();
        if self.close_after && free {
            self.close_after = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if free
            && self.choice.is_none()
            && self.leaving.is_none()
            && self.palette.is_none()
            && self.inserting.is_none()
            && self.report.is_none()
            && self.solid.is_none()
            && self.series.is_none()
            && self.batch.is_none()
            && self.case.is_none()
            && self.amounts.is_none()
            && self.adducts.is_none()
            && self.lookup.is_none()
        {
            self.keys(&ctx);
        }

        let bar = egui::Frame::new().fill(theme::chrome());
        let pad = |x: i8, y: i8| egui::Margin::symmetric(x, y);
        egui::Panel::top("menus").frame(bar.inner_margin(pad(6, 1))).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.menus(ui));
        });
        egui::Panel::top("title").exact_size(40.0).frame(bar.inner_margin(pad(10, 0))).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.title_bar(ui));
        });
        egui::Panel::bottom("status").exact_size(24.0).frame(bar.inner_margin(pad(10, 0))).show(ui, |ui| {
            self.status_bar(ui, free);
        });
        let panel = egui::Frame::new().fill(theme::panel());
        if self.mode == Mode::Home {
            let nav = egui::Panel::left("nav").exact_size(224.0).resizable(false);
            nav.frame(panel.inner_margin(pad(12, 16))).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| self.home_nav(ui));
            });
        } else if self.show_tree && self.mode != Mode::Ai {
            let tree = egui::Panel::left("tree").default_size(224.0).size_range(190.0..=420.0);
            tree.frame(panel.inner_margin(pad(8, 9))).show(ui, |ui| {
                ui.add_enabled_ui(free, |ui| self.tree(ui));
            });
        }
        if self.copilot.beside && !matches!(self.mode, Mode::Home | Mode::Ai) {
            let side = egui::Panel::right("copilot").default_size(400.0).size_range(320.0..=640.0);
            side.frame(panel.inner_margin(pad(12, 8))).show(ui, |ui| self.copilot(ui, free, true));
        }
        // Assigning takes all the width, as in the desktop program.
        if self.show_inspector && matches!(self.mode, Mode::Draw | Mode::Spectra) {
            let side = egui::Panel::right("inspector").default_size(292.0).size_range(270.0..=560.0);
            side.frame(panel.inner_margin(egui::Margin { left: 12, right: 4, top: 10, bottom: 0 })).show(
                ui,
                |ui| {
                    ui.add_enabled_ui(free, |ui| match self.mode {
                        Mode::Draw => self.structure_panel(ui),
                        _ => self.inspector(ui),
                    });
                },
            );
        }
        let white = egui::Frame::new().fill(theme::raised());
        egui::CentralPanel::default().frame(white).show(ui, |ui| match self.mode {
            Mode::Home => {
                ui.add_enabled_ui(free, |ui| self.home(ui));
            }
            Mode::Draw => self.draw_space(ui, free),
            Mode::Spectra => self.spectra_space(ui, free),
            Mode::Assign => self.assign_space(ui, free),
            Mode::Ai => self.copilot_space(ui, free),
        });
        self.error_note(&ctx);
        self.typing_windows(&ctx);
        self.dialogs(&ctx);
    }
}

impl BondSmith {
    /// What went wrong, at the top right until it is closed.
    fn error_note(&mut self, ctx: &Context) {
        let Some(error) = self.error.clone() else { return };
        let area = egui::Area::new("error".into()).anchor(egui::Align2::RIGHT_TOP, vec2(-16.0, 78.0));
        area.order(egui::Order::Foreground).show(ctx, |ui| {
            let frame = egui::Frame::popup(ui.style())
                .stroke(egui::Stroke::new(1.0, theme::primary()))
                .corner_radius(9);
            frame.inner_margin(12.0).show(ui, |ui| {
                ui.set_max_width(400.0);
                ui.horizontal_top(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, theme::primary());
                    ui.allocate_ui(vec2(330.0, 0.0), |ui| {
                        ui.add(
                            egui::Label::new(theme::Face::Regular.text(error, 12.0, theme::text())).wrap(),
                        );
                    });
                    if theme::icon_button(ui, crate::icons::CLOSE, "Close", vec2(20.0, 20.0), false).clicked()
                    {
                        self.error = None;
                    }
                });
            });
        });
    }

    /// Settings of the window from the last time.
    pub fn remember(&mut self, storage: Option<&dyn eframe::Storage>) {
        if storage.and_then(|s| s.get_string(START)).as_deref() == Some("false") {
            self.start_at_home = false;
            self.mode = Mode::Draw;
        }
        if let Some(chats) = storage.and_then(|s| s.get_string(CHATS)) {
            self.copilot.remember(&chats);
        }
        self.dark = storage.and_then(|s| s.get_string(THEME)).and_then(|t| match t.as_str() {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        });
    }

    /// The colors that are wanted now.
    fn colors(&mut self, ctx: &Context) {
        let dark = self.dark.unwrap_or_else(|| ctx.system_theme() == Some(egui::Theme::Dark));
        if dark != theme::is_dark() {
            theme::look(ctx, dark);
            self.contours.stale();
        }
    }
}

/// Name of the setting for what is shown first.
const START: &str = "show-home-on-startup";
/// Name of the setting for the colors.
const THEME: &str = "theme";
/// Name of the setting for the chats with the copilot, by study.
const CHATS: &str = "copilot-chats";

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
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(START, self.start_at_home.to_string());
        let theme = match self.dark {
            Some(true) => "dark",
            Some(false) => "light",
            None => "system",
        };
        storage.set_string(THEME, theme.into());
        storage.set_string(CHATS, self.copilot.to_keep());
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
        if self.working().is_some() {
            return;
        }
        let star = if self.dirty() { "*" } else { "" };
        let title = if self.something() {
            format!("{star}{}: BondSmith", self.study_name())
        } else {
            "BondSmith".into()
        };
        if title != self.title {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}
