//! LC-MS: the chromatogram above, and below it the mass spectrum at the time that was picked.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use bondsmith_engine::v05_dto::{
    ExtractEicRequestDto, HrmsMatchReportDto, MatchHrmsRequestDto, MzmlSummaryDto,
};
use bondsmith_engine::v05_engine::{
    LoadedMzmlSession, V05SessionState, attach_mzml_summary_to_engine, ms_extract_eic_impl,
    ms_load_mzml_from_blob_impl, ms_load_mzml_impl, ms_match_hrms_envelope_impl,
};
use egui::{
    Align2, Color32, CursorIcon, FontId, Key, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use spectra_io::indexed_mzml::IndexedMzmlReader;
use spectra_io::mzml::{
    ChromatogramPeak, ChromatogramTrace, IsotopePeakMatch, MsSpectrum, MzmlRun, Polarity,
    SpectrumRepresentation,
};

use crate::app::BondSmith;
use crate::scale::ticks;
use crate::theme::{self, heading, main_button, small};

/// Bins for a mean spectrum, narrow enough to keep accurate masses apart.
const BIN_DA: f64 = 0.002;

pub const ADDUCTS: [&str; 6] = ["M+H", "M+Na", "M+K", "M+2H", "M-H", "M+Cl"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grip {
    #[default]
    Zoom,
    Average,
    Extract,
}

impl Grip {
    const ALL: [(Self, &str); 3] =
        [(Self::Zoom, "Zoom"), (Self::Average, "Average"), (Self::Extract, "Extract ion")];

    #[must_use]
    pub fn hint(self) -> &'static str {
        match self {
            Self::Zoom => {
                "Click the chromatogram to see the spectrum at that time. Drag in either to zoom in, double-click for all. Left and right: next scan."
            }
            Self::Average => "Drag across a peak of the chromatogram to see its mean spectrum.",
            Self::Extract => "Click a peak of the mass spectrum to see when this ion comes.",
        }
    }
}

/// Which chromatogram is drawn in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Total,
    Highest,
    Light(usize),
}

/// The chromatogram of one ion.
#[derive(Debug, Clone)]
pub struct Ion {
    pub label: String,
    pub trace: ChromatogramTrace,
    pub peak: Option<ChromatogramPeak>,
}

/// The mass spectrum on screen.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    /// Minutes; both the same for a single scan.
    pub time: (f64, f64),
    pub level: u8,
    pub precursor: Option<f64>,
    pub mz: Vec<f64>,
    pub heights: Vec<f64>,
    /// A continuous line, not one value for each ion.
    pub line: bool,
}

impl Seen {
    fn of(s: &MsSpectrum) -> Self {
        Self {
            time: (s.retention_time_min, s.retention_time_min),
            level: s.ms_level,
            precursor: s.precursor_mz,
            mz: s.mz.clone(),
            heights: s.intensities.clone(),
            line: s.representation == SpectrumRepresentation::Profile,
        }
    }
    pub(crate) fn is_mean(&self) -> bool {
        self.time.0 < self.time.1
    }
    /// The highest places within these bounds, highest first.
    fn tops(&self, (lo, hi): (f64, f64)) -> Vec<usize> {
        let h = &self.heights;
        let top =
            |i: usize| !self.line || ((i == 0 || h[i] >= h[i - 1]) && (i + 1 == h.len() || h[i] > h[i + 1]));
        let inside = |i: &usize| self.mz[*i] >= lo && self.mz[*i] <= hi && h[*i] > 0.0 && top(*i);
        let mut all: Vec<usize> = (0..self.mz.len().min(h.len())).filter(inside).collect();
        all.sort_by(|a, b| h[*b].total_cmp(&h[*a]));
        all
    }
}

/// An LC-MS run with how one looks at it.
#[derive(Debug)]
pub struct Run {
    pub summary: MzmlSummaryDto,
    pub(crate) session: LoadedMzmlSession,
    pub base: Base,
    pub time: (f64, f64),
    pub mz: (f64, f64),
    pub seen: Seen,
    pub ions: Vec<Ion>,
    pub report: Option<HrmsMatchReportDto>,
    pub found: crate::chiral::Found,
    /// Where the two pictures are.
    pub panes: Option<(Pane, Pane)>,
}

