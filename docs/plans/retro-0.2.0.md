# Requalifying 0.2.0

[Review policy](retrospective.md) · [Release](../releases/0.2.0.md) · [Historical observations](../verification/0.2.0/README.md) · [Prior exit](../verification/retro-15-reconciliation.md)

Compare d6f1e5f → 60d24fd with current main from 4e177a7. Work serially on disposable Linux copies. Original design claims include UI, CLI, native persistence and five additional MCP tools. Recheck shared dependencies on current code. Private designs and supplier credentials excluded. Use project-owned equivalents, recording differences. No publication.

| ID | Original tasks and sources | Next gate |
| --- | --- | --- |
| Q01 | 31cc60f, 20a25bd. File → Import Wizard, inspection, destination, review and recovery. | Accepted locally |
| Q02 | 31cc60f, 9cd925e, 75067f8, 20a25bd, 5e77b46. Components → Import Library Part → Import from File by project reference, occurrences and board links, schematic and placed geometry, annotated groups, schematic-only transfer, routed import, gap repair, paper. | Accepted locally |
| Q03 | 9185c74. W03-03. Reuse and edit an explicit channel, physical identity, navigation, ECO, assembly and schematic_place_sheet_instance. Review DC-009, DC-025 and DC-055 against tagged tasks. | Accepted locally |
| Q04 | a55502d. Editable pours, zone transfer, repour, DRC, CAM groups, import-kicad-pours and pcb_set_polygons. | Accepted locally |
| Q05 | c4605e3, 8c18a12. Mask, stencil, tenting, plated slots, clipped silk, drill and actual output comparison including import-kicad-masks. | Accepted locally |
| Q06 | 20a25bd, f99d9ca. PCB fine zoom and both editors' Page keys and modifiers, pointer anchoring. Recheck R03 navigation. | Accepted locally |
| Q07 | e8e74b0. Dashboard, models, source limits, solver mapping and results, simulation_parts, simulation_fit_diode and simulation_run. | Accepted locally |
| Q08 | 98c3906. Probe editing, navigation, annotations, F9 and packaged ngspice. | Accepted locally |
| Q09 | f9b4846, 2fee3f8, 20560f9, 2b13499, 5f09492, 60d24fd, README and release diff. Offline walkthrough, upgrade, smoke checks and platform limitations. Reconcile Windows warning, package, community link and announcement workflow without publishing. | Accepted locally |

## Q01 · Import a modern KiCad project

Baseline 4e177a7. [Contract](../specs/retro-q01-wizard.md) · IO-001. R02 established general project opening, dirty-switch and retry behavior. R04 established separate part acquisition. Neither proves wizard publication. Check full and schematic-only entry separately. Design approved at 23110c17. [Evidence](../verification/retro-q01-wizard.md). Implementation c1ee6954 accepted after independent retest. Continue to Q02.

## Q02 · Recover placed parts and translate a routed project

Baseline c44e56c. [Contract](../specs/retro-q02-translation.md) · IO-001. Q01 verified navigation, publication, comparison counts and three fixture outcomes. Reuse its controls, independently check source geometry and physical pin groups. Design accepted at f31f47ed. [Evidence](../verification/retro-q02-translation.md). Implementation ce93b0b4 accepted after independent retest. Continue to Q03.

## Q03 · Reuse a child sheet

Baseline 18abce2. [Contract](../specs/retro-q03-channels.md) · W03-03. Design approved at e283e048. [Evidence](../verification/retro-q03-channels.md). Accepted fe2008f3 after independent retest. Continue to Q04.

## Q04 · Edit and repour signal-layer polygons

Baseline 72d02d8. [Contract](../specs/retro-q04-pours.md) · LAY-005. Design accepted at 6924bd3c. [Evidence](../verification/retro-q04-pours.md). Accepted 51a839eb after independent retest. Continue to Q05.

## Q05 · Fabrication films and drills

Baseline 6e69c64. [Contract](../specs/retro-q05-fabrication.md) · MFG-005. Design approved at cee6eea7. [Evidence](../verification/retro-q05-fabrication.md). Accepted 7ac72776 after independent retest. Continue to Q06.

## Q06 · Page-key zoom while editing

Baseline 55432f0. [Contract](../specs/retro-q06-zoom.md) · ENV-003. Design approved at c823ad32. [Evidence](../verification/retro-q06-zoom.md). Accepted c89d3e0d after independent retest. Continue to Q07.

## Q07 · Prepare and run a circuit experiment

Baseline c655826. [Contract](../specs/retro-q07-simulation.md) · SIM-001–004. Design approved at d062f236. [Evidence](../verification/retro-q07-simulation.md). Accepted c3cb3814 after independent retest. Continue to Q08.

## Q08 · Probe the working schematic offline

Baseline ec04276. [Contract](../specs/retro-q08-probes.md) · SIM-003–004. Design approved at 5cc20ea5. [Evidence](../verification/retro-q08-probes.md). Accepted b9d09106 after independent retest. Continue to Q09.

## Q09 · Reconcile 0.2.0 and rehearse offline

Baseline 755078b. [Contract](../specs/retro-q09-exit.md) · [Evidence](../verification/retro-q09-exit.md). Implementation review only for Copperfold-specific distribution per author, 5cc37c0a. Accepted 59123cac after independent retest.
