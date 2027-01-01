//! Several structures compared with what was measured: which fits best, and what speaks against the others.
//!
//! The signals come from the spectra of the compound and can be changed, or pasted from a paper. A mass
//! counts only if it was measured: the calculated one of the drawn structure would prove itself.

use bondsmith_ai::case_referee::EvidenceSupport;
use bondsmith_ai::rdkit_gates::{
    CandidateProposal, CaseObservedEvidence, CaseVerificationLoopReport, CaseVerificationRequest,
    DEFAULT_H1_INTEGRAL_TOL, DEFAULT_TARGET_SCORE, GateStatus, VerifiedCandidateScore,
    run_case_verification_request,
};
use bondsmith_engine::backend::CompoundSpectrumKind;
use egui::{Context, Ui, vec2};

use crate::app::BondSmith;
use crate::scale;
use crate::sheet::Sheet;
use crate::theme::{self, Face, Look, button, small, title};

/// The most that are compared at once.
const MOST: usize = 24;

#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub name: String,
    pub smiles: String,
}

/// What was measured, as text that can be changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub proton: String,
    pub carbon: String,
    /// Pairs of hydrogen and carbon. A minus sign after one marks a CH2 in an edited HSQC.
    pub hsqc: String,
    pub hmbc: String,
    pub noesy: String,
    pub formula: String,
    /// `[M + H]+`
    pub mass: String,
    /// Hydrogens in the integrals, if they were counted.
    pub hydrogens: Option<f64>,
    pub solvent: Option<String>,
}

#[derive(Debug, Default)]
pub struct Case {
    pub candidates: Vec<Candidate>,
    pub seen: Seen,
    pub shape: bool,
    pub report: Option<CaseVerificationLoopReport>,
    unfold: Option<usize>,
}

/// Numbers out of any text, such as a list from a paper.
#[must_use]
pub fn numbers(text: &str) -> Vec<f64> {
    let words = text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '\u{2212}'));
    words.filter_map(|w| w.trim_end_matches('.').replace('\u{2212}', "-").parse().ok()).collect()
}

/// Pairs such as `7.25 / 128.3`, one in each line or parted by `;`. True if it ends with a minus sign.
#[must_use]
pub fn pairs(text: &str) -> Vec<(f64, f64, bool)> {
    let parts = text.split(['\n', ';']);
    parts
        .filter_map(|p| match numbers(p)[..] {
            [a, b, ..] => Some((a, b, p.trim_end().ends_with(['-', '\u{2212}']))),
            _ => None,
        })
        .collect()
}

impl Case {
    fn request(&self) -> Result<CaseVerificationRequest, String> {
        let s = &self.seen;
        let candidates: Vec<CandidateProposal> = self
            .candidates
            .iter()
            .filter(|c| !c.smiles.trim().is_empty())
            .enumerate()
            .map(|(i, c)| CandidateProposal {
                id: format!("c{}", i + 1),
                label: if c.name.trim().is_empty() {
                    format!("Candidate {}", i + 1)
                } else {
                    c.name.trim().into()
                },
                smiles: c.smiles.trim().to_owned(),
                noe_distances_3d: Vec::new(),
            })
            .collect();
        if candidates.is_empty() {
            return Err("Give at least one structure.".into());
        }
        let mass = match s.mass.trim() {
            "" => None,
            m => Some(m.replace(',', ".").parse::<f64>().map_err(|_| format!("\"{m}\" is not a mass"))?),
        };
        let formula = s.formula.trim();
        Ok(CaseVerificationRequest {
            candidates,
            target_formula: (!formula.is_empty()).then(|| formula.to_owned()),
            target_exact_mass_da: None,
            hrms_ppm_tol: 5.0,
            // Nothing proposes better structures between rounds, so more than one would change nothing.
            max_rounds: 1,
            target_score: DEFAULT_TARGET_SCORE,
            min_confidence_margin: 0.0,
            use_forward_nmr_3d: self.shape,
            sidecar_url: None,
            expected_net_charge: 0,
            allow_radicals: false,
            allow_multi_component: false,
            require_defined_stereo: false,
            h1_integral_tolerance: DEFAULT_H1_INTEGRAL_TOL,
            observed: CaseObservedEvidence {
                observed_1h_ppm: numbers(&s.proton),
                observed_13c_ppm: numbers(&s.carbon),
                observed_hsqc: pairs(&s.hsqc),
                observed_hmbc: pairs(&s.hmbc).into_iter().map(|p| (p.0, p.1)).collect(),
                observed_noesy: pairs(&s.noesy).into_iter().map(|p| (p.0, p.1, "medium".into())).collect(),
                observed_hrms_mh: mass,
                observed_1h_integral_total: s.hydrogens,
                solvent: s.solvent.clone(),
                ..CaseObservedEvidence::default()
            },
        })
    }
}

