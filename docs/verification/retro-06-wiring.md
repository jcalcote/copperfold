# R06 · Page setup and wire editing

Baseline b5b4caf · 2026-12-21 · [Contract](../specs/retro-06-wiring.md)

## Design review

The independent reviewer compared the original tag, desktop and compiler paths with public connectivity, placement, tutorial, shortcuts, preferences, sheet and property panels. Expanded standard/custom images, video timings and a modern manual junction placement entry remain unconfirmed. No licensed application comparison.

| Finding on 21e40940 | Disposition in amended contract |
| --- | --- |
| D1 blocking | Protect bare crossings from a label or interior vertex joining unrelated nets, check junction deletion and undo. |
| D2 blocking | Separate ordinary label and supply names while retaining existing file semantics. |
| D3 major | Distinguish display, snap and electrical grids, units and page metadata. |
| D4 major | Replay tutorial sequence, alternative entry, feedback and Auto Wire recovery. |
| D5 major | Define segment deletion and cutting modes, markers, short wires and tagged interior gap. |
| D6 major | Require repeat numbering, anchor, text style and label editing controls. |
| D7 major | Pin the tagged branch, insertion, data comparison and full MCP checks. |
| D8 | [DC-052–056](../plans/deferred-capabilities.md) track separate goals. |

## Baseline

On a Linux KWin X11 copy of the tagged Power IO fixture used Ctrl+W, click, Shift+Space twice, Enter, Esc twice. Any Angle produced the 29th wire. Edit → Break Wire, click at its midpoint. The status promised a two-step cut. Attached MCP readback showed no change at revision 1 and no explanation. Undid the new wire before closing.

On b5b4caf created a blank native project through the CLI. With stdio MCP placed isolated horizontal wires 0–2 at y = 10, 20 and 30 mm from x = 20 to 50 mm. Attached ordinary AGND, ordinary agnd and stock analog ground respectively at the left endpoints. Added vertical wire 3 through (75,20) and horizontal 4 across it. Saved and independently reloaded the files with load_project and compile. The original partition was {0,2}, {1}, {3}, {4}. An explicit junction joined only 3 and 4 and deleting it separated them again. Retained a disposable copy of this old-format project for the upgrade test.

Scope clarification. [Project Options](https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options) checked 2026-12-21, Automatic and Global. R02 membership D2 and R06 D2 apply together. Global connects equal ordinary labels on independent sheets. Switching to Flat localizes them. The separation of local label and supply namespaces in new projects applies in both cases.

## Architect checks on first candidate

Linux X11, isolated KWin, tagged routed Power IO. Readbacks used MCP attach. Before each independent experiment restored the original objects with Undo.

- Edit → Break Wire at TP4–U2. Red cutter at pointer. One click left 393700 native units of gap at 0.5 mm grid × 2, 28 to 29 wires, unchanged 20 labels, 8 junctions and 35 bindings. Escape then Ctrl+Z restored all compared lists exactly. Repeated the baseline Ctrl+W Any Angle experiment. Enter cut the diagonal at its midpoint into two nonzero fragments, 29 to 30 wires.
- Selected +5V U1–J2 and dragged down 1 mm. The four branches, four junctions and rail label all followed by 393700 units. Dragging to 7.5 mm was valid just short of J2-2 at 7.62 mm. After undo, dragging through the pad to the next step left revision 5 and the accepted geometry intact.
- P N, Tab opened Properties with NET selected, typed D01, Resume Placement, clicked twice then Esc. Readback D01 and D02 on separate anchors. Two undos removed them. G changed 0.5 mm to 1 mm (393701 units), Shift+E toggled independently. Undo restored the grid.
- Fresh blank CLI project, background stdio. Validated all 13 R06 input schemas against representative request objects. Each unknown ID rejected unchanged, successful command advanced once with changed document, stale replay rejected unchanged. Grid, page, wire, vertices, segment, junction place/move/delete, label place/edit/delete, break and delete wire reached revision 13.
- Repeated the AGND test. New project after save and independent reload yielded {0,1}, {2}, {3}, {4}. Adding then deleting a junction joined and separated only 3 and 4. Old file reloaded through the candidate engine still returned {0,2}, {1}, {3}, {4}.
- Fresh tagged copy, Ctrl+W created one horizontal wire in free space. Components → 1k project part, Space turned R2 horizontal. Two green contact rings and Insert in wire appeared. Click, Esc left 18 components, 30 wires and 37 bindings. One undo returned 17/29/35 with exact lists. Repeated with LM7805CT/NOPB. U3 pins 1 and 3 cut at the same positions (native X 16322796 and 22259804). Pin 2 projected below. Readback 18/30/38, then two undos restored original 17/28/35. The preview caption overlapped the part value at whole-page scale.
- Tagged hierarchical copy. From the blank-sheet Properties panel switched the parent from custom landscape to A4 portrait. Set title Wire06, number 123, revision B and drawn-by R06. Apply Page Options, Save All, close. The child's e2c3c3bf and board's 37db9aad SHA-256 prefixes remained unchanged. Reopened by CLI for schematic PDF. Poppler reported 595.276 × 841.89 pt on page one and 566.929 × 453.543 pt on page two. Text extraction confirmed all four parent fields and 1/2.

