//! The molecule in three dimensions, with its conformers.
//!
//! The picture is worked out here, pixel by pixel and with a depth for each, so that balls and sticks
//! cut each other as they should. It needs no graphics card, and is made only when it changes.

use bondsmith_engine::v05_dto::{
    ConformerEnsembleDto, EtkdgEnsembleRequestDto, Geometry3DMeasurementDto, Measure3DGeometryRequestDto,
    Point3DInputDto,
};
use bondsmith_engine::v05_engine::{
    V05SessionState, chem_generate_etkdg_ensemble_for_engine_impl, chem_measure_3d_geometry_impl,
};
use chem_model::conformer::{
    element_covalent_radius, element_cpk_color, element_vdw_radius, generate_conformer_3d,
};
use egui::{
    Align, Align2, Color32, ColorImage, Context, Layout, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};

use crate::app::{BondSmith, Picked};
use crate::sheet::Sheet;
use crate::theme::{self, Extra, Face, Look, button, button_with};

type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn plus(a: V3, b: V3, t: f32) -> V3 {
    [a[0] + b[0] * t, a[1] + b[1] * t, a[2] + b[2] * t]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V3) -> V3 {
    let long = dot(a, a).sqrt().max(1e-9);
    a.map(|c| c / long)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Atom {
    pub symbol: String,
    /// In angstroms.
    pub at: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape3 {
    pub atoms: Vec<Atom>,
    /// Begin, end, and 1, 2, 3, or 4 for an aromatic bond.
    pub bonds: Vec<(usize, usize, u8)>,
    /// How it was calculated.
    pub method: String,
    /// In kcal/mol.
    pub energy: f64,
}

impl Shape3 {
    /// Without hydrogens, and where each atom was before.
    fn heavy(&self) -> (Self, Vec<usize>) {
        let kept: Vec<usize> = (0..self.atoms.len()).filter(|i| self.atoms[*i].symbol != "H").collect();
        let new = |i: usize| kept.iter().position(|k| *k == i);
        let bonds = self.bonds.iter().filter_map(|(a, b, o)| Some((new(*a)?, new(*b)?, *o)));
        let atoms = kept.iter().map(|i| self.atoms[*i].clone()).collect();
        let less = Self { atoms, bonds: bonds.collect(), method: self.method.clone(), energy: self.energy };
        (less, kept)
    }

    /// As a file for other programs.
    #[must_use]
    pub fn xyz(&self, title: &str) -> String {
        let mut text = format!("{}\n{}, {}\n", self.atoms.len(), title.replace('\n', " "), self.method);
        for a in &self.atoms {
            let [x, y, z] = a.at;
            text += &format!("{:<2} {x:12.6} {y:12.6} {z:12.6}\n", a.symbol);
        }
        text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Balls,
    Sticks,
    Full,
}

/// How it is turned: where the axes of the molecule point on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn(pub [V3; 3]);

impl Turn {
    /// Seen a little from above and from the side.
    const START: Self = Self([[0.940, 0.0, 0.342], [0.117, 0.940, -0.321], [-0.321, 0.342, 0.883]]);

    /// After dragging by this much, in points.
    fn dragged(self, by: egui::Vec2) -> Self {
        let (a, b) = (by.x * 0.01, by.y * 0.01);
        let [x, y, z] = self.0;
        // Around the upright axis of the screen, then around the level one.
        let (x, z) = (plus(x.map(|c| c * a.cos()), z, a.sin()), plus(z.map(|c| c * a.cos()), x, -a.sin()));
        let (y, z) = (plus(y.map(|c| c * b.cos()), z, -b.sin()), plus(z.map(|c| c * b.cos()), y, b.sin()));
        // Kept at right angles over many small steps.
        let x = unit(x);
        let y = unit(plus(y, x, -dot(x, y)));
        let out = cross(x, y);
        Self([x, y, if dot(out, z) < 0.0 { out.map(|c| -c) } else { out }])
    }

    fn of(&self, p: V3) -> V3 {
        [dot(self.0[0], p), dot(self.0[1], p), dot(self.0[2], p)]
    }
}

#[derive(Debug)]
pub struct Solid {
    /// The first is the quick one from the drawing, if no others were made.
    pub shapes: Vec<Shape3>,
    pub at: usize,
    pub found: Option<ConformerEnsembleDto>,
    pub hydrogens: bool,
    pub style: Style,
    pub turn: Turn,
    /// Points to an angstrom, as a factor of what fits.
    pub zoom: f32,
    /// Atoms that are measured between, in the shape with all atoms.
    pub picked: Vec<usize>,
    pub measured: Option<Geometry3DMeasurementDto>,
    contacts: bool,
    drawn: Option<Drawn>,
    /// Where each atom was drawn, and its radius. For the mouse, and for tests.
    pub spots: Vec<(usize, Pos2, f32)>,
}

struct Drawn(Key, TextureHandle);

impl std::fmt::Debug for Drawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What a picture was made for.
#[derive(Debug, PartialEq)]
struct Key {
    size: [usize; 2],
    at: usize,
    count: usize,
    hydrogens: bool,
    style: Style,
    turn: Turn,
    zoom: f32,
    dark: bool,
}

fn color(symbol: &str) -> Color32 {
    let c = Color32::from_hex(element_cpk_color(symbol)).unwrap_or(Color32::GRAY);
    // White balls would vanish on white paper, and black ones on black.
    let bright = (u16::from(c.r()) + u16::from(c.g()) + u16::from(c.b())) / 3;
    match (theme::is_dark(), bright) {
        (false, 240..) => Color32::from_gray(222),
        (true, ..90) if c.r().abs_diff(c.b()) < 30 => Color32::from_gray(125),
        _ => c,
    }
}

/// A picture with a depth at each pixel.
struct Canvas {
    wide: usize,
    high: usize,
    pixels: Vec<[f32; 3]>,
    depth: Vec<f32>,
}

impl Canvas {
    fn new(wide: usize, high: usize, back: Color32) -> Self {
        let back = [back.r(), back.g(), back.b()].map(f32::from);
        Self { wide, high, pixels: vec![back; wide * high], depth: vec![f32::NEG_INFINITY; wide * high] }
    }

    /// The pixels in a box, if it is on the picture.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    fn each(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        ink: [f32; 3],
        hit: impl Fn(f32, f32) -> Option<(f32, V3)>,
    ) {
        let end = |v: f32, most: usize| (v.ceil().max(0.0) as usize).min(most);
        for y in end(lo[1] - 1.0, self.high)..end(hi[1] + 1.0, self.high) {
            for x in end(lo[0] - 1.0, self.wide)..end(hi[0] + 1.0, self.wide) {
                let Some((z, n)) = hit(x as f32 + 0.5, y as f32 + 0.5) else { continue };
                let i = y * self.wide + x;
                if z <= self.depth[i] {
                    continue;
                }
                self.depth[i] = z;
                // Lit from the upper left, in front. The picture's y points down.
                let light = [-0.42, -0.55, 0.72];
                let soft = dot(n, light).max(0.0);
                let shine = (2.0 * soft * n[2] - light[2]).max(0.0).powi(28) * 0.45;
                self.pixels[i] =
                    ink.map(|c| (c * (0.36 + 0.70 * soft)).min(255.0).mul_add(1.0 - shine, 255.0 * shine));
            }
        }
    }

    fn ball(&mut self, c: V3, r: f32, ink: [f32; 3]) {
        self.each([c[0] - r, c[1] - r], [c[0] + r, c[1] + r], ink, |x, y| {
            let (dx, dy) = (x - c[0], y - c[1]);
            let up = r * r - dx * dx - dy * dy;
            (up > 0.0).then(|| (c[2] + up.sqrt(), [dx / r, dy / r, up.sqrt() / r]))
        });
    }

    fn stick(&mut self, a: V3, b: V3, r: f32, ink: [f32; 3]) {
        let along = plus(b, a, -1.0);
        let long = dot(along, along).sqrt();
        let u = unit(along);
        let lo = [a[0].min(b[0]) - r, a[1].min(b[1]) - r];
        let hi = [a[0].max(b[0]) + r, a[1].max(b[1]) + r];
        let flat = 1.0 - u[2] * u[2];
        if flat < 1e-4 {
            return;
        }
        self.each(lo, hi, ink, |x, y| {
            // Where the line of sight meets the outside of the cylinder.
            let (px, py) = (x - a[0], y - a[1]);
            let k = px * u[0] + py * u[1];
            let (half, rest) = (k * u[2], px * px + py * py - k * k - r * r);
            let under = half * half - flat * rest;
            if under < 0.0 {
                return None;
            }
            let t = (half + under.sqrt()) / flat;
            let s = k + t * u[2];
            (0.0..=long).contains(&s).then(|| (a[2] + t, plus([px, py, t], u, -s).map(|c| c / r)))
        });
    }

    /// Half the size, so that edges are smooth.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn halved(&self) -> ColorImage {
        let (w, h) = (self.wide / 2, self.high / 2);
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let i = 2 * y * self.wide + 2 * x;
                let four = [i, i + 1, i + self.wide, i + self.wide + 1].map(|i| self.pixels[i]);
                let mean = [0, 1, 2].map(|c| (four.iter().map(|p| p[c]).sum::<f32>() / 4.0) as u8);
                out.push(Color32::from_rgb(mean[0], mean[1], mean[2]));
            }
        }
        ColorImage::new([w, h], out)
    }
}

