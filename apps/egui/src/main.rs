#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() -> eframe::Result {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match run(4, files.clone()) {
        // Some drivers have no smooth edges, such as Mesa's without a graphics card.
        Err(eframe::Error::NoGlutinConfigs(..)) => run(0, files),
        result => result,
    }
}

fn run(multisampling: u16, files: Vec<PathBuf>) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("BondSmith")
        .with_app_id("bondsmith-egui")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([900.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, multisampling, ..Default::default() };
    eframe::run_native(
        "bondsmith-egui",
        options,
        Box::new(move |cc| {
            let mut app = bondsmith_egui::app::BondSmith::new(&cc.egui_ctx);
            app.clip = bondsmith_egui::clip::Clip::system();
            app.copilot.home = Some(bondsmith_ai::default_settings_path());
            app.remember(cc.storage);
            app.open_paths(&files);
            Ok(Box::new(app))
        }),
    )
}
