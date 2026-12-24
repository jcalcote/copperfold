# S12 simulation replay · 2026-12-24

[Contract](../specs/012-s12.md) · [Ordered desktop scripts and analytic controls](012-s01-audit.md#acceptance-scripts) · [Integration source](../../crates/eda-engine/tests/simulation_replay.rs)

From the repository root, use a new directory for each desktop and reviewer. The ordinary test run uses temporary projects unless the output directory is set. Native object IDs vary. Construction, component values and pin maps are fixed.

```sh
out=$(mktemp -d)
COPPERFOLD_REPLAY_DIR="$out" cargo test --locked -p eda-engine --test simulation_replay
printf '%s\n' "$out"/*/*.cfproj
cargo test --locked -p copperfold --bin copperfold long_save_keeps_panels_and_grid_in_view
```

Open Filter/Filter.cfproj or Relay/Relay.cfproj and the adjacent .cfsim via Simulation Dashboard. Use the copies for independent steps after attempting construction. Record the entry, interaction and result separately on each [Linux backend](linux-desktop.md). For R5a save a new project in a long path at 1280 px width, hover the abbreviated status, open Panels → Components, then repeat with a short message and the Dashboard. Check grid, current revision and PCB context.

- **Filter.** Inspect VIN and both supplies with verification active. Transient and AC are enabled. The simulator attaches sources to wire ends. Schematic ERC alone sees floating wires, single-pin nets and virtual components. Require all six source terminals to resolve and check C2 returns to VSS. Recheck the tracked R1 and R2 assignments after revising their values.
- **Relay.** Switch from the parent to Channel and Two. Both inputs start linked to tick. The base occurrence displays the shared LINE and VCC sources. Coil reads VCC minus OUT and Reverse reads OUT minus VCC. Two has its own input and return and uses the common supplies. Choose the base child with the sibling stimulus and probes disabled, then restore full scope. Hold EN_Two low for the independent case. A missing K1_Two leaves its measured current unresolved. Inspect COMMON and NO in order even if the circuit solves. Single-pin EN warnings and virtual components are expected.
- **Power IO and agents.** Use disposable copies of fixtures/power_io_routed with the divider, sweep and bypass setups under fixtures/simulation. Follow [S11](012-s11.md) for the revision-bound agent calls and the separate wired divider, including geometry, undo and redo. The MCP tests cover contacts, verification and handle expiry. Use the desktop scripts for visual acceptance.

Use ngspice 47 on PATH or set COPPERFOLD_NGSPICE to its absolute path. The ordinary suite checks absent runtime in an isolated process. Run the solver controls separately.

```sh
cargo test --locked -p eda-engine --test simulation_replay -- --ignored --nocapture
cargo test --locked -p eda-engine --test studies dc_family_and_shared_values -- --ignored
cargo test --locked -p eda-engine --test simulation -- --ignored current_source_drives_power_io_bypass_network sweep_checks_limits_and_temperature_and_is_reproducible
cargo test --locked -p copperfold --bin copperfold s11_
```

The filter test compares every transient sample to an independent midpoint integration and every complex AC sample to the ideal transfer function. It saves and reloads the locked chart and both datasets. The relay test checks signed probes, contact voltage, power, release and retained export across the 10/12/14 V passes. The Power IO revision test changes the feed to 4 V before correcting the expected tap voltage to 1 V.
