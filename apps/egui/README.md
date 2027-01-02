# BondSmith's window, in Rust and egui

An experiment: the window of BondSmith's desktop program rebuilt as one native program, with no web
view and no TypeScript. It calls `bondsmith-engine` and `nmr-dsp` directly. Layout, colors, names,
icons and keys follow the desktop program (`apps/desktop`) as closely as possible, so that someone
who knows that one knows this one.

![Home](docs/home.png)

![A proton spectrum with its multiplets](docs/proton.png)

## Run it

    cargo run --release -p bondsmith-egui -- FOLDER_OR_FILE...

Without a file it starts empty: drop a spectrum on the window, or use the buttons. It needs the
Rust version of the workspace.

## Packages for Linux

    apps/egui/packaging/make-packages.sh

makes a `.deb` and an AppImage in `dist/`, for x86-64 systems from Ubuntu 22.04 and Debian 12 on. It
needs Docker. They include RDKit as BondSmith's own release has it, and can be installed beside
BondSmith itself.

## What it does

- **Workspaces** as in the desktop program: Home, Draw, Spectra, Assign (Ctrl+1 to 3) and AI (Ctrl+5), with the
  compounds at the left and the inspector at the right. Several studies can be open, each with
  several compounds. All commands are in the menus, and can be found by typing (Ctrl+K).
- **Opens** everything the engine reads: Bruker folders and zips of them, JCAMP-DX, Varian, JEOL,
  NMRPipe and Magritek data, LC-MS runs as mzML, structures as MDL Molfile, SDF, CDX and CDXML,
  and BondSmith studies (`.chemz`).
- **1D**: phase (by hand with a pivot, or automatic), baseline (automatic or by points),
  referencing, window functions, zero filling, linear prediction, peaks, integrals, multiplets,
  line fitting, known impurities, purity by internal standard, text for the experimental part.
- **2D**: contours, projections from the 1D spectra of the study, phase, window functions, size,
  linear prediction, cleaning, cross peaks.
- **Structures**: drawn by hand, or from a name or SMILES; arrows, frames, stamps and captions for
  schemes; selecting with a box or lasso to move, turn, mirror, align and copy; copying as SVG,
  PDF, CDX and picture at once, for Office and other chemistry programs; journal styles; formula, masses and properties; export.
- **Assignment**: pick a signal, click its atoms. Suggestions come from estimated shifts, and are
  a place to start, not a proof.
- **3D**: the molecule as balls, sticks or filling space, its conformers with their shares,
  distances and angles, and the distances that an NOE experiment sees.
- **Series**: a signal marked once and followed through all spectra, with the fit for first order
  kinetics, T1, T2 or diffusion. Times come from the files, or are typed.
- **Batches**: a folder with many samples is read first, with known impurities; then you choose what
  goes into which compound.
- **Comparing structures (CASE)**: several candidates against shifts, 2D cross peaks and a measured
  mass, with the reasons for and against each. The signals come from the spectra, or from a paper.
- **Open Lookup**: conditions that worked for a kind of reaction, whether a compound is already
  known and in which patents, and shifts from the literature as lines over the spectrum. It searches
  this computer unless an online source is chosen, each time the window is opened.
- **Amounts**: what to weigh or measure for the reaction that is drawn, and the yield.
- **Enantiomers and peak purity**: the excess of one enantiomer from a UV chromatogram, with a run of
  the racemate to compare if there is one, and whether the UV spectrum stays the same over a peak.
- **Covalent adducts**: detecting exposure and oxidative damage by LC-MS. It gives the masses and
  fragments to expect for an adduct with a protein, DNA or glutathione, and searches a run for it, or
  for a whole list.
- **Supporting Information** of all compounds as PDF and Word, after a check for what is missing.
- **LC-MS**: total ion, base peak and UV chromatograms, the spectrum at any time or the mean over a
  peak, chromatograms of single ions, MS/MS scans, and a comparison of the isotopes of a formula
  with what was measured.
- **AI copilot**, as a workspace or beside the others (Ctrl+Shift+I): it answers questions about the
  structure and spectra on screen with BondSmith's own tools, and can draw. What it draws is one step
  to undo, and is held back if you changed the drawing in the meantime. Atoms and shifts that it cites
  can be clicked. It works with the `claude`, `codex` or `gemini` program and your own subscription,
  with an API key, or offline with Ollama, and shares its settings with the desktop program. Unless
  the model runs on your computer, the structure, its properties and the spectrum on screen go to the
  provider with each question. The tools may read and write in `~/OSI-Vault`, as in the desktop program.
- **Several spectra** overlaid or stacked, SVG and PDF figures of what is on screen, undo.

The line at the bottom says what the mouse does with the tool in hand. The field beside it takes
processing commands, such as `lb 0.3; efp; apk`.

![The signals of 1,3-diaminopropane, with the atoms proposed for them](docs/assign.png)

![An LC-MS run, made up for this picture, with the isotopes of aspirin](docs/lcms.png)

Opening, saving and 2D processing run beside the window, which goes on answering.

In D2O and deuterated methanol, hydrogens on N, O and S are exchanged and give no signal. They are
left out of integrals and suggestions there.

## What it does not do yet

- Draw the configuration of every SMILES or name when RDKit is not there. It says how many
  stereocenters or double bonds it left open; wedges can be added by hand.
- The MCP Hub of the copilot, for other programs that want to draw here. It is shown in its place but
  cannot be used.
- Keep LC-MS files of more than 64 MB in a study, or the ion chromatograms that were extracted.
- Assign the cross peaks of 2D spectra, and pseudo-2D fitting.

## Tests

`tests/window.rs` drives the real window with the mouse, without a screen. The copilot is tried against
a stand-in for Ollama (`tests/stand_in`), so no model is asked anything.
`examples/screenshots.rs` draws it with different things open, to look at after a change:

    cargo test -p bondsmith-egui
    cargo run -p bondsmith-egui --example screenshots -- OUTFOLDER [FILE...]
