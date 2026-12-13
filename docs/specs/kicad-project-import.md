# KiCad project import

Altium's Import Wizard scans related schematic and PCB files, reports problems, presents the proposed output project and preserves the links between schematic and board components. The Copperfold target is an editable native project in a new destination. The original KiCad project supplies the reference for comparisons before and after native save/reopen. Public reference reviewed 2026-12-13. [Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import)

## Reading a saved design

`copperfold project inspect-kicad <file.kicad_pro>` reads a modern project with a same-basename schematic, optional board and project-local child sheets. Its JSON report lists the source files and hierarchy paths, physical references and units, board pad numbers and net assignments, counts of board copper objects, component-link diagnostics and the result of passing each linked part through the native library reader. A readable part can still have fidelity notices. Inspection leaves the source files alone.

A shared child file is parsed once and traversed at each placement. The project name and UUID path select the annotation record for each symbol occurrence. An unnamed project record can supply the annotation when the named record has no match. Embedded symbol overrides select the local definition. PCB footprint paths attach to the corresponding schematic occurrence. Footprints without schematic paths remain visible in the report. A cyclic hierarchy or ambiguous annotation fails the read.

In a native project, choose **Components → Import Library Part… → Import from File → Open File…** and select the source project. Search by reference, value, symbol or footprint and inspect the pin mapping. **Import into project** acquires the embedded symbol and the linked saved footprint for that occurrence. Board modifications to the footprint survive acquisition independently of the installed library. Front-side pads and fixed text are transformed to local orientation. Nets, original placement and reference stay with the source occurrence. Each acquired placed footprint has its own stable identity and can be reimported. Back-side extraction and unsupported geometry report errors.

## Whole-project acceptance

- Keep one editable document for each logical sheet. Give every instance a distinct physical component identity, reference, PCB placement and local connectivity. Verify repeated channels by changing a shared value and checking the resulting BOM and ECO. Altium supports individual sheet symbols referencing the same child and indexed Repeat symbols. [Altium multi-channel design](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design)
- Translate drawing geometry, ports, labels, power symbols, intentional no-connects and unnamed nets. Compare compiled pin memberships against an independently exported KiCad netlist. Read the layout's saved land geometry and validate pad numbers, coordinates, orientation, copper outlines and drills.
- Preserve board-only items, tracks, vias, filled zones, rule areas and scoped design rules. Compare the saved native geometry and manufacturing artwork with the original fabrication layers and plated and nonplated drills. Record unsupported objects before offering a converted project.
- Reopen the new project offline, compare schematic and PCB identities and connectivity, and verify that updating the PCB does not offer to remove or recreate the imported layout. Exercise edits in each repeated channel. These are future conversion gates. The current reader acquires individual library parts.

## Placed footprint geometry · 2026-12-13

The reader preserves filled straight-sided front copper regions with optional pad ownership, rectangular anchors with filled polygon primitives on front copper, explicit mask and paste polygons on these footprints, centered oval plated drills and filled front silk polygons with zero stroke width. A custom primitive transforms from its pad frame into footprint coordinates once. Standalone copper retains no assigned pin. Slot dimensions follow the local pad orientation. The preview and PCB use this local geometry. Numeric user-layer text is omitted with a notice. [Altium custom pad stacks](https://www.altium.com/documentation/altium-designer/pcb/custom-pad-stack)

Native Footprints/Data record 30 uses field 7 only when these details are present. Earlier projects default to empty details. Older readers reject the required field. Current routing and clearance calculations see the anchor and circular drill diameter. A placed footprint with these details produces DRC_EXTENDED_FOOTPRINT and blocks output generation until complete geometry checks and CAM support are available. A slot also blocks the standalone drill report. Library acquisition alone leaves existing board outputs available.

## Native channel rehearsal · 2026-12-13

In a disposable copy of the earlier single-zone reconstruction, moved its 23 components, 79 wires and 34 labels into one native child and added four explicit instances. The ECO executed 196 rows. Native reopen yielded 115 PCB components, 130 independent nets, the original 38 tracks and no further ECO rows. Editing one resistor changed five BOM references. This isolated trial has no parent supply wiring or copied routing. Original KiCad channel annotation, full geometry translation and netlist equivalence remain conversion gates. [Native channel workflow](ui.md#explicit-multi-channel-design)
