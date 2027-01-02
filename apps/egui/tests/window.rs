//! The real window, driven with the mouse and keys but without a screen.

mod stand_in;

use std::path::{Path, PathBuf};

use bondsmith_egui::app::{BondSmith, Leaving, Mode, Tool};
use bondsmith_egui::shell::Do;
use bondsmith_egui::view1d::Frame;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

type Window = Harness<'static, BondSmith>;

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/oracle/fixtures/bmrb").join(name)
}

fn window() -> Window {
    let mut h = Harness::builder()
        .with_size(vec2(1360.0, 860.0))
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| BondSmith::new(&cc.egui_ctx));
    h.run_steps(3);
    h
}

fn opened() -> Window {
    let mut h = window();
    h.state_mut().open_path(&sample("bmse000427_1H"));
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    h
}

/// A folder of its own for each test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bondsmith-egui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A small HSQC-like spectrum as a spectrometer would write it, with one peak.
fn write_2d(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("acqus"),
        "##TITLE= t\n##$TD= 512\n##$DTYPA= 0\n##$BYTORDA= 0\n##$NC= 0\n##$SW= 10.0\n##$SW_h= 5000.0\n\
         ##$SFO1= 500.0025\n##$BF1= 500.0\n##$O1= 2500.0\n##$NUC1= <1H>\n##$PULPROG= <hsqcphpr>\n\
         ##$SOLVENT= <CDCl3>\n##END=\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("acqu2s"),
        "##TITLE= t\n##$TD= 64\n##$SW= 100.0\n##$SW_h= 12500.0\n##$SFO1= 125.0\n##$BF1= 125.0\n\
         ##$O1= 0.0\n##$NUC1= <13C>\n##$FnMODE= 4\n##END=\n",
    )
    .unwrap();
    let mut ser = Vec::new();
    for row in 0..64 {
        let t1 = f64::from(row / 2) / 12500.0;
        let w1 = std::f64::consts::TAU * 2500.0 * t1;
        let amp = 1e6 * (-t1 * 300.0).exp() * if row % 2 == 0 { w1.cos() } else { w1.sin() };
        for k in 0..256 {
            let t2 = f64::from(k) / 5000.0;
            let (s, c) = (std::f64::consts::TAU * 1000.0 * t2).sin_cos();
            let v = amp * (-t2 * 30.0).exp();
            #[allow(clippy::cast_possible_truncation)]
            for x in [v * c, v * s] {
                ser.extend_from_slice(&(x as i32).to_le_bytes());
            }
        }
    }
    std::fs::write(dir.join("ser"), ser).unwrap();
}

fn point(h: &mut Window, at: Pos2) {
    h.event(Event::PointerMoved(at));
    h.step();
}

fn press(h: &mut Window, at: Pos2, button: PointerButton, pressed: bool) {
    h.event(Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE });
    h.step();
}

fn click_with(h: &mut Window, at: Pos2, button: PointerButton) {
    point(h, at);
    press(h, at, button, true);
    // A hand holds the button for some frames, and is never quite still.
    for wobble in [0.0, 1.0, 1.0, 0.0] {
        point(h, at + vec2(wobble, 0.0));
    }
    press(h, at, button, false);
    // Far enough apart not to be a double click.
    h.run_steps(30);
}

fn click(h: &mut Window, at: Pos2) {
    click_with(h, at, PointerButton::Primary);
}

fn drag_with(h: &mut Window, from: Pos2, to: Pos2, button: PointerButton) {
    point(h, from);
    press(h, from, button, true);
    for i in 1..=6_u8 {
        point(h, from + (to - from) * (f32::from(i) / 6.0));
    }
    press(h, to, button, false);
    h.run_steps(3);
}

fn drag(h: &mut Window, from: Pos2, to: Pos2) {
    drag_with(h, from, to, PointerButton::Primary);
}

fn shows(h: &Window, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn push(h: &mut Window, label: &str) {
    // A heading can have the name of a tool.
    let button = |n: &egui_kittest::Node| n.accesskit_node().role() != egui::accesskit::Role::Label;
    h.get_all_by_label(label).find(button).expect(label).click();
    h.run_steps(3);
}

fn undo(h: &mut Window) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
}

fn redo(h: &mut Window) {
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(3);
}

fn frame(h: &Window) -> Frame {
    h.state().hand.frame.expect("a spectrum was drawn")
}

/// A place in the spectrum at this shift and part of the height.
fn at(h: &Window, ppm: f64, height: f32) -> Pos2 {
    let f = frame(h);
    pos2(f.x(ppm), f.rect.bottom() - height * f.rect.height())
}

#[test]
fn first_window_tells_what_to_do() {
    let mut h = window();
    h.get_by_label("What are you working on today?");
    h.get_by_label("Import NMR Folder...");
    // Tools are for a spectrum.
    assert!(h.query_by_label("Phase").is_none());
    h.state_mut().go(Mode::Spectra);
    h.run_steps(3);
    h.get_by_label("Import 1D or 2D NMR Spectra");
    assert!(h.query_by_label("Phase").is_none());
}

#[test]
fn a_file_that_is_not_a_spectrum_says_so() {
    let mut h = window();
    h.state_mut().open_path(Path::new(env!("CARGO_MANIFEST_DIR")));
    h.state_mut().finish();
    h.run_steps(3);
    assert!(h.state().error.is_some());
    push(&mut h, "Close");
    assert_eq!(h.state().error, None);
}

#[test]
fn dragging_zooms_and_back_goes_back() {
    let mut h = opened();
    let whole = h.state().view1;
    let (a, b) = (at(&h, 8.0, 0.5), at(&h, 7.0, 0.5));
    drag(&mut h, a, b);
    let s = h.state().view1.span;
    assert!((s.left - 8.0).abs() < 0.03 && (s.right - 7.0).abs() < 0.03, "{s:?}");
    push(&mut h, "Back");
    assert_eq!(h.state().view1, whole);
}

#[test]
fn a_clicked_peak_does_not_depend_on_the_zoom() {
    let mut h = opened();
    push(&mut h, "Manual Peak");
    // The reference substance at 0 ppm.
    let p = at(&h, 0.0, 0.5);
    click(&mut h, p + vec2(3.0, 0.0));
    let wide = h.state().peaks.clone();
    assert_eq!(wide.len(), 1);
    h.state_mut().step(true);
    h.state_mut().zoom_to(0.02, -0.02);
    h.run_steps(3);
    let p = at(&h, wide[0].ppm, 0.5);
    click(&mut h, p + vec2(2.0, 0.0));
    let near = h.state().peaks.clone();
    assert_eq!(near.len(), 1);
    assert!((near[0].ppm - wide[0].ppm).abs() < 1e-9, "{near:?} {wide:?}");
    // And it is the top of the peak.
    let real = &h.state().engine.bruker.as_ref().unwrap().processed.real;
    assert!(real.iter().any(|v| (v - near[0].intensity).abs() < 1e-6 * v.abs()));
    click_with(&mut h, p, PointerButton::Secondary);
    assert!(h.state().peaks.is_empty());
}

#[test]
fn a_box_takes_the_peaks_above_its_lower_edge() {
    let mut h = opened();
    h.state_mut().take(Tool::Peaks);
    h.run_steps(2);
    let f = frame(&h);
    let (a, b) =
        (pos2(f.x(7.6), f.rect.top() + 60.0), pos2(f.x(7.2), f.rect.bottom() - 0.3 * f.rect.height()));
    drag(&mut h, a, b);
    let floor = frame(&h).value(b.y);
    let peaks = &h.state().peaks;
    assert!(!peaks.is_empty());
    assert!(peaks.iter().all(|p| p.ppm < 7.61 && p.ppm > 7.19 && p.intensity >= floor), "{peaks:?}");
}

#[test]
fn phase_follows_the_hand_and_undo_takes_it_back() {
    let mut h = opened();
    push(&mut h, "Phase");
    let before = bondsmith_egui::view1d::phase_now(h.state());
    let from = at(&h, 3.0, 0.6);
    drag(&mut h, from, from + vec2(0.0, -40.0));
    let now = bondsmith_egui::view1d::phase_now(h.state());
    assert!((nmr_dsp::angle_diff_deg(now.0, before.0).abs() - 18.0).abs() < 0.5, "{before:?} {now:?}");
    assert!((now.1 - before.1).abs() < 1e-6, "first order stays");
    drag_with(&mut h, from, from + vec2(0.0, 40.0), PointerButton::Secondary);
    let then = bondsmith_egui::view1d::phase_now(h.state());
    assert!((then.1 - now.1 + 24.0).abs() < 0.5 && (then.0 - now.0).abs() < 1e-6, "{then:?}");
    undo(&mut h);
    undo(&mut h);
    let back = bondsmith_egui::view1d::phase_now(h.state());
    assert!((back.0 - before.0).abs() < 1e-6 && (back.1 - before.1).abs() < 1e-6, "{back:?}");
}

