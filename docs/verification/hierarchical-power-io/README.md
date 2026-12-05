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
