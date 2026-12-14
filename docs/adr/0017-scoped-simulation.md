# 0017. Simulate explicitly selected schematic models with batch ngspice

Accepted 2026-12-13. [Simulation contract](../specs/simulation.md)

A physical part may have no electrical model. Requiring an MCU, switching converter and optoisolator model before inspecting a passive divider would block meaningful experiments. Use the compiled hierarchical schematic to bind an explicit list of two-terminal models by reference and pin. Show the scope in the dashboard. Excluded parts introduce no load. Recheck bindings whenever a setup runs.

Keep simulation stimuli, measurements and models independent of PCB synchronization. Store an experiment as an optional JSON .edasim file. Allow multiple experiments per directory. The desktop, CLI and MCP read the same engine catalog and generate a numeric SPICE deck. Run an external ngspice process in an isolated temporary working directory. A batch executable avoids unsafe Rust FFI and lets the engine report solver failures separately from project edits. Installation is a separate dependency. Only typed model parameters enter the deck. Names and citations remain outside it.

Model association by designator is sensitive to annotation changes. After renumbering or changing a part, review the assignments and save the revised setup. More general vendor subcircuits, persistent object bindings and simulation result documents are future extensions.
