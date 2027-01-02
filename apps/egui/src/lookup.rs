//! What is known about a reaction or a compound: conditions, patents, and spectra from the literature.
//!
//! Nothing leaves the computer unless another source is chosen in the window, each time it is opened.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bondsmith_engine::v13_ops::{
    CompoundLookupRequest, LookupStatusDto, NmrRefLookupRequest, ReactionLookupRequest,
    lookup_compound_novelty_impl, lookup_get_status_impl, lookup_reaction_precedents_impl,
    lookup_reference_nmr_impl,
};
use bondsmith_lookup::{
    CompoundLookupResponse, FederatedLookupSummary, GreenSolventRating, LitNmrOverlaySpec,
    NmrRefLookupResponse, NoveltyStatus, OpenAlexMetaPointer, ReactionLookupResponse, ScaleClass,
    StoichiometryTransferPayload,
};
use chem_model::SceneGraph;
use chem_model::naming::{scene_from_smiles, scene_to_smiles};
use egui::{Context, FontId, Painter, Stroke, Ui, pos2};

use crate::app::BondSmith;
use crate::sheet::Sheet;
use crate::shell::Do;
use crate::theme::{self, Face, Look, button, small, title};
use crate::view1d::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Reaction,
    Compound,
    Shifts,
}

/// Where to look, and what is sent for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reach {
    #[default]
    Here,
    Hidden,
    Open,
}

impl Reach {
    const ALL: [(Self, &str); 3] =
        [(Self::Here, "This computer"), (Self::Hidden, "Online, disguised"), (Self::Open, "Online")];

    fn id(self) -> String {
        match self {
            Self::Here => "strict_offline",
            Self::Hidden => "k_anonymity_and_blurred",
            Self::Open => "federated_open_allowlist",
        }
        .into()
    }

    fn sends(self, about: About) -> &'static str {
        match (self, about) {
            (_, About::Shifts) | (Self::Here, _) => "Nothing is sent.",
            (Self::Hidden, About::Reaction) => "Sends the kind of reaction to OpenAlex, not the structures.",
            (Self::Hidden, About::Compound) => {
                "Sends the first 4 letters of the InChIKey to ChEMBL, and compares the answers here."
            }
            (Self::Open, About::Reaction) => "Sends what is searched for to OpenAlex. Not for secret work.",
            (Self::Open, About::Compound) => {
                "Sends the structure or name to PubChem, ChEMBL and OpenAlex. Not for secret work."
            }
        }
    }
}

#[derive(Debug)]
pub enum Answer {
    Reaction(Box<ReactionLookupResponse>),
    Compound(Box<CompoundLookupResponse>),
    Shifts(Box<NmrRefLookupResponse>),
}

#[derive(Debug)]
pub struct Lookup {
    pub about: About,
    pub reach: Reach,
    /// A kind of reaction or a reaction SMILES, and a name, SMILES or InChIKey.
    pub reaction: String,
    pub compound: String,
    pub green: bool,
    status: Result<LookupStatusDto, String>,
    waiting: Option<Receiver<Result<Answer, String>>>,
    pub answer: Option<Result<Answer, String>>,
}

enum Wish {
    Weigh(Box<StoichiometryTransferPayload>),
    Overlay(Box<LitNmrOverlaySpec>),
    Visit(String),
}

impl Lookup {
    /// Ask, in a thread of its own: an answer from far away can take long.
    pub fn search(&mut self, ctx: &Context) {
        let (about, green, reach) = (self.about, self.green, Some(self.reach.id()));
        let text = match about {
            About::Reaction => self.reaction.trim().to_owned(),
            _ => self.compound.trim().to_owned(),
        };
        if text.is_empty() {
            return;
        }
        let (tell, hear) = channel();
        let ctx = ctx.clone();
        self.answer = None;
        self.waiting = Some(hear);
        std::thread::spawn(move || {
            // The window may be gone by then, which is fine.
            let _ = tell.send(ask(about, text, green, reach));
            ctx.request_repaint();
        });
    }

    fn collect(&mut self) {
        let Some(hear) = &self.waiting else { return };
        self.answer = match hear.try_recv() {
            Ok(a) => Some(a),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Some(Err("The search broke off.".into())),
        };
        self.waiting = None;
    }

    /// Wait for the answer. For tests and pictures.
    pub fn finish(&mut self) {
        if let Some(hear) = self.waiting.take() {
            self.answer = Some(hear.recv().unwrap_or_else(|_| Err("The search broke off.".into())));
        }
    }
}