impl BondSmith {
    /// Open the window, with the structures of the same formula and all signals of the compound.
    pub fn open_case(&mut self) {
        let mine = self.compounds.iter().find(|c| c.active).cloned();
        let formula = mine.as_ref().map(|c| c.formula.clone()).unwrap_or_default();
        let mut candidates: Vec<Candidate> = self
            .compounds
            .iter()
            .filter(|c| c.active || (c.formula == formula && !formula.is_empty()))
            .filter_map(|c| Some(Candidate { name: c.label.clone(), smiles: c.smiles.clone()? }))
            .filter(|c| !c.smiles.is_empty())
            .take(MOST)
            .collect();
        candidates.resize(candidates.len().max(2), Candidate::default());
        let mut seen = self.seen();
        seen.formula = formula;
        self.case = Some(Case { candidates, seen, ..Case::default() });
    }

    /// The signals in all spectra of the compound. Of several spectra of one kind, that on screen counts, or
    /// else the one with the most signals.
    fn seen(&mut self) -> Seen {
        let mut seen = Seen::default();
        let list = |all: &[f64], digits: usize| {
            all.iter().map(|v| format!("{v:.digits$}")).collect::<Vec<_>>().join(", ")
        };
        let mut lines: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
        let sort = |nucleus: &str| match nucleus.trim_matches(['<', '>']) {
            "1H" => Some(0),
            "13C" => Some(1),
            _ => None,
        };
        // Only some of the carbons are in a DEPT, and what is missing there would count as missing.
        let part = |p: Option<&str>| {
            let p = p.unwrap_or("").to_ascii_lowercase();
            p.contains("dept") || p.contains("apt")
        };
        let active = self.current.as_deref().filter(|_| !self.two && !self.lcms);
        let about = active.and_then(|id| self.spectra.iter().find(|s| s.id == *id));
        let now = self.one.as_ref().filter(|_| active.is_some()).and_then(|o| sort(&o.nucleus));
        if let Some(k) = now.filter(|_| !part(about.and_then(|a| a.pulprog.as_deref()))) {
            lines[k] = self.multiplets.iter().map(|m| m.ppm_center).collect();
            if k == 0 {
                let sum: f64 = self.multiplets.iter().filter_map(|m| m.n_h).sum();
                seen.hydrogens = (sum > 0.0).then_some(sum);
            }
        }
        let on_screen = [!lines[0].is_empty(), !lines[1].is_empty()];
        for r in &self.engine.extra_spectra {
            let Some(k) = sort(&r.nucleus).filter(|_| r.kind == CompoundSpectrumKind::Nmr1D) else {
                continue;
            };
            if on_screen[k] || Some(r.id.as_str()) == active || part(r.pulprog.as_deref()) {
                continue;
            }
            if r.multiplets.len() > lines[k].len() {
                lines[k] = r.multiplets.iter().map(|m| m.ppm_center).collect();
                if k == 0 {
                    let sum: f64 = r.multiplets.iter().filter_map(|m| m.n_h).sum();
                    seen.hydrogens = (sum > 0.0).then_some(sum);
                }
            }
        }
        seen.proton = list(&lines[0], 2);
        seen.carbon = list(&lines[1], 1);
        for s in self.sessions2() {
            let kind = s.experiment_type.to_ascii_uppercase();
            let to = match () {
                () if kind.contains("HMBC") => &mut seen.hmbc,
                () if kind.contains("HSQC") || kind.contains("HMQC") => &mut seen.hsqc,
                () if kind.contains("NOESY") || kind.contains("ROESY") => &mut seen.noesy,
                () => continue,
            };
            let edited = kind.contains("HSQC");
            let text = s.cross_peaks.iter().map(|p| {
                let minus = if edited && p.is_negative { " -" } else { "" };
                format!("{:.2} / {:.1}{minus}", p.f2_ppm, p.f1_ppm)
            });
            *to = text.collect::<Vec<_>>().join("\n");
        }
        seen.solvent = self.spectra.iter().find_map(|s| s.solvent.clone());
        let id = self.engine.active_compound_id();
        let mass = self.engine.compound_characterization(id).and_then(|c| c.hrms_found_mz);
        seen.mass = mass.map_or_else(String::new, |m| format!("{m:.4}"));
        seen
    }

