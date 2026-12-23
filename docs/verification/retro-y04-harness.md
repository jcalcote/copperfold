# Y04 · Scalar signal harnesses review

2026-12-23 · e4853ccb · [Contract](../specs/retro-y04-harness.md)

## Independent discovery

# Y04 independent discovery • 2026-12-23

Public Altium Designer desktop documentation accessed 2026-12-23. Numbered observations are documented or visible in stills unless marked inferred. No installation, output files, videos or candidate examined. Stills have no timestamps. Bracket keys resolve below.

1. [H] A signal harness carries unrelated wires, buses and nested harnesses. Sequential indexed families also have the bus route. Connector type defines a reusable set of named entries. Type and entry names identify containers. Separate instances sharing a type can carry different nets.
2. [H, 85, 88] Desktop example has a dark menu row, left Projects tree/search and Projects/Properties tabs, active SchDoc tab, centered floating Active Bar, light faint square grid, scrollbars, split text editor below, coordinate/grid status and Panels button. Ports and harnesses are pale blue, thin scalar wires dark blue, labels red, component yellow. Broad harness strokes have diagonal slashes. A filled brace narrows to one tip with type text above and entry labels just inside the opposite edge. Examples include both orientations.
3. [H] Main or canvas context Place » Harness » Harness Connector, Harness Entry or Signal Harness. Also Wiring toolbar or hold Active Bar group and choose, last used promoted. Crosshair, click or Enter, repeat, right-click or Esc to leave. Tab pauses for Properties before first anchor (entry within parent), overlay resumes. Schematic Defaults includes Permanent control for retaining defaults. No distinct direct shortcut established for these three.
4. [H, 37, 44] Anchor connector tip then size to opposite corner. X/Y mirror before anchoring or while moving. Green corner squares resize both axes, edge midpoints vertically, tip/body moves. Dark searchable Properties shows X/Y with units, rotation, type with visibility eye, bus Full/Prefix, diagram, width, height, primary position, border and fill, entries table, font, Add and trash. Type is a movable child with Parameter editing. Docs show both Harness and * as initial text, so explicitly name the type.
5. [H, 50, 52] Float entry over connector and anchor opposite tip. Route one wire per entry. Selected text has a dotted box and small edge point. Harness Name, project Harness Type dropdown (blank for scalars, populated for nesting), font/color/style and negation options. Drag vertically, drag beyond boundary to grow parent, Ctrl-drag to transfer between connectors. Entries also editable in connector panel or text definition.
6. [H, S, 64] Route tip to port or sheet entry. Click/Enter starts and sets vertices. Shift+Space cycles 45°, 90°, any angle, Space swaps start/end for constrained modes. Status shows mode. Constrained preview includes a following segment. Electrical grid snaps to a blue cross with faint guide, configured in Document Options. Insert adds vertex, Backspace/Delete retracts last segment. Right-click/Esc finishes path, again exits.
7. [H, S, 65, 66, 68] Drag green endpoints, interior vertices or segments with other geometry anchored. Hold segment + Insert or vertex + Delete. Right-click numbered vertex to edit. Click selected segment for red end handles and SCH List editing. Hold away from vertices to move whole. Width/color and indexed editable X/Y table with Add duplicating focused coordinates and trash.
8. [H] Double-click or context Properties, select with Properties open or use Panels / View » Panels » Properties. Delayed second click for inline text, Enter or click away completes. Manual multi-selection, Find Similar Objects, SCH Filter and SCH List support bulk edits where common. Exact overlap cycling, duplication, cancelled partial geometry and connection retention across every move remain unverified.
9. [M, H] In hierarchical scope match child Port and parent Sheet Entry on the referencing sheet symbol. Place menu/context or Active Bar for both, Wiring toolbar for entry. Port anchors left then length, Space/Shift+Space rotate, X/Y mirror. Entry anchors on symbol edge. Design or relevant sheet/symbol context actions create sheet from symbol or symbol from sheet. Connected connector supplies type, read-only on defining port. Higher levels may be blank/editable. Hover checks type. Graphical Editing preference colors connected ports/entries like harness by default. Disconnect restores default color for port or untyped sheet entry.
10. [M, m] Revise port then Design » Synchronize Sheet Entries and Ports for project or Sheet Symbol Actions from symbol context. Tabs per symbol, unmatched entries and ports at left, links right, name/I/O/type columns. Select pair and push in either direction, add missing counterparts floating on target sheet, delete or unlink. Adjacent multi-row matching, unmatched-only filter. Changes immediate, undo separately per affected document. Type definition conflicts require separate correction.
11. [H, 85, 90] Projects > Settings > Harness Definitions Files holds automatically managed per-sheet ASCII .Harness definitions like SPI=SCK,MOSI,MISO,CS. Missing files regenerate on sheet open from connectors. LOCKED; before a definition protects it from graphical changes. Named connector-free use requires a definition retained by a connector somewhere or locked declaration. Preserve manually authored definitions.
12. [H, 87] Place » Harness » Predefined Harness Connector from menus/context. Left expandable open-project/type/member tree and wildcard filter, right optional Add Port (name HarnessPort, width or Auto), Add Signal Harness with length, alphanumeric sort, OK/Cancel. OK floats assembly for click/Enter. Port Actions and Signal Harness Actions offer placement by attached type.
13. [H, 88–90] Ordinary net naming unless a label on the harness overrides member names with label.entry, e.g. HARD.TCK. Local wire labels still connect locally. Navigator Net/Bus and Scope list individual sheet-interface members. Optional Class Generation applies only to labeled harnesses.
14. [V] Project » Validate PCB Project or Projects context Validate Project. Configurable severities, compiler squiggles/hover, Messages auto-opens on error/fatal, check manually for warnings. Exercise conflicting entry sets including locked edits, blank or invalid type ([]{}.:), unknown or absent type, multiple types, loose entries, wires touching body without entry, bus-style names on harness, typed object on wire/bus. Correct definition/type, align both ends or reattach at actual entry then validate again. No general automatic transfer veto established.
15. [T, K, N, t, n] Tutorial transfer sequence uses Design » Update PCB Document or PCB-side Design » Import Changes. ECO grouped enabled rows include nets and pin associations. Validate Changes gives green Check, resolve failures in Messages including missing footprints/pad mismatch, Execute Changes gives Done, Close. PCB panel Nets lists classes, nets and primitives. Dim/Mask, Select and Zoom isolate pads and connection lines, Clear resets.
16. **Derived SPI scenario** [H, M, R, T]. No dedicated end-to-end SPI tutorial found. Adapt documented JTAG reuse and Multivibrator transfer. Connect SCK/MOSI/MISO/CS on child to corresponding entries, port and matching parent entry, reuse type with reversed geometry and reordered entries on parent. Expect four separate matching pad pairs, no bundle net. Revise port, synchronize, break one entry against locked definition, repair, save/reopen, validate and repeat ECO. Add a harness label and verify all four renamed memberships. Case sensitivity, stale definition timing, post-rename ECO identity, exact focus, scaling and cross-document redo remain unverified.

