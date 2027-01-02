//! A 1D spectrum: drawing it, and what the mouse does in it.

use bondsmith_engine::backend::{EditMultipletSpec, MultipletDto, UpdateRecipeRequest};
use bondsmith_engine::v05_dto::DeconvRegionRequestDto;
use bondsmith_engine::v05_engine::nmr_deconvolve_region_impl;
use egui::{
    Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use nmr_dsp::{PhaseParams, Processed1D, bin_real_viewport, phase_and_bin_viewport_with_baseline};

use crate::app::{BondSmith, Together, Tool};
use crate::scale::{self, Span};
use crate::theme::{self, Face};

/// Height of the axis below the spectrum.
const AXIS: f32 = 40.0;
/// How near the pointer has to be to an edge, line or point to take it.
const GRIP: f32 = 6.0;
/// How near a click has to be to a peak.
const REACH: f32 = 9.0;

/// Which part of the spectrum is on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View1 {
    pub span: Span,
    pub full: Span,
    /// Intensity at the top of the plot.
    pub top: f64,
    /// Where zero is: part of the height, from the bottom.
    pub zero: f32,
    /// Largest intensity of the spectrum the height was made for.
    largest: f64,
    points: usize,
}

impl Default for View1 {
    fn default() -> Self {
        let full = Span { left: 10.0, right: 0.0 };
        Self { span: full, full, top: 1.0, zero: 0.1, largest: 1.0, points: 0 }
    }
}

fn largest(p: &Processed1D, span: Span) -> f64 {
    let (from, to) = p.frame_range(span.left, span.right, 1);
    p.real[from..to].iter().fold(0.0_f64, |m, v| m.max(v.abs())).max(1e-12)
}

impl View1 {
    #[must_use]
    pub fn whole(p: &Processed1D) -> Self {
        let full = Span::new(p.offset_ppm, p.offset_ppm - p.sw_ppm);
        let mut v = Self { span: full, full, points: p.real.len(), ..Self::default() };
        v.largest = largest(p, full);
        v.fit_height(p);
        v
    }

    /// Make the tallest peak on screen as high as fits below the labels.
    pub fn fit_height(&mut self, p: &Processed1D) {
        let (from, to) = p.frame_range(self.span.left, self.span.right, 1);
        let real = &p.real[from..to];
        let (min, max) = real.iter().fold((0.0_f64, 0.0_f64), |(a, b), v| (a.min(*v), b.max(*v)));
        let all = (max - min).max(1e-12);
        // Negative peaks, as in DEPT, need room below zero; noise does not.
        #[allow(clippy::cast_possible_truncation)]
        let below = if min < -0.05 * max { (-min / all) as f32 } else { 0.0 };
        self.zero = 0.1 + 0.62 * below;
        let room = 0.72 - 0.62 * below;
        self.top =
            (max / f64::from(room)).max(if below > 0.0 { -min / f64::from(self.zero - 0.06) } else { 0.0 });
        self.top = (self.top * f64::from(1.0 - self.zero)).max(1e-12);
    }

    /// Stay at the same place when the spectrum was processed again or referenced.
    pub fn follow(&mut self, p: &Processed1D) {
        let full = Span::new(p.offset_ppm, p.offset_ppm - p.sw_ppm);
        if self.points == 0 {
            *self = Self::whole(p);
            return;
        }
        let by = full.left - self.full.left;
        if (full.width() - self.full.width()).abs() < 1e-6 && by.abs() > 1e-9 {
            self.span = self.span.shifted(by, full);
        }
        self.full = full;
        self.span = self.span.within(full);
        if self.points != p.real.len() {
            // More points make higher peaks.
            let now = largest(p, full);
            self.top *= now / self.largest;
            self.largest = now;
            self.points = p.real.len();
        }
    }
}

/// From ppm and intensity to the screen and back.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub rect: Rect,
    pub view: View1,
}

#[allow(clippy::cast_possible_truncation)]
impl Frame {
    #[must_use]
    pub fn x(&self, ppm: f64) -> f32 {
        self.rect.left() + (self.view.span.fraction(ppm) * f64::from(self.rect.width())) as f32
    }
    #[must_use]
    pub fn ppm(&self, x: f32) -> f64 {
        self.view.span.at(f64::from((x - self.rect.left()) / self.rect.width()))
    }
    fn base(&self) -> f32 {
        self.rect.bottom() - self.view.zero * self.rect.height()
    }
    fn per(&self) -> f64 {
        f64::from(self.rect.height() * (1.0 - self.view.zero)) / self.view.top
    }
    #[must_use]
    pub fn y(&self, v: f64) -> f32 {
        // Far outside the plot a line only costs time.
        let h = self.rect.height();
        (self.base() - (v * self.per()) as f32).clamp(self.rect.top() - h, self.rect.bottom() + h)
    }
    #[must_use]
    pub fn value(&self, y: f32) -> f64 {
        f64::from(self.base() - y) / self.per()
    }
}

/// What is being dragged.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    Box,
    Pan,
    Phase { second: bool },
    Pivot,
    Edge { id: String, high: bool },
    Knot(usize),
    Measure(f64),
}

/// A small window at a place in the spectrum that asks for a number.
#[derive(Debug, Clone)]
struct Asking {
    at: Pos2,
    what: Ask,
    text: String,
    fresh: bool,
}

#[derive(Debug, Clone)]
enum Ask {
    /// The true shift of the peak now at this one.
    Shift(f64),
    /// The value of this integral.
    Integral(String),
}

/// What the hand is doing in the spectrum.
#[derive(Debug, Default)]
pub struct Hand {
    drag: Option<Drag>,
    from: Pos2,
    /// Phase that is being tried out, in degrees: zero order, first order.
    pub phase: Option<(f64, f64)>,
    pivot: Option<f64>,
    edge: Option<f64>,
    knots: Option<Vec<f64>>,
    measured: Option<(f64, f64)>,
    asking: Option<Asking>,
    /// Where the spectrum was last drawn, for tests.
    pub frame: Option<Frame>,
}

/// The phase now, and where its pivot is.
///
/// Automatic phasing leaves the pivot at the end of the spectrum, where it is of no use. Until it
/// is placed by hand, the same phase is given as seen from the tallest peak.
#[must_use]
pub fn phase_now(app: &BondSmith) -> (f64, f64, f64) {
    let Some(o) = &app.one else { return (0.0, 0.0, 0.0) };
    let (mut p0, mut pivot) = (o.ph0_deg, o.pivot_ppm);
    if (o.offset_ppm - pivot).abs() < 0.002 * o.sw_ppm {
        p0 = nmr_dsp::wrap_deg_180(p0 + o.ph1_deg * (pivot - app.tallest) / o.sw_ppm);
        pivot = app.tallest;
    }
    let (p0, p1) = app.hand.phase.unwrap_or((p0, o.ph1_deg));
    (p0, p1, pivot)
}

