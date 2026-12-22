# V11 · Placement, packages and fanout

2026-12-22 · [Contract](../specs/retro-v11-rooms.md) · [Plan](../plans/retro-0.5.0.md). Linux. Synthetic PCB-only coupons from [layout_reference](../../crates/eda-engine/examples/layout_reference.rs) saved, reloaded, edited, saved again, reloaded and exported.

## Tagged task controls before changes

Independent Gerbonara scan of Gerber and Excellon on the pre-V11 binary.

- Dual. Two 3 mm horizontal tracks and four rectangular lands on top.
- BGA. Thirty-six 0.55 mm land flashes and six (+0.635, +0.635) runs. Six 5 mm vertical runs on inner 1. Six drills each at 0.30 and 0.40 mm.
- QFN. Thirty-two perimeter paste apertures and four 1.2 mm square windows over the 3 mm pad. Four 0.30 mm holes.
- PGA. Thirty-six 0.80 mm drills. Inner 1 has thirty-five 1.6 mm lands and one 1.9 mm land. Inner 2 has thirty-five 1.6 mm lands.

The independent verify_layout.py assertions passed on these files.

Fresh stdio sessions on four other copies applied pcb_board_tools, refused a stale revision, compared all PCB fields except revision after Undo and Redo, saved and compared every PCB field on reopen. Repeated copy, fanout and thermal attempts refused. QFN rejected a 5 mm pitch. Dual intentionally models two separate VCC stubs. Two antennae and one open after copying, versus one antenna and one open initially. BGA twelve tracks and six vias, QFN four vias and PGA 36 pads all clean.

[KiCad 9 placement areas](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html) reviewed 2026-12-22. Added a temporary front/back rule area to kicad_rules with both footprints on /Pair/. CLI import, source removed from path, reopened two members in one placement-only quadrilateral, two tracks, one via, clean. This does not establish class mapping or copying connectivity.

## Design review

Independent review returned fbfc2a53 for route ownership, ambiguous shield units, room gestures, lock boundaries, wizard entry and pad controls. Approved 800e7996 after binding amendments. Shield Segment stays explicitly local. [DC-227–231](../plans/deferred-capabilities.md) capture adjacent work.

Additional baseline checks. Stdio package_preview and package_create on catalog_power_io returned matching pad numbers and geometry for SOT (3), DPAK (3), QFP (32), QFN (33), DFN (9), BGA (36), PGA (35 after omitting A1) and LGA (36). Fresh process returned identical project footprint document with 35 plated 0.8 × 1.2 mm slots on the PGA.

On the BGA copy added a 10 mm test track at y 6. A 0.1 mm offset refused. At 1.2 mm offset, pitch zero added two traces and no holes. Undo, 2 mm pitch, both sides, then Save All. Gerbonara read y 4.8 and 7.2 with six drills per side at x 5 through 15 by twos. Reversed with a 0.5 mm source and 0.25 mm guards, same drill centers and 0.825 mm trace edge clearance. This isolated coupon deliberately leaves the returns unconnected. Its opens and antennae are expected.

PGA Gerber and Excellon controls. A1 requested inner 2 omission. Counted 36/36/35/36 flashes from top through bottom and 36 drills. Each of three separate edits returned the count to 36 on all foils with the same drill count. Restored defaults, attached a same-net inner 2 track at (18.65,31.35) mm and added a separate inner 2 pour on the original omitted version. The unrelated pour demonstrates conservative retention.

## Candidate 8291562e · X11 and attached MCP

- catalog_power_io. Chose Component J1 in the overlap picker. Design → Rooms → Create Rectangular Room from selected components, Apply and Save All. Fresh process confirmed four corners, one member and clean DRC.
- Dual. Dragging a room interior moved its track and component together by −1.50 mm. An off-board rotated release refused without a revision. Undo, Ctrl-click on the upper edge gave five vertices. Delete restored four. Dragged left edge 1.5 mm, double-click exposed updated X coordinates. Cancel and Undo.
- Design → Rooms → Copy Room Formats. Picked A then B. Preview reported +10 mm X and one track. Apply produced two stubs. Undo, Enter on A then right-click at B cancelled. Applied again, saved, closed and read back both tracks and expected DRC. Independent review exercised rotation and history.
- BGA. Route → Fanout → Selected Components refused empty selection. Component then U1. Picked C1 through C6 in order, accepted +0.635 offsets, entered 5 mm and selected Mid-Layer 1. Requiring the exact span blocked Apply with a Layer Stack Manager instruction. Unchecked, previewed twelve tracks and six vias, applied, saved, closed, reopened, clean. Stdio rejected duplicate pad and missing exact span. Signed negative diagonal with zero exit made one run and one via. A purely axial 0.635 mm exit on this dense board failed clearance.
- QFN. Route → Thermal Via Array → U1 → 33. Both 1.5 and 1.2 mm previews showed four vias. Applied 1.2, saved, closed and reopened with four vias, clean.
- Independent review returned P2 same occurrence, conflicting fixed copper and mismatched inner pad reach. P3 omission preview disagreed with actual output after a smaller land was applied on another foil. P4 allowed a through pad with an override into surface fanout and failed to account for larger surface via lands. Correct shielding gap feedback in the same batch.

## Corrections

- 45b936c8. Independent review passed the six reproduced cases. Repeated the baseline API and CAM checks on regenerated copies. Lock tests refused routed reflection, removal under geometry lock and individual movement of a grouped member. A whole-room translation preserved routing. The optional exact_span key was advertised as a boolean and remained optional. Matching overrides in a different checkbox order exposed a false refusal. 734efc4e compares by foil instead.
- X11 Tools → Remove Unused Pad Shapes, U1, A1. Typed 1.9 mm on Mid-Layer 1, zero on Mid-Layer 2. Preview showed one omitted, zero retained. Attached readback 1900 and 0 µm. Saved and reopened clean. On all four desktop-edited boards set the test output job explicitly to include inner foils and top paste (absent from the default selection). Independent verify_layout checks passed against those regenerated desktop results.
- In the project footprint library, right-clicking selected artwork showed only navigation in Tools. Manual entry in A2 Slot Y could leave an extra decimal separator and save 1.00 from typed 1.30, while pasted 1.30 worked. Returned for correction and desktop retest.

- 424e2141. Independent review passed 31 controls including opposite foil order and the two selected desktop tests. X11 right-click in the selected PGA drawing → Tools → Footprint Wizard displayed package previews. Escape cancelled without inserting a part. Slots were visible with labels below the pads. Direct decimal entry committed 1.3 on Enter. However a subsequent 0.6 on a 0.8 mm drill turned the control into read-only X slot. Discard safely reopened the prior 1.2 mm value. Returned this recovery issue.

- 35ecc753. Independent delta review approved. Focused egui test covers three refused lengths and subsequent valid decimal entry. X11 typed 0.6, Enter on PGA A2. Invalid length appeared, 1.2 and Round remained. Typed 1.3, Enter, Save to Project, Save All and close. Fresh MCP library readback by pad ID found width 314961 and height 511811 native, 0.80 × 1.30 mm. Horizontal imports keep their original orientation.
- Limits. No licensed comparison, Windows or macOS interaction. X11 checks above do not establish alternate keyboard entry, corner-shape automation, fanout of multiple packages, full shield-net handling, clearance in 3D or all pad-stack types. See the matrix and DC-083, DC-227–231.

v11A passed fmt, locked workspace build, all-target Clippy with warnings denied, 1,387 tests (33 ignored), desktop and MCP smoke, parity generation (142 tasks), Windows GNU compile and 86 active fault/control pairs.
