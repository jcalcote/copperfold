# U01 · Supply connections

[Contract](../specs/retro-u01-power.md) · [Plan](../plans/retro-0.4.0.md). Linux x86-64. 2026-12-22.

Independent design review returned af51012a. Blocking D1 conversion and identifier matrix. Major D2–4 placement, defaults, Move vs Drag, styling, persistence and imported identity. D5 classify passive flags and distinguish exception policies. Accepted de3f70f1. Follow-ups DC-063, 066 and 174–176.

Baseline 472fc88. Fresh native Supply project via project create. MCP placed two positive rails, one negative, four different grounds and a flag. Edited the first rail to +3V3 at (43,92) mm with a quarter turn. Undo and Redo restored all fields. Stale edit returned StaleRevision and blank name InvalidGeometry. Removed and undid the flag, saved, closed and read all eight records back identically. Prepared an isolated U1 with three off-grid terminals from the Power IO fixture for the desktop tutorial. This is an annotation test, not a regulator selection or simulation.

## Desktop and conversion

Linux X11 on disposable copies. Candidate 5b70b575. Three Page Ups, Active Bar GND right-click → GND, click, right-click exit. VCC → Tab paused with name focused, typed +3V3, Esc resumed, Enter placed. Repeated for +5V with the floating Resume control and pointer placement. Wired all three from pins using Ctrl+W. Save All and separate compiled readback gave U1.1 +5V, U1.2 GND and U1.3 +3V3 without joins.

Selected +3V3, Enter, renamed a custom supply name, Enter. Drag up/right retained the elbow. Two Undos. Delayed click on +5V, typed TEMP and canceled with Esc. Place → Power Port → PWR_FLAG, Space, Shift+Space, X, Y, placed on a live wire and undid. Context Place → Power Port → AGND, Space then two Returns produced two right-facing grounds. Undid both. Fixed a missing dropdown glyph with a chevron in b7ddc148.

Using the e9a2c2f engine, created two legacy globals VCC and vcc sharing one group, plus GND. The old executable accepted conversion and split the pair. On b7ddc148 double-clicked GND → Convert to Power Port → Power Ground and saved. Converting vcc to Bar reported the spelling conflict without dirtying. Reopened GND as Ground and confirmed original VCC group. MCP refused VCC with WireEdit at unchanged revision and sheet, accepted GND. On the wired example Ctrl+drag detached +3V3 (zero pins), Undo restored it. Normal drag with Space and X kept the wire attached. Undo restored geometry. Double-click exposed visibility, mirror, position and color.

Fresh MCP supply exercise placed nine objects including a mirrored bar with a hidden name. Found eight power ports and one flag. Renamed, moved, rotated, undid and redid. Stale revision, blank name, both flag/supply transitions and flag rename refused. Delete, Undo, save and reopen retained records. Synthetic KiCad input exercised renamed values, rotation, mirror, embedded definitions without external libraries and unknown AUX warning.

## Independent implementation review

Returned b7ddc148. Blocking P5/D4. Local:PWR_FLAG with a power input and custom supply value silently became a flag. Offset and wrong-role stock pins were accepted. NAMEGND123 was mistaken for ground. Major P2/D4. Earth and Ground with hidden names printed identically, also reproduced in rasterized PDF. Corrected together. Reviewer accepted 1f47a7c9 after eight focused tests, independent imports rejecting all three unsafe definitions, warning on unknown artwork, retaining +3V3, -5V, GND, GNDA and PWR_FLAG, and checking distinct published SVG graphics.

Unverified manually across all paths includes Alt constraint, Permanent preference combinations, all styling options, copy/paste, repeated channels and other operating systems. No live Altium comparison.

On final candidate 1f47a7c9 repeated the nine-object MCP and synthetic import tests. Rendered the schematic PDF with pdftoppm. Earth has a surrounding circle, Ground has descending bars, and analog and chassis symbols are distinct.

Grouped acceptance 1f47a7c9. Logs target/retro/u01A. Pinned fmt, locked workspace build, all-target Clippy with warnings denied, workspace tests (1,242 passed and 33 ignored with opt-in fixtures, first attempt interrupted with exit 143 and retried unchanged), MCP and desktop smoke, parity generator, Windows GNU cross-check and all 84 rule fault/control pairs passed. No native Windows or macOS run.