pub fn set_phase(app: &mut BondSmith, (p0, p1): (f64, f64)) {
    let pivot = phase_now(app).2;
    app.hand.phase = None;
    app.reprocess(UpdateRecipeRequest {
        ph0_deg: Some(p0),
        ph1_deg: Some(p1),
        pivot_ppm: Some(pivot),
        ..Default::default()
    });
}

pub fn show(app: &mut BondSmith, ui: &mut Ui) {
    if app.engine.bruker.is_none() {
        ui.centered_and_justified(|ui| ui.label("The data of this spectrum is not in the study."));
        return;
    }
    if app.one.as_ref().is_some_and(|o| o.topspin_shown && o.topspin_available) {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label("This is the spectrum as TopSpin processed it.");
            if ui
                .button("Process it here")
                .on_hover_text("From the FID, so that everything can be changed")
                .clicked()
            {
                app.reprocess(UpdateRecipeRequest { use_topspin: Some(false), ..Default::default() });
            }
        });
    }
    let all = ui.available_rect_before_wrap();
    let r = ui.allocate_rect(all, Sense::click_and_drag());
    let rect = Rect::from_min_max(all.min + vec2(8.0, 4.0), all.max - vec2(8.0, AXIS + strip(app)));
    let mut frame = Frame { rect, view: app.view1 };

    wheel(app, ui, &r, &frame);
    frame.view = app.view1;
    pointer(app, ui, &r, &frame);
    frame.view = app.view1;
    app.hand.frame = Some(frame);

    let p = ui.painter_at(all);
    axis(&p, &frame, app);
    let inside = ui.painter_at(rect.expand2(vec2(0.0, 1.0)));
    others(app, &inside, &frame);
    this(app, &inside, &frame, ui.pixels_per_point());
    // They would hide the baseline, by which one phases.
    if app.tool != Tool::Phase {
        integrals(app, &inside, &frame);
        multiplets(app, &inside, &frame);
        peaks(app, &inside, &frame);
    }
    crate::lookup::lines(app, &inside, &frame);
    estimates(app, &p, &frame);
    fitted(app, &inside, &frame);
    in_hand(app, ui, &inside, &frame, &r);
    asking(app, ui);
    crate::lookup::caption(app, ui, &frame);
}

// ---- Mouse ------------------------------------------------------------------------------------

fn wheel(app: &mut BondSmith, ui: &Ui, r: &egui::Response, f: &Frame) {
    let Some(at) = r.hover_pos() else { return };
    let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
    let v = &mut app.view1;
    if (zoom - 1.0).abs() > 1e-4 {
        v.span = v.span.zoomed(f.ppm(at.x), 1.0 / f64::from(zoom), v.full);
    } else if scroll.y != 0.0 {
        v.top *= (-f64::from(scroll.y) * 0.004).exp();
    }
    if scroll.x != 0.0 {
        v.span = v.span.shifted(f64::from(scroll.x / f.rect.width()) * v.span.width(), v.full);
    }
}

/// Edges of the integrals, as far as the tool shows them.
fn edge_at(app: &BondSmith, f: &Frame, at: Pos2) -> Option<(String, bool)> {
    let near = |ppm: f64| (f.x(ppm) - at.x).abs();
    app.multiplets
        .iter()
        .flat_map(|m| [(near(m.ppm_high), m, true), (near(m.ppm_low), m, false)])
        .filter(|(d, ..)| *d <= GRIP)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, m, high)| (m.id.clone(), high))
}

fn knots(app: &BondSmith) -> Vec<f64> {
    let set = app.one.as_ref().map(|o| o.manual_baseline_knots_ppm.clone()).unwrap_or_default();
    app.hand.knots.clone().unwrap_or(set)
}

fn knot_at(app: &BondSmith, f: &Frame, at: Pos2) -> Option<usize> {
    let all = knots(app);
    let near = |i: &usize| (f.x(all[*i]) - at.x).abs();
    (0..all.len()).filter(|i| near(i) <= GRIP).min_by(|a, b| near(a).total_cmp(&near(b)))
}

/// Shift and point of the peak a click means.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn peak_at(app: &BondSmith, f: &Frame, x: f32) -> Option<f64> {
    let p = &app.engine.bruker.as_ref()?.processed;
    let n = p.real.len();
    let k = (p.offset_ppm - f.ppm(x)) / p.sw_ppm * n as f64;
    let reach = f64::from(REACH / f.rect.width()) * f.view.span.width() / p.sw_ppm * n as f64;
    let k = scale::nearest_peak(&p.real, k.max(0.0) as usize, reach.ceil() as usize)?;
    Some(p.ppm_at(k as f64))
}

/// The integral whose value or multiplet label is here.
fn badge_at(app: &BondSmith, f: &Frame, at: Pos2) -> Option<String> {
    let on = |m: &&MultipletDto| integral_badge(app, f, m).contains(at) || label_rect(app, f, m).contains(at);
    app.multiplets.iter().find(on).map(|m| m.id.clone())
}

fn region_at(app: &BondSmith, f: &Frame, x: f32) -> Option<String> {
    let ppm = f.ppm(x);
    app.multiplets.iter().find(|m| ppm <= m.ppm_high && ppm >= m.ppm_low).map(|m| m.id.clone())
}

