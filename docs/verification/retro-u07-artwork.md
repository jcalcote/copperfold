# U07 · Presentation and automatic captions

[Plan](../plans/retro-0.4.0.md) · [Contract](../specs/retro-u07-artwork.md) · Linux x86-64, 2026-12-22.

Baseline. Reused U05 R1/R3/Q1 on a separate copy. Desktop and CLI PDF showed vertical wires through both 20k values. PDF text boxes for the values extended from 321.84 to 331.04 and 415.44 to 424.64 pt. The wires at 324 and 417.6 pt crossed both boxes. On the independent Auto Wire sheet, the Q1 base lead ran up through NPN.

X11. Double-click R1, Properties Mode → IEC, Save, Undo, Redo. Preferences → Schematic → Graphical Editing, switch to IEC, OK. Changed R1 to explicit ANSI, saved and reopened. Desktop displayed zigzag R1 and inherited rectangle R3. Ctrl+P showed both zigzags as did CLI PDF. Restored ANSI setting in disposable profile. Real MCP catalog previews of 30 alternate families across 60 package choices produced distinct drawings with identical pin records and footprints.

Design returned 0f3f73a3. Blocking preservation of stock versus edited drawings, major floating placement and defaults, caption bounds and publishing, minor inventory. Approved amended 45a5b301. Authoring DC-192 and alternate multipart views DC-193 remain adjacent.

Baseline stdio rejected Q1 IEC and unknown mode. Setting inherited again did not advance revision. An extra argument was accepted on explicit ANSI. An IEC edit, stale proposal, Undo, Redo, save and reopen retained IEC on R1 and inheritance on the other two.

Visual fixture. Created a second schematic through MCP with 32 reviewed parts in eight columns of paired ANSI and IEC where available. Rows include NAND, NOR, XOR, tri-state, polar capacitor, relay, both fuses, battery, TRIAC, optocoupler, choke, transformer, iron core, AC and DPDT relay. In the actual PDF, enlarged crops showed pin 3 cut by both relay blades, pin 5 touching the ANSI tri-state triangle, the polarized capacitor's curved plate touching 2 and marginal clearance at the optocoupler upper right. The inversion bubbles were continuous and IEC labels included the ampersand, ≥1 and =1.

## Candidate 9996a565

- Real stdio. 60 paired previews retained pin and footprint equality. Mode schema now advertises inherit, ansi and iec. Extra arguments, Q1 IEC, invalid value and stale revision refused without revision change. Setting inherited again did not advance the revision. Applied IEC to R1, confirmed Undo to inherited and Redo, save and fresh readback with R3 and Q1 unchanged.
- X11. Four Page Ups showed separated captions for R1 IEC and R3 ANSI. Dragged R1 value from the shifted text, visible selection stayed on the text, Undo. Changed the profile to IEC and printed with Ctrl+P → Export PDF. A KIO tags worker error appeared in the isolated test desktop. Dismissed it and completed the file picker. Both R1 and R3 printed as rectangles. CLI PDF on the same file retained R1 rectangle and inherited R3 zigzag.
- On a new project with inherited IEC, P P → 20k 0603 → Place, hover on sheet and Tab, changed mode to ANSI in floating Properties. Resume, placed twice and Esc, confirmed linked saves. Zoomed four Page Ups on R2. Right-click Properties on R2 → IEC, Ctrl+S. Reopened and verified explicit ANSI R1 and IEC R2.
- PDF regression. Checked actual text bounds with pdftotext and enlarged crops with pdftoppm. Baseline failed the 0.35 pt clearance test on both fixtures. R1 and R3 20k text now start at 325.84 and 419.44 pt. Auto Wire NPN now starts at 397.63 pt, clear of the 396 pt vertical line. Enlarged printed gallery showed numbers near the anchor side clear of relay blades, tri-state triangle and polarized plates. The clearance calculation uses conservative rectangles around sloping leads, which can shift captions farther than necessary.

Independent reviewer returned 9996a565. D2 blocking custom-copy panic after a same-ID symbol lost origin metadata, D2 dropped local stroke colors on alternate drawings and saved-style preview, D3 comments omitted from clearance, D1/D4 catalog placement lost Mode. Scratch exercised all 60 pairs and no-op edit. Architect reproduced absent Mode on an acquired 20 kΩ resistor sharing a generic symbol. On the tutorial copy, attached NOTE-R1-CHECK with value hidden and NOTE-R3-CHECK with value visible. Both comments overlapped the respective wires in PDF.

## Corrected b3fb817f

Independent retest approved. Missing and foreign symbol origins failed safely. All 30 families retained uniform local colors across modes. The IEC copy retained all three colored resistor strokes. Mirrored printed comments cleared the lead with either value state. Catalog mode changes preserved BOM. Repeated real MCP 60 pairs, schema, edits, Undo and reopen. X11 double-click catalog R2 → Mode ANSI → save. Fresh readback retained both catalog IDs, ANSI on R2 only. Checked comments at three Page Ups, IEC preference and then ANSI with forced IEC R1. Both cleared. Measured new PDF left edges of 325.84 and 419.23 pt. Both comment checks, U05 resistor and NPN text checks passed. DC-189 verified for these cases.

Limits. No claim of whole-sheet collision avoidance or automated redesign for dense text. Support for uniform local stroke colors does not prove every possible combination of per-primitive style transfers. Mixed-selection and overlapping target interactions, every rotated caption reset, keyboard variations, migration from old profiles and alternate operating systems were not all manually replayed. No licensed comparison.

Final pin 596b2362. Independent reviewer confirmed the sole delta from b3fb817f was test texture cleanup. Linux grouped acceptance u07A passed with 1,278 tests and 33 ignored, desktop and MCP smoke, parity generation, Windows GNU cross-check and 84 paired rule exercises. Rechecked formatting, locked workspace build and all-target Clippy with warnings denied after cleanup.