## Public references

- H https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses
- V https://www.altium.com/documentation/altium-designer/schematic/design-validation
- M https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs
- S https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors
- R https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic
- T https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document
- K https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized
- N https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity

Original-size stills inspected. Orange callouts are editorial. Versions vary.
- 37 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Sch_Obj-HarnessConnector_Edit.webp
- 44 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/HarnessConnector_Prop_AD21.webp
- 50 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Sch_Obj-HarnessEntry_Edit.webp
- 52 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/HarnessEntry_Prop_AD22.webp
- 64 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Guided_Harness_20.webp
- 65 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Sch_Obj-SignalHarness_Edit.webp
- 66 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Sch_Obj-SignalHarness_SegmentSelected.webp
- 68 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/SignalHarness_Prop_AD21.webp
- 85 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/SignalHarnessDefinitionFile_AD19_0.webp
- 87 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/Dlg_PlacePredefinedHarnessConnector_AD18_0.webp
- 88 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/SignalHarnessNaming_Sch_AD18_0.webp
- 89 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/SignalHarnessNaming_Nets-highlight_AD18_0.webp
- 90 https://files.doc.altium.com/sites/default/files/wiki_attachments/320849/SignalHarnessNaming_Locked_AD18_0.webp
- m https://files.doc.altium.com/sites/default/files/wiki_attachments/323252/Dlg_SynchronizeSheetEntriesAndPorts_AD18_0.webp
- t https://files.doc.altium.com/sites/default/files/wiki_attachments/323238/Tutorial_Dlg_ECO_ExecuteChanges_AD24_10.webp
- n https://files.doc.altium.com/sites/default/files/wiki_attachments/324500/PcbPanel_Nets_AD18_0.webp?VersionId=1nSxmP3tCJ9.6VUEWa2VZOkVZ4CfWRv7

## Independent design comparison

y04d returned discovery before seeing ec0a53e4. Compared ce3b003c and e4853ccb, R07 H3, V02 and DC-061. Y04a maps to 1–8, b to 1/9–11/13–14, c to 13–16, d to workspace, Linux and adjacent scope. MCP, storage, placement setup and undo are local choices. Amendments independently accepted at f3215263 before coding.