fn pointer(app: &mut BondSmith, ui: &Ui, r: &egui::Response, f: &Frame) {
    let at = r.interact_pointer_pos().or(r.hover_pos());
    if let Some(at) = at.filter(|_| r.hovered()) {
        let grip = match app.tool {
            Tool::Integrals => edge_at(app, f, at).is_some(),
            Tool::Phase => (f.x(phase_now(app).2) - at.x).abs() <= GRIP,
            Tool::Baseline => knot_at(app, f, at).is_some(),
            _ => false,
        };
        let cursor = match app.tool {
            _ if at.y > f.rect.bottom() => CursorIcon::ResizeHorizontal,
            _ if grip => CursorIcon::ResizeHorizontal,
            Tool::Pan => CursorIcon::Grab,
            Tool::Phase => CursorIcon::ResizeVertical,
            _ => CursorIcon::Crosshair,
        };
        ui.set_cursor_icon(cursor);
    }

    if r.drag_started() {
        let from = ui.input(|i| i.pointer.press_origin()).or(at).unwrap_or_default();
        let right = r.drag_started_by(PointerButton::Secondary);
        app.hand.from = from;
        app.hand.asking = None;
        let on_axis = from.y > f.rect.bottom();
        app.hand.drag = match app.tool {
            _ if on_axis || r.drag_started_by(PointerButton::Middle) => Some(Drag::Pan),
            Tool::Phase if !right && (f.x(phase_now(app).2) - from.x).abs() <= GRIP => Some(Drag::Pivot),
            Tool::Phase => Some(Drag::Phase { second: right }),
            _ if right => None,
            Tool::Pan => Some(Drag::Pan),
            Tool::Integrals => Some(match edge_at(app, f, from) {
                Some((id, high)) => Drag::Edge { id, high },
                None => Drag::Box,
            }),
            Tool::Baseline => knot_at(app, f, from).map(Drag::Knot),
            Tool::Measure => {
                let start = peak_at(app, f, from.x).unwrap_or_else(|| f.ppm(from.x));
                Some(Drag::Measure(start))
            }
            Tool::Reference => None,
            Tool::Zoom | Tool::Peaks | Tool::Multiplets | Tool::Fit => Some(Drag::Box),
        };
        if app.hand.drag == Some(Drag::Pan) {
            app.mark_view();
        }
    }
    if r.dragged()
        && let (Some(drag), Some(at)) = (app.hand.drag.clone(), at)
    {
        dragged(app, f, &drag, at, r.drag_delta());
    }
    if r.drag_stopped()
        && let Some(drag) = app.hand.drag.take()
    {
        let to = at.unwrap_or(app.hand.from);
        dropped(app, f, drag, to);
    }
    if r.double_clicked() && matches!(app.tool, Tool::Zoom | Tool::Pan) {
        app.mark_view();
        app.whole();
    } else if r.clicked()
        && let Some(at) = at
    {
        clicked(app, f, at);
    } else if r.secondary_clicked()
        && let Some(at) = at
    {
        right_clicked(app, f, at);
    }
}

fn dragged(app: &mut BondSmith, f: &Frame, drag: &Drag, at: Pos2, by: egui::Vec2) {
    match drag {
        Drag::Pan => {
            let v = &mut app.view1;
            v.span = v.span.shifted(f64::from(by.x / f.rect.width()) * v.span.width(), v.full);
            if app.hand.from.y <= f.rect.bottom() {
                let per = f.per();
                v.zero = (v.zero - by.y / f.rect.height()).clamp(0.02, 0.95);
                // Moving up or down does not change how high the peaks are.
                v.top = f64::from(f.rect.height() * (1.0 - v.zero)) / per;
            }
        }
        Drag::Phase { second } => {
            let (p0, p1, _) = phase_now(app);
            let by = f64::from(-by.y);
            app.hand.phase = Some(if *second {
                (p0, (p1 + by * 0.6).clamp(-3600.0, 3600.0))
            } else {
                (nmr_dsp::wrap_deg_180(p0 + by * 0.45), p1)
            });
        }
        Drag::Pivot => app.hand.pivot = Some(f.ppm(at.x)),
        Drag::Edge { .. } => app.hand.edge = Some(f.ppm(at.x)),
        Drag::Knot(i) => {
            let mut all = knots(app);
            if let Some(k) = all.get_mut(*i) {
                *k = f.ppm(at.x);
            }
            app.hand.knots = Some(all);
        }
        Drag::Measure(from) => {
            let to = peak_at(app, f, at.x).unwrap_or_else(|| f.ppm(at.x));
            app.hand.measured = Some((*from, to));
        }
        Drag::Box => {}
    }
}

fn dropped(app: &mut BondSmith, f: &Frame, drag: Drag, to: Pos2) {
    let from = app.hand.from;
    match drag {
        Drag::Pan | Drag::Measure(_) => {}
        Drag::Phase { .. } => {
            if let Some(phase) = app.hand.phase {
                set_phase(app, phase);
            }
        }
        Drag::Pivot => {
            if let Some(ppm) = app.hand.pivot.take() {
                app.act(|e| e.set_phase_pivot_ppm(ppm, true));
            }
        }
        Drag::Edge { id, high } => {
            if let Some(ppm) = app.hand.edge.take() {
                let mut spec = EditMultipletSpec { id, ..Default::default() };
                *(if high { &mut spec.ppm_high } else { &mut spec.ppm_low }) = Some(ppm);
                app.act(|e| e.edit_multiplet_full(&spec));
            }
        }
        Drag::Knot(_) => {
            if let Some(all) = app.hand.knots.take() {
                set_knots(app, all);
            }
        }
        Drag::Box => {
            if (to.x - from.x).abs() < 4.0 {
                return;
            }
            let s = Span::new(f.ppm(from.x), f.ppm(to.x));
            let s = Span::new(s.left.min(f.view.full.left), s.right.max(f.view.full.right));
            let floor = f.value(from.y.max(to.y));
            boxed(app, s, floor);
        }
    }
}

/// A box was drawn over this range, down to this intensity.
fn boxed(app: &mut BondSmith, s: Span, floor: f64) {
    match app.tool {
        Tool::Zoom => {
            app.mark_view();
            app.view1.span = s.within(app.view1.full);
        }
        Tool::Peaks => {
            let before = app.peaks.len();
            app.act(|e| e.pick_peaks_in_region(s.left, s.right, floor));
            let found = app.peaks.len().saturating_sub(before);
            app.message = format!("{found} new peaks");
        }
        Tool::Integrals => {
            app.act(|e| e.add_integral_region(s.left, s.right));
        }
        Tool::Multiplets => analyze(app, s),
        Tool::Fit => fit(app, s),
        _ => {}
    }
}

/// Make a multiplet of the signal in this range.
fn analyze(app: &mut BondSmith, s: Span) {
    let old: Vec<String> = app.multiplets.iter().map(|m| m.id.clone()).collect();
    let new = app.act(|e| {
        let all = e.add_integral_region(s.left, s.right)?;
        let m = all.into_iter().find(|m| !old.contains(&m.id)).ok_or("No multiplet was made")?;
        if m.lines_ppm.len() > 1 {
            e.classify_multiplet_from_peaks(&m.id, &m.lines_ppm)?;
            // To the user this was one change, so one undo takes it back.
            e.undo_stack.pop();
        }
        Ok(m.id)
    });
    app.selected = new;
}