impl Run {
    fn new(summary: MzmlSummaryDto, session: LoadedMzmlSession) -> Self {
        let mut run = Self {
            time: (0.0, 1.0),
            mz: (0.0, 1.0),
            base: Base::Total,
            seen: Seen::of(&summary.apex_spectrum),
            ions: Vec::new(),
            report: None,
            found: crate::chiral::Found::default(),
            panes: None,
            summary,
            session,
        };
        run.time = run.all_time();
        run.mz = run.all_mz();
        run
    }
    fn all_time(&self) -> (f64, f64) {
        let mut ends = (self.summary.rt_min_start, self.summary.rt_min_end);
        for t in &self.summary.uv_dad_traces {
            ends.0 = ends.0.min(t.rt_min.first().copied().unwrap_or(ends.0));
            ends.1 = ends.1.max(t.rt_min.last().copied().unwrap_or(ends.1));
        }
        (ends.0, ends.1.max(ends.0 + 0.01))
    }
    fn all_mz(&self) -> (f64, f64) {
        let (lo, hi) = (self.summary.mz_min, self.summary.mz_max);
        let room = ((hi - lo) * 0.04).max(1.0);
        ((lo - room).max(0.0), hi + room)
    }
    /// All scans are in memory.
    fn at_hand(&self) -> bool {
        self.session.run.spectra.len() >= self.session.total_spectrum_count
    }
    fn times(&self) -> &[f64] {
        &self.summary.tic.rt_min
    }
    pub(crate) fn trace(&self) -> (&[f64], &[f64], String) {
        match self.base {
            Base::Light(i) if i < self.summary.uv_dad_traces.len() => {
                let t = &self.summary.uv_dad_traces[i];
                (&t.rt_min, &t.absorbance_mau, light_name(t.wavelength_nm, &t.id))
            }
            Base::Highest => (&self.summary.bpc.rt_min, &self.summary.bpc.intensities, "Base peak".into()),
            _ => (&self.summary.tic.rt_min, &self.summary.tic.intensities, "Total ion current".into()),
        }
    }
}

fn light_name(nm: Option<f64>, id: &str) -> String {
    nm.map_or_else(|| id.to_owned(), |nm| format!("UV {nm:.0} nm"))
}

/// What the panel keeps between spectra.
#[derive(Debug)]
pub struct Ms {
    pub grip: Grip,
    pub runs: BTreeMap<String, Run>,
    pub mz: String,
    pub ppm: f64,
    pub formula: String,
    pub adduct: String,
    pub chiral: crate::chiral::Chiral,
    drag: Option<(bool, f64)>,
}

impl Default for Ms {
    fn default() -> Self {
        Self {
            grip: Grip::Zoom,
            runs: BTreeMap::new(),
            mz: String::new(),
            ppm: 10.0,
            formula: String::new(),
            adduct: "M+H".into(),
            chiral: crate::chiral::Chiral::default(),
            drag: None,
        }
    }
}

/// One picture: a range from left to right, and heights from zero.
#[derive(Debug, Clone, Copy)]
pub struct Pane {
    pub rect: Rect,
    pub range: (f64, f64),
    top: f64,
}

#[allow(clippy::cast_possible_truncation)]
impl Pane {
    #[must_use]
    pub fn x(&self, v: f64) -> f32 {
        let part = (v - self.range.0) / (self.range.1 - self.range.0);
        self.rect.left() + part as f32 * self.rect.width()
    }
    #[must_use]
    pub fn value(&self, x: f32) -> f64 {
        let part = f64::from((x - self.rect.left()) / self.rect.width()).clamp(0.0, 1.0);
        self.range.0 + part * (self.range.1 - self.range.0)
    }
    #[must_use]
    pub fn y(&self, v: f64) -> f32 {
        // Room above for the numbers on the peaks.
        self.rect.bottom() - (v / self.top) as f32 * (self.rect.height() - 34.0)
    }
}

/// The highest value within the range, or 1 if there is none.
fn highest(x: &[f64], y: &[f64], (lo, hi): (f64, f64)) -> f64 {
    let inside = x.iter().zip(y).filter(|(x, _)| **x >= lo && **x <= hi).map(|(_, y)| *y);
    let top = inside.filter(|v| v.is_finite()).fold(0.0, f64::max);
    if top > 0.0 { top } else { 1.0 }
}

/// A line through points in order of x, with no more of them than can be seen.
fn curve(x: &[f64], y: &[f64], pane: &Pane) -> Vec<Pos2> {
    let (lo, hi) = pane.range;
    let from = x.partition_point(|v| *v < lo).saturating_sub(1);
    let to = (x.partition_point(|v| *v <= hi) + 1).min(x.len()).min(y.len());
    let mut line: Vec<Pos2> = Vec::new();
    // For each column of the screen: first, lowest, highest, last.
    let mut column: Option<(f32, [f32; 4])> = None;
    let put = |line: &mut Vec<Pos2>, (x, [a, lo, hi, b]): (f32, [f32; 4])| {
        line.push(pos2(x, a));
        if lo < hi {
            line.extend([pos2(x, lo), pos2(x, hi), pos2(x, b)]);
        }
    };
    for i in from..to.max(from) {
        let (px, py) = (pane.x(x[i]), pane.y(y[i]));
        match &mut column {
            Some((at, [_, lo, hi, last])) if (px - *at).abs() < 0.5 => {
                (*lo, *hi, *last) = (lo.min(py), hi.max(py), py);
            }
            _ => {
                if let Some(done) = column.replace((px, [py; 4])) {
                    put(&mut line, done);
                }
            }
        }
    }
    if let Some(done) = column {
        put(&mut line, done);
    }
    line
}

