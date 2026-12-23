# Schematic editing and reuse

[Public references and scope, reviewed 2026-12-18](../plans/0.8.0.md). [Workflow evidence](workflow-matrix.md#s2s4--2026-12-18).

## S2–S4 · Editing

- With objects selected use Edit → Duplicate (Ctrl+R). Click or Enter places another independent copy in the current project. Space and Shift+Space rotate the preview. Escape or right-click stops repetition. Use the existing paste designator preference. Each placement has independent undo. Children of interface groups are excluded.
- Edit → Select → Connection follows electrical naming. Copperfold also offers Physical Connection after selecting a wire, junction or ordinary label. Expand the selection only through drawn contacts on the sheet. Keep crossing interiors without a junction separate. A disconnected same-name label stays behind. Use existing connected drag and undo on the resulting group.
- For logical numbering and lock review use [Annotate Schematics](#y02--2026-12-23). Review physical PCB changes separately through Update PCB Document.
- MCP uses existing copy, paste, drag and annotation commands. Optional `numbering` on `eda.schematic_annotate` accepts `start`, `columns_first` and `renumber`. Defaults are 1, false and false.

### Y02 · 2026-12-23

[Contract](retro-y02-annotation.md) · [Checks](../verification/retro-y02-annotation.md). In **Tools → Annotation → Annotate Schematics** choose a traversal, Part center or Designator and the scope, processing order and first positive index for each sheet. Select components before opening if you plan to include or ignore the selection. The diagram shows the traversal. The list follows the chosen order.

**Update Changes List** fills unassigned references. To renumber existing parts first choose **Reset All** or **Reset Duplicates**. Check the proposed question marks, update the list and inspect counts and affected units. The reference lock applies to the package. The subpart lock protects the individual unit assignment. Excluding one sibling protects the entire package. Retained references and explicit channel overrides reserve names regardless of case. **Accept Changes (Create ECO)** opens the review. Validate Changes, then Execute Changes for one undoable edit. Closing before execution leaves the drawing unchanged.

The last successfully calculated settings are available during this project session. **Annotate Schematics Quietly** uses them on unset references. The direct reset commands and **Force Annotate All Schematics** ask for confirmation. Direct actions take a fresh selection and do not replay lock edits or package completion.

The engine estimates caption bounds before display collision avoidance using one em height and 0.55 em per character. Automatic captions start 0.5 mm from the symbol. Visible captions can shift the Part center and therefore the numbering order. Manual offsets follow rotation and reflection. The public documentation does not specify font metrics or exact tie resolution.

### Y01 · 2026-12-23

[Sources and checks](retro-y01-duplicate.md). Select whole objects before **Edit → Duplicate** or **Ctrl+R**. A valid pickup replaces the clipboard with the project-scoped source, including when you cancel before placing. It chooses the leftmost then uppermost captured anchor in either Clipboard Reference mode. Rotate or mirror the preview and repeat at the new pose. **Tab** pauses for Properties. **Ctrl+V** later starts from the original orientation. A filtered selection, child caption or segment alone cannot start a stamp. Recheck the sheet and revision before placing.

Changing sheets or refreshing after another edit clears partial selections with feedback. Reselect a segment before editing it. The editor checks a hierarchical deposit against the full project while showing the active sheet.

**Select Connection** on the Active Bar and **Edit → Select → Connection** start a target pick. The **S** menu also offers it. Click a wire or net label to select the local drawings on the named net and dim unrelated objects. **Shift+C** clears dimming. For just the touching run, select a whole wire, junction or ordinary net label first and choose **Physical Connection** in the Select menu. If the filter excludes objects in that run, restore those object types before retrying.

### R05 · 2026-12-21

[Placement, shortcuts and annotation sources](retro-05-editing.md). Tab during component placement pauses the preview and selects the designator. Choose the mapped footprint and caption visibility in Properties. Resume before placing. The comment is local display text and the engineering value remains the package value. Hiding a caption leaves the field intact. Edit the committed component through Properties. A component lock protects its position, value, captions and removal.

Use Edit → Move, the Move menu on the Active Bar or the schematic context menu to pick up a part. Always Drag sets the direct pickup default. Ctrl reverses pickup and Alt restricts movement to one axis. Drag Orthogonal and center pickup are schematic preferences. G and Shift+G cycle the metric and imperial snap steps. Arrow keys move the schematic cursor. Shift multiplies the stride by ten. Ctrl+arrows nudge the selection. Align moves the parts independently of attached wires. Review the resulting connectivity. Ctrl+Shift+L/R/T/B select edges, H/V select equal spacing and D selects grid alignment.

Cut, Copy and Paste are available from Edit, the sheet context menu or Ctrl+X/C/V. Enable Clipboard Reference to pick the anchor before copying or deleting. With it off, keyboard capture uses the sheet cursor and menu capture uses the leftmost then uppermost captured point. Cut removes the whole selection only after successful capture. Canceling a subsequent Paste leaves the Cut in history. Paste once with click or Enter. The ordinary clipboard carries the project ID and cannot cross projects. Use portable snippets to transfer dependencies. MCP updates to part options preserve omitted fields.

During Move Selection, Drag Selection, Duplicate and Paste, use X or Y to reflect the group around the pickup point and Tab to pause in Properties. During Drag Selection, Ctrl+Space changes preferred wire bends and retains the group's orientation. Obstacle and connectivity checks still apply.

## S5–S6 · Channel paths

[Y03](retro-y03-channels.md) · 2026-12-23. Navigator Full Tree nests each physical instance beneath its own parent. Compiled tabs are read only in Copperfold. Choose Editor to make a shared change. New ambiguous channel names are rejected even on empty sheets. Existing collisions can be repaired.

Design → Synchronize Sheet Entries and Ports initially shows just the mismatched symbols. The symbol context command stays local. Clear the filter to inspect all links. Changes take effect immediately. Undo reverses the command, including a complete sibling batch. Unlink only changes the comparison for that entry and port.

Design → Create Sheet Symbol From Sheet can repeat a child that contains other sheet symbols. Adding children to an existing repeated schematic is supported. Open the source and choose a compiled tab to inspect physical references. Use Editor to change all instances. In Synchronize Sheet Entries and Ports select a port and corresponding entry. Apply Port to All N Entries matches the selected entry's previous name across every sibling. Missing matches require individual repair and a name collision rejects the transaction. MCP uses eda.schematic_synchronize_channel_entries with source port and target entry IDs.

The original occurrence retains source IDs. Additional occurrences scope object IDs by each sheet symbol along their path. A copied child of BankB gets a BankB prefix on its channel suffix. Local nets follow physical scope. Supply names share connectivity only through actual interfaces or global declarations. Explicit symbols implement repetition here. Altium Repeat expressions, room replication and per-path overrides on descendants are open. Native validation and edits cap additional physical sheets at 4096 to bound multiplicative expansion.

Generate a disposable copy with `cargo run -p eda-engine --example controller -- /tmp/copperfold-controller` using a new directory. Open controller.edaproj and IO.edasch. Interfaces.edasch carries independent bus and SPI connector pairs placed from portable blocks. This four-document regression fixture reuses the Power IO gate and test point, with shared supply stubs and open signal interfaces. It deliberately retains the original board for ECO review.

## S7 · Signal harnesses

Reviewed the public [harness reference](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses) on 2026-12-18. Use Place → Harness → Signal Harness, supply a link, type and comma-separated scalar entry names, then route the trunk. Escape finishes the path and again exits. Place → Harness → Harness Entry draws a diagonal breakout. Attach a labeled scalar wire to each used entry. The trunk never becomes a PCB net.

Copperfold uses the native bus geometry and a portable inline type declaration, shown as link and type on the canvas. [Y04](retro-y04-harness.md), 2026-12-23. Start from Harness Connector or Signal Harness. Set the link, type and scalar entries or reuse a project harness. Click to start and size the gathering edge by drawing the trunk. In Properties choose Edit Harness Connector to revise a declaration. Attach a port and sheet entry to the matching trunks. Confirm inferred type on hover or pick a project harness explicitly. Use Design → Synchronize Sheet Entries and Ports to reconcile the terminals. If you change a type, revise each affected trunk too.

For example, the stored declaration `@SPI1:SPI{MOSI,MISO,SCLK,CS}` defines one link, its type and four allowed scalar signals. Order and ASCII case do not distinguish membership. Different links may use the same type. Scalar labels retain normal net scope. A conflicting member set invalidates the type across all affected trunks. Detached entries, ambiguous wires and undeclared members also use ERC_BUS. MCP eda.schematic_place_signal_harness takes sheet_id, vertices, width_um and harness with link, kind and members.

Altium's separate harness connector body, definition file management, arbitrary port aliases, nested harnesses and bus-valued entries remain open. Do not interpret KiCad groups or bus aliases as this format.

## S8 · Local snippets

[Y05](retro-y05-snippets.md), 2026-12-23. Select circuitry on one editable schematic. Use Tools → Convert → Create Snippet from selected objects, the Snippets context submenu or + in Design Reuse. Set a name and optional description. The Path control lets you choose a local folder or create a subfolder. The default is Snippets beside the preferences file. Saving never overwrites another item.

Open a target schematic. Open Design Reuse from Panels, Edit or Place → Reuse Block. Search by name or description, inspect the circuit under Details and choose Place on the selected item or its menu. Properties edits the stored metadata and location. Refresh after external changes. Space rotates counterclockwise and Shift+Space clockwise. Click or Enter places once, Escape cancels. Repeat Place for another independent copy. Check annotations and shared net names before updating the PCB. The ordinary clipboard remains available.

The .edasnip JSON payload carries a versioned library subset, including multipart family definitions, referenced footprints, embedded models, symbol swap groups and catalog bindings. Review distribution rights before sharing. The selection excludes sheet interfaces, external documents, project purchasing approvals, unrelated library objects and routed PCB data. Labels and power names retain their ordinary electrical scope. Reused IDs with different library definitions block the operation. No forced replacement. New drawing identities, bindings and library changes commit together. MCP uses eda.schematic_copy_selection with portable true and the existing eda.schematic_paste_selection command. Ordinary clipboard paste stays in-project.

## S9 · Sheet presentation

Public references reviewed 2026-12-18 include [document setup](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document), [drawing objects](https://www.altium.com/documentation/altium-designer/schematic/drawing-objects) and [text](https://www.altium.com/documentation/altium-designer/schematic/text-objects).

[Y06](retro-y06-drawing.md), 2026-12-23. Place → Text String starts a floating annotation. Press Tab to set content, size, emphasis and orientation. Resume, click or press Enter to place, then repeat or Escape. Space and Shift+Space rotate in opposite directions. Select and press F2 to revise the text directly. Double-click opens Properties. Place → Drawing Tools offers a rectangle or ellipse between opposite corners or a series of independent line segments. Space cycles line modes. Backspace retracts the previous point. Finish with right-click or Escape.

Select outlines to edit location, dimensions and stroke. Drag handles to resize or drag away from a handle to move. Select several decorations to move or copy together. Use Selection Filter to separate electrical objects and decorations. Click empty canvas and expand Sheet text and drawings in Properties to access items by list. Drawing elements have no electrical identity, even on wire ends. MCP eda.schematic_set_drawing replaces the whole sheet's notes and graphics lists at the expected revision. Read both lists first. Empty arrays clear the corresponding content.

In Document Options, Save Template writes draft page settings to a fresh local .edatemplate file. Use Design → Sheet Templates → Local or Page Options to review a copy. Apply to this sheet retains its title, revision, document number, Drawn By and drawing content. This is independent of new-sheet defaults. Custom template artwork, managed updates, text frames and Altium file interchange remain open.

### New sheets from local defaults · 2026-12-21

See [R01d2a D1–D3 and dated reference links](retro-01-defaults.md). Save Template keeps parameter expressions in title, number and revision while removing their literal values. Drawn By retains its literal value or expression. Explicit Load Template still keeps the three destination fields. The current page format requires a complete page and style. Unknown additions need an explicit reader before adoption.

For a desktop default, Preferences stores the registered paths and the chosen source's file identity and byte digest. Discovery reserves project directories for explicit From File selection. A registered file can be forgotten after revocation without modifying the file. Only unregistered loose page templates outside project directories support confirmed physical deletion. Source review requires an ordinary unlinked file of at most 128 MiB. After replacement, review the file and confirm again. An unavailable default allows cancellation, standard settings for this addition, or a return to Preferences to repair the choice.

A native single-sheet document supplies page settings and copies of notes, lines, rectangles and ellipses. The copy is editable independently through Sheet text and drawings. Neither the graphics nor the notes have stored IDs. Literal Drawn By from this input is discarded along with the other literal title fields. The desktop sends only the reviewed values to the revision-checked root addition or blank child command. The root follows the existing pending membership and grouped first save. Child creation groups the new sheet and parent symbol as before. Project parameters resolve on display and publication. A saved destination requires no profile, original libraries or template file. Linked template artwork, managed update and removal and sheet parameter modes remain R06 work.
