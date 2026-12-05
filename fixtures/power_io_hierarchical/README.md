# Two-sheet Power IO

Open `power_io.edaproj` to inspect the routed Power IO board with its logic gate U2 and test point TP4 on a separate I/O schematic. The desktop created this project from a copy of the project-owned routed fixture. Its PCB, symbol library, footprint library and Output Job match the source files byte for byte.

Select **Navigator → IO_IN** to see J3-3, TP4-1 and U2-2. Click U2-2 to open the child sheet at that pin. In Properties, expand **Cross Probe Pins** and click **U2-2 · A** to locate pad 2 on the routed board. A fresh **Update PCB Document** comparison should have zero rows. [Desktop verification](../../docs/verification/hierarchical-power-io/README.md)