fn axes(p: &Painter, pane: &Pane, title: &str, unit: &str) {
    let r = pane.rect;
    let font = FontId::proportional(11.0);
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, theme::gray()));
    let marks = ticks(pane.range.0, pane.range.1, f64::from(r.width()) / 90.0);
    for v in &marks.major {
        let x = pane.x(*v);
        p.line_segment([pos2(x, r.bottom()), pos2(x, r.bottom() + 5.0)], Stroke::new(1.0, theme::gray()));
        let text = format!("{v:.*}", marks.decimals);
        p.text(pos2(x, r.bottom() + 6.0), Align2::CENTER_TOP, text, font.clone(), theme::text());
    }
    for v in &marks.minor {
        let x = pane.x(*v);
        p.line_segment([pos2(x, r.bottom()), pos2(x, r.bottom() + 3.0)], Stroke::new(1.0, theme::gray()));
    }
    p.text(pos2(r.center().x, r.bottom() + 20.0), Align2::CENTER_TOP, unit, font.clone(), theme::gray());
    for part in [0.0, 0.5, 1.0] {
        let y = pane.y(part * pane.top);
        p.line_segment([pos2(r.left() - 4.0, y), pos2(r.left(), y)], Stroke::new(1.0, theme::gray()));
        p.text(
            pos2(r.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", part * 100.0),
            font.clone(),
            theme::gray(),
        );
    }
    p.text(r.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), theme::text());
    let top = format!("100% = {:.2e}", pane.top);
    p.text(r.right_top() + vec2(-4.0, 2.0), Align2::RIGHT_TOP, top, font, theme::gray());
}

/// The scans between two times. Of a large file only the needed part is read.
pub(crate) fn scans(session: &LoadedMzmlSession, lo: f64, hi: f64) -> Result<Arc<MzmlRun>, String> {
    if session.run.spectra.len() >= session.total_spectrum_count {
        return Ok(session.run.clone());
    }
    let mut reader = IndexedMzmlReader::open(&session.source_path).map_err(|e| e.to_string())?;
    let found: Result<Vec<MsSpectrum>, _> = reader.stream_spectra_in_rt_range(lo * 60.0, hi * 60.0).collect();
    let mut part = (*session.run).clone();
    part.spectra = found.map_err(|e| e.to_string())?;
    Ok(Arc::new(part))
}

pub(crate) fn in_engine(v05: &V05SessionState, session: &LoadedMzmlSession) -> Result<(), String> {
    v05.inner.lock().map_err(|e| e.to_string())?.active_mzml = Some(session.clone());
    Ok(())
}

impl BondSmith {
    pub(crate) fn open_mzml(&mut self, path: &Path) {
        let path = path.to_owned();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.work(format!("Opening {name}"), move |engine| {
            let v05 = engine.v05_session();
            let result = ms_load_mzml_impl(&path.to_string_lossy(), &v05).and_then(|mut summary| {
                // Instruments often give every run the same name.
                let taken = |id: &str| {
                    let all = engine.list_compound_spectra(None).unwrap_or_default();
                    all.iter().any(|s| s.id == id && s.source_path.as_deref() != Some(&summary.loaded_path))
                };
                let (first, mut n) = (summary.id.clone(), 2);
                let mut id = first.clone();
                while taken(&id) {
                    id = format!("{first}-{n}");
                    n += 1;
                }
                summary.id = id;
                attach_mzml_summary_to_engine(engine, &summary);
                let id = engine.active_extra_spectrum_id.clone().unwrap_or_else(|| summary.id.clone());
                let session = v05.inner.lock().map_err(|e| e.to_string())?.active_mzml.clone();
                Ok((id, Run::new(summary, session.ok_or("the run is not there")?)))
            });
            Box::new(move |app| match result {
                Err(e) => app.error = Some(format!("{} could not be opened: {e}", path.display())),
                Ok((id, run)) => {
                    app.ms.runs.insert(id.clone(), run);
                    app.reload_list();
                    app.select(&id);
                    app.message = "1 opened".into();
                }
            })
        });
    }

    /// Read a run of the study again: from the study itself, or else from its file.
    pub(crate) fn read_run(&mut self, id: &str) {
        let Some(r) = self.engine.extra_spectra.iter().find(|r| r.id == id) else { return };
        let path = r.source_path.clone().filter(|p| !p.is_empty());
        if r.raw_2d_blob.is_none() && path.is_none() {
            return;
        }
        let (id, name) = (id.to_owned(), r.name.clone());
        self.work(format!("Opening {name}"), move |engine| {
            let v05 = engine.v05_session();
            let kept = engine.extra_spectra.iter().find(|r| r.id == id).and_then(|r| r.raw_2d_blob.as_ref());
            let summary = match (kept, path) {
                (Some(blob), _) => ms_load_mzml_from_blob_impl(blob, &v05),
                (None, Some(path)) => ms_load_mzml_impl(&path, &v05),
                (None, None) => Err("it has no data".into()),
            };
            let result = summary.and_then(|summary| {
                let session = v05.inner.lock().map_err(|e| e.to_string())?.active_mzml.clone();
                Ok(Run::new(summary, session.ok_or("the run is not there")?))
            });
            Box::new(move |app| match result {
                Err(e) => app.error = Some(format!("{name} could not be opened: {e}")),
                Ok(run) => {
                    app.ms.runs.insert(id, run);
                }
            })
        });
    }