/// The molecule around its middle, turned, with y down as on the screen; and its radius.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn placed(shape: &Shape3, turn: Turn) -> (Vec<V3>, f32) {
    let n = shape.atoms.len().max(1) as f64;
    let mid = [0, 1, 2].map(|k| shape.atoms.iter().map(|a| a.at[k]).sum::<f64>() / n);
    let at: Vec<V3> = shape
        .atoms
        .iter()
        .map(|a| {
            let [x, y, z] = turn.of([0, 1, 2].map(|k| (a.at[k] - mid[k]) as f32));
            [x, -y, z]
        })
        .collect();
    let far = at.iter().map(|p| dot(*p, *p).sqrt()).fold(0.0, f32::max);
    (at, far + 1.6)
}

#[allow(clippy::cast_possible_truncation)]
fn radius(symbol: &str, style: Style) -> f32 {
    match style {
        Style::Full => element_vdw_radius(symbol) as f32,
        Style::Balls => 0.18 + 0.26 * element_covalent_radius(symbol) as f32,
        Style::Sticks => 0.16,
    }
}

/// Draw it, with this many pixels to an angstrom.
#[allow(clippy::cast_precision_loss)]
fn picture(shape: &Shape3, at: &[V3], style: Style, scale: f32, size: [usize; 2]) -> ColorImage {
    let mut c = Canvas::new(size[0] * 2, size[1] * 2, theme::paper());
    let scale = scale * 2.0;
    let spot = |p: V3| [p[0] * scale + size[0] as f32, p[1] * scale + size[1] as f32, p[2] * scale];
    let inks: Vec<[f32; 3]> =
        shape.atoms.iter().map(|a| color(&a.symbol)).map(|c| [c.r(), c.g(), c.b()].map(f32::from)).collect();
    for (i, a) in shape.atoms.iter().enumerate() {
        c.ball(spot(at[i]), radius(&a.symbol, style) * scale, inks[i]);
    }
    if style == Style::Full {
        return c.halved();
    }
    for &(a, b, order) in &shape.bonds {
        let along = unit(plus(at[b], at[a], -1.0));
        // Double bonds lie in the plane of what is next to them.
        let next = shape.bonds.iter().find_map(|&(p, q, _)| match (p, q) {
            _ if (p, q) == (a, b) => None,
            (p, q) if p == a || p == b => Some(plus(at[q], at[p], -1.0)),
            (p, q) if q == a || q == b => Some(plus(at[p], at[q], -1.0)),
            _ => None,
        });
        let next = next.filter(|v| dot(cross(along, *v), cross(along, *v)) > 0.05).unwrap_or([0.3, 0.9, 0.3]);
        let side = unit(plus(next, along, -dot(next, along)));
        let (thin, thick) = if style == Style::Balls { (0.055, 0.1) } else { (0.06, 0.16) };
        let lines: &[(f32, f32)] = match order {
            2 => &[(-0.12, thin), (0.12, thin)],
            3 => &[(-0.17, thin), (0.0, thin), (0.17, thin)],
            4 => &[(-0.1, thin), (0.12, thin * 0.6)],
            _ => &[(0.0, thick)],
        };
        for (off, r) in lines {
            let (p, q) = (spot(plus(at[a], side, *off)), spot(plus(at[b], side, *off)));
            let half = plus(p, plus(q, p, -1.0), 0.5);
            c.stick(p, half, r * scale, inks[a]);
            c.stick(half, q, r * scale, inks[b]);
        }
    }
    c.halved()
}

