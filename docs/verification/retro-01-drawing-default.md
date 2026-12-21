# R01d2d · Draftsman document defaults

Baseline d9584ab · 2026-12-21 · [contract](../specs/retro-01-drawing-default.md) · PRJ-001 DOC-004 W01

## Design review

Independent r01d2d_design reviewing 303ba36254c1fe0e52b3316d706bc977d6a03618.

| Finding | Disposition in 34924281 |
| --- | --- |
| Blocking T3–5 · same slot, different inner foils or misleading All preview | Require binding through stack reorder, refuse ambiguous transfer, guard removal or leave broken reference, block unresolved publication. |
| Major T2–5 · missing documented creation tutorial | Follow the public tutorial with an active override and both fabrication views. Record embedded save and sheet substitutions. |
| Major T3–4 · ViewLayerName and side | Title expression, separate layer from side, verify target geometry through linked details, picks and PDF. |
| Major T4–5 · IDs, continuation and private metadata | Fresh item IDs, remap dependent data, fail unsafe expansions before mutation, explicit reset list. |
| Minor T1–2 · default control state and stale completion | Require D1/D2 failures, no-board guidance, visible categories, guard stale results. |

Architect confirmed tutorial steps 1–7 and fabrication pair, setup parameter table, template save semantics and fabrication properties on 2026-12-21. See dated sources in contract.
Independent design reviewer approved 34924281d6717b8913ef0d95afda4621afeeb0c3 after recheck. All five design findings fixed in the contract.

## Implementation review

Independent r01d2d_review inspected staged 09d1074a, ran the drawing tests, exported the ten layers and checked ordinary pages with the class filter empty. Two reproducible findings.

- Blocking T3–5. Remove a referenced inner foil, then add a new foil before applying the stack. The final bitset matched and the old view could publish the replacement. Fixed by protecting draft removal and presets and reserving missing keys on Add, alongside engine removal checks. Independent four-layer retest blocked removal and reuse and allowed reorder and rename.
- Major T3. A literal foil name containing {Page} was interpreted as a document field. Fixed by separating the substituted name from field processing. Independent PDF retest kept the literal token and resolved surrounding fields.
- Architect T1/T4. The review message used plural for one sheet and all ten pages looked identical in the selector. Corrected summary and displayed film labels alongside the original sheet names. Inspected on the corrected desktop.

Reviewer approved a828969a79c0d7130340116e141ba28e785d8fa8 after recheck. This is the hash of the staged implementation diff before architect evidence. Review included stack controls by inspection and a direct draft exercise, not OS pointer events.

## Integrated acceptance · Linux X11 via Xvfb

T1–T2. In an isolated profile used File → New → Draftsman Document → Templates… → Templates hover Set as Default, explicit review, Confirm default and OK. Actual board, project and reviewed source displayed on return. Deselected all categories and got a recoverable error. Replaced the template between launches and observed disabled OK and review guidance. Re-reviewed the changed source. Restart selected it. Project → Add New to Project showed the missing file after moving it away. Canceled picker and escaped. No partial drawing.

T2–T3. Project context Add New to Project with the default active, override with [Default]. Verified blank A4, new tab and source membership. Context Save As Multivibrator, Save All on a disposable copy. Repeated blank creation on routed Power IO, used local ANSI B 431.8 × 279.4 mm and placed two fabrication views via Place, click and double-click. Numeric Scale 2 rather than ratio list. Second Layer Bottom with View Side Top, toggled side and returned. Ctrl+S persisted both. Independent Poppler text extraction confirmed both from Top at 2:1. Switched second to All. PDF refused. Tools → Save as Template saved the explicit top and All via the native picker.

T3–T5. Asymmetric routed Power IO copy, 111.76 × 73.66 mm outline with slot, hole and cutout. Added distinct 1.524 mm wide lines at x = 0, 7.62, 15.24, 22.86, 30.48, 38.10 mm on the four foils then top/bottom overlay, and individual rectangular openings at x = 45.72, 53.34, 60.96, 68.58 mm on mask then paste. All centered at y = 60.96 mm. Used a 1:1 fabrication marker centered at 95,75 mm and BL–BR dimension. Earlier 2:1 attempt correctly blocked clipping. Enter, Ctrl+S, distinct sheet labels. Exported from attached CLI. At 254 dpi, Poppler raster samples at y=432 and x=950+25.4(3n−18) for n=0…9 contained exactly one mark per page in order 0,1,2,3,6,7,8,9,4,5. Ten 111.760 dimensions. Repeated after restart without the template. No changed fixture source hashes.

Renamed inner layer in another copy. Export refused until refresh. Tools → Import Changes From PCB then Ctrl+Z restored refusal. Context Import Changes From PCB and save restored the same ten marks and literal Return {Page}. Automated coverage includes remapping, independent sibling and save, filtering, invalid sources and expansion, geometry, stale stack and title behavior. See [regressions](../../crates/eda-engine/tests/drawing_default.rs).

Linux fmt, locked workspace build, workspace tests (800 passed, 20 ignored), locked all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU check passed. Individual Defaults context permutations, native Windows and macOS dialogs, live Altium and separate physical print not exercised. Alternate publication paths rely on the shared validation. DOC-003/004/009 retain the local copy, sheet, overlay and styling differences for the 0.9.0 review.
