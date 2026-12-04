# Split and merge the routed Power IO input

Verified December 4, 2026 in the Linux desktop with an isolated X11 display and software Vulkan rendering. The starting point was a disposable copy of [routed Power IO](../../../fixtures/power_io_routed/). Its IO_IN net joins J3-3, TP4-1 and U2-2 with two top-layer tracks. On the schematic, one IO_IN label names the TP4–U2 wire and a second names the J3 stub.

## Split IO_IN and repair the bridge

1. Select the IO_IN label between TP4 and U2, open Properties with F11, change Net Name to SENSE and press Enter. Open **Design » Update PCB Document**. One split row lists J3-3 staying on IO_IN and TP4-1 and U2-2 moving to SENSE. The shared copper island lists its two tracks and warns that they bridge the proposed nets. Expanding the island exposes links to the individual tracks. Selecting one opens the PCB and highlights it. [Split comparison](final-split.png)
2. Validate and execute. Both original track IDs and paths survive the ECO. Before repair, DRC found two copper clearance violations and one unrouted SENSE connection. Undo restored the previous PCB with zero DRC findings. Redo brought back all three findings. [Split DRC](split-drc.png)
3. Double-click a clearance finding in Messages to locate the pad and old copper. Select and delete the two obsolete IO_IN tracks. Use Ctrl+W in HugNPush to connect TP4-1 directly to U2-2. Save All. DRC is clear, the board contains 34 tracks, and the next comparison has zero rows. [Repair preview](repair-preview.png)

## Merge the branches from the schematic

Reopen the saved split project. Change the SENSE label back to IO_IN and choose **Design » Update PCB Document**. The merge comparison identifies the two pads returning to IO_IN and the one repaired track that will take that assignment. Unchecking the row and validating reports Skipped. Undoing and redoing the label change behind the dialog makes the original proposal stale. Execution becomes available again after Refresh Comparison. [Merge comparison](final-merge.png) · [Stale comparison](stale.png)

Validate and execute the refreshed proposal. The TP4–U2 route keeps its identity and geometry. DRC identifies J3-3 as disconnected. Route it to TP4-1, rerun DRC and Save All. A fresh desktop open showed the schematic and PCB synchronized. The final board had zero ERC or DRC findings, 35 tracks and eight vias. All 33 original tracks outside the edited net, every placement and every via matched the starting board. [Completed PCB](merge-clean.png)

## Skipping a required change

A separate disposable copy used the [existing TP6 schematic revision](../power-io-revision/README.md) with the original routed PCB. Renaming the TP4–U2 label now proposes both Add TP6 and the net split. Disabling Add TP6, validating and executing left both rows pending, named the missing prerequisite, and kept the revision and board intact. Refreshing, choosing SENSE to retain the original IO_IN identity and executing both rows produced an empty subsequent comparison. [Dependency and receipt](dependency-blocked.png)

## Fabrication readback

The split board was exported through the CLI. The merged board was also generated from its Output Job after a fresh desktop open. Gerbonara 1.6.3 decoded the Gerbers and plated drill file. The independent geometry check matched each saved native PCB to 0.001 mm. [Output Job](outputs.png) · [CAM comparison](../../../scripts/power_io_cam.py)

| Saved board | Top copper primitives | Bottom copper primitives | Top / bottom mask | Outline | Legend strokes | Plated drill hits |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Split and repaired | 98 | 30 | 43 / 19 | 4 | 519 | 19 |
| Merged and reconnected | 100 | 30 | 43 / 19 | 4 | 519 | 19 |

A real stdio MCP client also proposed the split, selected SENSE as the retained identity, validated and executed it, then obtained an empty comparison. Engine regressions cover an explicit identity choice when both names change, an ordinary rename, stale and skipped proposals, a real component-add dependency, net-scoped rules, unlabeled branches, and isolated track/via reassignment. The desktop gesture evidence covers Linux. Altium's public documentation supplies the reference for matching members, matching names, and the validation and execution workflow. Copperfold's grouping and treatment of individual copper islands are project decisions. [Regressions](../../../crates/eda-engine/tests/net_change_eco.rs) · [Altium synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Committing the placed label name

On December 4, 2026 the Linux desktop reproduced a field edit that appeared in Properties but left IO_IN on the sheet. Enter left the project at revision zero and Update PCB found no changes. With the correction, Enter committed SENSE at revision one and Update PCB showed the split. Undo restored IO_IN, Escape canceled a second attempt, and Tab committed a subsequent rename. Clicking back on the sheet also committed the name.

A native window close while the caret was still in Net Name committed the pending edit and opened the save prompt for power_io.edasch. After Save and a fresh desktop open, the label on the TP4–U2 wire read SENSE and J3's separate stub still read IO_IN. TP4's displayed component value remained IO_IN. [Save prompt](label-close.png) · [Reopened schematic](label-reopened.png) · [Altium schematic editing, checked 2026-12-04](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques)

## Review status in the ECO dialog

On 2026-12-04 the Linux desktop ran on an isolated X11 display with software Vulkan. Two disposable Power IO copies exercised the dialog using pointer and keyboard input.

- **Split an existing routed net.** Open the routed board with only the TP4–U2 schematic label changed to SENSE. Choose **Design » Update PCB Document**, then **Validate Changes**. The split row showed a green Check, a blank Done cell and a message about the existing copper bridge. **Execute Changes** opened the PCB and added a green Done mark alongside Check. **Refresh Comparison** then reported that schematic and PCB were synchronized. Synchronization here covers net assignments. Checking physical copper is a separate DRC operation. [Validation](eco-check.png) · [Execution](eco-executed.png)
- **Block and recover a dependent row.** Add TP6 to IO_IN on the schematic, then open the ECO. Disable **Add component / TP6** and validate. **Only Show Errors** left one failed net update, with a red cross and a message naming the required TP6 add. **Report Changes** still included both modifications. Close the dialog and open **Panels » Messages » ECO** to find the same dependency error. Reopen the comparison, Shift-select both rows and use the right-click menu to disable and enable the pair. Executing directly showed two passes and two completed rows. [Filtered failure and full report](eco-errors-report.png)
