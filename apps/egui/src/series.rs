//! Spectra measured one after another: a reaction over time, relaxation, or diffusion.
//!
//! A signal is marked once and measured in each spectrum. The fit follows every change.

use bondsmith_engine::backend::Study1DTraceDto;
use bondsmith_engine::v05_dto::{Pseudo2DRequestDto, Pseudo2DResultDto};
use bondsmith_engine::v05_engine::nmr_fit_pseudo2d_impl;
use egui::{
    Align, Align2, Color32, Context, Layout, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use nmr_dsp::pseudo2d::{DosyNucleus, DosyParams};

use crate::app::BondSmith;
use crate::scale;
use crate::sheet::Sheet;
use crate::shell::Do;
use crate::theme::{self, Face, Look, button, small, title};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Reaction,
    T1,
    T2,
    Diffusion,
}

impl Kind {
    const ALL: [(Self, &str); 4] =
        [(Self::Reaction, "Kinetics"), (Self::T1, "T1"), (Self::T2, "T2"), (Self::Diffusion, "Diffusion")];

    fn about(self) -> &'static str {
        match self {
            Self::Reaction => "First order: the share of the reactant falls as exp(-kt).",
            Self::T1 => "Inversion recovery. Negative signals count as negative.",
            Self::T2 => "Echo train (CPMG). Give the whole echo time of each spectrum.",
            Self::Diffusion => "Stejskal-Tanner, for rectangular gradient pulses.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Hours,
    Minutes,
    Seconds,
    Millis,
}

impl Unit {
    const ALL: [(Self, &str); 4] =
        [(Self::Hours, "h"), (Self::Minutes, "min"), (Self::Seconds, "s"), (Self::Millis, "ms")];

    fn seconds(self) -> f64 {
        match self {
            Self::Hours => 3600.0,
            Self::Minutes => 60.0,
            Self::Seconds => 1.0,
            Self::Millis => 1e-3,
        }
    }

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|u| u.0 == self).map_or("", |u| u.1)
    }
}

#[derive(Debug)]
pub struct Row {
    pub trace: Study1DTraceDto,
    pub on: bool,
    /// The time or the gradient, as typed.
    pub at: String,
    /// When it was measured, in seconds.
    date: Option<f64>,
}

/// A signal, and how many hydrogens it stands for.
#[derive(Debug, Clone, Copy)]
pub struct Signal {
    pub high: f64,
    pub low: f64,
    pub count: u8,
}

#[derive(Debug)]
pub struct Series {
    pub kind: Kind,
    pub unit: Unit,
    pub rows: Vec<Row>,
    step: f64,
    /// The reactant or the one signal, then the product.
    pub signals: [Option<Signal>; 2],
    marking: usize,
    from: Option<f64>,
    /// Gradient pulse and diffusion delay in milliseconds, viscosity in mPa s, temperature in kelvin.
    pub pulse: [f64; 4],
    /// Area per hydrogen for each row that is on, at its time or gradient.
    pub points: Vec<(f64, [f64; 2])>,
    pub fit: Option<Result<Pseudo2DResultDto, String>>,
}

/// The area between two places, by trapezoids. Ends between two points count in part.
#[must_use]
pub fn area(ppm: &[f64], values: &[f64], high: f64, low: f64) -> f64 {
    let mut sum = 0.0;
    for (x, y) in ppm.windows(2).zip(values.windows(2)) {
        let (a, b) = (x[0].max(x[1]), x[0].min(x[1]));
        let (top, end) = (a.min(high), b.max(low));
        if top <= end || a <= b {
            continue;
        }
        let at = |p: f64| y[0] + (y[1] - y[0]) * (p - x[0]) / (x[1] - x[0]);
        sum += 0.5 * (at(top) + at(end)) * (top - end);
    }
    sum
}

/// A time in the unit that reads best.
fn time(s: f64) -> String {
    match s {
        s if s < 1.0 => format!("{:.3} ms", s * 1e3),
        s if s < 120.0 => format!("{s:.3} s"),
        s if s < 7200.0 => format!("{:.2} min", s / 60.0),
        s => format!("{:.2} h", s / 3600.0),
    }
}

