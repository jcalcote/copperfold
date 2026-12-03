# Power IO desktop workflows

These December 3, 2026 checks use the Linux desktop on a disposable copy of routed Power IO. The commercial reference is public Altium documentation. Each dispatch used the same Rust session as the desktop.

## Place components at exact coordinates

The Linux desktop moved routed TP4 from (42, 8) to (42, 8.5) mm with Connected Tracks. DRC returned zero findings. [Desktop capture](tp4-position.png)

## Inspect and resize a routed via

At (24.5, 20) mm the desktop changed a GND via from 0.60/0.30 to 0.70/0.35 mm. The board retained connectivity and passed DRC. [Desktop capture](via-resized.png)

## Measure PCB distances between snapped points

On Power IO, the two through-hole pads of J1 measured 2.540 mm apart vertically. Moving the pointer after the second click preserved the reading. The project stayed at revision zero. [Desktop capture](measure-j1.png)

## Place and revise nonplated mounting holes

The desktop placed a 3.200 mm hole at (3, 3) mm. DRC stayed clear. The attached export produced one T01C3.200 hit at X0003000Y0003000 in nonplated.drl. [Desktop capture](mounting-hole.png)

## Locate board components by value or footprint

Searching for 7805 located U1. With Component comments enabled the selected footprint displayed LM7805CT/NOPB on the board and its neighbors showed their own values. The project stayed clean. [Desktop capture](assembly-u1.png)

## Generate reference-coordinate pick and place files

Enabled Pick and Place in the desktop and generated a passed set containing 17 placement rows. J1 recorded 2.999999 mm, 11.999999 mm, 90 degrees and Top. An attached MCP client disabled the output on the same running session. [Desktop capture](pick-place.png)

## Preview and generate the project bill of materials

Added a second instance of the C1 library component as C4 to the disposable schematic. The preview and new CSV both showed quantity two for C1 and C4, with 18 schematic parts and 17 PCB placements. [Desktop capture](bom-table.png)

## Inspect and verify generated output files in the desktop

Opened the 262-byte outline Gerber from the generated set. It matched the manifest. Changed the case of seven characters on disk and used Recheck File. The desktop flagged the mismatch despite the unchanged length. [Desktop capture](inspect-changed.png)

## Cross-probe schematic pins and board pads in both directions

Probed J3 pin 3 from schematic Properties, found the IO_IN pad selected on the PCB, and returned to the exact J3 input pin by clicking the pad's Cross Probe command. The project remained at revision zero. [Desktop capture](probe-return.png)

## Move or remove explicit schematic junctions

Placed and selected an explicit junction near J3, moved it to X = 150 mm, deleted it and used Undo. Session readback confirmed the junction count went from nine to eight and back to nine. A crossing-wire regression checked that both move and delete separate the two nets and undo rejoins them. [Desktop capture](junction-moved.png)

## Locate and repair conflicting names on a compiled net

Added 12V_INPUT to VIN12. Messages reported one conflict with both label names. Selected the new label from Messages, deleted it and reran validation. The desktop and attached session reported zero findings. [Desktop capture](erc-alias.png)

## Configure schematic error reporting per project

Changed Nets with multiple names from Error to Warning in Project Options and reran the seeded conflict. Messages and MCP both reported a warning. A scoped project save recorded the override in the native manifest. [Desktop capture](erc-warning.png)

## Review and apply schematic reference annotation

Seeded a duplicate C1 and unset C?. The default proposal touched only C?. Selecting Reset duplicate designators offered two changes. Accept restored C1, C2 and C3 with zero ERC findings. [Desktop capture](annotate-proposal.png)

## Edit schematic wire vertices in a coordinate grid

Inserted a vertex into the IO_IN wire at J3. Apply was disabled for the duplicate point and enabled at X = 164 mm. Session readback showed three vertices on the same horizontal line and ERC stayed clear. [Desktop capture](wire-revised.png)

## Cut an interior gap with the schematic Break Wire tool

Cut the IO_IN wire on a 0.5 mm snap grid. Session geometry showed the two ends 393700 native units apart (1 mm) on the original row. The wire count changed from 28 to 29. One desktop Undo restored 28 wires. [Desktop capture](wire-cut.png)

## Resize a rectangular PCB by dragging its edges

Dragged the right edge of the routed Power IO board from 50 mm to 55 mm. DRC stayed clear and the newly exported outline Gerber contained the 55 mm edge at both Y = 0 and Y = 30 mm. [Desktop capture](shape-resized.png)

## Check drill spacing and mechanical hole edge clearance

Applied the 0.25 mm drill-spacing constraint to the legacy Power IO copy and ran DRC in the desktop. It exposed four previously unreported pairs of GND vias. Two pairs are coincident, and two measure 0.20 mm. Locating a finding marked both overlapping vias at D2. Earlier clean results covered the earlier rule set. [Desktop capture](drilled-overlap.png)

## Browse PCB rule violations and locate offending copper

Opened the panel from Panels, ran DRC, expanded the four hole-clearance findings and selected a pair. The board zoomed to U2 and the panel showed both GND vias, 0.200002 mm measured and 0.25 mm required. [Desktop capture](violation-detail.png)

## Remove exact duplicate vias and reuse existing layer transitions

Removed two exact duplicates on the disposable routed board. DRC went from four drill-spacing findings to one, Undo restored four, and Redo returned to one. On this fixture only, changed the two remaining adjacent GND drills from 0.30 to 0.25 mm using the session API, retaining 0.60 mm lands. Batch DRC then passed. The original golden fixture retains its historical geometry. [Desktop capture](via-cleanup.png)

## Release build and fabrication check

The optimized Linux executable reopened the repaired Power IO copy and generated its fabrication outputs from the desktop. Gerbonara 1.6.3 checked all six Gerbers and the Excellon file against the saved native geometry at 0.001 mm precision. It found 99 top and 28 bottom copper primitives, 17 plated hits, matching manifest hashes, and a passed DRC. The final locked workspace build, 104 tests, formatting, Clippy with warnings denied, and the 63-tool MCP smoke test passed. [Release desktop output](release-cam.png)

## Restore a retained design document into the live editor

Restored PCB revision 47 in the desktop. The via count returned to eight and DRC reproduced the original four drill-spacing findings. The SHA-256 of the working PCB file stayed identical on disk. Undo returned to six vias and clean DRC. An integration test separately exercised schematic restoration, stale revision rejection, and Undo. [Desktop capture](board-history.png)
