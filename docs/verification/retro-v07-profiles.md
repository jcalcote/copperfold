# V07 · Board profiles and drawing details

2026-12-22 · [Contract and references](../specs/retro-v07-profiles.md) · [Plan](../plans/retro-0.5.0.md) · fc55b97. Linux disposable copies.

## Baseline

Baseline probes on 5662c05 and repeated on fc55b97. Independent native Power IO over stdio, then fresh process read. Rectangular cut and routed slot as B1. Crossing rejected. Gerbonara and polygonization gave three closed boundaries, every endpoint degree two. Inner areas 12.000 and 5.78323 mm² with solid area 1482.21677. Nineteen plated hits. Top and bottom copper and drill file identical before and after. B2 bottom NJ 24, B3 free 50 mm linear measurement and B4 rectangular 1.6 × 0.8 mask and oval 1.4 × 0.9 paste, top y=2.5, bottom y=6.5. Independent aperture bounds and opposite-face negatives passed, 121 mechanical strokes and 59 bottom overlay strokes. Eight primitives survived reopen. No DRC findings.

Dual variants rejected both an internal rectangle and a two-line, two-arc internal slot as multiple contours. Filled zero-width mask and paste rectangles on both sides explicitly rejected. B.SilkS mirrored NJ 24 at 90° became 57 legend strokes. Aligned Dwgs.User dimension omission explicitly reported. Moved each accepted source directory before reading the saved PCB.

Edge cases at fc55b97. Cutout x=-0.2 and x=0 refused, x=0.05 accepted. Fold and zero dimension refused. Slot through J1 triggered edge and outside checks. Slot tangent to edge refused. A 0.0001 mm tall cutout was accepted in native coordinates and refused at output grid precision.

## Design review

Independent review returned 7425218e. Corrected Planning versus 2D menus, shape revision gestures, string geometry, process layer Fill path, and reference lifetime including deletion and movement. The PCB dimensions chapter governs instead of extrapolation from Draftsman. See DC-076/077/079, DC-129 and DC-217–220.
Independent design recheck approved c80d1ef9.

A baseline comparison decoded stroke geometry via Gerbonara using a separate pixel map. Mirrored NJ 24 from the (12,8) anchor had 57 of 57 expected marks at 0.15 mm width. The mechanical output had 114 expected marks spelling 50.00 MM at 0.12 mm width, plus extensions and arrows.

## Candidate ebd6d8f4 · returned

Linux X11, desktop on separate routed Power IO copies. Design → Board Shape → Define Board Cutout, Shift+Space, Enter, click and Esc closed a 4 × 3 mm rectangle. The status invited another start, Esc exited. Edit Board Shape, Shift+Space twice, upper left drag rounded a corner. Repeating after reopen at a chord midpoint cut a notch, requiring correction.

Place → String, Tab, NJ 24, Resume, L switched overlay and L returned. Space, X, click, Esc and Save placed the string at (13.5,3) on top. Active Top Paste → Place → Fill, two corners with Enter, Esc, select, rotate and Apply produced 2.5 × 5 mm at (21.5,2.75). Attached read confirmed placement. Independent review identified a crash starting mask or paste from an inner layer.

Place → Dimension → Linear on two free pads. Highlight and status identified the target, click then Enter and a third click gave 5.00 mm. Dragging an attached body alone refused. At a shared hit the popup selected a pad, but dragging still caught the dimension. Delete offered cancellation, detach and dependent removal. Cancel left revision unchanged. Keeping detached removed only the affected reference. Undo restored it. Deleting with dependents removed both objects. Undo and Save restored the pads and both references.

Independent review also found whole-board translation rejected a valid attached measurement and duplicate rounded profiles survived native validation. Field probes admitted optional extended data and new measurement semantics under the old identifier. Returned these together for correction.

## Grouped corrections · a158a5fff0ae1961f4c85c53fff6009257498ed4

Independent retest approved this revision. The intervening 1e39e40b was superseded before retest. Focused checks passed 19 engine and import tests and seven desktop and protocol tests.