/// When a Bruker spectrum was finished.
fn date(folder: &str) -> Option<f64> {
    let text = std::fs::read(std::path::Path::new(folder).join("acqus")).ok()?;
    let text = String::from_utf8_lossy(&text);
    let line = text.lines().find_map(|l| l.strip_prefix("##$DATE="))?;
    line.trim().parse().ok().filter(|d| *d > 0.0)
}

/// The number at the end of a name, so that 10 comes after 9.
fn last_number(name: &str) -> Option<u64> {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    name[name.len() - digits..].parse().ok()
}

impl BondSmith {
    /// Open the window for the 1D spectra of the study.
    pub fn open_series(&mut self) {
        let places: Vec<(String, String)> = self
            .files
            .iter()
            .filter(|f| f.active)
            .flat_map(|f| f.compounds.iter().flat_map(|c| c.spectra.iter()))
            .filter_map(|s| Some((s.id.clone(), s.source_path.clone()?)))
            .collect();
        // With all their points: areas of a thinned line would be wrong.
        let traces = self.engine.get_study_1d_traces(1 << 20);
        let nucleus = traces.iter().find(|t| t.is_active).or(traces.first()).map(|t| t.nucleus.clone());
        let own = self.engine.active_compound_id().to_owned();
        let alike: Vec<_> = traces.into_iter().filter(|t| Some(&t.nucleus) == nucleus.as_ref()).collect();
        // Those of other compounds are left out at first, if this one has a series of its own.
        let alone = alike.iter().filter(|t| t.compound_id == own).count() > 1;
        let mut rows: Vec<Row> = alike
            .into_iter()
            .map(|trace| {
                let place = places.iter().find(|p| p.0 == trace.spectrum_id);
                let on = !alone || trace.compound_id == own;
                Row { at: String::new(), on, date: place.and_then(|p| date(&p.1)), trace }
            })
            .collect();
        rows.sort_by(|a, b| {
            let key = |r: &Row| (!r.on, r.date.is_none(), r.date.unwrap_or(0.0));
            key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal).then_with(|| {
                let number = |r: &Row| last_number(r.trace.folder_name.as_deref().unwrap_or(&r.trace.label));
                number(a).cmp(&number(b))
            })
        });
        for (i, r) in rows.iter_mut().enumerate() {
            r.at = format!("{}", i * 5);
        }
        self.series = Some(Series {
            kind: Kind::Reaction,
            unit: Unit::Minutes,
            rows,
            step: 5.0,
            signals: [None; 2],
            marking: 0,
            from: None,
            pulse: [2.0, 100.0, 0.0, 298.15],
            points: Vec::new(),
            fit: None,
        });
    }

    pub(crate) fn series_window(&mut self, ctx: &Context) {
        let Some(mut s) = self.series.take() else { return };
        let sheet = Sheet {
            id: "series",
            title: "Series & Kinetics",
            badge: "1D",
            about: "Mark a signal once, and follow it through all spectra of the study.",
            wide: 1040.0,
        };
        let (mut copy, mut more) = (false, false);
        let shared = std::cell::RefCell::new(&mut s);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| shared.borrow_mut().body(ui),
            |_, ui| {
                let any = !shared.borrow().points.is_empty();
                copy = ui.add_enabled_ui(any, |ui| button(ui, "Copy Table", Look::main())).inner.clicked();
                more = button(ui, "Open NMR Folder...", Look::plain()).clicked();
            },
        );
        if copy {
            ctx.copy_text(s.table());
            self.message = "Copied the table".into();
        }
        if more {
            self.run_command(Do::OpenFolder, ctx);
        } else if open {
            self.series = Some(s);
        }
    }
}

impl Series {
    fn two(&self) -> bool {
        self.kind == Kind::Reaction
    }

