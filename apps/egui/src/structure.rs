//! The structure: drawing it, its picture beside the spectra, and which signal belongs to which atom.
//!
//! All changes are operations of the engine, which also gives the preview of each.

use std::sync::Arc;

use bondsmith_engine::backend::EditPreviewDto;
use bondsmith_engine::draw_ops::{BondPreset, DrawOp, RingKind};
use bondsmith_engine::scheme_ops::{self, SchemeSelection, ShapeTool};
use bondsmith_engine::v04_dto::{AutoAssignSuggestionDto, PredictedShiftDto};
use chem_layout::{DisplayScene, FontRegistry, LayoutOptions, compile_scene_interactive};
use chem_model::scheme::{ArrowKind, ChemStampKind};
use chem_model::{AtomId, BondId, SceneGraph};
use egui::{
    Align2, Color32, CursorIcon, FontFamily, FontId, Key, Painter, PointerButton, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::BondSmith;
use crate::app::Mode;
use crate::icons::{self, Icon};
use crate::select::CopyKind;
use crate::shell::Do;
use crate::theme::{self, Extra, Face, Look, button, button_with, fact, rule, small, title, wide};

/// Name of the typeface of atom labels. The engine measures them in the same one.
pub const LABELS: &str = "labels";

/// What a click or drag in the drawing makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    Move,
    Bond(BondPreset),
    /// A bond that is there gets this look: the name of it in the engine.
    Style(&'static str),
    Chain,
    Ring(RingKind),
    Atom,
    /// Text that belongs to no atom.
    Caption,
    Arrow(ArrowKind),
    Shape(ShapeTool),
    Stamp(ChemStampKind),
    Erase,
}

/// The tools in the rail: icon, name, the pen that it takes up first.
const RAIL: [(Icon, &str, Pen); 10] = [
    (icons::SELECT, "Select", Pen::Move),
    (icons::BOND, "Bond", Pen::Bond(BondPreset::Single)),
    (icons::WEDGE, "Wedge", Pen::Bond(BondPreset::SolidWedge)),
    (icons::RINGS, "Rings", Pen::Ring(RingKind::Benzene)),
    (icons::CHAIN, "Chain", Pen::Chain),
    (icons::TEXT, "Text / Atom", Pen::Atom),
    (icons::ARROW, "Arrows", Pen::Arrow(ArrowKind::Straight)),
    (icons::BRACKETS, "Brackets & Frames", Pen::Shape(ShapeTool::CalloutBox)),
    (icons::STAMP, "Stamps", Pen::Stamp(ChemStampKind::PhotoCatCycle)),
    (icons::ERASER, "Eraser", Pen::Erase),
];

impl Pen {
    const BONDS: [(Self, &str); 8] = [
        (Self::Bond(BondPreset::Single), "Single"),
        (Self::Bond(BondPreset::Double), "Double"),
        (Self::Bond(BondPreset::Triple), "Triple"),
        (Self::Bond(BondPreset::SolidWedge), "Wedge"),
        (Self::Bond(BondPreset::HashedWedge), "Hash"),
        (Self::Style("wavy"), "Wavy"),
        (Self::Style("dashed"), "Dative"),
        (Self::Style("front_undercut"), "Undercut"),
    ];
    const RINGS: [(Self, &str); 8] = [
        (Self::Ring(RingKind::Benzene), "Benzene"),
        (Self::Ring(RingKind::Cyclohexane), "C6"),
        (Self::Ring(RingKind::Cyclopentane), "C5"),
        (Self::Ring(RingKind::Cyclobutane), "C4"),
        (Self::Ring(RingKind::Cyclopropane), "C3"),
        (Self::Ring(RingKind::Cyclopentadiene), "Cp"),
        (Self::Ring(RingKind::Cycloheptane), "C7"),
        (Self::Ring(RingKind::Cyclooctane), "C8"),
    ];
    const ARROWS: [(Self, &str); 8] = [
        (Self::Arrow(ArrowKind::Straight), "Straight"),
        (Self::Arrow(ArrowKind::BlockWide), "Block"),
        (Self::Arrow(ArrowKind::Equilibrium), "Equilibrium"),
        (Self::Arrow(ArrowKind::Resonance), "Resonance"),
        (Self::Arrow(ArrowKind::Retrosynthetic), "Retro"),
        (Self::Arrow(ArrowKind::CurvedMechanism), "Curved"),
        (Self::Arrow(ArrowKind::CurvedFishhook), "Fishhook"),
        (Self::Arrow(ArrowKind::CurvedByproduct), "Byproduct"),
    ];
    const SHAPES: [(Self, &str); 3] = [
        (Self::Shape(ShapeTool::CalloutBox), "Callout Box"),
        (Self::Shape(ShapeTool::HeaderBar), "Header Bar"),
        (Self::Shape(ShapeTool::ArcBracket), "Arc Bracket"),
    ];
    const STAMPS: [(Self, &str); 6] = [
        (Self::Stamp(ChemStampKind::PhotoCatCycle), "[PC]"),
        (Self::Stamp(ChemStampKind::LightbulbHv), "h\u{3bd}"),
        (Self::Stamp(ChemStampKind::RadicalDot), "\u{2022}"),
        (Self::Stamp(ChemStampKind::PlusSign), "+"),
        (Self::Stamp(ChemStampKind::MinusSign), "\u{2212}"),
        (Self::Stamp(ChemStampKind::DeltaHeat), "\u{394}"),
    ];
    const ATOMS: [&str; 7] = ["C", "N", "O", "S", "F", "Cl", "Br"];

    #[must_use]
    pub fn hint(self) -> &'static str {
        match self {
            Self::Move => {
                "Click, or drag a box. Shift adds, a double click takes the molecule. Right-drag moves the paper."
            }
            Self::Bond(BondPreset::Single) => {
                "Click or drag from an atom to add a bond. Click a bond to change its order. Right-click to remove."
            }
            Self::Bond(_) => {
                "Click or drag from an atom to add this bond, or click a bond to make it one. Right-click to remove."
            }
            Self::Style(_) => "Click a bond to give it this look. Right-click to remove.",
            Self::Chain => "Drag to draw a chain; the further, the longer.",
            Self::Ring(_) => "Click the paper, an atom or a bond to add the ring. Right-click to remove.",
            Self::Atom => {
                "Click an atom to change it. Groups such as OMe, CO2Et or NHBoc can be typed in the field."
            }
            Self::Caption => {
                "Click the paper to write the text of the field there. Right-click it to remove it."
            }
            Self::Arrow(_) => "Drag to draw the arrow. Right-click it to remove it.",
            Self::Shape(_) => "Drag from corner to corner. Right-click it to remove it.",
            Self::Stamp(_) => "Click where it should stand. Right-click it to remove it.",
            Self::Erase => "Click an atom, bond, arrow or text to remove it.",
        }
    }

    /// The pens that are chosen in the bar above the drawing when this one is in hand.
    fn options(self) -> &'static [(Self, &'static str)] {
        match self {
            Self::Bond(_) | Self::Style(_) => &Self::BONDS,
            Self::Ring(_) => &Self::RINGS,
            Self::Arrow(_) => &Self::ARROWS,
            Self::Shape(_) => &Self::SHAPES,
            Self::Stamp(_) => &Self::STAMPS,
            _ => &[],
        }
    }

    /// Whether the tool of the rail that starts with `first` is the one in hand.
    fn is_kind_of(self, first: Self) -> bool {
        let wedge = |p: Self| matches!(p, Self::Bond(BondPreset::SolidWedge | BondPreset::HashedWedge));
        match (self, first) {
            (Self::Bond(_), Self::Bond(_)) => wedge(self) == wedge(first),
            (Self::Style(_), Self::Bond(_)) => !wedge(first),
            (Self::Caption, Self::Atom) => true,
            _ => std::mem::discriminant(&self) == std::mem::discriminant(&first),
        }
    }
}