#[test]
fn integrals_are_made_changed_and_set_by_hand() {
    let mut h = opened();
    push(&mut h, "Integrate");
    let (a, b) = (at(&h, 7.6, 0.6), at(&h, 7.1, 0.6));
    drag(&mut h, a, b);
    let (a, b) = (at(&h, 0.1, 0.6), at(&h, -0.1, 0.6));
    drag(&mut h, a, b);
    let m = h.state().multiplets.clone();
    assert_eq!(m.len(), 2);
    assert!((m[0].n_h.unwrap() - 1.0).abs() < 1e-9, "the first one is 1");

    // Its value is a button below it.
    let value = at(&h, 7.35, 0.0) - vec2(0.0, 11.0);
    click(&mut h, value);
    h.event(Event::Text("5".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(3);
    let set = h.state().multiplets.clone();
    assert!((set[0].n_h.unwrap() - 5.0).abs() < 1e-9, "{:?}", set[0].n_h);
    assert!((set[1].n_h.unwrap() / m[1].n_h.unwrap() - 5.0).abs() < 1e-6, "all go along");

    let edge = at(&h, set[0].ppm_low, 0.6);
    drag(&mut h, edge, edge - vec2(8.0, 0.0));
    assert!(h.state().multiplets[0].ppm_low > set[0].ppm_low + 0.05);
    let inside = at(&h, 7.4, 0.6);
    click_with(&mut h, inside, PointerButton::Secondary);
    assert_eq!(h.state().multiplets.len(), 1);
}

#[test]
fn a_dragged_multiplet_is_one_step_to_undo() {
    let mut h = opened();
    push(&mut h, "Multiplet");
    let (a, b) = (at(&h, 5.35, 0.6), at(&h, 5.15, 0.6));
    drag(&mut h, a, b);
    assert_eq!(h.state().multiplets.len(), 1);
    assert_eq!(h.state().selected.as_ref(), Some(&h.state().multiplets[0].id));
    undo(&mut h);
    assert!(h.state().multiplets.is_empty());
}

#[test]
fn referencing_moves_the_spectrum_and_the_view() {
    let mut h = opened();
    let before = h.state().tallest;
    push(&mut h, "Ref");
    let p = at(&h, 0.0, 0.5);
    click(&mut h, p);
    for c in "1.5".chars() {
        h.event(Event::Text(c.into()));
        h.step();
    }
    push(&mut h, "Set");
    let moved = h.state().tallest - before;
    assert!((moved - 1.5).abs() < 2e-3, "{moved}");
}

#[test]
fn baseline_points_by_clicks() {
    let mut h = opened();
    push(&mut h, "Baseline");
    for ppm in [9.0, 6.5, 1.0] {
        let p = at(&h, ppm, 0.3);
        click(&mut h, p);
    }
    let knots = |h: &Window| h.state().one.as_ref().unwrap().manual_baseline_knots_ppm.clone();
    assert_eq!(knots(&h).len(), 3, "{:?}", h.state().error);
    let p = at(&h, 6.5, 0.3);
    click_with(&mut h, p, PointerButton::Secondary);
    assert_eq!(knots(&h).len(), 2);
}

#[test]
fn spectra_in_a_folder_can_be_chosen() {
    let mut h = window();
    h.state_mut().open_path(&sample(""));
    h.state_mut().finish();
    h.run_steps(3);
    assert!(h.query_by_label("7 spectra found").is_some());
    push(&mut h, "None");
    assert!(h.get_by_label("Open 0").accesskit_node().is_disabled());
    push(&mut h, "All");
    push(&mut h, "Open 7");
    h.state_mut().finish();
    h.run_steps(2);
    assert_eq!(h.state().spectra.len(), 7);
    assert_eq!(h.state().error, None);
    // Each is as it was left.
    let (a, b) = (at(&h, 8.0, 0.5), at(&h, 7.0, 0.5));
    drag(&mut h, a, b);
    let (left, first) = (h.state().view1, h.state().current.clone().unwrap());
    let other = h.state().spectra.iter().find(|s| s.id != first).unwrap().id.clone();
    h.state_mut().select(&other);
    h.state_mut().finish();
    h.run_steps(2);
    assert_ne!(h.state().view1, left);
    h.state_mut().select(&first);
    h.state_mut().finish();
    h.run_steps(2);
    assert_eq!(h.state().view1, left);
}

#[test]
fn a_2d_spectrum_keeps_its_phase_and_peaks_in_a_study() {
    let folder = Folder::new("study");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert!(h.state().two);
    // The peak, at 5 + 2 ppm and 20 ppm.
    push(&mut h, "Manual Peak");
    let p = h.state().contours.frame.unwrap().at(7.0, 20.0);
    click(&mut h, p + vec2(3.0, 2.0));
    let peaks = h.state_mut().session2().unwrap().cross_peaks.clone();
    assert_eq!(peaks.len(), 1);
    assert!((peaks[0].f2_ppm - 7.0).abs() < 0.05 && (peaks[0].f1_ppm - 20.0).abs() < 1.6, "{peaks:?}");
    let request = bondsmith_engine::v05_dto::Process2DSpectrumRequestDto {
        f2_ph0_deg: Some(33.0),
        ..Default::default()
    };
    h.state_mut().reprocess2(&request);
    h.state_mut().finish();
    h.run_steps(2);
    assert_eq!(h.state_mut().session2().unwrap().cross_peaks.len(), 1, "peaks stay");

    let file = folder.0.join("one.chemz");
    h.state_mut().save_to(&file);
    h.state_mut().finish();
    assert_eq!(h.state().error, None);
    // The study has to hold all it needs.
    std::fs::remove_dir_all(folder.0.join("7")).unwrap();
    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    let s = h.state_mut().session2().expect("the 2D spectrum is there");
    assert!((s.recipe.f2_ph0_deg - 33.0).abs() < 1e-9);
    assert_eq!(s.cross_peaks, peaks);
}

#[test]
fn a_key_shows_the_whole_2d_spectrum() {
    let folder = Folder::new("whole2");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.state_mut().finish();
    h.run_steps(3);
    let whole = h.state().view2;
    let f = h.state().contours.frame.unwrap();
    drag(&mut h, f.at(8.0, 30.0), f.at(6.0, 10.0));
    assert_ne!(h.state().view2, whole);
    h.key_press(Key::F);
    h.run_steps(3);
    assert_eq!(h.state().view2, whole);
}

#[test]
fn undo_in_2d() {
    let folder = Folder::new("undo");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.state_mut().finish();
    h.run_steps(3);
    push(&mut h, "Manual Peak");
    let p = h.state().contours.frame.unwrap().at(7.0, 20.0);
    click(&mut h, p);
    undo(&mut h);
    assert!(h.state_mut().session2().unwrap().cross_peaks.is_empty());
    redo(&mut h);
    assert_eq!(h.state_mut().session2().unwrap().cross_peaks.len(), 1);
    click_with(&mut h, p, PointerButton::Secondary);
    assert!(h.state_mut().session2().unwrap().cross_peaks.is_empty());
}

#[test]
fn figures_are_written_as_shown() {
    let folder = Folder::new("figure");
    let mut h = opened();
    h.state_mut().zoom_to(7.6, 7.1);
    for name in ["a.svg", "a.pdf"] {
        h.state_mut().export_figure(&folder.0.join(name));
        assert_eq!(h.state().error, None);
    }
    let svg = std::fs::read_to_string(folder.0.join("a.svg")).unwrap();
    assert!(svg.contains("<svg") && svg.contains("bmse000427_1H"));
    assert!(std::fs::read(folder.0.join("a.pdf")).unwrap().starts_with(b"%PDF"));
}

#[test]
fn the_window_answers_while_work_is_done() {
    let folder = Folder::new("work");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.state_mut().finish();
    h.run_steps(3);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let before = h.state_mut().session2().unwrap().recipe.f2_ph0_deg;
    h.state_mut().work2("Thinking", move |_| wait.recv().map_err(|e| e.to_string()));
    assert!(h.state().working().is_some());
    h.run_steps(3);
    assert!(h.query_by_label("Thinking...").is_some());
    // The spectrum is still there and can be zoomed, and nothing can be changed.
    let whole = h.state().view2;
    let f = h.state().contours.frame.unwrap();
    let (a, b) = (f.at(8.0, 30.0), f.at(6.0, 10.0));
    drag(&mut h, a, b);
    assert_ne!(h.state().view2, whole);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    assert!(h.get_by_label("Auto-Phase").accesskit_node().is_disabled());
    // What is asked for meanwhile is not done behind your back.
    let request = bondsmith_engine::v05_dto::Process2DSpectrumRequestDto {
        f2_ph0_deg: Some(before + 20.0),
        ..Default::default()
    };
    h.state_mut().reprocess2(&request);
    release.send(()).unwrap();
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert!(h.query_by_label("Thinking...").is_none());
    assert!((h.state_mut().session2().unwrap().recipe.f2_ph0_deg - before).abs() < 1e-9);
}

#[test]
fn an_error_in_the_program_does_not_lose_the_study() {
    let mut h = opened();
    h.state_mut().work("Failing", |_| panic!("on purpose"));
    h.state_mut().finish();
    h.run_steps(3);
    assert!(h.state().error.as_ref().unwrap().contains("Failing failed"));
    assert!(h.state().engine.bruker.is_some());
}

#[test]
fn a_2d_spectrum_is_phased_by_its_peaks() {
    let folder = Folder::new("phase2");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.state_mut().finish();
    let good = h.state_mut().session2().unwrap().recipe.clone();
    let request = bondsmith_engine::v05_dto::Process2DSpectrumRequestDto {
        f2_ph0_deg: Some(good.f2_ph0_deg + 50.0),
        f1_ph0_deg: Some(good.f1_ph0_deg - 40.0),
        ..Default::default()
    };
    h.state_mut().reprocess2(&request);
    h.state_mut().finish();
    h.run_steps(2);
    push(&mut h, "Auto-Phase");
    h.state_mut().finish();
    let now = h.state_mut().session2().unwrap().recipe.clone();
    assert!(nmr_dsp::angle_diff_deg(now.f2_ph0_deg, good.f2_ph0_deg).abs() < 4.0, "{now:?}");
    assert!((now.f1_ph0_deg - good.f1_ph0_deg).abs() < 4.0, "{now:?}");
    // Both axes were one step.
    undo(&mut h);
    let back = h.state_mut().session2().unwrap().recipe.clone();
    assert!((back.f1_ph0_deg - good.f1_ph0_deg + 40.0).abs() < 1e-9);
}

#[test]
fn the_first_integral_is_one_however_it_was_made() {
    let mut h = opened();
    push(&mut h, "Multiplet");
    push(&mut h, "Auto-Pick");
    let first = h.state().multiplets[0].clone();
    assert!(h.state().multiplets.iter().all(|m| m.ppm_center <= first.ppm_center));
    assert!((first.n_h.unwrap() - 1.0).abs() < 1e-9);
    undo(&mut h);
    assert!(h.state().multiplets.is_empty());
    // With the number of protons known, they add up to it.
    h.state_mut().analyze_all(Some(20.0));
    let all: f64 = h.state().multiplets.iter().filter_map(|m| m.n_h).sum();
    assert!((all - 20.0).abs() < 1e-6, "{all}");
}

/// Where this atom is on screen in the drawing.
fn atom(h: &Window, i: usize) -> Pos2 {
    let g = &h.state().engine.scene;
    h.state().sketch.frame.unwrap().at(bondsmith_egui::structure::place(g, g.atoms[i].id).unwrap())
}

fn formula(h: &Window) -> String {
    h.state().engine.properties.formula.clone()
}

#[test]
fn a_structure_is_drawn_with_the_mouse() {
    let mut h = window();
    push(&mut h, "Draw");
    push(&mut h, "Rings");
    push(&mut h, "Benzene");
    let middle = h.state().sketch.frame.unwrap().rect.center();
    click(&mut h, middle);
    assert_eq!(formula(&h), "C6H6", "{:?}", h.state().error);
    push(&mut h, "Bond");
    let p = atom(&h, 0);
    click(&mut h, p);
    assert_eq!(formula(&h), "C7H8");
    push(&mut h, "Text / Atom");
    push(&mut h, "O");
    let p = atom(&h, 6);
    click(&mut h, p);
    assert_eq!(formula(&h), "C6H6O");
    // Dragging from one atom to another joins them, and a click goes on to the next order.
    undo(&mut h);
    assert_eq!(formula(&h), "C7H8");
    push(&mut h, "Bond");
    push(&mut h, "Double");
    let p = atom(&h, 6);
    drag(&mut h, p, p + vec2(40.0, 0.0));
    assert_eq!(formula(&h), "C8H8");
    let p = atom(&h, 7);
    click_with(&mut h, p, PointerButton::Secondary);
    assert_eq!(h.state().engine.scene.atoms.len(), 7);
    // A key over an atom.
    let p = atom(&h, 6);
    point(&mut h, p);
    h.key_press(Key::N);
    h.run_steps(2);
    assert!(formula(&h).contains('N'), "{}", formula(&h));
}

#[test]
fn moving_an_atom_keeps_it_under_the_pointer() {
    let mut h = window();
    push(&mut h, "Draw");
    push(&mut h, "Rings");
    push(&mut h, "C6");
    let middle = h.state().sketch.frame.unwrap().rect.center();
    click(&mut h, middle);
    push(&mut h, "Select");
    let (p, other) = (atom(&h, 0), atom(&h, 3));
    click(&mut h, p);
    drag(&mut h, p, p + vec2(30.0, -20.0));
    assert!((atom(&h, 0) - p - vec2(30.0, -20.0)).length() < 1.0);
    assert!((atom(&h, 3) - other).length() < 0.1, "only what is selected");
    // What is not selected goes with all of its molecule.
    h.key_press(Key::Escape);
    h.run_steps(2);
    let p = atom(&h, 1);
    drag(&mut h, p, p + vec2(10.0, 15.0));
    assert!((atom(&h, 3) - other - vec2(10.0, 15.0)).length() < 1.0);
    // The paper.
    let (p, other) = (middle + vec2(200.0, 200.0), atom(&h, 3));
    drag_with(&mut h, p, p + vec2(-50.0, 10.0), PointerButton::Secondary);
    assert!((atom(&h, 3) - other - vec2(-50.0, 10.0)).length() < 12.0);
    assert_eq!(h.state().engine.scene.atoms.len(), 6);
}

fn event(h: &mut Window, e: egui::Event) {
    h.event(e);
    h.run_steps(3);
}

#[test]
fn many_atoms_are_selected_moved_turned_and_copied() {
    let mut h = window();
    push(&mut h, "Draw");
    h.state_mut().sketch.typed = "CCO.c1ccccc1".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    push(&mut h, "Select");
    let count = |h: &Window| {
        let w = &h.state().sketch.selection.what;
        (w.atoms.len(), w.bonds.len())
    };
    let all: Vec<Pos2> = (0..9).map(|i| atom(&h, i)).collect();
    let round = egui::Rect::from_points(&all[3..]).expand(8.0);
    drag(&mut h, round.min, round.max);
    assert_eq!(count(&h), (6, 6), "the ring, and nothing of ethanol");
    let p = all[0];
    h.event(egui::Event::PointerMoved(p));
    for pressed in [true, false] {
        h.event_modifiers(
            egui::Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::SHIFT,
            },
            egui::Modifiers::SHIFT,
        );
        h.step();
    }
    h.run_steps(2);
    assert_eq!(count(&h), (7, 6), "shift adds");

    // Another box takes its place. The ring is moved, and turned by its handle.
    drag(&mut h, round.min, round.max);
    let p = all[3];
    drag(&mut h, p, p + vec2(40.0, 30.0));
    assert!((atom(&h, 5) - all[5] - vec2(40.0, 30.0)).length() < 1.0);
    assert!((atom(&h, 0) - all[0]).length() < 0.1);
    let ring: Vec<Pos2> = (3..9).map(|i| atom(&h, i)).collect();
    let middle = egui::Rect::from_points(&ring).center();
    let knob = {
        let s = h.state();
        bondsmith_egui::select::handle(&s.engine.scene, &s.sketch.selection.what, &s.sketch.frame.unwrap())
            .unwrap()
    };
    let far = (knob - middle).length();
    drag(&mut h, knob, middle + vec2(far, 0.0));
    let turned = (atom(&h, 3) - middle).angle() - (ring[0] - middle).angle();
    let quarter = (turned.to_degrees() - 90.0).rem_euclid(360.0);
    assert!(quarter.min(360.0 - quarter) < 0.5, "a quarter to the right: {quarter}");

    // Copied and pasted. There is no text with it, so egui tells only that V came up.
    event(&mut h, egui::Event::Copy);
    let up = |h: &mut Window| {
        event(
            h,
            egui::Event::Key {
                key: Key::V,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        );
    };
    up(&mut h);
    assert_eq!(formula(&h), "C14H18O", "{:?}", h.state().error);
    assert_eq!(count(&h), (6, 6), "the copy is selected");
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(formula(&h), "C8H12O");
    undo(&mut h);
    assert_eq!(formula(&h), "C14H18O");
    // From elsewhere.
    h.state_mut().clip = bondsmith_egui::clip::Clip::default();
    event(&mut h, egui::Event::Paste("CC#N".into()));
    assert_eq!(formula(&h), "C16H21NO");
    up(&mut h);
    assert_eq!(formula(&h), "C16H21NO", "pasted once");
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert_eq!(count(&h).0, h.state().engine.scene.atoms.len());
}

#[test]
fn bonds_are_made_wavy_dative_and_undercut() {
    use chem_model::BondStereo;
    let mut h = window();
    push(&mut h, "Draw");
    h.state_mut().sketch.typed = "CC".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    push(&mut h, "Bond");
    for (name, look) in
        [("Wavy", BondStereo::Wavy), ("Dative", BondStereo::Dashed), ("Undercut", BondStereo::FrontUndercut)]
    {
        push(&mut h, name);
        let p = atom(&h, 0) + (atom(&h, 1) - atom(&h, 0)) / 2.0;
        click(&mut h, p);
        assert_eq!(h.state().engine.scene.bonds[0].stereo, look, "{:?}", h.state().error);
    }
}

#[test]
fn a_name_or_smiles_is_drawn() {
    let mut h = window();
    h.state_mut().draw();
    h.run_steps(2);
    for (text, formula) in [("CCO", "C2H6O"), ("ibuprofen", "C13H18O2"), ("c1ccccc1C(=O)O", "C7H6O2")] {
        h.state_mut().sketch.typed = text.into();
        h.state_mut().draw_typed();
        h.run_steps(2);
        assert_eq!(h.state().engine.properties.formula, formula);
    }
    h.state_mut().sketch.typed = "not a compound".into();
    h.state_mut().draw_typed();
    h.run_steps(2);
    assert!(h.state().error.is_some());
    assert_eq!(formula(&h), "C7H6O2", "what was drawn is still there");
}

#[test]
fn signals_are_assigned_by_clicking_atoms_and_saved() {
    let folder = Folder::new("assign");
    let mut h = opened();
    h.state_mut().sketch.typed = "CCO".into();
    h.state_mut().draw_typed();
    push(&mut h, "Multiplet");
    let (a, b) = (at(&h, 5.35, 0.6), at(&h, 5.15, 0.6));
    drag(&mut h, a, b);
    let m = h.state().multiplets[0].id.clone();
    assert_eq!(h.state().selected.as_ref(), Some(&m));
    push(&mut h, "Assign");
    assert_eq!(h.state().mode, Mode::Assign);
    let on_picture = |h: &Window, i: usize| {
        let g = &h.state().engine.scene;
        h.state().sketch.picture.unwrap().at(bondsmith_egui::structure::place(g, g.atoms[i].id).unwrap())
    };
    let p = on_picture(&h, 1);
    click(&mut h, p);
    assert_eq!(h.state().assigned(&m), "H2", "{}", h.state().message);
    let p = on_picture(&h, 0);
    click(&mut h, p);
    assert_eq!(h.state().assigned(&m), "H1, H2");
    click(&mut h, p);
    assert_eq!(h.state().assigned(&m), "H2");
    undo(&mut h);
    assert_eq!(h.state().assigned(&m), "H1, H2");

    let file = folder.0.join("one.chemz");
    h.state_mut().save_to(&file);
    h.state_mut().finish();
    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert_eq!(formula(&h), "C2H6O");
    let m = h.state().multiplets[0].id.clone();
    assert_eq!(h.state().assigned(&m), "H1, H2");
}

#[test]
fn a_structure_alone_is_saved_and_exported() {
    let folder = Folder::new("structure");
    let mut h = window();
    h.state_mut().sketch.typed = "aspirin".into();
    h.state_mut().draw_typed();
    for name in ["a.mol", "a.svg", "a.cdxml"] {
        h.state_mut().export_structure(&folder.0.join(name));
        assert_eq!(h.state().error, None, "{name}");
    }
    let file = folder.0.join("one.chemz");
    h.state_mut().save_to(&file);
    h.state_mut().finish();
    for from in [file, folder.0.join("a.mol")] {
        let mut h = window();
        h.state_mut().open_path(&from);
        h.state_mut().finish();
        h.run_steps(3);
        assert_eq!(h.state().error, None);
        assert_eq!(h.state().mode, Mode::Draw);
        assert_eq!(formula(&h), "C9H8O4");
    }
}

/// An LC-MS run with aspirin at 3 minutes and something else, much more of it, at 5.
fn write_mzml(path: &Path) {
    write_run(path, [181.049_5, 182.052_9], 0.0995);
}

/// A run with an ion and its first isotope at 3 minutes, and UV light at 254 nm with peaks at 3 and 5
/// minutes, whose areas are as 95 to 5.
fn write_run(path: &Path, ion: [f64; 2], isotope: f64) {
    use base64::Engine;
    use std::fmt::Write;
    let array = |values: &[f64], kind: &str| {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!(
            r#"<binaryDataArray encodedLength="{}"><cvParam cvRef="MS" accession="{kind}" name=""/>
            <cvParam cvRef="MS" accession="MS:1000523" name="64-bit float"/>
            <cvParam cvRef="MS" accession="MS:1000576" name="no compression"/><binary>{text}</binary></binaryDataArray>"#,
            text.len()
        )
    };
    let mut all = String::new();
    let count = 81;
    for i in 0..count {
        let t = f64::from(i) * 0.1;
        let bell = |at: f64| (-0.5 * ((t - at) / 0.2).powi(2)).exp();
        let (a, b) = (1e5 * bell(3.0), 1e6 * bell(5.0));
        let mut ions = [(ion[0], a + 1.0), (ion[1], isotope * a + 0.1), (285.1, b + 1.0)];
        ions.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (mz, heights) = (ions.map(|i| i.0), ions.map(|i| i.1));
        write!(
            all,
            r#"<spectrum index="{i}" id="scan={}" defaultArrayLength="3">
            <cvParam cvRef="MS" accession="MS:1000511" name="ms level" value="1"/>
            <cvParam cvRef="MS" accession="MS:1000130" name="positive scan"/>
            <cvParam cvRef="MS" accession="MS:1000127" name="centroid spectrum"/>
            <scanList count="1"><scan><cvParam cvRef="MS" accession="MS:1000016" name="scan start time"
            value="{t}" unitCvRef="UO" unitAccession="UO:0000031" unitName="minute"/></scan></scanList>
            <binaryDataArrayList count="2">{}{}</binaryDataArrayList></spectrum>"#,
            i + 1,
            array(&mz, "MS:1000514"),
            array(&heights, "MS:1000515"),
        )
        .unwrap();
    }
    let times: Vec<f64> = (0..801).map(|i| f64::from(i) * 0.01).collect();
    let bell = |t: f64, at: f64| (-0.5 * ((t - at) / 0.1).powi(2)).exp();
    let light: Vec<f64> = times.iter().map(|t| 950.0 * bell(*t, 3.0) + 50.0 * bell(*t, 5.0)).collect();
    let text = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><mzML xmlns="http://psi.hupo.org/ms/mzml" version="1.1.0">
        <run id="run"><spectrumList count="{count}">{all}</spectrumList>
        <chromatogramList count="1"><chromatogram index="0" id="UV 254" defaultArrayLength="{}">
        <cvParam cvRef="MS" accession="MS:1000812" name="absorption chromatogram"/>
        <binaryDataArrayList count="2">{}{}</binaryDataArrayList></chromatogram></chromatogramList></run></mzML>"#,
        light.len(),
        array(&times, "MS:1000595"),
        array(&light, "MS:1000515"),
    );
    std::fs::write(path, text).unwrap();
}

/// An LC-MS run, open in a window.
fn opened_run(folder: &Folder) -> Window {
    let file = folder.0.join("aspirin.mzML");
    write_mzml(&file);
    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    h
}

#[test]
fn a_run_shows_the_spectrum_at_the_time_that_is_clicked() {
    let folder = Folder::new("lcms");
    let mut h = opened_run(&folder);
    let (above, below) = h.state().run().unwrap().panes.unwrap();
    // It opens with the highest peak of the chromatogram.
    assert!((h.state().run().unwrap().seen.time.0 - 5.0).abs() < 1e-9);
    click(&mut h, pos2(above.x(3.02), above.rect.center().y));
    let seen = h.state().run().unwrap().seen.clone();
    assert!((seen.time.0 - 3.0).abs() < 1e-9, "{:?}", seen.time);
    assert!(seen.heights[0] > seen.heights[2]);
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert!((h.state().run().unwrap().seen.time.0 - 3.1).abs() < 1e-9);
    // Dragging zooms, and a double click shows all again.
    let all = h.state().run().unwrap().mz;
    let y = below.rect.center().y;
    drag(&mut h, pos2(below.x(180.0), y), pos2(below.x(184.0), y));
    let (lo, hi) = h.state().run().unwrap().mz;
    assert!((lo - 180.0).abs() < 0.3 && (hi - 184.0).abs() < 0.3, "{lo} {hi}");
    push(&mut h, "Whole");
    assert_eq!(h.state().run().unwrap().mz, all);
    // The mean over a peak.
    push(&mut h, "Average");
    drag(&mut h, pos2(above.x(2.55), y - 250.0), pos2(above.x(3.45), y - 250.0));
    let seen = h.state().run().unwrap().seen.clone();
    assert!((seen.time.0 - 2.55).abs() < 0.03 && (seen.time.1 - 3.45).abs() < 0.03, "{:?}", seen.time);
    assert!((seen.mz[0] - 181.0495).abs() < 1e-6);
}

#[test]
fn an_ion_is_extracted_and_a_formula_compared() {
    let folder = Folder::new("ions");
    let mut h = opened_run(&folder);
    let (above, below) = h.state().run().unwrap().panes.unwrap();
    click(&mut h, pos2(above.x(3.0), above.rect.center().y));
    push(&mut h, "Extract ion");
    click(&mut h, pos2(below.x(181.05), below.rect.center().y));
    h.state_mut().finish();
    h.run_steps(2);
    let run = h.state().run().unwrap();
    assert_eq!(run.ions.len(), 1);
    assert!((run.ions[0].trace.apex_rt_min.unwrap() - 3.0).abs() < 1e-9);

    for (formula, fits) in [("C9H8O4", true), ("C10H12O3", false)] {
        h.state_mut().ms.formula = formula.into();
        h.state_mut().check_formula();
        h.state_mut().finish();
        h.run_steps(2);
        assert_eq!(h.state().error, None);
        assert_eq!(h.state().run().unwrap().report.as_ref().unwrap().passed, fits, "{formula}");
    }
    // The structure fills in the formula and the ion.
    h.state_mut().sketch.typed = "aspirin".into();
    h.state_mut().draw_typed();
    h.state_mut().ms.formula.clear();
    h.state_mut().check_formula();
    h.state_mut().finish();
    assert!(h.state().run().unwrap().report.as_ref().unwrap().passed);
}

#[test]
fn runs_with_the_same_name_stay_apart_and_come_back_with_the_study() {
    let folder = Folder::new("runs");
    let mut h = opened_run(&folder);
    std::fs::create_dir(folder.0.join("b")).unwrap();
    let other = folder.0.join("b/other.mzML");
    write_mzml(&other);
    h.state_mut().open_path(&other);
    h.state_mut().open_path(&sample("bmse000001_1H"));
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert_eq!(h.state().spectra.len(), 3);
    assert_eq!(h.state().ms.runs.len(), 2);
    let file = folder.0.join("one.chemz");
    h.state_mut().save_to(&file);
    h.state_mut().finish();
    assert_eq!(h.state().error, None);
    // The study has the data itself, also after it was saved once more without the files.
    std::fs::remove_file(&other).unwrap();
    std::fs::remove_file(folder.0.join("aspirin.mzML")).unwrap();
    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().save_to(&file);
    h.state_mut().finish();
    assert_eq!(h.state().error, None);

    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().finish();
    let runs: Vec<String> =
        h.state().spectra.iter().filter(|s| s.dimension == "lcms").map(|s| s.id.clone()).collect();
    assert_eq!(runs.len(), 2);
    for id in runs {
        h.state_mut().select(&id);
        h.state_mut().finish();
        h.run_steps(3);
        assert_eq!(h.state().error, None);
        assert!(h.state().run().is_some(), "{id}");
    }
}

#[test]
fn keys_lead_to_every_workspace_and_home_leads_back() {
    let mut h = window();
    for (key, mode) in [(Key::Num2, Mode::Spectra), (Key::Num3, Mode::Assign), (Key::Num1, Mode::Draw)] {
        h.key_press_modifiers(Modifiers::COMMAND, key);
        h.run_steps(2);
        assert_eq!(h.state().mode, mode);
    }
    h.state_mut().go(Mode::Assign);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::H);
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Home);
    push(&mut h, "Blank Canvas");
    assert_eq!(h.state().mode, Mode::Assign);
}

