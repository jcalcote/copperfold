# Placing multi-part schematic components

Implementation and verification updated 2026-12-06. A designer can place each gate where its circuit reads naturally, wire the power unit on another sheet, and buy and lay out a single IC. The acceptance component is a 74HC02 with four NOR gates and a separate supply unit. Public Altium documentation defines the interaction reference. The following contract includes the placement, editing and library workflows. The verification record below identifies the exercised cases and remaining boundaries.

## Choose and place a unit

- **Place → Part** (P, P) opens Components. Select a library component, then choose the part beneath the symbol preview. The preview changes artwork, pin names, numbers and inversion marks for the chosen unit. The footprint preview continues to show the complete device. Any available placement entry point carries the chosen unit onto the sheet. Altium documents one placement for drag-and-drop and repeated placement for the Place command. [Searching for and placing components](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components)
- Show the base designator and selected part on the cursor. Space rotates, X/Y mirror, Tab opens placement properties, click commits and Esc or right-click ends placement. A part may be the first one placed regardless of its letter. Each placement has its own sheet, position, orientation and undo step. Altium documents automatic lettered suffixes when the starting designator is assigned, unannotated parts resolved by annotation, and a configurable alphabetic or numeric suffix. [Working with placed components](https://www.altium.com/documentation/altium-designer/schematic/placed-components)
- **Copperfold proposal for repeat and resume.** After a click, offer the next available unit of the same physical package in library order, skipping occupied or empty units. Once exhausted, preview the first unit of a new package. Allocate that package on click. Esc cancels only the floating preview. Returning later, even on another sheet, must let the designer explicitly choose an existing package with free units or start a new one. If U1 and U2 both have a B available, show that choice. The public guide does not settle every rollover and resume case.
- For a placed part, expose **Part** in Properties and **Edit → Increment Part Number** or **Part Actions → Increment Part Number**. These reassign the selected occurrence to another available unit. Placing the next unit creates a separate occurrence. Preserve that distinction in the preview, undo history and shared commands. [Placing a multi-part component](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components#placing-a-multi-part-component)

## Component definition, import and persistence

A library definition owns the physical pin inventory, footprint choices and ordered unit definitions. A unit owns its symbol geometry, anchor, visible pins and default part lock. Handle identical-looking gates with different pin numbers and heterogeneous units such as an amplifier and its supply section. Altium also supports shared pins through Part Zero, explicitly named hidden power connections, and display modes that can change the graphic or present the entire chip as a block. An empty unit in a display mode is skipped. A mode change preserves the physical pin inventory and mapping. [Creating a schematic symbol](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol)

For the first import, resolve the installed KiCad 74HC02's inheritance from 74LS02, common primitives, numbered units and normal body style. Retain alternate styles distinctly or report their omission in preview. Each selectable unit must show only its own and shared artwork. Select a matching DIP-14 footprint explicitly if the source leaves the footprint unassigned. A source that supplies a single rectangle, such as the SnapMagic 74HC02N, continues to import as authored. Native library authoring provides new, navigate, edit and remove part operations with checks on mapped pins and placed instances. [KiCad symbol format](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) · [Library import](library-import.md)

Copperfold currently puts sheet position, reference and footprint on the same schematic Component record. ECO links the PCB component to its schematic source ID. Introduce a stable physical package identity and separately addressable placed-unit identities. Package-level edits include base reference, device, value, fitted state and footprint. Unit-level edits include sheet, transform, displayed part and local text placement. Pin occurrences resolve to stable physical pins and their pad bindings. For existing single-unit projects, retain the current schematic-to-PCB identity, pin bindings, routing and display of unsuffixed references. Native save/reopen must work offline. Keep transactions, revisions and undo in the shared engine for desktop, CLI and MCP. [Schematic model](../../crates/eda-model/src/schematic.rs) · [ECO contract](eco.md)

## Edit, annotate and validate

| Operation | Expected result |
| --- | --- |
| Move, drag, rotate, mirror or move between sheets | Transform the selected occurrence and apply ordinary wire attachment rules. Its siblings keep their locations and identity. |
| Choose a different unit after wiring | Preview the new graphic, physical pin numbers and changed connections. Recompute attachments at actual hotspots. Identify wires that lose contact and expose physical pad net changes in ECO. Reject an occupied or incompatible assignment without a partial change. Undo restores the original wiring and mapping. This recovery policy is proposed. |
| Copy, paste, delete, undo and redo | Pasted siblings preserve grouping within the copy and follow the designator-reset preference. Copperfold proposes that copying one gate starts a new package unless the user explicitly assigns it to a free slot. Deleting a gate frees its slot and preserves its siblings. Removing the last occurrence proposes package removal in ECO. Undo restores the same IDs. |
| Annotate and pack | Show package reference and sub-part separately in the annotation preview. Respect independent designator and sub-part locks. Support project/sheet scope, completing existing packages and matching parameters such as PartId. Show proposed moves before committing. Distinct amplifier or power sections require explicit eligibility for a swap. |
| Validate and locate | Distinguish unused units, unconnected pins on a placed unit, duplicate slot assignments, incompatible library/footprint choices, and conflicting nets on a shared physical pin. A partly used chip is placeable and transferable. Report unused units according to project policy. Carry sheet, package, unit and pin into diagnostics and cross-probing. |

Altium documents configurable packaging and lock settings. Its knowledge base says automatic PartId assignment varies by placement entry point. Copperfold proposes preserving an explicit package choice across entry points with a stable ID. Matching options remain relevant for unassigned parts and deliberate repacking. [Annotation](https://www.altium.com/documentation/altium-designer/schematic/annotating-design-components) · [Altium PartId guidance](https://www.altium.com/documentation/knowledge-base/altium-designer/how-to-link-multi-part-components-as-a-single-entity-and-avoid-separate-annotation) · [Duplicate and unused sub-parts](https://my.altium.com/altium-designer/getting-started/resolving-schematic-errors)

## PCB and output contract

- The first placed unit proposes one physical footprint with every pad, including pads for unused gates. Placing additional units adds their connectivity to that footprint. Wiring a distant supply unit assigns its physical power pads. Supply nets come from wiring or explicit source declarations.
- Renaming a package, moving a gate between sheets, or deleting one of several units preserves PCB identity, placement and unaffected copper. Review affected pad nets and existing routed copper through the ordinary ECO. Cross-probing a pad finds its owning gate or power pin. Probing the package exposes its placed units and sheets.
- BOM, placement outputs and variants operate on a physical package. Five drawn units of one fitted U1 contribute quantity one and one placement. Schematic search and lists must still find U1B individually. Automatic packing, alternate-part variants, repeated hierarchy instances and PCB-driven gate swapping need separate verification for their identity and net changes. [Schematic/PCB synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) · [Part swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts) · [Assembly variants and outputs](assembly-variants.md)

## Delivery and acceptance

1. **Place a real package end to end.** Import and preview the split 74HC02, place A and B independently and E on a second sheet, cancel and resume placement, wire them, validate, execute ECO, generate BOM and save/reopen. Show what remains available in U1. Fill C and D, then start U2. Check one PCB footprint before starting U2 and two afterward. Cover legacy single-unit files and a stale concurrent attempt to claim the same slot. This is the first desktop review checkpoint.
2. **Edit an existing design safely.** Reassign a wired gate, move a unit between sheets, copy one gate and a group, delete the first and last occurrences, undo/redo, annotate two partial packages, and cross-probe both ways. Verify stable board and pad IDs, retained routing, output counts, and available slots after reopen. Expose equivalent package/unit inspection and edits through the shared session.
3. **Complete the library and annotation workflow.** Cover shared and hidden power pins, heterogeneous locked units, alternate gate and whole-chip modes, empty units, library editing and updating existing placements. Exercise numeric suffixes, locks, matching and repacking. Follow with explicit board-driven part swapping/back-annotation, assembly variants and repeated hierarchy tests. Track each as a separate matrix claim.

The installed KiCad reference supplies this independent pin oracle. Give the exercised pins distinct net names and inspect the resulting pad nets. A single count of 14 cannot detect a swapped gate.

| Unit | Inputs | Output or supply |
| --- | --- | --- |
| U1A | 2, 3 | 1 |
| U1B | 5, 6 | 4 |
| U1C | 8, 9 | 10 |
| U1D | 11, 12 | 13 |
| U1E | | GND 7, VCC 14 |

Use a separately licensed fixture suitable for CI, plus a single-body 74HC02 as a control. Record the visible Linux desktop journey, native round trip, pin/net assertions and output counts in the workflow matrix when exercised. Altium comparison here is documentary.


## Using the split 74HC02

1. Open a schematic. In **Components → Import Library Part**, choose **SnapMagic Search**, select the repository folder `fixtures/libraries/kicad-74hc02`, search for `74HC02`, preview the device and import it.
2. In **Components**, select **74HC02**, **New package**, **Part A** and **Place**. Click twice for U1A and U1B. Press Esc to finish. The drop gesture places one occurrence. Repeated placement uses the available normal units in library order.
3. Open the sheet for the supply pins. In **Components**, choose **U1** under **Package**, choose **E** under **Part** and click **Place**. The package selector reports how many slots are occupied. A full device rolls over to a new reference on the next placement.
4. Use **Design → Update PCB Document** to review one DIP-14 footprint. To inspect the assembly count, enable the bill of materials and pick-and-place in the Output Job.
5. Select a gate to change its Part in Properties. Review the old and new pad numbers, wire contacts and new symbol. **Edit → Increment Part Number** offers the next free gate. Open **Complete Existing Packages** in Annotate Schematics to review packing, matching and lock effects before renumbering. **Components → Edit Library Parts** edits project-owned unit definitions. Changes that would remove or relocate a placed pin require resolving its instances first.

## Verification and remaining boundaries

The isolated Linux desktop placed A and B independently and resumed with E on another sheet. An attached MCP client wired distinct net names and applied the ECO in that same session. The generated BOM contained quantity 1, U1, 74HC02, DIP-14_W7.62mm. The placement CSV contained one U1 row. [Desktop capture](../verification/library-import/multipart-74hc02.jpg)

Engine tests exercise a competing placement at a stale revision, occupied slots, C/D completion and U2 rollover, four specific pad nets, offline reopen, group and single-gate paste, transfer, package rename across two saved files, and undo/redo of a gate swap. Additional tests check fitted state, shared and hidden power, incompatible swaps, a whole-chip mode, library-edit guards and footprint removal after the last gate is deleted. The mode and shared-pin tests use constructed library definitions. [Executable regressions](../../crates/eda-engine/tests/multipart.rs)

PCB Properties offers a reviewed swap of two compatible unlocked gates in the same package. Applying it changes the schematic assignments. A subsequent Update PCB Document presents the resulting physical pad-net changes. Independent PCB swap history with reverse ECO remains open. Assembly variants support fitted state and comment for the whole package. Alternate-part substitution belongs to the open assembly-variant workflow. The hierarchy still permits one instance of each child sheet. A regression verifies rejection of a second instance before native save. These wider workflows require separate identity and output acceptance cases. [Assembly variants](assembly-variants.md) · [Hierarchy decision](../adr/0012-hierarchical-schematic-documents.md)