## Independent review · b9da9789

Changes required. The reviewer exercised Linux X11 and MCP on separate disposable copies. Duplicate-name ECO for a tagged fixture with and without the explicit new mode, stale refusal, direct ambiguous label refusal, Ctrl+W, P N, Tab, D01/D02, X/Y/Space and inline rename passed.

- IR1 blocking. Cutting the (30000000,10000000) diagonal at its midpoint with gap 393700 detached KEEP at (3000000,1000000) outside the cut. The rounded fragment missed the original line.
- IR2 blocking. On the horizontal through a bare X at x = 15000000 a gap centered at 15500000 with length 1000000 exposed a new endpoint that shorted the vertical.
- IR3 blocking. Renaming D[0..3] at a bare X to KEEP silently connected both wires.
- IR4 blocking. An indexed port D[0..3] defeated the same check for a new scalar label.
- IR5 minor. An ambiguous label diagnostic erroneously described a component insertion.
- IR6 minor. Architect found the insertion caption obscured the regulator value and third connection preview. Included in the same batch.

### Independent retest · a0587cac

IR1–6 fixed. Same probe gave endpoint (14813253,4937751), KEEP attached, two islands. CutWire, MCP BreakWire and redundant vertex segment removal refused to short the X without changing revision or undo history. Both indexed bypasses and a direct scalar placement were refused through desktop MCP. The message began with Ambiguous crossing and explained Place → Junction. Explicit join and subsequent attachment succeeded. At 1280 × 800 the regulator caption cleared its value and pin 2. Placement left 18 components and 30 wires. One undo restored 17/29 including the original wire ID and endpoints.

Additional architect input on this build. Held primary on selected loose wire then Insert. In the indexed table set Y of the new middle point to 100 mm and applied. Held the new point and pressed Delete. Original endpoints restored. Break Wire, Space to Fixed length, Enter cut 393701 native units. Undo. Segment mode outlined the full wire in red, Enter removed that wire only. Undo through creation restored the original five lists at revision 10.

### Qualification limits

Linux X11 only. No live Altium comparison. Orthogonal crossover bridges and indexed handles for placement-time T splits are the evaluated model. Slanted bridge rendering and split-on-drag are outside that demonstrated coverage. Automatic label side choice on the canvas still defaults to left in print. Font controls here cover size. Page dimensions display in mm and electrical radius in pixels. The exact vendor tutorial, every alternate menu path, arrow increments, off-grid hotspot precedence, every style combination, Auto Wire blocked recovery and the full set of multi-selection and rejected insertion gestures have not been independently observed. Keep remaining interaction checks open for release reconciliation. See [the register](../plans/deferred-capabilities.md) for independent tasks.

### Integrated correction · e44168f4

IR7 blocking. The first combined run (wireA on a0587cac) passed format, build and Clippy. Its one failed test was library_import::kicad_stacked_supply_connects_both_lands_and_preserves_process_windows. An automatic name could suppress ERC_REQUIRED_PIN_UNCONNECTED for one visible supply pin with hidden lands. The fix requires distinct visible physical package contacts for unwired automatic naming in new native projects. Kept the original failing test. The independent reviewer reran the stacked case, repeated contact and visible pair naming through designator change, and imported KiCad NetD1_A and NetD2_A preservation. All passed.

Combined e44168f4 (target/retro/wireB) passed fmt, locked workspace build, all-target Clippy with warnings denied, 1073 tests with 20 ignored, MCP and Linux desktop smoke, parity validation and Windows GNU compile check. Windows and macOS interactions unobserved.
