# Multilayer boards

Implemented subset for 0.5.0. See [ADR 0045](../adr/0045-layer-stack.md) and [desktop evidence](workflow-matrix.md#w08-24).

## Stackup

[R03b-S](retro-03-stackup.md) revises the editor and material data using the public tutorial and chapter reviewed 2026-12-21. The PCB owns one **[Stackup]** document view. Open it with **Design → Layer Stack Manager** or right-click a visible layer tab. Use **Panels → Properties** for board settings and the selected row. Choose bottom tabs to see construction, via types and impedance. **Tools → Measurement Units** or Ctrl+Q cycles mil, inch, µm and mm for the construction grid. The engine stores construction thickness in µm with 1 nm resolution. Estimates, via land overrides and total thickness have their own labelled units.

Use Edit, the toolbar or a layer row's context menu to insert a foil and its dielectric adjacent to the selected row, move an inner foil with its lower gap, or remove it. Top and Bottom stay outside. Remove drawing, copper, plane and drill references before deleting a referenced layer. Presets replace physical construction values. They keep compatible plane nets and via definitions by foil identity. A preset is unavailable if it would remove a plane, a via type or land override, break microvia adjacency or change the foils in a partial drill span. Review Signal / plane and Via Types before changing those dependencies.

### Materials and symmetry

Type a label or use **… → Select Material**. Finish or cancel a Stackup dialog before saving, closing, switching views or changing history in any window. The choices are existing board labels for the same role plus one tutorial example per role. These editable identifiers supply no manufacturer, thickness, roughness, loss tangent or dielectric constant. Set thickness and relative permittivity independently. Each dielectric belongs below its foil. An absent surface measurement appears as a dash. Board thickness excludes masks, paste and overlays.

Enable **Board → Stack Symmetry** for even copper counts. Review differences and mirror the top half down, the bottom half up or cancel. This pairs mask labels and imported mask thickness, foil labels and copper thickness, and gap properties. The central gap belongs to itself. Copper names, nets, via types and identities stay independent. Adding or removing foils in pairs preserves the central gap. Release symmetry before reordering. Whole-stack replication and material libraries remain deferred under LAY-002.

### Publish and close

Grid and Properties edits stay private. Use Undo and Redo in Stackup for local changes. **File → Save to PCB** or Ctrl+S transfers the complete draft into the shared design and resets draft history. The PCB and any updated job still need a disk save. Use board history to undo or redo an applied change. A changed owner revision blocks a dirty transfer. Review and explicitly reload to abandon the draft. A clean view follows the PCB. Close a dirty Stackup alone to choose transfer to the PCB or discard. Cancel keeps the draft. Save All confirms transfer and includes the resulting board and affected job. Closing the parent includes dependent editors. Resolve dirty Stackup before copying or renaming.

Choose a board net in Signal / plane to dedicate an inner layer. The generated plane follows the board perimeter and respects clearances, cutouts and keepouts. To split it, place an ordinary higher priority polygon for another net. Follow normal dead copper rules. Disable dead copper removal on a deliberately isolated split if needed. A plane cannot carry signal tracks. A positive plot shows the resulting copper.

## Routing and pad stacks

Use the layer tabs, Ctrl+L or keypad star. Single-layer display, visibility, layer sets and route pickup use the board stack. Switch layers at a waypoint to route through a via. For a new transition the router prefers the exact pair, then the shortest defined span reaching both layers, then the through barrel. A wider span requires clearance on every foil reached. A coincident via covering both foils can be reused. A plated through pad connects all foils. Crossing traces on separate foils remain separate.

On Via Types, choose the upper start foil and the lower end foil. Select Microvia only for adjacent foils. The definition supplies the default process on that span. Imported holes can carry an explicit drilling method. Physical order identifies the pair. It does not specify a laser entry direction. Select individual foils to override the round land diameter in µm. Other foils use the via size. Manual via placement can choose a defined span. A free round Multi-Layer pad with equal width and height has per-foil overrides under Pad stack. Each diameter must exceed the drill. Each plated stack has a common annulus, optional wider lands and one drill.

### Editing a used stack · 2026-12-22

See the [reviewed workflows](retro-v08-stack.md) and [occupied-pair decision](../adr/0138-occupied-drill-pairs.md). Use **Via Types** and select the row name to edit First and Last in Properties. The through pair is always available. Mirror is an optional symmetric-stack operation. To recover missing definitions in an older board use **Tools → Create Via Types from Used Vias** and inspect the draft before saving. Preserve the layer names, process and dimensions of used holes. If a stack change would reinterpret a hole, restore the draft definition or revise the affected vias explicitly before publishing.

Choose **Insert Layer Below → Plane** and a net. Copperfold requires a net before publishing a plane. Activate its tab and double-click the plane copper to change **Connect to Net** in **Split Plane**. This changes the base plane assignment. Positive polygons still define separate areas.

## Lamination review

Open **Design → Layer Stack Manager → Via Types**. The live review includes placed holes and proposed types. Numbers follow physical order from L1 at Top. The review refreshes after edits. A conflict identifies the drill pairs to change. Remove an unused type, use separate subassemblies or nest one span inside another. Removing a definition does not remove drilled vias. Review placed vias separately before manufacturing.

For conventional mechanical drilling, each partial span represents an assembly drilled through before it joins the remaining layers. Coalesce identical spans. Disjoint spans may share a stage. Nested spans require the inner assembly first. Spans sharing just an endpoint or crossing without containment conflict even if their XY positions differ. For example, L2–L4 and L3–L5 both require part of the same stack. The review gives a representative conflicting pair per affected span. Resolve and recheck to reveal further dependencies.

On even-layer boards, check whether each span covers whole double-sided cores. An even start and odd end fit a standard build with the first core at L2–L3. An odd start and even end fit a reversed build with the first core at L1–L2. Incompatible alignments or odd foil counts produce warnings. For odd layer counts only the ordering check applies. Through holes are drilled after lamination. Microvias are listed separately for process review. The displayed stages describe drill dependencies, not a complete press schedule.

Batch DRC, MCP drc_run and the DRC report use DRC_VIA_LAMINATION for **placed** mechanical spans. Findings carry affected via IDs and a representative position. Process warnings allow design edits and export. Neither an empty report nor a proposed build establishes manufacturing approval.

[Altium's stack manager](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack) informs the Via Types location. [Eurocircuits' mechanical build examples](https://www.eurocircuits.com/tips-tricks/blind-and-buried-vias/) inform the two candidate constructions. Both reviewed 2026-12-17. The advisory and stage display are Copperfold extensions. See [ADR 0046](../adr/0046-lamination-review.md).

## Data and outputs

Native Board/Data record 40 field 17 stores optional JSON `stack_details`. Old files default to symmetry off, unassigned masks and foils and existing gap names. Foil labels use physical layer keys. SetStack retains labels on surviving keys, retires deleted keys and rejects incompatible symmetry. Desktop PublishStack changes details and rows atomically. With no explicit construction, `implicit_gap` records the gap label without changing the project mechanical override. The grid shows provisional 35/1530/35 µm values in this case. Review and confirm a different effective thickness before publishing an explicit construction.

[M8Q Q1 and QD5](013-m08q.md) · 2026-12-25. A KiCad construction with two or more foils carries copper thickness, material labels, dielectric thickness, material and Dk, solder mask material and thickness and the surface finish instruction. Thickness fields accept up to three decimal places in µm. Existing whole values still serialize as integers. Clear a mask thickness to leave it unspecified. Explicit zero is distinct. Edit effective values in Layer Stack Manager. Imported boards start with symmetry off.

A single effective gap sums successive dielectric sublayers and takes the last supplied label and Dk. Review the conversion notices before relying on estimates. Inspect the original order, composition, constraints, coating properties, loss and board thickness under original KiCad data or in `process-notes.txt`. This record stays attached to the source design, independent of edits, renames, deletion, reordering and symmetry operations on native layers. Only effective copper and gap thickness contribute to rigid stack Z. Mask thickness, finish, legend and paste declarations add no physical or drill level. Surface finish and other process instructions are informational. They confer no manufacturing or electrical waiver.

The engine command SetStack and MCP tool eda.pcb_set_stack replace the ordered rows atomically at the expected revision. Read board.stack from the PCB document. An absent stack means legacy Top and Bottom. Each row has layer, name, copper_um, dielectric_um, material and dk_milli (4200 means 4.2). Bottom has zero dielectric. Optional plane is a board net UUID. An optional via_types array on a start row contains end, micro and lands_um pairs such as [["inner_1",650]]. Layer keys are top_copper, inner_1 through inner_62 and bottom_copper. A primitive uses face {"inner":1} for one inner foil, span ["top_copper","inner_1"] for a partial via or lands_um for a round through pad.

As of [2026-12-20](plot-drill-setup.md), new foils join only jobs that selected every previous copper foil. Intentional subsets and drill-only jobs keep their choices, including inactive jobs. Removed foils drop out. Select a replacement before deleting the last selected layer. Check every required layer before manufacturing. Stable file names such as inner_2_copper.gbr follow identity. Read stackup.csv for physical order. Plated through and nonplated programs retain their names. Partial and micro drills use physical numbering from L1 at the top, for example plated-L2-L3.drl or micro-L1-L2.drl. Review stack and process limits with the fabricator. Internal planes are positive Gerbers.

## Electrical estimates and limits

The Impedance tab uses the entered trace width and length and each signal row's copper, spacing and Dk. It estimates single-ended impedance, ps/mm and total propagation time. It assumes a continuous adjacent reference for outer microstrip or a homogeneous symmetric stripline between two reference planes. It tolerates 1 µm rounding between adjacent gaps. It does not check reference continuity. Asymmetric inner cases and invalid estimates are skipped. No differential field solve, frequency dependence, mask correction, impedance-driven width rule or delay enforcement is implied.

Material libraries, rigid-flex substacks, backdrills, drill aspect constraints, multiple via technologies per span, complete component-pad stacks, negative plane editing, plane-specific split inspection and stacked HDI process validation remain open. Push automation only moves eligible through vias. Mechanical preview includes the foil depths and surface drill openings. Detailed partial bore walls and blind cavities in STEP remain open. Buried-via IPC test access is unsupported. Inner artwork, advanced query scopes and full verification of high layer counts remain open.

## Public references

Reviewed 2026-12-16. [Altium layer stack](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack) covers the Design entry and manager tabs. [Pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) and [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) inform layer switching, spans and land overrides. [Internal and split planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes) describes the target plane workflow. The estimates use [Analog Devices MT-094](https://www.analog.com/media/en/training-seminars/tutorials/mt-094.pdf). No licensed Altium session or output was used.

## New PCB from a reviewed local file · 2026-12-21

[R01d2b P3–P5](retro-01-pcb-default.md) applies the supported native stack with its original keys, order, names, via definitions and physical data. A plane assignment requires source preparation. An implicit two-layer stack stays implicit and uses the receiving project's mechanical thickness override when present. The receiving project supplies global constraints with new applied identities. Net-specific updates still require ECO.

Adding the PCB expands complete two-face Gerber selections to every new foil, including inactive jobs. A newly added Output Job likewise starts with the board's full copper set. Existing subsets remain subsets. First save includes the changed job with pending membership. Discarding a draft board removes its automatic inner selections. [Plot and drill setup](plot-drill-setup.md) applies to release-managed Fabrication Gerbers individually. Each needs the outline and every physical foil. Manual folders, unlinked Gerbers and intentional Custom or Assembly plots stay independent.

### Inspecting deep boards · 2026-12-27

[Physical span contract](015-m09.md) · [Acceptance](../verification/015-m09.md). Via Types draws a schematic cross-section, not a thickness scale. Scroll foil rows under the header, use the arrows to see more types and select a barrel or header to inspect the definition in Properties. Through remains at the left. The count is placed vias. A definition with zero placements does not produce drill hits. Layer numbers follow physical order, even when a foil retains an internal identifier after reorder. In idle Ctrl+L the signal sequence can omit planes. The additional L number identifies physical depth in that case.
