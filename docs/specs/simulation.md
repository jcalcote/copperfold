# Circuit simulation

Public references reviewed 2026-12-13 include Altium [verification and preparation](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project), [analysis setup and execution](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) and the [ngspice manuals](https://ngspice.sourceforge.io/docs.html). [Decision 0017](../adr/0017-scoped-simulation.md)

## Run the Power IO experiment

Development preview archives include a batch solver and a Power IO setup loaded automatically on first dashboard use. Keep the simulation directory beside the executable. For source builds, install ngspice on PATH or set COPPERFOLD_NGSPICE to its absolute path. The shared library alone is insufficient. Open a copy of the routed Power IO project. Select **Simulate → Simulation Dashboard** on the schematic, then, for a source checkout, **Open setup…** and select [power-io-bypass.edasim](../../fixtures/simulation/power-io-bypass.edasim). Press **Verify** and **Run Simulation** or **F9**.

This test drives 1 mA AC into +5V. It holds LED_A at ground with an ideal zero-volt source, so R1 and C2 form a parallel load. All other parts are excluded. Click the +5V trace and choose sample 30. At 1 kHz expect 0.84673 V and about −32.14° phase. Switching between the current and voltage traces changes units.

## Probe the schematic

Following [Altium probe placement](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) and [operating point display](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running), reviewed 2026-12-14.

1. Select models and sources first. For repeated sheets, open the physical channel tab. Choose **Simulate → Place Probe** or **Sources & probes → Add**. The dashboard moves out of the way.
2. Hover to preview the target. Click a wire or pin endpoint for **Voltage**, or a modeled pin endpoint for **Current**. The status bar explains rejected targets. Esc or right-click cancels. Placement finishes after one successful click. Only one voltage marker per non-reference net is stored. Placing another on that net moves it. A dashboard-only voltage selection uses a connected pin until placed explicitly.
3. Press **F9**. In Results, select a probe trace and choose **Show on schematic**. In Select mode, click a colored tag to return to the trace. **Simulate → Hide Probes** temporarily hides all tags. Operating Point adds DC values to the tags. Positive current enters the chosen pin. The accompanying DC power is the pin voltage relative to the reference multiplied by that signed current. Sum both terminal powers for device dissipation. AC and transient tags select waveforms.
4. Under **Sources & probes**, clear a voltage checkbox or remove a pin current. Use **Save setup as…** to persist changes. Existing setups without locations or currents remain readable. Probe locations belong to the experiment, outside schematic undo and PCB synchronization. Re-place a marker if edits remove its wire or change the pinned location. A dangling model assignment fails verification.

The setup stores voltage anchors by compiled object ID and native point, and currents by physical reference and pin. The engine inserts ideal zero-volt series sources in the temporary deck only. DC pin voltage channels used for power count toward the 32 saved solver outputs. Derived power traces are calculated after parsing. Source currents without a physical pin remain dashboard-only. The dashboard, menu, single-click completion and explicit setup save are the supported paths. Active Bar and Properties editing for probes remain open.

## Prepare another experiment

1. **Models** lists components with at least two compiled nodes, including repeated sheet instances. Search by designator or value. Select only the models required. Check the suggested R, L, C or diode type and both pin numbers. Designators guide suggestions. Other parts can model a two-pin subcircuit such as the input LED of an optoisolator. Every excluded pin and device is open. Check loading assumptions.
2. **Sources & probes** offers the selected nets. Choose a reference node, source type, plus and minus terminals and DC value. AC magnitude is the small-signal excitation. Pulse starts at DC and uses half the period high with each edge one thousandth of the period. Independent current flows from plus to minus. Select voltage probes relative to the reference. The current entering each voltage source's positive terminal is recorded automatically.
3. Select **Operating Point**, **Transient** (step and stop in seconds) or **AC Sweep** (start and end frequencies in Hz and points per decade). Verify resolves connections, positive passive values, model constraints, DC return paths and probes. The solver can still reject an inconsistent circuit. Run executes one selected analysis on a background worker.
4. **Results** shows one trace at a time. Click or drag the cursor, or use the sample slider. AC shows linear magnitude and selectable phase in degrees on a log frequency axis. Transient uses actual solver times. Enter a bench reading in the displayed units to see measured minus simulated. This field is temporary. Changing the sample or trace clears it. Changes to project revision or setup invalidate the result.
5. **Save setup as…** writes a separate .edasim JSON file. Name it after the manifest for automatic loading. **Project setups** lists setups beside the current file. Save changes before switching setups or projects. Project Save All and Undo do not cover experiments. Recheck part references and pin functions after reannotation.

## Model provenance

Use SI values, engineering prefixes (M is mega, m is milli), or embedded decimal forms such as 4k7. Diodes take two increasing positive forward V/A pairs from the same curve. Cite the source, figure and temperature. The slope is ΔV / ln(I₂/I₁). The estimated emission coefficient is slope divided by thermal voltage at 27 °C. Saturation current is I₁ exp(−V₁/slope). The estimate excludes reverse breakdown, series resistance, charge storage, tolerance and thermal behavior. A source and explicit review flag are required before solving. Changing the points, source or selected pins in the UI clears review. An agent may propose pairs from a datasheet. Independently check the curve and pin mapping. A single typical value is insufficient.

## Automation and limits

The CLI actions after `copperfold cli project.edaproj` are `sim-parts`, `sim-verify [file.edasim]` and `simulate [file.edasim]`. The first lists compiled pins, the second prints the generated deck and the third returns JSON with axis and traces. MCP provides eda.simulation_parts, eda.simulation_fit_diode and eda.simulation_run. Fit returns an unreviewed estimate. Run takes a setup object using the same schema as the example. No arbitrary SPICE directives or file includes are accepted.

Runs allow up to 1,000 two-terminal models, 16 sources and 32 outputs. Requested steps are capped at 50,000. The local process has a 20-second time limit and a 64 MiB raw data limit. This implementation uses a floating dashboard, explicit component scope and net lists. Differential and independent power probes, compile masks, full-sheet automatic model selection, model file import, arbitrary waveform expressions and Altium result documents remain open.