#[test]
fn examples_open_beside_what_is_there() {
    let mut h = opened();
    let (first, id) = (h.state().study_name(), h.state().engine.active_file_id());
    for (example, mode) in [
        ("suzuki_scheme", Mode::Draw),
        ("paclitaxel_plate", Mode::Draw),
        ("phenylacetaldehyde_nmr", Mode::Spectra),
        ("ibuprofen_stereo", Mode::Draw),
    ] {
        h.state_mut().open_example(example);
        h.state_mut().finish();
        h.run_steps(3);
        assert_eq!(h.state().error, None, "{example}");
        assert_eq!(h.state().mode, mode, "{example}");
        assert!(h.state().has_structure(), "{example}");
    }
    assert_eq!(h.state().files.len(), 5);
    h.state_mut().pick_study(id);
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().study_name(), first);
    assert_eq!(h.state().spectra.len(), 1);
    assert!(h.state().one.is_some());
}

#[test]
fn compounds_are_made_named_copied_and_removed() {
    let mut h = window();
    h.state_mut().go(Mode::Draw);
    h.run_steps(2);
    push(&mut h, "Aspirin");
    assert_eq!(formula(&h), "C9H8O4");
    push(&mut h, "Caffeine");
    assert_eq!(formula(&h), "C8H10N4O2");
    let n = h.state().compounds.len();
    let aspirin = h.state().compounds.iter().find(|c| c.label == "Aspirin").unwrap().id.clone();
    h.state_mut().pick_compound(&aspirin);
    h.run_steps(2);
    assert_eq!(formula(&h), "C9H8O4");
    push(&mut h, "Duplicate Compound");
    assert_eq!(h.state().compounds.len(), n + 1);
    push(&mut h, "Remove Compound");
    assert_eq!(h.state().compounds.len(), n);
    undo(&mut h);
    assert_eq!(h.state().error, None);
}