/// An InChIKey, a SMILES or a name, each where the engine wants it.
fn sorted(text: String) -> (Option<String>, Option<String>, Option<String>) {
    let key = text.len() == 27 && text.as_bytes()[14] == b'-' && text.as_bytes()[25] == b'-';
    if key {
        (Some(text), None, None)
    } else if scene_from_smiles(&text, "acs_1996", 14.4).is_some() {
        (None, Some(text), None)
    } else {
        (None, None, Some(text))
    }
}

fn ask(about: About, text: String, green: bool, reach: Option<String>) -> Result<Answer, String> {
    match about {
        About::Reaction => {
            let scheme = text.contains('>');
            let request = ReactionLookupRequest {
                reaction_smiles: scheme.then(|| text.clone()),
                transformation_query: (!scheme).then_some(text),
                green_solvent_only: Some(green),
                privacy_mode: reach,
                ..ReactionLookupRequest::default()
            };
            lookup_reaction_precedents_impl(&request).map(|r| Answer::Reaction(Box::new(r)))
        }
        About::Compound => {
            let (inchikey, smiles, query) = sorted(text);
            let request = CompoundLookupRequest {
                inchikey,
                smiles,
                query,
                privacy_mode: reach,
                ..CompoundLookupRequest::default()
            };
            lookup_compound_novelty_impl(&request).map(|r| Answer::Compound(Box::new(r)))
        }
        About::Shifts => {
            let (inchikey, smiles, query) = sorted(text);
            let request = NmrRefLookupRequest { inchikey, smiles, query, ..NmrRefLookupRequest::default() };
            lookup_reference_nmr_impl(&request).map(|r| Answer::Shifts(Box::new(r)))
        }
    }
}

/// The reaction that is drawn, as SMILES: what is before the longest arrow, and what is after it.
#[must_use]
pub fn drawn_reaction(scene: &SceneGraph) -> Option<String> {
    let long = |a: &chem_model::SchemeArrow| (a.end.x - a.start.x).hypot(a.end.y - a.start.y);
    let arrow = scene.arrows.iter().max_by(|a, b| long(a).total_cmp(&long(b)))?;
    let (dx, dy) = (arrow.end.x - arrow.start.x, arrow.end.y - arrow.start.y);
    let along = |x: f64, y: f64| {
        ((x - arrow.start.x) * dx + (y - arrow.start.y) * dy) / (dx * dx + dy * dy).max(1e-9)
    };
    // Each molecule as a whole, by where its middle is.
    let mut whole: Vec<usize> = (0..scene.atoms.len()).collect();
    let at = |id| scene.atoms.iter().position(|a| a.id == id);
    for b in &scene.bonds {
        if let (Some(i), Some(j)) = (at(b.begin), at(b.end)) {
            let (from, to) = (whole[i], whole[j]);
            whole.iter_mut().filter(|w| **w == from).for_each(|w| *w = to);
        }
    }
    let middle = |w: usize| {
        let all: Vec<f64> = (scene.atoms.iter().zip(&whole).filter(|(_, x)| **x == w))
            .map(|(a, _)| along(a.position.x, a.position.y))
            .collect();
        all.iter().sum::<f64>() / all.len().max(1) as f64
    };
    let side = |keep: &dyn Fn(f64) -> bool| {
        let mut part = scene.clone();
        let ids: std::collections::BTreeSet<_> =
            scene.atoms.iter().zip(&whole).filter(|(_, w)| keep(middle(**w))).map(|(a, _)| a.id).collect();
        part.atoms.retain(|a| ids.contains(&a.id));
        part.bonds.retain(|b| ids.contains(&b.begin) && ids.contains(&b.end));
        if part.atoms.is_empty() { None } else { scene_to_smiles(&part) }
    };
    Some(format!("{}>>{}", side(&|t| t < 0.0)?, side(&|t| t > 1.0)?))
}

impl BondSmith {
    pub fn open_lookup(&mut self, about: About) {
        let p = &self.engine.properties;
        self.lookup = Some(Lookup {
            about,
            reach: Reach::Here,
            reaction: drawn_reaction(&self.engine.scene).unwrap_or_default(),
            compound: if p.inchi_key.len() == 27 { p.inchi_key.clone() } else { p.smiles.clone() },
            green: false,
            status: lookup_get_status_impl(),
            waiting: None,
            answer: None,
        });
    }