    /// Measure and fit again.
    pub fn refit(&mut self) {
        self.fit = None;
        self.points.clear();
        let [Some(a), b] = self.signals else { return };
        let b = match (self.two(), b) {
            (true, None) => return,
            (true, b) => b,
            (false, _) => None,
        };
        let of = |t: &Study1DTraceDto, s: Signal| {
            area(&t.ppm_points, &t.intensities, s.high, s.low) / f64::from(s.count.max(1))
        };
        for r in self.rows.iter().filter(|r| r.on) {
            let Ok(at) = r.at.trim().replace(',', ".").parse::<f64>() else {
                self.fit = Some(Err(format!("\"{}\" is not a number", r.at)));
                self.points.clear();
                return;
            };
            self.points.push((at, [of(&r.trace, a), b.map_or(0.0, |b| of(&r.trace, b))]));
        }
        self.points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let times: Vec<f64> = self.points.iter().map(|p| p.0 * self.unit.seconds()).collect();
        let one = |i: usize| self.points.iter().map(|p| p.1[i]).collect::<Vec<f64>>();
        let request = match self.kind {
            Kind::Reaction => {
                Pseudo2DRequestDto::Kinetics { times_s: times, reactant_areas: one(0), product_areas: one(1) }
            }
            Kind::T1 => Pseudo2DRequestDto::T1 { delays_s: times, intensities: one(0) },
            Kind::T2 => Pseudo2DRequestDto::T2 { echo_times_s: times, intensities: one(0) },
            Kind::Diffusion => {
                let [pulse, delay, thick, warm] = self.pulse;
                let fluorine = self.rows.first().is_some_and(|r| r.trace.nucleus.contains("19F"));
                Pseudo2DRequestDto::Dosy {
                    // A gauss per centimeter is a hundredth of a tesla per meter.
                    grad_strengths_t_per_m: self.points.iter().map(|p| p.0 * 0.01).collect(),
                    intensities: one(0),
                    params: DosyParams {
                        nucleus: if fluorine { DosyNucleus::F19 } else { DosyNucleus::H1 },
                        delta_s: pulse * 1e-3,
                        big_delta_s: delay * 1e-3,
                        eta_pa_s: (thick > 0.0).then_some(thick * 1e-3),
                        temp_k: (thick > 0.0).then_some(warm),
                    },
                }
            }
        };
        self.fit = Some(nmr_fit_pseudo2d_impl(&request));
    }

    /// What is drawn for a measured point.
    fn shown(&self, p: &(f64, [f64; 2])) -> f64 {
        if self.two() { 100.0 * p.1[1] / (p.1[0] + p.1[1]) } else { p.1[0] }
    }

    /// The fitted line at a time or gradient as typed.
    fn model(&self, at: f64) -> Option<f64> {
        let t = at * self.unit.seconds();
        Some(match self.fit.as_ref()?.as_ref().ok()? {
            Pseudo2DResultDto::Kinetics(r) => {
                100.0 * (1.0 - r.initial_reactant_fraction * (-r.k_per_s * t).exp())
            }
            Pseudo2DResultDto::T1(r) => {
                r.i0 * (1.0 - 2.0 * r.inversion_efficiency_alpha * (-t / r.t1_s).exp())
            }
            Pseudo2DResultDto::T2(r) => r.i0 * (-t / r.t2_s).exp() + r.offset,
            Pseudo2DResultDto::Dosy(r) => {
                let (b, g) = r.b_values_s_per_m2.iter().zip(&self.points).find(|(_, p)| p.0 != 0.0)?;
                r.i0 * (-r.diffusion_m2_per_s * b * (at / g.0).powi(2)).exp()
            }
        })
    }

    /// The outcome in words, and how well it fits.
    #[must_use]
    pub fn outcome(&self) -> Option<Result<(String, f64), String>> {
        Some(self.fit.as_ref()?.as_ref().map_err(Clone::clone).map(|r| match r {
            Pseudo2DResultDto::Kinetics(r) => {
                (format!("k = {:.3e} /s     half-life {}", r.k_per_s, time(r.t_half_s)), r.r_squared)
            }
            Pseudo2DResultDto::T1(r) => (
                format!("T1 = {}     inverted {:.0}%", time(r.t1_s), r.inversion_efficiency_alpha * 100.0),
                r.r_squared,
            ),
            Pseudo2DResultDto::T2(r) => (format!("T2 = {}", time(r.t2_s)), r.r_squared),
            Pseudo2DResultDto::Dosy(r) => {
                let size = r.hydrodynamic_radius_angstrom;
                let size = size.map_or_else(String::new, |a| format!("     radius {a:.1} \u{c5}"));
                let d = r.diffusion_m2_per_s;
                (format!("D = {d:.3e} m\u{b2}/s     log D = {:.2}{size}", r.log10_d), r.r_squared)
            }
        }))
    }

