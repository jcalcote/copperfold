# V03 · Start and revise routed copper

2026-12-22 · [Contract and public sources](../specs/retro-v03-routing.md) · [Plan](../plans/retro-0.5.0.md) · 88f457d. Linux, project-owned copies.

## Baseline

Removed VIN12 by stdio on routed Power IO. X11 Ctrl+W and click nearer J1, 9 started at F1, 7 reported no other connection. Shift+W rejected custom 0.2 below minimum 0.5 mm. Esc, Shift+V, Esc, Ctrl+click, Esc and Ctrl+S. Reopened 35 tracks, VIN12 endpoints exactly reversed, no DRC. Size display showed 0.999998 mm from native rounding.

Reused route_loops board and detour with bypass width 100000 native. Original widths 90000, 100000 and 200000 all lost the middle span. The widest case contradicts the public interactive guide.
Preflight on a506c0a. Disposable fixtures/kicad_rules/Dual with bare locked first segment, locked yes on arc and blind via, explicit no on second segment. Removed source folder and read native PCB1 via stdio. Widths, segment, arc and via lock states and F.Cu→In1.Cu span survived. Mixed deletion refused atomically. Set locks on both tracks and via, rejected stale unlock, undid, unroute all removed only unlocked track and Undo restored all tracks. Repeat on accepted build.

## Design

Public documentation and tagged W08-08 through W08-12. Independent challenge of 7ff5aa05 identified blocking R4 preservation of wider routes, plus removal timing and precedence, distinct R3 gesture checks, R5 selection protection and R1/R2 targeting and sizes. Follow interactive guide at rejoin, ADR 0125 for Undo, Backspace and Escape, and shortcut table for Ctrl+W. Preserve on mixed widths if any new section is narrower than the widest bypassed section. This is a conservative Copperfold policy. Independent approval 9fb674f68d8efae3c014a3712ab035e7ac1a13e9. DC-089, DC-091–094, DC-204, DC-205 and V12 own adjacent work. No live comparison, exhaustive child-page audit or video timing.

Desktop counterexample confirmed before implementation. Copied routed Power IO and widened VIN12 to 0.75 mm (295276 native) with pcb_set_track_widths. Ctrl+W at J1 in 0.50 mm mode, waypoint at (5.5,9.5) mm and rejoin F1. Preview and click removed original. After Save and close, fresh stdio showed two 196850-wide legs and no original. No DRC findings. This establishes why the regression has to inspect copper identity and width directly.

## First candidate

c23324928a6799df10e886ce419b52063b2068e5. Focused engine and desktop tests, then X11 on isolated routed Power IO copies.

- Ctrl+W from J1, one waypoint and rejoin F1. The 0.75 mm straight remained through preview and save alongside two 0.50 mm legs. Equal-width control removed the straight. 3, Shift+W, 0.75, OK then Backspace returned to preferred 0.50 and removed the click. Shift+D showed Keep Loops and restored original in preview. Toggled back. Preferences → PCB Editor → Interactive Routing, enabled pickup, disabled automatic termination, retried equal path. Rejoin remained active. Backspace and Esc retained first leg and original, toolbar Redo restored the replacement. Double-click VIN12 in PCB → Nets opened Edit Net. Preserve Loops, OK and Undo. Saved, closed, reopened by stdio.
- 37 and 36 tracks respectively, eight vias, CLI DRC empty. Fresh output generation and independent Gerbonara readback matched native within 0.001 mm including 103 vs 102 top copper draws, 30 bottom, 19 plated holes. No hardware fabrication.
- Preferences → PCB Editor → General → Protect Locked Objects. On reopening, locked VIN12 click and Delete ignored. Cleared preference, picked yellow line, Delete blocked. Drag → Escape, drag → Unlock, drag again moved center and retained both pad contacts. Undo twice, Save, close and fresh read returned 35 tracks, eight vias and empty DRC.
- Both stdio verbs on the 0.75 mm copy retained original for 0.50, additive 0.80 and net-protected 0.80, removed for 0.75 tracks and 0.80 with_vias. Stale retry and Undo checks passed. Mixed 0.50/0.85 in either order retained, 0.75/0.85 removed. Repeated four-layer locked KiCad test passed.

