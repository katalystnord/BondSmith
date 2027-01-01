//! Supporting Information: all compounds of the study in one PDF or Word file, after a check for
//! what reviewers ask about.

use std::path::{Path, PathBuf};

use bondsmith_engine::EngineCore;
use bondsmith_engine::v05_dto::{AuthorsInputDto, CompileSiPdfRequestDto, ExportSiDocxRequestDto};
use bondsmith_engine::v05_engine::{StudyExportSnapshot, chem_compile_si_pdf_impl, chem_export_si_docx_impl};
use bondsmith_engine::{
    ExportOverleafStyRequestDto, PatchDocxInPlaceRequestDto, PreSubmissionAuditReportDto,
    PreSubmissionAuditRequestDto,
};
use egui::{Align, Context, Layout, Ui, vec2};

use crate::app::{BondSmith, Picked};
use crate::sheet::Sheet;
use crate::theme::{self, Face, Look, button, rule, small, title};

/// Mass errors above this are an objection, in ppm.
const ALLOWED: f64 = 5.0;

const JOURNALS: [(&str, &str, &str); 5] = [
    ("jacs_acs", "JACS / ACS", "US Letter, ACS 14.4 pt"),
    ("org_lett", "Org. Lett.", "US Letter, compact"),
    ("angew_wiley", "Angew. / Wiley", "A4, Wiley-VCH"),
    ("rsc", "RSC", "A4, RSC 12.2 pt"),
    ("nature_chem", "Nature Chem.", "A4, Nature 10.8 pt"),
];

/// What is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Make {
    Pdf,
    Word,
    /// Put the texts into a Word file that exists, as tracked changes in a copy of it.
    Update,
}

#[derive(Debug)]
struct Line {
    id: String,
    name: String,
    formula: String,
    on: bool,
    /// Calculated for [M + H]+.
    mass: Option<f64>,
    /// As typed.
    found: String,
    /// 1H, 13C and 2D.
    has: [bool; 3],
}

impl Line {
    fn measured(&self) -> Option<f64> {
        self.found.trim().replace(',', ".").parse().ok().filter(|m: &f64| m.is_finite() && *m > 0.0)
    }

    fn error(&self) -> Option<f64> {
        let mass = self.mass?;
        self.measured().map(|m| (m - mass) / mass * 1e6)
    }
}

#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub struct Report {
    pub title: String,
    pub authors: String,
    pub journal: &'static str,
    lines: Vec<Line>,
    contents: bool,
    masses: bool,
    insets: bool,
    word: bool,
    data: bool,
    latex: bool,
    pub doi: String,
    audit: Option<PreSubmissionAuditReportDto>,
    /// What came of it, and whether it went well.
    pub result: Option<(bool, String)>,
}

impl BondSmith {
    /// Open the window for Supporting Information.
    pub fn open_report(&mut self) {
        let study = self.study_name();
        let title = study.trim_end_matches(".chemz");
        let spectra = self.files.iter().find(|f| f.active).map(|f| f.compounds.clone()).unwrap_or_default();
        let lines = self.compounds.iter().map(|c| {
            let kinds: Vec<String> = spectra
                .iter()
                .filter(|s| s.id == c.id)
                .flat_map(|s| s.spectra.iter())
                .map(|s| if s.dimension == "2d" { "2D".into() } else { s.nucleus.clone() })
                .collect();
            let has = |n: &str| kinds.iter().any(|k| k == n);
            let found = self.engine.compound_characterization(&c.id).and_then(|r| r.hrms_found_mz);
            Line {
                id: c.id.clone(),
                name: c.label.clone(),
                formula: c.formula.clone(),
                on: true,
                mass: self.engine.compound_mh_calculated(&c.id),
                found: found.map_or_else(String::new, |m| format!("{m:.4}")),
                has: ["1H", "13C", "2D"].map(has),
            }
        });
        self.report = Some(Report {
            title: if title == "Untitled Study" { String::new() } else { title.to_owned() },
            authors: String::new(),
            journal: match self.engine.active_style_id.as_str() {
                s if s.contains("rsc") => "rsc",
                s if s.contains("wiley") => "angew_wiley",
                s if s.contains("nature") => "nature_chem",
                _ => "jacs_acs",
            },
            lines: lines.collect(),
            contents: true,
            masses: true,
            insets: true,
            word: true,
            data: true,
            latex: false,
            doi: String::new(),
            audit: None,
            result: None,
        });
        self.audit();
    }

    fn audit(&mut self) {
        let Some(report) = &mut self.report else { return };
        let request = PreSubmissionAuditRequestDto {
            study_title: Some(report.title.clone()).filter(|t| !t.trim().is_empty()),
            compounds: None,
        };
        report.audit =
            bondsmith_engine::v12_ops::run_pre_submission_audit_impl(&self.engine, Some(&request)).ok();
    }

