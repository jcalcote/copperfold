# Schematic editing and reuse

[Public references and scope, reviewed 2026-12-18](../plans/0.8.0.md). [Workflow evidence](workflow-matrix.md#s2s4--2026-12-18).

## S2–S4 · Editing

- With objects selected use Edit → Duplicate (Ctrl+R). Click or Enter places another independent copy in the current project. Space and Shift+Space rotate the preview. Escape or right-click stops repetition. Use the existing paste designator preference. Each placement has independent undo. Children of interface groups are excluded.
- Edit → Select → Connection follows electrical naming. Copperfold also offers Physical Connection after selecting a wire, junction or ordinary label. Expand the selection only through drawn contacts on the sheet. Keep crossing interiors without a junction separate. A disconnected same-name label stays behind. Use existing connected drag and undo on the resulting group.
- Tools → Annotation → Annotate Schematics previews the numbering order. Across then down sorts by row and Down then across by column, within document order. Each prefix starts at the specified positive number. Preserve assigned names unless resetting duplicates or resetting all unlocked references. One lock protects a whole physical package. The sheet filter chooses packages and all units of an eligible package follow together. Explicit physical overrides reserve names. Close discards the preview. Accept Changes makes one undoable edit. Review PCB consequences through ECO.
- MCP uses existing copy, paste, drag and annotation commands. Optional `numbering` on `eda.schematic_annotate` accepts `start`, `columns_first` and `renumber`. Defaults are 1, false and false.

## S5–S6 · Channel paths

Design → Create Sheet Symbol From Sheet can repeat a child that contains other sheet symbols. Adding children to an existing repeated schematic is supported. Open the source and choose a compiled tab to inspect physical references. Use Editor to change all instances. In Synchronize Sheet Entries and Ports select a port and corresponding entry. Apply Port to All N Entries matches the selected entry's previous name across every sibling. Missing matches require individual repair and a name collision rejects the transaction. MCP uses eda.schematic_synchronize_channel_entries with source port and target entry IDs.

The original occurrence retains source IDs. Additional occurrences scope object IDs by each sheet symbol along their path. A copied child of BankB gets a BankB prefix on its channel suffix. Local nets follow physical scope. Supply names share connectivity only through actual interfaces or global declarations. Explicit symbols implement repetition here. Altium Repeat expressions, room replication and per-path overrides on descendants are open. Native validation and edits cap additional physical sheets at 4096 to bound multiplicative expansion.

Generate a disposable copy with `cargo run -p eda-engine --example controller -- /tmp/copperfold-controller` using a new directory. Open controller.edaproj and IO.edasch. This three-document regression fixture reuses the Power IO gate and test point, with shared supply stubs and open signal interfaces. It deliberately retains the original board for ECO review.

## S7 · Signal harnesses

Reviewed the public [harness reference](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses) on 2026-12-18. Use Place → Harness → Signal Harness, supply a link, type and comma-separated scalar entry names, then route the trunk. Escape finishes the path and again exits. Place → Harness → Harness Entry draws a diagonal breakout. Attach a labeled scalar wire to each used entry. The trunk never becomes a PCB net.

Copperfold uses the native bus geometry and a portable inline type declaration, shown as link and type on the canvas. Select a trunk and copy its declaration in Properties to use as the corresponding parent sheet entry and child port name. For example `@SPI1:SPI{MOSI,MISO,SCLK,CS}` defines one link, its type and four allowed scalar nets. Use exactly the same declaration at both interfaces. Different links may use the same type. Scalar labels still have normal net scope. Type conflicts, detached entries, ambiguous wires and undeclared members use ERC_BUS. Change the declaration by editing its label. MCP eda.schematic_place_signal_harness takes sheet_id, vertices, width_um and harness with link, kind and members.

Altium's separate harness connector body, definition file management, arbitrary port aliases, nested harnesses and bus-valued entries remain open. Do not interpret KiCad groups or bus aliases as this format.
