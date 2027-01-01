//! A folder with the spectra of many samples, taken into the study at once.
//!
//! It is read first without changing anything. What goes where can then be seen and changed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bondsmith_engine::v05_dto::{BatchNmrRequestDto, BatchNmrSampleGroupDto, BatchNmrSummaryDto};
use bondsmith_engine::v05_engine::nmr_batch_process_folder_into_engine_impl;
use egui::{Align, Context, Layout, Ui, vec2};

use crate::app::{BondSmith, Mode, Picked};
use crate::scale;
use crate::sheet::Sheet;
use crate::theme::{self, Face, Look, button, small};

/// What the engine takes as "make a compound for it".
const NEW: &str = "__create_new__";

#[derive(Debug)]
pub struct Sample {
    pub found: BatchNmrSampleGroupDto,
    pub on: bool,
    /// Id of the compound it goes to. None makes a new one.
    pub to: Option<String>,
}

#[derive(Debug)]
pub struct Batch {
    pub folder: Option<PathBuf>,
    pub samples: Vec<Sample>,
    pub summary: Option<BatchNmrSummaryDto>,
    /// Automatic phase and baseline, reference to the solvent, known impurities.
    pub steps: [bool; 3],
    read_with: [bool; 3],
}

impl Batch {
    fn request(&self, folder: &Path) -> BatchNmrRequestDto {
        BatchNmrRequestDto {
            root_folder: folder.to_string_lossy().into_owned(),
            auto_phase_and_baseline: Some(self.steps[0]),
            auto_reference_solvent: Some(self.steps[1]),
            screen_fulmer_impurities: Some(self.steps[2]),
            dry_run: true,
            ..BatchNmrRequestDto::default()
        }
    }

    fn count(&self) -> (usize, usize) {
        let on = self.samples.iter().filter(|s| s.on);
        on.fold((0, 0), |(a, b), s| (a + 1, b + s.found.experiments.iter().filter(|e| e.enabled).count()))
    }

    /// For a spreadsheet.
    #[must_use]
    pub fn table(&self) -> String {
        let mut text = "sample\tsolvent\tMHz\texperiments\timpurities\n".to_owned();
        for s in &self.samples {
            let f = &s.found;
            let kinds: Vec<&str> = f.experiments.iter().map(|e| e.kind.as_str()).collect();
            let other: Vec<String> =
                f.impurities.iter().map(|i| format!("{} ({})", i.name, shifts(i))).collect();
            let mhz = f.frequency_mhz.map_or_else(String::new, |v| format!("{v:.1}"));
            text += &format!(
                "{}\t{}\t{mhz}\t{}\t{}\n",
                f.sample_code,
                f.solvent,
                kinds.join(", "),
                other.join("; ")
            );
        }
        text
    }
}

fn shifts(i: &bondsmith_engine::v05_dto::FulmerImpurityHitDto) -> String {
    i.shifts_ppm.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(", ")
}

impl BondSmith {
    pub fn open_batch(&mut self) {
        let steps = [true; 3];
        self.batch =
            Some(Batch { folder: None, samples: Vec::new(), summary: None, steps, read_with: steps });
    }

    /// Look through a folder, without taking anything in.
    pub fn read_batch(&mut self, folder: &Path) {
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
        let Some(b) = &mut self.batch else { return };
        b.folder = Some(folder.clone());
        b.read_with = b.steps;
        (b.samples, b.summary) = (Vec::new(), None);
        let request = b.request(&folder);
        self.work("Reading the samples", move |e| {
            let found = nmr_batch_process_folder_into_engine_impl(&request, e);
            Box::new(move |app: &mut Self| match (found, &mut app.batch) {
                (Ok(mut f), Some(b)) => {
                    let samples = std::mem::take(&mut f.samples);
                    b.samples = samples
                        .into_iter()
                        .map(|s| Sample {
                            on: !s.experiments.is_empty(),
                            to: s.matched_compound_id.clone(),
                            found: s,
                        })
                        .collect();
                    b.summary = Some(f);
                }
                (Err(e), _) => app.error = Some(e),
                (Ok(_), None) => {}
            })
        });
    }

