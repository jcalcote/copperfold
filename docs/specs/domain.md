# Domain identity and authority: first slice

**Status:** Draft contract  
**Reference checked:** Altium Designer synchronization documentation available 2026-11-28

This contract defines the first-slice design facts that desktop, CLI, and MCP commands share in the Altium Designer clone. It does not define file bytes, command payloads, or the UI presentation. Those contracts must use these identities and authority rules and preserve Altium's supported workflow behavior.

## Project and documents

- A project has one persistent 128-bit `project_id`, a set of referenced documents, project settings, and a monotonically increasing in-session project revision. A displayed name or directory path is not its identity. A document has its own persistent 128-bit `document_id`, document type, path, format version, and revision.
- The first slice has one project manifest; at least one schematic sheet, one PCB, one symbol library, one footprint library, and one output-job document. The project references them rather than embedding their content in the manifest. A project may have unsaved changes in some documents while others are clean. A manifest save normally writes project settings independently, following Altium's documented local save distinction. Creating a child schematic couples the new file, its parent and its manifest entry for their first save. Moving objects between files couples the two affected schematics until saved. [Saving projects and documents](https://www.altium.com/documentation/altium-designer/saving-projects-documents)
- Document references are resolved relative to the project folder for the native first slice. The owner normalizes paths before locking the project. The native file contract must reject a missing or duplicate document reference with a named diagnostic rather than treating it as an empty design.

## Authoritative facts

| Fact | Owner | Derived consumers |
| --- | --- | --- |
| Symbol definitions and pin numbers/types | Symbol library | Schematic instance display, electrical checks, footprint mapping |
| Footprint geometry and pad numbers | Footprint library | PCB instance geometry, pin-to-pad mapping, fabrication |
| Component instances, designators, symbol references, wires, junctions, net labels, pin connectivity, and footprint bindings | Schematic document | Compiled connectivity, ECO proposal, schematic checks |
| Board outline, copper stack, component placement, routed tracks/vias, and board-only graphics | PCB document | Unrouted view, DRC, drawing, fabrication |
| Supported project and net constraints | Project/constraint state, with the schematic-side value used as the source for the first-slice ECO | PCB effective constraints and checks |
| Fabrication output selection and settings | Output-job document | Gerber, drill, and check-report generation |

The compiled net graph, connection lines, rule findings, render batches, and fabrication files are **derived**. They may be cached but cannot become a competing editable source of electrical truth. In the first slice, PCB editing changes placement and routing, not schematic-owned pin connectivity. Altium's common direct update transfers schematic component/connectivity changes and selected constraints to the PCB through a comparison and ECO. [Synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) · [Constraint Manager transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager)

## Persistent identity

- Every editable design object has a 128-bit persistent object ID assigned at creation. Its visible name, designator, document position, or geometry is not the ID. Save/reopen preserves it. Copying an object creates a new ID; moving, rotating, renaming, or changing a displayed designator preserves the ID.
- A schematic component's ID is the source link for its corresponding PCB component. The PCB records that source ID plus an optional parent-instance path; the parent path is empty for the first single-sheet board. This leaves room for repeated channels without claiming they work in the first slice. Altium uses component UIDs rather than designators, and extends PCB identity with parent context for repeated channels. [Component matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
- A pin is identified by its owning symbol/component ID and stable pin ID; a footprint pad is identified by its owning footprint/PCB component ID and stable pad ID. The binding explicitly maps pin IDs or pin numbers to pad IDs or pad numbers. A missing or ambiguous mapping is a named ECO/check finding, never silently treated as an unconnected pin. Altium's transfer tutorial identifies missing footprints and pad-to-pin mismatches as update errors. [PCB transfer](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document)
- A net's display name is not its identity. The compiled schematic connectivity is based on pin membership and valid wires/labels. When comparing schematic and PCB nets, compare stable member identities before names; a rename alone must not tear up unaffected routing. Ambiguous split/merge cases must appear in the ECO for review. Altium's comparator matches nets by members and then name by default. [Net matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
- No first-slice operation may automatically relink unmatched components solely because their designators match. Altium offers automatic or manual relinking after a UID mismatch; its documentation warns that matching by visible properties can be wrong. The first slice reports an unmatched pair and requires an explicit link operation before an ECO may treat it as the same component. [Component links](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Units and geometry

- Store authoritative physical coordinates and dimensions as signed 64-bit integer counts of 1/10000 mil, as selected in the [design](../designs/altium-eda-application.md). Each command argument carrying a physical value states its unit. Convert at the command boundary using checked arithmetic; reject overflow, non-finite values, or values that cannot meet the operation's required precision.
- Rendering, hit testing, and display units do not alter stored geometry. Fabrication export specifies its own output unit and precision and reports when a native coordinate cannot be represented without unacceptable rounding. Its exact tolerance belongs in `outputs.md`.
- A footprint library definition is not modified by moving an instance on the PCB. PCB component placement transforms the referenced footprint geometry into board coordinates for checks, drawing, and export.

## Revision and validation boundary

An accepted mutation advances the project revision exactly once and advances the revision of each document it changes. A rejected mutation advances neither. Saving a document changes its persisted state and dirty flag but does not create a new design revision. Derived views carry the source revisions from which they were built and are rebuilt or invalidated when those sources change. The command, ECO, and recovery specifications must define the full revision envelope and saved-source lineage before implementation.

Ordinary edits may temporarily leave electrical or design-rule violations. Such findings are reported from the resulting state; they are not structural corruption. A missing footprint binding or a symbol pin with no corresponding footprint pad is an editable, reported state. An explicitly supplied mapping to an unknown pin/pad ID, a duplicate mapping where one is required, invalid IDs, broken references, unit overflow, stale expected revisions, and an ECO that cannot apply as a coherent selected set reject the mutation without changing the project. The exact checks and commit-blocking classes belong in `commands.md`, `eco.md`, and `rules.md`.

## Acceptance scenarios

1. Rename and renumber a schematic component, then propose Update PCB. The PCB component remains linked by ID; unrelated placement and routes do not change.
2. Move and rotate a PCB footprint, save and reopen. Its source component link, board position, pad identities, and routes remain stable.
3. Copy a schematic component. The copy receives a different ID even if it temporarily shares a displayed designator; duplicate designators are reported by validation.
4. Rename a net without changing its member pins. The ECO proposes a name update rather than a remove-and-recreate of the connected PCB net.
5. Change a symbol-to-footprint binding so a pin has no pad. The ECO/check surfaces the missing mapping; it does not silently discard the pin.
6. Run the same project query through desktop, CLI, and MCP. It returns the same IDs, units, document revisions, and derived source revisions.

These scenarios test identity and authority. They do not establish support for hierarchy, broad Altium rule coverage, or arbitrary reverse synchronization.
