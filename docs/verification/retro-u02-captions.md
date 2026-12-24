# U02 · Caption editing

[Contract](../specs/retro-u02-captions.md) · [Plan](../plans/retro-0.4.0.md). Baseline 209f4a4. Linux x86-64. 2026-12-22.

Independent design review returned b2c72224. Blocking D1 child selection isolation. Major D2–6 numeric placement, automatic and manual orientation, filtering and movement, content boundaries and flag captions. Approved 0bb8ee93. Retain U01 flags, visibility, mirror, inline edit and Ctrl inversion. Adjacent work DC-030, 031 (other editors), 056 and 177–179.

Baseline desktop reproduction on a disposable Power IO preview. Four Page Ups at U1, clicked LM7805CT/NOPB, Delete. The regulator disappeared leaving its wires behind. Undo restored it. Dragged the value downward and saved as a pre-change placement fixture. Independent compiled readback matched the original groups.

## Linux desktop · ff32f08d

Power IO preview copy. Four Page Ups at U1, click value, Delete, Ctrl+X and Space left U1 and the project revision unchanged. Delayed click opened inline editing. Esc canceled. Ctrl+Shift held from pickup through release and Space produced a free clockwise quarter turn. Save All, independent readback and PDF text bounds placed the vertical caption at approximately (107.28,54.75) mm. Double-click picked the rotated glyph. Applied 101mm, 2100mil and 180°. Invalid abc showed an X/Y unit prompt without a revision. Auto-position reset just that field. Four Page Downs returned to overview.

Active Bar → Filter → Values, Ctrl+A selected 17. Delete preserved all components. Ctrl+Right and Ctrl+Shift+Left, two Undos. Esc during drag canceled. Designators, enclosing box found five, crossing box four. Started on U1 and held Ctrl+Shift mid-drag until after release. Undo, Redo, Save All. Fresh process read F1, U1, TP1 and TP2 manual offsets and unchanged compiled pin groups.

Isolated pre-change mirrored regulator fixture, 90° parent with a legacy local offset (-5,-7) in millions of native units. Its text remained upright. Printed center corrected from the old untransformed offset to (446.4,324) PDF points. +3V3 caption Enter opened editing, Escape canceled, Space during drag rotated just the text. Double-click on Regulator showed center (157.48,114.3) mm. Applied 142mm, 4500mil and 90°, then saved.

Real stdio MCP set centers for U1 designator, comment, +5V, GND, -5V and PWR_FLAG. For each, stale revision refused, null reset restored previous automatic state and Undo restored manual. Reopened all six with identical sheet records.

Printed 142 mm × 114.3 mm placement centered at (402.83,324.00) PDF points. Label bounds taller than wide as expected.

## Independent review

Returned ff32f08d. Blocking C3/D1. With U1 selected on root, switched to IO, chose Values and returned. Despite zero captions selected, Delete removed U1. Independent egui reproduction and separate X11 confirmation. Major C1/C3. With Components off, Values allowed entry but refused the edit. Major C1/C5/D2. MCP changed locked designator U1 to U42. Independent reviewer confirmed rollback for invalid-angle, mismatched and locked members of a batch, mirrored legacy SVG position, authored rotation, Undo/Redo, stale edits, resets and persistence.

## Correction batch · 3e13a755

All three accepted by independent retest. Scratch UI returned zero stale IDs. Locked identity rejected through MCP without a revision. Unchanged identity with an edited value, independent placement and unlock then rename worked. Shared gate rollback passed. Nine caption and label tests and 13 multipart tests passed in review.

Repeated X11 tab switch on fresh hierarchical Power IO. With Values active, zero selected, Delete and Cut preserved U1 at revision zero. Disabled Components, switched to Values, edited the regulator with Enter, committed U02test and undid. Reopened the rotated regulator and supply caption. Disabled Net Labels, switched to Power captions, Enter on rotated +3V3, a custom supply name, Enter and Undo. Text only Ctrl+A selected five captions, moved from the vertical comment and undid. Repeated all six stdio placements and resets.

Remaining limits. Generic Move Selection and numeric group dialog unavailable for fields (DC-177). Did not exhaustively exercise every modifier timing, zoom step to single pixel tolerance, F2, preference combination, repeated-channel variant, native Windows/macOS or physical print. Other editors remain under DC-031.

Grouped acceptance 3e13a755. Logs target/retro/u02A. Pinned fmt, locked workspace build, Clippy all targets with warnings denied, workspace tests (1,246 passed and 33 ignored with opt-in fixtures), MCP and desktop smoke, parity generator, Windows GNU cross-check and 84 rule fault/control pairs passed.