Independent review returned R4. Engine accepted inconsistent origin, deleted intentionally preserved previous loop on a second rejoin and left eligible second tail with removal on throughout. Reproduced the middle defect on X11. With automatic termination disabled, Shift+D to keep, J1 to upper waypoint, rejoin midpoint, Shift+D to remove, lower waypoint and F1. Backspace, click again, Esc, Save. Original 5 mm straight disappeared entirely and CLI DRC still passed. Review also corrected stale pickup and completion descriptions. Power IO independent probes included slide, push, all four lock positions, testpoint protection, four-layer case, reload and Undo.

R2 X11. Removed J1 GND track. The old W08-08 sequence of two Shift+Space presses now selects 90°, giving a 0.040 mm correction to the grid at the transition. Four presses from Track 45 reached Any Angle on a fresh copy. Shift+W 0.50, click, Shift+W 0.25, click, Shift+V 0.80/0.40, keypad *, Shift+W 0.30 and click same waypoint, finish at existing via. Reopened 37 tracks, nine vias. Top widths 196850 and 98425 native, Bottom 118110, one transition 314961/157480. Empty DRC. Independent readback matched native at 0.001 mm including 104 top, 30 bottom and 20 plated holes.

## Grouped correction and retest

41e06d7ec2fb747c84820a8939bcd2303c223300. Engine checks a continuous directed prior path on matching layers and net before destructive replacement. Rejoining resets the desktop replacement boundary. Backspace restores that boundary. Independent approval after all three reproductions, reversed tails, layered histories with missing vias, repeated undo, native-unit width checks and push/lock controls (nine scratch probes and six desktop tests). Focused implementation checks included 39 engine and ten desktop tests.

- X11 with automatic termination off. J1 to (4,13), rejoin near (5,12), (6.5,10.5), finish F1 with loop removal on. Both old spans disappeared. Four undos, repeat with Shift+D before first waypoint and again after first rejoin. Backspace, click F1 again, Escape twice, Ctrl+S. Fresh read 39 tracks, eight vias, retained straight x=1181102 to 1968500 at y=4724409 only, four detour legs, clean DRC. Independent CAM matched at 0.001 mm. The tighter original midpoint case retained the first loop too, but the bend 0.5 mm above the line grazes the 0.5 mm trace. Existing off-center protection kept extra copper (DC-206). This is conservative retention.
- Repeated KiCad and 13 stdio comparisons. Native 100000 bypass replaced 90000 and 100000 controls and preserved 200000. No permission inferred from an inconsistent route origin.
- Boundaries. W08-08–12 and R11 provide earlier control evidence. No new physical test of every via push flag and drag combination, fast sweeps, keyboard layout, alternate menu, pin swap, dialog race or ECO/loop permutation. Four-layer check establishes locks and span only. No KiCad interchange for Copperfold routing preferences.
- R1 final build. Removed VIN12, picked airwire near J1, 9 recentered at F1, 7 reported no other connection. Clicked a waypoint then Ctrl+clicked in empty space well below the trace. Connection completed to selected J1. Esc and save. Fresh read found two connected 0.50 mm sections from F1 to J1 and empty DRC.

## Acceptance

Linux v03A, candidate 41e06d7e. Pinned format, locked workspace build, all-target Clippy with warnings denied, 1311 active tests passed and 33 ignored. Stdio smoke 187 tools. Session ended during desktop smoke. Resumed at that step on another virtual display with unchanged code. Desktop IPC, routed DRC and reopen, parity generation (129 workflows), Windows GNU check and all 84 fault/control pairs passed. No native Windows or macOS run.
