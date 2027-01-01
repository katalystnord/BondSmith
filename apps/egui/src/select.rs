//! Selecting in the drawing, and what is done to all that is selected at once.

use bondsmith_engine::draw_ops::DrawOp;
use bondsmith_engine::scheme_ops::{self, AlignMode, Resolved, SchemeSelection};
use chem_clipboard::{ClipboardReadResult, CopyProfile};
use chem_model::{AtomId, BondId, SceneGraph};
use egui::{
    CursorIcon, Event, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Shape, Stroke, StrokeKind, Ui,
    Vec2, vec2,
};

use crate::app::{BondSmith, Mode};
use crate::structure::{Paper, Pen, Under, molecule, place, thing_rects, under};
use crate::theme::{self, Extra, Look, button, button_with, keys};

/// What the mouse is doing with the selection.
#[derive(Debug, Clone)]
pub enum Held {
    Box(Pos2),
    Lasso(Vec<Pos2>),
    Move { from: Pos2, copy: bool },
    Turn { around: Pos2, from: Pos2 },
}

/// What a copy is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CopyKind {
    #[default]
    Vector,
    Office,
    Smiles,
    Key,
}

impl CopyKind {
    pub const ALL: [Self; 4] = [Self::Vector, Self::Office, Self::Smiles, Self::Key];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Vector => "Vector \u{b7} Universal",
            Self::Office => "Vector \u{b7} MS Office (SVG first)",
            Self::Smiles => "SMILES",
            Self::Key => "InChIKey",
        }
    }

    #[must_use]
    pub fn keys(self) -> String {
        match self {
            Self::Vector => keys("C", false),
            Self::Office => keys("Alt+C", true),
            Self::Smiles => keys("Alt+C", false),
            Self::Key => String::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Selection {
    pub what: Resolved,
    /// Draw around things instead of pulling up a box.
    pub lasso: bool,
    held: Option<Held>,
    /// The drawing that was copied last. When it comes back it is pasted beside itself.
    copied: Option<Vec<u8>>,
    /// V went down as a letter, or the paste is done.
    typed_v: bool,
    /// How copies are made.
    pub kind: CopyKind,
    /// How often that was pasted, so that copies do not lie on each other.
    pasted: u8,
}

/// The selection as the engine's operations want it.
#[must_use]
pub fn named(r: &Resolved) -> SchemeSelection {
    fn all<T: ToString>(ids: &std::collections::BTreeSet<T>) -> Vec<String> {
        ids.iter().map(ToString::to_string).collect()
    }
    SchemeSelection {
        atom_ids: all(&r.atoms),
        bond_ids: all(&r.bonds),
        arrow_ids: all(&r.arrows),
        text_ids: all(&r.texts),
        shape_ids: all(&r.shapes),
        stamp_ids: all(&r.stamps),
    }
}

/// Leave out what is no longer in the drawing.
fn keep_existing(r: &mut Resolved, g: &SceneGraph) {
    r.atoms.retain(|id| g.atom(*id).is_some());
    r.bonds.retain(|id| g.bond(*id).is_some());
    r.arrows.retain(|id| g.arrows.iter().any(|a| a.id == *id));
    r.texts.retain(|id| g.text_boxes.iter().any(|a| a.id == *id));
    r.shapes.retain(|id| g.shapes.iter().any(|a| a.id == *id));
    r.stamps.retain(|id| g.stamps.iter().any(|a| a.id == *id));
}

fn has(r: &Resolved, g: &SceneGraph, what: Under) -> bool {
    match what {
        Under::Atom(id) => r.atoms.contains(&id),
        Under::Bond(id) => r.bonds.contains(&id),
        Under::Arrow(i) => g.arrows.get(i).is_some_and(|a| r.arrows.contains(&a.id)),
        Under::Text(i) => g.text_boxes.get(i).is_some_and(|a| r.texts.contains(&a.id)),
        Under::Shape(i) => g.shapes.get(i).is_some_and(|a| r.shapes.contains(&a.id)),
        Under::Stamp(i) => g.stamps.get(i).is_some_and(|a| r.stamps.contains(&a.id)),
        Under::Paper => false,
    }
}

fn put(r: &mut Resolved, g: &SceneGraph, what: Under, on: bool) {
    fn set<T: Ord>(all: &mut std::collections::BTreeSet<T>, id: T, on: bool) {
        if on {
            all.insert(id);
        } else {
            all.remove(&id);
        }
    }
    match what {
        Under::Atom(id) => set(&mut r.atoms, id, on),
        Under::Bond(id) => set(&mut r.bonds, id, on),
        Under::Arrow(i) => set(&mut r.arrows, g.arrows[i].id, on),
        Under::Text(i) => set(&mut r.texts, g.text_boxes[i].id, on),
        Under::Shape(i) => set(&mut r.shapes, g.shapes[i].id, on),
        Under::Stamp(i) => set(&mut r.stamps, g.stamps[i].id, on),
        Under::Paper => {}
    }
}

/// The molecule that this atom or bond is in, with its bonds, or the thing itself.
fn whole(g: &SceneGraph, what: Under) -> Resolved {
    let mut r = Resolved::default();
    let from = match what {
        Under::Atom(id) => Some(id),
        Under::Bond(id) => g.bond(id).map(|b| b.begin),
        _ => None,
    };
    if let Some(from) = from {
        r.atoms = molecule(g, from).into_iter().collect();
        r.bonds = bonds_within(g, &r);
    } else {
        put(&mut r, g, what, true);
    }
    r
}

fn bonds_within(g: &SceneGraph, r: &Resolved) -> std::collections::BTreeSet<BondId> {
    let both = |a: AtomId, b: AtomId| r.atoms.contains(&a) && r.atoms.contains(&b);
    g.bonds.iter().filter(|b| both(b.begin, b.end)).map(|b| b.id).collect()
}

/// All that lies inside, as `inside` tells of points of the drawing.
fn within(g: &SceneGraph, inside: impl Fn(Pos2) -> bool) -> Resolved {
    let mut r = Resolved::default();
    r.atoms = g.atoms.iter().filter(|a| place(g, a.id).is_some_and(&inside)).map(|a| a.id).collect();
    r.bonds = bonds_within(g, &r);
    for (what, rect) in thing_rects(g) {
        // A frame is taken with all of it, or pulling a box inside it would always take it.
        let all = match what {
            Under::Shape(_) => {
                [rect.min, rect.max, rect.left_bottom(), rect.right_top()].into_iter().all(&inside)
            }
            _ => inside(rect.center()),
        };
        if all {
            put(&mut r, g, what, true);
        }
    }
    r
}

fn join(r: &mut Resolved, more: Resolved) {
    r.atoms.extend(more.atoms);
    r.bonds.extend(more.bonds);
    r.arrows.extend(more.arrows);
    r.texts.extend(more.texts);
    r.shapes.extend(more.shapes);
    r.stamps.extend(more.stamps);
}

fn in_loop(all: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let mut b = all.len().wrapping_sub(1);
    for a in 0..all.len() {
        let (p1, p2) = (all[a], all[b]);
        if (p1.y > p.y) != (p2.y > p.y) && p.x < (p2.x - p1.x) * (p.y - p1.y) / (p2.y - p1.y) + p1.x {
            inside = !inside;
        }
        b = a;
    }
    inside
}

/// The place that the selection takes in the drawing.
fn bounds(g: &SceneGraph, r: &Resolved) -> Option<Rect> {
    let mut all = Rect::NOTHING;
    for id in r.atoms_with_bond_ends(g) {
        if let Some(p) = place(g, id) {
            all.extend_with(p);
        }
    }
    for (what, rect) in thing_rects(g) {
        if has(r, g, what) {
            all = all.union(rect);
        }
    }
    all.is_finite().then_some(all)
}

/// Degrees from one direction to the other, in steps of 15 unless `free`.
fn turned(around: Pos2, from: Pos2, to: Pos2, free: bool) -> f32 {
    let by = ((to - around).angle() - (from - around).angle()).to_degrees();
    let by = if by > 180.0 {
        by - 360.0
    } else if by < -180.0 {
        by + 360.0
    } else {
        by
    };
    if free { by } else { (by / 15.0).round() * 15.0 }
}

impl Held {
    fn operation(&self, r: &Resolved, here: Pos2, free: bool) -> Option<DrawOp> {
        let selection = named(r);
        if r.is_empty() {
            return None;
        }
        match self {
            Self::Move { from, copy } => {
                let by = here - *from;
                if by.length() < 0.05 {
                    return None;
                }
                let (dx, dy) = (by.x.into(), by.y.into());
                Some(if *copy {
                    DrawOp::DuplicateSelection { selection, dx, dy }
                } else {
                    DrawOp::MoveSelection { selection, dx, dy }
                })
            }
            Self::Turn { around, from } => {
                let by = turned(*around, *from, here, free);
                (by.abs() > 0.01).then(|| DrawOp::RotateSelection {
                    selection,
                    angle_deg: by.into(),
                    pivot_x: around.x.into(),
                    pivot_y: around.y.into(),
                })
            }
            _ => None,
        }
    }
}

/// Where the handle for turning is on screen.
#[must_use]
pub fn handle(g: &SceneGraph, r: &Resolved, paper: &Paper) -> Option<Pos2> {
    if r.atoms.len() < 2 && r.arrows.is_empty() && r.shapes.is_empty() {
        return None;
    }
    let b = bounds(g, r)?;
    Some(paper.at(b.center_top()) - vec2(0.0, 34.0))
}

impl BondSmith {
    /// The mouse in the drawing when the tool for selecting is in hand.
    pub(crate) fn select_pointer(
        &mut self,
        ui: &Ui,
        r: &egui::Response,
        paper: &Paper,
        len: f32,
        here: Pos2,
    ) -> Option<DrawOp> {
        let g = &self.engine.scene;
        keep_existing(&mut self.sketch.selection.what, g);
        let sel = &mut self.sketch.selection;
        let (shift, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
        let hovered = under(g, here, len);
        let knob = handle(g, &sel.what, paper);
        let on_knob = |p: Pos2| knob.is_some_and(|k| (k - p).length() < 9.0);
        if r.hovered() {
            ui.set_cursor_icon(match (&sel.held, hovered) {
                (Some(Held::Turn { .. }), _) => CursorIcon::Grabbing,
                (None, _) if on_knob(paper.at(here)) => CursorIcon::Grab,
                (Some(Held::Box(_) | Held::Lasso(_)), _) => CursorIcon::Crosshair,
                (None, Under::Paper) => CursorIcon::Default,
                (None, what) if !has(&sel.what, g, what) => CursorIcon::PointingHand,
                _ => CursorIcon::Move,
            });
        }
        if r.drag_started_by(PointerButton::Primary) {
            let from = paper.back(ui.input(|i| i.pointer.press_origin()).unwrap_or(paper.at(here)));
            let what = under(g, from, len);
            let around = bounds(g, &sel.what).map(|b| b.center());
            sel.held = Some(match around {
                Some(around) if on_knob(paper.at(from)) => Held::Turn { around, from },
                _ if what == Under::Paper && sel.lasso => Held::Lasso(vec![from]),
                _ if what == Under::Paper => Held::Box(from),
                _ => {
                    if !has(&sel.what, g, what) {
                        sel.what = whole(g, what);
                    }
                    Held::Move { from, copy: alt }
                }
            });
        }
        if let Some(Held::Lasso(all)) = &mut sel.held
            && all.last().is_none_or(|p| (*p - here).length() * paper.zoom() > 3.0)
        {
            all.push(here);
        }
        if r.drag_stopped() {
            let held = sel.held.take()?;
            let found = match &held {
                Held::Box(from) => {
                    let area = Rect::from_two_pos(*from, here);
                    within(g, |p| area.contains(p))
                }
                Held::Lasso(all) => within(g, |p| in_loop(all, p)),
                _ => {
                    let op = held.operation(&sel.what, here, shift)?;
                    self.edit_selected(&op);
                    return None;
                }
            };
            if shift {
                join(&mut sel.what, found);
            } else {
                sel.what = found;
            }
            return None;
        }
        if r.double_clicked() && hovered != Under::Paper {
            let all = whole(g, hovered);
            if shift {
                join(&mut sel.what, all);
            } else {
                sel.what = all;
            }
        } else if r.clicked() {
            let was = has(&sel.what, g, hovered);
            if !shift {
                sel.what = Resolved::default();
            }
            put(&mut sel.what, g, hovered, !shift || !was);
        }
        sel.held.as_ref()?.operation(&sel.what, here, shift)
    }

    /// Change the drawing, and select what came into being.
    fn edit_selected(&mut self, op: &DrawOp) {
        let Some(receipt) = self.act(|e| e.apply_edit(op)) else { return };
        self.message = receipt.message;
        self.sketch.suggestions.clear();
        if let Ok(new) = scheme_ops::resolve(&self.engine.scene, &receipt.created)
            && !new.is_empty()
        {
            self.sketch.selection.what = new;
        }
    }

    pub(crate) fn paint_selection(&self, p: &Painter, paper: &Paper, len: f32, here: Option<Pos2>) {
        let (g, sel) = (&self.engine.scene, &self.sketch.selection);
        let soft = theme::selection().gamma_multiply(0.22);
        for id in &sel.what.bonds {
            if let Some((a, b)) = g.bond(*id).and_then(|b| Some((place(g, b.begin)?, place(g, b.end)?))) {
                p.line_segment([paper.at(a), paper.at(b)], Stroke::new(0.3 * len * paper.zoom(), soft));
            }
        }
        for id in &sel.what.atoms {
            if let Some(c) = place(g, *id) {
                p.circle_filled(paper.at(c), 0.27 * len * paper.zoom(), soft);
            }
        }
        for (what, r) in thing_rects(g) {
            if has(&sel.what, g, what) {
                let r = Rect::from_two_pos(paper.at(r.min), paper.at(r.max));
                p.rect_stroke(r, 4.0, Stroke::new(1.5, theme::selection()), StrokeKind::Outside);
            }
        }
        let line = Stroke::new(1.0, theme::selection());
        match (&sel.held, here) {
            (Some(Held::Box(from)), Some(here)) => {
                let r = Rect::from_two_pos(paper.at(*from), paper.at(here));
                p.rect(r, 0.0, theme::selection().gamma_multiply(0.08), line, StrokeKind::Middle);
            }
            (Some(Held::Lasso(all)), _) => {
                p.add(Shape::line(all.iter().map(|q| paper.at(*q)).collect(), line));
            }
            _ => {
                if let (Some(k), Some(b)) = (handle(g, &sel.what, paper), bounds(g, &sel.what)) {
                    let b = Rect::from_two_pos(paper.at(b.min), paper.at(b.max)).expand(12.0);
                    p.add(Shape::dashed_line(
                        &[b.min, b.right_top(), b.max, b.left_bottom(), b.min],
                        line,
                        4.0,
                        3.0,
                    ));
                    p.line_segment([b.center_top(), k], line);
                    p.circle(k, 5.0, theme::paper(), Stroke::new(1.5, theme::selection()));
                }
            }
        }
    }

    /// Keys that work on the selection, or that make one.
    pub(crate) fn selection_keys(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Draw || ctx.egui_wants_keyboard_input() || self.working().is_some() {
            return;
        }
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let (mut copy, mut cut, mut paste) = (None, false, None);
        let mut typed = self.sketch.selection.typed_v;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    Event::Copy => {
                        copy = Some(match (i.modifiers.alt, i.modifiers.shift) {
                            (true, true) => CopyKind::Office,
                            (true, false) => CopyKind::Smiles,
                            _ => CopyKind::Vector,
                        });
                    }
                    Event::Cut => cut = true,
                    Event::Paste(text) => (paste, typed) = (Some(text.clone()), true),
                    // egui tells of Ctrl+V only if there is text. When V comes up that never went
                    // down, it was that, and there is something else to paste.
                    Event::Key { key: Key::V, pressed, .. } => {
                        if !pressed && !typed {
                            paste = Some(String::new());
                        }
                        typed = *pressed;
                    }
                    _ => {}
                }
            }
        });
        self.sketch.selection.typed_v = typed;
        if cut {
            self.copy_as(CopyKind::Vector, ctx);
            if !self.sketch.selection.what.is_empty() {
                self.delete_selected();
            }
        } else if let Some(kind) = copy {
            self.copy_as(kind, ctx);
        }
        if let Some(text) = paste {
            self.paste(&text);
        }
        if hit(Modifiers::COMMAND, Key::A) {
            self.sketch.pen = Pen::Move;
            self.sketch.selection.what = within(&self.engine.scene, |_| true);
        }
        if self.sketch.selection.what.is_empty() {
            return;
        }
        if hit(Modifiers::COMMAND, Key::D) {
            self.duplicate_selected();
        } else if hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace) {
            self.delete_selected();
        } else if hit(Modifiers::NONE, Key::Escape) {
            self.sketch.selection.what = Resolved::default();
        }
        for (key, by) in [
            (Key::ArrowLeft, vec2(-1.0, 0.0)),
            (Key::ArrowRight, vec2(1.0, 0.0)),
            (Key::ArrowUp, vec2(0.0, -1.0)),
            (Key::ArrowDown, vec2(0.0, 1.0)),
        ] {
            if hit(Modifiers::SHIFT, key) {
                self.nudge(by * 10.0);
            } else if hit(Modifiers::NONE, key) {
                self.nudge(by);
            }
        }
    }

    fn nudge(&mut self, by: Vec2) {
        let selection = named(&self.sketch.selection.what);
        self.edit_selected(&DrawOp::MoveSelection { selection, dx: by.x.into(), dy: by.y.into() });
    }

    fn delete_selected(&mut self) {
        let s = named(&self.sketch.selection.what);
        self.edit(&DrawOp::DeleteSelection {
            atom_ids: s.atom_ids,
            bond_ids: s.bond_ids,
            arrow_ids: s.arrow_ids,
            text_ids: s.text_ids,
            shape_ids: s.shape_ids,
            stamp_ids: s.stamp_ids,
        });
        self.sketch.selection.what = Resolved::default();
    }

    fn duplicate_selected(&mut self) {
        let by = f64::from(self.bond_length());
        let selection = named(&self.sketch.selection.what);
        self.edit_selected(&DrawOp::DuplicateSelection { selection, dx: by, dy: by });
    }

    /// Copy what is selected, or else all of the drawing.
    pub fn copy_as(&mut self, kind: CopyKind, ctx: &egui::Context) {
        self.sketch.selection.kind = kind;
        let mut what = self.sketch.selection.what.clone();
        if what.is_empty() {
            what = within(&self.engine.scene, |_| true);
        }
        if what.is_empty() {
            return;
        }
        let part = scheme_ops::extract_fragment(&self.engine.scene, &what);
        let profile = match kind {
            CopyKind::Vector => CopyProfile::UniversalMac,
            CopyKind::Office => CopyProfile::MsOfficeSvgFirst,
            CopyKind::Smiles => {
                match chem_model::naming::scene_to_smiles(&part).filter(|s| !s.is_empty()) {
                    Some(text) => {
                        self.message = format!("Copied the SMILES {text}");
                        ctx.copy_text(text);
                    }
                    None => self.error = Some("This has no SMILES.".into()),
                }
                return;
            }
            CopyKind::Key => {
                self.engine.refresh_properties(true);
                let key = self.engine.properties.inchi_key.clone();
                if bondsmith_engine::is_valid_inchikey(&key) {
                    self.message = format!("Copied the InChIKey {key}");
                    ctx.copy_text(key);
                } else {
                    self.error = Some("This has no InChIKey.".into());
                }
                return;
            }
        };
        let copied = self.engine.copy_selection_to_canvas_clipboard(&named(&what));
        // The engine makes pictures of all that is drawn, so for a moment only this is.
        let all = std::mem::replace(&mut self.engine.scene, part);
        let made = self.engine.build_clipboard_write_payload();
        self.engine.scene = all;
        let done = copied.and(made).and_then(|copy| {
            let drawing = copy.scene_json.clone();
            self.clip.put(copy, profile).map(|()| drawing)
        });
        match done {
            Ok(drawing) => {
                self.sketch.selection.copied = Some(drawing);
                self.sketch.selection.pasted = 0;
                self.message = "Copied as a drawing, SVG, PDF, CDX and picture".into();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Paste a structure from the clipboard. `text` is what is there as text.
    fn paste(&mut self, text: &str) {
        let found = self.clip.get();
        if let ClipboardReadResult::SceneJson(drawing) = &found
            && self.sketch.selection.copied.as_ref() == Some(drawing)
        {
            self.sketch.pen = Pen::Move;
            self.sketch.selection.pasted = self.sketch.selection.pasted % 12 + 1;
            let by = f64::from(self.bond_length()) * f64::from(self.sketch.selection.pasted);
            self.edit_selected(&DrawOp::PasteFragment { dx: by, dy: by });
            return;
        }
        // CDXML and MOL files also come as text.
        let (plain, text) = match &found {
            ClipboardReadResult::PlainText(t) => (true, t.clone()),
            ClipboardReadResult::Empty => (true, text.to_owned()),
            _ => (false, String::new()),
        };
        // Names are looked up, too.
        let line = text.trim();
        if plain && !line.is_empty() && !line.contains('\n') && !line.starts_with(['{', '<']) {
            self.sketch.typed = line.to_owned();
            self.insert_typed(false);
            return;
        }
        let found = if plain { ClipboardReadResult::PlainText(text) } else { found };
        if let Some(receipt) = self.act(|e| e.smart_paste_from_result(found, None, None)) {
            self.sketch.pen = Pen::Move;
            self.message = receipt.message;
            self.sketch.suggestions.clear();
            self.sketch.look = None;
            self.sketch.selection.what =
                scheme_ops::resolve(&self.engine.scene, &receipt.created).unwrap_or_default();
        }
    }

    /// What can be done with the selection, in the bar above the drawing.
    pub(crate) fn selection_options(&mut self, ui: &mut Ui) {
        for (lasso, name) in [(false, "Box"), (true, "Lasso")] {
            if theme::toggle(ui, name, self.sketch.selection.lasso == lasso).clicked() {
                self.sketch.selection.lasso = lasso;
            }
        }
        if self.sketch.selection.what.is_empty() {
            return;
        }
        ui.separator();
        let selection = named(&self.sketch.selection.what);
        let flip = |axis: &str| DrawOp::FlipSelection { selection: selection.clone(), axis: axis.into() };
        let align = |mode| DrawOp::AlignSelection { selection: selection.clone(), mode };
        let mut op = None;
        if button(ui, "Duplicate", Look::option()).on_hover_text("Ctrl+D, or drag with Alt").clicked() {
            self.duplicate_selected();
        }
        if button(ui, "Flip H", Look::option()).on_hover_text("Mirror from left to right").clicked() {
            op = Some(flip("horizontal"));
        }
        if button(ui, "Flip V", Look::option()).on_hover_text("Mirror from top to bottom").clicked() {
            op = Some(flip("vertical"));
        }
        if button(ui, "Clean Up", Look::option()).on_hover_text("Even lengths and angles").clicked() {
            op = Some(DrawOp::CleanUpSelection { selection: selection.clone() });
        }
        let r = button_with(ui, "Align", Look::option(), Extra { menu: true, ..Extra::default() });
        egui::Popup::menu(&r).show(|ui| {
            for (name, mode) in [
                ("Left", AlignMode::Left),
                ("Right", AlignMode::Right),
                ("Top", AlignMode::Top),
                ("Bottom", AlignMode::Bottom),
                ("In a Row", AlignMode::CenterY),
                ("In a Column", AlignMode::CenterX),
                ("Even Gaps Across", AlignMode::DistributeH),
                ("Even Gaps Down", AlignMode::DistributeV),
            ] {
                if ui.button(name).clicked() {
                    op = Some(align(mode));
                    ui.close();
                }
            }
        });
        if button(ui, "Delete", Look::option()).clicked() {
            self.delete_selected();
        } else if let Some(op) = op {
            self.edit_selected(&op);
        }
    }
}