fn fit(app: &mut BondSmith, s: Span) {
    let Some(p) = app.engine.bruker.as_ref().map(|b| &b.processed) else { return };
    // Some of the surroundings, for the baseline and the tails.
    let (from, to) = p.frame_range(s.left + s.width(), s.right - s.width(), 1);
    #[allow(clippy::cast_precision_loss)]
    let ppm_axis = (from..to).map(|k| p.ppm_at(k as f64)).collect();
    let request = DeconvRegionRequestDto {
        ppm_axis: Some(ppm_axis),
        spectrum: Some(p.real[from..to].to_vec()),
        ppm_high: s.left,
        ppm_low: s.right,
        model: None,
        max_peaks: None,
        min_snr: None,
        max_iterations: None,
        sfo1_mhz: Some(p.sf_mhz),
        subtract_windows: None,
    };
    match nmr_deconvolve_region_impl(&request, None) {
        Ok(fit) => {
            app.message = format!("{} lines, R\u{b2} {:.4}", fit.components.len(), fit.r_squared);
            app.fit = Some(fit);
        }
        Err(e) => app.error = Some(e),
    }
}

pub fn set_knots(app: &mut BondSmith, mut all: Vec<f64>) {
    all.sort_by(|a, b| b.total_cmp(a));
    let method = if all.len() >= 2 { "manual_knots" } else { "none" };
    app.reprocess(UpdateRecipeRequest {
        baseline_method: Some(method.into()),
        manual_baseline_knots_ppm: Some(all),
        ..Default::default()
    });
}

fn clicked(app: &mut BondSmith, f: &Frame, at: Pos2) {
    app.hand.measured = None;
    app.hand.asking = None;
    match app.tool {
        Tool::Peaks => match peak_at(app, f, at.x) {
            Some(ppm) if app.peaks.iter().any(|p| (p.ppm - ppm).abs() < 1e-6) => {}
            Some(ppm) => {
                app.act(|e| e.add_manual_peak(ppm));
            }
            None => app.message = "There is no peak here".into(),
        },
        Tool::Reference => {
            let ppm = peak_at(app, f, at.x).unwrap_or_else(|| f.ppm(at.x));
            let text = format!("{ppm:.3}");
            app.hand.asking = Some(Asking { at, what: Ask::Shift(ppm), text, fresh: true });
        }
        Tool::Baseline => {
            let mut all = knots(app);
            all.push(f.ppm(at.x));
            set_knots(app, all);
        }
        _ => {
            let Some(id) = badge_at(app, f, at).or_else(|| region_at(app, f, at.x)) else {
                app.selected = None;
                return;
            };
            if app.tool == Tool::Integrals
                && let Some(m) = app.multiplets.iter().find(|m| m.id == id)
                && integral_badge(app, f, m).contains(at)
            {
                let text = format!("{:.2}", m.n_h.unwrap_or(1.0));
                let what = Ask::Integral(id.clone());
                app.hand.asking = Some(Asking { at, what, text, fresh: true });
            }
            app.selected = Some(id);
        }
    }
}

fn right_clicked(app: &mut BondSmith, f: &Frame, at: Pos2) {
    match app.tool {
        Tool::Peaks => {
            let near = |p: &&bondsmith_engine::backend::ManualPeakDto| (f.x(p.ppm) - at.x).abs();
            let hit = app.peaks.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
            if let Some(id) = hit.filter(|p| near(p) <= REACH).map(|p| p.id.clone()) {
                app.act(|e| e.delete_manual_peak(&id));
            }
        }
        Tool::Integrals | Tool::Multiplets => {
            if let Some(id) = badge_at(app, f, at).or_else(|| region_at(app, f, at.x)) {
                app.act(|e| e.delete_multiplet(&id));
            }
        }
        Tool::Baseline => {
            if let Some(i) = knot_at(app, f, at) {
                let mut all = knots(app);
                all.remove(i);
                set_knots(app, all);
            }
        }
        _ => {}
    }
}

fn asking(app: &mut BondSmith, ui: &Ui) {
    let Some(mut ask) = app.hand.asking.take() else { return };
    let (mut done, mut cancel) = (false, ui.input(|i| i.key_pressed(egui::Key::Escape)));
    let area = egui::Area::new("asking".into()).fixed_pos(ask.at + vec2(10.0, -50.0));
    area.constrain_to(ui.max_rect()).order(egui::Order::Foreground).show(ui, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.label(match &ask.what {
                Ask::Shift(ppm) => format!("The peak at {ppm:.3} ppm is really at"),
                Ask::Integral(_) => "This integral is".into(),
            });
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut ask.text).desired_width(70.0);
                let out = edit.show(ui);
                if ask.fresh {
                    out.response.request_focus();
                    let end = egui::text::CCursor::new(ask.text.chars().count());
                    let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), end);
                    let mut state = out.state;
                    state.cursor.set_char_range(Some(all));
                    state.store(ui.ctx(), out.response.id);
                    ask.fresh = false;
                }
                done = out.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if matches!(ask.what, Ask::Shift(_)) {
                    ui.label("ppm");
                }
                done |= theme::main_button(ui, "Set").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
    });
    if cancel {
        return;
    }
    let number = ask.text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
    match (done, number) {
        (false, _) => app.hand.asking = Some(ask),
        (true, None) => {
            app.error = Some(format!("\"{}\" is not a number.", ask.text));
            app.hand.asking = Some(ask);
        }
        (true, Some(v)) => match ask.what {
            Ask::Shift(ppm) => {
                let now = app.one.as_ref().map_or(0.0, |o| o.manual_shift_delta_ppm);
                app.reprocess(UpdateRecipeRequest {
                    manual_shift_delta_ppm: Some(now + v - ppm),
                    ..Default::default()
                });
            }
            Ask::Integral(id) => {
                app.act(|e| e.calibrate_integral(&id, v));
            }
        },
    }
}

// ---- Drawing ----------------------------------------------------------------------------------

fn axis(p: &Painter, f: &Frame, app: &BondSmith) {
    let (y, s) = (f.rect.bottom() + strip(app), f.view.span);
    let t = scale::ticks(s.right, s.left, f64::from(f.rect.width()) / 80.0);
    for &v in &t.major {
        p.vline(f.x(v), f.rect.y_range(), Stroke::new(1.0, theme::grid()));
    }
    p.hline(f.rect.x_range(), y, Stroke::new(1.0, theme::axis()));
    for &v in &t.minor {
        p.vline(f.x(v), y..=y + 3.0, Stroke::new(1.0, theme::strong_line()));
    }
    for &v in &t.major {
        p.vline(f.x(v), y..=y + 6.0, Stroke::new(1.0, theme::axis()));
        // No minus before a zero.
        let text = format!("{:.*}", t.decimals, if v.abs() < 1e-9 { 0.0 } else { v });
        p.text(pos2(f.x(v), y + 7.0), Align2::CENTER_TOP, text, Face::Mono.size(10.5), theme::axis_text());
    }
    let name = app.one.as_ref().map_or(String::new(), |o| scale::nucleus(&o.nucleus));
    let at = pos2(f.rect.right(), y + 21.0);
    p.text(
        at,
        Align2::RIGHT_TOP,
        format!("{name}  \u{3b4} (ppm)"),
        Face::Mono.size(10.5),
        theme::axis_text(),
    );
}