/// What is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Under {
    Atom(AtomId),
    Bond(BondId),
    /// Something other than a molecule, by its place in the list of its kind.
    Arrow(usize),
    Text(usize),
    Shape(usize),
    Stamp(usize),
    Paper,
}

impl Under {
    /// The arrow, text, frame or stamp, as the engine wants it.
    fn thing(self, g: &SceneGraph) -> Option<SchemeSelection> {
        let mut s = SchemeSelection::default();
        match self {
            Self::Arrow(i) => s.arrow_ids.push(g.arrows.get(i)?.id.to_string()),
            Self::Text(i) => s.text_ids.push(g.text_boxes.get(i)?.id.to_string()),
            Self::Shape(i) => s.shape_ids.push(g.shapes.get(i)?.id.to_string()),
            Self::Stamp(i) => s.stamp_ids.push(g.stamps.get(i)?.id.to_string()),
            _ => return None,
        }
        Some(s)
    }

    /// Where it is, for the mark under the pointer.
    fn place_of(self, g: &SceneGraph) -> Option<Rect> {
        thing_rects(g).into_iter().find(|(what, _)| *what == self).map(|(_, r)| r)
    }
}

/// Arrows, texts, frames and stamps with the places that they take.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn thing_rects(g: &SceneGraph) -> Vec<(Under, Rect)> {
    let of = |b: scheme_ops::BBox| {
        Rect::from_two_pos(pos2(b.min_x as f32, -b.min_y as f32), pos2(b.max_x as f32, -b.max_y as f32))
    };
    let mut all = Vec::new();
    for (i, s) in g.stamps.iter().enumerate() {
        let side = 16.0 * s.scale as f32;
        all.push((
            Under::Stamp(i),
            Rect::from_center_size(pos2(s.pos.x as f32, -s.pos.y as f32), vec2(side, side)),
        ));
    }
    for (i, t) in g.text_boxes.iter().enumerate() {
        let size = t.font_size_pt as f32;
        let wide = t.content.plain_text().chars().count() as f32 * size * 0.55;
        let at = pos2(t.pos.x as f32, -t.pos.y as f32);
        all.push((Under::Text(i), Rect::from_center_size(at, vec2(wide.max(size), size * 1.4))));
    }
    for (i, a) in g.arrows.iter().enumerate() {
        all.push((Under::Arrow(i), of(scheme_ops::arrow_bbox(a)).expand(4.0)));
    }
    for (i, s) in g.shapes.iter().enumerate() {
        all.push((Under::Shape(i), of(scheme_ops::shape_bbox(s))));
    }
    all
}

