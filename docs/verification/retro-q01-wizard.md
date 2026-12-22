# Q01 · KiCad project wizard

[Scope](../specs/retro-q01-wizard.md) · [0.2.0 review](../plans/retro-0.2.0.md) · Linux x86-64 · 2026-12-22 · 4e177a7

## Baseline

Copied fixtures/kicad_rules to a path containing spaces. Project inspect-kicad found three occurrences. Both import-kicad and import-kicad-schematic reported two documents, three occurrences, two physical components and one connected group matched on both sides. Full import reported two tracks, one via, two polygons and fourteen notices. Schematic-only reported four notices. All five source hashes retained.

Reproduced failed retry on Linux. From a disposable writable directory run the debug executable under a shell with file size capped at 8 KiB and SIGXFSZ ignored. The CLI import failed with I/O error 27. An empty .eda/tmp tree remained at the final path. A second ordinary run without a limit failed because the folder existed. The shared save_import creates the final folder before save_all. The new-project UI already stages and publishes with exclusive rename. Q01-C/E requires independent recovery tests.

## Independent design review

Returned 505a7aac for four major issues and one minor inventory issue. A/E needed a source-derived inspection oracle including missing PCB and bad links. B/C/D needed explicit Next → progress → Finish and activation failure. B/E lacked misleading engineering feedback counterexamples and repair consent. C/E lacked post-write failure and concurrent collision tests. Dated overview, file types, version limits and keyboard paths added. Independent recheck approved 23110c17 including Dual expectations. Separate goals [DC-114–119](../plans/deferred-capabilities.md#discovered-during-the-020-review) assigned without current credit.

## Implementation and exercises

Initial review candidate e23b6202, debug executable 67dba916. Focused kicad_project and kicad_rules targets (33 tests), three import_wizard tests, formatting and locked desktop build. CLI experiment using the original 8 KiB cap now fails with a permissions or space diagnostic and leaves no final directory. Both full and schematic-only commands then succeeded at the same paths. Repeated import into occupied directories refused with original files and added sentinel byte-identical.

- A/E. Inspect, full and schematic-only tested on eight Dual copies. Clean and adjacent microvia controls both matched one group. Missing PCB retained three occurrences for inspection and prevented both conversions. Unresolved footprint path produced two diagnostics, one readable part and conversion refusal. Invalid SMD shape produced one blocked part and one readable, both conversions refused. Recursive sheet and competing path annotations refused even inspection. Moving one VCC membership from K to A produced one group each but zero matches, full conversion refused with totals, schematic-only reported discrepancy.
- A–D. Isolated Linux X11, fresh startup File → Import Wizard, cleared first input, pasted the spaced path. Tab through Browse, Clear and Schematics only then Enter on Next opened the review. Saw two sheets, three instances, two components, exact groups and ordered four-layer stack. Occupied folder disabled Next. Removed write permission on the new parent. Next reported refusal, same-page retry after restoring access succeeded. Finish opened Projects. Double-clicked Channel, fit the sheet, dragged LED and forced Save All failure by making the destination read-only. From that dirty owner opened the wizard again with a different Dual copy, chose Schematics only and changed LED in the KiCad child after review. Next → Finish retained the reviewed LED, two parts ready for transfer and empty board. The original owner stayed open with its edit, no mandatory switch or discard. Save All failed again until permission restored, then switching tabs selected the second owner. Closed and relocated the first project. Fresh offline readback two components, four pads, two tracks, one via, empty ECO. Second owner zero components on PCB and three proposal rows. Source hashes unchanged except the deliberate edit on the second fixture.
- Preliminary debug 0caff44a. Cancelled native chooser retained source. Added a second K to both footprints at −2.25 mm and a segment to D2 only, leaving 0.25 mm gap at D1. Unmodified CLI three tracks and one disconnected group finding. Opted into the proposed 0.2 mm link on the desktop. Reopened four tracks, six pads, clean DRC and empty ECO. A microvia fixture disabled Next until acknowledgement. Back and analysis again reset the decision. Finish saved the report and a board with one via, two tracks and empty ECO.

## Implementation review

Returned e23b6202. IR1 blocking C/D. Reviewer published a full design, swapped the directory for a same-named schematic-only import before Finish, and the editor accepted the replacement (ae8b63d4 versus 2c4600bd). IR2 major B/E. Dual's hatching, teardrops and minimum annular ring messages used generic project attribution. IR3 minor B. Native Linux fonts showed empty boxes between layer names and the proposed repair exposed an internal layer identifier. Also requested a relative report header to avoid carrying local absolute paths when sharing an import.

### IR1–3 retest

7a866e7f, executable d8900965. Staged handle and ID now checked through activation. Architect overwrote the manifest in place with a different Dual before Finish. Startup refused activation and identified the saved location and manual recovery. Independent reviewer repeated path replacement on both hosts. Confirmed the corrected top-to-bottom labels, separate attribution of Dual.kicad_pcb hatching and fixed teardrops, Dual.kicad_pro minimum annular ring and Dual.kicad_dru custom rule. Report header uses a relative name. Repeated both CLI size failures, retries and occupied directory protection. Repeated gap and microvia GUI imports and offline reopen. Four versus two tracks respectively, clean DRC and no ECO on either. Loaded project group retained both tabs.

IR4 major interaction. Both architect and independent reviewer observed the startup completion window staying at the smaller progress size after a previous error. Moving the cursor over Finish expanded the dialog and the click missed.

IR4 first attempted fix df6a0547. Explicit repaint on poll passed the ordinary gap and microvia repeats including Escape after save. Both copies reopened offline with empty ECO. The independent reviewer still reproduced a clipped completion after a rejected replacement followed by publication to a short path. Required another correction.

6437013a separated modal phase identities and bounded content height. Both X11 desktops then showed a new overlap of the source and review headings with the wizard title. Returned the layout for correction before acceptance.

9ad54dfb, debug SHA-256 3c7f2307f01c50d3bfbb7cbfcb7fbe04bfe65ca2bf38fb20fa7c87da46a7d18b. Applied height before header placement and verified painted text bounds. Focused startup and wizard tests passed (24). Architect reran the startup sequence on Xvfb at 1280 × 800. Replaced published Dual with a different same-name schematic-only import, checked rejection, repeated import to short folder q and waited with pointer idle. Completion was full-sized and the first Finish click opened q. Title, folder, report and saved path were separate.

Independent reviewer accepted IR4 on that build in both hosts. Both separated title and body across all three user-facing pages. Startup rejected the substitution and opened the short-path retry on first click. Loaded host added the import and activated its tab. No remaining review findings. Native chooser approval on every platform, non-Linux activation, arbitrary network filesystems, and every timing of close or termination remain unverified. Recovery from an operating-system crash is outside the same-process write-failure trials.

## Acceptance

Independent IR4 recheck passed both hosts, path replacement and first-click retry after idle. The initial combined run stopped at Clippy for unnecessary_unwrap in the new test. Reviewer confirmed that the corrected test retained all three page assertions. Final apps and crates diff c1ee6954, unchanged production code. One completed run in target/retro/q01B passed formatting, locked workspace build, all-target Clippy with warnings denied, locked workspace tests (1,146 passed, 20 ignored), MCP and desktop smoke, parity and Windows GNU cross-check. Local links checked. No outstanding review findings.
