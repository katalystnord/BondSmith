#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("BondSmith")
        .with_app_id("bondsmith-egui")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([900.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, multisampling: 4, ..Default::default() };
    let files: Vec<_> = std::env::args_os().skip(1).map(std::path::PathBuf::from).collect();
    eframe::run_native(
        "bondsmith-egui",
        options,
        Box::new(move |cc| {
            let mut app = bondsmith_egui::app::BondSmith::new(&cc.egui_ctx);
            app.remember(cc.storage);
            app.open_paths(&files);
            Ok(Box::new(app))
        }),
    )
}
