//! The real window, driven with the mouse and keys but without a screen.

use std::path::{Path, PathBuf};

use bondsmith_egui::app::{BondSmith, Tool};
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

fn push(h: &mut Window, label: &str) {
    // A tool can have the name of a panel; the toolbar comes first.
    h.get_all_by_label(label).next().expect(label).click();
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
    let h = window();
    h.get_by_label("Drop a spectrum here");
    h.get_by_label("Open Folder...");
    // Tools are for a spectrum.
    assert!(h.query_by_label("Phase").is_none());
}

#[test]
fn a_file_that_is_not_a_spectrum_says_so() {
    let mut h = window();
    h.state_mut().open_path(Path::new(env!("CARGO_MANIFEST_DIR")));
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
    push(&mut h, "Peaks");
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
    let (a, b) = (pos2(f.x(7.6), f.rect.top() + 60.0), pos2(f.x(7.2), f.rect.center().y - 100.0));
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
    push(&mut h, "Undo");
    push(&mut h, "Undo");
    let back = bondsmith_egui::view1d::phase_now(h.state());
    assert!((back.0 - before.0).abs() < 1e-6 && (back.1 - before.1).abs() < 1e-6, "{back:?}");
}

#[test]
fn integrals_are_made_changed_and_set_by_hand() {
    let mut h = opened();
    push(&mut h, "Integrals");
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
    push(&mut h, "Multiplets");
    let (a, b) = (at(&h, 5.35, 0.6), at(&h, 5.15, 0.6));
    drag(&mut h, a, b);
    assert_eq!(h.state().multiplets.len(), 1);
    assert_eq!(h.state().selected.as_ref(), Some(&h.state().multiplets[0].id));
    push(&mut h, "Undo");
    assert!(h.state().multiplets.is_empty());
}

#[test]
fn referencing_moves_the_spectrum_and_the_view() {
    let mut h = opened();
    let before = h.state().tallest;
    push(&mut h, "Reference");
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
    h.run_steps(3);
    assert!(h.query_by_label("7 spectra found").is_some());
    push(&mut h, "None");
    assert!(h.get_by_label("Open 0").accesskit_node().is_disabled());
    push(&mut h, "All");
    push(&mut h, "Open 7");
    assert_eq!(h.state().spectra.len(), 7);
    assert_eq!(h.state().error, None);
    // Each is as it was left.
    let (a, b) = (at(&h, 8.0, 0.5), at(&h, 7.0, 0.5));
    drag(&mut h, a, b);
    let (left, first) = (h.state().view1, h.state().current.clone().unwrap());
    let other = h.state().spectra.iter().find(|s| s.id != first).unwrap().id.clone();
    h.state_mut().select(&other);
    h.run_steps(2);
    assert_ne!(h.state().view1, left);
    h.state_mut().select(&first);
    h.run_steps(2);
    assert_eq!(h.state().view1, left);
}

#[test]
fn a_2d_spectrum_keeps_its_phase_and_peaks_in_a_study() {
    let folder = Folder::new("study");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    assert!(h.state().two);
    // The peak, at 5 + 2 ppm and 20 ppm.
    push(&mut h, "Peaks");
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
    h.run_steps(2);
    assert_eq!(h.state_mut().session2().unwrap().cross_peaks.len(), 1, "peaks stay");

    let file = folder.0.join("one.chemz");
    h.state_mut().save_to(&file);
    assert_eq!(h.state().error, None);
    // The study has to hold all it needs.
    std::fs::remove_dir_all(folder.0.join("7")).unwrap();
    let mut h = window();
    h.state_mut().open_path(&file);
    h.run_steps(3);
    assert_eq!(h.state().error, None);
    let s = h.state_mut().session2().expect("the 2D spectrum is there");
    assert!((s.recipe.f2_ph0_deg - 33.0).abs() < 1e-9);
    assert_eq!(s.cross_peaks, peaks);
}

#[test]
fn undo_in_2d() {
    let folder = Folder::new("undo");
    write_2d(&folder.0.join("7"));
    let mut h = window();
    h.state_mut().open_path(&folder.0.join("7"));
    h.run_steps(3);
    push(&mut h, "Peaks");
    let p = h.state().contours.frame.unwrap().at(7.0, 20.0);
    click(&mut h, p);
    push(&mut h, "Undo");
    assert!(h.state_mut().session2().unwrap().cross_peaks.is_empty());
    push(&mut h, "Redo");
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
