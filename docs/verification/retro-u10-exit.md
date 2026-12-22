# U10 · Reconcile 0.4.0 · Linux x86-64, 2026-12-22

[Audit plan](../plans/retro-0.4.0.md) · [Contract](../specs/retro-u10-exit.md) · [Original walkthrough](../releases/0.4.0.md). Local package and inventory review. The underlying editor activities have their own dated public design reviews in U01–09.

## Inventory

Compared eebd17e through 13a3817. Matched all 33 short IDs exactly once to the plan table. The 149 changed paths comprise 28 application, 63 crate, 38 docs, 8 fixtures, 7 scripts, CI and four root files. All eight added command variants and all nine new MCP names are still present. Presence alone earns no verification credit.

| Tagged changes | Controls |
| --- | --- |
| PlacePowerPort and SetPowerPort, native IO, KiCad, ERC | U01 with both power tools and electrical checks. |
| SetSchematicTextPosition and plural selection, caption tool, movement, rendering | U02 and U03, single and grouped anchors. |
| SetSchematicAppearance, color tool, enclosure normalization | U04, schematic and PCB review. |
| DeleteWireSegments, segment tool, terminal editing, insertion and cleanup | U05 and U03. |
| PutGeneric, search, preview and placement, new RC fixture | U06–09 and package checks below. |
| SetSymbolMode and tool, pin placement, generated art | U07, document and output checks. |
| Arrays, guided bodies, assignment and footprint interoperability | U08–09, RC3 fingerprints and paired fabrication checks. |
| ADRs 0026–0035, release notes, contributor and workflow guidance | Reviewed under the owning U01–09 contracts. Preserve old numbering warning for uncorrected development projects. |

The added corpus preview option produced eight imported results and eight JSON lines from two samples each of installed 74xx, Amplifier_Operational, Regulator_Linear and MCU_Espressif libraries. Scratch only. This samples the script, without implying general KiCad coverage.

## Implementation and independent review

Contract 83124e1d at 53b019d. No new implementation proposed. Implementation inventory also checked F5 colors, Shift+E snap, facing and IEC preference migration, IPC cleanup and historical atlas markup. Independent reviewer compared the archive, CI and original RC command path, simulation, two saves, fabrication, all 214 package links and 62 selectable recipes in headless Chrome. No material discrepancy returned. The original 97 families, 30 alternate drawings, 61 patterns, 21 groups and 213 distinct symbol-to-pattern pairs survive. QFN adds one family, pattern, group and pair.

## Local rehearsal

- Locked release build at 53b019d. Local Linux archive SHA256 fc08327d0d34bc4c4d3fe1ab0aa5ed35bccb3ba5efb45cd69aa9300816c4072e. Package checksum and smoke passed. Extracted into a writable path containing spaces. Simulation payload compared to the staged solver directory including source and notices. Bundled ngspice executed with empty PATH and no override.
- F9 in the shipped Generic RC example, OUT [V], entered sample 30. Dashboard displayed 0.846733 V at 1 kHz and CLI gave 0.84673301596483. Double-clicked PCB1 and saw all three routed nets. Switched back to the sheet, P P → nand → single gate. Compared ANSI and IEC with unchanged five-pad top view. Canceled. A subsequent search keystroke sequence without Components focus rotated a selection, undone before another P P → 20k tht returned Axial7.62. All seven original project file hashes unchanged after close.
- Ran Chromium comparisons against the extracted HTML, including the wizard changes and errors, then printed the unmodified local page. 22 pages, 62 top views, 68 shared and 30 IEC alternatives. The Atlas can run locally. It is independent of the desktop project.
- All 23 tagged native examples across v0.1.0–v0.4.0 and the three packaged routed examples compared on copies before and after two saves with fresh processes. Same ERC, DRC and ECO summaries. The older compatibility fixture retains 42 DRC findings and the pre-update Power IO fixture 24 ECO rows. The three packaged routed examples were clean, RC fabrication succeeded. Separately moved a designator in each version’s Power IO via stdio. Sheet content including the change and original wiring survived two subsequent fresh openings. Packaged Channel Demo, Bus Demo and Hierarchical Bus passed their expected pre-route smoke controls.
- Reused U09 Linux acceptance on identical sources. Documentation-only changes checked separately. [Register](../plans/deferred-capabilities.md) reconciled DC-001 through DC-200. DC-174–200 arose in this pass. DC-017 and DC-189 verified. At exit 195 open, five verified. No native Windows or macOS replay. No release tag or publication.
