//! Pictures of the window with different things open, drawn without a screen.
//!
//!     cargo run -p bondsmith-egui --example screenshots -- OUTFOLDER [FILE...]

#[path = "../tests/stand_in/mod.rs"]
mod stand_in;

use std::path::{Path, PathBuf};

use bondsmith_egui::app::{BondSmith, Mode, Together, Tool};
use bondsmith_egui::panels::Tab;
use egui::vec2;
use egui_kittest::Harness;

fn main() {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let folder = args.next().expect("a folder for the pictures");
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let given: Vec<PathBuf> = args.collect();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/oracle/fixtures/bmrb/bmse000427_1H");
    let files = if given.is_empty() { vec![sample] } else { given };

    let mut h = Harness::builder()
        .with_size(vec2(1400.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_eframe(|cc| BondSmith::new(&cc.egui_ctx));
    let shoot = |h: &mut Harness<BondSmith>, name: &str| {
        h.state_mut().finish();
        h.run_steps(4);
        if let Some(e) = h.state().error.as_ref() {
            println!("{name}: {e}");
        }
        h.render().expect("drawn").save(folder.join(format!("{name}.png"))).expect("saved");
    };
    shoot(&mut h, "0-start");
    h.state_mut().dark = Some(std::env::var("DARK").is_ok());
    if std::env::var("TOUR").is_ok() {
        tour(&mut h, &shoot);
        return;
    }
    if let Ok(name) = std::env::var("STRUCTURE") {
        h.state_mut().sketch.typed = name;
        h.state_mut().draw_typed();
        h.state_mut().draw();
        shoot(&mut h, "0-structure");
    }
    h.state_mut().open_paths(&files);
    h.state_mut().finish();
    let list = h.state().spectra.clone();
    for (i, s) in list.iter().enumerate() {
        h.state_mut().select(&s.id);
        let name = format!("{}-{}-{}", i + 1, s.dimension, s.experiment.as_deref().unwrap_or(&s.nucleus));
        shoot(&mut h, &name);
        if s.dimension == "lcms" {
            // The ion that is highest, and how well the structure fits.
            let run = h.state().run().expect("read");
            let top = run.summary.apex_spectrum.base_peak_mz.unwrap_or(100.0);
            h.state_mut().extract(top, &format!("m/z {top:.4}"));
            if h.state().has_structure() {
                let mz = h.state().engine.properties.esi_m_plus_h;
                h.state_mut().extract(mz, &format!("M+H  {mz:.4}"));
                h.state_mut().finish();
                let apex = h.state().run().and_then(|r| r.ions.last()?.trace.apex_rt_min).unwrap_or(0.0);
                h.state_mut().look_at(apex, apex);
                h.state_mut().check_formula();
            }
            shoot(&mut h, &format!("{name}-ions"));
            continue;
        }
        if s.dimension == "2d" {
            h.state_mut().scroll_to = Some(Tab::Peaks);
            shoot(&mut h, &format!("{name}-peaks"));
            continue;
        }
        h.state_mut().analyze_all(None);
        for tool in [Tool::Phase, Tool::Integrals, Tool::Multiplets] {
            h.state_mut().take(tool);
            shoot(&mut h, &format!("{name}-{}", tool.name()));
        }
        let m = h.state().multiplets.first().cloned();
        if let Some(m) = m {
            h.state_mut().selected = Some(m.id.clone());
            h.state_mut().zoom_to(m.ppm_high, m.ppm_low);
            let app = h.state_mut();
            if let Some(s) = app.engine.bruker.as_ref() {
                app.view1.fit_height(&s.processed);
            }
            shoot(&mut h, &format!("{name}-one"));
        }
        if h.state().has_structure() {
            let app = h.state_mut();
            app.whole();
            app.go(Mode::Assign);
            app.suggest();
            shoot(&mut h, &format!("{name}-Assign"));
            h.state_mut().go(Mode::Spectra);
        }
        for tab in [Tab::Report, Tab::Analyze] {
            h.state_mut().scroll_to = Some(tab);
            shoot(&mut h, &format!("{name}-{tab:?}"));
        }
        h.state_mut().take(Tool::Zoom);
    }
    let ones: Vec<_> = list.iter().filter(|s| s.dimension == "1d").map(|s| s.id.clone()).collect();
    if ones.len() > 1 {
        h.state_mut().select(&ones[0]);
        h.state_mut().shown.extend(ones.into_iter().skip(1));
        h.state_mut().together = Together::Stacked;
        shoot(&mut h, "stacked");
    }
}

/// The same views as the photos of the desktop program that this window is compared with.
fn tour(h: &mut Harness<BondSmith>, shoot: &impl Fn(&mut Harness<BondSmith>, &str)) {
    h.state_mut().go(Mode::Draw);
    shoot(h, "a-empty");
    h.state_mut().go(Mode::Spectra);
    shoot(h, "b-spectra-empty");
    h.state_mut().open_example("phenylacetaldehyde_nmr");
    shoot(h, "c-spectra");
    h.state_mut().go(Mode::Draw);
    shoot(h, "d-draw");
    h.state_mut().go(Mode::Assign);
    shoot(h, "e-assign");
    h.state_mut().suggest();
    shoot(h, "f-assign-proposed");
    h.state_mut().open_example("suzuki_scheme");
    shoot(h, "g-suzuki");
    h.state_mut().open_example("paclitaxel_plate");
    shoot(h, "h-paclitaxel");
    h.state_mut().open_example("suzuki_scheme");
    h.run_steps(3);
    h.state_mut().sketch.pen = bondsmith_egui::structure::Pen::Move;
    let g = h.state().engine.scene.clone();
    let style = ["wavy", "dashed", "front_undercut"];
    for (b, look) in g.bonds.iter().zip(style) {
        let action = format!("bond.set_style.{look}");
        h.state_mut().act(|e| e.apply_draw_action(&action, Some(&b.id.to_string())));
    }
    let what = &mut h.state_mut().sketch.selection.what;
    what.atoms = g.atoms.iter().take(9).map(|a| a.id).collect();
    what.arrows = g.arrows.iter().take(1).map(|a| a.id).collect();
    shoot(h, "j-selection");
    // The study with a spectrum, and a measured mass that is right.
    let first = h.state().files[0].id;
    h.state_mut().pick_study(first);
    h.state_mut().finish();
    let id = h.state().engine.study_state("").active_id;
    h.state_mut().measured(&id, Some(121.0650));
    h.state_mut().open_report();
    shoot(h, "k-report");
    if let Ok(to) = std::env::var("REPORT") {
        h.state_mut().make_report(bondsmith_egui::report::Make::Pdf, std::path::Path::new(&to));
        h.state_mut().finish();
    }
    h.state_mut().report = None;
    h.state_mut().new_compound();
    h.state_mut().sketch.typed = "CC(C)Cc1ccc(cc1)[C@H](C)C(=O)O".into();
    h.state_mut().draw_typed();
    h.state_mut().open_solid();
    h.state_mut().find_conformers();
    h.state_mut().finish();
    let s = h.state_mut().solid.as_mut().unwrap();
    (0..4).for_each(|i| s.pick(i));
    shoot(h, "l-solid");
    h.state_mut().solid.as_mut().unwrap().style = bondsmith_egui::view3d::Style::Full;
    shoot(h, "l-solid-full");
    h.state_mut().solid = None;
    h.state_mut().open_case();
    let c = h.state_mut().case.as_mut().unwrap();
    let all = [("para", "COc1ccc(Br)cc1"), ("meta", "COc1cccc(Br)c1"), ("ortho", "COc1ccccc1Br")];
    c.candidates = all
        .map(|(name, smiles)| bondsmith_egui::case::Candidate { name: name.into(), smiles: smiles.into() })
        .to_vec();
    c.seen.formula = "C7H7BrO".into();
    c.seen.proton = "7.37, 6.78, 3.78".into();
    c.seen.carbon = "158.7, 132.2, 115.7, 112.8, 55.4".into();
    h.state_mut().compare();
    h.state_mut().finish();
    shoot(h, "o-case");
    h.state_mut().case = None;
    h.state_mut().open_amounts();
    let a = h.state_mut().amounts.as_mut().unwrap();
    for name in ["K2CO3", "Et3N", "Pd(PPh3)4"] {
        a.add(name).unwrap();
    }
    a.strength = 0.2;
    shoot(h, "p-amounts");
    h.state_mut().amounts = None;
    h.state_mut().open_adducts();
    shoot(h, "q-adducts");
    h.state_mut().adducts = None;
    let ctx = h.ctx.clone();
    for (about, text, name) in [
        (bondsmith_egui::lookup::About::Reaction, "suzuki", "r-conditions"),
        (bondsmith_egui::lookup::About::Shifts, "aspirin", "r-shifts"),
    ] {
        h.state_mut().open_lookup(about);
        let l = h.state_mut().lookup.as_mut().unwrap();
        (l.reaction, l.compound) = (text.into(), text.into());
        l.search(&ctx);
        l.finish();
        shoot(h, name);
    }
    // The lines of a spectrum from the literature, over the one that is open.
    // They are of another compound: this shows how they are drawn.
    h.state_mut().open_example("phenylacetaldehyde_nmr");
    h.run_steps(3);
    h.state_mut().open_lookup(bondsmith_egui::lookup::About::Shifts);
    let l = h.state_mut().lookup.as_mut().unwrap();
    l.compound = "aspirin".into();
    l.search(&ctx);
    l.finish();
    h.run_steps(2);
    {
        use egui_kittest::kittest::Queryable as _;
        let found = h.get_all_by_label("Show on Spectrum").nth(1).is_some();
        if found {
            h.get_all_by_label("Show on Spectrum").nth(1).unwrap().click();
        }
    }
    h.run_steps(3);
    shoot(h, "s-reference");
    h.state_mut().reference = None;
    h.state_mut().lookup = None;
    if let Some(folder) = std::env::var_os("SERIES") {
        use bondsmith_egui::series::Signal;
        h.state_mut().open_path(std::path::Path::new(&folder));
        h.run_steps(3);
        if h.state().choice.is_some() {
            h.key_press(egui::Key::Enter);
            h.run_steps(3);
        }
        h.state_mut().finish();
        h.state_mut().open_series();
        let s = h.state_mut().series.as_mut().unwrap();
        s.signals =
            [(7.7, 6.7, 3), (4.5, 3.5, 1)].map(|(high, low, count)| Some(Signal { high, low, count }));
        s.refit();
        shoot(h, "m-series");
        h.state_mut().series = None;
        h.state_mut().open_batch();
        h.state_mut().read_batch(std::path::Path::new(&folder).parent().unwrap().join("plate").as_path());
        h.state_mut().finish();
        shoot(h, "n-batch");
        h.state_mut().batch = None;
    }
    copilot(h, shoot);
    h.state_mut().go(Mode::Home);
    h.state_mut().gallery = true;
    shoot(h, "i-examples");
}

/// The copilot, with a stand-in that answers in place of a model.
fn copilot(h: &mut Harness<BondSmith>, shoot: impl Fn(&mut Harness<BondSmith>, &str)) {
    use bondsmith_egui::copilot::Page;
    let call = serde_json::json!({ "thinking": "A ring with a nitrogen.", "content": "", "tool_calls": [
        { "function": { "name": "add_molecule_to_canvas", "arguments": { "smiles": "c1ccncc1" } } }
    ] });
    let text = "## Pyridine is in the drawing\nIts nitrogen **[a_1]** takes up a proton; C5H5N has a *lone pair* in the plane.\n\n\
        - 1H NMR: H-2 near [\u{3b4} 8.60] in CDCl3\n- Use `K2CO3` as the base\n\n\
        | Signal | Shift | H |\n|---|---|---|\n| H-2, H-6 | 8.60 | 2 |\n| H-4 | 7.64 | 1 |\n";
    let server =
        stand_in::StandIn::new(vec![vec![call], vec![serde_json::json!({ "content": text })]], false);
    let c = &mut h.state_mut().copilot;
    c.settings.active_provider = bondsmith_ai::ProviderKind::OllamaLocal;
    c.settings.ollama_base_url = server.url.clone();
    c.folder = Some(std::env::temp_dir());
    h.state_mut().open_example("phenylacetaldehyde_nmr");
    h.state_mut().finish();
    h.state_mut().open_copilot(false);
    shoot(h, "t-copilot-empty");
    h.state_mut().send("Add pyridine, and tell me what its NMR looks like", false);
    for _ in 0..500 {
        h.run_steps(1);
        if h.state().copilot.busy().is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    shoot(h, "u-copilot");
    h.state_mut().go(Mode::Draw);
    h.state_mut().open_copilot(true);
    shoot(h, "v-copilot-beside");
    h.state_mut().copilot.switching = Some(bondsmith_ai::ProviderKind::ClaudeCli);
    shoot(h, "v-copilot-models");
    let c = &mut h.state_mut().copilot;
    (c.switching, c.page) = (None, Page::Providers);
    c.fill(bondsmith_ai::ProviderKind::OpenAiCompatibleApi);
    shoot(h, "w-copilot-providers");
    h.state_mut().copilot.beside = false;
}
