//! BondSmith's spectra in a native window.
//!
//! All chemistry and signal processing is in `bondsmith-engine` and `nmr-dsp`. This crate shows
//! their results and turns what the mouse does into calls to them.

pub mod adducts;
pub mod amounts;
pub mod app;
pub mod batch;
pub mod case;
pub mod chiral;
pub mod clip;
pub mod copilot;
pub mod copilot_view;
pub mod home;
pub mod icons;
pub mod lcms;
pub mod lookup;
pub mod models;
pub mod panels;
pub mod prose;
pub mod report;
pub mod scale;
pub mod select;
pub mod series;
pub mod sheet;
pub mod shell;
pub mod spectra;
pub mod structure;
pub mod theme;
pub mod view1d;
pub mod view2d;
pub mod view3d;
pub mod work;
