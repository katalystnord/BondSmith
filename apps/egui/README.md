# BondSmith spectra, in Rust and egui

An experiment: BondSmith's spectra and structures in one native program, with no web view and no TypeScript.
It calls `bondsmith-engine` and `nmr-dsp` directly.

![A proton spectrum with its multiplets](docs/proton.png)

## Run it

    cargo run --release -p bondsmith-egui -- FOLDER_OR_FILE...

Without a file it starts empty: drop a spectrum on the window, or use the buttons. It needs the
Rust version of the workspace.

## What it does

- **Opens** everything the engine reads: Bruker folders and zips of them, JCAMP-DX, Varian, JEOL,
  NMRPipe and Magritek data, LC-MS runs as mzML, structures as MDL Molfile, SDF, CDX and CDXML,
  and BondSmith studies (`.chemz`).
- **1D**: phase (by hand with a pivot, or automatic), baseline (automatic or by points),
  referencing, window functions, zero filling, linear prediction, peaks, integrals, multiplets,
  line fitting, known impurities, purity by internal standard, text for the experimental part.
- **2D**: contours, projections from the 1D spectra of the study, phase, window functions, size,
  linear prediction, cleaning, cross peaks.
- **Structures**: drawn by hand, or from a name or SMILES; formula and masses; export.
- **Assignment**: pick a signal, click its atoms. Suggestions come from estimated shifts, and are
  a place to start, not a proof.
- **LC-MS**: total ion, base peak and UV chromatograms, the spectrum at any time or the mean over a
  peak, chromatograms of single ions, MS/MS scans, and a comparison of the isotopes of a formula
  with what was measured.
- **Several spectra** overlaid or stacked, SVG and PDF figures of what is on screen, undo.

The line below the spectrum says what the mouse does with the tool in hand.

![The signals of 1,3-diaminopropane assigned to its atoms](docs/assign.png)

![An LC-MS run, made up for this picture, with the isotopes of aspirin](docs/lcms.png)

Opening, saving and 2D processing run beside the window, which goes on answering.

In D2O and deuterated methanol, hydrogens on N, O and S are exchanged and give no signal. They are
left out of integrals and suggestions there.

## What it does not do yet

- Draw the configuration of every SMILES or name when RDKit is not there. It says how many
  stereocenters or double bonds it left open; wedges can be added by hand.
- Select several atoms at once, reaction schemes, or several compounds in one study.
- Keep LC-MS files of more than 64 MB in a study, or the ion chromatograms that were extracted.
- Assign the cross peaks of 2D spectra, pseudo-2D fitting, or the other parts of the BondSmith
  desktop program.

## Tests

`tests/window.rs` drives the real window with the mouse, without a screen.
`examples/screenshots.rs` draws it with different things open, to look at after a change:

    cargo test -p bondsmith-egui
    cargo run -p bondsmith-egui --example screenshots -- OUTFOLDER [FILE...]