- B1. The independent reviewer confirmed duplicate internal boundaries reject on native validation, save and malformed-file read and trigger DRC. Diagonal clearance sampled at 7,200 bearings, route warning, plot-grid sliver refusal and degree-two paths checked. All four corner revisions exercised. On X11 a fresh 2 mm upper-left round survived reopening. Repeating the drag on its midpoint in Arc mode produced a continuous 3 mm radius (35 outline points, tangent at x=3 and y=27). Native slot parameters survive. The conservative chord approximation changes plotted area slightly. Gerbonara plus polygonization gave 5.785846 mm² for the slot (ideal 5.785398), 12 for the rectangle, 1482.214154 remaining. Nineteen plated hits unchanged, as were both copper files. Clean DRC on this profile and artwork case.
- B2. Independently matched all 57 mirrored marks for NJ 24 and 114 for 50.00 MM in the new plots. Earlier desktop string gestures above.
- B3. On X11, popup-selecting the first free pad and dragging it from (13,3) to (10,3) kept both IDs and changed 5.00 to 7.21 mm with second pad at (16,7). Attached read confirmed. This overlap fixture has two clearance findings. Reviewer reproduced successful whole-board translation (+1,+2) with exterior dimension line, Undo and Redo. Both-track deletion choices, internal translation and ambiguous replacements checked. Via stdio on independent copies, mechanical strokes decoded to 5.00, 3.00, 4.00 mm, 196.850 mil for (3,4)–(6,8) and 3.00 mm after moving the second owner. The alternate (13,3)–(16,7) rounds to 196.851 mil in native coordinates. Undo and Redo followed the owner. A locked dependent refused movement. Noninteractive deletion with a coincident substitute refused and kept the original binding. Saved state matched fresh read.
- B4. X11 on a six-foil copy, Foil 2 → Place → Solder Mask Opening, click, Esc and repeat with Paste Mask Opening. Both survived as top openings at (18,2.5) and (22.5,2.5). Existing unrouted and three lamination findings on this negative stack fixture. Independent shortcut checks on inner indices 1–30. Gerbonara plots verified sides and rotated extents of rectangular and oval apertures on both faces. Top artwork exposed a tented via only from above and united with a pad opening. Removal restored prior plots byte for byte.
- All six primitive kinds exercised stale, locked and invalid changes and history. Native mutations rejected both fields together, optional field 18 and new measurement semantics in field 9. Prior slot payload in 9 readable. See [ADR 0137](../adr/0137-pcb-dimension-references.md).
- KiCad Dual. After moving each source away, fresh reads measured a rectangle from (2,15) to (6,18), a 1 mm slot between (2,17.5) and (6,17.5) and four 4 × 3 openings centered on (4,16.5) on their respective layers. The mirrored text still produced 57 strokes and dimension omission was reported. Open, crossing, nested, touching, disjoint and stroked process examples refused without partial output.

Interaction evidence is limited to the gestures listed. Unverified paths include other context alternatives, individual handle and keypad combinations, copy and filter combinations and direct viewing of substrate and clipped legend in 3D. No native Windows or macOS interaction run. DC-076,077,079,129,217–220 remain open.

On a separate copy, 1 switched to Board Planning Mode. Place → Define Board Cutout, Shift+Space and Esc completed the rectangle. Select then right-click → Polygon Actions → Modify Polygon Border replaced part of its edge with a 2 mm wide inset reaching y=1.0 mm from y=2.5 mm. Save and attached read returned the concave cutout, 35 tracks, eight vias and clean DRC.

## Full suite follow-up

v07A passed formatting, build and Clippy. The full workspace suite returned two failures. The deletion dialog bypassed desktop::surface. A malformed KiCad rectangle retaining alignment target position and size passed as a second contour. Preserve both regression checks.

8bf4e2b2 retained the malformed regression, added disjoint and valid curved-outline cases and used the shared modal. The valid case reopens after source deletion and checks the four corners, existing track, zone and outline. Independent retest returned B4. Leftover target fields, a radius, a point list or conflicting stroke width could still create an opening on any of the four mask and paste layers. A separate CLI test also reproduced surplus coordinates. On X11 Keep detached and Undo passed, but only the modal remained visible during the choice.

Independent retest approved 432e2a1fc0d406d66677f5a28dbbae932780b895. The shared rectangle validator admitted 20 valid controls and refused 110 malformed cases across five layers on straight and curved outlines. Separate CLI matrix of 40 imports (five controls and seven defects per layer) agreed, with no partial project on rejection. Internal rectangle, slot, four process-layer dimensions and negative contours rechecked. X11 prompt kept a static board visible, recentered in the available area. Ctrl+Z during the prompt left revision and owners unchanged. Keep detached removed one binding, Undo restored it.

Batch v07B passed pinned fmt, locked workspace build, all-target Clippy with warnings denied, 1,346 tests (33 ignored), MCP and desktop smoke, parity generation (138 workflows), Windows GNU compile check and all 84 fault/control pairs. Logs under target/retro/v07B.
