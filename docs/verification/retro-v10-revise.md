# V10 · Connected route editing

2026-12-22 · [Contract](../specs/retro-v10-revise.md) · [Plan](../plans/retro-0.5.0.md). Linux on disposable catalog_power_io.

## Baseline 9b5387d

Four tracks and no vias, DRC clean. Stdio MCP unwound the +5V rail, replaced it with five straight edges and applied 500 µm rounding. Eight tracks across the design plus four routed arcs, clean DRC. Added one teardrop at J1 twice, one fixed region. Saved and generated output. Removing the first rail segment left seven tracks, four arcs, an open and an antenna. The generated region remained in place despite losing its host track. Reproduced C4.

Gerbonara found five straight 0.5 mm runs with endpoints at the tangent positions and four sets of 13 chords. Each vertex lay within 1 µm of its expected radius. Each quarter measured 0.78478 mm by chord sum.

## Design gate

Returned bc8020b4 for missing C1 pickup and corridor controls, destructive Backspace ambiguity and partial route scope, C3 corner direction and C4 ownership, report and settings. Deferred neighboring workflows in DC-223–226.

Approved [binding decisions](../specs/retro-v10-revise.md) f8d8070d2b8da964a9d928a6e63d61d6a7234936 after independent recheck. DC-223–226 have impact, owner and controls.

C1 channel. Removed J1–J2 rail and placed two 0.8 mm GND vias at x 23 and y 20.32 ± 0.91 mm. They intentionally do not complete GND. At clearance 0.20, a 0.620 straight line passed and 0.621 required a detour in Walkaround. A 0.80 request with automatic narrowing instead fell to the 0.50 minimum. The manual command with no obstacle flags and no auto neck allows a violating straight line, confirmed by two clearance findings at 0.621.

Repeated at 45° with a synthetic +5V run (19,7)–(27,15) mm and via centers (23,11) ± (−0.91,0.91)/√2. Same threshold and 0.50 minimum behavior. This disconnected coupon deliberately creates antenna and open findings. Compare placement and clearance only.

Baseline MCP refit. Rail offsets −1, −2, −3 and −4 mm accepted and clean. At −2, LED_A changed from two to four vertices, the rail to eight. −6 and −20 refused without a revision. Every successful slide undid to identical PCB fields except revision. D1 at y 16.78, 15.78 and 17.78 returned to the original four two-point tracks. A bent rail with width 300000 native allowed a segment-only retrace to 196850 with unchanged tails, and gloss to two vertices. Invalid corner 9 refused. Removing the middle edge yielded two stubs and one open, undo restored the five edges.

## Candidate 998c1b53 · Linux X11 and attached MCP

- C1. Opened board.edapcb on separate catalog copies. Ctrl+W from J1, Interactive Routing Properties, Walkaround, User Choice 0.80, Auto Shrinking, J2, Escape. Attached readback showed transitions at x 22.531 and 23.469, y 20.32 mm, widths 0.80 → 0.62 → 0.80. Only the expected GND open remained. Save All, quit and fresh process matched. Both axial and oblique stdio cases returned 0.620001 mm within native rounding. At 0.62 each nominal clearance is 0.91 − 0.40 − 0.31 = 0.20 mm.
- Saved 0.25 / 0.60 / 0.30 via Routing favorites, opened Shift+W and Shift+V and cancelled. After restart on another board, Route → Interactive Routing, Properties showed the triple. Clicked recall and ×, escaped. A Walkaround rail slide stopped at the last clear location with visible feedback (1 mm instead of the requested 2), clean readback. Ctrl+Z. Shift+R with D1 held switched between stationary and connected arms. Released connected and dragged again. At y 15.5 the arm ends were x 16.73 and 19.27, both three vertices, clean. Two undos restored straight runs. Stdio Push gave the same offsets, blocked requests and track counts as baseline.
- C2. On the jogged rail Ctrl+Alt+G reduced six vertices to two. After undo, clicking its middle edge and Ctrl+Delete left two three-vertex stubs and selected both adjacent edges. Backspace explained the single-end restriction. Undo/Redo, Save All, quit, reopen gave five tracks overall, two antennae and one open. Stdio retrace retained the original first identity and both tail widths, invalid corner refused. Right-click → Un-Route Segment on LED_A left three tracks and one open.
- C3. Right-click → Round Following Corner, Apply on the middle rail edge gave one arc at the following end, tangent x 27.44 and y 22.868, clean. Undo. On LED_A after removal, Ctrl+W, Shift+Space, Space, period and comma with and without Shift returned to 0.500 mm. One waypoint then the R1 pad closed the route. Saved and reopened seven tracks, two arcs, clean. Independent stdio Gerber quarter checks matched baseline.
- C4. Selected bent rail → Tools → Teardrops → Selected → Add → Apply. Report listed both TopCopper terminals (8 and 38 mm), attached readback two regions and owners, DRC clean. After reopening a separate stdio example, deleting a host retired the single owned taper, undo restored it, redo retired it. The baseline file kept its unowned region. Malformed marker, missing host, unrelated track and changed land controls refused. Disposable Dual CLI import with source moved away retained the five-vertex teardrop with no owner and identical reopened readback. Gerbonara measured inner hatch pitch 0.99985 and width 0.24990 mm.
- Independent review returned the candidate. Touching round ends allowed destructive Backspace. Net and All bypassed testpoint via protection. A substituted pad on the same net could claim another terminal's generated region.

## Correction and acceptance

- 5d4d1961. Independent reviewer passed 53 checks including overlapping successors, short fillets, via traversal, saved testpoint protection under Net and All, substituted ownership rejection before deletion, history and restart. Implementer ran 54 focused tests. See [edit regressions](../../crates/eda-engine/tests/route_edit.rs) and [interactive controls](../../crates/eda-engine/tests/route_loops.rs).
- Repeated MCP, KiCad, native corruption and independent plot checks on regenerated copies. Same results as above. With Walkaround and shrinking disabled independently, 0.80 detoured when only Walkaround was enabled. Without an obstacle solver it remained one straight run even when auto neck was requested, with both clearance findings. Symmetric via and 0.15 → 0.45 clearance controls passed in engine tests.
- Fresh X11 Add, Save All and second desktop process. Both tapers reopened cleanly. Backspace refused the connected rail. Ctrl+Delete removed it and both tapers, leaving three tracks and one open. Ctrl+Z restored four tracks and two owners. Tools → Teardrops → Remove showed Selected (0) with Apply disabled. All → Apply reported two removals and four through-pad sites without generated copper. Attached snapshot showed four tracks, no regions or owners and clean DRC. Saved.
- v10A stopped at all-target Clippy on an outdated Board literal in command_revisions. Independent review confirmed c7c63fd8 changes only that fixture from 5d4d1961.
- Limits. No new native Windows/macOS or licensed comparison. No fresh wizard interaction for Dual, keyboard traversal of every branch, changing favorite rules across sessions, 90° live arc sequence, Board Information readout or live centering slide comparison. See [DC-090 and DC-223–226](../plans/deferred-capabilities.md) for adjacent scopes. Beta centering is a bounded clearance search. Comparing all solver modes and achieving identical Altium cursor paths remain unverified.

v10B passed locked workspace build, formatting, all-target Clippy with warnings denied, 1,377 tests (33 ignored), desktop and MCP smoke, parity generation and Windows GNU all-target compile check. Rule inventory flagged Board.drops. Reviewed and recorded its relationship to fixed copper, then reran the exercise. All 86 fault/control pairs passed.
