Public documentation accessed 2026-12-24. Documented desktop states only. No live comparison or video timing.

1. [MCP](https://www.altium.com/documentation/altium-developer-center/altium-designer/mcp?version=5) connects the engineer’s own client to the open design via a machine-local extension. [Experimental schematic editing](https://docs.developer.altium.com/ad-mcp-docs/tools/editing/) requires beta eligibility and Preferences opt-in. Save a copy first. Changes remain open for save or discard.

2. Read sheet grid, components, pins, wires, labels, ports, inferred nets and faults. Resolve Workspace parts before placement. Create sheets, place, parameterize, move, rotate, mirror, remove, wire, mark or replicate blocks. Moving leaves wires behind. Redraw and verify against intended connectivity. Clearing can remove all wiring. Automatic drawing readability assessment and local-library resolution remain unconfirmed.

3. [Run ERC](https://docs.developer.altium.com/ad-mcp-docs/tools/erc/) to refresh compiled data, inspect severity, rule configuration and violations. Invalid filters report alternatives. [Highlight](https://docs.developer.altium.com/ad-mcp-docs/tools/highlighting/) targets on the sheet and disambiguate repeated objects.

4. [Panels → Simulation Dashboard](https://www.altium.com/documentation/altium-designer/circuit-simulation) requires a PCB project. Free sheets show a warning and disabled controls. [Start Verification](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) shows separate ERC and model checks, green success or warnings with Messages links. Repair missing ground, loops and missing models. Add Model manually or Assign Automatically through local path, installed libraries, Workspace and Octopart. Review candidates, status and mapped pins via Edit Model.

5. Check enabled sources and probes in Preparation. [Configure and run](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) selected analyses and outputs. Tutorial transient interval runs 0–60 µs at 100 ns steps. [SimData](https://www.altium.com/documentation/altium-designer/circuit-simulation/results) opens project SDF charts, plots and traces for inspection and reruns.

6. Symbol editor [Tools → XSpice Model Wizard](https://www.altium.com/documentation/altium-designer/circuit-simulation/creating-simulation-model) extracts diode IS, N and RS from forward I–V evidence. Enter measured or datasheet points manually or import CSV. Compare fitted plot with input, revise parameters and inspect updated fit before model creation and linking.

7. The [MCP catalog](https://docs.developer.altium.com/ad-mcp-docs/) documents no simulation, model fitting, autonomous datasheet extraction or proposal-review tools. Those agent paths and any dedicated studio are independent extensions. Exact layout, recovery timing and undo grouping remain unverified.
