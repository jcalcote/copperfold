# 0012. Share one project graph across separately saved schematic documents

Accepted 2026-12-04.

Altium documents a sheet symbol that refers to a separate child schematic and connects to its ports through named entries. Copperfold needs independent tabs and file history for both documents, together with project-wide connectivity, annotation and PCB source identities. [Altium hierarchical designs](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs)

Each child is a manifest member with its own CFB file and revision. The engine resolves ownership into one schematic graph for project commands. The desktop projects that graph onto the active document for drawing, picking and editing. File names come from the manifest. Symbols reference persistent child sheet IDs. The supported hierarchy is a tree with one instance per child. Repeated channels would require instance-specific component identities.

A transfer changes the sheet IDs of existing objects. Before accepting the transaction the engine checks the names and pin membership of the compiled electrical nets. It leaves board editing to the ECO workflow. Saving a new sheet or a pending transfer includes its linked documents in the save journal, because writing half could duplicate a component ID or leave a dangling manifest reference. Subsequent independent edits keep per-document save and history. [Native format](../specs/native-files.md) · [Power IO evidence](../verification/hierarchical-power-io/README.md)

On 2026-12-05 the transfer was extended to any two sheets in the tree. The editor previews placement in memory. One engine transaction changes ownership, placement and affected interfaces. The save group includes the intervening parent documents. The engine compares existing drawing IDs and pin identities on each named or unnamed net before and after the move. Geometry edits on a single sheet compare physical connections before accepting the drag.

On 2026-12-13 [0014](0014-explicit-sheet-channels.md) extended the one-instance restriction to allow explicit sibling references to a shared leaf.