    /// For a spreadsheet.
    #[must_use]
    pub fn table(&self) -> String {
        let x = if self.kind == Kind::Diffusion { "G/cm" } else { self.unit.name() };
        let mut text = if self.two() {
            format!("{x}\treactant\tproduct\tconversion %\tfit %\n")
        } else {
            format!("{x}\tarea\tfit\n")
        };
        for p in &self.points {
            let fit = self.model(p.0).map_or_else(String::new, |v| format!("{v:.5}"));
            text += &if self.two() {
                format!("{}\t{:.5}\t{:.5}\t{:.3}\t{fit}\n", p.0, p.1[0], p.1[1], self.shown(p))
            } else {
                format!("{}\t{:.5}\t{fit}\n", p.0, p.1[0])
            };
        }
        if let Some(Ok((words, r2))) = self.outcome() {
            text += &format!("{words}\tR2 {r2:.5}\n");
        }
        text
    }

    fn body(&mut self, ui: &mut Ui) {
        if self.rows.len() < 2 {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(Face::Semibold.text("A series needs several 1D spectra", 14.0, theme::text()));
                ui.label(small("Open the folder that holds them. All can be taken at once."));
            });
            ui.add_space(40.0);
            return;
        }
        let high = (ui.ctx().content_rect().height() - 250.0).clamp(330.0, 640.0);
        let all = ui.available_width();
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(vec2(290.0, high), Layout::top_down(Align::Min), |ui| {
                ui.set_width(290.0);
                changed = self.choices(ui, high);
            });
            ui.vertical(|ui| {
                ui.set_width(all - 306.0);
                changed |= self.signals(ui);
                changed |= self.stack(ui, high * 0.48);
                self.chart(ui, high * 0.40);
            });
        });
        if changed {
            self.refit();
        }
    }

    /// What kind of series it is, and the time of each spectrum.
    fn choices(&mut self, ui: &mut Ui, high: f32) -> bool {
        let mut changed = false;
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if let Some(new) = theme::segmented(ui, self.kind, &Kind::ALL, false) {
            self.kind = new;
            self.marking = 0;
            changed = true;
        }
        ui.add(egui::Label::new(small(self.kind.about())).wrap());
        if self.kind == Kind::Diffusion {
            egui::Grid::new("pulse").num_columns(2).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                let names = [
                    "Gradient pulse \u{3b4} (ms)",
                    "Diffusion delay \u{394} (ms)",
                    "Viscosity (mPa s)",
                    "Temperature (K)",
                ];
                for (name, v) in names.into_iter().zip(&mut self.pulse) {
                    let l = ui.label(Face::Regular.text(name, 11.0, theme::ink2()));
                    let drag = egui::DragValue::new(v).speed(0.1).range(0.0..=10_000.0).max_decimals(3);
                    changed |= ui.add(drag).labelled_by(l.id).changed();
                    ui.end_row();
                }
            });
            ui.label(small("With the viscosity, the size of the molecule is given too."));
        } else if let Some(new) = theme::segmented(ui, self.unit, &Unit::ALL, false) {
            self.unit = new;
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.label(Face::Regular.text("Every", 11.0, theme::ink2()));
            ui.add(egui::DragValue::new(&mut self.step).speed(0.1).range(0.0..=1e6));
            if button(ui, "Fill In", Look::link()).clicked() {
                for (i, r) in self.rows.iter_mut().filter(|r| r.on).enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let v = i as f64 * self.step;
                    r.at = format!("{}", (v * 1e6).round() / 1e6);
                }
                changed = true;
            }
            let known = self.rows.iter().filter(|r| r.on).all(|r| r.date.is_some());
            if self.two() {
                let r = ui.add_enabled_ui(known, |ui| button(ui, "From Files", Look::link())).inner;
                let r = r.on_hover_text("When each was measured, counted from the first");
                if r.on_disabled_hover_text("The files do not tell when they were measured").clicked() {
                    self.dated();
                    changed = true;
                }
            }
        });
        let count = self.rows.iter().filter(|r| r.on).count();
        title(ui, &format!("Spectra ({count} / {})", self.rows.len()));
        let total = self.rows.len();
        let rest = (high - (ui.cursor().top() - ui.min_rect().top())).max(80.0);
        egui::ScrollArea::vertical().id_salt("rows").max_height(rest).auto_shrink(false).show(ui, |ui| {
            for (i, r) in self.rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut r.at).desired_width(56.0);
                    let field = ui.add(edit.font(Face::Mono.size(11.0)));
                    field.widget_info(|| {
                        egui::WidgetInfo::text_edit(
                            true,
                            "",
                            r.at.clone(),
                            format!("Time of spectrum {}", i + 1),
                        )
                    });
                    changed |= field.changed();
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, tone(i, total));
                    changed |= theme::check(ui, &mut r.on, r.trace.label.as_str()).changed();
                });
            }
        });
        changed
    }

    /// Times as the files tell them.
    fn dated(&mut self) {
        let first = self.rows.iter().filter(|r| r.on).filter_map(|r| r.date).fold(f64::INFINITY, f64::min);
        for r in &mut self.rows {
            if let Some(d) = r.date {
                r.at = format!("{:.3}", (d - first) / self.unit.seconds());
            }
        }
    }

    fn signals(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            let names: &[&str] = if self.two() { &["Reactant", "Product"] } else { &["Signal"] };
            for (i, name) in names.iter().enumerate() {
                let text = self.signals[i].map_or_else(
                    || format!("{name}: not marked"),
                    |s| format!("{name}: {:.2} to {:.2} ppm", s.high, s.low),
                );
                if theme::toggle(ui, &text, self.marking == i).clicked() {
                    self.marking = i;
                }
                if let Some(s) = &mut self.signals[i]
                    && names.len() > 1
                {
                    let drag = egui::DragValue::new(&mut s.count).range(1..=99).suffix(" H");
                    let r = ui.add(drag).on_hover_text("How many hydrogens this signal stands for");
                    changed |= r.changed();
                }
            }
            ui.label(small("Drag over a signal to mark it."));
        });
        changed
    }

    /// The spectra above each other. Dragging marks a signal.
    fn stack(&mut self, ui: &mut Ui, high: f32) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Spectra of the series"));
        let p = ui.painter_at(rect);
        p.rect(rect, 6.0, theme::paper(), Stroke::new(1.0, theme::line()), StrokeKind::Inside);
        let plot = Rect::from_min_max(rect.min + vec2(8.0, 8.0), rect.max - vec2(8.0, 22.0));
        let on: Vec<(usize, &Study1DTraceDto)> =
            self.rows.iter().enumerate().filter(|(_, r)| r.on).map(|(i, r)| (i, &r.trace)).collect();
        let ends = on.iter().flat_map(|(_, t)| [t.ppm_points.first(), t.ppm_points.last()]).flatten();
        let (lo, hi) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
        if hi <= lo {
            return false;
        }
        #[allow(clippy::cast_possible_truncation)]
        let x = |ppm: f64| plot.left() + ((hi - ppm) / (hi - lo)) as f32 * plot.width();
        let ppm = |x: f32| (hi - f64::from((x - plot.left()) / plot.width()) * (hi - lo)).clamp(lo, hi);
        let band = |a: f64, b: f64, ink: Color32| {
            p.rect_filled(Rect::from_x_y_ranges(x(a)..=x(b), plot.y_range()), 0.0, ink.gamma_multiply(0.18));
        };
        let inks = [theme::peak(), theme::ok()];
        for (i, s) in self.signals.iter().enumerate().take(if self.two() { 2 } else { 1 }) {
            if let Some(s) = s {
                band(s.high, s.low, inks[i]);
            }
        }
        // On one scale, since their heights are compared.
        let top = on.iter().flat_map(|(_, t)| t.intensities.iter()).fold(1e-12_f64, |m, v| m.max(v.abs()));
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        for (n, (i, t)) in on.iter().enumerate() {
            let step = plot.height() / (on.len() as f32 + 1.5);
            let base = plot.bottom() - step * (n as f32 + 0.6);
            let line = outline(t, plot, (lo, hi), |v| base - (v / top) as f32 * step * 1.9);
            p.add(Shape::line(line, Stroke::new(1.0, tone(*i, self.rows.len()))));
        }
        let t = scale::ticks(lo, hi, f64::from(plot.width()) / 80.0);
        for v in &t.major {
            p.vline(x(*v), plot.bottom()..=plot.bottom() + 4.0, Stroke::new(1.0, theme::axis()));
            let at = pos2(x(*v), plot.bottom() + 5.0);
            let text = format!("{:.*}", t.decimals, if v.abs() < 1e-9 { 0.0 } else { *v });
            p.text(at, Align2::CENTER_TOP, text, Face::Mono.size(10.0), theme::axis_text());
        }
        let here = r.interact_pointer_pos().map(|at| ppm(at.x));
        if r.drag_started() {
            self.from = ui.input(|i| i.pointer.press_origin()).map(|at| ppm(at.x));
        }
        let (Some(from), Some(here)) = (self.from, here) else { return false };
        band(from.max(here), from.min(here), inks[self.marking]);
        if !r.drag_stopped() {
            return false;
        }
        self.from = None;
        if (from - here).abs() * f64::from(plot.width()) < 3.0 * (hi - lo) {
            return false;
        }
        let count = self.signals[self.marking].map_or(1, |s| s.count);
        self.signals[self.marking] = Some(Signal { high: from.max(here), low: from.min(here), count });
        if self.two() && self.marking == 0 && self.signals[1].is_none() {
            self.marking = 1;
        }
        true
    }

    /// What was measured, with the fitted line.
    fn chart(&self, ui: &mut Ui, high: f32) {
        match self.outcome() {
            Some(Ok((text, fit))) => {
                ui.horizontal(|ui| {
                    ui.label(Face::MonoBold.text(text, 12.0, theme::text()));
                    let ink = if fit > 0.98 { theme::ok() } else { theme::warning() };
                    theme::badge(
                        ui,
                        format!("R\u{b2} {fit:.4}"),
                        Face::MonoBold.size(10.5),
                        ink,
                        theme::line(),
                    );
                });
            }
            Some(Err(why)) => {
                ui.label(Face::Regular.text(why, 11.5, theme::error()));
            }
            None => {
                let text = if self.two() { "Mark the reactant and the product." } else { "Mark the signal." };
                ui.label(small(text));
            }
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect(rect, 6.0, theme::paper(), Stroke::new(1.0, theme::line()), StrokeKind::Inside);
        if self.points.is_empty() {
            return;
        }
        let plot = Rect::from_min_max(rect.min + vec2(58.0, 12.0), rect.max - vec2(14.0, 34.0));
        let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
        for p in &self.points {
            (lo, hi) = (lo.min(self.shown(p)), hi.max(self.shown(p)));
        }
        if self.two() {
            (lo, hi) = (lo.min(0.0), hi.max(100.0));
        }
        let (start, end) = (self.points[0].0.min(0.0), self.points[self.points.len() - 1].0);
        axes(&p, plot, (start, end.max(start + 1e-9)), (lo, (hi - lo).mul_add(1.05, lo)), |at| {
            let points = self.points.iter().map(|p| at(p.0, self.shown(p))).collect();
            let line = (0..=120)
                .map_while(|i| {
                    let x = start + (end - start) * f64::from(i) / 120.0;
                    Some(at(x, self.model(x)?))
                })
                .collect();
            (points, line)
        });
        let x = if self.kind == Kind::Diffusion {
            "gradient (G/cm)".into()
        } else {
            format!("time ({})", self.unit.name())
        };
        let y = if self.two() { "conversion (%)" } else { "area" };
        let font = Face::Mono.size(10.5);
        p.text(
            pos2(plot.right(), rect.bottom() - 4.0),
            Align2::RIGHT_BOTTOM,
            x,
            font.clone(),
            theme::axis_text(),
        );
        p.text(pos2(plot.left() + 6.0, plot.top()), Align2::LEFT_TOP, y, font, theme::axis_text());
    }
}