/// Heights of the lowest and highest point in each of `bins` strips as one line, which enters
/// every strip at the end nearest to where it left the one before.
#[allow(clippy::cast_precision_loss)]
fn zigzag(bins: &[f32], f: &Frame, left: f32, step: f32) -> Vec<Pos2> {
    let mut line = Vec::with_capacity(bins.len());
    let mut last = 0.0_f32;
    for (i, pair) in bins.chunks_exact(2).enumerate() {
        let x = left + (i as f32 + 0.5) * step;
        let (lo, hi) = (pair[0], pair[1]);
        let (a, b) = if (last - lo).abs() <= (last - hi).abs() { (lo, hi) } else { (hi, lo) };
        line.push(pos2(x, f.y(f64::from(a))));
        if a != b {
            line.push(pos2(x, f.y(f64::from(b))));
        }
        last = b;
    }
    line
}

/// The spectrum being worked on.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn this(app: &BondSmith, p: &Painter, f: &Frame, pixels: f32) {
    let Some(s) = app.engine.bruker.as_ref().map(|b| &b.processed) else { return };
    let count = (f.rect.width() * pixels).ceil().max(16.0) as usize;
    let (from, to) = s.frame_range(f.view.span.left, f.view.span.right, count);
    let pivot_frac = (s.offset_ppm - phase_now(app).2) / s.sw_ppm;
    let trying = app.hand.phase.map(|(ph0_deg, ph1_deg)| PhaseParams { ph0_deg, ph1_deg, pivot_frac });
    let baseline = Some(s.baseline.baseline.as_slice()).filter(|b| b.len() == s.freq_complex.len());
    let bins_for = |bins: &mut [f32]| match trying {
        Some(phase) => {
            phase_and_bin_viewport_with_baseline(&s.freq_complex, baseline, from, to, phase, bins);
        }
        None if to - from > bins.len() / 2 => {
            s.pyramid.query(&s.real, from, to, bins);
        }
        None => {
            bin_real_viewport(&s.real, from, to, bins);
        }
    };
    let line = if to - from <= count {
        // Few enough to go from point to point.
        let mut bins = vec![0.0; (to - from) * 2];
        bins_for(&mut bins);
        let at = |(i, v): (usize, &[f32])| pos2(f.x(s.ppm_at((from + i) as f64)), f.y(f64::from(v[0])));
        bins.chunks_exact(2).enumerate().map(at).collect()
    } else {
        let mut bins = vec![0.0; count * 2];
        bins_for(&mut bins);
        let (left, right) = (f.x(s.ppm_at(from as f64)), f.x(s.ppm_at(to as f64)));
        zigzag(&bins, f, left, (right - left) / count as f32)
    };
    p.add(Shape::line(line, Stroke::new(1.1, theme::trace())));
}

/// Spectra shown together with it, each as high as this one.
fn others(app: &BondSmith, p: &Painter, f: &Frame) {
    let shown: Vec<_> = app
        .traces
        .iter()
        .filter(|t| app.shown.contains(&t.spectrum_id) && Some(&t.spectrum_id) != app.current.as_ref())
        .collect();
    let mine = f.view.largest;
    for (i, t) in shown.iter().enumerate() {
        let most = t.intensities.iter().fold(0.0_f64, |m, v| m.max(v.abs())).max(1e-12);
        let color = theme::series()[(i + 1) % theme::series().len()];
        #[allow(clippy::cast_precision_loss)]
        let up = match app.together {
            Together::Overlay => 0.0,
            Together::Stacked => 0.8 * f.rect.height() * (i + 1) as f32 / (shown.len() + 1) as f32,
        };
        let line: Vec<Pos2> = t
            .ppm_points
            .iter()
            .zip(&t.intensities)
            .filter(|(ppm, _)| f.view.span.contains(**ppm))
            .map(|(ppm, v)| pos2(f.x(*ppm), f.y(v / most * mine) - up))
            .collect();
        p.add(Shape::line(line, Stroke::new(1.0, color)));
        let at = pos2(f.rect.right() - 4.0, f.base() - up - 16.0);
        let name = app.spectra.iter().find(|s| s.id == t.spectrum_id).map(crate::app::spectrum_name);
        let name = name.unwrap_or_else(|| t.label.clone());
        p.text(at, Align2::RIGHT_CENTER, name, FontId::proportional(11.0), color);
    }
}

fn peaks(app: &BondSmith, p: &Painter, f: &Frame) {
    let font = FontId::proportional(11.0);
    let top = f.rect.top() + 40.0;
    // Labels stand side by side; each has a line to its peak.
    let mut all: Vec<_> = app.peaks.iter().filter(|k| f.view.span.contains(k.ppm)).collect();
    all.sort_by(|a, b| b.ppm.total_cmp(&a.ppm));
    let places = spread(&all.iter().map(|k| f.x(k.ppm)).collect::<Vec<_>>(), 13.0, f.rect);
    for (k, x) in all.iter().zip(places) {
        let (px, py) = (f.x(k.ppm), f.y(k.intensity));
        let stroke = Stroke::new(0.8, theme::peak().gamma_multiply(0.6));
        let knee = top + 34.0;
        p.line_segment([pos2(x, knee), pos2(px, knee + 10.0)], stroke);
        if py > knee + 14.0 {
            p.line_segment([pos2(px, knee + 10.0), pos2(px, (py - 4.0).min(f.rect.bottom()))], stroke);
        }
        let digits = if app.one.as_ref().is_some_and(|o| o.nucleus == "1H") { 3 } else { 2 };
        let galley = p.layout_no_wrap(format!("{:.digits$}", k.ppm), font.clone(), theme::peak());
        let at = pos2(x - galley.size().y / 2.0, knee - 2.0);
        p.add(
            egui::epaint::TextShape::new(at, galley, theme::peak()).with_angle(-std::f32::consts::FRAC_PI_2),
        );
    }
}