#[test]
fn a_spectrum_stays_with_its_compound() {
    let mut h = opened();
    let (spectrum, first) = (h.state().current.clone(), h.state().engine.active_compound_id().to_owned());
    h.state_mut().zoom_to(8.0, 7.0);
    let view = h.state().view1;
    h.state_mut().new_compound();
    h.run_steps(3);
    assert!(h.state().current.is_none() && h.state().spectra.is_empty());
    h.state_mut().pick_compound(&first);
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().current, spectrum);
    assert_eq!(h.state().view1, view, "it is as it was left");
}

#[test]
fn closing_a_study_with_changes_asks_first() {
    let mut h = opened();
    assert!(h.state().files[0].dirty);
    push(&mut h, "Close Study");
    let id = h.state().engine.active_file_id();
    assert_eq!(h.state().leaving, Some(Leaving::Study(id)));
    push(&mut h, "Cancel");
    assert_eq!(h.state().leaving, None);
    assert_eq!(h.state().spectra.len(), 1);
}

#[test]
fn all_commands_are_found_by_typing() {
    let mut h = opened();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(Event::Text("assign".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Assign);
}

#[test]
fn a_name_is_inserted_from_anywhere() {
    let mut h = window();
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    h.run_steps(3);
    h.event(Event::Text("CCO".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!((h.state().mode, formula(&h).as_str()), (Mode::Draw, "C2H6O"), "{:?}", h.state().error);
}

#[test]
fn typed_commands_process_the_spectrum() {
    let mut h = opened();
    h.state_mut().command_line("lb 1.5; efp");
    h.state_mut().finish();
    h.run_steps(2);
    assert_eq!(h.state().error, None);
    assert!((h.state().one.as_ref().unwrap().lb_hz - 1.5).abs() < 1e-9);
    undo(&mut h);
    assert!((h.state().one.as_ref().unwrap().lb_hz - 1.5).abs() > 0.1);
    h.state_mut().command_line("nonsense");
    h.run_steps(2);
    assert!(h.state().error.is_some());
}

#[test]
fn proposed_pairs_are_accepted_in_one_step() {
    let mut h = window();
    h.state_mut().open_example("phenylacetaldehyde_nmr");
    h.state_mut().finish();
    h.state_mut().go(Mode::Assign);
    h.run_steps(3);
    push(&mut h, "Auto-Assign (Hungarian)");
    h.state_mut().finish();
    h.run_steps(3);
    let n = h.state().sketch.suggestions.len();
    assert!(n > 0, "{}", h.state().message);
    let before = h.state().links.len();
    push(&mut h, "Accept All");
    assert!(h.state().links.len() > before && h.state().sketch.suggestions.is_empty());
    undo(&mut h);
    assert_eq!(h.state().links.len(), before);
}

#[test]
fn a_band_is_armed_by_a_click_in_assign() {
    let mut h = opened();
    h.state_mut().analyze_all(None);
    h.state_mut().selected = None;
    h.state_mut().go(Mode::Assign);
    h.run_steps(3);
    let m = h.state().multiplets[0].clone();
    h.state_mut().zoom_to(m.ppm_high + 0.1, m.ppm_low - 0.1);
    h.run_steps(3);
    let p = at(&h, m.ppm_center, 0.3);
    click(&mut h, p);
    assert_eq!(h.state().selected, Some(m.id));
}

#[test]
fn arrows_and_captions_are_drawn_and_removed() {
    let mut h = window();
    push(&mut h, "Draw");
    push(&mut h, "Arrows");
    let middle = h.state().sketch.frame.unwrap().rect.center();
    drag(&mut h, middle, middle + vec2(120.0, 2.0));
    assert_eq!(h.state().engine.scene.arrows.len(), 1, "{:?}", h.state().error);
    push(&mut h, "Stamps");
    click(&mut h, middle - vec2(150.0, 0.0));
    assert_eq!(h.state().engine.scene.stamps.len(), 1);
    push(&mut h, "Text / Atom");
    h.state_mut().sketch.label = "reflux".into();
    push(&mut h, "Caption");
    click(&mut h, middle + vec2(0.0, 150.0));
    assert_eq!(h.state().engine.scene.text_boxes.len(), 1);
    undo(&mut h);
    assert!(h.state().engine.scene.text_boxes.is_empty());
    push(&mut h, "Eraser");
    let g = h.state().engine.scene.arrows[0].clone();
    let b = bondsmith_engine::scheme_ops::arrow_bbox(&g);
    #[allow(clippy::cast_possible_truncation)]
    let at = pos2(((b.min_x + b.max_x) / 2.0) as f32, -((b.min_y + b.max_y) / 2.0) as f32);
    let at = h.state().sketch.frame.unwrap().at(at);
    click(&mut h, at);
    assert!(h.state().engine.scene.arrows.is_empty());
}

#[test]
fn no_two_commands_have_the_same_key() {
    let mut all: Vec<String> = Do::ALL.iter().map(|d| d.keys()).filter(|k| !k.is_empty()).collect();
    all.extend(Tool::ONE.iter().map(|t| t.key().name().to_owned()));
    let n = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), n);
}

#[test]
fn a_long_title_does_not_widen_the_inspector() {
    let mut h = window();
    for name in ["bmse000001_1H", "bmse000001_13C"] {
        h.state_mut().open_path(&sample(name));
    }
    h.state_mut().finish();
    h.run_steps(5);
    let width = frame(&h).rect.width();
    h.run_steps(20);
    assert!((frame(&h).rect.width() - width).abs() < 1.0);
    // 1360, less the compounds, the inspector, and the margins.
    assert!(width > 800.0, "{width}");
}

#[test]
fn no_tool_stays_in_hand_unseen() {
    let mut h = opened();
    push(&mut h, "Integrate");
    push(&mut h, "Assign");
    assert_eq!(h.state().tool, Tool::Zoom);
    h.key_press(Key::P);
    h.run_steps(2);
    assert_eq!(h.state().tool, Tool::Zoom);
}

#[test]
fn the_dark_theme_changes_the_window_and_not_the_figures() {
    let folder = Folder::new("dark");
    let mut h = opened();
    let figures = |h: &mut Window, name: &str| {
        let (a, b) = (folder.0.join(format!("{name}.svg")), folder.0.join(format!("{name}-mol.svg")));
        h.state_mut().export_figure(&a);
        h.state_mut().finish();
        h.state_mut().export_structure(&b);
        (std::fs::read_to_string(a).unwrap(), std::fs::read_to_string(b).unwrap())
    };
    h.state_mut().sketch.typed = "CCO".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    let light = figures(&mut h, "light");
    push(&mut h, "Dark theme");
    assert!(h.ctx.style_of(h.ctx.theme()).visuals.dark_mode);
    assert!(figures(&mut h, "dark") == light, "figures are for paper");
    push(&mut h, "Light theme");
    assert!(!h.ctx.style_of(h.ctx.theme()).visuals.dark_mode);
    bondsmith_egui::theme::look(&h.ctx.clone(), false);
}

#[test]
fn a_copy_holds_all_formats_and_each_can_be_pasted() {
    use bondsmith_egui::{clip::Clip, select::CopyKind};
    let mut h = window();
    push(&mut h, "Draw");
    h.state_mut().sketch.typed = "CC(=O)Oc1ccccc1C(=O)O".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().copy_as(CopyKind::Office, &ctx);
    let Clip::Holding(all) = std::mem::take(&mut h.state_mut().clip) else { panic!("{:?}", h.state().error) };
    let names: Vec<&str> = all.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names[0], "application/vnd.bioforhumanity.chem+json");
    let place = |n: &str| names.iter().position(|m| *m == n).unwrap();
    assert!(place("image/svg+xml") < place("application/pdf"), "{names:?}");
    for (name, start) in [
        ("image/svg+xml", b"<".as_slice()),
        ("application/pdf", b"%PDF-1.4"),
        ("image/png", b"\x89PNG"),
        ("chemical/x-cdx", b"VjCD0100"),
        ("chemical/x-cdxml", b"<?xml"),
    ] {
        let f = all[place(name)].clone();
        assert!(f.1.starts_with(start), "{name}");
        // As if only this came from another program, into an empty compound.
        let mut h = window();
        push(&mut h, "Draw");
        h.state_mut().clip = Clip::Holding(vec![f]);
        event(&mut h, egui::Event::Paste(String::new()));
        assert_eq!(formula(&h), "C9H8O4", "{name}: {:?}", h.state().error);
    }
}