pub struct Sketch {
    pub pen: Pen,
    /// The atom or group that the Atom pen writes.
    pub label: String,
    /// The name or SMILES that is being typed.
    pub typed: String,
    pub numbers: bool,
    /// Keys change the atom under the mouse.
    pub hover_keys: bool,
    /// Points on screen for one of the drawing, and what is in the middle.
    pub(crate) look: Option<(f32, Pos2)>,
    pub selection: crate::select::Selection,
    drag: Option<(Under, Pos2)>,
    panning: bool,
    compiled: Option<(SceneGraph, bool, Arc<DisplayScene>)>,
    fonts: FontRegistry,
    /// Where the drawing is, for tests: the same as `look`, and the middle of the paper.
    pub frame: Option<Paper>,
    /// Where the picture beside the spectrum is.
    pub picture: Option<Paper>,
    pub suggestions: Vec<AutoAssignSuggestionDto>,
    /// What is typed takes the place of what is drawn.
    pub replace: bool,
    /// More about the substance is shown.
    med_chem: bool,
    estimated: Option<(SceneGraph, bool, Vec<PredictedShiftDto>)>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            pen: Pen::Bond(BondPreset::Single),
            label: "O".into(),
            typed: String::new(),
            numbers: false,
            hover_keys: true,
            replace: false,
            med_chem: false,
            look: None,
            selection: crate::select::Selection::default(),
            drag: None,
            panning: false,
            compiled: None,
            fonts: FontRegistry::new(),
            frame: None,
            picture: None,
            suggestions: Vec::new(),
            estimated: None,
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
        *self = Self {
            numbers: self.numbers,
            hover_keys: self.hover_keys,
            pen: self.pen,
            label: std::mem::take(&mut self.label),
            ..Self::default()
        };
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
    /// Points on screen for one of the drawing.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        self.zoom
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

pub(crate) fn under(g: &SceneGraph, p: Pos2, len: f32) -> Under {
    let atoms = g.atoms.iter().filter_map(|a| Some((a.id, (place(g, a.id)? - p).length())));
    if let Some((id, d)) = atoms.min_by(|a, b| a.1.total_cmp(&b.1))
        && d < 0.32 * len
    {
        return Under::Atom(id);
    }
    let bonds =
        g.bonds.iter().filter_map(|b| Some((b.id, to_segment(p, place(g, b.begin)?, place(g, b.end)?))));
    if let Some((id, d)) = bonds.min_by(|a, b| a.1.total_cmp(&b.1))
        && d < 0.22 * len
    {
        return Under::Bond(id);
    }
    // A frame is taken by its edge, so that one can work inside it.
    let hit = |(what, r): &(Under, Rect)| match what {
        Under::Shape(_) => r.expand(3.0).contains(p) && !r.shrink(4.0).contains(p),
        _ => r.contains(p),
    };
    thing_rects(g).into_iter().find(hit).map_or(Under::Paper, |t| t.0)
}

/// The atoms that are joined to this one, itself included.
pub(crate) fn molecule(g: &SceneGraph, from: AtomId) -> Vec<AtomId> {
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
fn operation(
    pen: Pen,
    label: &str,
    g: &SceneGraph,
    from: (Under, Pos2),
    to: Pos2,
    len: f32,
) -> Option<DrawOp> {
    let (what, start) = from;
    let origin = if let Under::Atom(id) = what { place(g, id).unwrap_or(start) } else { start };
    let by = to - origin;
    let dragged = (to - start).length() > 0.3 * len;
    // In steps, so that angles come out right without care.
    let angle = |step: f32| f64::from((by.y.atan2(by.x).to_degrees() / step).round() * step);
    let (x, y) = (f64::from(start.x), f64::from(start.y));
    Some(match (pen, what) {
        // These are not operations of their own: see `select` and `canvas_pointer`.
        (Pen::Move | Pen::Style(_), _) => return None,
        (Pen::Caption, _) => DrawOp::AddTextBox { x, y, markup: label.to_owned(), font_size_pt: None },
        (Pen::Arrow(kind), _) => {
            // A click makes one of a usual length.
            let end = if dragged { to } else { start + vec2(3.0 * len, 0.0) };
            let level = (end.y - start.y).abs() < 0.12 * (end.x - start.x).abs();
            let curved = matches!(
                kind,
                ArrowKind::CurvedMechanism | ArrowKind::CurvedFishhook | ArrowKind::CurvedByproduct
            );
            let y2 = if level && !curved { start.y } else { end.y };
            DrawOp::AddArrow { kind, x1: x, y1: y, x2: end.x.into(), y2: y2.into(), above: None, below: None }
        }
        (Pen::Shape(shape), _) if dragged => {
            DrawOp::AddShape { shape, x1: x, y1: y, x2: to.x.into(), y2: to.y.into(), title: None }
        }
        (Pen::Stamp(kind), _) => DrawOp::AddStamp { kind, x, y, on_arrow_id: None },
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
        (Pen::Bond(preset), _) => {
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
        (Pen::Ring(ring), _) => DrawOp::StampRing { ring, x, y },
        (Pen::Atom, Under::Atom(id)) => {
            DrawOp::SetLabel { atom_id: Some(id.to_string()), x, y, text: label.to_owned() }
        }
        (Pen::Atom, Under::Paper) => DrawOp::SetLabel { atom_id: None, x, y, text: label.to_owned() },
        (Pen::Atom | Pen::Shape(_), _) | (Pen::Erase, Under::Paper) => return None,
        (Pen::Erase, _) => return erase(g, what),
    })
}

fn erase(g: &SceneGraph, what: Under) -> Option<DrawOp> {
    if let Some(s) = what.thing(g) {
        return Some(DrawOp::DeleteSelection {
            atom_ids: Vec::new(),
            bond_ids: Vec::new(),
            arrow_ids: s.arrow_ids,
            text_ids: s.text_ids,
            shape_ids: s.shape_ids,
            stamp_ids: s.stamp_ids,
        });
    }
    match what {
        Under::Atom(id) => Some(DrawOp::EraseAtom { atom_id: id.to_string() }),
        Under::Bond(id) => Some(DrawOp::EraseBond { bond_id: id.to_string() }),
        _ => None,
    }
}

fn color(rgba: u32) -> Color32 {
    let [r, g, b, a] = rgba.to_be_bytes();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn paint(p: &Painter, d: &DisplayScene, paper: &Paper) {
    let at = |x: f32, y: f32| paper.at(pos2(x, y));
    let lines = |all: &[chem_layout::DisplayLine], of: fn(Color32) -> Color32| {
        for l in all {
            let stroke = Stroke::new((l.width_pt * paper.zoom).max(1.0), of(color(l.color_rgba)));
            let ends = [at(l.x1, l.y1), at(l.x2, l.y2)];
            if l.dashed {
                p.add(Shape::dashed_line(&ends, stroke, 3.0 * paper.zoom, 2.0 * paper.zoom));
            } else {
                p.line_segment(ends, stroke);
            }
        }
    };
    let fills = |all: &[chem_layout::DisplayPolygon], of: fn(Color32) -> Color32| {
        for f in all {
            let points = f.points.iter().map(|q| at(q[0], q[1])).collect();
            p.add(Shape::convex_polygon(points, of(color(f.color_rgba)), Stroke::NONE));
        }
    };
    fills(&d.backdrop_polygons, theme::back);
    lines(&d.backdrop_lines, theme::back);
    lines(&d.lines, theme::ink);
    fills(&d.polygons, theme::ink);
    for run in &d.glyph_runs {
        let font = FontId::new(run.font_size_pt * paper.zoom, FontFamily::Name(LABELS.into()));
        let text = p.layout_no_wrap(run.text.clone(), font, theme::ink(color(run.color_rgba)));
        // The engine gives the baseline.
        let base = text.rows.first().and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y)).unwrap_or(0.0);
        p.galley(at(run.x, run.y) - vec2(0.0, base), text, Color32::BLACK);
    }
}

/// Length of a bond on screen, in points, when the drawing is at 100%.
const EASY: f32 = 60.0;

/// A faint grid of points, six bonds apart.
fn dots(p: &Painter, paper: &Paper, len: f32) {
    let step = 6.0 * len;
    if step * paper.zoom < 30.0 {
        return;
    }
    let (min, max) = (paper.back(paper.rect.min), paper.back(paper.rect.max));
    let mut y = (min.y / step).ceil() * step;
    while y < max.y {
        let mut x = (min.x / step).ceil() * step;
        while x < max.x {
            p.circle_filled(paper.at(pos2(x, y)), 0.8, theme::strong_line());
            x += step;
        }
        y += step;
    }
}

#[allow(clippy::cast_possible_truncation)]
fn ghost(p: &Painter, preview: &EditPreviewDto, paper: &Paper, width: f32) {
    let at = |x: f64, y: f64| paper.at(pos2(x as f32, y as f32));
    for (all, color) in [(&preview.removed, theme::error()), (&preview.added, theme::selection())] {
        for b in all {
            let (a, c) = (at(b.x1, b.y1), at(b.x2, b.y2));
            let side = (c - a).normalized().rot90() * width * 2.2;
            let offsets: &[f32] = match b.order {
                2 => &[-0.5, 0.5],
                3 => &[-1.0, 0.0, 1.0],
                _ => &[0.0],
            };
            for o in offsets {
                let stroke =
                    Stroke::new(if b.stereo > 0 { width * 2.5 } else { width }, color.gamma_multiply(0.55));
                p.line_segment([a + side * *o, c + side * *o], stroke);
            }
        }
    }
    for (all, color) in [(&preview.removed_atoms, theme::error()), (&preview.new_atoms, theme::selection())] {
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
        self.go(Mode::Draw);
    }

    pub(crate) fn bond_length(&self) -> f32 {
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
        self.insert_typed(true);
    }

    /// As [`Self::draw_typed`], in place of what is drawn or beside it.
    pub fn insert_typed(&mut self, replace: bool) {
        let text = self.sketch.typed.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let named = || chem_model::naming::scene_from_smiles(&text, "", 14.4).is_some();
        let smiles = match self.engine.resolve_name(&text) {
            Some(known) => known.smiles,
            None => text.clone(),
        };
        let omitted =
            chem_model::naming::scene_from_smiles(&smiles, "", 14.4).map_or(0, |d| d.omitted_stereo);
        let plain = !chem_rdkit_known(self);
        let done = if replace || !self.has_structure() {
            self.act(|e| e.load_smiles(&smiles)).is_some()
        } else {
            self.act(|e| e.insert_smiles(&smiles, None, None)).is_some()
        };
        if !done {
            if !named() {
                self.error = Some(format!(
                    "\u{201c}{text}\u{201d} is neither a SMILES nor a name that is known here."
                ));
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

    /// The workspace for drawing.
    pub(crate) fn draw_space(&mut self, ui: &mut Ui, free: bool) {
        let rail = egui::Frame::new().fill(theme::panel()).inner_margin(egui::Margin::symmetric(6, 8));
        egui::Panel::left("rail").exact_size(44.0).resizable(false).frame(rail).show(ui, |ui| {
            ui.add_enabled_ui(free, |ui| self.rail(ui));
        });
        let white = egui::Frame::new().fill(theme::paper());
        egui::CentralPanel::default().frame(white).show(ui, |ui| {
            if let Some((what, _)) = self.working() {
                crate::spectra::busy(ui, what);
                return;
            }
            let all = ui.available_rect_before_wrap();
            self.canvas(ui);
            self.pen_options(ui, all);
            self.zoom_buttons(ui, all);
        });
    }

    /// The tools, one above the other.
    fn rail(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
        let tool = |ui: &mut Ui, icon: Icon, name: &str, on: bool| {
            let (rect, r) = ui.allocate_exact_size(vec2(32.0, 31.0), Sense::click());
            let enabled = ui.is_enabled();
            r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, name));
            let (fill, line, ink) = match (on, r.hovered()) {
                (true, _) => (theme::tint(), theme::tint_line(), theme::primary_ink()),
                (_, true) => (theme::light(), Color32::TRANSPARENT, theme::text()),
                _ => (Color32::TRANSPARENT, Color32::TRANSPARENT, theme::ink2()),
            };
            ui.painter().rect(rect, 7.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
            if r.has_focus() {
                ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.5, theme::selection()), StrokeKind::Inside);
            }
            icon.paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(17.0, 17.0)), ink);
            r.on_hover_cursor(CursorIcon::PointingHand)
        };
        let gap = |ui: &mut Ui| {
            let (r, _) = ui.allocate_exact_size(vec2(32.0, 5.0), Sense::hover());
            ui.painter().hline(
                r.shrink2(vec2(6.0, 0.0)).x_range(),
                r.center().y,
                Stroke::new(1.0, theme::strong_line()),
            );
        };
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                for (icon, name, first) in RAIL {
                    let on = self.sketch.pen.is_kind_of(first);
                    if tool(ui, icon, name, on).on_hover_text(format!("{name}\n{}", first.hint())).clicked()
                        && !on
                    {
                        self.sketch.pen = first;
                    }
                }
                gap(ui);
                let r = ui
                    .add_enabled_ui(self.has_structure(), |ui| tool(ui, icons::CLEANUP, "Clean Up 2D", false))
                    .inner;
                if r.on_hover_text("Clean Up 2D: even lengths and angles").clicked() {
                    self.run_command(Do::CleanUp, &ui.ctx().clone());
                }
                let r =
                    ui.add_enabled_ui(self.has_structure(), |ui| tool(ui, icons::FLIP, "Flip", false)).inner;
                if r.on_hover_text("Mirror the drawing from left to right").clicked() {
                    self.edit(&DrawOp::Flip { horizontal: true });
                }
                gap(ui);
                let look = Look {
                    font: Face::MonoBold,
                    size: 9.5,
                    high: 24.0,
                    pad: vec2(0.0, 0.0),
                    line: theme::line(),
                    ink: theme::ink2(),
                    ..Look::plain()
                };
                let on = self.sketch.numbers;
                let look = if on {
                    Look { fill: theme::tint(), line: theme::tint_line(), ink: theme::primary_ink(), ..look }
                } else {
                    look
                };
                let r = button_with(ui, "#", look, Extra { wide: true, on, ..Extra::default() });
                if r.on_hover_text("Number the atoms").clicked() {
                    self.sketch.numbers = !on;
                }
            });
    }

    /// The bar above the drawing with the kinds of the tool in hand.
    fn pen_options(&mut self, ui: &mut Ui, all: Rect) {
        let pen = self.sketch.pen;
        let text = matches!(pen, Pen::Atom | Pen::Caption);
        if pen.options().is_empty() && !text && pen != Pen::Move {
            return;
        }
        // As wide as it was in the last frame, in the middle.
        let id = ui.id().with(("options", std::mem::discriminant(&pen)));
        let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(400.0).min(all.width() - 16.0);
        let rect = Rect::from_center_size(pos2(all.center().x, all.top() + 25.0), vec2(wide, 30.0));
        let mut used = wide;
        crate::spectra::floating(ui, rect, |ui| {
            let start = ui.cursor().left();
            for (p, name) in pen.options() {
                if theme::toggle(ui, name, pen == *p).clicked() {
                    self.sketch.pen = *p;
                }
            }
            if text {
                for atom in Pen::ATOMS {
                    let on = pen == Pen::Atom && self.sketch.label == atom;
                    if theme::toggle(ui, atom, on).clicked() {
                        (self.sketch.pen, self.sketch.label) = (Pen::Atom, atom.into());
                    }
                }
                let field = egui::TextEdit::singleline(&mut self.sketch.label).desired_width(110.0);
                ui.add(field).on_hover_text(
                    "Any element or group, such as Si, OMe or NHBoc, or the text of a caption",
                );
                for (p, name) in [(Pen::Atom, "Atom / Group"), (Pen::Caption, "Caption")] {
                    if theme::toggle(ui, name, pen == p).clicked() {
                        self.sketch.pen = p;
                    }
                }
            }
            if pen == Pen::Move {
                self.selection_options(ui);
            }
            if matches!(pen, Pen::Bond(_)) {
                ui.add(
                    egui::Label::new(Face::Regular.text("click bond = cycle order", 11.0, theme::gray()))
                        .extend(),
                );
            }
            used = ui.min_rect().right() - start + 12.0;
        });
        if (used - wide).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_repaint();
        }
    }

    fn zoom_buttons(&mut self, ui: &mut Ui, all: Rect) {
        let rect = Rect::from_min_size(all.left_bottom() + vec2(12.0, -44.0), vec2(136.0, 32.0));
        let easy = EASY / self.bond_length();
        crate::spectra::floating(ui, rect, |ui| {
            let look = Look {
                font: Face::Semibold,
                size: 11.5,
                high: 24.0,
                pad: vec2(7.0, 0.0),
                ink: theme::text(),
                ..Look::option()
            };
            let now = self.sketch.look.map_or(easy, |l| l.0);
            let mut by = None;
            if button(ui, "\u{2212}", look).on_hover_text("Smaller").clicked() {
                by = Some(now / 1.2);
            }
            let text = format!("{:.0}%", now / easy * 100.0);
            if button(ui, &text, Look { font: Face::Mono, ..look }).on_hover_text("Click for 100%").clicked()
            {
                by = Some(easy);
            }
            if button(ui, "+", look).on_hover_text("Larger").clicked() {
                by = Some(now * 1.2);
            }
            if button(ui, "Fit", look).on_hover_text("All of the drawing (Home)").clicked() {
                self.sketch.look = None;
            }
            if let (Some(zoom), Some(look)) = (by, self.sketch.look.as_mut()) {
                look.0 = zoom.clamp(easy * 0.1, easy * 8.0);
            }
        });
    }

    /// The drawing in the middle of the window.
    pub(crate) fn canvas(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let r = ui.allocate_rect(rect, Sense::click_and_drag());
        let len = self.bond_length();
        let Some(d) = self.laid_out() else {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "This structure cannot be shown.",
                FontId::proportional(14.0),
                theme::gray(),
            );
            return;
        };
        let easy = EASY / len;
        if self.sketch.look.is_none() {
            let paper = if self.has_structure() {
                Paper::fitting(rect.shrink(60.0), &d, 1.54 * easy)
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
        dots(&p, &paper, len);
        if let Some(at) = r.hover_pos().filter(|_| self.sketch.drag.is_none()) {
            let g = &self.engine.scene;
            match under(g, paper.back(at), len) {
                Under::Atom(id) => {
                    if let Some(c) = place(g, id) {
                        p.circle_filled(
                            paper.at(c),
                            0.3 * len * zoom,
                            theme::selection().gamma_multiply(0.18),
                        );
                    }
                }
                Under::Bond(id) => {
                    if let Some((a, b)) =
                        g.bond(id).and_then(|b| Some((place(g, b.begin)?, place(g, b.end)?)))
                    {
                        let stroke = Stroke::new(0.3 * len * zoom, theme::selection().gamma_multiply(0.18));
                        p.line_segment([paper.at(a), paper.at(b)], stroke);
                    }
                }
                Under::Paper => {}
                thing => {
                    if let Some(r) = thing.place_of(g) {
                        let r = Rect::from_two_pos(paper.at(r.min), paper.at(r.max));
                        p.rect_stroke(r, 4.0, Stroke::new(1.0, theme::selection()), StrokeKind::Outside);
                    }
                }
            }
        }
        if self.sketch.pen == Pen::Move {
            self.paint_selection(&p, &paper, len, r.interact_pointer_pos().map(|q| paper.back(q)));
        }
        paint(&p, &d, &paper);
        if let Some(op) = op
            && let Ok(preview) = self.engine.preview_edit(&op)
        {
            ghost(&p, &preview, &paper, (0.06 * len * zoom).max(1.5));
            #[allow(clippy::cast_possible_truncation)]
            let at = |x: f64, y: f64| paper.at(pos2(x as f32, y as f32));
            let stroke = Stroke::new(1.5, theme::selection());
            match op {
                DrawOp::AddArrow { x1, y1, x2, y2, .. } => {
                    p.arrow(at(x1, y1), at(x2, y2) - at(x1, y1), stroke)
                }
                DrawOp::AddShape { x1, y1, x2, y2, .. } => {
                    p.rect_stroke(
                        Rect::from_two_pos(at(x1, y1), at(x2, y2)),
                        2.0,
                        stroke,
                        StrokeKind::Middle,
                    );
                }
                _ => {}
            }
        }
        if !self.has_structure() {
            let text = "Draw here, or type a name or SMILES at the right.";
            p.text(
                rect.center_top() + vec2(0.0, 60.0),
                Align2::CENTER_TOP,
                text,
                FontId::proportional(14.0),
                theme::gray(),
            );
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
                (Pen::Style(_), Under::Bond(_)) => CursorIcon::PointingHand,
                _ => CursorIcon::Crosshair,
            });
        }
        // Keys work on what is under the pointer.
        if self.sketch.hover_keys
            && r.hovered()
            && !ui.ctx().egui_wants_keyboard_input()
            && self.sketch.drag.is_none()
        {
            let hit = |k: Key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            if (hit(Key::Delete) || hit(Key::Backspace))
                && let Some(op) = erase(&self.engine.scene, hovered)
            {
                self.edit(&op);
                return None;
            }
            if let Under::Atom(id) = hovered {
                let keys = [
                    (Key::C, "C"),
                    (Key::N, "N"),
                    (Key::O, "O"),
                    (Key::S, "S"),
                    (Key::F, "F"),
                    (Key::P, "P"),
                    (Key::L, "Cl"),
                    (Key::B, "Br"),
                    (Key::I, "I"),
                ];
                if let Some((_, text)) = keys.into_iter().find(|(k, _)| hit(*k)) {
                    self.edit(&DrawOp::SetLabel {
                        atom_id: Some(id.to_string()),
                        x: 0.0,
                        y: 0.0,
                        text: text.into(),
                    });
                    return None;
                }
            }
        }
        if r.drag_started() {
            let from = paper.back(ui.input(|i| i.pointer.press_origin()).unwrap_or(at));
            let what = under(&self.engine.scene, from, len);
            self.sketch.panning = !r.drag_started_by(PointerButton::Primary);
            if !self.sketch.panning && pen != Pen::Move {
                self.sketch.drag = Some((what, from));
            }
        }
        if r.dragged() && self.sketch.panning {
            if let Some((zoom, middle)) = &mut self.sketch.look {
                *middle -= r.drag_delta() / *zoom;
            }
            return None;
        }
        if pen == Pen::Move && !self.sketch.panning && !r.secondary_clicked() {
            return self.select_pointer(ui, r, paper, len, here);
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
            if let (Pen::Style(look), Under::Bond(id)) = (pen, hovered) {
                let action = format!("bond.set_style.{look}");
                if let Some(r) = self.act(|e| e.apply_draw_action(&action, Some(&id.to_string()))) {
                    self.message = r.message;
                }
                return None;
            }
            if let Some(op) = operation(pen, &label, &self.engine.scene, (hovered, here), here, len) {
                self.edit(&op);
            }
            return None;
        }
        if r.secondary_clicked() {
            if let Some(op) = erase(&self.engine.scene, hovered) {
                self.edit(&op);
            }
            return None;
        }
        if !r.hovered() && self.sketch.drag.is_none() {
            return None;
        }
        let from = self.sketch.drag.unwrap_or((hovered, here));
        // Nothing would be seen of a plain hover with these, or too much.
        let quiet = self.sketch.drag.is_none()
            && (matches!(pen, Pen::Move | Pen::Caption | Pen::Arrow(_) | Pen::Stamp(_))
                || (pen == Pen::Chain && hovered == Under::Paper));
        if quiet { None } else { operation(pen, &label, &self.engine.scene, from, here, len) }
    }

    /// The panel beside the drawing.
    pub(crate) fn structure_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 10.0);
            let q = self.engine.properties.clone();
            let label = self.compounds.iter().find(|c| c.active).map_or_else(String::new, |c| c.label.clone());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled_ui(self.has_structure(), |ui| button(ui, "3D View", Look::link())).inner.clicked() {
                        self.run_command(Do::Solid, &ui.ctx().clone());
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let text = format!("Properties \u{b7} {label}").to_uppercase();
                        ui.add(egui::Label::new(Face::Bold.text(text, 11.0, theme::ink2())).truncate());
                    });
                });
            });
            if self.has_structure() {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.spacing_mut().interact_size.y = 18.0;
                    fact(ui, "Formula", &q.formula);
                    fact(ui, "CIAAW 2021 MW", &format!("{:.3}", q.ciaaw_mw));
                    if let Some(name) = self.engine.structure_to_name() {
                        fact(ui, "Name", &name);
                    }
                    fact(ui, "CODATA Exact Mass", &format!("{:.6}", q.codata_exact_mass));
                    fact(ui, "[M + H]\u{207a}", &format!("{:.5}", q.esi_m_plus_h));
                    fact(ui, "[M + Na]\u{207a}", &format!("{:.5}", q.esi_m_plus_na));
                    fact(ui, "[M \u{2212} H]\u{207b}", &format!("{:.5}", q.esi_m_minus_h));
                    fact(ui, "SMILES", &q.smiles);
                    if q.rdkit_ready {
                        fact(ui, "InChIKey", &q.inchi_key);
                    }
                });
                if button_with(ui, "Clear canvas", Look::plain(), Extra { icon: Some(icons::CLEAR), ..Extra::default() }).clicked() {
                    self.edit(&DrawOp::ClearCanvas);
                    self.sketch.look = None;
                }
                rule(ui);
                self.med_chem(ui);
                rule(ui);
                let frame = egui::Frame::new().fill(theme::raised()).stroke(Stroke::new(1.0, theme::line())).corner_radius(6);
                frame.inner_margin(7.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let good = q.warnings.is_empty();
                            let name = if good { "Ask AI" } else { "Ask AI (All)" };
                            let r = button(ui, name, Look::link());
                            if r.on_hover_text("Have the copilot look over the structure").clicked() {
                                let text = crate::copilot::review(&self.engine, None);
                                self.ask_copilot(text);
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let (text, ink) = if good {
                                    ("\u{2713} Structure Check \u{b7} No valence or stereo problems", theme::ok())
                                } else {
                                    ("Structure Check", theme::text())
                                };
                                ui.add(egui::Label::new(Face::Medium.text(text, 11.0, ink)).truncate());
                            });
                        });
                    });
                    for w in &q.warnings {
                        ui.label(Face::Semibold.text(&w.title, 11.0, theme::warning())).on_hover_text(&w.message);
                        if ui.push_id(&w.id, |ui| button(ui, "Ask My AI", Look::link())).inner.clicked() {
                            let text = crate::copilot::review(&self.engine, Some(w));
                            self.ask_copilot(text);
                        }
                    }
                });
                rule(ui);
                title(ui, "Copy as...");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (kind, room) = (self.sketch.selection.kind, ui.available_width() - 30.0);
                    let look = Look { line: theme::primary(), fill: theme::tint(), ink: theme::text(), high: 31.0, ..Look::plain() };
                    let r = ui.allocate_ui(vec2(room, 31.0), |ui| wide(ui, kind.name(), look)).inner;
                    if r.on_hover_text(format!("Copy what is selected, or all. {}", kind.keys())).clicked() {
                        self.copy_as(kind, ui.ctx());
                    }
                    let look = Look { high: 31.0, ..Look::plain() };
                    let r = button_with(ui, "", look, Extra { menu: true, ..Extra::default() });
                    egui::Popup::menu(&r.on_hover_text("Other formats")).show(|ui| self.copy_items(ui));
                });
            } else {
                ui.label(small("Nothing is drawn yet. Files such as .mol, .sdf, .cdx and .cdxml can also be opened, or dropped here."));
            }
            rule(ui);
            ui.horizontal(|ui| {
                title(ui, "Insert SMILES or name");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Quick Insert...", Look::link()).clicked() {
                        self.run_command(Do::Insert, &ui.ctx().clone());
                    }
                });
            });
            let field = egui::TextEdit::singleline(&mut self.sketch.typed).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0));
            let r = ui.add(field.font(Face::Mono.size(11.5)).hint_text("e.g. c1ccc2ccccc2c1"));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            theme::check(ui, &mut self.sketch.replace, Face::Regular.text("Replace current structure", 11.0, theme::ink2()));
            if wide(ui, "Insert at Canvas", Look::main()).clicked() || enter {
                self.insert_typed(self.sketch.replace);
            }
            rule(ui);
            title(ui, "Export & Hand-Off");
            ui.add_enabled_ui(self.has_structure(), |ui| {
                let extra = Extra { icon: Some(icons::EXPORT), ..Extra::default() };
                if button_with(ui, "Export Options...", Look::plain(), extra).on_hover_text("MOL, CDXML, SVG or PDF").clicked() {
                    self.ask_structure();
                }
            });
        });
    }

    /// What a medicinal chemist looks at first.
    fn med_chem(&mut self, ui: &mut Ui) {
        let Some(d) = self.engine.compute_descriptors() else { return };
        ui.horizontal(|ui| {
            title(ui, "Med-Chem");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let open = self.sketch.med_chem;
                if button(ui, if open { "Hide" } else { "Show" }, Look::link()).clicked() {
                    self.sketch.med_chem = !open;
                }
                theme::pill(
                    ui,
                    format!("QED {:.2}", d.qed),
                    Face::Mono.size(9.5),
                    theme::ink2(),
                    theme::raised(),
                    theme::line(),
                    99,
                );
                let (text, ink) = if d.lipinski_pass {
                    ("Ro5 \u{2713}".into(), theme::ok())
                } else {
                    (format!("Ro5 {}", d.lipinski_violations), theme::warning())
                };
                theme::pill(ui, text, Face::Mono.size(9.5), ink, theme::raised(), ink, 99)
                    .on_hover_text("Lipinski's rule of five");
            });
        });
        if !self.sketch.med_chem {
            return;
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.spacing_mut().interact_size.y = 18.0;
            fact(ui, "cLogP", &format!("{:.2}", d.clogp));
            fact(ui, "TPSA", &format!("{:.1} \u{c5}\u{b2}", d.tpsa));
            fact(ui, "H-Bond Donors / Acceptors", &format!("{} / {}", d.hbd, d.hba));
            fact(ui, "Rotatable Bonds", &d.rot_bonds.to_string());
            fact(ui, "Fsp\u{b3}", &format!("{:.2}", d.fsp3));
            for k in &d.pka_estimates {
                fact(ui, &format!("pKa, {} ({})", k.group, k.kind), &format!("about {:.1}", k.value));
            }
            for a in &d.structural_alerts {
                ui.label(Face::Medium.text(&a.name, 11.0, theme::warning())).on_hover_text(&a.description);
            }
        });
    }

    /// Ways to copy, in a menu.
    pub(crate) fn copy_items(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        for kind in CopyKind::ALL {
            let b = egui::Button::new(format!("Copy {}", kind.name())).shortcut_text(kind.keys());
            if ui.add_enabled(self.has_structure(), b).clicked() {
                self.copy_as(kind, ui.ctx());
                ui.close();
            }
        }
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
            } else if self.on_protons()
                && self.engine.scene.atom(id).is_some_and(|a| a.implicit_h + a.explicit_h == 0)
            {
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
        if !self.has_structure() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                ui.label(Face::Regular.text("Assigning needs a structure.", 12.5, theme::gray()));
                if button(ui, "Draw the Structure", Look::main()).clicked() {
                    self.draw();
                }
            });
            return;
        }
        let estimated = if self.predicted { self.predictions() } else { Vec::new() };
        let Some(d) = self.laid_out() else { return };
        let (rect, r) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let p = ui.painter_at(rect);
        let len = self.bond_length();
        let paper = Paper::fitting(rect.shrink2(vec2(50.0, 30.0)), &d, 42.0 / len);
        self.sketch.picture = Some(paper);
        let g = &self.engine.scene;
        let size = (0.36 * len * paper.zoom).max(5.0);
        let picked = self.selected.as_ref().filter(|_| !self.two && !self.lcms);
        for l in self.links.iter().filter(|_| !self.two && !self.lcms) {
            if let Some(c) = l.atom_id.parse().ok().and_then(|id| place(g, id)) {
                let on = picked == Some(&l.multiplet_id);
                let fill = if on { theme::soft(0x00bd_d0f8) } else { theme::soft(0x00d9_f2e8) };
                p.circle_filled(paper.at(c), size, fill);
            }
        }
        paint(&p, &d, &paper);
        let mut pills: Vec<Rect> = Vec::new();
        for e in &estimated {
            let Some(id) = e.atom_id.parse::<AtomId>().ok() else { continue };
            let Some(c) = place(g, id) else { continue };
            // Away from the neighbors.
            let others = g.bonds.iter().filter_map(|b| match (b.begin == id, b.end == id) {
                (true, _) => place(g, b.end),
                (_, true) => place(g, b.begin),
                _ => None,
            });
            let away = others.fold(egui::Vec2::ZERO, |v, o| v + (c - o).normalized());
            let away = if away.length() < 0.1 { vec2(0.0, 1.0) } else { away.normalized() };
            // Turned aside where a label of the drawing is in the way.
            let spot =
                |turn: f32| paper.at(c) + (egui::emath::Rot2::from_angle(turn) * away) * vec2(40.0, 26.0);
            let free = |p: &Pos2| {
                let mine = Rect::from_center_size(*p, vec2(48.0, 17.0));
                pills.iter().all(|o| !o.intersects(mine))
                    && d.label_boxes.iter().all(|b| {
                        let b = Rect::from_two_pos(
                            paper.at(pos2(b.tight_ink.min_x, b.tight_ink.min_y)),
                            paper.at(pos2(b.tight_ink.max_x, b.tight_ink.max_y)),
                        );
                        !b.intersects(mine)
                    })
            };
            let at = [0.0, 0.8, -0.8, 1.6, -1.6].map(spot).into_iter().find(free).unwrap_or(spot(0.0));
            let text = p.layout_no_wrap(
                format!("\u{3b4} {:.2}", e.shift_ppm),
                Face::MonoBold.size(9.5),
                theme::estimate(),
            );
            let pill = Rect::from_center_size(at, text.size() + vec2(12.0, 4.0));
            pills.push(pill);
            p.rect(
                pill,
                7.0,
                theme::soft(0x00f5_f4fe),
                Stroke::new(1.0, theme::soft(0x00cb_c8f3)),
                StrokeKind::Inside,
            );
            p.galley(pill.min + vec2(6.0, 2.0), text, theme::estimate());
        }
        if self.two || self.lcms {
            return;
        }
        let nearest = |at: Pos2| {
            let atoms =
                g.atoms.iter().filter_map(|a| Some((a.id, (paper.at(place(g, a.id)?) - at).length())));
            atoms.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|a| a.1 < size.max(10.0)).map(|a| a.0)
        };
        let Some(id) = r.hover_pos().or(r.interact_pointer_pos()).and_then(nearest) else { return };
        if let Some(c) = place(g, id) {
            p.circle_stroke(paper.at(c), size, Stroke::new(1.5, theme::selection()));
        }
        ui.set_cursor_icon(CursorIcon::PointingHand);
        if r.clicked() {
            self.clicked_atom(id);
        }
    }

    /// Shifts estimated for the nucleus on screen, one for each atom that has any.
    pub(crate) fn predictions(&mut self) -> Vec<PredictedShiftDto> {
        let proton = self.on_protons();
        if let Some((of, p, all)) = &self.sketch.estimated
            && *p == proton
            && *of == self.engine.scene
        {
            return all.clone();
        }
        let report = self.engine.predict_nmr_shifts();
        let all = report.map_or_else(Vec::new, |r| if proton { r.proton_shifts } else { r.carbon_shifts });
        self.sketch.estimated = Some((self.engine.scene.clone(), proton, all.clone()));
        all
    }

    /// Look for the best pairs of signals and atoms.
    pub fn suggest(&mut self) {
        if self.multiplets.is_empty() {
            self.analyze_all(None);
        }
        self.sketch.suggestions = self.engine.auto_assign_nmr();
        self.predicted = true;
        self.message = match self.sketch.suggestions.len() {
            0 => "Nothing fits well enough to propose".into(),
            n => format!("Found {n} Hungarian auto-assign matches"),
        };
    }

    fn accept_all(&mut self) {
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

    fn name_atoms(&self, ids: &[String]) -> String {
        let (g, proton) = (&self.engine.scene, self.on_protons());
        let ids = ids.iter().filter_map(|a| a.parse().ok());
        let names: Vec<String> =
            ids.map(|id| if proton { hydrogen_name(g, id) } else { atom_name(g, id) }).collect();
        names.join(", ")
    }

    /// Pairs that were found, to accept one by one or together.
    pub(crate) fn matches(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title(ui, &format!("Proposed Matches \u{b7} {} pairs", self.sketch.suggestions.len()));
            let text = "From shifts estimated with increments: a place to start, not a proof.";
            ui.label(Face::Regular.text(text, 10.5, theme::gray()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, "Accept All", Look::main()).clicked() {
                    self.accept_all();
                }
                if button(ui, "Hide Matches", Look::plain()).clicked() {
                    self.sketch.suggestions.clear();
                }
            });
        });
        let limits = if self.on_protons() { (0.15, 0.4) } else { (1.5, 5.0) };
        let mut take = None;
        egui::ScrollArea::vertical().max_height(142.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, s) in self.sketch.suggestions.iter().enumerate() {
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 31.0), Sense::hover());
                let p = ui.painter();
                p.rect(
                    rect,
                    7.0,
                    theme::raised(),
                    Stroke::new(1.0, if r.contains_pointer() { theme::selection() } else { theme::line() }),
                    StrokeKind::Inside,
                );
                let m = self.multiplets.iter().find(|m| m.id == s.multiplet_id);
                let m = m.and_then(|m| m.label.as_deref()).unwrap_or("?");
                let first = format!(
                    "{} ({})  \u{2194}  {m}",
                    s.atom_label.split(" (").next().unwrap_or("").trim(),
                    self.name_atoms(&s.atom_ids)
                );
                let left = rect.left_center() + vec2(10.0, 0.0);
                p.text(left, Align2::LEFT_CENTER, first, Face::MonoBold.size(11.0), theme::text());
                let off = s.experimental_ppm - s.predicted_ppm;
                let second = format!(
                    "\u{3b4} exp {:.2} vs \u{3b4} pred {:.2} (\u{394}\u{3b4} {off:+.2})",
                    s.experimental_ppm, s.predicted_ppm
                );
                p.text(
                    pos2(rect.center().x, left.y),
                    Align2::CENTER_CENTER,
                    second,
                    Face::Mono.size(11.0),
                    theme::ink2(),
                );
                let (word, ink) = match off.abs() {
                    d if d <= limits.0 => ("High", theme::ok()),
                    d if d <= limits.1 => ("Good", theme::selection()),
                    _ => ("Check", theme::warning()),
                };
                let inside = egui::UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 3.0)));
                let mut ui = ui.new_child(inside.layout(egui::Layout::right_to_left(egui::Align::Center)));
                let look = Look {
                    font: Face::Semibold,
                    size: 10.5,
                    high: 20.0,
                    fill: theme::panel(),
                    ..Look::plain()
                };
                if button(&mut ui, "Accept", look).clicked() {
                    take = Some(i);
                }
                theme::badge(&mut ui, word, Face::Semibold.size(10.0), ink, ink);
            }
        });
        if let Some(i) = take {
            let s = self.sketch.suggestions.remove(i);
            self.assign(&s.atom_ids, &s.multiplet_id);
        }
    }

    /// The table with what belongs to every signal.
    pub(crate) fn assignments(&mut self, ui: &mut Ui) {
        let linked =
            self.multiplets.iter().filter(|m| self.links.iter().any(|l| l.multiplet_id == m.id)).count();
        ui.horizontal(|ui| {
            title(ui, &format!("Assignments \u{b7} {linked} linked / {} multiplets", self.multiplets.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(small("Select a multiplet chip or band above, then click an atom on the left."));
            });
        });
        let (mut pick, mut free) = (None, None);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let each = (ui.available_width() / 8.0 - 8.0).max(60.0);
            egui::Grid::new("assigned").num_columns(8).min_col_width(each).striped(true).show(ui, |ui| {
                for name in [
                    "Multiplet",
                    "\u{3b4} (ppm)",
                    "Mult.",
                    "J (Hz)",
                    "Integral",
                    "Assigned Atom",
                    "Provenance",
                    "",
                ] {
                    ui.label(Face::Semibold.text(name, 11.0, theme::gray()));
                }
                ui.end_row();
                for m in &self.multiplets {
                    let on = self.selected.as_ref() == Some(&m.id);
                    if ui.selectable_label(on, m.label.as_deref().unwrap_or("?")).clicked() {
                        pick = Some((!on).then(|| m.id.clone()));
                    }
                    ui.label(format!("{:.2}", m.ppm_center));
                    ui.label(&m.multiplicity);
                    let j: Vec<String> = m.j_hz.iter().map(|j| format!("{j:.1}")).collect();
                    ui.label(j.join(", "));
                    ui.label(m.n_h.map_or_else(String::new, |h| format!("{h:.2}")));
                    let names = self.assigned(&m.id);
                    let origin = self
                        .links
                        .iter()
                        .find(|l| l.multiplet_id == m.id)
                        .map_or("", |l| l.provenance.as_str());
                    if names.is_empty() {
                        ui.label("");
                        ui.label("");
                        ui.label("");
                    } else {
                        ui.label(Face::Semibold.text(names, 12.0, theme::ok()));
                        ui.label(small(origin));
                        if button(ui, "Remove", Look::link()).clicked() {
                            free = Some(m.id.clone());
                        }
                    }
                    ui.end_row();
                }
            });
            if self.multiplets.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    ui.label(Face::Regular.text(
                        "No multiplets yet. Click Auto-Pick Multiplets, pick one, and click its atoms.",
                        12.0,
                        theme::gray(),
                    ));
                });
            }
        });
        if let Some(p) = pick {
            self.selected = p;
        }
        if let Some(m) = free {
            let ids: Vec<String> =
                self.links.iter().filter(|l| l.multiplet_id == m).map(|l| l.id.clone()).collect();
            self.act(|e| {
                let before = e.undo_stack.len();
                for id in &ids {
                    e.delete_assignment_link(id)?;
                }
                e.undo_stack.truncate((before + 1).min(e.undo_stack.len()));
                Ok(())
            });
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