    pub fn compare(&mut self) {
        let Some(c) = &mut self.case else { return };
        c.report = None;
        c.unfold = None;
        match c.request() {
            Err(e) => self.error = Some(e),
            Ok(request) => self.work("Comparing the structures", move |_| {
                let result = run_case_verification_request(&request, |_, _, _| Vec::new());
                Box::new(move |app: &mut Self| match (result, &mut app.case) {
                    (Ok(r), Some(c)) => c.report = Some(r),
                    (Err(e), _) => app.error = Some(format!("The structures could not be compared: {e}")),
                    (Ok(_), None) => {}
                })
            }),
        }
    }

    pub(crate) fn case_window(&mut self, ctx: &Context) {
        let Some(mut c) = self.case.take() else { return };
        let busy = self.working().is_some();
        let sheet = Sheet {
            id: "case",
            title: "Compare Structures",
            badge: "CASE",
            about: "Which structure fits what was measured, and what speaks against the others.",
            wide: 1040.0,
        };
        let (mut run, mut copy, mut draw) = (false, false, None);
        let shared = std::cell::RefCell::new(&mut c);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| draw = shared.borrow_mut().body(ui),
            |_, ui| {
                run = ui.add_enabled_ui(!busy, |ui| button(ui, "Compare", Look::main())).inner.clicked();
                let any = shared.borrow().report.is_some();
                copy = ui.add_enabled_ui(any, |ui| button(ui, "Copy Report", Look::plain())).inner.clicked();
                if busy {
                    ui.spinner();
                }
            },
        );
        if let (true, Some(r)) = (copy, &c.report) {
            ctx.copy_text(r.markdown_summary.clone());
            self.message = "Copied the report".into();
        }
        if let Some((name, smiles)) = draw.filter(|_| !busy) {
            // Beside the others, so that nothing drawn is lost.
            self.new_compound();
            self.sketch.typed = smiles;
            self.draw_typed();
            let id = self.engine.active_compound_id().to_owned();
            self.act(|e| e.rename_compound(&id, &name).map(|_| ()));
            self.refresh();
            self.go(crate::app::Mode::Draw);
        } else if open {
            self.case = Some(c);
        }
        if run {
            self.compare();
        }
    }
}

fn field(ui: &mut Ui, name: &str, hint: &str, text: &mut String, rows: usize) -> bool {
    let l = ui.label(Face::Medium.text(name, 11.0, theme::ink2()));
    let edit = if rows > 1 { egui::TextEdit::multiline(text) } else { egui::TextEdit::singleline(text) };
    let edit = edit.hint_text(hint).desired_rows(rows).desired_width(f32::INFINITY);
    ui.add(edit.font(Face::Mono.size(11.0))).labelled_by(l.id).changed()
}

