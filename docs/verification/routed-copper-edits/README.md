# Editing a routed branch and via

On December 2, 2026 the Linux PCB editor completed four consecutive edits on the saved TP6 version of Power IO. The archived result includes the native project and the fabrication outputs generated after reopening. Extract either archive and open `power_io.edaproj`. [Starting board](../power-io-revision/power_io_tp6.zip) · [Edited board and outputs](power_io_edited.zip)

| Gesture in Select | Verified result |
| --- | --- |
| Slide the horizontal IO_IN trunk downward by 1 mm near TP6 | The branch extended to the moved trunk. Only those two track records changed. All four IO_IN pads stayed connected. [Slide preview](slide-preview.png) |
| Grab the T-junction itself, then drag left 1 mm and up 0.5 mm | All three arms met at the new position. The trunk and the TP6 branch retained their IDs, layers and widths. [Junction preview](junction-preview.png) |
| Drag TP6 in Connected Tracks mode to 43, 16 mm | Its pad retained a centered track entry. The far end of the branch still lay on the trunk. Dragging TP6 onto another net was rejected. Escape midway through a separate drag also preserved the entire board and revision. [Blocked placement preview](blocked-preview.png) |
| Drag the GND via from 33.50, 10.00 mm to 34.00, 9.50 mm | One top and one bottom track terminated at the relocated via center. Its 0.600 mm diameter, 0.300 mm drill, net, layer mask and UUID survived. The editor showed the two connections with each copper layer visible in isolation. [Top layer](via-top.png) · [Bottom layer](via-bottom.png) |

The team exercised each gesture using pointer input in a real Copperfold window on isolated X11. Each successful edit was undone and redone through the desktop. Session readback compared all PCB objects at each step. Only TP6, the selected via and four tracks changed across the whole sequence. Other placements, pads, net memberships, tracks, vias, board geometry and rules survived. A fresh desktop owner reopened the saved board with identical PCB data, zero DRC findings and an empty Update PCB proposal.

Gerbonara 1.6.3 compared all six fabrication films and the plated drill file with native geometry to 0.001 mm. Comparing the original and revised drill coordinates independently found exactly one removed and one added hit of diameter 0.300 mm. The other 18 hits stayed in place.

## Repeat the checks

From the repository root, run the engine regression and use the Python environment containing Gerbonara 1.6.3 to verify the two archived projects.

```sh
cargo test --locked -p eda-engine --test route_nodes
python3 scripts/verify_routed_edits.py
```

Before implementation the same via gesture picked up a track and left the drill in place. The initial desktop also had no separate T-junction target. The workflow now covers explicit pickup, local clearance feedback, cancel, undo/redo, and persistence. Via neighbor pushing, arbitrary obstacle detours and moving coincident vias remain open. [Workflow matrix](../../specs/workflow-matrix.md#w08-04)