/// Early spectra are blue and late ones red, as in a rainbow.
#[allow(clippy::cast_precision_loss)]
fn tone(i: usize, n: usize) -> Color32 {
    let t = i as f32 / (n.max(2) - 1) as f32;
    let (a, b) = (theme::selection(), theme::peak());
    a.lerp_to_gamma(b, t.min(1.0))
}

/// The lowest and the highest point in each step of a pixel, as one line.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn outline(t: &Study1DTraceDto, plot: Rect, (lo, hi): (f64, f64), y: impl Fn(f64) -> f32) -> Vec<Pos2> {
    let count = plot.width().max(1.0) as usize;
    let mut bins = vec![(f64::INFINITY, f64::NEG_INFINITY); count + 1];
    for (ppm, v) in t.ppm_points.iter().zip(&t.intensities) {
        let b =
            &mut bins[((hi - ppm) / (hi - lo) * f64::from(plot.width())).clamp(0.0, count as f64) as usize];
        *b = (b.0.min(*v), b.1.max(*v));
    }
    let mut line = Vec::with_capacity(2 * count);
    for (i, (a, b)) in bins.into_iter().enumerate() {
        if a <= b {
            #[allow(clippy::cast_precision_loss)]
            let x = plot.left() + i as f32;
            line.push(pos2(x, y(a)));
            if b > a {
                line.push(pos2(x, y(b)));
            }
        }
    }
    line
}

