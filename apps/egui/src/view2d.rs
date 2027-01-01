//! A 2D spectrum: contours, projections, and what the mouse does in them.

use std::sync::Arc;

use bondsmith_engine::v05_dto::CrossPeak2DDto;
use bondsmith_engine::v05_engine::Loaded2DSession;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use nmr_dsp::contour2d::{ContourConfig2D, ContourFrame2D, DEFAULT_MAX_SEGMENTS};

use crate::app::{BondSmith, Tool};
use crate::scale::{self, Span};
use crate::theme;

/// What one press of the level buttons changes the lowest contour by.
pub const STEP: f64 = 1.25;
const AXIS: f32 = 40.0;
const SIDE: f32 = 56.0;
const PROJECTION: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View2 {
    pub f2: Span,
    pub f1: Span,
    full2: Span,
    full1: Span,
    /// Lowest contour.
    pub level: f64,
    /// From one contour to the next.
    pub factor: f64,
    pub levels: usize,
    pub negative: bool,
    /// Draw the sum along the other axis beside the spectrum, not its highest points.
    pub sum: bool,
}

impl Default for View2 {
    fn default() -> Self {
        let s = Span { left: 1.0, right: 0.0 };
        let (factor, levels) = (1.4, 16);
        Self { f2: s, f1: s, full2: s, full1: s, level: 1.0, factor, levels, negative: true, sum: false }
    }
}

fn ends(axis: &[f64]) -> Span {
    Span::new(axis.first().copied().unwrap_or(1.0), axis.last().copied().unwrap_or(0.0))
}

