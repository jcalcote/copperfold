# Power IO board inspection, fabrication edits and release

On 2026-12-03 the Linux desktop opened a disposable copy of the routed Power IO project. The engineer could find a group of related board objects, inspect how they connect, edit their fabrication properties, check the board and release artwork from the same session. The [saved project and its 13 generated files](desktop-release.zip) preserve the result. The checked-in routed fixture remains the starting point.

| Milestone | Delivered workflow | Evidence |
| --- | --- | --- |
| 1 | Generate stencil artwork for either board face in the Output Job. | Gerbonara found 24 top openings on the desktop board. A second board, with R1 flipped, produced 22 top and two bottom openings. |
| 2 | Set signed project paste expansion independently on each face and transfer the change with Update PCB. | The desktop session applied top −0.03 mm and bottom −0.04 mm through an attached MCP client and ECO. Independent CAM compared the resulting apertures to native dimensions. |
| 3 | Inspect stencil openings in View Configuration before generating Gerbers. | The desktop displayed Top Paste on the actual pads. [Stencil preview](stencil.png) |
| 4 | Generate bottom silkscreen with reflected component artwork. | Independent CAM matched all 28 bottom legend strokes on the rotated bottom-side R1 variant. |
| 5 | Check legend strokes against actual solder-mask openings. | The engine regression located the offending face and object pair. Closing the bottom openings eliminated the bottom findings. |
| 6 | Locate silk clearance violations between different components. | Coincident footprints produced a zero-clearance finding on the same face. Moving one to the opposite face cleared that pair. |
| 7 | Find thin plotted references and repair a selection in one edit. | A 0.18 mm minimum flagged 16 references. PCB List selected all 17 components. Applying a common 0.20 mm stroke cleared the findings. [Group repair](corrected-group.png) |
| 8 | Inspect drill tools, hit counts and travel in the Hole Size Editor and export the NC tool report. | The independent Excellon check compared each tool’s diameter, hits and travel with the report on a board with both plated and nonplated holes. |
| 9 | Position, rotate, size, hide or restore a footprint’s plotted designator. | The desktop moved R1’s reference to a local offset of (−1, 2.5) mm, set 0.25 mm stroke, saved and reopened. The native regression also exercises rotation, side changes and visibility. [Reopened R1](r1-legend.png) |
| 10 | Inspect the strokes used for manufacture at board scale. | The plotted preview exposed upside-down lettering. Fresh artwork now reads upright from the component side. The CAM check compares individual stroke endpoints. |
| 11 | Tent vias independently on each face, individually or as a group. | PCB List selected eight GND vias. Applying top tenting left the eight bottom openings intact. All 19 plated holes remained in the drill file. [Selected vias](tented-group.png) |
| 12 | Override solder-mask and paste-mask expansion on a placed pad. | R1-1 accepted +0.12 mm solder expansion and −0.10 mm paste expansion in Properties. Independent CAM measured a local override on the two-sided variant. [Pad Properties](pad-masks.png) |
| 13 | Find board objects in PCB List and edit the matching set. | The routed board listed 95 objects. Filtering for `via gnd` returned eight vias, which **Edit Matches** opened in Properties. |
| 14 | Find schematic objects in SCH List and locate them in the drawing. | Filtering for `net label gnd` selected 11 labels. [SCH List](listed-labels.png) |
| 15 | Find similar objects from type-specific properties in either editor. | The desktop opened Find Similar Objects from a GND via. Matching supports Any, Same and Different. The object-list regression checks transformed pad centers and repeated display values. |
| 16 | Select a named PCB net or every net on a component. | Selecting GND by name found 11 pads, 18 tracks and eight vias. Component Nets on J1 found 40 objects across its two nets. |
| 17 | Select the routed connection up to its terminal, on one layer, or starting at a component. | From J1’s bottom track, Physical Connection selected two tracks and a via. Single Layer selected one track. Component Connections on J1 selected three tracks and one via. [Physical connection](physical.png) |
| 18 | Find pad centers off the active snap grid. | Off Grid Pads found 35 transformed pad centers on the fixture at the 0.5 mm snap setting. The command selected the pads without moving them. |
| 19 | Navigate a schematic connection from a wire or label. | Selecting IO_IN revealed J3-3, TP4-1 and U2-2 in the Navigator. [Schematic connection](schematic-connection.png) |
| 20 | Save and reopen the intended fabrication job, including drill-only jobs. | A native regression reopened a drill-only job and generated the plated drill file and tool report with zero Gerbers. The full desktop job generated nine Gerbers plus drill, tool report, DRC and manifest. [Desktop output files](final-files.png) |

## Recheck the released files

Unpack the archive into an empty directory. From the repository root, using the project’s Gerbonara verification environment, run the following command with the extracted directory in place of `/path/to/release`.

```sh
python scripts/verify_outputs.py --desktop-output /path/to/release/outputs --project /path/to/release/power_io.edaproj
```

Gerbonara 1.6.3 compared artwork at 0.001 mm precision. The desktop board yielded 101 top and 30 bottom copper objects, 35 top and 19 bottom mask openings, 24 top paste openings, 519 top legend strokes and 19 plated drill hits. No components in this particular saved board occupy the bottom side, so both bottom stencil and bottom overlay files are intentionally empty. Running `scripts/verify_outputs.py` without arguments also checks the two-sided variant, including the bottom stencil and mirrored legend.

While the original desktop session owned the project, `scripts/verify_output_adapters.py` regenerated the set through CLI and MCP at session sequence 5. All 13 files matched byte for byte, including the manifest with SHA-256 `7c723861ed44165c29d5c1fc7a4edf78ae51732b246541007c02d4d643b8945f`. A fresh session has its own revision identity.

## Remaining scope

Physical route selection operates on native track records. A multi-segment record selects as one unit. The list panels support filtering, locating and common Properties edits. Spreadsheet-style per-cell editing, configurable list columns, automatic designator positioning and a broader font set remain open. Verification covered the Linux desktop, the shared engine and independently decoded files. Windows and macOS desktop interaction and manufactured-board fit remain unverified.

The workflow references are public Altium documentation, checked 2026-12-03. [PCB placement and editing](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) · [Editing multiple objects](https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects) · [Fabrication data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data)

## Build verification

Formatting, locked Linux debug and release builds, all 120 Rust tests, and workspace Clippy with warnings denied passed. Both the stdio MCP and visible desktop smoke tests passed. The Windows x64 GNU target also passed cross-target Clippy and produced a locally packaged release executable. The Apple Silicon cross-check stopped in the ring C dependency because this Linux host lacks the SDK header `TargetConditionals.h`. Native Windows and macOS runner results for this revision are pending.