impl BondSmith {
    /// Open the 3D view of what is drawn.
    pub fn open_solid(&mut self) {
        let flat = bondsmith_engine::draw_ops::flatten_superatoms(&self.engine.scene);
        let c = generate_conformer_3d(&flat, true);
        if c.atoms.is_empty() {
            return;
        }
        let shape = Shape3 {
            atoms: c.atoms.iter().map(|a| Atom { symbol: a.element.clone(), at: [a.x, a.y, a.z] }).collect(),
            bonds: c.bonds.iter().map(|b| (b.begin_idx, b.end_idx, b.order.max(1))).collect(),
            method: "Quick force field".into(),
            energy: c.energy_kcal,
        };
        self.solid = Some(Solid {
            shapes: vec![shape],
            at: 0,
            found: None,
            hydrogens: true,
            style: Style::Balls,
            turn: Turn::START,
            zoom: 1.0,
            picked: Vec::new(),
            measured: None,
            contacts: false,
            drawn: None,
            spots: Vec::new(),
        });
    }

    /// Look for the shapes that it takes at room temperature.
    pub fn find_conformers(&mut self) {
        self.work("Looking for conformers", |e| {
            let request = EtkdgEnsembleRequestDto {
                max_confs: Some(12),
                temperature_k: Some(298.15),
                ..EtkdgEnsembleRequestDto::default()
            };
            let session = V05SessionState::default();
            let found = chem_generate_etkdg_ensemble_for_engine_impl(e, &session, &request);
            Box::new(move |app: &mut Self| {
                let Some(solid) = &mut app.solid else { return };
                match found {
                    Ok(f) => solid.take(f),
                    Err(e) => app.error = Some(e),
                }
            })
        });
    }

