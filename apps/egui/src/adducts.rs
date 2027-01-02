//! Detecting exposure and oxidative damage by LC-MS: the masses of covalent adducts, and a search for them.

use egui::{Context, DragValue, Ui, vec2};
use spectra_io::mzml::Polarity;
use spectra_io::{
    AdductBuildRequest, AdductConfidenceTier, AdductMechanism, AdductPanelKind, AdductScreenConfig,
    AdductScreenReport, CovalentAdductSpec, CustomElectrophile, CustomNucleophile, ElectrophileCategory,
    ElectrophileInput, ElectrophilePreset, EsiChargeState, NucleophileClass, NucleophileInput,
    NucleophilePreset, build_adduct_panel, build_covalent_adduct, builtin_electrophiles,
    builtin_nucleophiles, parse_formula, screen_mzml_for_adducts,
};

use crate::app::BondSmith;
use crate::lcms::scans;
use crate::sheet::Sheet;
use crate::theme::{self, Face, Look, button, small, title};

const PANELS: [(AdductPanelKind, &str); 4] = [
    (AdductPanelKind::DnaAdductome, "DNA"),
    (AdductPanelKind::OxidativeLipidStress, "Lipid peroxidation"),
    (AdductPanelKind::MicroplasticPolymerAdditives, "Plastics and additives"),
    (AdductPanelKind::ProteinCysteineProbes, "Cysteine probes"),
];

const WAYS: [(u8, &str); 6] = [
    (0, "Michael addition"),
    (1, "Epoxide opening"),
    (2, "Imine (loses water)"),
    (3, "Acylation"),
    (4, "SN2 alkylation"),
    (5, "Crosslink"),
];

#[derive(Debug)]
pub struct Adducts {
    sites: Vec<NucleophilePreset>,
    agents: Vec<ElectrophilePreset>,
    /// One after the last is a formula of one's own.
    pub site: usize,
    pub agent: usize,
    pub site_formula: String,
    pub agent_formula: String,
    /// As is usual for the substance, if none is chosen.
    pub way: Option<u8>,
    pub leaving: String,
    pub times: u8,
    pub made: Option<Result<CovalentAdductSpec, String>>,
    /// Look for the one that is made, or for a whole list.
    pub panel: Option<AdductPanelKind>,
    pub ppm: f64,
    pub negative: bool,
    pub report: Option<AdductScreenReport>,
}

impl Adducts {
    /// Calculate what is formed.
    pub fn make(&mut self) {
        self.made = Some(self.build());
        self.report = None;
    }

    fn mechanism(&self) -> Option<AdductMechanism> {
        let leaving = self.leaving.trim().to_owned();
        Some(match self.way? {
            0 => AdductMechanism::MichaelAddition,
            1 => AdductMechanism::EpoxideRingOpening,
            2 => AdductMechanism::SchiffBaseImine,
            3 => AdductMechanism::AcylationEsterification { leaving_group: leaving },
            4 => AdductMechanism::Sn2Alkylation { leaving_group: leaving },
            _ => AdductMechanism::Crosslink { bridging_loss: leaving },
        })
    }

    fn build(&self) -> Result<CovalentAdductSpec, String> {
        let read = |text: &str| parse_formula(text.trim()).map_err(|e| format!("\"{}\": {e}", text.trim()));
        let site = match self.sites.get(self.site) {
            Some(s) => NucleophileInput::Builtin(s.site),
            None => NucleophileInput::Custom(CustomNucleophile {
                name: self.site_formula.trim().to_owned(),
                formula: read(&self.site_formula)?,
                smiles: None,
                class: NucleophileClass::Custom,
                diagnostic_neutral_losses_da: Vec::new(),
                diagnostic_product_ions_mz: Vec::new(),
            }),
        };
        let agent = match self.agents.get(self.agent) {
            Some(a) => ElectrophileInput::Builtin(a.id.clone()),
            None => ElectrophileInput::Custom(CustomElectrophile {
                name: self.agent_formula.trim().to_owned(),
                formula: read(&self.agent_formula)?,
                smiles: None,
                category: ElectrophileCategory::Custom,
                default_mechanism: AdductMechanism::MichaelAddition,
            }),
        };
        let mut request = AdductBuildRequest::new(site, agent).with_stoichiometry(self.times);
        if let Some(m) = self.mechanism() {
            request = request.with_mechanism(m);
        }
        build_covalent_adduct(&request).map_err(|e| e.to_string())
    }