/// Move labels apart until each has `room`, as near as possible to where they belong.
#[must_use]
pub fn spread(want: &[f32], room: f32, rect: Rect) -> Vec<f32> {
    // Labels that would touch form a group, centered on the middle of what they want.
    let mut groups: Vec<(f32, f32, usize)> = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    for &x in want {
        groups.push((x, x, 1));
        while let [.., a, b] = groups[..] {
            let (wa, wb) = (a.2 as f32 * room, b.2 as f32 * room);
            if b.0 - a.0 >= (wa + wb) / 2.0 {
                break;
            }
            let n = a.2 + b.2;
            let sum = a.1 + b.1;
            groups.truncate(groups.len() - 2);
            groups.push((sum / n as f32, sum, n));
        }
    }
    let mut out = Vec::with_capacity(want.len());
    #[allow(clippy::cast_precision_loss)]
    for (middle, _, n) in groups {
        let wide = (n - 1) as f32 * room;
        let edge = room / 2.0;
        let left = (middle - wide / 2.0).min(rect.right() - wide - edge).max(rect.left() + edge);
        out.extend((0..n).map(|i| left + i as f32 * room));
    }
    out
}

/// The area of the largest integral on screen, which is the one drawn highest.
fn largest_area(app: &BondSmith, f: &Frame) -> f64 {
    let s = f.view.span;
    let seen = app.multiplets.iter().filter(|m| m.ppm_low < s.left && m.ppm_high > s.right);
    seen.fold(0.0_f64, |m, x| m.max(x.raw_area.abs())).max(1e-12)
}

fn bounds(app: &BondSmith, m: &MultipletDto) -> (f64, f64) {
    match (&app.hand.drag, app.hand.edge) {
        (Some(Drag::Edge { id, high }), Some(ppm)) if *id == m.id => {
            if *high {
                (ppm, m.ppm_low)
            } else {
                (m.ppm_high, ppm)
            }
        }
        _ => (m.ppm_high, m.ppm_low),
    }
}

