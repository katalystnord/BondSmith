//! Pictures of the window with different things open, drawn without a screen.
//!
//!     cargo run -p bondsmith-egui --example screenshots -- OUTFOLDER [FILE...]

use std::path::{Path, PathBuf};

use bondsmith_egui::app::{BondSmith, Together, Tool};
use bondsmith_egui::panels::Tab;
use egui::vec2;
use egui_kittest::Harness;

fn main() {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let folder = args.next().expect("a folder for the pictures");
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let given: Vec<PathBuf> = args.collect();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/oracle/fixtures/bmrb/bmse000427_1H");
    let files = if given.is_empty() { vec![sample] } else { given };

    let mut h = Harness::builder()
        .with_size(vec2(1360.0, 860.0))
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .build_eframe(|cc| BondSmith::new(&cc.egui_ctx));
    let shoot = |h: &mut Harness<BondSmith>, name: &str| {
        h.run_steps(4);
        if let Some(e) = h.state().error.as_ref() {
            println!("{name}: {e}");
        }
        h.render().expect("drawn").save(folder.join(format!("{name}.png"))).expect("saved");
    };
    shoot(&mut h, "0-start");
    h.state_mut().open_paths(&files);
    let list = h.state().spectra.clone();
    for (i, s) in list.iter().enumerate() {
        h.state_mut().select(&s.id);
        let name = format!("{}-{}-{}", i + 1, s.dimension, s.experiment.as_deref().unwrap_or(&s.nucleus));
        shoot(&mut h, &name);
        if s.dimension == "2d" {
            h.state_mut().tab = Tab::Peaks;
            shoot(&mut h, &format!("{name}-peaks"));
            h.state_mut().tab = Tab::Process;
            continue;
        }
        h.state_mut().act(|e| e.analyze_multiplets(None));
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
        for tab in [Tab::Report, Tab::Analyze] {
            h.state_mut().tab = tab;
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