#[test]
fn supporting_information_is_checked_and_written() {
    use bondsmith_egui::report::Make;
    let folder = Folder::new("report");
    let mut h = opened();
    h.state_mut().sketch.typed = "O=CCc1ccccc1".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().run_command(Do::Supporting, &ctx);
    h.run_steps(3);
    assert!(shows(&h, "Supporting Information Compiler"));
    assert!(shows(&h, "1 blockers"), "no measured mass");

    // C8H8O + H is 121.0648.
    let id = h.state().engine.study_state("").active_id;
    h.state_mut().measured(&id, Some(121.0650));
    h.run_steps(2);
    assert!(shows(&h, "0 blockers"));
    let kept = h.state().engine.compound_characterization(&id).unwrap().clone();
    assert!(kept.hrms_verified && (kept.hrms_delta_ppm.unwrap() - 1.6).abs() < 0.6, "{kept:?}");
    h.state_mut().measured(&id, Some(121.0700));
    h.run_steps(2);
    assert!(shows(&h, "1 blockers"), "43 ppm off");
    h.state_mut().measured(&id, Some(121.0650));

    let pdf = folder.0.join("si.pdf");
    h.state_mut().report.as_mut().unwrap().title = "A test".into();
    h.state_mut().make_report(Make::Pdf, &pdf);
    h.state_mut().finish();
    let (ok, text) = h.state().report.as_ref().unwrap().result.clone().unwrap();
    assert!(ok, "{text}");
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-1.4"));
    let word = folder.0.join("si.docx");
    assert!(word.exists() && folder.0.join("si.nmredata.sdf").exists(), "{text}");

    // The texts again, in a copy of that Word file.
    let before = std::fs::read(&word).unwrap();
    h.state_mut().make_report(Make::Update, &word);
    h.state_mut().finish();
    let (ok, text) = h.state().report.as_ref().unwrap().result.clone().unwrap();
    assert!(ok, "{text}");
    assert!(folder.0.join("si-updated.docx").exists(), "{text}");
    assert!(std::fs::read(&word).unwrap() == before, "the original stays as it is");
}