    /// For a spreadsheet.
    #[must_use]
    pub fn table(&self) -> String {
        if let Some(r) = &self.report {
            let mut text = "adduct\tformula\tion\tm/z\tfound\tppm\tmin\tarea\tisotopes\tMS/MS\n".to_owned();
            for h in &r.hits {
                text += &format!(
                    "{}\t{}\t{}\t{:.4}\t{:.4}\t{:.1}\t{:.2}\t{:.4e}\t{:.3}\t{}\n",
                    h.adduct_name,
                    h.adduct_formula_hill,
                    h.charge_label,
                    h.theoretical_mz,
                    h.observed_mz,
                    h.ms1_error_ppm,
                    h.apex_rt_min,
                    h.eic_area,
                    h.isotope_cosine,
                    h.matched_ms2_diagnostics.len()
                );
            }
            return text;
        }
        let Some(Ok(m)) = &self.made else { return String::new() };
        let mut text = format!("{}\t{}\nion\tm/z\n", m.name, m.adduct_formula_hill);
        for c in &m.charge_envelopes {
            text += &format!("{}\t{:.4}\n", c.label, c.exact_mz);
        }
        text
    }
}

impl BondSmith {
    pub fn open_adducts(&mut self) {
        let formula = self.engine.properties.formula.clone();
        let mut a = Adducts {
            sites: builtin_nucleophiles(),
            agents: builtin_electrophiles(),
            site: 0,
            agent: 0,
            site_formula: String::new(),
            agent_formula: formula,
            way: None,
            leaving: String::new(),
            times: 1,
            made: None,
            panel: None,
            ppm: 5.0,
            negative: false,
            report: None,
        };
        a.make();
        self.adducts = Some(a);
    }

    /// Look for them in the run on screen.
    pub fn screen(&mut self) {
        let Some(a) = &self.adducts else { return };
        let wanted = match (a.panel, &a.made) {
            (Some(kind), _) => build_adduct_panel(kind).map_err(|e| e.to_string()),
            (None, Some(Ok(one))) => Ok(vec![one.clone()]),
            (None, Some(Err(e))) => Err(e.clone()),
            (None, None) => return,
        };
        let (wanted, Some(run)) = (wanted, self.run()) else { return };
        let wanted = match wanted {
            Ok(w) => w,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let config = AdductScreenConfig {
            ms1_ppm_tol: a.ppm,
            polarity: if a.negative { Polarity::Negative } else { Polarity::Positive },
            charge_states: if a.negative {
                vec![EsiChargeState::Deprotonated]
            } else {
                let mut all: Vec<_> = (1..=4).map(EsiChargeState::Protonated).collect();
                all.push(EsiChargeState::Sodiated);
                all
            },
            ..AdductScreenConfig::default()
        };
        let session = run.session.clone();
        self.work("Looking for adducts", move |_| {
            let found = scans(&session, f64::NEG_INFINITY, f64::INFINITY)
                .and_then(|run| screen_mzml_for_adducts(&run, &wanted, &config).map_err(|e| e.to_string()));
            Box::new(move |app: &mut Self| match (found, &mut app.adducts) {
                (Ok(r), Some(a)) => a.report = Some(r),
                (Err(e), _) => app.error = Some(e),
                _ => {}
            })
        });
    }

    pub(crate) fn adducts_window(&mut self, ctx: &Context) {
        let Some(mut a) = self.adducts.take() else { return };
        let busy = self.working().is_some();
        let run = self.run().map(|r| r.summary.name.clone());
        let sheet = Sheet {
            id: "adducts",
            title: "Covalent Adducts",
            badge: "LC-MS",
            about: "Find traces of exposure and oxidative damage in an LC-MS run: the masses to expect, and a search for them.",
            wide: 1040.0,
        };
        let (mut look, mut screen, mut copy) = (None, false, false);
        let shared = std::cell::RefCell::new(&mut a);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| (look, screen) = shared.borrow_mut().body(ui, run.as_deref(), busy),
            |_, ui| copy = button(ui, "Copy Table", Look::main()).clicked(),
        );
        if copy {
            ctx.copy_text(a.table());
            self.message = "Copied the table".into();
        }
        // The run is behind the window, which makes room to show the place.
        if open && look.is_none() {
            self.adducts = Some(a);
        }
        if let Some((time, mz, label)) = look {
            self.look_at(time, time);
            self.extract(mz, &label);
        }
        if screen {
            self.screen();
        }
    }
}

