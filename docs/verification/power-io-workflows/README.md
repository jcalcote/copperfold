# Power IO desktop workflows

These December 3, 2026 checks use the Linux desktop on a disposable copy of routed Power IO. The commercial reference is public Altium documentation. Each dispatch used the same Rust session as the desktop.

## Follow a component between drawings

Jumping from schematic U1 selected its footprint at (17, 18) mm. Jumping back selected U1 and exposed its LM7805CT/NOPB value and footprint in schematic Properties. The session stayed at revision zero. [Desktop capture](probe-pcb.png)

## Jump to a designator, pad or coordinate

In the routed PCB, entering u2-3 located and selected pad 3. Properties identified GND. A second jump to (25, 15) mm centered the coordinate ring and cleared the selection. Both operations left revision zero. [Desktop capture](jump-pad.png)

## Inspect a selection and recover the previous view

On the complete schematic sheet, Z » Selected Objects fitted U1 and its pin tips. Z » Zoom Last restored the original page frame with U1 still selected. The document remained clean. [Desktop capture](zoom-selection.png)

## Find and edit similar objects

Starting from C1 and requiring the same footprint matched C1, C2 and C3. Applying 220n in Properties changed precisely those three values in the shared schematic. One Undo restored the original values. [Desktop capture](similar-matches.png)

## Inspect a routed net and its terminals

Selecting IO_IN reported three pads, two tracks, zero vias and 16.061 mm of planar track. Selecting J3-3 centered the terminal. Select Tracks then exposed both 0.25 mm tracks together in Properties. [Desktop capture](io-tracks.png)

## Un-route one logical net across copper layers

Picking U1’s ground pad previewed 18 tracks and eight vias. The click opened GND. Session readback matched every other track, pad, net and component to the baseline. One desktop Undo restored every original track and via. [Desktop capture](unroute-gnd.png)

## Trace a schematic net between its pins

Alt-clicking the IO_IN wire at TP4 highlighted both separated drawing regions. Navigator listed J3-3, TP4-1 and U2-2. Following J3-3 centered the IO_IN pin beside J3’s other three nets. [Desktop capture](navigator-pin.png)

## Set and release a net-specific width constraint

The +5V override showed 0.60 mm on the source and 0.50 mm applied until ECO execution. DRC then reported seven narrow tracks. Use Inherited Width, save and a second ECO restored the original rule, zero findings and an empty ECO. [Desktop capture](rule-after.png)

## Review and complete a partial engineering change order

A third test-point rename arrived while two rows were open. The stale dialog disabled execution. After refresh, executing two checked renames left TP40 skipped. Refresh and execution transferred the remaining rename. Save All left no further ECO rows and DRC was clean. [Desktop capture](eco-result.png)

## Save and recall a desktop panel layout

With both docks collapsed to edge tabs, Save Layout As stored capture. Restore Default Layout reopened Projects on the left. Selecting capture restored the wider schematic canvas, and a fresh desktop process reopened with both edge strips. Project data stayed clean. [Desktop capture](layout-reopen.png)
