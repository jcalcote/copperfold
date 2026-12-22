# V06 · Free terminals, strokes and keepouts

2026-12-22 · [Contract and public references](../specs/retro-v06-primitives.md) · [Plan](../plans/retro-0.5.0.md) · 5662c05. Disposable Linux copies.

## Baseline

Power IO routed over stdio. Place GND via 0.8/0.4 at (37,4), rectangular top pad 1.5 × 1 at (40,4), plated pad 1.5/0.8 at (34,4) mm. One DRC_UNROUTED. Multi via-only fill from (36,3) to (38,5) added one DRC_BOARD_KEEPOUT. Saved and read through a fresh process. Gerbonara measured copper, mask and bore extents and 21 plated hits. All Gerbers and drills byte-identical before and after keepout.

Disposable KiCad Dual with source removed before readback. One via, top routed arc and two keepout regions on Top and Bottom. Original flags [tracks, surface pads, through pads, copper] preserved, via-only variant affected only vias. Additional unassigned gr_line and gr_arc on F.Cu explicitly rejected.

## Independent design review

Returned bde2c6af for amendment. The reference requires clearance around restricted objects even without overlap, and net adoption under a new terminal. An arbitrary first net can turn unrelated copper into an apparent connection. Adopted both findings and added alternate arc entry, editing, line modes, region completion, route pickup controls, identity and recovery checks. Preserve explicit choices and reject ambiguous automatic adoption as local engineering decisions. Independent reviewer approved 354b1471. Conversions and output representation have their own goals DC-211–213. Footprint exclusions, testpoint and stitching workflows have separate checks DC-214–216.

**Targeted baseline experiments.** A via at (37,4), diameter 0.8 mm, gave no restriction finding at gaps of 0.10 and 0.19 from a via-only fill. A 0.50 mm track joining GND free pads from (40,4) to (34,4) also committed alongside a restricted fill starting at y=4.35 without a finding. Both failed the 0.20 mm rule expectation. Unrestricted control saved 36 tracks. Native endpoints identified GND and decoded top film covered a continuous strip through both centers. Nineteen plated hits. The two new terminals still require connection to main GND.

A radius 1 arc centered (15,2), start north, end west, width 0.30 mm, covered only the northwest 45° sample. Reversal covered the other three, full circle all four, bottom overlay none on top copper. Center empty throughout. Eight primitive families passed revision, missing ID, lock, unlock, deletion, Undo and Redo through stdio. Assigned via unlock used pcb_set_copper_locked.

## Implementation checks

Initial build 8420b85b. The 0.10 and 0.19 mm via gaps now raised DRC_BOARD_KEEPOUT, with 0.21, 0.30 and 0.40 clear. The close route was refused with SlideBlocked and the 0.21 control committed. Independently decoded both named and unassigned 0.8 mm through lands and 0.4 mm drill. Tented top closed, bottom open, same ID through assignment, Undo/Redo, reversal, save and reopen. No routing credit from unassigned via. Retested all eight CRUD families and angular plots.

**X11.** Active Bar Pad → Tab → rectangular GND → Resume → click (40,4) → Esc. Attached MCP added the second GND pad. Active Bar Interactive Routing clicked both centers. Track count 35 → 36. Dragged the first pad to (40,2). The same track bent with it. Undo and Edit → Move → Move to the same point left the original track and triggered DRC_NET_ANTENNAE. Undo, save and reopen matched pad and track IDs and both endpoints. Decoded film covered the full 6 mm run, still 19 plated hits. The stock Power IO comparison script lacks free pad witnesses, so checked actual lands and continuity separately. The pair still needs a connection to main GND.

Separate interaction copy. Place → Arc (Edge · 90°), Full Circle, Esc after each. Center moved, endpoint changed sweep and opposite midpoint changed radius from 3 to 2 mm. Place → Line, Shift+Space, 1, second click and Escape produced line/arc/line. One Undo removed all three and Redo restored them. P V on blank (30,4) retained No Net. Repeated at (5.5,12) adopted VIN12. Saved and read back. These gesture probes intentionally overlapped existing geometry and produced clearance findings.

## Grouped correction and independent retest

Returned 8420b85b together for P1–4 corrections. Reviewer approved 905033b9 after 14 independent scratch checks and six desktop unit tests. Rejected coincident drilling during connected drag. Refused assignment changes that alter inherited laser drilling or layer lands in either direction. A 2.4 mm top land override on a 1 mm plated pad now picks the top line touching only the larger land and obeys the through restriction. Included fixed copper and poured metal in ambiguous pickup checks. Rounded geometric projection allows picking the interior of an angled stroke with relatively prime coordinate differences. Added center rotation handle and rectangular validation for keepout fills. Reran stdio, eight lock and history cases, CAM and KiCad on the corrected binary. The two unassigned KiCad strokes still require manual recreation, with explicit refusal on import.

Corrected X11, fresh copy. P V placed an unassigned via (30,4). Place → Keepout → Fill, Tab, retained only Vias, Resume and two corners. Verified one DRC_BOARD_KEEPOUT. Dragged the rotation handle beyond the lower edge, moved the body, then pulled the rotated corner to (26,0.5). Opposite corner stayed (31.359,7.799). Place → Keepout → Solid Region, four corners, Esc twice closed the region and exited. Reopened via, rotated fill with only Vias and region with all five restrictions. One initial test display lost its X connection before entering the task. Restarted isolated Xvfb and repeated on the fixture.

Original matrix checks retain their dates. No native Windows or macOS check, licensed comparison, exhaustive shortcut, size preset, layer, overlap or alternative handle walkthrough. The live via was on a conventional two-layer stack. Drill-process guard evidence is from engine probes. IPC export of unassigned vias is explicitly unsupported.

**v06A.** Formatting, locked workspace build, all-target Clippy with warnings denied, 1,336 passed and 33 ignored, MCP and desktop smoke, 134-workflow parity generation, Windows GNU compile and 84 paired rule controls passed.