    #[must_use]
    pub fn run(&self) -> Option<&Run> {
        self.ms.runs.get(self.current.as_ref()?).filter(|_| self.lcms)
    }

    fn run_mut(&mut self) -> Option<&mut Run> {
        self.ms.runs.get_mut(self.current.as_ref()?)
    }

    /// Show the spectrum at this time, or the mean between two.
    pub fn look_at(&mut self, a: f64, b: f64) {
        let Some(run) = self.run_mut() else { return };
        let (lo, hi) = (a.min(b), a.max(b));
        let times = run.times();
        let i = times.partition_point(|t| *t < lo);
        // For a single scan, its neighbors too, so that the nearest is among them.
        let from = if lo < hi { lo } else { times.get(i.saturating_sub(2)).copied().unwrap_or(lo) };
        let to = if lo < hi { hi } else { times.get(i + 1).or(times.last()).copied().unwrap_or(hi).max(lo) };
        let read = move |session: &LoadedMzmlSession| -> Result<Seen, String> {
            let part = scans(session, from, to)?;
            if lo < hi {
                let (mz, heights): (Vec<f64>, Vec<f64>) =
                    part.average_ms1_window(lo, hi, BIN_DA).into_iter().unzip();
                if mz.is_empty() {
                    return Err("There is no scan in that time.".into());
                }
                let line = part
                    .ms1_spectra()
                    .next()
                    .is_some_and(|s| s.representation == SpectrumRepresentation::Profile);
                Ok(Seen { time: (lo, hi), level: 1, precursor: None, mz, heights, line })
            } else {
                part.ms1_at_rt(lo).map(Seen::of).ok_or_else(|| "There is no scan at that time.".into())
            }
        };
        if run.at_hand() {
            let seen = read(&run.session);
            run.report = None;
            match seen {
                Ok(seen) => run.seen = seen,
                Err(e) => self.message = e,
            }
            return;
        }
        let (session, Some(id)) = (run.session.clone(), self.current.clone()) else { return };
        self.work("Reading the spectrum", move |_| {
            let seen = read(&session);
            Box::new(move |app| match (seen, app.ms.runs.get_mut(&id)) {
                (Ok(seen), Some(run)) => (run.seen, run.report) = (seen, None),
                (Err(e), _) => app.error = Some(e),
                _ => {}
            })
        });
    }

    /// The next or previous scan.
    fn next_scan(&mut self, forward: bool) {
        let Some(run) = self.run() else { return };
        let (times, now) = (run.times(), run.seen.time);
        let to = if forward {
            times.get(times.partition_point(|t| *t <= now.1 + 1e-9))
        } else {
            times.partition_point(|t| *t < now.0 - 1e-9).checked_sub(1).and_then(|i| times.get(i))
        };
        if let Some(t) = to.copied() {
            self.look_at(t, t);
        }
    }

    /// Add the chromatogram of an ion.
    pub fn extract(&mut self, mz: f64, label: &str) {
        let Some(run) = self.run() else { return };
        let (session, ppm) = (run.session.clone(), self.ms.ppm);
        let (Some(id), label) = (self.current.clone(), label.to_owned()) else { return };
        self.work("Extracting the ion", move |engine| {
            let v05 = engine.v05_session();
            let request = ExtractEicRequestDto {
                target_mz: mz,
                tolerance_ppm: Some(ppm),
                tolerance_da: None,
                ms_level: None,
                polarity: None,
            };
            let found = in_engine(&v05, &session).and_then(|()| ms_extract_eic_impl(&request, &v05));
            Box::new(move |app| match (found, app.ms.runs.get_mut(&id)) {
                (Ok(found), Some(run)) => {
                    if found.trace.apex_rt_min.is_none() {
                        app.message = format!("There is no ion at m/z {mz:.4} \u{b1} {ppm} ppm");
                        return;
                    }
                    run.ions.retain(|i| i.label != label);
                    run.ions.push(Ion { label, trace: found.trace, peak: found.main_peak });
                }
                (Err(e), _) => app.error = Some(e),
                _ => {}
            })
        });
    }

    /// Compare the spectrum on screen with what the formula should give.
    pub fn check_formula(&mut self) {
        let formula = match self.ms.formula.trim() {
            "" => self.engine.properties.formula.clone(),
            f => f.to_owned(),
        };
        let Some(run) = self.run() else { return };
        let (session, time, mean) = (run.session.clone(), run.seen.time, run.seen.is_mean());
        let request = MatchHrmsRequestDto {
            formula: Some(formula),
            adduct: Some(self.ms.adduct.clone()),
            theoretical_peaks: None,
            tolerance_ppm: Some(self.ms.ppm),
            rt_min: (!mean).then_some(time.0),
            rt_window: mean.then_some([time.0, time.1]),
            scan_index: None,
        };
        let Some(id) = self.current.clone() else { return };
        self.work("Comparing", move |engine| {
            let v05 = engine.v05_session();
            let found =
                in_engine(&v05, &session).and_then(|()| ms_match_hrms_envelope_impl(&request, None, &v05));
            Box::new(move |app| match (found, app.ms.runs.get_mut(&id)) {
                (Ok(found), Some(run)) => {
                    let all = found.peak_matches.iter().map(|m| m.theoretical_mz);
                    let (lo, hi) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
                    if lo < hi {
                        run.mz = (lo - 1.5, hi + 1.5);
                    }
                    run.report = Some(found);
                }
                (Err(e), _) => app.error = Some(e),
                _ => {}
            })
        });
    }

