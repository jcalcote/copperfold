# Schematic-to-PCB Update: first slice

**Status:** Draft contract  
**Reference checked:** Altium Designer synchronization documentation available 2026-11-28

The Altium Designer clone's first slice implements Altium's common schematic-to-PCB Update path. It compares authoritative schematic connectivity and bindings with the PCB, displays an Engineering Change Order (ECO), validates change rows, and executes applicable rows. A reverse update is outside this slice. Altium documents direct comparison, per-row enable and validation states, and execution of valid rows even when other rows fail. [Altium synchronization and ECO](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Inputs and scope

- The source is the compiled connectivity of the first-slice schematic sheets, symbol and footprint library versions used by those sheets, and saved schematic-side constraints. The target is one PCB document. The model's authoritative facts and persistent identities are defined in [domain.md](domain.md).
- A proposal records the project revision, source schematic and library document revisions, constraint revision, and target PCB revision from which it was computed. None of these inputs may change before execution; a mismatch returns `StaleEco` and applies no rows. A client can request a fresh proposal.
- The first-slice comparator supports component presence, designator, footprint binding, pad mapping, net presence and pin membership, and supported constraints. It does not infer a component match from a shared designator. It does not change PCB placement or routing merely because a component is renamed or a net is relabeled. [Altium component and net matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Proposal and row model

An ECO proposal has a persistent proposal ID for its lifetime in the owning session and an ordered set of change rows. Each row has a row ID, action (`Add`, `Remove`, or `Update`), object kind, source and target IDs where applicable, human-readable before/after summary, enabled flag, validation status, dependency row IDs, and an impact summary. The impact summary identifies placement, pad mapping, routing, constraint, and output changes that may result. Proposal generation is read-only.

The visible dialog follows Altium's Modifications and Status structure: one line per proposed modification, an enable control, a validation result, an execution result, and a reason for a failed row. The same row data is available to CLI/MCP clients without screen scraping. Altium's dialog presents per-row enable, Check, Done, and Message information. [Altium ECO dialog](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Matching and change generation

1. Match schematic and PCB components by the persistent source identity and parent instance path. A source-only component proposes an add; a target-only linked component proposes a removal. An unmatched pair is reported for explicit linking and is not silently paired by its displayed designator. [Altium component UID matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
2. For matched components, compare designator and footprint binding. A designator-only change updates the displayed value while preserving placement and routing. A footprint change lists the affected pins and pads and the traces that would become invalid or detached; it cannot execute before the new mapping validates.
3. Match nets first by stable member pins, then by name when member matching does not settle identity. A rename with unchanged members proposes an update, not removal and recreation. A split, merge, or ambiguous match is presented for review; the first slice does not guess a destructive mapping. [Altium net matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
4. Compare the supported schematic-side constraints with PCB effective values and propose the changed settings. A constraint row depends on the net/component rows needed for its scope. Only settings represented in the first-slice constraint model may be transferred. [Altium Constraint Manager transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager)

## Validate and execute

- Validation is read-only. It marks each enabled row `Valid`, `Invalid`, or `BlockedByDependency`, with a structured reason and affected object IDs. It checks source and target existence, footprint availability, pin-to-pad mapping, unique identity, supported constraint scope, and row dependencies. Missing footprints and pads are documented causes of ECO validation failure in Altium. [PCB transfer tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document)
- Execution first checks the proposal's source and target revisions. If stale, **no** row executes. Otherwise, only enabled rows whose validation still passes and whose dependencies are included execute. Invalid and blocked rows remain pending and are returned with their reasons; the board is explicitly marked not fully synchronized. This preserves Altium's visible partial-ECO workflow. [Altium ECO execution](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
- The executing set is committed as one project transaction and one undo item. A failure inside that transaction rolls back the entire executing set, then reports an engine error; it does not leave half of a valid row or an inconsistent dependency chain. If there are no executable rows, the project revision does not change.
- A successful response contains the proposal ID, prior and new project revisions, executed row IDs, pending row IDs and reasons, changed object IDs, and post-execution findings. The PCB records which schematic source revisions its applied rows came from. A subsequent Update PCB proposal shows the remaining differences.
- Electrical or design-rule findings in the resulting board do not by themselves invalidate an ECO. A missing object, unsupported required mapping, stale proposal, or broken dependency does. The checker and command contracts specify the exact error/finding types.

## Acceptance scenarios

1. Add a component with a valid footprint and mapped pads. Validate, execute, and verify the board component, net memberships, connection lines, and one undo item.
2. Rename a schematic designator or net without changing connectivity. Verify the linked PCB identity, placement, and routing stay intact.
3. Propose one valid component add and one missing-footprint add. Execute the valid row; show the failed row and an unsynchronized state. Replacing the footprint and proposing again clears the remaining difference.
4. Disable a required component-add row while leaving its net-membership row enabled. Validation blocks the dependent row, with no orphan pad/net assignment.
5. Change the schematic or PCB after proposal. Execution returns `StaleEco` and leaves the board and undo history unchanged.
6. Seed an internal execution failure after validation. Verify that all rows in the executing set roll back together and the proposal remains inspectable.

The exact serialized command and result field types belong in `commands.md`; the table and finding rendering belong in [ui.md](ui.md). This contract intentionally covers the first slice's source-to-PCB direction and supported row kinds.

For a footprint replacement the changed-pad list includes surviving numbered pads whose physical geometry changes. Their PCB identities and electrical memberships survive the replacement. Route impact checks consider endpoint contact on compatible copper layers. The catalog board exercises a larger resistor land pattern with two changed pads and zero routes at risk. [Verification](../verification/catalog-power-io/README.md) · [Altium schematic/PCB synchronization, checked 2026-12-01](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

The desktop keeps the executed proposal visible with its row receipt. Validation follows the same ordered dependencies as execution, including disabled and transitively blocked prerequisites. Changing the enabled set or the retained net identity clears the dialog’s check results. Select rows by Action or Affected Object. Shift selects a range and Ctrl (Command on macOS) toggles individual rows. Right-click to enable or disable the selected visible rows. Only Show Errors filters validation failures. A routed bridge that needs attention after execution stays visible in Message on the unfiltered row and can coexist with a passed check. The report includes disabled and filtered rows. Print and paginated report output remain open. [Altium ECO dialog controls, checked 2026-12-04](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

A later revision disables execution of an older comparison. Refresh Comparison requests a new proposal from the live session.

## Review a net split or merge

From the schematic use **Design » Update PCB Document**. Existing component-to-pad links determine which old and proposed nets share members. A simple rename keeps the original PCB net identity. A split or merge groups the related memberships, prerequisites and routed copper in a single review row. **Keep PCB identity** defaults to the pair with the surviving name. If both sides were renamed the designer chooses a pair before execution. On a split, the other destinations receive new IDs. On a merge, the surviving destination takes the chosen source ID.

The row lists old and proposed net names for each pad, including a different schematic pin number when a binding uses one. Select an existing pad or a track/via link under the copper island to locate it on the PCB. Track and via geometry stays in place. Each island that touches pads of exactly one destination takes its assignment. A bridge between split branches stays on the retained identity. Finish the electrical repair with Messages, DRC and the PCB routing tools. Undo restores the complete pre-ECO board.

A disabled prerequisite, conflicting schematic labels or an unnamed wired branch of a previously assigned net can leave the row pending. Retiring a net with a scoped rule requires retaining that identity or revising the rule. Membership transfers between existing named nets preserve their identities. A simultaneous many-to-many regroup with ambiguous identities requires staged schematic edits. Configurable percentage matching thresholds and Altium's separate manual matching dialog remain open. Public reference checked 2026-12-04. [Altium synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) · [Desktop evidence](../verification/net-split-merge/README.md)

## Placement after an ECO

New footprints appear outside the board with their electrical connection lines. Copperfold starts each batch to the right of the board and existing packages. It uses the footprint origin, pad dimensions and legend strokes to give each package a pickable area, stacking packages in columns with a 100 mil gap. Existing components retain their positions during later and partial transfers. PCB Fit Document includes rotated and mirrored footprint extents. Column packing and the gap are Copperfold choices. Public references checked 2026-12-07. [Schematic-to-PCB transfer](https://www.altium.com/documentation/altium-designer/sch-pcb) · [Fit Document](https://www.altium.com/documentation/knowledge-base/altium-designer/fit-document-zooms-too-far-and-does-not-center-on-pcb-board-shape)
