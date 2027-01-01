# BondSmith spectra, in Rust and egui

An experiment: BondSmith's NMR part as one native program, with no web view and no TypeScript.
It calls `bondsmith-engine` and `nmr-dsp` directly.

![A proton spectrum with its multiplets](docs/proton.png)

## Run it

    cargo run --release -p bondsmith-egui -- FOLDER_OR_FILE...

Without a file it starts empty: drop a spectrum on the window, or use the buttons. It needs the
Rust version of the workspace.

## What it does

- **Opens** everything the engine reads: Bruker folders and zips of them, JCAMP-DX, Varian, JEOL,
  NMRPipe and Magritek data, and BondSmith studies (`.chemz`).
- **1D**: phase (by hand with a pivot, or automatic), baseline (automatic or by points),
  referencing, window functions, zero filling, linear prediction, peaks, integrals, multiplets,
  line fitting, known impurities, purity by internal standard, text for the experimental part.
- **2D**: contours, projections from the 1D spectra of the study, phase, window functions, size,
  linear prediction, cleaning, cross peaks.
- **Several spectra** overlaid or stacked, SVG and PDF figures of what is on screen, undo.

The line below the spectrum says what the mouse does with the tool in hand.

## What it does not do yet

- Draw structures, or assign signals to atoms. The engine can; this window has no canvas for it.
- LC-MS, pseudo-2D fitting, or the other parts of the BondSmith desktop program.
- Work on a second thread. Large 2D data stops the window while it is processed.

## Tests

`tests/window.rs` drives the real window with the mouse, without a screen.
`examples/screenshots.rs` draws it with different things open, to look at after a change:

    cargo test -p bondsmith-egui
    cargo run -p bondsmith-egui --example screenshots -- OUTFOLDER [FILE...]