    pub(crate) fn grips(&mut self, ui: &mut Ui) {
        for (grip, name) in Grip::ALL {
            if theme::toggle(ui, name, self.ms.grip == grip).on_hover_text(grip.hint()).clicked() {
                self.ms.grip = grip;
            }
        }
        ui.separator();
        if ui.button("Whole").on_hover_text("All of both pictures (Home)").clicked() {
            self.whole_run();
        }
        if ui.button("<").on_hover_text("Previous scan (left arrow)").clicked() {
            self.next_scan(false);
        }
        if ui.button(">").on_hover_text("Next scan (right arrow)").clicked() {
            self.next_scan(true);
        }
    }

    pub(crate) fn whole_run(&mut self) {
        if let Some(run) = self.run_mut() {
            (run.time, run.mz) = (run.all_time(), run.all_mz());
        }
    }

    pub(crate) fn run_keys(&mut self, hit: impl Fn(Key) -> bool) {
        if hit(Key::Home) {
            self.whole_run();
        } else if hit(Key::ArrowLeft) {
            self.next_scan(false);
        } else if hit(Key::ArrowRight) {
            self.next_scan(true);
        }
    }

    pub(crate) fn show_run(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let Some(id) = self.current.clone() else { return };
        let Some(mut run) = self.ms.runs.remove(&id) else {
            let path = self.spectra.iter().find(|s| s.id == id).and_then(|s| s.source_path.clone());
            let text = match path {
                Some(p) => format!(
                    "The data of this run is not in the study, but in the file\n{p}\nwhich could not be read."
                ),
                None => {
                    "The data of this run is not in the study.\nOpen its .mzML file again to see it.".into()
                }
            };
            ui.painter().text(
                all.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.0),
                theme::gray(),
            );
            return;
        };
        let middle = all.top() + all.height() * 0.45;
        let room = |top: f32, bottom: f32| {
            Rect::from_min_max(pos2(all.left() + 44.0, top + 6.0), pos2(all.right() - 12.0, bottom - 38.0))
        };
        let (x, y, name) = run.trace();
        let top = highest(x, y, run.time);
        let above = Pane { rect: room(all.top(), middle), range: run.time, top };
        let below = Pane {
            rect: room(middle, all.bottom()),
            range: run.mz,
            top: highest(&run.seen.mz, &run.seen.heights, run.mz),
        };
        let p = ui.painter_at(all);

        self.chromatogram(&p, &run, &above, (x, y, &name));
        spectrum(&p, &run, &below);

