//! Two questions to a UV chromatogram: how much of each enantiomer, and whether a peak is one substance.

use std::path::PathBuf;

use bondsmith_engine::v13_ops::{
    CertifiedChiralEeReportDto, ChiralCertifiedRequest, PdaHomogeneityReport, PdaHomogeneityRequest,
    ms_analyze_chiral_certified_impl, ms_analyze_pda_homogeneity_impl,
};
use egui::Ui;

use crate::app::{BondSmith, Picked};
use crate::lcms::in_engine;
use crate::theme::{self, Face, Look, button, heading, small};

/// How widths are measured, as the engine calls it and as people do.
const RULES: [(&str, &str); 3] = [
    ("usp621_harmonized", "USP <621> / Ph. Eur."),
    ("usp_legacy_tangent", "USP, tangents"),
    ("foley_dorsey_emg", "Foley-Dorsey"),
];
const SPLITS: [(&str, &str); 3] = [
    ("auto", "automatic"),
    ("perpendicular_drop", "straight down"),
    ("exponential_tangent_skim", "along the tail"),
];

#[derive(Debug, Default)]
pub struct Chiral {
    pub racemate: Option<PathBuf>,
    rule: usize,
    split: usize,
}

/// What was found in one run.
#[derive(Debug, Default)]
pub struct Found {
    pub excess: Option<CertifiedChiralEeReportDto>,
    pub purity: Option<PdaHomogeneityReport>,
}

impl BondSmith {
    /// Compare the two highest peaks of the part of the chromatogram that is on screen.
    pub fn excess(&mut self) {
        let Some(run) = self.run() else { return };
        let (x, y, _) = run.trace();
        let on = |t: &f64| *t >= run.time.0 && *t <= run.time.1;
        let (x, y): (Vec<f64>, Vec<f64>) = x.iter().zip(y).filter(|(x, y)| on(x) && y.is_finite()).unzip();
        let c = &self.ms.chiral;
        let request = ChiralCertifiedRequest {
            // Written with all digits, which is valid JSON for finite numbers.
            sample_trace_json: Some(format!("{{\"rt_min\":{x:?},\"intensities\":{y:?}}}")),
            racemate_mzml_path: c.racemate.as_ref().map(|p| p.to_string_lossy().into_owned()),
            convention: Some(RULES[c.rule].0.into()),
            split_mode: Some(SPLITS[c.split].0.into()),
            ..ChiralCertifiedRequest::default()
        };
        let Some(id) = self.current.clone() else { return };
        self.work("Comparing the enantiomers", move |_| {
            let found = ms_analyze_chiral_certified_impl(&request, None);
            Box::new(move |app: &mut Self| match (found, app.ms.runs.get_mut(&id)) {
                (Ok(f), Some(run)) => run.found.excess = Some(f),
                (Err(e), _) => app.error = Some(e),
                _ => {}
            })
        });
    }

    /// Whether the UV spectrum stays the same over the peak: the part averaged, or else what is on screen.
    pub fn purity(&mut self) {
        let Some(run) = self.run() else { return };
        let (from, to) = if run.seen.is_mean() { run.seen.time } else { run.time };
        let session = run.session.clone();
        let Some(id) = self.current.clone() else { return };
        let request =
            PdaHomogeneityRequest { start_min: from, end_min: to, ..PdaHomogeneityRequest::default() };
        self.work("Comparing the UV spectra", move |engine| {
            let v05 = engine.v05_session();
            let found = in_engine(&v05, &session)
                .and_then(|()| ms_analyze_pda_homogeneity_impl(&request, Some(&v05)));
            Box::new(move |app: &mut Self| match (found, app.ms.runs.get_mut(&id)) {
                (Ok(f), Some(run)) => run.found.purity = Some(f),
                (Err(e), _) => app.error = Some(format!("The UV spectra could not be compared. {e}")),
                _ => {}
            })
        });
    }