    pub(crate) fn lookup_window(&mut self, ctx: &Context) {
        let Some(mut l) = self.lookup.take() else { return };
        l.collect();
        let sheet = Sheet {
            id: "lookup",
            title: "Open Lookup",
            badge: "Open data",
            about: "Conditions that worked, patents that name a compound, and shifts from the literature.",
            wide: 900.0,
        };
        let mut wish = None;
        let shared = std::cell::RefCell::new(&mut l);
        let open = sheet.show(self, ctx, |_, ui| wish = shared.borrow_mut().body(ui), |_, _| {});
        match wish {
            Some(Wish::Visit(url)) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            Some(Wish::Weigh(p)) => {
                self.weigh(&p);
                return;
            }
            Some(Wish::Overlay(o)) => {
                let fits = self.one.as_ref().is_some_and(|one| one.nucleus == o.nucleus);
                self.message = if fits {
                    format!("{} from {}", o.compound_name, o.source_id)
                } else {
                    format!("The lines of {} show on a {} spectrum", o.compound_name, o.nucleus)
                };
                self.reference = Some(*o);
                self.run_command(Do::Spectra, ctx);
                return;
            }
            None => {}
        }
        if open {
            self.lookup = Some(l);
        }
    }

    /// Put these conditions into the table of amounts.
    pub fn weigh(&mut self, p: &StoichiometryTransferPayload) {
        self.open_amounts();
        let Some(a) = &mut self.amounts else { return };
        let mut missed = Vec::new();
        let items = [&p.catalyst, &p.ligand, &p.base].into_iter().flatten().chain(&p.reagents);
        // Some records say only that there was a base, without saying which.
        for item in items.filter(|i| !matches!(i.name.trim(), "Standard" | "None" | "N/A" | "")) {
            match a.add(&item.name) {
                Ok(()) => {
                    if let (Some(equiv), Some(line)) = (item.equiv, a.lines.last_mut()) {
                        line.row.equivalents = equiv;
                    }
                }
                Err(_) => missed.push(item.name.clone()),
            }
        }
        self.message = if missed.is_empty() {
            format!("Conditions from {}", p.citation_doi_or_patent)
        } else {
            format!("Not known, so to be added by hand: {}", missed.join(", "))
        };
    }
}

fn line(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(Face::Regular.text(text, 11.5, theme::ink2())).wrap());
}

impl Lookup {
    fn body(&mut self, ui: &mut Ui) -> Option<Wish> {
        let before = self.about;
        ui.horizontal(|ui| {
            theme::choice(ui, &mut self.about, About::Reaction, "Conditions");
            theme::choice(ui, &mut self.about, About::Compound, "Is It Known?");
            theme::choice(ui, &mut self.about, About::Shifts, "NMR from Literature");
        });
        if before != self.about {
            self.answer = None;
            self.waiting = None;
        }
        let mut go = false;
        ui.horizontal(|ui| {
            let (text, hint) = match self.about {
                About::Reaction => (&mut self.reaction, "suzuki, amide coupling, or a reaction SMILES"),
                _ => (&mut self.compound, "name, SMILES or InChIKey"),
            };
            let edit = egui::TextEdit::singleline(text).hint_text(hint).desired_width(560.0);
            let r = ui.add(edit.font(Face::Mono.size(12.0)));
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            go |= button(ui, "Search", Look::main()).clicked();
            if self.about == About::Reaction {
                theme::check(ui, &mut self.green, "Greener solvents only");
            }
        });
        if self.about != About::Shifts {
            let locked = self.status.as_ref().is_ok_and(|s| s.zero_egress_enforced);
            ui.horizontal(|ui| {
                ui.label(Face::Regular.text("Look in", 11.5, theme::ink2()));
                for (reach, name) in Reach::ALL {
                    ui.add_enabled_ui(reach == Reach::Here || !locked, |ui| {
                        theme::choice(ui, &mut self.reach, reach, name);
                    });
                }
                let ink = if self.reach == Reach::Open { theme::warning() } else { theme::gray() };
                ui.add(egui::Label::new(Face::Regular.text(self.reach.sends(self.about), 11.5, ink)).wrap());
            });
        }
        match &self.status {
            Ok(s) => {
                let text = format!(
                    "On this computer: {} reactions, {} compounds, {} spectra{}",
                    s.reaction_count,
                    s.compound_count,
                    s.nmr_ref_count,
                    if s.pack_source == "bundled_seed_pack" { ", a small selection" } else { "" }
                );
                ui.label(small(text));
            }
            Err(e) => line(ui, e),
        }
        theme::rule(ui);
        if go {
            self.search(ui.ctx());
        }
        if self.waiting.is_some() {
            ui.spinner();
        }
        match &self.answer {
            Some(Ok(Answer::Reaction(r))) => reactions(ui, r),
            Some(Ok(Answer::Compound(c))) => compound(ui, c),
            Some(Ok(Answer::Shifts(s))) => shifts(ui, s),
            Some(Err(e)) => {
                ui.add(egui::Label::new(Face::Regular.text(e, 12.0, theme::error())).wrap());
                None
            }
            None => None,
        }
    }
}

