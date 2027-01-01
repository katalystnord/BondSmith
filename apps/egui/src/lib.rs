//! BondSmith's spectra in a native window.
//!
//! All chemistry and signal processing is in `bondsmith-engine` and `nmr-dsp`. This crate shows
//! their results and turns what the mouse does into calls to them.

pub mod app;
pub mod panels;
pub mod scale;
pub mod theme;
pub mod view1d;
pub mod view2d;
