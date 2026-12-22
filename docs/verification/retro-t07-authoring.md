# T07 · Custom component checks

2026-12-22 · [Contract](../specs/retro-t07-authoring.md) · [Plan](../plans/retro-0.3.0.md). Linux x86-64, X11. Public references only. Fresh First and Second projects outside any repository.

## Design

Independent reviewer returned 21d67382. Blocking D5 require asymmetric simulation, provenance and snapshot controls. Major D1 context and recovery, D2 pin properties and placement, D3 land pattern controls and transfer, D4 body placement and export, D6 ordered lifecycle and replacement. All rechecked and approved at f2426b15. DC-015/016/018/051 retain separate unresolved authoring goals. DC-038, DC-154–158 cover managed content and broader model workflows.

## Original workflow rehearsal at 3247163

- C1–3. File → New → Component. P,P placed a third symbol pin. No orientation preview on Space. Pin Mapping identified missing pad 3. P,P in footprint did nothing. Place Pad assigned 3 at (0,2.2) with prior 1.6 mm round size and 0.8 drill. Existing 1 and 2 at ±1.27 mm.
- C4. Placed two bodies. First box 4 × 2 × 2 mm at 1 mm standoff, second 48-sided cylinder diameter 4 mm at X 4 mm, height 1.5 mm. Used Export STL and the native chooser. Independently parsed ASCII triangles. 16 and 192 facets. Each directed edge paired exactly once, positive signed volumes 16.000016 and 18.795762 mm³. Unit normals agreed with winding. Box bounds X ±2, Y ±1, Z 1 to 3. Cylinder X 2 to 6, Y ±2, Z 0 to 1.5. This checks separate solids including contact. Isolated KDE portal issued a KIO warning on first open, dismissed before choosing the path.
- C5. Entered SPLIT HIGH MID LOW subcircuit, 3k first leg, 1k second. Mapping 1 3 1 rejected, 1 3 2 accepted and preview displayed HIGH LOW MID in pin-number order. Export Part, Ctrl+S, project Undo/Redo and toolbar Save All. Placed U1 by Components double-click. Attached MCP wired pin ends to labels VCC GND TAP. Projected netlist VCC → 3k → TAP → 1k → ground. Solver gave 1.25 V at 5 V and 3.75 V on reversed ends. The isolated single-part circuit intentionally has single-contact ERC findings.
- C6. Design → Update PCB Document → Validate Changes → Execute Changes. Four passed and done. Independently compared U1 schematic assignments to PCB numbers and verified empty second ECO. Moved by attached MCP to (20,10) mm at 90° on both faces. Parsed both copper films and plated drills with Gerbonara. Centers (20,8.73), (20,11.27), (17.8,10). Flipping interchanged the first two. A fresh KiCad two-channel board with the same three round lands preserved these centers for the second instance and the same translated pattern 10 mm left for the first. The synthetic project's separate unsupported custom scope produced a warning.
- C6. Open Part on Second rejected an altered 9k source with unchanged digest. Opening the original and re-exporting to another file changed only symbol, graphics, device, footprint, terminal and pad identifiers and their links. Saved both libraries.

## Changed desktop paths

- The first keyboard test caught egui taking Tab before placement. On d064f5dd File → New → Component, P,P and Tab paused. Typed tap into the pending name, clicked Resume placement, pointed above the body, Shift+Space, Enter, Escape. Pin 3 pointed down, 100 mil long, electrical end at (0,200 mil). A pending edit on the initial build raised Discard / Keep Editing on OS close. Check Component named missing pad 3. In PCB Footprint used Place → Pad, Tab and drill zero, Resume placement, Enter and Escape. Double-click opened exact XY. Check Component succeeded. Save to Project with Ctrl+S and main Save All.
- In Components used right-click → Operations → Make a copy. Saved the new pair. Edited its Comment to T07-TEST. Two accidental pads produced an unmapped pads message on save, draft Ctrl+Z twice recovered. Placed Custom Copy rotated with Space, value T07-TEST, and attached MCP wired the three rotated endpoints. Schematic and PCB each mapped 1 VCC, 2 GND, 3 TAP. Four rows validated and executed, empty repeat ECO. At (20,10) and 90° only the two through pads appeared on both layers and in drill. The third pad flashed only on the mounting layer at (18,10), switching layer when flipped.
- The test device has deliberately isolated single contacts. Neither a clean ERC nor manufacturing readiness is implied. KiCad comparison used project-owned synthetic land patterns.

## Independent implementation review

Returned d064f5dd. I1 major stale substantive edit could reuse a revision. I2 major Pins/Data field 13 wrongly used the required flag, reproduced with the pre-change cam_reference reader. I3 major low zoom hit the earlier pad within tolerance even at the later pad's center. I4 minor corrected this guide to distinguish P,P for pins and Place → Pad for pads. I5 minor duplicate pin IDs were silently replaced on portable open. Reviewer also exercised shuffled pads and pin A3, wrong-order warnings, blocked unreviewed execution and 1.25/3.75 V results independently.

## Retest

Independent reviewer accepted 080ffabd against f2426b15. All five findings cleared. The newer name survived the stale save. Duplicate identities failed check and save. Both pin IDs and electrical endpoints survived reading with a pre-change binary. Repeated divider results 1.25 and 3.75 V. Twelve engine authoring and six editor tests passed.

On X11 created Fourth, File → New → Component → PCB Footprint, set zoom 0.15× and double-clicked the center of pad 2. The exact editor identified pad 2. Entered Y 1.235 mm, Done, Ctrl+S, Save All, closed. The pre-change cam_reference reader opened the project. Custom-2 pad 1 stayed at Y 0 and pad 2 reopened at 486220 units (1.2349988 mm). Older-editor writes, other OS gestures, alternate commands and any paths without explicit results above remain unverified.

Grouped checks passed on 080ffabd. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,214 tests passed and 33 ignored, desktop and MCP smoke, parity generation and Windows GNU cross-check. No native Windows or macOS run.