    /// The part of the panel for it. Gives what is to be done.
    pub(crate) fn chiral_panel(&mut self, ui: &mut Ui, found: &Found) -> Option<fn(&mut Self)> {
        let mut todo: Option<fn(&mut Self)> = None;
        heading(ui, "Enantiomers");
        let text =
            "Takes the two highest peaks on screen: choose a UV chromatogram above and zoom in on them.";
        ui.add(egui::Label::new(small(text)).wrap());
        let c = &mut self.ms.chiral;
        for (name, now, all) in [("Widths", &mut c.rule, &RULES), ("Parted", &mut c.split, &SPLITS)] {
            ui.horizontal(|ui| {
                ui.label(name);
                egui::ComboBox::from_id_salt(name).width(150.0).selected_text(all[*now].1).show_ui(
                    ui,
                    |ui| {
                        for (i, (_, text)) in all.iter().enumerate() {
                            ui.selectable_value(now, i, *text);
                        }
                    },
                );
            });
        }
        let mut ask = false;
        ui.horizontal(|ui| {
            match &c.racemate {
                Some(p) => {
                    let name = p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    ui.add(
                        egui::Label::new(Face::Medium.text(format!("Racemate: {name}"), 11.5, theme::text()))
                            .truncate(),
                    );
                    if button(ui, "\u{d7}", Look::option()).on_hover_text("Without it").clicked() {
                        c.racemate = None;
                    }
                }
                None => {
                    ask = button(ui, "Racemate...", Look::plain())
                        .on_hover_text("A run of it shows where both come")
                        .clicked()
                }
            }
            if button(ui, "Calculate", Look::main()).clicked() {
                todo = Some(Self::excess);
            }
        });
        if ask {
            let ctx = ui.ctx().clone();
            self.ask(&ctx, || {
                let dialog = rfd::FileDialog::new().add_filter("LC-MS run", &["mzML", "mzml"]);
                dialog.set_title("Run of the racemate").pick_file().map(Picked::Racemate)
            });
        }
        if let Some(r) = &found.excess {
            ui.label(Face::MonoBold.text(
                format!("{:.1}% ee     {}", r.ee_pct, r.er_formatted),
                13.0,
                theme::text(),
            ));
            let time = |t: Option<f64>| t.map_or_else(|| "?".into(), |t| format!("{t:.2}"));
            let mut line =
                format!("at {} and {} min", time(r.enantiomer_1_rt_min), time(r.enantiomer_2_rt_min));
            if let Some(rs) = r.resolution_rs {
                line += &format!(", resolution {rs:.2}");
            }
            if let Some(ee) = r.racemate_ee_pct {
                line += &format!(", racemate {ee:.1}% ee");
            }
            ui.add(egui::Label::new(Face::Regular.text(line, 11.5, theme::ink2())).wrap());
            for w in &r.warnings {
                ui.add(egui::Label::new(Face::Regular.text(w, 11.0, theme::warning())).wrap());
            }
        }

        heading(ui, "One substance in the peak?");
        let text =
            "Compares the UV spectra over the part that is averaged, or else on screen. Needs a diode array.";
        ui.add(egui::Label::new(small(text)).wrap());
        if button(ui, "Compare UV Spectra", Look::plain()).clicked() {
            todo = Some(Self::purity);
        }
        if let Some(r) = &found.purity {
            let (text, ink) = if r.is_homogeneous {
                ("No sign of a second substance", theme::ok())
            } else {
                ("The spectrum changes: more than one substance", theme::error())
            };
            ui.add(egui::Label::new(Face::Semibold.text(text, 12.0, ink)).wrap());
            let line = format!(
                "{:.2} to {:.2} min, {} spectra, match {:.1} of 1000, widest angle {:.2}\u{b0}",
                r.start_min, r.end_min, r.evaluated_scans, r.match_factor, r.max_spectral_angle_deg
            );
            ui.add(egui::Label::new(Face::Regular.text(line, 11.5, theme::ink2())).wrap());
            ui.add(
                egui::Label::new(small(
                    "Substances with the same UV spectrum cannot be told apart this way.",
                ))
                .wrap(),
            );
            for w in &r.warnings {
                ui.add(egui::Label::new(Face::Regular.text(w, 11.0, theme::warning())).wrap());
            }
        }
        todo
    }
}
