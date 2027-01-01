//! Copies a structure to the clipboard and waits, to see what other programs get.
//!
//! A program in GTK still finds a Wayland desktop if `XDG_RUNTIME_DIR` is not changed too.
//!
//!     env -u WAYLAND_DISPLAY xvfb-run -a sh -c 'cargo run --example clipboard & sleep 5; xclip -o -selection clipboard -t TARGETS'

use bondsmith_egui::{app::BondSmith, clip::Clip, select::CopyKind};

fn main() {
    let ctx = egui::Context::default();
    let mut app = BondSmith::new(&ctx);
    app.clip = Clip::system();
    app.sketch.typed = "CC(=O)Oc1ccccc1C(=O)O".into();
    app.draw_typed();
    app.copy_as(CopyKind::Vector, &ctx);
    println!("{}", app.error.as_deref().unwrap_or(&app.message));
    std::thread::sleep(std::time::Duration::from_secs(20));
}