#[test]
fn a_molecule_is_shown_turned_and_measured_in_3d() {
    use bondsmith_egui::view3d::Turn;
    let mut h = window();
    push(&mut h, "Draw");
    h.state_mut().sketch.typed = "CCO".into();
    h.state_mut().draw_typed();
    h.run_steps(3);
    push(&mut h, "3D");
    let solid = |h: &Window| h.state().solid.as_ref().unwrap().turn;
    let before: Turn = solid(&h);
    let stage = h.get_by_label("Molecule in 3D").rect();
    let corner = stage.min + vec2(12.0, 12.0);
    drag(&mut h, corner, corner + vec2(60.0, 20.0));
    assert!(solid(&h) != before, "turned");

    // The atom in front, and a carbon bound to it if it is a hydrogen: about 1.1 angstroms.
    let s = h.state().solid.as_ref().unwrap();
    assert_eq!(s.shapes[0].atoms.len(), 9);
    let (i, spot, _) = s.spots[0];
    h.hover_at(spot);
    click(&mut h, spot);
    assert_eq!(h.state().solid.as_ref().unwrap().picked, [i]);
    let s = h.state_mut().solid.as_mut().unwrap();
    s.picked.clear();
    s.pick(0);
    s.pick(1);
    let m = s.measured.clone().unwrap();
    assert!((m.value - 1.53).abs() < 0.06, "C to C: {}", m.value);
    s.pick(2);
    let m = s.measured.clone().unwrap();
    assert!((m.value - 109.5).abs() < 5.0, "C-C-O: {}", m.value);

    h.state_mut().find_conformers();
    h.state_mut().finish();
    h.run_steps(3);
    let s = h.state().solid.as_ref().unwrap();
    let found = s.found.as_ref().unwrap();
    let sum: f64 = found.conformers.iter().map(|c| c.boltzmann_weight).sum();
    assert!((sum - 1.0).abs() < 1e-6 && !found.noe_distances.is_empty());
    assert_eq!(s.shapes[0].xyz("ethanol").lines().count(), 11);
    assert_eq!(h.state().error, None);
}

/// A Bruker folder with a processed 1D spectrum: singlets of these areas, and when it was measured.
fn write_1d(dir: &Path, signals: &[(f64, f64)], date: u64) {
    let (n, sw, top) = (4096_usize, 10.0, 10.0);
    std::fs::create_dir_all(dir.join("pdata/1")).unwrap();
    std::fs::write(
        dir.join("acqus"),
        format!(
            "##TITLE= t\n##$TD= {}\n##$DTYPA= 0\n##$BYTORDA= 0\n##$NC= 0\n##$SW= {sw}\n##$SW_h= 5000.0\n\
             ##$SFO1= 500.0025\n##$BF1= 500.0\n##$O1= 2500.0\n##$NUC1= <1H>\n##$PULPROG= <zg30>\n\
             ##$SOLVENT= <CDCl3>\n##$DATE= {date}\n##END=\n",
            2 * n
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("pdata/1/procs"),
        format!(
            "##TITLE= t\n##$SI= {n}\n##$SF= 500.0\n##$OFFSET= {top}\n##$SW_p= 5000.0\n##$NC_proc= 0\n\
             ##$DTYPP= 0\n##$BYTORDP= 0\n##END=\n"
        ),
    )
    .unwrap();
    let half = 0.01;
    let value = |i: usize| {
        let ppm = top - sw * i as f64 / n as f64;
        let line = |&(at, area): &(f64, f64)| area * half / ((ppm - at).powi(2) + half * half);
        (signals.iter().map(line).sum::<f64>() * 1e4) as i32
    };
    let bytes: Vec<u8> = (0..n).flat_map(|i| value(i).to_le_bytes()).collect();
    std::fs::write(dir.join("pdata/1/1r"), bytes).unwrap();
}

#[test]
fn a_reaction_is_followed_through_its_spectra() {
    use bondsmith_egui::series::{Kind, Signal, Unit};
    let folder = Folder::new("series");
    let root = folder.0.join("reaction");
    // First order with k = 0.001 /s; the reactant has 3 hydrogens, the product 1.
    for i in 0..6_u64 {
        let left = (-0.001 * 300.0 * i as f64).exp();
        write_1d(
            &root.join(format!("{}", i + 1)),
            &[(7.2, 3.0 * left), (4.0, 1.0 - left)],
            1_700_000_000 + 300 * i,
        );
    }
    let mut h = window();
    h.state_mut().open_path(&root);
    h.run_steps(3);
    if h.state().choice.is_some() {
        h.key_press(Key::Enter);
        h.run_steps(3);
    }
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().spectra.len(), 6, "{:?}", h.state().error);
    push(&mut h, "Series & Kinetics...");
    push(&mut h, "From Files");

    // Marked with the mouse, over the signals.
    let plot = h.get_by_label("Spectra of the series").rect();
    let x = |ppm: f64| plot.left() + 8.0 + ((10.0 - ppm) / 10.0) as f32 * (plot.width() - 16.0);
    for ppm in [7.2, 4.0] {
        let y = plot.center().y;
        drag(&mut h, pos2(x(ppm + 0.5), y), pos2(x(ppm - 0.5), y));
    }
    let s = h.state_mut().series.as_mut().unwrap();
    assert!((s.signals[1].unwrap().high - 4.5).abs() < 0.05, "{:?}", s.signals);
    s.signals[0].as_mut().unwrap().count = 3;
    s.refit();
    assert!((s.points[5].0 - 25.0).abs() < 1e-6, "minutes, from the files");
    let (text, fit) = s.outcome().unwrap().unwrap();
    // The ends of the marked parts cut off a little of each line.
    let k: f64 = text.split_whitespace().nth(2).unwrap().parse().unwrap();
    assert!((k - 0.001).abs() < 1e-5 && text.contains("half-life 11.") && fit > 0.999, "{text} {fit}");
    assert_eq!(s.table().lines().count(), 8);

    // The same signal as an echo train: it falls with T2 = 1000 s.
    (s.kind, s.unit) = (Kind::T2, Unit::Minutes);
    s.signals[0] = Some(Signal { high: 7.7, low: 6.7, count: 1 });
    s.refit();
    let (text, fit) = s.outcome().unwrap().unwrap();
    assert!(text.contains("16.") && fit > 0.999, "{text} {fit}");
    h.run_steps(2);
    assert_eq!(h.state().error, None);
}

#[test]
fn a_folder_of_samples_is_seen_first_and_then_taken_in() {
    let folder = Folder::new("batch");
    let root = folder.0.join("plate");
    // Ethyl acetate is in A2, and A1 has a second spectrum.
    write_1d(&root.join("A1/10"), &[(7.2, 3.0)], 1_700_000_000);
    write_1d(&root.join("A1/11"), &[(7.2, 3.0)], 1_700_000_100);
    write_1d(&root.join("A2/10"), &[(6.5, 9.0), (4.12, 2.0), (2.05, 3.0), (1.26, 3.0)], 1_700_000_200);
    write_1d(&root.join("A3/10"), &[(5.0, 3.0)], 1_700_000_300);
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().run_command(Do::Batch, &ctx);
    h.state_mut().read_batch(&root);
    h.state_mut().finish();
    h.run_steps(3);
    assert!(h.state().spectra.is_empty(), "nothing is taken in yet");
    let before = h.state().compounds.len();
    let b = h.state_mut().batch.as_mut().unwrap();
    assert_eq!(b.samples.iter().map(|s| s.found.experiments.len()).collect::<Vec<_>>(), [2, 1, 1]);
    assert!(b.table().contains("A2\tCDCl3\t500.0\t1H\t") && b.table().contains("4.12"), "{}", b.table());
    b.samples[0].found.experiments[1].enabled = false;
    push(&mut h, "A3");
    push(&mut h, "Take In 2 Spectra of 2 Samples");
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert!(h.state().batch.is_none());
    let names: Vec<_> = h.state().compounds.iter().map(|c| c.label.clone()).collect();
    assert_eq!(names.len(), before + 2, "{names:?}");
    assert!(names.contains(&"A1".into()) && names.contains(&"A2".into()), "{names:?}");
    assert_eq!(h.state().spectra.len(), 1, "one for the compound on screen");
}

#[test]
fn of_three_isomers_the_right_one_comes_first() {
    use bondsmith_egui::case::Candidate;
    let mut h = window();
    h.state_mut().sketch.typed = "COc1cccc(Br)c1".into();
    h.state_mut().draw_typed();
    h.state_mut().open_case();
    h.run_steps(2);
    let c = h.state_mut().case.as_mut().unwrap();
    assert_eq!((c.candidates.len(), c.seen.formula.as_str(), c.seen.mass.as_str()), (2, "C7H7BrO", ""));
    c.candidates[0].name = "meta".into();
    c.candidates[1] = Candidate { name: "para".into(), smiles: "COc1ccc(Br)cc1".into() };
    c.candidates.push(Candidate { name: "ortho".into(), smiles: "COc1ccccc1Br".into() });
    c.candidates.push(Candidate { name: "other".into(), smiles: "COc1ccc(Cl)cc1".into() });
    // 4-Bromoanisole in CDCl3.
    c.seen.proton = "7.37, 6.78, 3.78".into();
    c.seen.carbon = "158.7, 132.2, 115.7, 112.8, 55.4".into();
    c.seen.hmbc = "3.78 / 158.7\n7.37 / 158.7\n6.78 / 112.8".into();
    // The buttons move down as the list grows.
    h.run_steps(3);
    push(&mut h, "Compare");
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    let r = h.state().case.as_ref().unwrap().report.as_ref().unwrap();
    let order: Vec<_> = r.ranked_candidates.iter().map(|c| c.label.as_str()).collect();
    assert_eq!((order[0], order[3]), ("para", "other"), "{order:?}");
    assert!(r.ranked_candidates[3].gate_report.failed_count > 0, "another formula");
    let before = h.state().compounds.len();
    // The last four are in the window, the others behind it.
    let all: Vec<_> = h.get_all_by_label("Draw").map(|n| n.rect().center()).collect();
    click(&mut h, all[all.len() - 4]);
    h.run_steps(3);
    assert!(h.state().case.is_none());
    assert_eq!(h.state().compounds.len(), before + 1);
    assert_eq!(h.state().engine.properties.label, "para");
}