/// What was asked on the internet, and what went wrong there.
fn audit(ui: &mut Ui, a: Option<&FederatedLookupSummary>) {
    let Some(a) = a else { return };
    if a.live_queried {
        ui.label(small(format!("Asked {}", a.sources_queried.join(", "))));
    }
    for n in &a.notes {
        ui.add(egui::Label::new(small(n)).wrap());
    }
}

fn papers(ui: &mut Ui, all: &[OpenAlexMetaPointer]) -> Option<Wish> {
    let mut wish = None;
    if !all.is_empty() {
        title(ui, "Papers");
    }
    for (i, p) in all.iter().enumerate() {
        ui.push_id(("paper", i), |ui| {
            ui.horizontal(|ui| {
                if button(ui, "Open", Look::link()).on_hover_text(&p.external_url).clicked() {
                    wish = Some(Wish::Visit(p.external_url.clone()));
                }
                let text = format!("{} ({}, {})", p.title, p.journal, p.year);
                ui.add(egui::Label::new(Face::Regular.text(text, 11.5, theme::text())).truncate());
            });
        });
    }
    wish
}

fn reactions(ui: &mut Ui, r: &ReactionLookupResponse) -> Option<Wish> {
    let mut wish = None;
    if r.clusters.is_empty() {
        ui.label(Face::Semibold.text("Nothing like it was found", 12.5, theme::text()));
    }
    for (i, c) in r.clusters.iter().enumerate() {
        ui.push_id(i, |ui| {
            let p = &c.stoichiometry_payload;
            ui.horizontal(|ui| {
                ui.label(Face::Semibold.text(&c.condition_label, 12.5, theme::text()));
                ui.label(small(c.transformation_class.replace('_', " ")));
                if button(ui, "To Amounts", Look::plain())
                    .on_hover_text("Weigh out these conditions")
                    .clicked()
                {
                    wish = Some(Wish::Weigh(Box::new(p.clone())));
                }
            });
            let mut facts = Vec::new();
            if let Some(y) = c.representative_yield_median_pct {
                facts.push(format!("{y:.0}% yield"));
            }
            if c.prophetic_only {
                facts.push("only proposed in a patent, not done".into());
            }
            let items = [&p.catalyst, &p.ligand, &p.base].into_iter().flatten().chain(&p.reagents);
            let items = items.filter(|x| !matches!(x.name.trim(), "Standard" | "None" | "N/A" | ""));
            facts.extend(items.map(|x| match x.equiv {
                Some(e) => format!("{} ({e} equiv.)", x.name),
                None => x.name.clone(),
            }));
            facts.push(p.solvent.clone());
            facts.extend(p.temp_c.map(|t| format!("{t:.0} \u{b0}C")));
            facts.extend(p.time_hours.map(|t| format!("{t} h")));
            facts.push(match c.scale_class {
                ScaleClass::FlaskPrep => "flask".into(),
                ScaleClass::NanomoleHte => "nanomole screening".into(),
                ScaleClass::ProcessScale => "process scale".into(),
                ScaleClass::Unknown => "scale not given".into(),
            });
            facts.retain(|f| !f.trim().is_empty());
            line(ui, facts.join(" \u{b7} "));
            let (word, ink) = match c.green_solvent_rating {
                GreenSolventRating::Recommended => ("Solvent recommended", theme::ok()),
                GreenSolventRating::Problematic => ("Solvent problematic", theme::warning()),
                GreenSolventRating::Hazardous => ("Solvent hazardous", theme::error()),
                GreenSolventRating::HighlyHazardous => ("Solvent highly hazardous", theme::error()),
                GreenSolventRating::Unknown => ("Solvent not rated", theme::gray()),
            };
            ui.horizontal(|ui| {
                ui.label(Face::Regular.text(word, 11.0, ink));
                ui.label(small(format!("{}, {}", p.citation_doi_or_patent, c.license_badges.join(", "))));
            });
            theme::rule(ui);
        });
    }
    wish = papers(ui, &r.secondary_literature_strip).or(wish);
    audit(ui, r.federated_audit.as_ref());
    wish
}