    /// Take in what is chosen.
    pub fn take_batch(&mut self) {
        let Some(b) = self.batch.take() else { return };
        let Some(folder) = b.folder.as_deref() else { return };
        let on = || b.samples.iter().filter(|s| s.on);
        let to: BTreeMap<String, String> =
            on().map(|s| (s.found.id.clone(), s.to.clone().unwrap_or_else(|| NEW.into()))).collect();
        let wanted = on().flat_map(|s| s.found.experiments.iter().filter(|e| e.enabled));
        let request = BatchNmrRequestDto {
            dry_run: false,
            sample_ids: Some(on().map(|s| s.found.id.clone()).collect()),
            experiment_ids: Some(wanted.map(|e| e.id.clone()).collect()),
            compound_assignments: Some(to),
            ..b.request(folder)
        };
        self.keep_look();
        self.work("Taking in the samples", move |e| {
            let result = nmr_batch_process_folder_into_engine_impl(&request, e);
            Box::new(move |app: &mut Self| match result {
                Ok(s) => {
                    app.current = None;
                    app.sketch.fresh();
                    app.refresh();
                    app.mode = Mode::Spectra;
                    app.show_any();
                    app.message =
                        format!("{} spectra of {} samples", s.imported_experiments, s.imported_samples);
                }
                Err(e) => app.error = Some(e),
            })
        });
    }

    pub(crate) fn batch_window(&mut self, ctx: &Context) {
        let Some(mut b) = self.batch.take() else { return };
        let busy = self.working().is_some();
        let about = match &b.folder {
            Some(f) => f.display().to_string(),
            None => "A folder with one folder for each sample".into(),
        };
        let sheet = Sheet { id: "batch", title: "Batch NMR", badge: "1D + 2D", about: &about, wide: 980.0 };
        let (mut pick, mut again, mut take, mut copy) = (false, false, false, false);
        let names: Vec<(String, String)> =
            self.compounds.iter().map(|c| (c.id.clone(), c.label.clone())).collect();
        // The engine takes these out before it puts the chosen ones in.
        let folder = b.folder.clone();
        let before =
            self.files.iter().filter(|f| f.active).flat_map(|f| &f.compounds).flat_map(|c| &c.spectra);
        let before = before
            .filter(|s| s.id.starts_with("batch_"))
            .filter(|s| {
                folder.as_ref().zip(s.source_path.as_ref()).is_some_and(|(f, p)| Path::new(p).starts_with(f))
            })
            .count();
        let shared = std::cell::RefCell::new(&mut b);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| (pick, again) = shared.borrow_mut().body(ui, &names, before, busy),
            |_, ui| {
                let b = shared.borrow();
                let (samples, spectra) = b.count();
                let text = format!("Take In {spectra} Spectra of {samples} Samples");
                let can = !busy && spectra > 0;
                take = ui.add_enabled_ui(can, |ui| button(ui, &text, Look::main())).inner.clicked();
                let any = !b.samples.is_empty();
                copy = ui.add_enabled_ui(any, |ui| button(ui, "Copy Table", Look::plain())).inner.clicked();
            },
        );
        if copy {
            ctx.copy_text(b.table());
            self.message = "Copied the table".into();
        }
        let folder = b.folder.clone();
        if open || take {
            self.batch = Some(b);
        }
        if take {
            self.take_batch();
        } else if let (true, Some(f)) = (again, folder) {
            self.read_batch(&f);
        } else if pick {
            self.ask(ctx, || {
                let dialog = rfd::FileDialog::new().set_title("Folder with the samples");
                dialog.pick_folder().map(Picked::Batch)
            });
        }
    }
}

/// Widths of the columns. What is left goes to the impurities.
const WIDE: [f32; 4] = [170.0, 250.0, 110.0, 180.0];