#[test]
fn amounts_follow_from_the_scheme_and_stay_when_closed() {
    use bondsmith_egui::amounts::Form;
    let mut h = window();
    h.state_mut().act(|e| e.load_smiles("OB(O)c1ccccc1"));
    h.state_mut().open_amounts();
    h.run_steps(2);
    let a = h.state_mut().amounts.as_mut().unwrap();
    assert_eq!((a.lines.len(), a.lines[0].row.formula.as_str()), (1, "C6H7BO2"));
    a.add("Et3N").unwrap();
    a.add("C2H6O").unwrap();
    assert!(a.add("no such thing").is_err());
    a.scale = 2.0;
    a.lines[1].row.equivalents = 1.5;
    (a.lines[1].form, a.lines[1].value) = (Form::Liquid, 0.726);
    (a.lines[2].form, a.lines[2].value) = (Form::Molar, 0.5);
    a.strength = 0.1;
    let t = a.table();
    let rows = &t.table.rows;
    assert!((rows[0].mass_mg - 2.0 * 121.93).abs() < 0.1, "{}", rows[0].mass_mg);
    // 3 mmol of 101.19 g/mol at 0.726 g/mL.
    assert!((rows[1].volume_ul.unwrap() - 418.1).abs() < 0.5, "{:?}", rows[1].volume_ul);
    assert!((rows[2].volume_ul.unwrap() - 4000.0).abs() < 1e-6);
    assert!((t.solvent_volume_ml.unwrap() - 20.0).abs() < 1e-6);
    h.run_steps(3);
    push(&mut h, "Close");
    h.run_steps(2);
    assert!(h.state().amounts.is_none());
    h.state_mut().open_amounts();
    assert_eq!(h.state().amounts.as_ref().unwrap().lines.len(), 3, "as it was left");
    assert_eq!(h.state().error, None);
}

#[test]
fn the_excess_of_one_enantiomer_is_found() {
    use bondsmith_egui::lcms::Base;
    let folder = Folder::new("chiral");
    let mut h = opened_run(&folder);
    let id = h.state().current.clone().unwrap();
    assert_eq!(h.state().run().unwrap().summary.uv_dad_traces.len(), 1);
    h.state_mut().ms.runs.get_mut(&id).unwrap().base = Base::Light(0);
    h.state_mut().excess();
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    let r = h.state().run().unwrap().found.excess.clone().unwrap();
    assert!((r.ee_pct - 90.0).abs() < 0.5, "{}", r.ee_pct);
    assert!((r.enantiomer_1_rt_min.unwrap() - 3.0).abs() < 0.02);
    // There are no UV spectra in it, and that is said.
    h.state_mut().purity();
    h.state_mut().finish();
    assert!(
        h.state().error.as_ref().is_some_and(|e| e.starts_with("The UV spectra")),
        "{:?}",
        h.state().error
    );
}

#[test]
fn an_adduct_is_calculated_and_found_in_a_run() {
    let folder = Folder::new("adducts");
    // Glutathione with acrolein, C13H21N3O7S.
    let file = folder.0.join("gsh.mzML");
    write_run(&file, [364.117_3, 365.120_3], 0.167);
    let mut h = window();
    h.state_mut().open_path(&file);
    h.state_mut().finish();
    h.state_mut().open_adducts();
    h.run_steps(3);
    let a = h.state_mut().adducts.as_mut().unwrap();
    // Formulas of one's own.
    (a.site, a.agent) = (usize::MAX, usize::MAX);
    (a.site_formula, a.agent_formula) = ("C10H17N3O6S".into(), "C3H4O".into());
    a.make();
    let m = a.made.clone().unwrap().unwrap();
    assert_eq!(m.adduct_formula_hill, "C13H21N3O7S");
    assert!((m.charge_envelopes[0].exact_mz - 364.1173).abs() < 2e-4, "{}", m.charge_envelopes[0].exact_mz);
    h.state_mut().screen();
    h.state_mut().finish();
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    let r = h.state().adducts.as_ref().unwrap().report.clone().unwrap();
    assert_eq!(r.hits.len(), 1, "{r:?}");
    assert!((r.hits[0].apex_rt_min - 3.0).abs() < 1e-9);
    push(&mut h, "Show");
    h.state_mut().finish();
    h.run_steps(2);
    assert!(h.state().adducts.is_none());
    assert_eq!(h.state().run().unwrap().ions.len(), 1);
}

#[test]
fn conditions_are_found_without_the_internet_and_weighed_out() {
    use bondsmith_egui::lookup::{About, Answer, Reach};
    let mut h = window();
    let ctx = h.ctx.clone();
    h.state_mut().open_lookup(About::Reaction);
    let l = h.state_mut().lookup.as_mut().unwrap();
    assert_eq!(l.reach, Reach::Here);
    l.reaction = "suzuki".into();
    l.search(&ctx);
    l.finish();
    h.run_steps(3);
    let Some(Ok(Answer::Reaction(r))) = &h.state().lookup.as_ref().unwrap().answer else {
        panic!("{:?}", h.state().lookup)
    };
    assert!(r.clusters.iter().all(|c| c.transformation_class == "suzuki_miyaura"));
    assert!(r.federated_audit.as_ref().is_none_or(|a| !a.live_queried));
    // A cluster whose base is named, not the "Standard" that stands for any base.
    let known = |c: &bondsmith_lookup::TransformationClusterCard| {
        c.stoichiometry_payload.base.as_ref().is_some_and(|b| b.name == "K3PO4")
    };
    let which = r.clusters.iter().position(known).expect("a cluster with a named base");
    let wanted = r.clusters[which].stoichiometry_payload.base.clone().unwrap();
    h.get_all_by_label("To Amounts").nth(which).unwrap().click();
    h.run_steps(3);
    assert!(h.state().lookup.is_none());
    let a = h.state().amounts.as_ref().unwrap();
    let line = a.lines.iter().find(|l| l.row.name == wanted.name);
    assert!(line.is_some_and(|l| Some(l.row.equivalents) == wanted.equiv), "{:?}", h.state().message);
    assert!(!a.lines.iter().any(|l| l.row.name == "Standard"));
}

#[test]
fn a_compound_is_looked_up_and_its_shifts_drawn() {
    use bondsmith_egui::lookup::{About, Answer, drawn_reaction};
    let mut h = window();
    let ctx = h.ctx.clone();
    for (text, known) in [("aspirin", true), ("CCCCC(F)C(Br)C#CC1CC1", false)] {
        h.state_mut().open_lookup(About::Compound);
        let l = h.state_mut().lookup.as_mut().unwrap();
        l.compound = text.into();
        l.search(&ctx);
        l.finish();
        h.run_steps(2);
        let Some(Ok(Answer::Compound(c))) = &h.state().lookup.as_ref().unwrap().answer else {
            panic!("{:?}", h.state().lookup)
        };
        assert_eq!(c.exact_match, known, "{text}");
    }
    h.state_mut().open_path(&sample("bmse000001_1H"));
    h.state_mut().finish();
    h.state_mut().open_lookup(About::Shifts);
    let l = h.state_mut().lookup.as_mut().unwrap();
    l.compound = "aspirin".into();
    l.search(&ctx);
    l.finish();
    h.run_steps(3);
    h.get_all_by_label("Show on Spectrum").next().unwrap().click();
    h.run_steps(3);
    assert!(h.state().lookup.is_none());
    let name = h.state().reference.as_ref().unwrap().compound_name.to_lowercase();
    assert!(name.contains("aspirin"), "{name}");
    // No arrow, no reaction.
    assert_eq!(drawn_reaction(&h.state().engine.scene), None);
}

/// A window whose copilot asks this stand-in, with a folder of its own for the tools.
fn with_copilot(server: &stand_in::StandIn, folder: &Folder) -> Window {
    let mut h = window();
    let c = &mut h.state_mut().copilot;
    c.settings.active_provider = bondsmith_ai::ProviderKind::OllamaLocal;
    c.settings.ollama_base_url = server.url.clone();
    c.folder = Some(folder.0.clone());
    h.state_mut().sketch.typed = "CCO".into();
    h.state_mut().insert_typed(true);
    h.state_mut().open_copilot(false);
    h.run_steps(3);
    h
}

