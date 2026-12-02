# Adding TP6 to the routed Power IO board

On December 2, 2026 the Linux desktop added a surface-mount test point to the existing IO_IN net on a disposable copy of the 17-component routed fixture. The archive contains the six native files saved by the editor and the outputs generated after a fresh desktop process reopened them. Extract it and open `power_io.edaproj`. [Revised board and outputs](power_io_tp6.zip) · [Original routed board](../../../fixtures/power_io_routed/README.md)

| Desktop action | Observed result |
| --- | --- |
| Place and connect the test point | In Components, the local symbol named IO_IN (the one used by TP4) supplied the existing test-point footprint. Place assigned TP6. Space rotated its pin toward the wire between TP4 and U2. Escape canceled the first wiring preview without a document change. Clicking the wire interior on the second attempt committed the perpendicular branch and displayed the junction dot. Undo restored the original wires and Redo restored the same branch ID. ERC returned zero findings. |
| Review and execute Update PCB | The ECO showed two valid rows, adding TP6 and adding TP6-1 to the four-pad IO_IN net. It retained the existing net ID. [ECO and schematic junction](eco.png) |
| Place the pad and locate the remaining connection | A canvas drag placed TP6 at the displayed 44.00, 15.00 mm position. DRC then reported a single disconnected pad on IO_IN. After clearing the placement selection, double-clicking the message centered and highlighted the pad. [Located TP6](located.png) |
| Route the repair | Interactive Routing started at TP6 and finished on the horizontal top-layer IO_IN track at about 44.00, 13.08 mm. The route contributed one new vertical segment. Undo recovered the original 35 tracks. Redo restored the same new track and vertices. [Route preview](route-preview.png) · [Completed board and clean DRC](clean.png) |
| Save All, exit and reopen | Readback of the reopened schematic, symbol library and PCB matched the pre-save state. Update PCB reported a synchronized design. The only changes among existing PCB components, pads, tracks, vias and nets were the new member in IO_IN. All 17 original placements, 35 pads, 35 tracks and eight vias retained their identities and geometry. |
| Generate fabrication outputs | The Output Job generated six Gerber films and one plated drill file. Gerbonara 1.6.3 matched the native reference at 0.001 mm. Top copper had 103 primitives, two more than the baseline, and top mask gained one opening. The plated drill file remained byte-identical with 19 hits. TP6 uses the 1 mm surface-mount land. |

The X11 driver sent pointer and keyboard input to Copperfold on an isolated Xvfb display. All design edits, undo/redo, saves and output generation used desktop controls. Session reads provided object comparisons. This run covers a single new branch on an existing routed net on Linux.

## Repeat the checks

Run the workflow regression from the repository root. To verify the archive itself with Gerbonara 1.6.3 installed, run the following commands.

```sh
cargo test --locked -p eda-engine --test routed_board_revision
board_dir=$(mktemp -d)
unzip -q docs/verification/power-io-revision/power_io_tp6.zip -d "$board_dir"
python3 scripts/verify_outputs.py --desktop-output "$board_dir/outputs" --project "$board_dir/power_io.edaproj"
cmp fixtures/power_io_routed/outputs/plated.drl "$board_dir/outputs/plated.drl"
```

The run exposed three gaps before handoff. The wire tool snapped only to existing vertices and pins, clicking routed copper added a bend, and the DRC message could take the designer to the trunk instead of the unconnected pad. The updated controls and regression cover this revision. The follow-up desktop run exercised moving the trunk after routing the branch. [Routed branch and via edits](../routed-copper-edits/README.md) [Workflow matrix](../../specs/workflow-matrix.md)
