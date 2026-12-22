# V18 · Generic terminal artwork

2026-12-22 · [Contract](../specs/retro-v18-terminals.md) · d3bac5c. Independent review returned 0b0f3c2b, approved 434d8519 after G1–6. DC-252 assigned. The 0.6.0 P1 handoff is indexed.

Baseline on Linux, six-component MCP gallery. Shared TO220 TRIAC and DIP4 opto each placed twice, SOT23-5 tri-state placed in ANSI and IEC. Added separate outward wire stubs from all 24 saved endpoints. ERC produced exactly 24 single-pin nets. Inspected schematic PDF at 170 dpi and optocoupler at 640 dpi. Four clear external numbers, no overprinted names. TRIAC opposed solid triangles on bars, tri-state leads reached open rings.

## Baseline controls

MCP placed 24 distinct names at the ends of the stubs. Apply ECO, reopen, exactly 24 PCB pad identities, correct designator and pin name on each net, empty forward ECO. Shared explicit IEC or ANSI commands on Q1 and U3 refused, U5 invalid mode refused. No revision or schematic change on rejection. Switched U5 to IEC. Refused stale edit. Wiring, labels, bindings, Undo, Redo, Save All, reopened pads and ECO matched.

Linux X11 isolated project. P P, search 1G125, Place, Space X Y Tab, Mode → IEC, Resume Placement, click, repeat ghost, right-click to stop. TRIAC generic tile opened preview and Place. X, Space and Tab showed no mode picker. Placed rotated Q3, Esc. Dragging the generic opto tile did not place. Dragging the Project Components row placed U8 exactly once, consistent with [list drag versus generic tiles](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components), checked 2026-12-22. Zoomed four Page Ups. P W snapped to U8.1 and Q3.3. Saved. Fresh ERC showed the other terminals open and both parts pending review.

Generated offline Atlas SVG check. TRIAC two solid triangles matched stroke #1e4277. DIP4 shared drawing, separate body and arrow fills, no internal names. Two 1G125 drawings. Both NAND control backgrounds #fff6ae. See [U07](retro-u07-artwork.md) for mode and resolver controls.

## Compatibility and review

Linux X11, first candidate 2c5aefce. Opened a disposable project with a wired boxed TRIAC, boxed optocoupler and former tri-state drawing. Used P P, family search, Place, click, Esc and Save All for each sibling. Fresh MCP process returned six distinct symbol IDs and all twelve original wires. Schematic PDF visibly retained both generations. Separate independent replay used an actual 723829f project and confirmed placement, edits, copy, ECO, wiring and reopen.

Independent review returned three findings. Adding a shared STEP blocked new placement even after geometry validation. Changing local contour color on a former IEC buffer displayed ANSI despite its saved mode. Seeding an unused pin flag in memory skipped the application path. The existing SetPartOptions guard rejects new flags. Exercise actual mark acquisition through import and keep native directive authoring in [DC-066](../plans/deferred-capabilities.md).

## Grouped corrections

Approved fd59093c. Independent retest passed 19 focused checks, including the original STEP and color reproductions against 723829f, mixed siblings, swapped pins and KiCad emitter marks at two positions. Emitter isolation, connected-mark ERC, removal, Undo, Redo, invalid pin and both reopened states checked. The generic suite passed 67 with one opt-in solver check skipped.

Replayed the 24-net gallery, stale and invalid operations, mode and history, lands, ECO and SVG controls on this build. On the mixed desktop project selected wired U2, Properties → Mode → IEC, Save All, closed and reopened through MCP. Only U2 had an explicit mode and all twelve wires remained. Inspected the new PDF. U2 displayed the IEC rectangle and enable ring. U4 retained the ANSI triangle. Geometry tests cover independent transforms. The older native artwork was deliberately preserved. New mark authoring, native Windows and macOS interaction and exact vendor artwork unverified.

v18A passed on Linux. Formatting, locked workspace build, all-targets Clippy with warnings denied, 1,427 passed and 33 ignored with the two fixture controls enabled. Desktop and MCP smoke, 142-workflow parity generation, Windows GNU compile check and 86 active fault/control pairs passed.