    pub fn save_xyz(&mut self, path: &std::path::Path) {
        let label = self.engine.properties.label.clone();
        let Some(s) = &self.solid else { return };
        match std::fs::write(path, s.shapes[s.at].xyz(&label)) {
            Ok(()) => self.message = format!("Saved {}", path.display()),
            Err(e) => self.error = Some(format!("{} could not be written: {e}", path.display())),
        }
    }

    pub(crate) fn solid_window(&mut self, ctx: &Context) {
        let Some(mut s) = self.solid.take() else { return };
        let busy = self.working().is_some();
        let label = self.engine.properties.label.clone();
        let shape = &s.shapes[s.at];
        let badge = shape.method.clone();
        let about = format!("{label} \u{b7} {} atoms \u{b7} {:.1} kcal/mol", shape.atoms.len(), shape.energy);
        let sheet = Sheet { id: "solid", title: "3D View", badge: &badge, about: &about, wide: 780.0 };
        let (mut find, mut save, mut copy) = (false, false, false);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| find = s.body(ui, busy),
            |_, ui| {
                save = button(ui, "Save XYZ...", Look::main()).clicked();
                copy = button(ui, "Copy XYZ", Look::plain()).clicked();
            },
        );
        if copy {
            ctx.copy_text(s.shapes[s.at].xyz(&label));
            self.message = "Copied the coordinates".into();
        }
        if open {
            self.solid = Some(s);
        }
        if find {
            self.find_conformers();
        }
        if save {
            let name = label.replace(['/', '\\'], "_");
            self.ask(ctx, move || {
                let dialog = rfd::FileDialog::new().add_filter("XYZ coordinates", &["xyz"]);
                dialog.set_file_name(format!("{name}.xyz")).save_file().map(Picked::Solid)
            });
        }
    }
}

