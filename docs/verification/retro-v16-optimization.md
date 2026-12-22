# V16 · Placement and signal assignment

2026-12-22 · Linux · [Contract](../specs/retro-v16-optimization.md) · baseline efd9c9e. Independent design review returned 8c6b8040 and approved 37d0444b with G1–5 covering permission precedence, escaped pads and gate lifecycle, editing, partial trials and the optimizer tutorial. DC-245–249 capture separate workflows.

Baseline stdio on a six-lane copy. Eight candidates for J1, x=5 to 6 mm, 24 bottlenecks. Analysis unchanged. Joint apply completed six at 339.72 mm versus 345.84 mm, 61 bends and no vias or DRC findings. Stale replay refused. Undo, Redo and fresh reopen matched design fields apart from revision.

Baseline controls on isolated Linux X11. Route → Auto Route → All → Continue, select Global, Reserve scarce channels, Optimize placement, check J1, Analyze. Displayed 240 to 234 mm airwire estimate. Attached MCP read six opens and zero tracks. Apply placement changed J1 X from 1968504 to 2362205 native units with J2 unchanged, six opens and no tracks. Ctrl+Z restored X. The status after placement alone said Auto Route applied.

On separate stdio copies, pause during estimating, cancel, refusal, restart, pause at Original D2 after two connections, resume and stop. Review two complete and four remaining including D2, original unchanged. Apply then reject replay and undo restored all PCB fields except revision. Crossed J1 four-pin group stayed inactive until enabled. Two reviewed actions changed A1/D1 then B1/C1. Estimates 176 → 164 → 160 mm with six, one and zero crossings. Unreviewed and stale actions refused. Both Undo and Redo matched schematic, board and symbol library snapshots. Save and fresh process matched all three.

MCP boundary checks, six lanes. Accepted 50 and 10000 µm. Refused 49 and 10001 µm, unknown member and repeated member within or across groups. Keep near 39999 µm refused the initial 40 mm separation. Accepted exactly 40000 and 41000 µm. Analysis left design and revision unchanged.

## First implementation · 1543b180

X11 schematic Tools → Configure Pin Swapping opened Manual. Expanded Components, double-clicked J1. Cleared Inherit library groups, typed bus, selected A1 and D1 then right-clicked to add to the pin group. Double-clicked its field and renamed to data. Changed tab, chose Stay, observed both staged values. Changed again and chose Save. Saw J1 2/4 and J2 0/4. PCB enable, Apply and Save All. PCB Tools → Pin/Part Swapping → Automatic Pin/Net Optimizer, Find improvements showed A1↔D1, D0↔D3, 176 to 164 mm and six to one crossing. Apply unavailable before confirmation. Approved, applied and saved. Attached reader had no further recommendation with only those two pins. Reopened in another process and matched all three documents.

Four-layer board, J1 checked explicitly. Combined run showed six connected, no vias, 234 mm. Apply placement and routes gave that status. Attached reader saw J1 at 6 mm, six straight Inner 1 tracks, zero DRC. Ctrl+Z returned 5 mm and six opens. Ctrl+Y, Save All, close and fresh read matched the board. A separate attempt using prior selection lost the checked target.

Stdio rejected altered component, proposal and pin arrays at the same revision. Four straight routes measured 160 mm total. Independent Gerbonara count four long horizontal top strokes, none on bottom. Forward ECO empty. Full verify_planning passed including four drills in both barrier runs. Imported Dual with source moved aside retained 1 mm VCC opening. Each separately targeted attached component was fixed with no moves.

Independent implementation review returned mixed inheritance at back annotation, protected and locked manual gate paths, configuration targeting, implicit veto and revision conflict recovery. Grouped with prior PCB selection loss.

## Corrections · 7eccedc1

Independent retest approved 21 controls including mixed inheritance both directions through pending save, reopen, update and empty ECO. Reversal after withdrawing permissions restored assignments. Protected, timed and locked stubs refused changes. Unlocked legacy manual stub retained.

Repeated candidate stdio, barrier, Gerber and Dual checks passed. Quad J1 rotated 180°, one approved pair exchange reduced crossings to two. Compared each polarity against its counterpart, exactly four pad nets changed, pair definitions unchanged, forward ECO empty. Unreviewed, modified and stale proposals refused. Both history directions and two separate reopens agreed on PCB, schematic and symbol library. DC-048 pre-route checks covered. Positive reassignment of escaped subnets remains DC-245.

X11 prior-selection path. Selected J1 on PCB before preflight. Use PCB selection checked J1. Analysis previewed 240 to 234 mm. Apply placement reported placement, attached reader confirmed six opens and no tracks. Schematic selected J2 opened at J2. Unset PCB Apply unavailable. Staged J1 B1/C1 group additions, then changed J2 permissions from the attached MCP session. Dialog offered Copy draft, Review draft and Discard draft. Review retained all four fields. Applied the configuration and reanalyzed. Approved B1↔C1 at 164 to 160 mm, one crossing to zero. Ctrl+Z, Ctrl+Y and Save All. Fresh three-document read matched, forward ECO empty.

Additional G3 return. Changing from J2 schematic to PCB or back silently picked J1. The target must follow the selected device.

v16A passed formatting, build, Clippy, and 1420 workspace tests with 33 ignored. MCP smoke exposed an outdated exact action set. Updated the inventory and asserted both new required-field sets and approval confirmation. Focused smoke passed 187 tools, routing and document dependency controls.

## Navigation retest · e443c124 and script 15b5082b

Independent review approved the focused navigation regression, explicit choice on ambiguous links, and smoke contract. On X11 selected schematic J2, Tools → Configure Pin Swapping, PCB showed J2 disabled with inactive Apply. Staged enabling, clicked Optimize, chose Discard. Optimize retained J2. Schematic returned to J2 with inheritance intact. Esc closed without changes.

Limits. No live Altium comparison. The reference FPGA workflow uses group configuration, device enablement, fast pass and iterative prompt before back annotation. Here the Library tab supplies defaults. PCB enablement covers declared groups together. Use Find improvements repeatedly with fresh approval in place of automatic iteration. Pin and pair bindings change together. Use Update Schematics for gates. No independent verification of external device functions. Desktop context alternatives, gate and pair editor gestures, exact reference timing, Windows and macOS interactions remain unverified.

v16B, Linux. Pinned fmt and locked build, all-target Clippy with warnings denied, 1421 passed and 33 ignored, MCP and desktop smoke, parity generation, Windows GNU compile and 86 paired rule checks passed. Windows runtime and macOS untested.
