//! The structure: drawing it, its picture beside the spectra, and which signal belongs to which atom.
//!
//! All changes are operations of the engine, which also gives the preview of each.

use std::sync::Arc;

use bondsmith_engine::backend::EditPreviewDto;
use bondsmith_engine::draw_ops::{BondPreset, DrawOp, RingKind};
use bondsmith_engine::v04_dto::AutoAssignSuggestionDto;
use chem_layout::{DisplayScene, FontRegistry, LayoutOptions, compile_scene_interactive};
use chem_model::{AtomId, BondId, SceneGraph};
use egui::{
    Align2, Color32, CursorIcon, FontFamily, FontId, Key, Painter, PointerButton, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::BondSmith;
use crate::theme::{self, heading, main_button, small};

/// Name of the typeface of atom labels. The engine measures them in the same one.
pub const LABELS: &str = "labels";

/// What a click or drag in the drawing makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    Move,
    Bond(BondPreset),
    Chain,
    Ring(RingKind),
    Atom,
    Erase,
}

impl Pen {
    const FIRST: [(Self, &str); 8] = [
        (Self::Move, "Move"),
        (Self::Bond(BondPreset::Single), "Bond"),
        (Self::Bond(BondPreset::Double), "Double"),
        (Self::Bond(BondPreset::Triple), "Triple"),
        (Self::Bond(BondPreset::SolidWedge), "Wedge"),
        (Self::Bond(BondPreset::HashedWedge), "Hashed"),
        (Self::Chain, "Chain"),
        (Self::Erase, "Erase"),
    ];
    const RINGS: [(RingKind, &str); 8] = [
        (RingKind::Benzene, "Benzene"),
        (RingKind::Cyclohexane, "Cyclohexane"),
        (RingKind::Cyclopentane, "Cyclopentane"),
        (RingKind::Cyclopropane, "Cyclopropane"),
        (RingKind::Cyclobutane, "Cyclobutane"),
        (RingKind::Cyclopentadiene, "Cyclopentadiene"),
        (RingKind::Cycloheptane, "Cycloheptane"),
        (RingKind::Cyclooctane, "Cyclooctane"),
    ];
    const ATOMS: [&str; 7] = ["C", "N", "O", "S", "F", "Cl", "Br"];

    #[must_use]
    pub fn hint(self) -> &'static str {
        match self {
            Self::Move => "Drag an atom to move it, a bond to move its molecule, or the paper. Wheel: zoom.",
            Self::Bond(BondPreset::Single) => "Click or drag from an atom to add a bond. Click a bond to change its order. Right-click to remove.",
            Self::Bond(_) => "Click or drag from an atom to add this bond, or click a bond to make it one. Right-click to remove.",
            Self::Chain => "Drag to draw a chain; the further, the longer.",
            Self::Ring(_) => "Click the paper, an atom or a bond to add the ring. Right-click to remove.",
            Self::Atom => "Click an atom to change it. Groups such as OMe, CO2Et or NHBoc can be typed in the field.",
            Self::Erase => "Click an atom or bond to remove it.",
        }
    }
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Under {
    Atom(AtomId),
    Bond(BondId),
    Paper,
}

pub struct Sketch {
    pub pen: Pen,
    /// The atom or group that the Atom pen writes.
    pub label: String,
    /// The name or SMILES that is being typed.
    pub typed: String,
    pub numbers: bool,
    /// Points on screen for one of the drawing, and what is in the middle.
    pub(crate) look: Option<(f32, Pos2)>,
    drag: Option<(Under, Pos2)>,
    panning: bool,
    compiled: Option<(SceneGraph, bool, Arc<DisplayScene>)>,
    fonts: FontRegistry,
    /// Where the drawing is, for tests: the same as `look`, and the middle of the paper.
    pub frame: Option<Paper>,
    /// Where the picture beside the spectrum is.
    pub picture: Option<Paper>,
    pub suggestions: Vec<AutoAssignSuggestionDto>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            pen: Pen::Bond(BondPreset::Single),
            label: "O".into(),
            typed: String::new(),
            numbers: true,
            look: None,
            drag: None,
            panning: false,
            compiled: None,
            fonts: FontRegistry::new(),
            frame: None,
            picture: None,
            suggestions: Vec::new(),
        }
    }
}

impl std::fmt::Debug for Sketch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sketch").field("pen", &self.pen).finish_non_exhaustive()
    }
}

impl Sketch {
    /// As for a structure that was not seen before.
    pub(crate) fn fresh(&mut self) {
        *self = Self { numbers: self.numbers, ..Self::default() };
    }
}