/// The engine's names as they are written.
fn method(search: &str, field: &str) -> String {
    let search = if search.starts_with("etkdg") { "ETKDGv3" } else { search.split('_').next().unwrap_or("") };
    let field = match field.to_ascii_lowercase().as_str() {
        "mmff94s" => "MMFF94s".into(),
        "uff" => "UFF".into(),
        _ => field.replace('_', " "),
    };
    format!("{search} \u{b7} {field}")
}

impl Solid {
    fn take(&mut self, found: ConformerEnsembleDto) {
        let shapes: Vec<Shape3> = found
            .conformers
            .iter()
            .map(|c| Shape3 {
                atoms: c
                    .atoms
                    .iter()
                    .map(|a| Atom { symbol: a.symbol.clone(), at: [a.x, a.y, a.z] })
                    .collect(),
                bonds: c.bonds.iter().map(|b| (b.begin_idx, b.end_idx, b.order)).collect(),
                method: method(&found.method, &c.force_field),
                energy: c.energy_kcal,
            })
            .collect();
        if shapes.is_empty() {
            return;
        }
        (self.shapes, self.at, self.found) = (shapes, 0, Some(found));
        self.picked.clear();
        self.measured = None;
        self.drawn = None;
    }

    fn measure(&mut self) {
        let atoms =
            self.shapes[self.at].atoms.iter().map(|a| Point3DInputDto { x: a.at[0], y: a.at[1], z: a.at[2] });
        let request = Measure3DGeometryRequestDto {
            atom_indices: self.picked.clone(),
            atoms: Some(atoms.collect()),
            ..Measure3DGeometryRequestDto::default()
        };
        self.measured = (self.picked.len() > 1)
            .then(|| chem_measure_3d_geometry_impl(&request, &V05SessionState::default()).ok())
            .flatten();
    }

    /// Show another conformer, with the same atoms measured.
    pub fn show(&mut self, at: usize) {
        self.at = at.min(self.shapes.len() - 1);
        self.measure();
    }

    /// Take an atom to measure from, or leave it out again.
    pub fn pick(&mut self, atom: usize) {
        if let Some(i) = self.picked.iter().position(|p| *p == atom) {
            self.picked.remove(i);
        } else {
            if self.picked.len() == 4 {
                self.picked.clear();
            }
            self.picked.push(atom);
        }
        self.measure();
    }

    fn name(&self, atom: usize) -> String {
        format!("{}{}", self.shapes[self.at].atoms[atom].symbol, atom + 1)
    }