    /// Keep a measured mass with its compound.
    pub fn measured(&mut self, id: &str, found: Option<f64>) {
        let mut record = self.engine.compound_characterization(id).cloned().unwrap_or_default();
        let mass = self.engine.compound_mh_calculated(id);
        record.hrms_found_mz = found;
        record.hrms_calcd_mz = mass.filter(|_| found.is_some());
        record.hrms_delta_ppm = found.zip(mass).map(|(f, m)| (f - m) / m * 1e6);
        record.hrms_verified = record.hrms_delta_ppm.is_some_and(|d| d.abs() <= ALLOWED);
        self.act(|e| e.set_compound_characterization(Some(id), record));
        self.audit();
    }

    fn ask_report(&self, make: Make) {
        let Some(r) = &self.report else { return };
        let name = if r.title.trim().is_empty() { "Supporting Information" } else { r.title.trim() };
        let name = name.replace(['/', '\\'], "_");
        self.ask(&self.ctx, move || {
            let dialog = rfd::FileDialog::new();
            let path = match make {
                Make::Pdf => {
                    dialog.add_filter("PDF", &["pdf"]).set_file_name(format!("{name}.pdf")).save_file()
                }
                Make::Word => {
                    dialog.add_filter("Word", &["docx"]).set_file_name(format!("{name}.docx")).save_file()
                }
                Make::Update => dialog.add_filter("Word", &["docx"]).pick_file(),
            };
            path.map(|p| Picked::Report(make, p))
        });
    }

    /// Write it to this file, and what goes along beside it.
    pub fn make_report(&mut self, make: Make, path: &Path) {
        let Some(r) = &self.report else { return };
        let ids: Vec<String> = r.lines.iter().filter(|l| l.on).map(|l| l.id.clone()).collect();
        let name = Some(r.title.trim()).filter(|t| !t.is_empty()).unwrap_or("Supporting Information");
        let (name, authors) = (name.to_owned(), AuthorsInputDto::Single(r.authors.clone()));
        let out = path.to_string_lossy().into_owned();
        let journal = Some(r.journal.to_owned());
        let latex = r.latex.then(|| path.with_file_name("compounds.sty"));
        let pdf = CompileSiPdfRequestDto {
            manuscript_title: name.clone(),
            authors: authors.clone(),
            journal_style: journal.clone(),
            compound_ids: Some(ids.clone()),
            compounds: None,
            include_toc: Some(r.contents),
            include_hrms_table: Some(r.masses),
            include_zoom_insets: Some(r.insets),
            include_experimental_docx: Some(r.word),
            include_nmredata_sdf: Some(r.data),
            doi_url: Some(r.doi.trim().to_owned()).filter(|d| !d.is_empty()),
            output_path: Some(out.clone()),
        };
        let masses = r.masses;
        self.work("Writing Supporting Information", move |e| {
            let all = || StudyExportSnapshot::capture(e);
            let result = match make {
                Make::Pdf => chem_compile_si_pdf_impl(&pdf, Some(&all()), Some(&e.v05)).map(|d| {
                    let mut files = vec![d.output_path];
                    files.extend(d.bundled_artifacts);
                    (files, format!("{} pages", d.page_count), d.warnings)
                }),
                Make::Word => {
                    let request = ExportSiDocxRequestDto {
                        manuscript_title: Some(name),
                        authors: Some(authors),
                        journal_style: journal,
                        compound_ids: Some(ids.clone()),
                        include_hrms_table: Some(masses),
                        output_path: Some(out),
                        ..ExportSiDocxRequestDto::default()
                    };
                    chem_export_si_docx_impl(&request, Some(&all()))
                        .map(|d| (vec![d.output_path], format!("{} compounds", d.compound_count), d.warnings))
                }
                Make::Update => {
                    let to = beside(Path::new(&out));
                    let request = PatchDocxInPlaceRequestDto {
                        existing_docx_path: Some(out),
                        existing_docx_base64: None,
                        compound_ids: Some(ids.clone()),
                        manuscript_title: Some(name),
                        journal_style: journal,
                        output_path: Some(to.to_string_lossy().into_owned()),
                    };
                    bondsmith_engine::v12_ops::patch_docx_in_place_impl(e, &request).map(|d| {
                        (vec![d.output_path], format!("{} compounds", d.patched_compounds), d.warnings)
                    })
                }
            };
            let result = result.and_then(|(mut files, size, mut notes)| {
                if make == Make::Pdf
                    && let Some(to) = latex
                {
                    match macros(e, ids, &to) {
                        Ok(()) => files.push(to.to_string_lossy().into_owned()),
                        Err(why) => notes.push(why),
                    }
                }
                Ok((files, size, notes))
            });
            Box::new(move |app: &mut Self| {
                let Some(r) = &mut app.report else { return };
                r.result = Some(match result {
                    Ok((files, size, notes)) => {
                        let mut text = format!("Saved, {size}:\n{}", files.join("\n"));
                        for n in notes {
                            text += &format!("\nNote: {n}");
                        }
                        (true, text)
                    }
                    Err(e) => (false, e),
                });
            })
        });
    }