/// From the drawing to the screen and back.
#[derive(Debug, Clone, Copy)]
pub struct Paper {
    pub rect: Rect,
    zoom: f32,
    middle: Pos2,
}

impl Paper {
    /// All of the drawing, as large as fits, but not larger than `most`.
    fn fitting(rect: Rect, d: &DisplayScene, most: f32) -> Self {
        let b = &d.bounds;
        let (min, max) = (pos2(b.min_x, b.min_y), pos2(b.max_x, b.max_y));
        let size = (max - min).max(vec2(1.0, 1.0));
        let zoom = (rect.width() / size.x).min(rect.height() / size.y) * 0.94;
        Self { rect, zoom: zoom.min(most), middle: min + size / 2.0 }
    }
    #[must_use]
    pub fn at(&self, p: Pos2) -> Pos2 {
        self.rect.center() + (p - self.middle) * self.zoom
    }
    #[must_use]
    pub fn back(&self, p: Pos2) -> Pos2 {
        self.middle + (p - self.rect.center()) / self.zoom
    }
}

/// Where an atom is in the drawing, with y down as on the screen.
#[allow(clippy::cast_possible_truncation)]
#[must_use]
pub fn place(g: &SceneGraph, id: AtomId) -> Option<Pos2> {
    g.atom(id).map(|a| pos2(a.position.x as f32, -a.position.y as f32))
}

fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + along * t)).length()
}

fn under(g: &SceneGraph, p: Pos2, len: f32) -> Under {
    let atoms = g.atoms.iter().filter_map(|a| Some((a.id, (place(g, a.id)? - p).length())));
    if let Some((id, d)) = atoms.min_by(|a, b| a.1.total_cmp(&b.1))
        && d < 0.32 * len
    {
        return Under::Atom(id);
    }
    let bonds = g.bonds.iter().filter_map(|b| Some((b.id, to_segment(p, place(g, b.begin)?, place(g, b.end)?))));
    match bonds.min_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((id, d)) if d < 0.22 * len => Under::Bond(id),
        _ => Under::Paper,
    }
}

/// The atoms that are joined to this one, itself included.
fn molecule(g: &SceneGraph, from: AtomId) -> Vec<AtomId> {
    let mut all = vec![from];
    let mut i = 0;
    while i < all.len() {
        for b in &g.bonds {
            for (a, c) in [(b.begin, b.end), (b.end, b.begin)] {
                if a == all[i] && !all.contains(&c) {
                    all.push(c);
                }
            }
        }
        i += 1;
    }
    all
}

/// Element and number of an atom, as `C3`. They are numbered in the order they were drawn.
#[must_use]
pub fn atom_name(g: &SceneGraph, id: AtomId) -> String {
    let real = g.atoms.iter().filter(|a| a.element.trim() != "*");
    let number = real.clone().position(|a| a.id == id).map_or(0, |i| i + 1);
    let element = g.atom(id).map_or("?", |a| a.element.as_str());
    format!("{element}{number}")
}

/// Number as [`atom_name`] gives it, with H for the hydrogens on it.
fn hydrogen_name(g: &SceneGraph, id: AtomId) -> String {
    let name = atom_name(g, id);
    format!("H{}", name.trim_start_matches(|c: char| !c.is_ascii_digit()))
}

