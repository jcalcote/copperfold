# R10 · Board editing and inspection

2026-12-21 · [Contract and sources](../specs/retro-10-board.md) · b86cf51

## Before corrections

Real stdio on tagged routed Power IO. All ten original R10 tools accepted advertised arguments, rejected missing revisions and stale replays. Moved edge 1 to 55 mm then set a five-corner perimeter. Added, resized and removed a bore at (3,3) mm, set R1-1 process offsets, changed two strokes and set then reset R1 legend. Dragged TP4 from (42,8) to (42,8.5) mm, rotated it with Move, moved entire board (1,2) mm. DRC empty after drag and at revision 12. Save succeeded. This baseline did not check room movement or mixed containment.

## Independent design review · 72a9c2c8

Reviewer inventoried public PCB editing references, pages linked in B1–7 and amendments, Other filter, movement, snap, Autoposition, Layers & Colors and measurement images. No runtime or live Altium observation.

- D1 blocking. Whole-board translation missed rooms and classified mixed or off-board geometry inconsistently.
- D2 major. Blank-board tutorial, edit handles and polygon interaction.
- D3 major. Separate Move vs Drag restrictions, alternate entries and placement assist.
- D4 major. Reconcile initially hidden lines with tutorial, include visibility commands.
- D5 major. R05 handoff for PCB alignment and distribution.
- D6 major. Direct designator placement, autoposition and independent plot controls.
- D7 major. NPTH pad workflow, tenting, side controls and downstream masks.
- D8 major. Board and net inspection and persistent measurements.
- D9 major. Layer tabs, shortcut conflicts, overlap cycle and comment refresh.

Amended 31ea5b74 approved for D1–9. [DC-076–083](../plans/deferred-capabilities.md) cover boundary exchange, curves, regions, custom hole stacks, 3D measurement, layer profiles and placement automation. DC-026 and DC-040 retain Board Insight and library-only placement. R11 owns via drilling and tenting. R13 owns the independent fabrication review.

Baseline arrange_components, PCB TP1–TP5 horizontal space. Connected drag refused with ComponentDragBlocked on clearance, unchanged PCB document. Retried without connected copper, revision 1, fixed TP1 and TP5 with X positions 5118110 and 17322835 native units. TP3, TP2, TP4 became 8169291, 11220473, 14271654. All tracks and vias unchanged.

## KiCad control and independent plots

- First ran scripts/verify_kicad_import.py on the unchanged Dual fixture. KiCad warned about legacy zone fill. Conversion reported 2 tracks, 1 via, 2 polygons, 1 arc and 2 keepouts. The script compared four outline edges then failed on 50 additional Top strokes. Do not infer pour or arc equivalence from that check.
- Isolated the relevant construction on a scratch copy of Dual. Declared missing front/back mask, paste, silk and outline layers, omitted zones, used a through via instead of the blind via and added a 3.2 mm unplated mounting hole at (43,43) in source coordinates. Replacing the arc by a straight line in this copy gave matching outlines, copper lines, flash centers and plated and unplated drill hits via KiCad CLI and Gerbonara. Silk parsing only, no appearance comparison.
- Restoring the source arc on this control reproduced 50 extra lines. Native reopen and export, Gerbonara read two expected straight lines and 50 ordered connected 0.20 mm chords from (13,9) to (17,9) mm on the upper semicircle. Maximum sampled radial discrepancy at endpoints and midpoints relative to radius 2 mm, center (15,9), was 0.001179 mm. This is an approximation. R11 and R13 should retain arc-aware checks. Local controls and scripts under `target/retro/board-check`.

## First implementation · 3742af7c

- Implementer ran 36 focused engine tests and one desktop outline interaction test. Shared desktop build succeeded. On Linux, TP4 connected drag and undo/redo, Save and reopening produced the same entire PCB JSON. Confirmed J1 in mm and mil and Messages recall. Status retained the earlier unit after Q.
- I exercised 1 → Design → Edit Board Shape on tagged routed Power IO. Held and slid the right edge away from handles, clicked outside and returned via 2. Attached MCP revision 1, synchronized. Export showed both X0055000 endpoints at Y0 and Y0030000. Native X 21653500 represents 54.99989 mm, from 110 steps of rounded 0.5 mm. The 1 µm Gerber result is exact at plot precision. Compare direct MCP X 21653543. DC-084 retains grid precision across interactive tools.
- Ctrl+M clicked J1 pad centers from upper to lower. Read 2.540 mm, ΔX 0 and ΔY −2.540. Right-click preserved display, Shift+C cleared and L opened View Configuration. No separate dual-unit dialog appeared. [Measurement procedure](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances) step 4 describes both units and Ctrl+C.
- Repeated ten MCP commands and PCB arrangement baseline with same results. Saved a further copy with the +0.12/−0.10 mm R1-1 and 3.2 mm mounting hole at (3,3) mm and explicit two-face openings, enabled Top paste. Gerbonara reopened flash bounds yielded 0.80 × 0.90 mm copper, 1.04 × 1.14 mm mask and 0.60 × 0.70 mm paste. Other pad unchanged. Both mask openings and single unplated hit at (3,3) measured 3.20 mm. The straight KiCad control passed again.

## Independent implementation review · 3742af7c

Changes requested. Reviewer confirmed live stale rejection, five undos, J1 overlap selection, J1-2 front tenting and explicit back zero with attached readback. Full CAM and imported control above were separate architect exercises.

- IR1 blocking. Locked Top Overlay line moved 1 mm with the board.
- IR2 blocking. A 3.5 mm top land on a smaller multi-layer pad extended 0.75 mm past the perimeter and was classified inside.
- IR3 major. Shift+Space during midpoint drag changed only the following gesture.
- IR4 major. Choose Component initially pointed at J1 but first movement teleported it to the chooser row.
- IR5 major. No dual-unit results dialog or Ctrl+C. Q after right-click left the earlier unit in status.
- IR6 inspection concern. Verify generated routing provenance survives a rigid translation.

## Independent retest and integrated checks

The reviewer closed IR1–6 on 6865e3be. Both Move Board counterexamples now refuse the edit without changing the revision or PCB. Shift+Space during the drag made a fifth vertex on that gesture. First motion after Choose Component kept J1 near its pickup. The measurement dialog exposed both units, copied the result and updated status on Q after exit. A regression test checks generated routing provenance across rigid translation. The correction batch added five engine and three desktop checks.

IR7. The Layers menu displayed a missing glyph. Removed the unsupported arrow. The reviewer opened Layers at 1280 × 800 on 1167c694 and confirmed both rows were legible next to LS.

On an isolated Linux X11 desktop I repeated Ctrl+M on J1 and verified the result and clipboard at 2.540 mm / 100 mil, ΔX zero, ΔY −2.540 mm / −100 mil. Right-click then Q gave 100.000 mil in status. Shift+C cleared the canvas and Messages retained the distance for recall. Shift+S Hide Other then keypad Multiply showed only Bottom. The project remained at revision zero.

Carry the complete tutorial, remaining smart pickup options, imported per-face combinations, aperture variants, unexercised entry paths and other desktop platforms forward as unverified. Relative origin is editor-local. Center Above computes the offset once. See DC-076–084 for independent follow-up work.

Grouped gates on Linux passed. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,108 tests passed and 20 ignored, MCP and desktop smoke checks, parity validation and Windows GNU compile check. Windows runtime and macOS untested.
