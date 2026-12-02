# Power and I/O reference project

These native files are the first-slice software fixture. The schematic contains 17 placed components, 35 pins, seven named nets, and 28 horizontal/vertical wires. It is arranged as a left-to-right power path and lower I/O block. The PCB document starts empty so the ECO transfer can be exercised. The parts and geometry are authored for testing and are not a certified electrical design.

`SHA256SUMS` pins the exact checked-in manifest, schematic, PCB, library, and output-job bytes. The repository test reopens those files and confirms a no-edit save preserves the binary documents. The included `outputs/` directory is from the initial empty PCB; `scripts/verify_outputs.py` instead applies the ECO in a temporary copy and checks the resulting Gerber/NC Drill set with an independent parser.

Run `copperfold cli power_io.edaproj erc` to check the schematic. Run `copperfold cli power_io.edaproj apply-eco` to populate the PCB; this writes the changed board file, so use a copy of this fixture for experiments. `copperfold desktop power_io.edaproj` opens the visible editor, and `copperfold mcp power_io.edaproj` serves the same project through a background owner.

The expected net memberships and ECO object counts are asserted in [reference_board.rs](../../crates/eda-engine/tests/reference_board.rs).