/// A frame with round numbers, points and a line through them.
#[allow(clippy::cast_possible_truncation)]
fn axes(
    p: &Painter,
    plot: Rect,
    (left, right): (f64, f64),
    (lo, hi): (f64, f64),
    draw: impl FnOnce(&dyn Fn(f64, f64) -> Pos2) -> (Vec<Pos2>, Vec<Pos2>),
) {
    let hi = if hi > lo { hi } else { lo + 1.0 };
    let at = |x: f64, y: f64| {
        pos2(
            plot.left() + ((x - left) / (right - left)) as f32 * plot.width(),
            plot.bottom() - ((y - lo) / (hi - lo)) as f32 * plot.height(),
        )
    };
    let font = Face::Mono.size(10.0);
    let across = scale::ticks(left, right, f64::from(plot.width()) / 90.0);
    for v in across.major {
        let x = at(v, lo).x;
        p.vline(x, plot.y_range(), Stroke::new(1.0, theme::grid()));
        let text = format!("{v:.*}", across.decimals);
        p.text(pos2(x, plot.bottom() + 5.0), Align2::CENTER_TOP, text, font.clone(), theme::axis_text());
    }
    let up = scale::ticks(lo, hi, f64::from(plot.height()) / 36.0);
    for v in up.major {
        let y = at(left, v).y;
        p.hline(plot.x_range(), y, Stroke::new(1.0, theme::grid()));
        let text = if v.abs() >= 1e5 { format!("{v:.1e}") } else { format!("{v:.*}", up.decimals) };
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text, font.clone(), theme::axis_text());
    }
    p.hline(plot.x_range(), plot.bottom(), Stroke::new(1.0, theme::axis()));
    let (points, line) = draw(&at);
    p.add(Shape::line(line, Stroke::new(2.0, theme::selection())));
    for c in points {
        p.circle(c, 4.0, theme::paper(), Stroke::new(2.0, theme::text()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_keep_their_sign_and_count_ends_in_part() {
        let ppm: Vec<f64> = (0..=100).map(|i| 10.0 - f64::from(i) * 0.1).collect();
        let flat = vec![2.0; ppm.len()];
        assert!((area(&ppm, &flat, 5.05, 3.0) - 4.1).abs() < 1e-9);
        let down = vec![-2.0; ppm.len()];
        assert!((area(&ppm, &down, 5.05, 3.0) + 4.1).abs() < 1e-9);
        let back: Vec<f64> = ppm.iter().rev().copied().collect();
        assert!((area(&back, &flat, 5.05, 3.0) - 4.1).abs() < 1e-9, "either direction");
    }
}
