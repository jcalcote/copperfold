# U04 · Schematic appearance

[Contract](../specs/retro-u04-styles.md) · [Plan](../plans/retro-0.4.0.md). Baseline 2f7d3cf. Linux x86-64, 2026-12-22.

Baseline Linux X11. Disposable Power IO preview. View → Set Net Colors → Green on +5V, Escape and Ctrl+S. Design → Update PCB Document showed one color difference for eight pads, #009D41. Validate and Execute showed Pass and Done. PCB tracks green. Saved. PCB F5 left the schematic override visible. Schematic F5 then selecting Red prompted for enabling, canceled.

Independent design review returned 048a1b1f. Major net and transfer behavior, source recovery, library and per-unit review. Minor palette and transform checks. Approved d6afa492. Adjacent PCB display, reverse transfer, pattern and wider targets recorded in DC-183–186.

Reopened the saved pair independently. Fourteen wire overrides resolved, only +5V on the board had [0,157,65], no pending ECO. BOM CSV, ERC and DRC matched. Board matched after removing the color and revision changes.

Added two unused library records on a separate disposable copy. Project-owned CF-D2 with a synthetic KiCad background previously lost, and an authored rectangular body split into four unordered sides with internal detail. Detected one inferred outline and one source repair. Tools → Normalize Symbol Fills showed Custom (0), separate Original and Preview, visible internal line, 1 suggested. Applied. Tools → Restore KiCad Symbol Fills, pasted ZIP path, Scan showed CF-D2 only, Restore and Save All. Only symbol library history added. Unchanged schematic and PCB bytes. No further candidates after reopen. BOM, ERC and DRC matched with zero ECO rows.

## Candidate e4e3561f

X11 Tools → Restore KiCad Symbol Fills. Scanned ZIP, replaced path with a missing source, prior checkbox and Restore action cleared. Pasted directory path, scanned, restored, Save All. Independent read before normalization showed one joined-body candidate and zero recovery candidates. Tools → Normalize Symbol Fills, searched U1. Preview switched to U1 while the footer warned one checked symbol lay outside search. Uncheck all, Check suggested with filter, cleared search, Check suggested again, Apply, Undo, Redo, Save All. Reopened with no candidates. BOM, ERC, DRC and board unchanged, zero ECO rows.

Fresh Power IO preview. View → Set Net Colors → Green repeated on +5V and VIN_FUSED. Project → Project Options → ECO Generation off, OK, Save All. Confirmed manifest value. Update PCB showed no rows. Enabled generation and disabled comparison with same result. With both enabled saw two differences, validated and executed. Reopened with 22 resolved wires, two green nets and no further ECO. BOM CSV, ERC, DRC and board (discounting revision and net colors) unchanged. CLI export Gerber, plated drill and drill-report files byte-identical. DRC metadata and manifest differed as expected.

Independent review returned e4e3561f. Major A1 fallback resistor printed leads used body color. A5 stroke controls could strip joined body styling when opened, and drawing a solid joined body over earlier interior detail hid the detail. A4 implementer identified duplicate embedded definitions resolved by first match. A3 X11 suppressed transfer looked like an ordinary clean comparison. Grouped corrections requested.

Separate Power IO preview. Double-clicked U1 and enabled Local Colors, typed 99FFCC in Fill. Deselected, saved, closed. Rendered schematic PDF at 1600 pixels using pdftoppm and found 6,084 pixels of #99FFCC. No net colors, no ECO differences and unchanged BOM, ERC, DRC and board.

## Retest

Reviewer confirmed the original fallback and simple joined contour print fixes on fa3affb4, duplicate definitions, package recovery, stale ECO and four switch combinations. A solid frame still hid a background-filled triangle painted earlier. The egui test teardown dropped pending texture data. On 0bd80142, X11 Clear All Net Colors with generation disabled showed the exclusion warning and no generated changes. Enabling generation produced two clear rows. Validated, executed, saved and reopened with zero overrides on both sides and no pending ECO. Repeated CLI export, Gerber and NC data unchanged.

## Final retest · dff0a81e

Reviewer approved eight scratch checks, including fallback leads and 14 combinations of style and drawing order for joined frames, 19 focused engine and two desktop tests. One external-fixture test ignored. Repeated normalization on a fresh copy. Graphic 1 of 4 switched to Solid ink then Body fill with the central stroke visible on yellow. Applied, Save All, independently checked zero inferred outlines and one still-recoverable CF-D2. Unchanged board, BOM, ERC and DRC, empty ECO. Repeated CLI export for two colored nets, identical Gerber and drill files.

Unverified manually across all paths include the native file picker, full palette and alternate menu combinations, repeated channels, compiled guards, context multipart authoring, unrouted and poured overlays and actual paper output. Other platforms unobserved.

Grouped acceptance dff0a81e. Logs target/retro/u04A. Pinned fmt, locked workspace build, Clippy all targets with warnings denied, workspace tests (1,262 passed and 33 ignored with opt-in fixtures), desktop and MCP smoke tests, parity generator, Windows GNU cross-check and 84 rule pairs passed.
