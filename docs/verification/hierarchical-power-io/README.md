# Split routed Power IO across two schematics

Verified in the Linux desktop on 2026-12-04 using X11 and a software renderer. The starting project was a temporary copy of the routed Power IO fixture. The saved result is available as an example. [Open the example](../../../fixtures/power_io_hierarchical/power_io.edaproj)

| Action | Observed result |
| --- | --- |
| In Project, choose Add Child Schematic, enter IO and place the sheet symbol in free space on the parent. | The desktop opened a new empty IO.edasch tab. Both files appeared under Projects. |
| Return to the parent. Enclose TP4, U2, their shared wire and the short vertical supply branches and labels. In Edit → Refactor → Move Selected Sub-circuit to Different Sheet, choose IO. | Fifteen components stayed on the parent. Two moved to IO. The sheet symbol acquired entries for +5V, GND, IO_IN and IO_OUT. |
| Open Navigator, select IO_IN and click the J3-3 and U2-2 rows in succession. Follow an entry by double-clicking and return by double-clicking its child port. | The Navigator listed J3-3, TP4-1 and U2-2 together. Each jump opened the correct document. [Parent](net.jpg) · [Child](located.jpg) |
| In U2 Properties, expand Cross Probe Pins and choose U2-2. Use Cross Probe Pin U2-2 on the selected PCB pad. | Pad 2 on IO_IN was highlighted. The reverse probe opened IO.edasch at U2 pin 2. [PCB probe](pad.jpg) |
| In Design → Synchronize Sheet Entries and Ports, rename the child IO_IN port to SENSE and apply. Select the parent IO_IN and the child SENSE, then apply the entry to the port. | Both mismatches were visible after the rename. The repair restored the matching names. [Mismatch](repair.jpg) |
| Save from the child tab after transfer. Close and reopen the project and run Validate PCB Project and Update PCB Document. | The manifest and both schematics reopened together. ERC reported zero violations and the ECO had zero rows. The PCB SHA-256 matched the routed fixture, `37db9aad5417ef22ede9d8408d7b571bb26353b5ce561d5f0be4f31a2b0e74e9`. [Reopened ECO](eco.jpg) |

On a fresh copy of the saved example, placing a standalone child port produced one interface finding. Placing a parent entry with the same name cleared it. Two Undo operations removed both additions and left both documents clean. Independent release CLI opens returned no ERC findings, no DRC findings and no ECO rows.

The engine regression also exercises independent labels at identical coordinates, entry and port placement, undo/redo of the transfer, distinct document revisions, parent and child query results, and retention of a synthetic unknown field attached to U2. It checks that changing only the child dirties only its document after the structural save. It compares ERC, ECO, component bindings and board contents after reopening. [Regression test](../../../crates/eda-engine/tests/hierarchical_sheet.rs)

The public reference describes sheet symbols, child ports, refactoring and synchronization by name and I/O type. Desktop evidence above covers Copperfold on Linux. [Altium hierarchical designs](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs) · [Altium schematic connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)

## Edit the two-sheet project

On 2026-12-05 the Linux desktop opened a temporary copy of the checked-in two-sheet project on an isolated X11 display with software rendering.

| Action | Observed result |
| --- | --- |
| Drag the parent symbol by its body. Select it and drag its lower-right handle. Move IO_OUT from the left edge to the right. | The symbol moved and enlarged. IO_IN stayed on the left. IO_OUT’s connection point, label and wire stub moved together and the stub faced right. |
| Ctrl+click IO_IN. Drag the yellow port down on the child. | The child opened at the matching port. A vertical wire connected its new location to the original wire. |
| Select TP4 on the child. Choose the parent in the Refactor destination dialog. Press Escape, then repeat and click in free space on the parent. | TP4 followed the cursor. Escape returned the selection to the child without a new revision. The second placement committed one transfer. [Placed TP4 and revised symbol](rearranged.jpg) |
| Select IO_IN in Navigator and visit J3-3 and U2-2. Open U2 Properties and cross-probe pin 2. | Navigator listed J3-3, TP4-1 and U2-2. PCB Properties identified the selected object as pad 2 on IO_IN. |
| Temporarily rename the child IO_IN port. In Synchronize Sheet Entries and Ports, add a port for the unmatched entry with Enter and add an entry for the renamed port by clicking the lower symbol edge. | Each command opened the destination sheet and returned to the comparison. Both names had matches. Three Undo operations removed the two diagnostic additions and restored the original port name. |
| Save All, close the project window, and reopen the same copy. Run Validate PCB Project and Update PCB Document. | Zero ERC violations and zero ECO rows. The edited PCB file and the checked-in PCB had SHA-256 `37db9aad5417ef22ede9d8408d7b571bb26353b5ce561d5f0be4f31a2b0e74e9`. [Reopened comparison](edited-eco.jpg) |

The release desktop repeated the symbol edits, canceled and completed the TP4 move, and created both missing counterparts on a fresh fixture copy. After the diagnostic edits were undone and the window closed, independent release CLI opens returned zero ERC findings, zero DRC findings and zero ECO rows. The PCB bytes matched the fixture.

The three-sheet regression moves TP4 from IO to a sibling and then to the parent. It checks undo/redo, ownership and placement, the related save group, stable pin-to-pad bindings, and the reopened board. It also checks rejection of colliding entries and a resize that would move an existing entry. [Regression](../../../crates/eda-engine/tests/hierarchical_sheet.rs)