/// What a drag or click from here to there does with this pen. `None`: nothing.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn operation(pen: Pen, label: &str, g: &SceneGraph, from: (Under, Pos2), to: Pos2, len: f32) -> Option<DrawOp> {
    let (what, start) = from;
    let origin = if let Under::Atom(id) = what { place(g, id).unwrap_or(start) } else { start };
    let by = to - origin;
    let dragged = (to - start).length() > 0.3 * len;
    // In steps, so that angles come out right without care.
    let angle = |step: f32| f64::from((by.y.atan2(by.x).to_degrees() / step).round() * step);
    let (x, y) = (f64::from(start.x), f64::from(start.y));
    Some(match (pen, what) {
        (Pen::Move, Under::Atom(id)) if dragged || by.length() > 0.02 * len => {
            let by = to - start;
            DrawOp::MoveAtoms { atom_ids: vec![id.to_string()], dx: by.x.into(), dy: by.y.into() }
        }
        (Pen::Move, Under::Bond(id)) => {
            let atoms = molecule(g, g.bond(id)?.begin);
            let by = to - start;
            DrawOp::MoveAtoms {
                atom_ids: atoms.iter().map(ToString::to_string).collect(),
                dx: by.x.into(),
                dy: by.y.into(),
            }
        }
        (Pen::Move, _) => return None,
        (Pen::Bond(preset), Under::Atom(id)) => {
            let onto = match under(g, to, len) {
                Under::Atom(other) if other != id && dragged => Some(other.to_string()),
                _ => None,
            };
            DrawOp::BondFromAtom {
                atom_id: id.to_string(),
                preset,
                angle_deg: (dragged && onto.is_none()).then(|| angle(15.0)),
                to_atom_id: onto,
            }
        }
        (Pen::Bond(preset), Under::Bond(id)) => DrawOp::BondClick { bond_id: id.to_string(), preset },
        (Pen::Bond(preset), Under::Paper) => {
            DrawOp::BondAtPoint { x, y, preset, angle_deg: Some(if dragged { angle(15.0) } else { -30.0 }) }
        }
        (Pen::Chain, _) => DrawOp::Chain {
            from_atom_id: if let Under::Atom(id) = what { Some(id.to_string()) } else { None },
            x: origin.x.into(),
            y: origin.y.into(),
            angle_deg: if dragged { angle(15.0) } else { 0.0 },
            // A zigzag goes forward by the cosine of 30 degrees.
            bonds: if dragged { (by.length() / (len * 0.866)).round().clamp(1.0, 60.0) as u32 } else { 1 },
        },
        (Pen::Ring(ring), Under::Atom(id)) => DrawOp::RingOnAtom { ring, atom_id: id.to_string() },
        (Pen::Ring(ring), Under::Bond(id)) => DrawOp::FuseRing { ring, bond_id: id.to_string() },
        (Pen::Ring(ring), Under::Paper) => DrawOp::StampRing { ring, x, y },
        (Pen::Atom, Under::Atom(id)) => {
            DrawOp::SetLabel { atom_id: Some(id.to_string()), x, y, text: label.to_owned() }
        }
        (Pen::Atom, Under::Paper) => DrawOp::SetLabel { atom_id: None, x, y, text: label.to_owned() },
        (Pen::Atom, Under::Bond(_)) | (Pen::Erase, Under::Paper) => return None,
        (Pen::Erase, _) => return erase(what),
    })
}

fn erase(what: Under) -> Option<DrawOp> {
    match what {
        Under::Atom(id) => Some(DrawOp::EraseAtom { atom_id: id.to_string() }),
        Under::Bond(id) => Some(DrawOp::EraseBond { bond_id: id.to_string() }),
        Under::Paper => None,
    }
}