        let mut look = None;
        let mut extract = None;
        for (upper, pane) in [(true, above), (false, below)] {
            let r = ui.interact(pane.rect, ui.id().with(("run", upper)), Sense::click_and_drag());
            self.run_pointer(ui, &r, &pane, upper, &mut run, &mut look, &mut extract);
        }
        run.panes = Some((above, below));
        self.ms.runs.insert(id, run);
        if let Some((a, b)) = look {
            self.look_at(a, b);
        }
        if let Some(mz) = extract {
            self.extract(mz, &format!("m/z {mz:.4}"));
        }
    }

    fn chromatogram(&self, p: &Painter, run: &Run, pane: &Pane, (x, y, name): (&[f64], &[f64], &str)) {
        axes(p, pane, name, "time (min)");
        let clip = p.with_clip_rect(pane.rect.expand(1.0));
        let (a, b) = (pane.x(run.seen.time.0), pane.x(run.seen.time.1));
        let mark = theme::selection().gamma_multiply(if run.seen.is_mean() { 0.15 } else { 0.8 });
        let band = Rect::from_x_y_ranges(a..=b.max(a + 1.5), pane.rect.y_range());
        clip.rect_filled(band, 0.0, mark);
        clip.add(Shape::line(curve(x, y, pane), Stroke::new(1.2, theme::trace())));
        let most = run
            .ions
            .iter()
            .map(|i| highest(&i.trace.rt_min, &i.trace.intensities, run.time))
            .fold(0.0, f64::max);
        for (i, ion) in run.ions.iter().enumerate() {
            // On a scale of their own: they are much weaker than all ions together.
            let own = Pane { top: most.max(1e-9), ..*pane };
            let color = ion_color(i);
            clip.add(Shape::line(
                curve(&ion.trace.rt_min, &ion.trace.intensities, &own),
                Stroke::new(1.4, color),
            ));
            if let Some(t) = ion.trace.apex_rt_min.filter(|t| *t >= pane.range.0 && *t <= pane.range.1) {
                let at = pos2(pane.x(t), own.y(ion.trace.apex_intensity.unwrap_or(0.0)) - 2.0);
                clip.text(at, Align2::CENTER_BOTTOM, format!("{t:.2}"), FontId::proportional(11.0), color);
            }
        }
        if run.ions.is_empty() {
            // The times of the highest peaks.
            let inside = |i: &usize| x[*i] >= pane.range.0 && x[*i] <= pane.range.1;
            let n = x.len().min(y.len());
            let tops =
                (1..n.saturating_sub(1)).filter(inside).filter(|&i| y[i] >= y[i - 1] && y[i] > y[i + 1]);
            let mut tops: Vec<usize> = tops.filter(|&i| y[i] > 0.05 * pane.top).collect();
            tops.sort_by(|a, b| y[*b].total_cmp(&y[*a]));
            numbers(&clip, pane, tops.iter().map(|&i| (x[i], y[i], format!("{:.2}", x[i]))), 34.0, 2.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_pointer(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        pane: &Pane,
        upper: bool,
        run: &mut Run,
        look: &mut Option<(f64, f64)>,
        extract: &mut Option<f64>,
    ) {
        let p = ui.painter();
        let Some(at) = r.interact_pointer_pos().or(r.hover_pos()) else { return };
        let here = pane.value(at.x);
        let grip = self.ms.grip;
        if r.hovered() {
            ui.set_cursor_icon(CursorIcon::Crosshair);
        }
        if r.double_clicked() {
            if upper {
                run.time = run.all_time()
            } else {
                run.mz = run.all_mz()
            }
            return;
        }
        if r.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).map_or(here, |p| pane.value(p.x));
            self.ms.drag = Some((upper, from));
        }
        if let Some((_, from)) = self.ms.drag.filter(|d| d.0 == upper) {
            let band =
                Rect::from_x_y_ranges(pane.x(from.min(here))..=pane.x(from.max(here)), pane.rect.y_range());
            p.rect(
                band,
                0.0,
                theme::selection().gamma_multiply(0.12),
                Stroke::new(1.0, theme::selection()),
                StrokeKind::Inside,
            );
            if r.drag_stopped() {
                self.ms.drag = None;
                let (lo, hi) = (from.min(here), from.max(here));
                let least = if upper { 0.005 } else { 0.01 };
                if upper && grip == Grip::Average {
                    *look = Some((lo, hi));
                } else if hi - lo > least {
                    *if upper { &mut run.time } else { &mut run.mz } = (lo, hi);
                }
            }
            return;
        }
        if upper {
            if r.clicked() {
                *look = Some((here, here));
            } else if r.hovered() {
                let text = format!("{here:.2} min");
                p.text(
                    at + vec2(10.0, -10.0),
                    Align2::LEFT_BOTTOM,
                    text,
                    FontId::proportional(12.0),
                    theme::selection(),
                );
            }
            return;
        }
        // The highest of what is near the pointer.
        let near = (pane.value(at.x - 6.0), pane.value(at.x + 6.0));
        if let Some(&i) = run.seen.tops(near).first() {
            let (mz, height) = (run.seen.mz[i], run.seen.heights[i]);
            p.circle_stroke(pos2(pane.x(mz), pane.y(height)), 4.0, Stroke::new(1.5, theme::selection()));
            let text = format!("m/z {mz:.4}   {:.1}%", height / pane.top * 100.0);
            let place = pos2(at.x + 12.0, at.y.min(pane.rect.bottom() - 6.0));
            let text = p.layout_no_wrap(text, FontId::proportional(12.0), theme::selection());
            let left = place.x.min(pane.rect.right() - text.size().x - 4.0);
            let back = Rect::from_min_size(pos2(left, place.y - text.size().y), text.size());
            p.rect_filled(back.expand(2.0), 2.0, theme::paper().gamma_multiply_u8(230));
            p.galley(back.min, text, theme::selection());
            if r.clicked() && grip == Grip::Extract {
                *extract = Some(mz);
            }
        }
    }

    pub(crate) fn run_panel(&mut self, ui: &mut Ui) {
        let Some(id) = self.current.clone() else { return };
        let Some(mut run) = self.ms.runs.remove(&id) else {
            ui.label("No data");
            return;
        };
        let (mut look, mut extract, mut check, mut todo) = (None, None, false, None);
        ui.scope(|ui| {
            let s = &run.summary;
            let polarity = match s.polarity {
                Polarity::Positive => "positive, ",
                Polarity::Negative => "negative, ",
                Polarity::Unknown => "",
            };
            ui.label(small(format!(
                "{polarity}{} MS scans, {} MS/MS scans, {:.2} to {:.2} min, m/z {:.1} to {:.1}",
                s.ms1_count, s.ms2_count, s.rt_min_start, s.rt_min_end, s.mz_min, s.mz_max
            )));
            heading(ui, "Chromatogram");
            ui.horizontal_wrapped(|ui| {
                theme::choice(ui, &mut run.base, Base::Total, "Total ions");
                theme::choice(ui, &mut run.base, Base::Highest, "Base peak");
                for (i, t) in s.uv_dad_traces.iter().enumerate() {
                    theme::choice(ui, &mut run.base, Base::Light(i), &light_name(t.wavelength_nm, &t.id));
                }
            });

            heading(ui, "Chromatogram of an ion");
            ui.horizontal(|ui| {
                ui.label("m/z");
                let r = ui.add(egui::TextEdit::singleline(&mut self.ms.mz).desired_width(80.0));
                ui.label("\u{b1}");
                ui.add(egui::DragValue::new(&mut self.ms.ppm).range(0.5..=1000.0).speed(0.5).suffix(" ppm"));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button("Extract").clicked() || enter {
                    match self.ms.mz.trim().replace(',', ".").parse::<f64>() {
                        Ok(mz) if mz > 0.0 => extract = Some((mz, format!("m/z {mz:.4}"))),
                        _ => self.message = "Type an m/z first".into(),
                    }
                }
            });
            if self.has_structure() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Of the structure:");
                    let q = &self.engine.properties;
                    for (name, mz) in
                        [("M+H", q.esi_m_plus_h), ("M+Na", q.esi_m_plus_na), ("M-H", q.esi_m_minus_h)]
                    {
                        if ui.button(name).on_hover_text(format!("m/z {mz:.4}")).clicked() {
                            extract = Some((mz, format!("{name}  {mz:.4}")));
                        }
                    }
                });
            }
            let mut gone = None;
            if !run.ions.is_empty() {
                egui::Grid::new("ions").num_columns(4).striped(true).show(ui, |ui| {
                    for name in ["ion", "min", "area", ""] {
                        ui.label(small(name));
                    }
                    ui.end_row();
                    for (i, ion) in run.ions.iter().enumerate() {
                        ui.colored_label(ion_color(i), &ion.label);
                        let apex = ion.trace.apex_rt_min.unwrap_or(0.0);
                        if ui
                            .link(format!("{apex:.2}"))
                            .on_hover_text("Show the spectrum at this time")
                            .clicked()
                        {
                            look = Some(apex);
                        }
                        ui.label(ion.peak.as_ref().map_or_else(String::new, |p| format!("{:.3e}", p.area)));
                        if ui.small_button("Remove").clicked() {
                            gone = Some(i);
                        }
                        ui.end_row();
                    }
                });
                ui.label(small("Ions are drawn on a scale of their own."));
            }
            if let Some(i) = gone {
                run.ions.remove(i);
            }

            heading(ui, "Does a formula fit?");
            ui.horizontal(|ui| {
                let own = self.engine.properties.formula.clone();
                let hint = if self.has_structure() { own } else { "C9H8O4".into() };
                ui.add(egui::TextEdit::singleline(&mut self.ms.formula).desired_width(110.0).hint_text(hint));
                egui::ComboBox::from_id_salt("adduct")
                    .width(66.0)
                    .selected_text(self.ms.adduct.clone())
                    .show_ui(ui, |ui| {
                        for a in ADDUCTS {
                            ui.selectable_value(&mut self.ms.adduct, a.to_owned(), a);
                        }
                    });
                let any = self.has_structure() || !self.ms.formula.trim().is_empty();
                check = ui.add_enabled_ui(any, |ui| main_button(ui, "Compare")).inner.clicked();
            });
            ui.label(small("Compares the masses and heights of the isotopes with the spectrum shown."));
            if let Some(m) = &run.report {
                let color = if m.passed { theme::integral() } else { theme::error() };
                let verdict = if m.passed { "fits" } else { "does not fit" };
                ui.colored_label(
                    color,
                    format!(
                        "{} as {} {verdict}",
                        m.formula.as_deref().unwrap_or("?"),
                        m.adduct.as_deref().unwrap_or("?")
                    ),
                );
                ui.label(format!(
                    "{} of {} isotope peaks found, similarity {:.3}",
                    m.matched_peaks, m.total_peaks, m.isotope_cosine
                ));
                egui::Grid::new("isotopes").num_columns(4).striped(true).show(ui, |ui| {
                    for name in ["expected", "height", "found", "ppm"] {
                        ui.label(small(name));
                    }
                    ui.end_row();
                    for q in m.peak_matches.iter().filter(|q| seen_isotope(q)) {
                        ui.label(format!("{:.4}", q.theoretical_mz));
                        ui.label(format!("{:.1}%", q.theoretical_intensity));
                        ui.label(q.observed_mz.map_or_else(|| "none".into(), |v| format!("{v:.4}")));
                        ui.label(q.mass_error_ppm.map_or_else(String::new, |v| format!("{v:+.1}")));
                        ui.end_row();
                    }
                });
            }

            todo = self.chiral_panel(ui, &run.found);

            if run.summary.ms2_count > 0 && run.at_hand() {
                heading(ui, "MS/MS scans");
                let all: Vec<&MsSpectrum> = run.session.run.ms2_spectra().collect();
                let mut show = None;
                let high = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
                egui::ScrollArea::vertical().id_salt("ms2").max_height(180.0).show_rows(
                    ui,
                    high,
                    all.len(),
                    |ui, rows| {
                        for s in &all[rows] {
                            let of = s.precursor_mz.map_or_else(|| "?".into(), |m| format!("{m:.4}"));
                            let text = format!("{:.2} min   of m/z {of}", s.retention_time_min);
                            let on = run.seen.level > 1
                                && (run.seen.time.0 - s.retention_time_min).abs() < 1e-9
                                && run.seen.precursor == s.precursor_mz;
                            if ui.selectable_label(on, text).clicked() {
                                show = Some(Seen::of(s));
                            }
                        }
                    },
                );
                if let Some(seen) = show {
                    (run.seen, run.report) = (seen, None);
                    run.mz = run.all_mz();
                }
            }
        });
        self.ms.runs.insert(id, run);
        if let Some(t) = look {
            self.look_at(t, t);
        }
        if let Some((mz, label)) = extract {
            self.extract(mz, &label);
        }
        if check {
            self.check_formula();
        }
        if let Some(todo) = todo {
            todo(self);
        }
    }
}