    /// Gives whether conformers are asked for.
    fn body(&mut self, ui: &mut Ui, busy: bool) -> bool {
        let mut find = false;
        ui.horizontal(|ui| {
            let all =
                [(Style::Balls, "Ball and Stick"), (Style::Sticks, "Sticks"), (Style::Full, "Space-Filling")];
            let new = ui.scope(|ui| {
                ui.set_max_width(360.0);
                theme::segmented(ui, self.style, &all, false)
            });
            if let Some(new) = new.inner {
                self.style = new;
            }
            theme::check(ui, &mut self.hydrogens, "Hydrogens");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let name = if self.found.is_some() { "Search Again" } else { "Find Conformers" };
                    let r = button(ui, name, Look::plain());
                    find = r.on_hover_text("The shapes at 25 \u{b0}C, with the share of each").clicked();
                });
                if busy {
                    ui.spinner();
                }
            });
        });
        if let Some(found) = &self.found {
            let mut show = None;
            egui::ScrollArea::horizontal().id_salt("shapes").auto_shrink([false, true]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, c) in found.conformers.iter().enumerate() {
                        let text = format!(
                            "{}  {:.1}%  +{:.2} kcal/mol",
                            i + 1,
                            c.boltzmann_weight * 100.0,
                            c.rel_energy_kcal
                        );
                        if theme::toggle(ui, &text, i == self.at).clicked() {
                            show = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = show {
                self.show(i);
            }
        }
        let low = if self.contacts { 190.0 } else { 40.0 };
        let high =
            (ui.clip_rect().height() - ui.cursor().top() + ui.clip_rect().top() - low).clamp(240.0, 520.0);
        self.stage(ui, high);
        if let Some(found) = self.found.as_ref().filter(|f| !f.noe_distances.is_empty()) {
            let look = Look { high: 20.0, ..Look::option() };
            let text = format!("NOE Distances ({})", found.noe_distances.len());
            if button_with(ui, &text, look, Extra { menu: true, ..Extra::default() }).clicked() {
                self.contacts = !self.contacts;
            }
            if self.contacts {
                self.list(ui);
            }
        }
        find
    }

    /// Distances between hydrogens as an NOE experiment sees them.
    fn list(&mut self, ui: &mut Ui) {
        let Some(found) = &self.found else { return };
        let mut show = None;
        egui::ScrollArea::vertical().id_salt("contacts").max_height(140.0).auto_shrink(false).show(
            ui,
            |ui| {
                for d in &found.noe_distances {
                    let (a, b) = (self.name(d.atom_i), self.name(d.atom_j));
                    let on = self.picked == [d.atom_i, d.atom_j];
                    let text = format!(
                        "{a:>5} {b:>5}   {:5.2} \u{c5}   {:5.2} to {:5.2}   {}",
                        d.r_eff_angstrom,
                        d.min_distance_angstrom,
                        d.max_distance_angstrom,
                        d.intensity_class.replace('_', " ")
                    );
                    let r = ui.selectable_label(on, Face::Mono.text(text, 11.0, theme::text()));
                    if r.on_hover_text(
                        "Mean over all shapes, as r\u{207b}\u{2076}; then the least and the most",
                    )
                    .clicked()
                    {
                        show = Some([d.atom_i, d.atom_j]);
                    }
                }
            },
        );
        if let Some(two) = show {
            self.picked = two.to_vec();
            self.hydrogens = true;
            self.measure();
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn stage(&mut self, ui: &mut Ui, high: f32) {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Molecule in 3D"));
        if r.dragged() {
            self.turn = self.turn.dragged(r.drag_delta());
        }
        if r.double_clicked() {
            (self.turn, self.zoom) = (Turn::START, 1.0);
        }
        if r.hovered() {
            let by =
                ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y) * 0.003 + i.zoom_delta().ln());
            self.zoom = (self.zoom * by.exp()).clamp(0.3, 8.0);
        }
        let all = &self.shapes[self.at];
        let (shape, kept) =
            if self.hydrogens { (all.clone(), (0..all.atoms.len()).collect()) } else { all.heavy() };
        let (at, far) = placed(&shape, self.turn);
        // Spread over the picture as far as any turn of it allows.
        let scale = self.zoom * rect.height().min(rect.width()) / 2.0 / far;
        let dense = ui.pixels_per_point();
        let key = Key {
            size: [(rect.width() * dense) as usize, (rect.height() * dense) as usize],
            at: self.at,
            count: self.shapes.len(),
            hydrogens: self.hydrogens,
            style: self.style,
            turn: self.turn,
            zoom: self.zoom,
            dark: theme::is_dark(),
        };
        if self.drawn.as_ref().is_none_or(|d| d.0 != key) {
            let image = picture(&shape, &at, self.style, scale * dense, key.size);
            let texture = ui.ctx().load_texture("molecule", image, TextureOptions::LINEAR);
            self.drawn = Some(Drawn(key, texture));
        }
        let p = ui.painter_at(rect);
        if let Some(Drawn(_, t)) = &self.drawn {
            p.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, theme::line()), StrokeKind::Inside);
        // From the front, for the mouse.
        let mut order: Vec<usize> = (0..at.len()).collect();
        order.sort_by(|a, b| at[*b][2].total_cmp(&at[*a][2]));
        let spot = |i: usize| rect.center() + vec2(at[i][0], at[i][1]) * scale;
        self.spots = order
            .iter()
            .map(|i| (kept[*i], spot(*i), (radius(&shape.atoms[*i].symbol, self.style) * scale).max(6.0)))
            .collect();
        let under = |at: Pos2| self.spots.iter().find(|(_, c, r)| (*c - at).length() <= *r).copied();
        let over = r.hover_pos().and_then(under);
        if let Some((_, c, r)) = over {
            p.circle_stroke(c, r + 2.0, Stroke::new(2.0, theme::selection()));
        }
        let places: Vec<(Pos2, f32)> = self
            .picked
            .iter()
            .filter_map(|a| self.spots.iter().find(|s| s.0 == *a))
            .map(|(_, c, r)| (*c, *r))
            .collect();
        for two in places.windows(2) {
            let stroke = Stroke::new(1.5, theme::selection());
            p.extend(egui::Shape::dashed_line(&[two[0].0, two[1].0], stroke, 5.0, 3.0));
        }
        for (i, (c, r)) in places.iter().enumerate() {
            let r = r.min(12.0);
            p.circle_stroke(*c, r + 2.0, Stroke::new(2.0, theme::selection()));
            let at = *c + vec2(r + 5.0, -r);
            p.text(
                at,
                Align2::LEFT_BOTTOM,
                self.name(self.picked[i]),
                Face::MonoBold.size(11.0),
                theme::selection(),
            );
        }
        let text = match (&self.measured, over) {
            (Some(m), _) => {
                let sign = if m.unit.starts_with("deg") { "\u{b0}" } else { " \u{c5}" };
                let names: Vec<String> = self.picked.iter().map(|a| self.name(*a)).collect();
                let more = m
                    .conformation_class
                    .as_ref()
                    .map_or_else(String::new, |c| format!("  {}", c.replace('_', " ")));
                format!(
                    "{} {}  {:.*}{sign}{more}",
                    m.kind,
                    names.join("-"),
                    if sign == " \u{c5}" { 3 } else { 1 },
                    m.value
                )
            }
            (None, Some((i, ..))) => format!("{}: click to measure from it", self.name(i)),
            _ if self.picked.len() == 1 => {
                format!("{}: click another atom for the distance", self.name(self.picked[0]))
            }
            _ => "Drag to turn. Wheel for size. Click 2, 3 or 4 atoms to measure.".into(),
        };
        let ink = if self.measured.is_some() { theme::text() } else { theme::gray() };
        p.text(
            rect.left_bottom() + vec2(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            text,
            Face::Medium.size(11.5),
            ink,
        );
        let hit = r.interact_pointer_pos().filter(|_| r.clicked()).and_then(under);
        if let Some((i, ..)) = hit {
            self.pick(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_keeps_right_angles_and_hand() {
        let mut t = Turn::START;
        for i in 0..500 {
            t = t.dragged(vec2((i % 7) as f32 * 3.0, (i % 5) as f32 * 2.0));
        }
        let [x, y, z] = t.0;
        for (a, b) in [(x, y), (y, z), (x, z)] {
            assert!(dot(a, b).abs() < 1e-4);
        }
        assert!((dot(cross(x, y), z) - 1.0).abs() < 1e-3, "never a mirror image");
    }

    #[test]
    fn what_is_in_front_hides_what_is_behind() {
        let mut c = Canvas::new(40, 40, Color32::WHITE);
        let (red, blue) = ([255.0, 0.0, 0.0], [0.0, 0.0, 255.0]);
        c.ball([20.0, 20.0, 5.0], 8.0, red);
        c.ball([20.0, 20.0, -5.0], 8.0, blue);
        c.stick([4.0, 20.0, 0.0], [36.0, 20.0, 0.0], 2.0, blue);
        let at = |x: usize| c.pixels[20 * 40 + x];
        assert!(at(20)[0] > at(20)[2], "the ball in front");
        assert!(at(6)[2] > at(6)[0], "the stick beside it");
        assert!(at(1)[0] > 254.0, "paper");
    }
}
