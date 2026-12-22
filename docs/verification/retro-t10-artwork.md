# T10 · Board artwork checks

2026-12-22 · [Contract](../specs/retro-t10-artwork.md) · [Plan](../plans/retro-0.3.0.md). Linux x86-64 X11.

Independent review returned 2524ca2b. Major D1 placement and keyboard, D2 Resize Union sequence, D3 import and transform checks. Approved bcad4478 after revisions. Fixed union composition is a documented difference. DC-168–172 track adjacent capabilities.

## Baseline source comparison

Linux x86-64, synthetic two-instance Dual. Each project has six board polygons and six unlinked logos at 90° each made of two islands. Source relocated before native reopen. Two physical components, 12 graphic objects after reopen. Compared kicad-cli and Copperfold exports using Gerbonara and Shapely, translated by board origin (40,−60). Six films, two windows each (local Y 14–18 and 1–6 mm). Symmetric difference rounded to 0.00000 mm² in all twelve sampled windows. Includes a short back legend line. DRC passed on the top control.

Additional source plots of D1 and D2 at (10,7) and (20,7) mm on 90° components. Checked visible top, mirrored bottom, unlocked top, unlocked mirrored bottom, and hidden D1. Compared ink bounds and centroid direction on each film. D1 at 90° and D2 at 180° plotted vertical and horizontal respectively. Unlocked 270° and 180° reversed their corresponding weighted centroid offsets. Bottom-side mirror reversed the expected axis in both exports. Hidden D1 absent. Glyph strokes differ. Vertical D1 ink height 1.674 mm in KiCad vs 1.531 mm in Copperfold. No exact typography claim.

## File → Import Wizard

From the blank desktop chose File → Import Wizard and entered a disposable Dual.kicad_pro, Next, checked two sheets, three instances, two physical components, matching groups, 16 review items, set a new directory, Next, inspected warnings and Finish. Six explicit graphic footprint notices in the saved report. Closed, moved source away and reopened. Double-click PCB1. Both rows visible and differentiated by face and material. In 3D used 0 and Ctrl+Num1 to inspect top and bottom artwork. Design → Move Board, click new lower left, Escape and Save All. Undo and save. Compared the two saved PCB records. All 12 graphic IDs identical and every triangle vertex translated by (787400,787400) native units (about 2 mm each axis).

## Placement and manufacture

Initial desktop changes on Art10. P,H, hover then Enter on each corner with a live preview. Dismissed isolated KDE KIO tags warning and chose mark.svg in native picker. Saw Import Image default Top Copper, 300 dpi and 6 × 3 mm ink. 150 dpi then inversion on fully transparent background removed all ink, disabled OK and warned. Cancelled. Repeated using pointer corners and accepted at 300 dpi. Right-click on ink → Unions → Resize Union. Hover ink, Return, four yellow square handles, dragged upper right inward. Double-click showed 4 × 2 mm. Selected Solder mask opening → Copy to layer, Save All, close, moved original SVG out of the way, CLI export. Passed DRC. Independent Gerbonara and Shapely in X 1–7, Y 7–12 found matching 4.441839 mm² copper and mask with zero symmetric difference, a clear aperture inside the design and no paste. Bounds (2,8.5)–(6,10.5) retain lower left. SVG included a separate small island, dark frame and transparent center.

## Correction and independent retest

The reviewer returned 10186fd9. Blocking G3. Unsupported CSS clipping, malformed polygon point lists and paint references could add or omit ink. Restricted SVG import to validated attributes, shapes and solid paints. Major G1. An asymmetric KiCad size (2 1) plotted 2 mm high but imported as 1 mm. Preserve height and warn about native proportions. Major G3. Starting on inner copper silently selected top copper. Reject unsupported layer at entry and between corners.

Independent approval at 59350858 after the SVG probes, reference and active-layer controls and eight focused tests. On this revision repeated five synthetic imports and six-film comparisons after source removal. No differences at five decimals in the artwork windows. Re-exported the saved mask copy, same bounds and area, zero difference or paste. X11 reopened the edited project, selected a different logo first, right-clicked the intended logo and targeted it with the pointer. Interrupted the upper-right drag with Escape. Repeated and finished an enlargement. Only the targeted logo grew. Ctrl+Z returned to the saved state with no second edit to undo.

The engine and desktop tests cover more paths than the manual run. No visual sign-off for every sampling resolution, every reference edit and flip, every input format, layer switch midway, all menu paths or other operating systems. These results cover the tested synthetic films, not arbitrary SVG or exact KiCad glyphs. No new native fields.

Grouped Linux gates for 59350858 in target/retro/t10A passed. Format, locked build, all-target Clippy with warnings denied, workspace tests (1,237 passed, 33 ignored), MCP and desktop smoke, parity generation and Windows GNU compile check. No Windows runtime claim.