- D1 blocking. A3 pins invalidation across all conflicting definitions and unordered compatibility. Require no remaining cross-sheet pairs even for names in common.
- D2 major. A1/A5 qualify connector creation, revision, targeting and gesture reuse. Tagged S7 uses inline geometry. Distinct independent bodies would enable a new object workflow. [DC-303 through 308](../plans/deferred-capabilities.md) retain this and adjacent goals. Class generation and SCH List stay DC-054 and DC-188.
- D3 major. A2/A6 require both sync directions, conflict recovery, terminal type and presentation on contact and detachment.
- D4 major. Compare stills 44/52/65–68/85/88 against target/retro/visual/{x,w}/y04base, 1920×1080 at 1×, client 1280×800, Sheet1 three PgUp near center. Main layout comparable. Raw declaration overflows Receiver, dark bus and generic Bus properties, missing connector in menu, local setup dialog. Require compact fields, visual distinction, errors and narrow check.
- D5 major. A4 pins exact pads and downstream history. Before changes the two-sheet control gave zero ERC and empty ECO. Blank board produced two components and four nets with eight distinct pads through MCP, no remaining rows after saving and reopening. This control alone cannot establish physical mapping or interaction.

## Candidate comparison

Code c7634ee4, additional test coverage at 75d8a19f. Local controls generated with target/retro/y04/build.rs from the A4 fixture. Both private desktops in target/retro/visual/{x,w}.

1. y04a. Three Page Ups. Tinted Receiver SPI1 · SPI fits, hover at contact shows type and four members. Blue slashed trunk, inline diamond with gathering strokes, diagonal breakouts. Properties shows Signal Harness, member list and edit button. Duplicate cs disables Apply and explains valid names. Blank Harness Entry gives guidance and leaves revision unchanged, Enter over blue trunk commits one entry. Escape exits, Ctrl+Z restores. Place → Harness → Harness Connector, Tab width/mode, resume, anchor, Space, Shift+Space, preview of dashed following segment, Enter, Backspace, Enter twice, Esc twice leaves one new slashed line and definition. Undo. Context Place submenu opens Signal Harness setup. Active Bar Wire right click exposes all three under Harness. Native V02 orange selection retained. No separate body handles.
2. y04b. From SPI_B on child only, Design → Synchronize Sheet Entries and Ports shows mismatched types. Apply Entry to Port reconciles the terminal pair. Ctrl+Z brings back mismatch. Apply Port to Entry, then select parent trunk, Edit Harness Connector → Use project harness → SPI_B, Apply. Save All and resize to about 900×620. After shutdown and reopen via MCP, both copies give zero ERC, empty ECO and correct four paired pads. Interface matching alone does not change the independent declaration.
3. MCP controls ops/change/map. Child placement rejects case duplicate before mutation. Valid placement adds one child trunk. Stale attempt rejected. Undo and redo count 1/2. One changed member gives ERC_BUS and four ECO rows, undo clears, redo restores. Reordering only the child port on e4853ccb produced duplicate, interface and single-pin findings and four proposed changes. Candidate clean. SPI_B child alone breaks the interface, repairing parent declaration and entry clears findings and leaves the exact pin map after save/reopen.

## Corrections

y04r independently exercised private X11 at 1280×800 and 900×610, compared REF-28 stills 44/52/65/66/68/85/88/m, ran six focused cases and checked invalid input, blank target recovery, cancellation, synchronization, reset and undo. No major findings. I1 connector caption crossed the trunk at Fit. I2 Receiver overlap picker revealed raw declaration and generic bus name. I3 architect observed Properties used dark blue when a legacy harness had a null color, so adjusting width could change tint.

Architect replay on 99d53b22 in y04c on both backends. Fit and three Page Ups show clear caption beside inline connector, overlapping targets offer Harness Connector and Signal Harness with compact captions. Properties swatch matches the trunk. From blank PCB, Design → Update PCB Document → Validate (six passed), Execute (six done), close and save. PCB Design → Import Changes reports no changes. Reopened via MCP and checked J1/J2 physical pad numbers individually, no aggregate net, no ERC. Symbol-context sync placement and cancellation with a missing typed peer, multi-pick in the live GUI, every V02 vertex operation and Messages navigation for these specific errors remain unverified. No Windows or macOS interaction claim.

y04r independently passed 99d53b22. Caption clear at Fit, three Page Ups and narrow Fit. Correct Receiver picker and width 500 → 800 µm with tint retained. Null override preservation inspected in code.

Final grouped gates 99d53b22, target/retro/y04g. Format, locked build, all-target Clippy with warnings denied, workspace tests (1,570 passed, 33 ignored), MCP, X11 and Wayland smoke, Windows GNU compile, parity 142, 86 paired rule controls and links passed. DC-061 verified within A6.