impl View2 {
    #[must_use]
    pub fn whole(s: &Loaded2DSession) -> Self {
        let (f2, f1) = (ends(&s.processed.f2_ppm_axis), ends(&s.processed.f1_ppm_axis));
        let most = s.processed.f2_sky_proj.iter().fold(0.0_f64, |m, v| m.max(*v));
        // Above the noise, and where there is none, above the foot of the tallest peak.
        let level = (8.0 * s.processed.noise_sigma).max(most * 0.01).max(1e-9);
        Self { f2, f1, full2: f2, full1: f1, level, ..Self::default() }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Frame2 {
    pub rect: Rect,
    pub view: View2,
}

#[allow(clippy::cast_possible_truncation)]
impl Frame2 {
    #[must_use]
    pub fn at(&self, f2: f64, f1: f64) -> Pos2 {
        let (x, y) = (self.view.f2.fraction(f2), self.view.f1.fraction(f1));
        // The high shift is at the left, and in F1 at the bottom.
        pos2(
            self.rect.left() + (x * f64::from(self.rect.width())) as f32,
            self.rect.top() + ((1.0 - y) * f64::from(self.rect.height())) as f32,
        )
    }
    #[must_use]
    pub fn ppm(&self, at: Pos2) -> (f64, f64) {
        let x = f64::from((at.x - self.rect.left()) / self.rect.width());
        let y = f64::from((at.y - self.rect.top()) / self.rect.height());
        (self.view.f2.at(x), self.view.f1.at(1.0 - y))
    }
}

/// The contours on screen, kept until something changes.
#[derive(Debug, Default)]
pub struct Contours {
    /// The spectrum they are of.
    pub session: Option<Arc<Loaded2DSession>>,
    drawn: Option<(View2, Rect, Arc<Mesh>)>,
    /// Where the spectrum was last drawn, for tests.
    pub frame: Option<Frame2>,
    from: Option<Pos2>,
    pan: bool,
}

impl Contours {
    /// The spectrum has changed.
    pub fn stale(&mut self) {
        self.session = None;
        self.drawn = None;
    }
}

fn mesh(frame: &ContourFrame2D, f: &Frame2) -> Mesh {
    let mut mesh = Mesh::default();
    let count = frame.levels.iter().filter(|l| l.is_positive).count().max(1);
    for (i, level) in frame.levels.iter().enumerate() {
        // Higher contours stand out more from the paper.
        #[allow(clippy::cast_precision_loss)]
        let up = (i % count) as f32 / count as f32;
        let color = if level.is_positive { theme::positive() } else { theme::negative() };
        let color = color.lerp_to_gamma(
            if theme::is_dark() { Color32::WHITE } else { Color32::from_rgb(0x10, 0x18, 0x28) },
            up * 0.75,
        );
        for s in &level.segments {
            let a = f.at(f64::from(s[0]), f64::from(s[1]));
            let b = f.at(f64::from(s[2]), f64::from(s[3]));
            let along = (b - a).normalized();
            let (side, along) = (along.rot90() * 0.55, along * 0.2);
            #[allow(clippy::cast_possible_truncation)]
            let n = mesh.vertices.len() as u32;
            for pos in [a - along + side, b + along + side, b + along - side, a - along - side] {
                mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
            }
            mesh.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
        }
    }
    mesh
}

pub fn show(app: &mut BondSmith, ui: &mut Ui) {
    let Some(s) = app.session2() else {
        ui.centered_and_justified(|ui| ui.label("The data of this spectrum is not in the study."));
        return;
    };
    let all = ui.available_rect_before_wrap();
    let r = ui.allocate_rect(all, Sense::click_and_drag());
    let rect =
        Rect::from_min_max(all.min + vec2(PROJECTION + 6.0, PROJECTION + 6.0), all.max - vec2(SIDE, AXIS));
    let mut f = Frame2 { rect, view: app.view2 };
    wheel(app, ui, &r, &f);
    pointer(app, ui, &r, &f, &s);
    f.view = app.view2;
    app.contours.frame = Some(f);

    let p = ui.painter_at(all);
    let inside = ui.painter_at(rect);
    let fresh = app.contours.drawn.as_ref().is_some_and(|(v, at, _)| *v == f.view && *at == rect);
    if !fresh {
        let v = f.view;
        let config = ContourConfig2D {
            base_level: v.level,
            level_factor: v.factor,
            num_levels: v.levels,
            include_negative: v.negative,
            f2_min_ppm: v.f2.right,
            f2_max_ppm: v.f2.left,
            f1_min_ppm: v.f1.right,
            f1_max_ppm: v.f1.left,
            max_segments: DEFAULT_MAX_SEGMENTS,
        };
        let d = &s.processed;
        match s.pyramid.extract_contours(&d.real, &d.f2_ppm_axis, &d.f1_ppm_axis, &config) {
            Ok((frame, _)) => app.contours.drawn = Some((v, rect, Arc::new(mesh(&frame, &f)))),
            Err(e) => app.error = Some(format!("The contours could not be drawn: {e}")),
        }
    }
    axes(&p, &f, &s);
    diagonal(&inside, &f, &s);
    if let Some((.., mesh)) = &app.contours.drawn {
        inside.add(Shape::mesh(mesh.clone()));
    }
    projections(app, &p, &f, &s, all);
    labels(&inside, &f, &s);
    in_hand(app, &inside, &p, &f, &s, &r);
}

fn wheel(app: &mut BondSmith, ui: &Ui, r: &egui::Response, f: &Frame2) {
    let Some(at) = r.hover_pos() else { return };
    let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
    let v = &mut app.view2;
    if (zoom - 1.0).abs() > 1e-4 {
        let (f2, f1) = f.ppm(at);
        v.f2 = v.f2.zoomed(f2, 1.0 / f64::from(zoom), v.full2);
        v.f1 = v.f1.zoomed(f1, 1.0 / f64::from(zoom), v.full1);
    } else if scroll.y != 0.0 {
        v.level *= (-f64::from(scroll.y) * 0.005).exp();
    }
}

fn pointer(app: &mut BondSmith, ui: &Ui, r: &egui::Response, f: &Frame2, s: &Loaded2DSession) {
    let at = r.interact_pointer_pos().or(r.hover_pos());
    if r.hovered() {
        ui.set_cursor_icon(if app.tool == Tool::Pan { CursorIcon::Grab } else { CursorIcon::Crosshair });
    }
    if r.drag_started() {
        app.contours.from = ui.input(|i| i.pointer.press_origin()).or(at);
        app.contours.pan = app.tool == Tool::Pan || r.drag_started_by(PointerButton::Middle);
        if app.contours.pan {
            app.mark_view();
        }
    }
    if r.dragged() && app.contours.pan {
        let (by, v) = (r.drag_delta(), &mut app.view2);
        v.f2 = v.f2.shifted(f64::from(by.x / f.rect.width()) * v.f2.width(), v.full2);
        v.f1 = v.f1.shifted(-f64::from(by.y / f.rect.height()) * v.f1.width(), v.full1);
    }
    if r.drag_stopped()
        && let (Some(from), Some(to)) = (app.contours.from.take(), at)
        && !std::mem::take(&mut app.contours.pan)
        && app.tool == Tool::Zoom
        && (to - from).length() > 6.0
    {
        let ((a2, a1), (b2, b1)) = (f.ppm(from), f.ppm(to));
        app.mark_view();
        let v = &mut app.view2;
        // A flat or narrow box is meant for one axis only.
        if (to.x - from.x).abs() > 6.0 {
            v.f2 = Span::new(a2.min(v.full2.left), b2.min(v.full2.left)).within(v.full2);
        }
        if (to.y - from.y).abs() > 6.0 {
            v.f1 = Span::new(a1.min(v.full1.left), b1.min(v.full1.left)).within(v.full1);
        }
    }
    if r.double_clicked() && app.tool != Tool::Peaks {
        app.mark_view();
        let level = app.view2;
        app.whole();
        let v = &mut app.view2;
        (v.level, v.factor, v.levels, v.negative, v.sum) =
            (level.level, level.factor, level.levels, level.negative, level.sum);
    } else if r.clicked()
        && app.tool == Tool::Peaks
        && let Some(at) = at
    {
        match top_at(f, s, at) {
            Some(peak)
                if s.cross_peaks.iter().any(|p| p.row_f1 == peak.row_f1 && p.col_f2 == peak.col_f2) => {}
            Some(peak) => {
                app.act2(|e| change_peaks(e, |all| all.push(peak)));
            }
            None => app.message = "There is no cross peak here".into(),
        }
    } else if r.secondary_clicked()
        && app.tool == Tool::Peaks
        && let Some(at) = at
        && let Some(id) = peak_near(f, s, at).map(|p| p.id.clone())
    {
        app.act2(|e| change_peaks(e, |all| all.retain(|p| p.id != id)));
    }
}

pub fn change_peaks(
    engine: &bondsmith_engine::EngineCore,
    change: impl FnOnce(&mut Vec<CrossPeak2DDto>),
) -> Result<(), String> {
    let mut inner = engine.v05.inner.lock().map_err(|e| e.to_string())?;
    change(&mut inner.active_2d.as_mut().ok_or("No 2D spectrum is open")?.cross_peaks);
    Ok(())
}

fn peak_near<'a>(f: &Frame2, s: &'a Loaded2DSession, at: Pos2) -> Option<&'a CrossPeak2DDto> {
    let far = |p: &CrossPeak2DDto| (f.at(p.f2_ppm, p.f1_ppm) - at).length();
    s.cross_peaks.iter().filter(|p| far(p) < 14.0).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Index of the point nearest to a shift on a falling axis.
#[must_use]
pub fn index(axis: &[f64], ppm: f64) -> usize {
    let k = axis.partition_point(|v| *v > ppm);
    if k > 0 && (k == axis.len() || axis[k - 1] - ppm < ppm - axis[k]) { k - 1 } else { k }
}

/// The highest point within a few pixels, if it stands out of the noise.
fn top_at(f: &Frame2, s: &Loaded2DSession, at: Pos2) -> Option<CrossPeak2DDto> {
    let d = &s.processed;
    let ((l2, l1), (r2, r1)) = (f.ppm(at + vec2(-9.0, 9.0)), f.ppm(at + vec2(9.0, -9.0)));
    let (cols, rows) = (
        index(&d.f2_ppm_axis, l2)..=index(&d.f2_ppm_axis, r2).min(d.cols_f2 - 1),
        index(&d.f1_ppm_axis, l1)..=index(&d.f1_ppm_axis, r1).min(d.rows_f1 - 1),
    );
    let value = |(r, c): (usize, usize)| d.real[r * d.cols_f2 + c];
    let all = rows.flat_map(|r| cols.clone().map(move |c| (r, c)));
    let (row, col) = all.max_by(|a, b| value(*a).abs().total_cmp(&value(*b).abs()))?;
    let v = value((row, col));
    let snr = v.abs() / d.noise_sigma.max(1e-12);
    (snr > 5.0).then(|| CrossPeak2DDto {
        id: format!("hand-{row}-{col}"),
        f2_ppm: d.f2_ppm_axis[col],
        f1_ppm: d.f1_ppm_axis[row],
        intensity: v,
        volume: 0.0,
        snr,
        row_f1: row,
        col_f2: col,
        is_negative: v < 0.0,
        is_positive: v > 0.0,
        label: None,
        assigned: false,
    })
}

fn axes(p: &Painter, f: &Frame2, s: &Loaded2DSession) {
    let (font, line) = (FontId::proportional(11.0), Stroke::new(1.0, theme::gray()));
    p.rect_stroke(f.rect, 0.0, line, StrokeKind::Outside);
    let v = f.view;
    let t = scale::ticks(v.f2.right, v.f2.left, f64::from(f.rect.width()) / 80.0);
    let y = f.rect.bottom();
    for &ppm in &t.major {
        let x = f.at(ppm, v.f1.left).x;
        p.vline(x, f.rect.y_range(), Stroke::new(1.0, theme::light()));
        p.vline(x, y..=y + 5.0, line);
        p.text(
            pos2(x, y + 7.0),
            Align2::CENTER_TOP,
            format!("{ppm:.*}", t.decimals),
            font.clone(),
            theme::text(),
        );
    }
    let name = |n: &str, axis| format!("{axis} {} (ppm)", scale::nucleus(n));
    p.text(
        pos2(f.rect.center().x, y + 22.0),
        Align2::CENTER_TOP,
        name(&s.f2_nucleus, "F2"),
        font.clone(),
        theme::gray(),
    );
    let t = scale::ticks(v.f1.right, v.f1.left, f64::from(f.rect.height()) / 50.0);
    let x = f.rect.right();
    for &ppm in &t.major {
        let y = f.at(v.f2.left, ppm).y;
        p.hline(f.rect.x_range(), y, Stroke::new(1.0, theme::light()));
        p.hline(x..=x + 5.0, y, line);
        p.text(
            pos2(x + 7.0, y),
            Align2::LEFT_CENTER,
            format!("{ppm:.*}", t.decimals),
            font.clone(),
            theme::text(),
        );
    }
    let galley = p.layout_no_wrap(name(&s.f1_nucleus, "F1"), font, theme::gray());
    let at = pos2(x + 38.0, f.rect.center().y + galley.size().x / 2.0);
    p.add(egui::epaint::TextShape::new(at, galley, theme::gray()).with_angle(-std::f32::consts::FRAC_PI_2));
}

fn diagonal(p: &Painter, f: &Frame2, s: &Loaded2DSession) {
    if s.f1_nucleus == s.f2_nucleus && !s.experiment_type.to_ascii_uppercase().contains("JRES") {
        let (v, line) = (f.view, Stroke::new(1.0, theme::line()));
        let (a, b) = (v.f2.left.max(v.f1.left), v.f2.right.min(v.f1.right));
        p.line_segment([f.at(a, a), f.at(b, b)], line);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn projections(app: &BondSmith, p: &Painter, f: &Frame2, s: &Loaded2DSession, all: Rect) {
    let d = &s.processed;
    let (top, side) =
        if f.view.sum { (&d.f2_sum_proj, &d.f1_sum_proj) } else { (&d.f2_sky_proj, &d.f1_sky_proj) };
    // A 1D spectrum of the same nucleus is sharper than what can be had from the 2D.
    let own = |nucleus: &str| {
        let wanted = app.forms.projections_1d;
        app.traces.iter().find(|t| wanted && t.nucleus == nucleus).map(|t| (&t.ppm_points, &t.intensities))
    };
    let height = |values: &[f64], ppm: &[f64], span: Span| {
        let seen = values.iter().zip(ppm).filter(|(_, x)| span.contains(**x));
        f64::from(PROJECTION - 8.0) / seen.fold(1e-12_f64, |m, (v, _)| m.max(v.abs()))
    };
    let draw = |ppm: &[f64], values: &[f64], span: Span, flat: bool| {
        let unit = height(values, ppm, span);
        let line: Vec<Pos2> = ppm
            .iter()
            .zip(values)
            .filter(|(x, _)| span.contains(**x))
            .map(|(x, v)| {
                let h = (v * unit) as f32;
                if flat {
                    pos2(f.at(*x, f.view.f1.left).x, f.rect.top() - 4.0 - h.max(-4.0))
                } else {
                    pos2(f.rect.left() - 4.0 - h.max(-4.0), f.at(f.view.f2.left, *x).y)
                }
            })
            .collect();
        p.with_clip_rect(all).add(Shape::line(line, Stroke::new(1.0, theme::trace())));
    };
    let (x, v) = own(&s.f2_nucleus).unwrap_or((&d.f2_ppm_axis, top));
    draw(x, v, f.view.f2, true);
    let (x, v) = own(&s.f1_nucleus).unwrap_or((&d.f1_ppm_axis, side));
    draw(x, v, f.view.f1, false);
}

fn labels(p: &Painter, f: &Frame2, s: &Loaded2DSession) {
    let seen: Vec<_> = s
        .cross_peaks
        .iter()
        .filter(|k| f.view.f2.contains(k.f2_ppm) && f.view.f1.contains(k.f1_ppm))
        .collect();
    for k in &seen {
        let (at, line) = (f.at(k.f2_ppm, k.f1_ppm), Stroke::new(1.2, theme::peak()));
        p.line_segment([at - vec2(4.0, 0.0), at + vec2(4.0, 0.0)], line);
        p.line_segment([at - vec2(0.0, 4.0), at + vec2(0.0, 4.0)], line);
        // Numbers only when there is room to read them.
        if seen.len() <= 40 {
            let text = format!("{:.2}, {:.1}", k.f2_ppm, k.f1_ppm);
            p.text(
                at + vec2(6.0, -6.0),
                Align2::LEFT_BOTTOM,
                text,
                FontId::proportional(10.0),
                theme::peak(),
            );
        }
    }
}

fn in_hand(app: &BondSmith, p: &Painter, all: &Painter, f: &Frame2, s: &Loaded2DSession, r: &egui::Response) {
    let Some(at) = r.interact_pointer_pos().or(r.hover_pos()).filter(|at| f.rect.contains(*at)) else {
        return;
    };
    if let (Some(from), Tool::Zoom, false) = (app.contours.from, app.tool, app.contours.pan) {
        let b = Rect::from_two_pos(from, at);
        p.rect(
            b,
            0.0,
            theme::selection().gamma_multiply(0.12),
            Stroke::new(1.0, theme::selection()),
            StrokeKind::Inside,
        );
    }
    let line = Stroke::new(1.0, theme::line());
    p.vline(at.x, f.rect.y_range(), line);
    p.hline(f.rect.x_range(), at.y, line);
    let (f2, f1) = f.ppm(at);
    let d = &s.processed;
    let (row, col) = (index(&d.f1_ppm_axis, f1), index(&d.f2_ppm_axis, f2));
    let v = d.real.get(row * d.cols_f2 + col).copied().unwrap_or(0.0);
    let text = format!("F2 {f2:.3}\nF1 {f1:.2}\n{:.0}\u{d7} noise", v / d.noise_sigma.max(1e-12));
    let corner = pos2(f.rect.left() - PROJECTION, f.rect.top() - PROJECTION);
    all.text(corner, Align2::LEFT_TOP, text, FontId::proportional(11.0), theme::text());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_nearest_point() {
        let axis = [10.0, 8.0, 6.0, 4.0];
        let found: Vec<usize> = [11.0, 9.1, 8.9, 6.0, 4.9, 1.0].iter().map(|p| index(&axis, *p)).collect();
        assert_eq!(found, [0, 0, 1, 2, 3, 3]);
    }
}