fn compound(ui: &mut Ui, c: &CompoundLookupResponse) -> Option<Wish> {
    let mut wish = None;
    let online = c.federated_compounds.iter().any(|h| h.inchikey.is_some() && h.inchikey == c.query_inchikey);
    let (text, ink) = match c.novelty_status {
        _ if online => ("It is known", theme::text()),
        NoveltyStatus::ExactPriorArtFound => ("It is known", theme::text()),
        NoveltyStatus::ConnectivityLayerMatchOnly => ("Known with other stereochemistry", theme::text()),
        NoveltyStatus::NoLocalPriorArtFound => ("Not found where it was looked for", theme::warning()),
    };
    ui.label(Face::Semibold.text(text, 13.0, ink));
    if text.starts_with("Not") {
        line(ui, "This does not mean that it is new: only a small part of what is known was searched.");
    }
    if let Some(y) = c.earliest_priority_year {
        line(ui, format!("{} patent families, the earliest from {y}", c.patent_family_count));
    }
    for h in &c.surechembl_hits {
        line(ui, format!("{}: {} ({})", h.preferred_name, h.patent_id, h.priority_year));
    }
    if let Some(b) = &c.chembl_summary {
        line(ui, format!("{}: {} activities, {}", b.chembl_id, b.bioactivity_count, b.top_target_summary));
    }
    for h in &c.federated_compounds {
        let formula = h.molecular_formula.as_deref().unwrap_or("");
        line(ui, format!("{} {}: {} {formula}", h.source, h.identifier, h.title));
    }
    ui.horizontal_wrapped(|ui| {
        for l in &c.external_links {
            let text = format!("{} {}", l.id_type.replace('_', " "), l.identifier);
            if button(ui, &text, Look::link()).on_hover_text(&l.url).clicked() {
                wish = Some(Wish::Visit(l.url.clone()));
            }
        }
    });
    wish = papers(ui, &c.federated_literature).or(wish);
    audit(ui, c.federated_audit.as_ref());
    wish
}

fn shifts(ui: &mut Ui, s: &NmrRefLookupResponse) -> Option<Wish> {
    let mut wish = None;
    if s.overlays.is_empty() {
        ui.label(Face::Semibold.text("No spectrum of it was found", 12.5, theme::text()));
    }
    for (i, o) in s.overlays.iter().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                let text =
                    format!("{}  {}  {}, {:.0} MHz", o.compound_name, o.nucleus, o.solvent, o.frequency_mhz);
                ui.label(Face::Semibold.text(text, 12.5, theme::text()));
                let b = button(ui, "Show on Spectrum", Look::plain());
                if b.on_hover_text("Lines at these shifts, over the spectrum").clicked() {
                    wish = Some(Wish::Overlay(Box::new(o.clone())));
                }
            });
            let all = o.peaks.iter().map(|p| {
                let atoms = p.assignment.as_deref().map_or_else(String::new, |a| format!(", {a}"));
                format!("{:.2} ({}{atoms})", p.ppm, p.multiplicity)
            });
            line(ui, all.collect::<Vec<_>>().join("   "));
            ui.label(small(format!("{} {}", o.source_id, o.source_doi)));
            theme::rule(ui);
        });
    }
    wish
}

/// Shifts from the literature as lines over the spectrum, if it is of the same nucleus.
pub(crate) fn lines(app: &BondSmith, p: &Painter, f: &Frame) {
    let Some(o) = &app.reference else { return };
    if app.one.as_ref().is_none_or(|one| one.nucleus != o.nucleus) {
        return;
    }
    let ink = theme::series()[3];
    for k in o.peaks.iter().filter(|k| f.view.span.contains(k.ppm)) {
        let x = f.x(k.ppm);
        let line = [pos2(x, f.rect.top() + 90.0), pos2(x, f.rect.bottom())];
        p.extend(egui::Shape::dashed_line(&line, Stroke::new(1.2, ink), 5.0, 3.0));
        let text = format!("{:.2}", k.ppm);
        p.text(line[0], egui::Align2::CENTER_BOTTOM, text, FontId::proportional(10.5), ink);
    }
}

/// Its name, with a button to take it away.
pub(crate) fn caption(app: &mut BondSmith, ui: &mut Ui, f: &Frame) {
    let Some(o) = &app.reference else { return };
    if app.one.as_ref().is_none_or(|one| one.nucleus != o.nucleus) {
        return;
    }
    let text = format!("\u{d7}  {} in {}, {}", o.compound_name, o.solvent, o.source_id);
    let at = egui::Rect::from_min_size(f.rect.left_top() + egui::vec2(8.0, 92.0), egui::vec2(280.0, 22.0));
    let button = egui::Button::new(Face::Regular.text(text, 11.0, theme::series()[3])).truncate();
    if ui.put(at, button).on_hover_text("Take the lines away").clicked() {
        app.reference = None;
    }
}