    pub(crate) fn report_window(&mut self, ctx: &Context) {
        let Some(mut r) = self.report.take() else { return };
        let sheet = Sheet {
            id: "report",
            title: "Supporting Information Compiler",
            badge: "1-Click SI",
            about: "Spectra, mass table and experimental text of all compounds, as PDF and Word.",
            wide: 720.0,
        };
        let busy = self.working().is_some();
        let (mut changed, mut make) = (None, None);
        let doi = (!r.doi.trim().is_empty()).then(|| chem_render::validate_si_doi_url(&r.doi));
        let ready = !busy && r.lines.iter().any(|l| l.on) && !matches!(doi, Some(Err(_)));
        let shared = std::cell::RefCell::new(&mut r);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| changed = shared.borrow_mut().body(ui, doi.as_ref().and_then(|d| d.as_ref().err())),
            |_, ui| {
                ui.add_enabled_ui(ready, |ui| {
                    if button(ui, "Compile SI PDF", Look::main()).clicked() {
                        make = Some(Make::Pdf);
                    }
                    if button(ui, "Export Word File", Look::plain()).clicked() {
                        make = Some(Make::Word);
                    }
                    let r = button(ui, "Update Word File...", Look::plain());
                    let tip = "Puts the texts into a copy of a Word file, as tracked changes";
                    if r.on_hover_text(tip).clicked() {
                        make = Some(Make::Update);
                    }
                });
                if busy {
                    ui.spinner();
                }
            },
        );
        if open {
            self.report = Some(r);
        }
        if let Some((id, found)) = changed {
            self.measured(&id, found);
        }
        if let Some(make) = make {
            self.ask_report(make);
        }
    }
}

/// A new name beside this file.
fn beside(path: &Path) -> PathBuf {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    (1..)
        .map(|n| if n == 1 { format!("{name}-updated.docx") } else { format!("{name}-updated-{n}.docx") })
        .map(|n| path.with_file_name(n))
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.with_extension("updated.docx"))
}

fn macros(e: &EngineCore, ids: Vec<String>, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(format!("{} exists already and was left as it is", to.display()));
    }
    let request = ExportOverleafStyRequestDto { compound_ids: Some(ids), ..Default::default() };
    let made = bondsmith_engine::v12_ops::export_overleaf_compounds_sty_impl(e, &request)?;
    std::fs::write(to, made.sty_text).map_err(|e| format!("{} could not be written: {e}", to.display()))
}

