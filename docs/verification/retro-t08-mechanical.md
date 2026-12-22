# T08 · Mechanical assembly checks

2026-12-22 · [Contract](../specs/retro-t08-mechanical.md) · [Plan](../plans/retro-0.3.0.md). Linux x86-64. Disposable fixtures.

## Baseline 2f95ebc

- Power IO Routed copy. CLI mechanical initially reported 17 missing. Generated independent OpenCascade solid comprising a 4 × 2 × 1.5 mm box starting at (1,2,3) and a 0.25 mm radius boss at (1.6,2.5) reaching Z 5. Background step-attach J1 using STP, moved source away, reopened via step-export. Reported 15 missing and no faceted parts. Second export to same path failed File exists. Attached the STEP to C1. Viewer project tree double-click PCB, 3, selected C1 in 3D. Saw 5 bodies and 12 missing.
- Independent Gmsh OpenCascade STEP readback. Board 50 × 30 × 1.6 mm extending to negative Z, volume 2385.46854 mm³ before and after attachments. Each separate solid 12.09817 mm³ at Z 3–5. J1 and J2 rotated X ranges −1…1, 42…44 and Y 13…17, 24…28 matched CLI. C1–3 origins of bounds (16,13), (24,22), (32,25). The deliberately offset part tests coordinate transforms and overhang.

- X11 selected C1 → 3D Body → Seat lowest face and Center XY (−3,−3,−3), Apply to Footprint. Attached eda.mechanical_report bracketed by project_get with identical revisions. Sequences 1, 2, 3 after apply, toolbar Undo and Redo show each C moved by the same amount, restored and moved again. J1/J2 unchanged. Shift+Z hid and restored the five bodies. Checks dragged thickness to 1.73, height to 1.93 and clearance to 0.15. Sequence 4 warned for both J at 5 mm and all three C at 2 mm. Save All, close, CLI report after reopen matched the entire attached report. Independent STEP board volume 2579.28785 mm³ with Z −1.73 to 0, each C at Z 0–2. Ctrl+Z in 3D and typing in the Checks popup failed at baseline.
- LibrePCB Base copy with synthetic solid under the resistor package model ID. Preview and import device 483a71eb-318e-448e-82ff-f02efc4821aa, remove provider directory from lookup, reopen with cam_reference. Both density A and B stored exact STEP text and position (3,−3,−3), Z rotation 90°, scale one.
- KiCad two-instance disposable Dual with local model offset (3,−3,1), rotation Z 90° on footprints at 90°. After moving source folder, STEP export reported zero missing and zero faceted. OpenCascade read two bodies of 12.09817 mm³ at X 14–18 and 24–28, Y 15–17, Z 4–6. Independent kicad-cli STEP matched XY relative to board minimum (40,−60), same volumes and spacing. KiCad uses Z 5.615–7.615 on its stack with board solid 0–1.53. Copperfold measures from nominal top at zero, with default 1.6 mm substrate. Absolute stack surfaces differ.

## Design review

Independent review returned 3ca946ac with four major omissions. D1 ordered placement, anchor alignment and CLI persistence. D2 actual face and body witnesses, units, point tools and recovery. D3 screening versus scoped clearance rules. D4 variant selection, readback and destination safety. Approved 76669fdf after recheck. Source acquisition beyond local models remains DC-041. Related goals DC-159–162.

## Population control

Created two variants by MCP on another disposable copy. No C1 excludes one capacitor, Bare excludes every reference. Selected No C1 for the output job. Save All and CLI step-export produced five solids including board and both headers. The two remaining capacitor minima were (21,19,0) and (29,22,0). No phantom solid for the omitted part.

## Desktop and independent review

- Initial T08 desktop build, X11 1280 × 800. Reports → Measure 3D Objects, click C2, hover C3 and Enter. Ctrl+C gave 4.1231 mm, X 4, Y 1 and Z zero as predicted by independent STEP bounds. C2 underside zero and edge 9 mm. Q switched the overlay to mil. Shift+C and double-click in Messages restored lines. Top, Ctrl+Enter twice on C1/C2 top faces reported 8.0623 mm for X 4 and Y 7. Shift+Z cleared messages. Export STEP with hidden bodies on base design produced six solids. Bare through File → Export → STEP 3D produced only the 1.73 mm board. Job still No C1.
- e29ea54b. Typed 2 mm maximum and applied, exactly two viewer warnings. Ctrl+Z restored five at 1.93 and Ctrl+Y two. Attached MCP showed four then two on the job variant at the same revisions. CLI step-attach U1 shared the visible revision, appeared in MCP and remained dirty. An immediate Ctrl+Z before desktop history refreshed said Nothing to undo. After refresh Ctrl+Z removed the body. Tools → 3D Body Placement → Measure Distances, nominated C1, picked the ends of a long edge, got 4.0000 mm. The 3D Body preview listed C1/C2/C3. Seat vertex on boss moved Z range to −2…0, pad snap preserved Z, Escape discarded.
- CLI rejected targeting manifest, existing STEP, nonexistent folder, unknown reference and invalid STP. Manifest and previous export checksums unchanged. New export succeeded with unchanged coverage, components and rules.
- Returned e29ea54b. Independent reviewer passed eight integration cases and 180 rotated edge measurements. Blocking I1 repeated Revert removed an authored STEP when primitive bodies existed. Blocking I2 a copied footprint could restore the source's model instead of its own. Major I3 on X11 the first readout unexpectedly translated and rescaled the board during picking.

## Corrected build

Independent reviewer reran all 11 probes on 18af9b53 including both original asset loss cases and 180 rotated edge measurements. Approved. ab391176 changes only the egui test's texture cleanup. Focused mechanical and desktop runs passed. Legacy Revert without recorded history now refuses to guess.

- M4 and DC-080. MCP moved C3 to (31,20) mm. Reports → Measure 3D Objects, Ctrl+Enter on the inward end of C3, rotate with left drag, Ctrl+Enter on the opposing C2 face and copy. Got 4.0000 mm (157.480 mil) with X −4 and Y/Z zero. Measured green substrate pixel rectangle relative to the same X11 crop before and after first pick. Both (77,18)–(916,522). MCP moved C3 to (33,20). History cleared. Picked C2 first, rotated back, picked C3. Got 6.0000 mm (236.220 mil), X +6, Y/Z zero. Independent report X limits C2 21–25 and C3 29–33 then 31–35. Escape, Ctrl+Z twice restored the fixture.
- Limits. This verifies mesh distances, not a containment solver. The independent solids have simple planar ends. Unlisted alternatives including the full projecting-lead midpoint sequence, stale dialog gestures, all overlap choices, platform dialogs outside Linux and physical clearance certification remain unverified. Model discovery and extended assembly tasks stay in the [deferred register](../plans/deferred-capabilities.md).

The first all-target test pass exposed a direct window construction outside the desktop surface helper. Replaced with the shared tool window and received independent incremental approval for 57f6e5ac. Repeated Reports → Measure 3D Objects, C2 to C3, Shift+C, Messages, double-click and close on this build. Lines and 4.1231 mm result restored.

Grouped gates at 57f6e5ac passed. Formatting, locked workspace build, Clippy all targets with warnings denied, desktop and MCP smoke, parity and Windows GNU cross-check. A history archive test reported a lock would block. Repeated the entire workspace suite on unchanged code, 1,225 passed and 33 ignored, including a pass for that test. Cause of lock contention unconfirmed. No native Windows or macOS run.