impl Batch {
    /// Gives whether another folder is asked for, and whether to read this one again.
    fn body(&mut self, ui: &mut Ui, names: &[(String, String)], before: usize, busy: bool) -> (bool, bool) {
        let (mut pick, mut again) = (false, false);
        ui.horizontal(|ui| {
            let look = if self.folder.is_none() { Look::main() } else { Look::plain() };
            pick = ui.add_enabled_ui(!busy, |ui| button(ui, "Choose Folder...", look)).inner.clicked();
            ui.add_space(8.0);
            let words = ["Phase and baseline", "Reference to solvent", "Known impurities"];
            for (on, name) in self.steps.iter_mut().zip(words) {
                theme::check(ui, on, name);
            }
            if self.summary.is_some() && self.steps != self.read_with {
                again = ui.add_enabled_ui(!busy, |ui| button(ui, "Read Again", Look::link())).inner.clicked();
            }
            if busy {
                ui.spinner();
            }
        });
        let Some(all) = &self.summary else {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                let text = if busy { "Reading..." } else { "Nothing is taken in before you have seen it." };
                ui.label(small(text));
            });
            ui.add_space(30.0);
            return (pick, again);
        };
        ui.horizontal(|ui| {
            let text = format!("{} samples, {} spectra", self.samples.len(), all.processed_count);
            ui.label(Face::Semibold.text(text, 12.0, theme::text()));
            let bad: Vec<String> = all
                .items
                .iter()
                .filter_map(|i| Some(format!("{}: {}", i.relative_path, i.error.as_ref()?)))
                .collect();
            if !bad.is_empty() {
                let text = format!("{} could not be read", bad.len());
                ui.label(Face::Medium.text(text, 11.5, theme::warning())).on_hover_text(bad.join("\n"));
            }
            if all.truncated_at_limit {
                ui.label(Face::Medium.text(
                    "The folder holds more than can be read at once.",
                    11.5,
                    theme::warning(),
                ));
            }
        });
        if before > 0 {
            let text = format!(
                "{before} spectra from this folder are in the study already. They are replaced, with the work done on them."
            );
            ui.label(Face::Medium.text(text, 11.5, theme::warning()));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (name, w) in ["Sample", "Spectra", "Solvent", "Goes to", "Impurities"]
                .into_iter()
                .zip(WIDE.into_iter().chain([150.0]))
            {
                column(ui, w, |ui| {
                    ui.label(Face::Semibold.text(name, 10.5, theme::gray()));
                });
            }
        });
        for (i, s) in self.samples.iter_mut().enumerate() {
            theme::rule(ui);
            ui.push_id(i, |ui| s.row(ui, names));
        }
        (pick, again)
    }
}

fn column(ui: &mut Ui, wide: f32, inside: impl FnOnce(&mut Ui)) {
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    ui.allocate_ui_with_layout(vec2(wide, 20.0), layout, |ui| {
        ui.set_width(wide);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        inside(ui);
    });
}

impl Sample {
    fn row(&mut self, ui: &mut Ui, names: &[(String, String)]) {
        let f = &mut self.found;
        ui.horizontal(|ui| {
            column(ui, WIDE[0], |ui| {
                theme::check(ui, &mut self.on, f.sample_code.as_str()).on_hover_text(&f.folder_path);
            });
            ui.add_enabled_ui(self.on, |ui| {
                column(ui, WIDE[1], |ui| {
                    for e in &mut f.experiments {
                        let name = if e.kind.starts_with(|c: char| c.is_ascii_digit()) {
                            scale::nucleus(&e.kind)
                        } else {
                            e.kind.clone()
                        };
                        let about = format!("{}  {}", e.expno, e.pulse_program.as_deref().unwrap_or(""));
                        if theme::toggle(ui, &name, e.enabled).on_hover_text(about).clicked() {
                            e.enabled = !e.enabled;
                        }
                    }
                });
            });
            column(ui, WIDE[2], |ui| {
                let mhz = f.frequency_mhz.map_or_else(String::new, |v| format!(" \u{b7} {v:.0}"));
                ui.label(Face::Regular.text(format!("{}{mhz}", f.solvent), 11.5, theme::ink2()));
            });
            ui.add_enabled_ui(self.on, |ui| {
                column(ui, WIDE[3], |ui| {
                    let now = self.to.as_ref().and_then(|id| names.iter().find(|n| n.0 == *id));
                    let now = now.map_or("A new compound", |n| n.1.as_str());
                    egui::ComboBox::from_id_salt("to")
                        .width(WIDE[3] - 16.0)
                        .truncate()
                        .selected_text(now)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.to, None, "A new compound");
                            for (id, name) in names {
                                ui.selectable_value(&mut self.to, Some(id.clone()), name);
                            }
                        });
                });
            });
            column(ui, ui.available_width().max(100.0), |ui| {
                for i in &f.impurities {
                    let ink = if i.severity == "trace" { theme::gray() } else { theme::warning() };
                    let r = ui.label(Face::Medium.text(&i.name, 11.5, ink));
                    r.on_hover_text(format!("{} ppm", shifts(i)));
                }
            });
        });
    }
}