fn integral_badge(app: &BondSmith, f: &Frame, m: &MultipletDto) -> Rect {
    let middle = |m: &MultipletDto| f64::midpoint(m.ppm_high, m.ppm_low);
    let seen = app.multiplets.iter().filter(|m| f.view.span.contains(middle(m)));
    let mut all: Vec<_> = seen.map(|m| (f.x(middle(m)), &m.id)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(at) = all.iter().position(|o| *o.1 == m.id).filter(|_| app.tool == Tool::Integrals) else {
        return Rect::NOTHING;
    };
    let x = spread(&all.iter().map(|o| o.0).collect::<Vec<_>>(), 43.0, f.rect)[at];
    Rect::from_center_size(pos2(x, f.rect.bottom() - 11.0), vec2(40.0, 17.0))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn integrals(app: &BondSmith, p: &Painter, f: &Frame) {
    let Some(s) = app.engine.bruker.as_ref().map(|b| &b.processed) else { return };
    let (n, most) = (s.real.len(), largest_area(app, f));
    let editing = app.tool == Tool::Integrals;
    let floor = f.rect.bottom();
    let mut plain = Vec::new();
    for m in &app.multiplets {
        let (hi, lo) = bounds(app, m);
        let (left, right) = (f.x(hi), f.x(lo));
        if right < f.rect.left() || left > f.rect.right() {
            continue;
        }
        let on = app.selected.as_deref() == Some(&m.id);
        if editing {
            let band = Rect::from_x_y_ranges(left..=right, f.rect.y_range());
            p.rect_filled(band, 0.0, theme::integral().gamma_multiply(if on { 0.10 } else { 0.05 }));
        }
        let k = |ppm: f64| ((s.offset_ppm - ppm) / s.sw_ppm * n as f64).clamp(0.0, (n - 1) as f64);
        let moved = (hi - m.ppm_high).abs() + (lo - m.ppm_low).abs() > 0.0;
        let ends = if moved { (k(hi) as usize, k(lo).ceil() as usize) } else { (m.k_start, m.k_end) };
        let steps = ((right - left).abs().ceil() as usize).clamp(2, 1500);
        let sums = scale::running_integral(&s.real, ends, (m.bias, m.slope), f.view.largest, steps);
        // While they are worked on they are large and below the peaks, else at the baseline.
        let (part, base) = if editing {
            (0.3, f.rect.bottom() - f.rect.height() * 0.34)
        } else {
            (0.12, (f.y(0.0) + 7.0).min(floor - 26.0))
        };
        let unit = f64::from(f.rect.height()) * part / (most * n as f64 / s.sw_ppm);
        let line: Vec<Pos2> = sums
            .iter()
            .enumerate()
            .map(|(i, v)| pos2(left + (right - left) * i as f32 / steps as f32, base - (v * unit) as f32))
            .collect();
        p.add(Shape::line(line, Stroke::new(1.3, theme::integral())));
        if editing {
            for x in [left, right] {
                p.vline(x, f.rect.y_range(), Stroke::new(1.0, theme::integral().gamma_multiply(0.5)));
                let grip = Rect::from_center_size(pos2(x, base + 14.0), vec2(6.0, 18.0));
                p.rect(grip, 2.0, theme::raised(), Stroke::new(1.0, theme::integral()), StrokeKind::Inside);
            }
        }
        if !editing {
            plain.push((f64::midpoint(hi, lo), left, right, m.n_h));
            continue;
        }
        let badge = integral_badge(app, f, m);
        let under = f.rect.bottom() - 22.0;
        p.line_segment([pos2(left, under), pos2(right, under)], Stroke::new(1.0, theme::integral()));
        if badge == Rect::NOTHING {
            continue;
        }
        let fill = if on { theme::integral() } else { theme::paper() };
        p.rect(badge, 3.0, fill, Stroke::new(1.0, theme::integral()), StrokeKind::Inside);
        let ink = if on { theme::paper() } else { theme::integral() };
        let text = m.n_h.map_or_else(|| "?".into(), |v| format!("{v:.2}"));
        p.text(badge.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.0), ink);
    }
    // Brackets with their values below, or above where there is no room.
    plain.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (y, mut ends) = (floor - 18.0, [f32::MIN; 2]);
    for (_, left, right, h) in plain {
        let stroke = Stroke::new(1.0, theme::integral());
        p.hline(left..=right, y, stroke);
        for x in [left, right] {
            p.vline(x, y - 2.5..=y + 2.5, Stroke::new(2.5, theme::integral()));
        }
        let text = p.layout_no_wrap(
            h.map_or_else(|| "?".into(), |v| format!("{v:.1}")),
            Face::MonoBold.size(11.0),
            theme::text(),
        );
        let half = text.size().x / 2.0;
        let x = f32::midpoint(left, right);
        let free = |i: usize| ends[i] + 3.0 <= x - half;
        // Without any room left out: it is in the table, and there after zooming in.
        let Some(row) = (0..2).find(|i| free(*i)) else { continue };
        ends[row] = x + half;
        p.galley(pos2(x - half, if row == 0 { y + 3.0 } else { y - 16.0 }), text, theme::text());
    }
}

/// Height of the strip with the estimated shifts, when it is there.
fn strip(app: &BondSmith) -> f32 {
    if app.mode == crate::app::Mode::Assign && app.predicted { 50.0 } else { 0.0 }
}

fn label_rect(app: &BondSmith, f: &Frame, m: &MultipletDto) -> Rect {
    let seen: Vec<_> = app.multiplets.iter().filter(|m| f.view.span.contains(m.ppm_center)).collect();
    let Some(at) = seen.iter().position(|o| o.id == m.id).filter(|_| boxed_labels(app)) else {
        return Rect::NOTHING;
    };
    let want: Vec<f32> = seen.iter().map(|m| f.x(m.ppm_center)).collect();
    let x = spread(&want, 62.0, f.rect)[at];
    // One more line when any of them has atoms, so that they stay level.
    let high = if app.links.is_empty() { 32.0 } else { 46.0 };
    Rect::from_center_size(pos2(x, f.rect.top() + 3.0 + high / 2.0), vec2(58.0, high))
}

/// Places of the multiplets: light bands, each with its shift above, as in the desktop program.
fn bands(app: &BondSmith, p: &Painter, f: &Frame) {
    let mut all: Vec<_> = app.multiplets.iter().filter(|m| f.view.span.contains(m.ppm_center)).collect();
    all.sort_by(|a, b| b.ppm_center.total_cmp(&a.ppm_center));
    let places = spread(&all.iter().map(|m| f.x(m.ppm_center)).collect::<Vec<_>>(), 14.0, f.rect);
    for (m, x) in all.iter().zip(places) {
        let on = app.selected.as_deref() == Some(&m.id);
        let linked = app.links.iter().any(|l| l.multiplet_id == m.id);
        let (hi, lo) = bounds(app, m);
        let back = match (on, linked) {
            (true, _) => Color32::from_rgba_unmultiplied(0x25, 0x63, 0xeb, 41),
            (_, true) => Color32::from_rgba_unmultiplied(0x10, 0xb9, 0x81, 36),
            _ => Color32::from_rgba_unmultiplied(0x25, 0x63, 0xeb, 18),
        };
        p.rect_filled(Rect::from_x_y_ranges(f.x(hi)..=f.x(lo), f.rect.y_range()), 0.0, back);
        if boxed_labels(app) {
            continue;
        }
        let ink = match (on, linked) {
            (true, _) => theme::selection(),
            (_, true) => theme::ok(),
            _ => theme::axis_text(),
        };
        let (px, top) = (f.x(m.ppm_center), f.rect.top() + 2.0);
        let galley = p.layout_no_wrap(format!("{:.2}", m.ppm_center), Face::MonoBold.size(11.0), ink);
        let (long, high) = (galley.size().x, galley.size().y);
        p.add(
            egui::epaint::TextShape::new(pos2(x - high / 2.0, top + long), galley, ink)
                .with_angle(-std::f32::consts::FRAC_PI_2),
        );
        let (knee, stroke) = (top + long + 4.0, Stroke::new(1.0, ink));
        p.line_segment([pos2(x, knee), pos2(x, knee + 3.0)], stroke);
        p.line_segment([pos2(x, knee + 3.0), pos2(px, knee + 11.0)], stroke);
        p.line_segment([pos2(px, knee + 11.0), pos2(px, knee + 20.0)], stroke);
    }
}

/// With the multiplet tool, labels also have the letter and kind, and can be clicked.
fn boxed_labels(app: &BondSmith) -> bool {
    app.tool == Tool::Multiplets
}

/// Where estimated shifts are, along the axis.
fn estimates(app: &mut BondSmith, p: &Painter, f: &Frame) {
    let high = strip(app);
    if high == 0.0 {
        return;
    }
    // Between the spectrum and its axis.
    let (top, bottom) = (f.rect.bottom(), f.rect.bottom() + high);
    let low = bottom - 3.0;
    let back = Rect::from_x_y_ranges(f.rect.x_range(), top..=bottom);
    p.rect_filled(back, 0.0, theme::soft(0x00f8_f7fe));
    p.extend(Shape::dashed_line(
        &[back.left_top(), back.right_top()],
        Stroke::new(1.0, theme::strong_line()),
        3.0,
        3.0,
    ));
    let name = app.one.as_ref().map_or(String::new(), |o| scale::nucleus(&o.nucleus));
    let all = app.predictions();
    // One line for each, all of the same height: how high they would really be is not estimated.
    let mut line = Vec::new();
    let mut x = f.rect.left();
    while x <= f.rect.right() {
        let bell = |e: &f64| 1.0 / (1.0 + ((x - f.x(*e)) / 2.5).powi(2));
        let y: f32 = all.iter().map(|e| bell(&e.shift_ppm)).fold(0.0, f32::max);
        line.push(pos2(x, low - 26.0 * y));
        x += 1.0;
    }
    p.add(Shape::line(line, Stroke::new(1.0, theme::estimate().gamma_multiply(0.6))));
    for e in &all {
        let x = f.x(e.shift_ppm);
        p.vline(x, low - 26.0..=low, Stroke::new(1.3, theme::estimate()));
        p.circle_filled(pos2(x, low - 26.0), 1.8, theme::estimate());
    }
    p.text(
        back.left_top() + vec2(5.0, 3.0),
        Align2::LEFT_TOP,
        format!("Pred {name}"),
        Face::MonoBold.size(9.5),
        theme::estimate(),
    );
}

fn multiplets(app: &BondSmith, p: &Painter, f: &Frame) {
    bands(app, p, f);
    if !boxed_labels(app) {
        return;
    }
    for m in &app.multiplets {
        let r = label_rect(app, f, m);
        if r == Rect::NOTHING {
            continue;
        }
        let on = app.selected.as_deref() == Some(&m.id);
        let fill = if on { theme::soft(0x00e9_dff3) } else { theme::paper() };
        p.rect(r, 3.0, fill, Stroke::new(1.0, theme::multiplet()), StrokeKind::Inside);
        let first = format!("{} ({})", m.label.as_deref().unwrap_or("?"), m.multiplicity);
        p.text(
            r.center_top() + vec2(0.0, 3.0),
            Align2::CENTER_TOP,
            first,
            FontId::proportional(11.0),
            theme::multiplet(),
        );
        let second = format!("{:.2}", m.ppm_center);
        p.text(
            r.center_top() + vec2(0.0, 16.0),
            Align2::CENTER_TOP,
            second,
            FontId::proportional(11.0),
            theme::multiplet(),
        );
        let atoms = app.assigned(&m.id);
        if !atoms.is_empty() {
            // As many as fit; the panel has them all.
            let few = if atoms.len() > 9 { format!("{}...", &atoms[..7]) } else { atoms };
            p.text(
                r.center_top() + vec2(0.0, 30.0),
                Align2::CENTER_TOP,
                few,
                FontId::proportional(11.0),
                theme::integral(),
            );
        }
        let (x, y) = (f.x(m.ppm_center), r.bottom());
        p.line_segment([pos2(r.center().x, y), pos2(x, y + 14.0)], Stroke::new(0.8, theme::multiplet()));
        for &ppm in m.lines_ppm.iter().filter(|_| app.tool == Tool::Multiplets || on) {
            p.vline(f.x(ppm), y + 14.0..=y + 24.0, Stroke::new(1.0, theme::multiplet()));
        }
    }
}

fn fitted(app: &BondSmith, p: &Painter, f: &Frame) {
    for m in &app.impurities {
        for k in &m.matched_peaks {
            let x = f.x(k.observed_ppm);
            p.add(Shape::dashed_line(
                &[pos2(x, f.base()), pos2(x, f.rect.top() + 90.0)],
                Stroke::new(1.0, theme::negative()),
                4.0,
                4.0,
            ));
            p.text(
                pos2(x + 3.0, f.rect.top() + 90.0),
                Align2::LEFT_TOP,
                &m.short_name,
                FontId::proportional(11.0),
                theme::negative(),
            );
        }
    }
    let Some(fit) = &app.fit else { return };
    let curve = |values: &[f64]| -> Vec<Pos2> {
        fit.ppm_axis.iter().zip(values).map(|(x, y)| pos2(f.x(*x), f.y(*y))).collect()
    };
    for c in &fit.components {
        let line: Vec<f64> = fit.ppm_axis.iter().map(|x| scale::line_shape(c, *x)).collect();
        p.add(Shape::line(curve(&line), Stroke::new(1.0, theme::series()[4])));
    }
    p.add(Shape::line(curve(&fit.fitted_curve), Stroke::new(1.4, theme::peak())));
}

fn in_hand(app: &BondSmith, ui: &Ui, p: &Painter, f: &Frame, r: &egui::Response) {
    let font = FontId::proportional(12.0);
    if app.tool == Tool::Phase {
        let x = f.x(app.hand.pivot.unwrap_or_else(|| phase_now(app).2));
        let ends = [pos2(x, f.rect.top()), pos2(x, f.rect.bottom())];
        p.add(Shape::dashed_line(&ends, Stroke::new(1.5, theme::selection()), 6.0, 4.0));
        p.text(
            pos2(x + 5.0, f.rect.top() + 80.0),
            Align2::LEFT_TOP,
            "pivot",
            font.clone(),
            theme::selection(),
        );
        let (p0, p1, _) = phase_now(app);
        let text = format!("zero order {p0:.1}\u{b0}   first order {p1:.1}\u{b0}");
        p.text(f.rect.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, text, font.clone(), theme::selection());
    }
    if app.tool == Tool::Baseline {
        for ppm in knots(app) {
            p.circle(pos2(f.x(ppm), f.base()), 5.0, theme::paper(), Stroke::new(2.0, theme::selection()));
        }
    }
    if let Some((a, b)) = app.hand.measured {
        let (xa, xb) = (f.x(a), f.x(b));
        let y = f.rect.center().y;
        let stroke = Stroke::new(1.3, theme::selection());
        p.line_segment([pos2(xa, y), pos2(xb, y)], stroke);
        for x in [xa, xb] {
            p.vline(x, y - 40.0..=f.rect.bottom(), stroke);
        }
        let mhz = app.one.as_ref().map_or(0.0, |o| o.spectrometer_mhz);
        let (ppm, hz) = ((a - b).abs(), (a - b).abs() * mhz);
        let text = format!("{ppm:.4} ppm   {hz:.2} Hz");
        p.text(pos2(xa.midpoint(xb), y - 4.0), Align2::CENTER_BOTTOM, text, font.clone(), theme::selection());
    }
    let Some(at) = r.interact_pointer_pos().or(r.hover_pos()).filter(|at| f.rect.contains(*at)) else {
        return;
    };
    if app.hand.drag == Some(Drag::Box) {
        let (from, full) = (app.hand.from, app.tool != Tool::Peaks);
        let mut b = Rect::from_two_pos(from, at);
        if full {
            (b.min.y, b.max.y) = (f.rect.top(), f.rect.bottom());
        }
        p.rect(
            b,
            0.0,
            theme::selection().gamma_multiply(0.12),
            Stroke::new(1.0, theme::selection()),
            StrokeKind::Inside,
        );
    } else if app.hand.drag.is_none() {
        p.vline(at.x, f.rect.y_range(), Stroke::new(1.0, theme::line()));
    }
    // What a click would take.
    if matches!(app.tool, Tool::Peaks | Tool::Reference | Tool::Measure)
        && app.hand.drag.is_none()
        && let Some(ppm) = peak_at(app, f, at.x)
    {
        p.vline(f.x(ppm), f.rect.y_range(), Stroke::new(1.0, theme::peak().gamma_multiply(0.5)));
    }
    let mhz = app.one.as_ref().map_or(0.0, |o| o.spectrometer_mhz);
    let ppm = f.ppm(at.x);
    let text = format!("{ppm:.3} ppm   {:.1} Hz", ppm * mhz);
    let galley = ui.painter().layout_no_wrap(text, font, theme::text());
    let corner = pos2(f.rect.right() - galley.size().x - 8.0, f.rect.top() + 84.0);
    p.rect_filled(
        Rect::from_min_size(corner, galley.size()).expand(4.0),
        3.0,
        theme::paper().gamma_multiply_u8(220),
    );
    p.galley(corner, galley, theme::text());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_do_not_touch_and_stay_in_order() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 100.0));
        let out = spread(&[100.0, 101.0, 102.0, 300.0, 499.0, 499.5], 13.0, rect);
        assert_eq!(out.len(), 6);
        assert!(out.windows(2).all(|w| w[1] - w[0] >= 12.99), "{out:?}");
        assert!((out[1] - 101.0).abs() < 1e-3 && (out[3] - 300.0).abs() < 1e-3, "{out:?}");
        assert!(out[5] <= 500.0, "{out:?}");
    }
}