/// Whether this isotope is frequent enough to be worth showing.
fn seen_isotope(m: &IsotopePeakMatch) -> bool {
    m.theoretical_intensity >= 0.05
}

/// Color of the n-th ion, never that of the whole chromatogram.
fn ion_color(i: usize) -> Color32 {
    theme::series()[1 + i % (theme::series().len() - 1)]
}

/// Write numbers at the highest places, leaving out those that would touch one that is there.
fn numbers(p: &Painter, pane: &Pane, all: impl Iterator<Item = (f64, f64, String)>, room: f32, above: f32) {
    let mut used: Vec<f32> = Vec::new();
    for (x, y, text) in all.take(200) {
        let at = pane.x(x);
        if used.iter().any(|u| (u - at).abs() < room) {
            continue;
        }
        used.push(at);
        p.text(
            pos2(at, pane.y(y) - above),
            Align2::CENTER_BOTTOM,
            text,
            FontId::proportional(11.0),
            theme::text(),
        );
    }
}

fn spectrum(p: &Painter, run: &Run, pane: &Pane) {
    let s = &run.seen;
    let time = if s.is_mean() {
        format!("Mean from {:.2} to {:.2} min", s.time.0, s.time.1)
    } else {
        format!("{:.2} min", s.time.0)
    };
    let of = s.precursor.map_or_else(String::new, |m| format!(", MS/MS of m/z {m:.4}"));
    axes(p, pane, &format!("{time}{of}"), "m/z");
    let clip = p.with_clip_rect(pane.rect.expand(1.0));
    if s.line {
        clip.add(Shape::line(curve(&s.mz, &s.heights, pane), Stroke::new(1.0, theme::trace())));
    } else {
        // Only the highest in each column of the screen.
        let mut columns: BTreeMap<i32, f64> = BTreeMap::new();
        for (mz, h) in s.mz.iter().zip(&s.heights) {
            if *mz >= pane.range.0 && *mz <= pane.range.1 {
                #[allow(clippy::cast_possible_truncation)]
                let best = columns.entry((pane.x(*mz) * 2.0) as i32).or_insert(0.0);
                *best = best.max(*h);
            }
        }
        for (x, h) in columns {
            #[allow(clippy::cast_precision_loss)]
            let x = x as f32 / 2.0;
            clip.line_segment(
                [pos2(x, pane.rect.bottom()), pos2(x, pane.y(h))],
                Stroke::new(1.2, theme::trace()),
            );
        }
    }
    if let Some(m) = &run.report {
        // What the formula gives, as high as the highest that was found.
        let found = m.peak_matches.iter().filter(|q| q.observed_intensity > 0.0);
        let best = found.max_by(|a, b| a.theoretical_intensity.total_cmp(&b.theoretical_intensity));
        let unit = best.map_or(pane.top / 100.0, |q| q.observed_intensity / q.theoretical_intensity);
        for q in m.peak_matches.iter().filter(|q| seen_isotope(q)) {
            let at = pos2(pane.x(q.theoretical_mz), pane.y((q.theoretical_intensity * unit).min(pane.top)));
            clip.circle(at, 4.5, Color32::TRANSPARENT, Stroke::new(1.5, theme::negative()));
        }
    }
    let tops = s.tops(pane.range);
    let above = if run.report.is_some() { 7.0 } else { 2.0 };
    let high = tops.iter().filter(|&&i| s.heights[i] > 0.01 * pane.top);
    numbers(&clip, pane, high.map(|&i| (s.mz[i], s.heights[i], format!("{:.4}", s.mz[i]))), 56.0, above);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_peaks_when_points_are_left_out() {
        let n = 100_000;
        let x: Vec<f64> = (0..n).map(f64::from).collect();
        let mut y = vec![0.0; x.len()];
        y[50_123] = 7.0;
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 200.0));
        let pane = Pane { rect, range: (0.0, f64::from(n)), top: 7.0 };
        let line = curve(&x, &y, &pane);
        assert!(line.len() < 4_100, "{}", line.len());
        assert!(line.iter().any(|p| (p.y - pane.y(7.0)).abs() < 0.01));
    }
}