impl Case {
    /// Gives the structure that is to be drawn.
    fn body(&mut self, ui: &mut Ui) -> Option<(String, String)> {
        let all = ui.available_width();
        let mut draw = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            ui.allocate_ui(vec2(380.0, 10.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(380.0);
                    ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                    if self.inputs(ui) {
                        // An outcome of other data must not stay beside these.
                        self.report = None;
                    }
                });
            });
            ui.vertical(|ui| {
                ui.set_width(all - 398.0);
                draw = self.outcome(ui);
            });
        });
        draw
    }

    fn inputs(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        title(ui, "Structures");
        let mut gone = None;
        for (i, c) in self.candidates.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let name = egui::TextEdit::singleline(&mut c.name).hint_text("Name").desired_width(96.0);
                changed |= ui.add(name.font(Face::Medium.size(11.5))).changed();
                let smiles =
                    egui::TextEdit::singleline(&mut c.smiles).hint_text("SMILES").desired_width(226.0);
                let r = ui.add(smiles.font(Face::Mono.size(11.0)));
                r.widget_info(|| {
                    egui::WidgetInfo::text_edit(true, "", c.smiles.clone(), format!("SMILES {}", i + 1))
                });
                changed |= r.changed();
                if button(ui, "\u{d7}", Look::option()).on_hover_text("Leave it out").clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            self.candidates.remove(i);
            changed = true;
        }
        if self.candidates.len() < MOST && button(ui, "Add a Structure", Look::link()).clicked() {
            self.candidates.push(Candidate::default());
        }
        ui.add_space(4.0);
        title(ui, "Measured");
        let s = &mut self.seen;
        let (h, c) = (scale::nucleus("1H"), scale::nucleus("13C"));
        if field(ui, &format!("{h} (ppm)"), "7.37, 6.78, 3.78", &mut s.proton, 2) {
            // The integrals belonged to the signals as they were.
            s.hydrogens = None;
            changed = true;
        }
        changed |= field(ui, &format!("{c} (ppm)"), "158.7, 132.2, 115.7", &mut s.carbon, 2);
        changed |= field(ui, "HSQC", "7.37 / 132.2    with - after it for a CH2", &mut s.hsqc, 2);
        changed |= field(ui, "HMBC", "3.78 / 158.7", &mut s.hmbc, 2);
        changed |= field(ui, "NOESY or ROESY", "3.78 / 6.78", &mut s.noesy, 1);
        changed |= field(ui, "Formula", "C7H7BrO", &mut s.formula, 1);
        changed |= field(ui, "[M + H]\u{207a} as measured", "only if it was measured", &mut s.mass, 1);
        let text = "Shifts also from the shape in 3D (slower)";
        changed | theme::check(ui, &mut self.shape, text).changed()
    }

    fn outcome(&mut self, ui: &mut Ui) -> Option<(String, String)> {
        let Some(r) = &self.report else {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(Face::Semibold.text("Nothing compared yet", 13.0, theme::text()));
                ui.label(small(
                    "Shifts are estimated for each structure and compared with the measured ones.",
                ));
                ui.label(small("25 checks of valence, formula, strain and stereochemistry come first."));
            });
            return None;
        };
        let mut draw = None;
        let scores: Vec<Option<f64>> = r.ranked_candidates.iter().map(|c| c.combined_score).collect();
        if let [Some(a), Some(b), ..] = scores[..] {
            let close = a - b < 0.05;
            let text = if close {
                "The first two are too close to tell apart. More data is needed, such as an HMBC."
            } else {
                "The order comes from estimated shifts: a reason to look closer, not a proof."
            };
            ui.add(
                egui::Label::new(Face::Medium.text(
                    text,
                    11.5,
                    if close { theme::warning() } else { theme::gray() },
                ))
                .wrap(),
            );
        }
        for (i, c) in r.ranked_candidates.iter().enumerate() {
            theme::rule(ui);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(Face::MonoBold.text(format!("{}", c.rank), 13.0, theme::gray()));
                    ui.label(Face::Semibold.text(&c.label, 13.0, theme::text()));
                    let g = &c.gate_report;
                    let (text, ink) = if g.failed_count == 0 {
                        (format!("{} checks passed", g.passed_count), theme::ok())
                    } else {
                        (format!("{} checks failed", g.failed_count), theme::error())
                    };
                    theme::badge(ui, text, Face::MonoBold.size(10.0), ink, theme::line());
                    if let Some(v) = c.combined_score {
                        ui.label(Face::MonoBold.text(format!("{:.0}% fit", v * 100.0), 12.0, theme::text()));
                    }
                    if button(ui, "Draw", Look::link()).on_hover_text("As a new compound").clicked() {
                        draw = Some((c.label.clone(), c.smiles.clone()));
                    }
                    let on = self.unfold == Some(i);
                    if theme::toggle(ui, "Reasons", on).clicked() {
                        self.unfold = (!on).then_some(i);
                    }
                });
                ui.add(egui::Label::new(Face::Mono.text(&c.smiles, 10.5, theme::gray())).truncate());
                ui.label(Face::Regular.text(parts(c), 11.5, theme::ink2()));
                for o in c.gate_report.outcomes.iter().filter(|o| o.status == GateStatus::Fail) {
                    let text = format!("{}: {}", o.name, o.message);
                    ui.add(egui::Label::new(Face::Regular.text(text, 11.0, theme::error())).wrap());
                }
                if self.unfold == Some(i) {
                    for e in &c.citations {
                        let (sign, ink) = match e.support {
                            EvidenceSupport::Supporting => ("+", theme::ok()),
                            EvidenceSupport::Neutral => ("\u{b7}", theme::gray()),
                            EvidenceSupport::Contradicting => ("\u{2212}", theme::error()),
                        };
                        ui.horizontal(|ui| {
                            ui.label(Face::MonoBold.text(sign, 12.0, ink));
                            ui.add(
                                egui::Label::new(Face::Regular.text(&e.detail, 11.0, theme::ink2())).wrap(),
                            );
                        });
                    }
                }
            });
        }
        draw
    }
}