/// Words of the engine's names for its findings.
fn words(kind: &str) -> String {
    let text = kind.replace('_', " ");
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

impl Report {
    #[allow(clippy::too_many_lines)]
    fn body(&mut self, ui: &mut Ui, doi: Option<&chem_render::RenderError>) -> Option<(String, Option<f64>)> {
        let mut changed = None;
        let field = |ui: &mut Ui, name: &str, text: &mut String, hint: &str| {
            let l = ui.label(Face::Semibold.text(name, 11.0, theme::ink2()));
            let edit = egui::TextEdit::singleline(text).hint_text(hint).desired_width(f32::INFINITY);
            ui.add(edit.margin(vec2(8.0, 5.0))).labelled_by(l.id);
        };
        title(ui, "Manuscript Details");
        field(ui, "Manuscript title", &mut self.title, "Supporting Information");
        field(ui, "Authors", &mut self.authors, "With commas between them");
        rule(ui);
        title(ui, "Journal Style");
        ui.horizontal_wrapped(|ui| {
            for (id, name, page) in JOURNALS {
                let look = if self.journal == id { Look::option_on() } else { Look::plain() };
                if button(ui, name, Look { high: 26.0, ..look }).on_hover_text(page).clicked() {
                    self.journal = id;
                }
            }
        });
        rule(ui);
        ui.horizontal(|ui| {
            title(
                ui,
                &format!("Compounds ({} / {})", self.lines.iter().filter(|l| l.on).count(), self.lines.len()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (name, on) in [("None", false), ("All", true)] {
                    if button(ui, name, Look::link()).clicked() {
                        self.lines.iter_mut().for_each(|l| l.on = on);
                    }
                }
            });
        });
        for (i, l) in self.lines.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                theme::check(ui, &mut l.on, format!("S{}   {}", i + 1, l.name));
                ui.label(Face::Mono.text(&l.formula, 10.5, theme::gray()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (text, ink) = match l.error() {
                        Some(e) if e.abs() <= ALLOWED => (format!("{e:+.1} ppm"), theme::ok()),
                        Some(e) if e.abs() > 9999.0 => ("other mass".into(), theme::error()),
                        Some(e) => (format!("{e:+.1} ppm"), theme::error()),
                        None => ("HRMS".into(), theme::gray()),
                    };
                    theme::badge(ui, text, Face::Mono.size(10.5), ink, theme::line());
                    let edit = egui::TextEdit::singleline(&mut l.found).desired_width(76.0);
                    let r = ui.add(edit.font(Face::Mono.size(11.0)).hint_text("Found m/z"));
                    let tip = l.mass.map_or_else(
                        || "Measured mass".into(),
                        |m| format!("Measured mass of [M + H]\u{207a}. Calculated: {m:.4}"),
                    );
                    if r.on_hover_text(tip).changed() {
                        changed = Some((l.id.clone(), l.measured()));
                    }
                    for (name, has) in ["2D", "\u{b9}\u{b3}C", "\u{b9}H"].iter().zip(l.has.iter().rev()) {
                        let ink = if *has { theme::ok() } else { theme::gray() };
                        let text = if *has { format!("{name} \u{2713}") } else { (*name).into() };
                        theme::badge(ui, text, Face::Mono.size(10.5), ink, theme::line());
                    }
                });
            });
        }
        rule(ui);
        if let Some(a) = &self.audit {
            self.findings(ui, a);
            rule(ui);
        }
        title(ui, "Contents and Files");
        ui.columns(2, |ui| {
            theme::check(&mut ui[0], &mut self.contents, "Table of contents");
            theme::check(&mut ui[0], &mut self.masses, "Table of masses");
            theme::check(&mut ui[0], &mut self.insets, "Enlarged parts of the spectra");
            theme::check(&mut ui[1], &mut self.word, "Word file beside the PDF");
            theme::check(&mut ui[1], &mut self.data, "NMReData beside the PDF (.sdf)");
            theme::check(&mut ui[1], &mut self.latex, "LaTeX macros beside the PDF (.sty)");
        });
        field(ui, "DOI of the data (optional)", &mut self.doi, "https://doi.org/10.5281/zenodo...");
        if let Some(e) = doi {
            ui.label(Face::Regular.text(e.to_string(), 11.0, theme::error()));
        }
        if let Some((ok, text)) = &self.result {
            rule(ui);
            let ink = if *ok { theme::ok() } else { theme::error() };
            ui.add(egui::Label::new(Face::Medium.text(text, 11.0, ink)).wrap());
        }
        changed
    }

    fn findings(&self, ui: &mut Ui, a: &PreSubmissionAuditReportDto) {
        let here = |id: &str| self.lines.iter().any(|l| l.on && l.id == id);
        let must: Vec<_> = a.hard_blockers.iter().filter(|b| here(&b.compound_id)).collect();
        let may: Vec<_> = a.physics_advisories.iter().filter(|b| here(&b.compound_id)).collect();
        ui.horizontal(|ui| {
            title(ui, "Reviewer #2 Pre-Submission Audit");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let font = || Face::MonoBold.size(10.5);
                theme::badge(ui, format!("{} advisories", may.len()), font(), theme::gray(), theme::line());
                let ink = if must.is_empty() { theme::ok() } else { theme::error() };
                theme::badge(ui, format!("{} blockers", must.len()), font(), ink, theme::line());
            });
        });
        let say = |ui: &mut Ui, who: &str, kind: &str, text: &str, ink| {
            ui.label(Face::Semibold.text(format!("{who}: {}", words(kind)), 11.0, ink));
            ui.add(egui::Label::new(Face::Regular.text(text, 11.0, theme::ink2())).wrap());
        };
        for b in &must {
            say(ui, &b.compound_label, &b.kind, &b.message, theme::error());
        }
        for b in &may {
            say(ui, &b.compound_label, &b.kind, &b.message, theme::warning());
        }
        for p in a.provenance_records.iter().filter(|p| here(&p.compound_id) && !p.raw_sha256.is_empty()) {
            let sum: String = p.raw_sha256.chars().take(14).collect();
            let what = crate::scale::nucleus(&p.nucleus);
            ui.label(small(format!(
                "{} \u{b7} {what} {:.0} MHz \u{b7} sha256 {sum}...",
                p.compound_label, p.spectrometer_mhz
            )))
            .on_hover_text("Shows that this is the raw data that was measured");
        }
    }
}
