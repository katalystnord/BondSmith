//! What to weigh for a reaction: read from the scheme that is drawn, and calculated while typing.

use bondsmith_ai::lookup_reagent;
use chem_model::stoich::{
    BenchRowInput, BenchStoichTable, StoichRole, StoichRowInput, compute_bench_stoichiometry,
    extract_reaction_components, parse_salt_formula,
};
use egui::{Context, DragValue, Ui};

use crate::app::BondSmith;
use crate::sheet::Sheet;
use crate::theme::{self, Face, Look, button, small};

/// How much of a substance is in what is in the bottle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Neat,
    Liquid,
    Molar,
    Percent,
}

impl Form {
    const ALL: [(Self, &str); 4] = [
        (Self::Neat, "weighed"),
        (Self::Liquid, "g/mL"),
        (Self::Molar, "mol/L"),
        (Self::Percent, "weight %"),
    ];
}

#[derive(Debug, Clone)]
pub struct Line {
    pub row: StoichRowInput,
    pub form: Form,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub struct Amounts {
    pub lines: Vec<Line>,
    /// Of the limiting substance, in mmol.
    pub scale: f64,
    /// Product in hand, in mg. Zero if not weighed yet.
    pub isolated: f64,
    /// Limiting substance in the solvent, in mol/L. Zero if it does not matter.
    pub strength: f64,
    typed: String,
    /// What was in the drawing when this was read from it.
    drawn: Vec<StoichRowInput>,
}

impl Amounts {
    fn of(drawn: Vec<StoichRowInput>) -> Self {
        let lines = drawn.iter().cloned().map(|row| Line { row, form: Form::Neat, value: 1.0 }).collect();
        Self { lines, scale: 1.0, isolated: 0.0, strength: 0.0, typed: String::new(), drawn }
    }

    #[must_use]
    pub fn table(&self) -> BenchStoichTable {
        let rows: Vec<BenchRowInput> = self
            .lines
            .iter()
            .map(|l| {
                let mut r = BenchRowInput::from(l.row.clone());
                let v = Some(l.value).filter(|v| *v > 0.0);
                match l.form {
                    Form::Neat => {}
                    Form::Liquid => r.density_g_per_ml = v,
                    Form::Molar => r.molarity_mol_per_l = v,
                    Form::Percent => r.wt_percent = v,
                }
                r
            })
            .collect();
        let given = |v: f64| (v > 0.0).then_some(v);
        compute_bench_stoichiometry(&rows, self.scale, given(self.isolated), given(self.strength))
    }

    /// Add what was typed: a known reagent, or a formula.
    ///
    /// # Errors
    /// If it is neither.
    pub fn add(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim();
        let found = lookup_reagent(text);
        let same = |name: &str| name.eq_ignore_ascii_case(text);
        let exact = found.iter().find(|r| same(r.canonical_name) || r.aliases.iter().any(|a| same(a)));
        let (name, formula, mw) = match (exact, parse_salt_formula(text)) {
            (Some(r), _) => (r.canonical_name.to_owned(), r.formula.to_owned(), r.mw),
            (None, Ok(s)) => (text.to_owned(), text.to_owned(), s.average_mw),
            (None, Err(_)) => {
                let r = found
                    .first()
                    .ok_or_else(|| format!("\"{text}\" is not a known reagent, and not a formula."))?;
                (r.canonical_name.to_owned(), r.formula.to_owned(), r.mw)
            }
        };
        let row = StoichRowInput {
            component_id: format!("added_{}", self.lines.len() + 1),
            name,
            role: StoichRole::Reagent,
            formula,
            mw,
            equivalents: 1.0,
            density_g_ml: None,
            molarity_m: None,
            purity_pct: 100.0,
            is_limiting: self.lines.is_empty(),
        };
        // Products stay last.
        let at =
            self.lines.iter().position(|l| l.row.role == StoichRole::Product).unwrap_or(self.lines.len());
        self.lines.insert(at, Line { row, form: Form::Neat, value: 1.0 });
        Ok(())
    }
}

/// Milligrams, or grams from ten thousand on.
fn mass(mg: f64) -> String {
    match mg {
        v if v <= 0.0 => String::new(),
        v if v >= 10_000.0 => format!("{:.2} g", v / 1000.0),
        v if v >= 100.0 => format!("{v:.1} mg"),
        v => format!("{v:.2} mg"),
    }
}

fn volume(ul: Option<f64>) -> String {
    match ul {
        Some(v) if v >= 1000.0 => format!("{:.2} mL", v / 1000.0),
        Some(v) if v > 0.0 => format!("{v:.1} \u{b5}L"),
        _ => String::new(),
    }
}

impl BondSmith {
    pub fn open_amounts(&mut self) {
        let drawn = extract_reaction_components(&self.engine.scene);
        let id = (self.engine.active_file_id(), self.engine.active_compound_id().to_owned());
        // What was typed for this drawing is still there.
        let old = self.weighed.get(&id).filter(|a| a.drawn == drawn).cloned();
        self.amounts = Some(old.unwrap_or_else(|| Amounts::of(drawn)));
    }