/// The fit with each kind of data.
fn parts(c: &VerifiedCandidateScore) -> String {
    let mut all = Vec::new();
    for (name, s) in [(scale::nucleus("1H"), &c.proton_1d), (scale::nucleus("13C"), &c.carbon_13c)] {
        if let Some(s) = s {
            let n = (s.matched_count, s.observed_count);
            all.push(format!("{name}: {} of {} signals, off by {:.2} ppm on average", n.0, n.1, s.mae_ppm));
        }
    }
    if let Some(s) = &c.hsqc {
        all.push(format!("HSQC: {} of {}", s.satisfied_count, s.total_peaks));
    }
    if let Some(s) = &c.hmbc {
        all.push(format!("HMBC: {} of {}", s.satisfied_2_3_bond, s.total_peaks));
    }
    if let Some(s) = &c.noesy {
        all.push(format!("NOESY: {} of {}", s.satisfied_lt_4_5a, s.total_peaks));
    }
    if let Some(e) = c.hrms.as_ref().and_then(|h| h.error_ppm) {
        all.push(format!("mass off by {e:.1} ppm"));
    }
    if all.is_empty() { "No data to compare with".into() } else { all.join("   ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_are_read_from_lists_as_people_write_them() {
        assert_eq!(numbers("158.7, 132.2; 55.4."), [158.7, 132.2, 55.4]);
        assert_eq!(numbers("\u{2212}0.02 and 7.26 ppm"), [-0.02, 7.26]);
        assert_eq!(
            pairs("7.37 / 132.2\n2.41/35.1 -; 3.78 55.4"),
            [(7.37, 132.2, false), (2.41, 35.1, true), (3.78, 55.4, false)]
        );
    }
}