fn until_answered(h: &mut Window) {
    for _ in 0..1000 {
        h.run_steps(1);
        if h.state().copilot.busy().is_none() {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("no answer: {:?}", h.state().copilot);
}

fn adds_benzene() -> serde_json::Value {
    serde_json::json!({ "content": "", "tool_calls": [
        { "function": { "name": "add_molecule_to_canvas", "arguments": { "smiles": "c1ccccc1" } } }
    ] })
}

fn says(text: &str) -> serde_json::Value {
    serde_json::json!({ "content": text })
}

#[test]
fn the_copilot_draws_and_it_is_one_step_to_undo() {
    use bondsmith_egui::copilot::Who;
    let folder = Folder::new("copilot-draws");
    let thinks = serde_json::json!({ "thinking": "A ring of six.", "content": "" });
    let answers =
        vec![vec![thinks, adds_benzene()], vec![says("Benzene is beside it: see "), says("[a_1].")]];
    let server = stand_in::StandIn::new(answers, false);
    let mut h = with_copilot(&server, &folder);
    let (file, before) = (h.state().file_id(), h.state().engine.scene.clone());
    h.event(Event::Text("Add benzene".into()));
    h.run_steps(2);
    assert_eq!(h.state().copilot.draft, "Add benzene");
    h.key_press(Key::Enter);
    until_answered(&mut h);

    let asked = server.asked();
    let all = asked["messages"].to_string();
    assert!(all.contains("Add benzene") && all.contains("Live Canvas Atom Topology"), "{all}");
    assert!(!all.contains(folder.0.to_str().unwrap()), "where things are is not sent: {all}");
    let chat = h.state().copilot.chat(file);
    assert_eq!((chat.len(), chat[1].who), (2, Who::Assistant), "{chat:?}");
    assert_eq!(chat[1].thought, "A ring of six.");
    assert!(chat[1].tools.iter().all(|t| t.ok == Some(true)) && chat[1].tools.len() == 1, "{chat:?}");
    assert_eq!(h.state().engine.scene.atoms.len(), before.atoms.len() + 6);

    push(&mut h, "Undo AI Edit");
    assert_eq!(h.state().engine.scene, before);
    assert!(!shows(&h, "Undo AI Edit"), "only the last step can be taken back");

    // What is cited can be clicked.
    push(&mut h, "a_1");
    assert_eq!(h.state().mode, Mode::Draw);
    assert_eq!(h.state().sketch.selection.what.atoms.len(), 1);
}

#[test]
fn the_copilot_does_not_draw_over_what_changed_meanwhile() {
    let folder = Folder::new("copilot-held");
    let server = stand_in::StandIn::new(vec![vec![adds_benzene()], vec![says("Done.")]], true);
    let mut h = with_copilot(&server, &folder);
    h.state_mut().send("Add benzene", false);
    server.asked();
    h.state_mut().sketch.typed = "CCCCCCC".into();
    h.state_mut().insert_typed(true);
    let mine = h.state().engine.scene.clone();
    server.go();
    server.go();
    until_answered(&mut h);
    assert_eq!(h.state().engine.scene, mine);
    let note = h.state().copilot.chat(h.state().file_id())[1].note.clone();
    assert!(note.contains("You changed the drawing"), "{note}");
    push(&mut h, "Put It In Anyway");
    assert_eq!(h.state().engine.scene.atoms.len(), 3 + 6);
    undo(&mut h);
    assert_eq!(h.state().engine.scene, mine);
}

#[test]
fn an_answer_can_be_stopped_and_the_next_question_works() {
    let folder = Folder::new("copilot-stop");
    let server = stand_in::StandIn::new(vec![vec![adds_benzene()], vec![says("Second.")]], true);
    let mut h = with_copilot(&server, &folder);
    let before = h.state().engine.scene.clone();
    h.state_mut().send("First", false);
    server.asked();
    h.run_steps(2);
    push(&mut h, "Stop");
    assert!(h.state().copilot.busy().is_none());
    server.go();
    h.state_mut().send("Next", false);
    server.asked();
    server.go();
    until_answered(&mut h);
    let chat = h.state().copilot.chat(h.state().file_id());
    let texts: Vec<_> = chat.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["First", "(stopped)", "Next", "Second."]);
    assert_eq!(h.state().engine.scene, before, "an answer that was stopped draws nothing");
}

#[test]
fn a_provider_that_cannot_be_reached_says_so() {
    let folder = Folder::new("copilot-away");
    let server = stand_in::StandIn::new(Vec::new(), false);
    let mut h = with_copilot(&server, &folder);
    h.state_mut().copilot.settings.ollama_base_url = "http://127.0.0.1:9".into();
    h.state_mut().send("Hello", false);
    until_answered(&mut h);
    let chat = h.state().copilot.chat(h.state().file_id());
    assert_eq!(chat[1].who, bondsmith_egui::copilot::Who::Error, "{chat:?}");
    assert!(!chat[1].text.is_empty());
}

#[test]
fn the_copilot_beside_the_drawing_gets_what_structure_check_found() {
    let folder = Folder::new("copilot-check");
    let server = stand_in::StandIn::new(vec![vec![says("Looks **fine**.")]], false);
    let mut h = with_copilot(&server, &folder);
    h.state_mut().go(Mode::Draw);
    h.run_steps(3);
    push(&mut h, "Ask AI");
    until_answered(&mut h);
    assert!(h.state().copilot.beside && h.state().mode == Mode::Draw);
    let all = server.asked()["messages"].to_string();
    assert!(all.contains("Review the active BondSmith structure") && all.contains("C2H6O"), "{all}");
    // Keys: closed, and there again.
    let keys = Modifiers::COMMAND | Modifiers::SHIFT;
    for there in [false, true] {
        h.key_press_modifiers(keys, Key::I);
        h.run_steps(3);
        assert_eq!(h.state().copilot.beside, there);
    }
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num5);
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Ai);
}

#[test]
fn providers_are_set_up_and_kept_in_the_file() {
    use bondsmith_ai::ProviderKind;
    use bondsmith_egui::copilot::Page;
    let folder = Folder::new("copilot-settings");
    let file = folder.0.join("ai-settings.json");
    let mut h = window();
    h.state_mut().open_copilot(false);
    let c = &mut h.state_mut().copilot;
    // Only now, so that this computer is not searched for providers.
    c.home = Some(file.clone());
    c.page = Page::Providers;
    c.fill(ProviderKind::AnthropicApi);
    c.form.key = "sk-ant-test-0123456789abcdef".into();
    c.form.model = "claude-sonnet-5-5".into();
    c.save_form(false).unwrap();
    let saved = bondsmith_ai::load_settings(&file).unwrap();
    assert_eq!(
        (saved.active_provider, saved.anthropic_model.as_str()),
        (ProviderKind::AnthropicApi, "claude-sonnet-5-5")
    );
    h.run_steps(3);
    let c = &mut h.state_mut().copilot;
    let shown = c.key(ProviderKind::AnthropicApi).unwrap();
    assert!(!shown.contains("0123456789") && c.form.key.is_empty(), "{shown}");
    // An empty field keeps the key. Only clearing it takes it away.
    c.save_form(false).unwrap();
    assert!(bondsmith_ai::load_settings(&file).unwrap().anthropic_api_key.is_some());
    c.save_form(true).unwrap();
    assert!(bondsmith_ai::load_settings(&file).unwrap().anthropic_api_key.is_none());
    // A file that cannot be read is not written over.
    std::fs::write(&file, "{ not json").unwrap();
    assert!(c.save_form(false).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
}

#[test]
fn a_chat_is_summed_up_and_goes_on() {
    let folder = Folder::new("copilot-compact");
    let answers = (1..=5).map(|i| vec![says(&format!("Answer {i}."))]).collect();
    let server = stand_in::StandIn::new(answers, false);
    let mut h = with_copilot(&server, &folder);
    for i in 1..=4 {
        h.state_mut().send(&format!("Question {i}"), false);
        until_answered(&mut h);
        server.asked();
    }
    h.state_mut().send("/compact the pKa matters", false);
    h.run_steps(3);
    let chat = h.state().copilot.chat(h.state().file_id());
    assert!(chat[0].hidden && chat[1].badge.starts_with("Compacted"), "{chat:?}");
    assert!(chat.len() < 8);
    h.state_mut().send("And now?", false);
    until_answered(&mut h);
    let all = server.asked()["messages"].to_string();
    assert!(
        all.contains("Handoff Capsule") && all.contains("pKa matters") && all.contains("And now?"),
        "{all}"
    );
}

#[test]
fn a_picture_goes_along() {
    let folder = Folder::new("copilot-picture");
    let server = stand_in::StandIn::new(vec![vec![says("A ring.")]], false);
    let mut h = with_copilot(&server, &folder);
    let png = include_bytes!("../assets/icon.png").to_vec();
    h.state_mut().clip = bondsmith_egui::clip::Clip::Holding(vec![("image/png".into(), png)]);
    // egui tells nothing of a paste without text: only V comes up.
    h.event(Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    });
    h.run_steps(3);
    assert!(shows(&h, "Pasted picture"), "{:?}", h.state().error);
    push(&mut h, "Send");
    until_answered(&mut h);
    let asked = server.asked();
    let last = asked["messages"].as_array().unwrap().last().unwrap().clone();
    assert!(last["images"][0].as_str().unwrap().len() > 100, "{last}");
    assert!(last["content"].as_str().unwrap().contains("Transcribe"), "{last}");
    assert!(h.state().copilot.pictures.is_empty());
}

#[test]
fn a_chat_comes_back_with_its_study() {
    #[derive(Default)]
    struct Store(std::collections::BTreeMap<String, String>);
    impl eframe::Storage for Store {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }
    let folder = Folder::new("copilot-kept");
    let server = stand_in::StandIn::new(vec![vec![says("It is ethanol.")]], false);
    let mut h = with_copilot(&server, &folder);
    let study = folder.0.join("mine.chemz");
    h.state_mut().save_to(&study);
    h.state_mut().finish();
    h.state_mut().send("What is it?", false);
    until_answered(&mut h);
    let mut store = Store::default();
    eframe::App::save(h.state_mut(), &mut store);

    let mut h = window();
    h.state_mut().remember(Some(&store));
    h.state_mut().open_path(&study);
    h.state_mut().finish();
    h.run_steps(3);
    let file = h.state().file_id();
    let texts: Vec<_> = h.state().copilot.chat(file).iter().map(|s| s.text.clone()).collect();
    assert_eq!(texts, ["What is it?", "It is ethanol."]);
    // Cleared is cleared, also in what is kept.
    h.state_mut().copilot.clear(file);
    h.run_steps(3);
    assert!(h.state().copilot.chat(file).is_empty());
    eframe::App::save(h.state_mut(), &mut store);
    assert!(!store.0.values().any(|v| v.contains("ethanol")));
}

#[test]
fn the_copilot_beside_the_drawing_keeps_its_width() {
    use bondsmith_egui::copilot::Page;
    let folder = Folder::new("copilot-width");
    let long =
        "A long answer with `code_that_goes_on_and_on` and [a_1], which has to go over several lines. ";
    let wide = format!(
        "{}\n\n```\n{}\n```\n\n| a | b |\n|---|---|\n| {} | 2 |",
        long.repeat(4),
        "x".repeat(300),
        "y ".repeat(200)
    );
    let server = stand_in::StandIn::new(vec![vec![says(&wide)]], false);
    let mut h = with_copilot(&server, &folder);
    h.state_mut().go(Mode::Draw);
    h.state_mut().open_copilot(true);
    h.state_mut().send(&long.repeat(3), false);
    until_answered(&mut h);
    let kind = bondsmith_ai::ProviderKind::ClaudeCli;
    for (page, switching, label) in [
        (Page::Assistant, None, "Review Structure & Warnings"),
        (Page::Assistant, Some(kind), "Compact"),
        (Page::Providers, None, "Test Connection"),
    ] {
        (h.state_mut().copilot.page, h.state_mut().copilot.switching) = (page, switching);
        h.run_steps(20);
        let (heading, close) = (h.get_by_label("AI & MCP").rect(), h.get_by_label("Close AI panel").rect());
        assert!(close.right() < 1360.0 && close.right() - heading.left() < 410.0, "{heading} {close}");
        let r = h.get_by_label(label).rect();
        assert!(r.left() >= heading.left() && r.right() < 1360.0, "{label}: {r}");
    }
}