    pub(crate) fn amounts_window(&mut self, ctx: &Context) {
        let Some(mut a) = self.amounts.take() else { return };
        let sheet = Sheet {
            id: "amounts",
            title: "Amounts",
            badge: "mmol \u{b7} mg \u{b7} \u{b5}L",
            about: "From the scheme that is drawn: reactants before the arrow, products after it.",
            wide: 1060.0,
        };
        let (mut text, mut error) = (None, None);
        let shared = std::cell::RefCell::new(&mut a);
        let open = sheet.show(
            self,
            ctx,
            |_, ui| error = shared.borrow_mut().body(ui),
            |_, ui| {
                let t = shared.borrow().table().table;
                if button(ui, "Copy for Spreadsheet", Look::main()).clicked() {
                    text = Some(t.tsv);
                } else if button(ui, "Copy Markdown", Look::plain()).clicked() {
                    text = Some(t.markdown);
                } else if button(ui, "Copy CSV", Look::plain()).clicked() {
                    text = Some(t.csv);
                }
            },
        );
        if let Some(t) = text {
            ctx.copy_text(t);
            self.message = "Copied the table".into();
        }
        if error.is_some() {
            self.error = error;
        }
        let id = (self.engine.active_file_id(), self.engine.active_compound_id().to_owned());
        self.weighed.insert(id, a.clone());
        if open {
            self.amounts = Some(a);
        }
    }
}

impl Amounts {
    fn body(&mut self, ui: &mut Ui) -> Option<String> {
        let mut error = None;
        let out = self.table();
        ui.horizontal(|ui| {
            let limit =
                out.table.rows.iter().find(|r| r.is_limiting).map(|r| (r.mw, r.purity_pct, r.mass_mg));
            number(ui, "Scale", &mut self.scale, " mmol");
            if let Some((mw, pure, now)) = limit.filter(|l| l.0 > 0.0) {
                let mut mg = now;
                if number(ui, "or", &mut mg, " mg of the limiting one") {
                    self.scale = mg * pure / 100.0 / mw;
                }
            }
            ui.add_space(12.0);
            number(ui, "Concentration", &mut self.strength, " mol/L");
            if let Some(ml) = out.solvent_volume_ml {
                ui.label(Face::MonoBold.text(format!("{ml:.2} mL solvent"), 11.5, theme::text()));
            }
            ui.add_space(12.0);
            number(ui, "Isolated", &mut self.isolated, " mg");
            if let Some(y) = out.table.rows.iter().find_map(|r| r.yield_pct) {
                let ink = if y > 100.0 { theme::warning() } else { theme::ok() };
                let r = ui.label(Face::MonoBold.text(format!("{y:.1}% yield"), 12.0, ink));
                if y > 100.0 {
                    r.on_hover_text("More than can form: solvent or salts may be left in it");
                }
            }
        });
        ui.add_space(6.0);
        let mut gone = None;
        egui::ScrollArea::horizontal().id_salt("amounts").show(ui, |ui| {
            let heads = [
                "Limits",
                "Role",
                "Name",
                "Formula",
                "g/mol",
                "Equiv.",
                "In the bottle",
                "",
                "Pure %",
                "mmol",
                "Mass",
                "Volume",
                "",
            ];
            egui::Grid::new("amounts").num_columns(heads.len()).striped(true).spacing([8.0, 8.0]).show(
                ui,
                |ui| {
                    for h in heads {
                        ui.label(Face::Semibold.text(h, 10.5, theme::gray()));
                    }
                    ui.end_row();
                    let mut limit = None;
                    for (i, l) in self.lines.iter_mut().enumerate() {
                        let r = &out.table.rows[i];
                        let product = l.row.role == StoichRole::Product;
                        if ui.add_enabled(!product, egui::RadioButton::new(r.is_limiting, "")).clicked() {
                            limit = Some(i);
                        }
                        egui::ComboBox::from_id_salt(("role", i))
                            .width(78.0)
                            .selected_text(l.row.role.as_str())
                            .show_ui(ui, |ui| {
                                for role in [StoichRole::Reactant, StoichRole::Reagent, StoichRole::Product] {
                                    ui.selectable_value(&mut l.row.role, role, role.as_str());
                                }
                            });
                        ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(&mut l.row.name));
                        let formula = egui::TextEdit::singleline(&mut l.row.formula);
                        if ui.add_sized([130.0, 20.0], formula.font(Face::Mono.size(11.0))).changed()
                            && let Ok(s) = parse_salt_formula(&l.row.formula)
                        {
                            l.row.mw = s.average_mw;
                        }
                        ui.add(DragValue::new(&mut l.row.mw).speed(0.1).range(0.0..=1e6).fixed_decimals(2));
                        ui.add(
                            DragValue::new(&mut l.row.equivalents)
                                .speed(0.01)
                                .range(0.0..=1e4)
                                .max_decimals(4),
                        );
                        let now = Form::ALL.iter().find(|f| f.0 == l.form).map_or("", |f| f.1);
                        egui::ComboBox::from_id_salt(("form", i)).width(78.0).selected_text(now).show_ui(
                            ui,
                            |ui| {
                                for (form, name) in Form::ALL {
                                    if !product || matches!(form, Form::Neat | Form::Liquid) {
                                        ui.selectable_value(&mut l.form, form, name);
                                    }
                                }
                            },
                        );
                        if l.form == Form::Neat {
                            ui.label("");
                        } else {
                            let most = if l.form == Form::Percent { 100.0 } else { 1e4 };
                            ui.add(
                                DragValue::new(&mut l.value).speed(0.01).range(0.0..=most).max_decimals(4),
                            );
                        }
                        if product || l.form == Form::Percent {
                            ui.label("");
                        } else {
                            ui.add(
                                DragValue::new(&mut l.row.purity_pct)
                                    .speed(0.1)
                                    .range(0.1..=100.0)
                                    .max_decimals(2),
                            );
                        }
                        for text in [format!("{:.3}", r.mmol), mass(r.mass_mg), volume(r.volume_ul)] {
                            ui.label(Face::MonoBold.text(text, 11.5, theme::text()));
                        }
                        if button(ui, "\u{d7}", Look::option()).on_hover_text("Leave it out").clicked() {
                            gone = Some(i);
                        }
                        ui.end_row();
                    }
                    if let Some(to) = limit {
                        for (i, l) in self.lines.iter_mut().enumerate() {
                            l.row.is_limiting = i == to;
                        }
                    }
                },
            );
        });
        if let Some(i) = gone {
            self.lines.remove(i);
        }
        if self.lines.is_empty() {
            ui.label(small("Nothing is drawn. Add what is used below, or draw the reaction first."));
        }
        for w in &out.warnings {
            ui.label(Face::Regular.text(w, 11.5, theme::warning()));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.typed).hint_text("K2CO3, Et3N, or a formula");
            let r = ui.add(edit.desired_width(220.0));
            r.widget_info(|| egui::WidgetInfo::text_edit(true, "", self.typed.clone(), "Reagent to add"));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can = !self.typed.trim().is_empty();
            let clicked = ui.add_enabled_ui(can, |ui| button(ui, "Add", Look::plain())).inner.clicked();
            if can && (enter || clicked) {
                let text = std::mem::take(&mut self.typed);
                error = self.add(&text).err();
            }
            ui.add_space(12.0);
            if button(ui, "Read the Drawing Again", Look::link()).clicked() {
                *self = Self::of(std::mem::take(&mut self.drawn));
            }
        });
        error
    }
}

fn number(ui: &mut Ui, name: &str, v: &mut f64, unit: &str) -> bool {
    let l = ui.label(Face::Regular.text(name, 11.5, theme::ink2()));
    let drag = DragValue::new(v).speed(0.01).range(0.0..=1e7).max_decimals(3).suffix(unit);
    ui.add(drag).labelled_by(l.id).changed()
}