impl Adducts {
    /// Gives an ion to look at, and whether to look for adducts in the run.
    fn body(&mut self, ui: &mut Ui, run: Option<&str>, busy: bool) -> (Option<(f64, f64, String)>, bool) {
        let all = ui.available_width();
        let (mut look, mut screen) = (None, false);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            ui.allocate_ui(vec2(360.0, 10.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    if self.choices(ui) {
                        self.make();
                    }
                    self.product(ui);
                });
            });
            ui.vertical(|ui| {
                ui.set_width(all - 380.0);
                (look, screen) = self.search(ui, run, busy);
            });
        });
        (look, screen)
    }

    fn choices(&mut self, ui: &mut Ui) -> bool {
        let before = (self.site, self.agent, self.way, self.times);
        let mut changed = false;
        title(ui, "Substance");
        let own = "Formula of one's own";
        let now = self.agents.get(self.agent).map_or(own, |a| a.name.as_str());
        egui::ComboBox::from_id_salt("agent").width(344.0).truncate().selected_text(now).show_ui(ui, |ui| {
            for (i, a) in self.agents.iter().enumerate() {
                ui.selectable_value(&mut self.agent, i, &a.name).on_hover_text(&a.description);
            }
            ui.selectable_value(&mut self.agent, self.agents.len(), own);
        });
        if self.agent >= self.agents.len() {
            let edit = egui::TextEdit::singleline(&mut self.agent_formula).hint_text("C3H4O");
            changed |= ui.add(edit.font(Face::Mono.size(11.5))).changed();
        }
        title(ui, "Reacts with");
        let now = self.sites.get(self.site).map_or(own, |s| s.name.as_str());
        egui::ComboBox::from_id_salt("site").width(344.0).truncate().selected_text(now).show_ui(ui, |ui| {
            for (i, s) in self.sites.iter().enumerate() {
                ui.selectable_value(&mut self.site, i, &s.name).on_hover_text(&s.description);
            }
            ui.selectable_value(&mut self.site, self.sites.len(), own);
        });
        if self.site >= self.sites.len() {
            let edit =
                egui::TextEdit::singleline(&mut self.site_formula).hint_text("a peptide, as C10H17N3O6S");
            changed |= ui.add(edit.font(Face::Mono.size(11.5))).changed();
        }
        title(ui, "How");
        ui.horizontal(|ui| {
            let now =
                self.way.and_then(|w| WAYS.iter().find(|x| x.0 == w)).map_or("As usual for it", |w| w.1);
            egui::ComboBox::from_id_salt("way").width(150.0).selected_text(now).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.way, None, "As usual for it");
                for (w, name) in WAYS {
                    ui.selectable_value(&mut self.way, Some(w), name);
                }
            });
            ui.add(DragValue::new(&mut self.times).range(1..=6).suffix("\u{d7}"))
                .on_hover_text("How many are added");
            if self.way.is_some_and(|w| w > 2) {
                let edit =
                    egui::TextEdit::singleline(&mut self.leaving).hint_text("loses").desired_width(80.0);
                changed |= ui.add(edit).on_hover_text("What leaves, such as HCl or H2O").changed();
            }
        });
        changed || before != (self.site, self.agent, self.way, self.times)
    }

    fn product(&self, ui: &mut Ui) {
        match &self.made {
            Some(Ok(m)) => {
                title(ui, "Gives");
                ui.add(egui::Label::new(Face::Semibold.text(&m.name, 12.0, theme::text())).wrap());
                ui.label(small(m.mechanism.label()));
                let text = format!("{}   {:+.4} Da", m.adduct_formula_hill, m.delta_mass_da);
                ui.label(Face::MonoBold.text(text, 12.0, theme::text()));
                egui::Grid::new("ions").num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
                    // Small molecules do not take up many protons.
                    let real =
                        |c: &&spectra_io::ChargeStateEnvelope| c.charge.abs() == 1 || c.exact_mz > 150.0;
                    for (i, c) in m.charge_envelopes.iter().filter(real).enumerate() {
                        ui.label(Face::Regular.text(&c.label, 11.5, theme::ink2()));
                        ui.label(Face::Mono.text(format!("{:.4}", c.exact_mz), 11.5, theme::text()));
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                if !m.diagnostic_rules.is_empty() {
                    title(ui, "In its MS/MS");
                    for r in m.diagnostic_rules.iter().take(8) {
                        ui.add(
                            egui::Label::new(Face::Regular.text(&r.label, 11.0, theme::ink2())).truncate(),
                        );
                    }
                }
            }
            Some(Err(e)) => {
                ui.add(egui::Label::new(Face::Regular.text(e, 11.5, theme::error())).wrap());
            }
            None => {}
        }
    }

    fn search(&mut self, ui: &mut Ui, run: Option<&str>, busy: bool) -> (Option<(f64, f64, String)>, bool) {
        let (mut look, mut screen) = (None, false);
        title(ui, "Look for it in a run");
        let Some(run) = run else {
            ui.label(small("Open an LC-MS run (.mzML) first, and show it in Spectra."));
            return (None, false);
        };
        ui.horizontal_wrapped(|ui| {
            theme::choice(ui, &mut self.panel, None, "The one at the left");
            for (kind, name) in PANELS {
                theme::choice(ui, &mut self.panel, Some(kind), name);
            }
        });
        ui.horizontal(|ui| {
            ui.label(Face::Regular.text("Within", 11.5, theme::ink2()));
            ui.add(DragValue::new(&mut self.ppm).range(0.5..=100.0).speed(0.1).suffix(" ppm"));
            theme::check(ui, &mut self.negative, "Negative ions");
            screen = ui.add_enabled_ui(!busy, |ui| button(ui, "Look", Look::main())).inner.clicked();
            if busy {
                ui.spinner();
            }
            ui.label(small(run));
        });
        let Some(r) = &self.report else { return (None, screen) };
        let text = format!("{} of {} looked for were found", distinct(r), r.candidates_screened);
        ui.label(Face::Semibold.text(text, 12.0, theme::text()));
        for (i, h) in r.hits.iter().enumerate() {
            theme::rule(ui);
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let (word, ink) = match h.confidence_tier {
                        AdductConfidenceTier::Tier1Confirmed => ("mass, isotopes, MS/MS", theme::ok()),
                        AdductConfidenceTier::Tier2Putative => ("mass and isotopes", theme::warning()),
                        AdductConfidenceTier::Tier3Ms1Only => ("mass only", theme::gray()),
                    };
                    theme::badge(ui, word, Face::MonoBold.size(10.0), ink, theme::line());
                    if button(ui, "Show", Look::link()).on_hover_text("This ion in the run").clicked() {
                        let label = format!("{}  {:.4}", h.charge_label, h.observed_mz);
                        look = Some((h.apex_rt_min, h.observed_mz, label));
                    }
                    ui.add(
                        egui::Label::new(Face::Semibold.text(&h.adduct_name, 12.0, theme::text())).truncate(),
                    );
                });
                let text = format!(
                    "{}  m/z {:.4} ({:+.1} ppm) at {:.2} min, isotopes {:.3}, {} signs in MS/MS",
                    h.charge_label,
                    h.observed_mz,
                    h.ms1_error_ppm,
                    h.apex_rt_min,
                    h.isotope_cosine,
                    h.matched_ms2_diagnostics.len()
                );
                ui.label(Face::Regular.text(text, 11.5, theme::ink2()));
            });
        }
        (look, screen)
    }
}

fn distinct(r: &AdductScreenReport) -> usize {
    r.hits.iter().map(|h| &h.adduct_id).collect::<std::collections::BTreeSet<_>>().len()
}
