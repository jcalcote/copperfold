# Power IO layout workflows

Linux desktop, December 3, 2026. Each check used a disposable copy of the routed Power IO fixture and the shared Rust session.

## Reshape a board corner

Dragged the upper right corner from (50, 30) to (48, 28) mm. The attached session reported the other three vertices unchanged. The 17 placements remained visible in the PCB editor. [Desktop capture](corner.png)

## Insert and remove perimeter vertices

On the 50 × 30 mm board, dragged the midpoint of the top edge outward 2 mm. The session returned a five-point perimeter. Holding the new corner and pressing Delete restored the original four vertices. [Desktop capture](insert.png)

## Redefine a board perimeter

Drew a five-vertex outline around routed Power IO and right-clicked to finish. Native readback confirmed a 2 × 2 mm chamfer at the top right. [Desktop capture](redefine.png)

## Move the board shape independently

Moved the lower-left corner to (2, 2) mm. Compared the live PCB before and after. Only the outline and PCB revision changed. [Desktop capture](moved-shape.png)

## Move a routed board

Compared every perimeter point, component position, track vertex and via position before and after a 2 mm diagonal translation. All moved by exactly (787400, 787400) native units. [Desktop capture](moved-board.png)

## Inspect board specifications and layer usage

Power IO reported 50 × 30 mm, 1500 mm², 17 components, 35 pads and eight vias. Top copper had 29 tracks totaling 163.830 mm. Bottom copper had six totaling 49.375 mm. [Desktop capture](information.png)

## Follow routed nets from a board-wide report

The report listed all seven nets. GND used 47.011 mm on top and 49.375 mm on bottom. Switched to mil and followed IO_IN to the PCB panel, which listed its three terminals and highlighted its two tracks. [Desktop capture](net-status.png)

## Measure a selected copper path

Selected the two IO_IN tracks from the PCB panel. The measurement listed two top-layer tracks totaling 16.061 mm, matching the independent whole-net view. [Desktop capture](measure-selected.png)

## Measure clearance between copper primitives

Clicked J1’s two 1.8 mm lands. The marker appeared between them and reported 0.740 mm, consistent with 2.540 mm pitch minus the land diameter. [Desktop capture](pad-gap.png)

## Select physically connected copper

Clicked J1’s GND pad. Properties counted 11 pads, 18 tracks and eight vias on the two-layer island, totaling 37 selected objects. The project revision stayed zero. [Desktop capture](connected.png)

## Locate drilled features by hole size

Power IO listed eleven plated 1 mm pad holes and eight 0.30 mm vias. Expanded the via group and selected (14, 14.5) mm. The PCB centered and marked that particular via. [Desktop capture](hole-locate.png)

## Revise a via drill group

Changed all eight 0.30 mm drills to 0.25 mm in the desktop. Shared-session readback found eight 0.25 mm bores and eight unchanged 0.60 mm lands. One Undo restored all eight original bores. [Desktop capture](drills-updated.png)

## Check plated annular rings

Applied a 0.16 mm minimum to the running fixture through the shared session. Desktop DRC reported eight undersized rings. Every finding measured 0.15 mm. An equality regression checked the same board at 0.15 mm. [Desktop capture](annular.png)

## Check fabrication drill size limits

Applied a 0.31–0.95 mm interval on a disposable board. Desktop DRC found 19 holes outside it: eleven 1 mm pad drills and eight 0.30 mm via drills. Selected the J3 pad finding to see its measured and required diameter. [Desktop capture](drill-range.png)

## Set solder mask expansion independently per side

Applied +0.10 mm on top and −0.05 mm on bottom. Generated the fabrication set in the desktop. Gerbonara independently decoded J1’s 2.000 mm top mask, 1.700 mm bottom mask and 1.800 mm copper flash at (3, 12) mm. [Desktop capture](mask-gerbers.png)

## Verify solder mask slivers on each side

With a 0.10 mm sliver rule and +0.10 mm top expansion, Power IO produced ten top and four bottom findings. Opened a top finding in Messages. It identified C2 pad 2 and a GND via with zero mask separation. [Desktop capture](sliver.png)

## Inspect solder mask apertures on the PCB

Enabled top mask with a +0.30 mm expansion, then switched to bottom mask. Top-only SMD openings disappeared and bottom plated openings appeared around J1, U1 and the vias. Both views stayed at revision two. [Desktop capture](mask-top.png)

## Control connection lines by net or component

Opened IO_IN and VIN12 on a routed fixture copy. In Nets, Hide Connections removed the IO_IN lines at J3 and TP4 while the VIN12 line from J1 to F1 remained. The board stayed at revision two. [Desktop capture](hide-net.png)

## Show branching connections at schematic pins

Zoomed the schematic to J3, then added a short vertical stub to its wired +5V pin through the attached engine. The desktop displayed a larger branch dot at J3-1. Desktop Undo removed the stub and branch dot and restored 28 wires and eight explicit junctions. [Desktop capture](pin-branch.png)

## Identify and reverse an agent edit

An attached MCP client changed J3’s value to POWER IO REV B. The Linux desktop showed **Undo Edit component properties (MCP)**. Clicking it restored POWER IO. Redo showed the same originating adapter and restored POWER IO REV B. The live history query retained the transaction ID across both operations. [Desktop history capture](history-actor.png)

For the final fabrication handoff, the attached client set top mask expansion to +0.10 mm and bottom to −0.05 mm and applied the ECO. The desktop saved and generated outputs at revision six. The CLI and MCP generated the same nine files byte for byte. Gerbonara 1.6.3 independently matched the saved native design to 0.001 mm across six Gerbers and 19 plated drill hits, including 43 top and 19 bottom mask apertures. DRC passed with the constraints applied in that session. The fixture’s optional drill-spacing and sliver rules were exercised separately above. [Output Job capture](final-export.png)

## Verification environment

Each workflow ran through the Linux desktop on a fresh disposable copy of routed Power IO, using an isolated X11 display and software rendering. The checked-in fixture stayed intact. The locked workspace passed formatting, the all-target build, tests, Clippy with warnings denied and the stdio MCP smoke test after each milestone. At the final checkpoint 111 Rust tests passed and the release binary built. Windows, macOS, hardware rendering and live Altium comparison were outside this run.