fn color(rgba: u32) -> Color32 {
    let [r, g, b, a] = rgba.to_be_bytes();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn paint(p: &Painter, d: &DisplayScene, paper: &Paper) {
    let at = |x: f32, y: f32| paper.at(pos2(x, y));
    let lines = |all: &[chem_layout::DisplayLine]| {
        for l in all {
            let stroke = Stroke::new((l.width_pt * paper.zoom).max(1.0), color(l.color_rgba));
            let ends = [at(l.x1, l.y1), at(l.x2, l.y2)];
            if l.dashed {
                p.add(Shape::dashed_line(&ends, stroke, 3.0 * paper.zoom, 2.0 * paper.zoom));
            } else {
                p.line_segment(ends, stroke);
            }
        }
    };
    let fills = |all: &[chem_layout::DisplayPolygon]| {
        for f in all {
            let points = f.points.iter().map(|q| at(q[0], q[1])).collect();
            p.add(Shape::convex_polygon(points, color(f.color_rgba), Stroke::NONE));
        }
    };
    fills(&d.backdrop_polygons);
    lines(&d.backdrop_lines);
    lines(&d.lines);
    fills(&d.polygons);
    for run in &d.glyph_runs {
        let font = FontId::new(run.font_size_pt * paper.zoom, FontFamily::Name(LABELS.into()));
        let text = p.layout_no_wrap(run.text.clone(), font, color(run.color_rgba));
        // The engine gives the baseline.
        let base = text.rows.first().and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y)).unwrap_or(0.0);
        p.galley(at(run.x, run.y) - vec2(0.0, base), text, Color32::BLACK);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn ghost(p: &Painter, preview: &EditPreviewDto, paper: &Paper, width: f32) {
    let at = |x: f64, y: f64| paper.at(pos2(x as f32, y as f32));
    for (all, color) in [(&preview.removed, theme::ERROR), (&preview.added, theme::PRIMARY)] {
        for b in all {
            let (a, c) = (at(b.x1, b.y1), at(b.x2, b.y2));
            let side = (c - a).normalized().rot90() * width * 2.2;
            let offsets: &[f32] = match b.order {
                2 => &[-0.5, 0.5],
                3 => &[-1.0, 0.0, 1.0],
                _ => &[0.0],
            };
            for o in offsets {
                let stroke = Stroke::new(if b.stereo > 0 { width * 2.5 } else { width }, color.gamma_multiply(0.55));
                p.line_segment([a + side * *o, c + side * *o], stroke);
            }
        }
    }
    for (all, color) in [(&preview.removed_atoms, theme::ERROR), (&preview.new_atoms, theme::PRIMARY)] {
        for [x, y] in all {
            p.circle_filled(at(*x, *y), width * 1.8, color.gamma_multiply(0.55));
        }
    }
}

impl BondSmith {
    #[must_use]
    pub fn has_structure(&self) -> bool {
        !self.engine.scene.atoms.is_empty()
    }

    /// Show the structure, to draw in.
    pub fn draw(&mut self) {
        self.drawing = true;
        self.hand = crate::view1d::Hand::default();
    }

    fn bond_length(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation)]
        let len = self.engine.active_style().geometry.fixed_bond_length_pt as f32;
        len
    }

    /// The structure, laid out. It is made again only after a change.
    fn laid_out(&mut self) -> Option<Arc<DisplayScene>> {
        let (scene, numbers) = (&self.engine.scene, self.sketch.numbers);
        if let Some((of, n, d)) = &self.sketch.compiled
            && *n == numbers
            && of == scene
        {
            return Some(d.clone());
        }
        let mut shown = scene.clone();
        for (i, a) in shown.atoms.iter_mut().filter(|a| a.element.trim() != "*").enumerate() {
            a.atom_number = Some((i + 1).to_string());
        }
        let options = LayoutOptions { show_atom_numbers: numbers, ..LayoutOptions::default() };
        let style = self.engine.active_style();
        let d = Arc::new(compile_scene_interactive(&shown, &style, &mut self.sketch.fonts, options).ok()?);
        self.sketch.compiled = Some((scene.clone(), numbers, d.clone()));
        Some(d)
    }

    /// Change the drawing by one operation of the engine.
    pub fn edit(&mut self, op: &DrawOp) {
        if let Some(r) = self.act(|e| e.apply_edit(op)) {
            self.message = r.message;
        }
        self.sketch.suggestions.clear();
    }

    /// Draw what was typed: a SMILES or a name.
    pub fn draw_typed(&mut self) {
        let text = self.sketch.typed.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let named = || chem_model::naming::scene_from_smiles(&text, "", 14.4).is_some();
        let smiles = match self.engine.resolve_name(&text) {
            Some(known) => known.smiles,
            None => text.clone(),
        };
        let omitted = chem_model::naming::scene_from_smiles(&smiles, "", 14.4).map_or(0, |d| d.omitted_stereo);
        let plain = !chem_rdkit_known(self);
        if self.act(|e| e.load_smiles(&smiles)).is_none() {
            if !named() {
                self.error = Some(format!("\u{201c}{text}\u{201d} is neither a SMILES nor a name that is known here."));
            }
            return;
        }
        self.sketch.typed.clear();
        self.sketch.look = None;
        self.sketch.suggestions.clear();
        self.message = format!("Drew {text}");
        if plain && omitted > 0 {
            self.error = Some(format!(
                "The drawing does not show the configuration of {omitted} stereocenters or double bonds. \
                 Add wedges where you need them."
            ));
        }
    }

    pub(crate) fn pens(&mut self, ui: &mut Ui) {
        let sketch = &mut self.sketch;
        for (pen, name) in Pen::FIRST {
            if theme::toggle(ui, name, sketch.pen == pen).on_hover_text(pen.hint()).clicked() {
                sketch.pen = pen;
            }
        }
        ui.separator();
        for (ring, name) in &Pen::RINGS[..3] {
            let pen = Pen::Ring(*ring);
            if theme::toggle(ui, name, sketch.pen == pen).on_hover_text(pen.hint()).clicked() {
                sketch.pen = pen;
            }
        }
        let other = Pen::RINGS[3..].iter().find(|(r, _)| sketch.pen == Pen::Ring(*r));
        egui::ComboBox::from_id_salt("rings").selected_text(other.map_or("Other rings", |r| r.1)).show_ui(ui, |ui| {
            for (ring, name) in &Pen::RINGS[3..] {
                ui.selectable_value(&mut sketch.pen, Pen::Ring(*ring), *name);
            }
        });
        ui.separator();
        for atom in Pen::ATOMS {
            let on = sketch.pen == Pen::Atom && sketch.label == atom;
            if theme::toggle(ui, atom, on).on_hover_text(Pen::Atom.hint()).clicked() {
                (sketch.pen, sketch.label) = (Pen::Atom, atom.into());
            }
        }
        let field = egui::TextEdit::singleline(&mut sketch.label).desired_width(54.0);
        let r = ui.add(field).on_hover_text("Any element or group, such as Si, OMe or NHBoc");
        if r.changed() || r.gained_focus() {
            sketch.pen = Pen::Atom;
        }
        ui.separator();
        if ui.button("Whole").on_hover_text("All of the drawing (Home)").clicked() {
            sketch.look = None;
        }
    }

    /// The drawing in the middle of the window.
    pub(crate) fn canvas(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let r = ui.allocate_rect(rect, Sense::click_and_drag());
        let len = self.bond_length();
        let Some(d) = self.laid_out() else {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "This structure cannot be shown.", FontId::proportional(14.0), theme::GRAY);
            return;
        };
        let easy = 42.0 / len;
        if self.sketch.look.is_none() {
            let paper = if self.has_structure() {
                Paper::fitting(rect.shrink(30.0), &d, easy)
            } else {
                Paper { rect, zoom: easy, middle: Pos2::ZERO }
            };
            // It stays where it is while one draws.
            self.sketch.look = Some((paper.zoom, paper.middle));
        }
        let (mut zoom, mut middle) = self.sketch.look.unwrap_or((easy, Pos2::ZERO));
        let mut paper = Paper { rect, zoom, middle };
        if let Some(at) = r.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (scroll * 0.004).exp() * pinch;
            if (factor - 1.0).abs() > 1e-4 {
                let fixed = paper.back(at);
                zoom = (zoom * factor).clamp(easy * 0.1, easy * 8.0);
                middle = fixed - (at - rect.center()) / zoom;
                paper = Paper { rect, zoom, middle };
            }
        }
        self.sketch.look = Some((zoom, middle));

        let op = self.canvas_pointer(ui, &r, &paper, len);
        // After the pointer: it may have changed the structure.
        let Some(d) = self.laid_out() else { return };
        let paper = Paper { middle: self.sketch.look.map_or(middle, |l| l.1), ..paper };
        self.sketch.frame = Some(paper);
        let p = ui.painter_at(rect);
        if let Some(at) = r.hover_pos().filter(|_| self.sketch.drag.is_none()) {
            let g = &self.engine.scene;
            match under(g, paper.back(at), len) {
                Under::Atom(id) => {
                    if let Some(c) = place(g, id) {
                        p.circle_filled(paper.at(c), 0.3 * len * zoom, theme::PRIMARY.gamma_multiply(0.18));
                    }
                }
                Under::Bond(id) => {
                    if let Some((a, b)) = g.bond(id).and_then(|b| Some((place(g, b.begin)?, place(g, b.end)?))) {
                        let stroke = Stroke::new(0.3 * len * zoom, theme::PRIMARY.gamma_multiply(0.18));
                        p.line_segment([paper.at(a), paper.at(b)], stroke);
                    }
                }
                Under::Paper => {}
            }
        }
        paint(&p, &d, &paper);
        if let Some(op) = op
            && let Ok(preview) = self.engine.preview_edit(&op)
        {
            ghost(&p, &preview, &paper, (0.06 * len * zoom).max(1.5));
        }
        if !self.has_structure() {
            let text = "Draw here, or type a name or SMILES at the right.";
            p.text(rect.center_top() + vec2(0.0, 24.0), Align2::CENTER_TOP, text, FontId::proportional(14.0), theme::GRAY);
        }
    }

    /// What the mouse and keys do in the drawing. Gives the operation to show before it is done.
    fn canvas_pointer(&mut self, ui: &Ui, r: &egui::Response, paper: &Paper, len: f32) -> Option<DrawOp> {
        let pen = self.sketch.pen;
        let label = self.sketch.label.trim().to_owned();
        let at = r.interact_pointer_pos().or(r.hover_pos())?;
        let here = paper.back(at);
        let hovered = under(&self.engine.scene, here, len);
        if r.hovered() {
            ui.set_cursor_icon(match (pen, hovered) {
                (Pen::Move, Under::Paper) => CursorIcon::Grab,
                (Pen::Move, _) => CursorIcon::Move,
                _ => CursorIcon::Crosshair,
            });
        }
        // Keys work on what is under the pointer.
        if r.hovered() && !ui.ctx().egui_wants_keyboard_input() && self.sketch.drag.is_none() {
            let hit = |k: Key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            if (hit(Key::Delete) || hit(Key::Backspace))
                && let Some(op) = erase(hovered)
            {
                self.edit(&op);
                return None;
            }
            if let Under::Atom(id) = hovered {
                let keys = [
                    (Key::C, "C"), (Key::N, "N"), (Key::O, "O"), (Key::S, "S"), (Key::F, "F"), (Key::P, "P"),
                    (Key::L, "Cl"), (Key::B, "Br"), (Key::I, "I"),
                ];
                if let Some((_, text)) = keys.into_iter().find(|(k, _)| hit(*k)) {
                    self.edit(&DrawOp::SetLabel { atom_id: Some(id.to_string()), x: 0.0, y: 0.0, text: text.into() });
                    return None;
                }
            }
        }
        if r.drag_started() {
            let from = paper.back(ui.input(|i| i.pointer.press_origin()).unwrap_or(at));
            let what = under(&self.engine.scene, from, len);
            self.sketch.panning = !r.drag_started_by(PointerButton::Primary) || (pen == Pen::Move && what == Under::Paper);
            if !self.sketch.panning {
                self.sketch.drag = Some((what, from));
            }
        }
        if r.dragged() && self.sketch.panning {
            if let Some((zoom, middle)) = &mut self.sketch.look {
                *middle -= r.drag_delta() / *zoom;
            }
            return None;
        }
        if r.drag_stopped() {
            self.sketch.panning = false;
            if let Some(from) = self.sketch.drag.take()
                && let Some(op) = operation(pen, &label, &self.engine.scene, from, here, len)
            {
                self.edit(&op);
            }
            return None;
        }
        if r.clicked() {
            if let Some(op) = operation(pen, &label, &self.engine.scene, (hovered, here), here, len) {
                self.edit(&op);
            }
            return None;
        }
        if r.secondary_clicked() {
            if let Some(op) = erase(hovered) {
                self.edit(&op);
            }
            return None;
        }
        if !r.hovered() && self.sketch.drag.is_none() {
            return None;
        }
        let from = self.sketch.drag.unwrap_or((hovered, here));
        // Nothing would be seen of a plain hover with these, or too much.
        let quiet = self.sketch.drag.is_none() && (pen == Pen::Move || (pen == Pen::Chain && hovered == Under::Paper));
        if quiet { None } else { operation(pen, &label, &self.engine.scene, from, here, len) }
    }

    /// The panel beside the drawing.
    pub(crate) fn structure_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        heading(ui, "Name or SMILES");
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.sketch.typed).desired_width(190.0).hint_text("ibuprofen");
            let r = ui.add(field);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if main_button(ui, "Draw").on_hover_text("Replaces what is drawn now").clicked() || enter {
                self.draw_typed();
            }
        });
        if !self.has_structure() {
            ui.add_space(8.0);
            ui.label("Nothing is drawn yet. Files of MDL Molfile, SDF, CDX and CDXML can also be opened, or dropped here.");
            return;
        }
        let q = self.engine.properties.clone();
        heading(ui, "Compound");
        if let Some(name) = self.engine.structure_to_name() {
            ui.add(egui::Label::new(name).wrap().selectable(true));
        }
        egui::Grid::new("compound").num_columns(2).show(ui, |ui| {
            for (name, value) in [
                ("Formula", q.formula.clone()),
                ("Molar mass", format!("{:.3}", q.ciaaw_mw)),
                ("Exact mass", format!("{:.4}", q.codata_exact_mass)),
                ("[M+H]+", format!("{:.4}", q.esi_m_plus_h)),
                ("[M+Na]+", format!("{:.4}", q.esi_m_plus_na)),
                ("[M-H]-", format!("{:.4}", q.esi_m_minus_h)),
            ] {
                ui.label(name);
                ui.add(egui::Label::new(value).selectable(true));
                ui.end_row();
            }
        });
        for w in &q.warnings {
            ui.label(egui::RichText::new(&w.message).color(theme::ERROR));
        }
        ui.add_space(6.0);
        ui.checkbox(&mut self.sketch.numbers, "Number the atoms");
        ui.horizontal(|ui| {
            if ui.button("Copy SMILES").clicked() {
                match self.engine.export_chemical_format_bytes("smiles") {
                    Ok((bytes, ..)) => {
                        ui.ctx().copy_text(String::from_utf8_lossy(&bytes).trim().to_owned());
                        self.message = "Copied".into();
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            if ui.button("Export...").clicked() {
                self.ask_structure();
            }
            if ui.button("Clear").clicked() {
                self.edit(&DrawOp::ClearCanvas);
                self.sketch.look = None;
            }
        });
    }

    pub fn export_structure(&mut self, path: &std::path::Path) {
        let kind = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let result = match kind.as_str() {
            "svg" | "pdf" | "png" => self.engine.export_structure(&kind, path).map(|_| ()),
            "" => Err("the name needs an ending such as .mol or .svg".into()),
            _ => self.engine.export_chemical_format_to_path(&kind, path).map(|_| ()),
        };
        match result {
            Ok(()) => self.message = format!("Exported {}", path.display()),
            Err(e) => self.error = Some(format!("The structure could not be exported: {e}")),
        }
    }

    // ---- Assignment ---------------------------------------------------------------------------

    fn atoms_of(&self, multiplet: &str) -> Vec<AtomId> {
        let links = self.links.iter().filter(|l| l.multiplet_id == multiplet);
        links.filter_map(|l| l.atom_id.parse().ok()).collect()
    }

    /// Names of what is assigned to this signal, such as `H3, H5`.
    #[must_use]
    pub fn assigned(&self, multiplet: &str) -> String {
        let (g, proton) = (&self.engine.scene, self.on_protons());
        let mut names: Vec<String> = Vec::new();
        for id in self.atoms_of(multiplet) {
            names.push(if proton { hydrogen_name(g, id) } else { atom_name(g, id) });
        }
        names.sort_by_key(|n| (n.len(), n.clone()));
        names.join(", ")
    }

    fn on_protons(&self) -> bool {
        self.one.as_ref().is_none_or(|o| o.nucleus == "1H")
    }

    /// Say that these atoms make this signal, as one step to undo.
    pub fn assign(&mut self, atoms: &[String], multiplet: &str) {
        let slot = self.on_protons().then_some("All");
        self.act(|e| {
            let before = e.undo_stack.len();
            for a in atoms {
                e.create_assignment_link(a, multiplet, slot)?;
            }
            e.undo_stack.truncate((before + 1).min(e.undo_stack.len()));
            Ok(())
        });
    }

    fn clicked_atom(&mut self, id: AtomId) {
        let name = id.to_string();
        let of_atom = self.links.iter().filter(|l| l.atom_id == name);
        if let Some(m) = self.selected.clone() {
            if let Some(link) = of_atom.clone().find(|l| l.multiplet_id == m).map(|l| l.id.clone()) {
                self.act(|e| e.delete_assignment_link(&link));
            } else if self.on_protons() && self.engine.scene.atom(id).is_some_and(|a| a.implicit_h + a.explicit_h == 0) {
                self.message = format!("{} has no hydrogens", atom_name(&self.engine.scene, id));
            } else {
                self.assign(&[name], &m);
            }
        } else if let Some(l) = of_atom.clone().next() {
            self.selected = Some(l.multiplet_id.clone());
        } else {
            self.message = "Pick a signal first, then the atoms that make it".into();
        }
    }

    /// The structure beside the spectra. Atoms of the signal that is picked out are marked.
    pub(crate) fn picture(&mut self, ui: &mut Ui) {
        let Some(d) = self.laid_out() else { return };
        ui.horizontal(|ui| {
            ui.label(small("Structure"));
            if ui.small_button("Draw").clicked() {
                self.draw();
            }
        });
        let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let p = ui.painter_at(rect);
        p.rect(rect, 4.0, Color32::WHITE, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let len = self.bond_length();
        let paper = Paper::fitting(rect.shrink(4.0), &d, 30.0 / len);
        self.sketch.picture = Some(paper);
        let g = &self.engine.scene;
        let size = (0.36 * len * paper.zoom).max(5.0);
        let picked = self.selected.as_ref().filter(|_| !self.two && !self.lcms);
        for l in self.links.iter().filter(|_| !self.two && !self.lcms) {
            if let Some(c) = l.atom_id.parse().ok().and_then(|id| place(g, id)) {
                let on = picked == Some(&l.multiplet_id);
                let fill = if on { Color32::from_rgb(0xcf, 0xb5, 0xe8) } else { Color32::from_rgb(0xec, 0xe5, 0xf4) };
                p.circle_filled(paper.at(c), size, fill);
            }
        }
        paint(&p, &d, &paper);
        if self.two || self.lcms {
            return;
        }
        let nearest = |at: Pos2| {
            let atoms = g.atoms.iter().filter_map(|a| Some((a.id, (paper.at(place(g, a.id)?) - at).length())));
            atoms.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|a| a.1 < size.max(10.0)).map(|a| a.0)
        };
        let Some(id) = r.hover_pos().or(r.interact_pointer_pos()).and_then(nearest) else { return };
        if let Some(c) = place(g, id) {
            p.circle_stroke(paper.at(c), size, Stroke::new(1.5, theme::MULTIPLET));
        }
        ui.set_cursor_icon(CursorIcon::PointingHand);
        if r.clicked() {
            self.clicked_atom(id);
        }
    }

    /// The panel with the assignment of every signal.
    pub(crate) fn assignments(&mut self, ui: &mut Ui) {
        if !self.has_structure() {
            ui.label("Assigning needs a structure.");
            if main_button(ui, "Draw the structure").clicked() {
                self.draw();
            }
            return;
        }
        if self.multiplets.is_empty() {
            ui.label("There are no signals yet. Analyze the multiplets first.");
            if main_button(ui, "Analyze whole spectrum").clicked() {
                self.analyze_all(None);
            }
            return;
        }
        ui.label(small("Click a signal, then its atoms in the structure at the left. Click an atom again to take it off."));
        let (mut pick, mut free) = (None, None);
        egui::Grid::new("assigned").num_columns(4).striped(true).show(ui, |ui| {
            for name in ["", "ppm", "H", "atoms"] {
                ui.label(small(name));
            }
            ui.end_row();
            for m in &self.multiplets {
                let on = self.selected.as_ref() == Some(&m.id);
                if ui.selectable_label(on, m.label.as_deref().unwrap_or("?")).clicked() {
                    pick = Some((!on).then(|| m.id.clone()));
                }
                ui.label(format!("{:.2}", m.ppm_center));
                ui.label(m.n_h.map_or_else(String::new, |h| format!("{h:.2}")));
                ui.horizontal(|ui| {
                    let names = self.assigned(&m.id);
                    if !names.is_empty() {
                        ui.label(names);
                        if ui.small_button("Remove").clicked() {
                            free = Some(m.id.clone());
                        }
                    }
                });
                ui.end_row();
            }
        });
        if let Some(p) = pick {
            self.selected = p;
        }
        if let Some(m) = free {
            let ids: Vec<String> = self.links.iter().filter(|l| l.multiplet_id == m).map(|l| l.id.clone()).collect();
            self.act(|e| {
                let before = e.undo_stack.len();
                for id in &ids {
                    e.delete_assignment_link(id)?;
                }
                e.undo_stack.truncate((before + 1).min(e.undo_stack.len()));
                Ok(())
            });
        }

        heading(ui, "Suggestions");
        ui.label(small("From shifts that are estimated with increments, and so a place to start, not a proof."));
        ui.horizontal(|ui| {
            if ui.button("Suggest").clicked() {
                self.sketch.suggestions = self.engine.auto_assign_nmr();
                if self.sketch.suggestions.is_empty() {
                    self.message = "Nothing fits well enough to suggest".into();
                }
            }
            if !self.sketch.suggestions.is_empty() && main_button(ui, "Accept all").clicked() {
                let all = std::mem::take(&mut self.sketch.suggestions);
                let slot = self.on_protons().then_some("All");
                self.act(|e| {
                    let before = e.undo_stack.len();
                    for s in &all {
                        for a in &s.atom_ids {
                            e.create_assignment_link(a, &s.multiplet_id, slot)?;
                        }
                    }
                    e.undo_stack.truncate((before + 1).min(e.undo_stack.len()));
                    Ok(())
                });
            }
        });
        let mut take = None;
        if !self.sketch.suggestions.is_empty() {
            egui::Grid::new("suggested").num_columns(5).striped(true).show(ui, |ui| {
                for name in ["", "atoms", "found", "estimated", ""] {
                    ui.label(small(name));
                }
                ui.end_row();
                for (i, s) in self.sketch.suggestions.iter().enumerate() {
                    let m = self.multiplets.iter().find(|m| m.id == s.multiplet_id);
                    ui.label(m.and_then(|m| m.label.as_deref()).unwrap_or("?"));
                    let g = &self.engine.scene;
                    let ids = s.atom_ids.iter().filter_map(|a| a.parse().ok());
                    let proton = self.on_protons();
                    let names: Vec<String> =
                        ids.map(|id| if proton { hydrogen_name(g, id) } else { atom_name(g, id) }).collect();
                    ui.label(names.join(", "));
                    ui.label(format!("{:.2}", s.experimental_ppm));
                    ui.label(format!("{:.2}", s.predicted_ppm));
                    if ui.small_button("Accept").clicked() {
                        take = Some(i);
                    }
                    ui.end_row();
                }
            });
        }
        if let Some(i) = take {
            let s = self.sketch.suggestions.remove(i);
            self.assign(&s.atom_ids, &s.multiplet_id);
        }
    }
}

/// With RDKit the engine draws the configuration too.
fn chem_rdkit_known(app: &BondSmith) -> bool {
    app.engine.properties.rdkit_ready
}

#[cfg(test)]
mod tests {
    use egui::Vec2;

    use super::*;

    #[test]
    fn paper_goes_there_and_back() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), Vec2::splat(300.0));
        let paper = Paper { rect, zoom: 2.5, middle: pos2(7.0, -3.0) };
        let p = pos2(33.0, 12.0);
        assert!((paper.back(paper.at(p)) - p).length() < 1e-4);
    }
}
