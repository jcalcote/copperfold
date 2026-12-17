![Copperfold wordmark framed by a folded copper ribbon and traces leading to a chip](docs/images/copperfold-banner.png)

# Copperfold

Copperfold is a free, open-source desktop application for schematic capture and PCB layout, written in Rust. It follows Altium Designer's editing conventions so that familiar actions carry over, from wiring a schematic to reviewing an engineering change order (ECO) before it touches the board.

**Copperfold 0.4.0 adds 97 offline component families, 61 footprint presets, ten footprint guides and more precise schematic editing.** Start from a blank schematic or import a supported two-layer KiCad design. Native Altium document import and export remain future work. [Candidate notes](docs/releases/0.4.0.md) · [Workflow coverage](docs/specs/workflow-matrix.md) · [ERC and DRC coverage](docs/specs/rule-coverage.md)

**On main for 0.5.0** · [Multilayer boards](docs/specs/layer-stack.md) add a stack manager, inner routing, planes and separate drill programs. Check the documented limits before fabrication.

![Power IO schematic and routed PCB open side by side in Copperfold](docs/verification/paired-editors/restored-layout.png)

## Community

[Join the Copperfold Discord](https://discord.gg/G2psDGFWH2) for release announcements in **#announcements** and discussion in **#general**. Please report reproducible bugs in [GitHub Issues](https://github.com/jcalcote/copperfold/issues) so we can track fixes.

## Run Copperfold

This README describes the 0.4.0 candidate. Check the version on the release page for features available in published builds.

Download the archive for your platform from the [latest release](https://github.com/jcalcote/copperfold/releases/latest), extract it into a writable directory and open Copperfold. The archive includes Power IO and Catalog Power IO.

**Windows 11.** Copperfold is unsigned. Smart App Control may block the executable. The [release downloads](https://github.com/jcalcote/copperfold/releases/latest) also include Linux x86-64 and Apple silicon builds.

From a checkout with Rust installed through rustup, run:

```sh
cargo run --locked -p copperfold
```

Choose **New Project…** to start on a blank schematic or **Open Project…** to open an existing `.edaproj`. For a guided first design, build **Logic Light**, a five-part indicator with a header, a logic gate, an LED, a resistor and a capacitor. The walkthrough includes pin connections, placement, routing a via, and generating a BOM and fabrication files. [Illustrated walkthrough](docs/verification/logic-light/README.md) · [Pinned Rust toolchain](rust-toolchain.toml)

### Try a completed board

Power IO has 17 components and seven nets on a 50 × 30 mm board. From a Linux or macOS shell, open a writable copy:

```sh
board_dir=$(mktemp -d)
cp fixtures/power_io_preview/*.eda* "$board_dir/"
cargo run --locked -p copperfold -- "$board_dir/power_io.edaproj"
```

On Windows, copy the `fixtures/power_io_preview` directory and open its `power_io.edaproj` from Copperfold.

1. Right-click the schematic tab and choose **Split Vertical**. In the schematic, choose **Tools → Cross Probe** and click pin 1 of **J3**. The PCB pane centers on its +5V pad. Press **Esc** to leave the tool.
2. Open **fabrication.edaoutjob** from Projects. Choose **Generate content** under **Output Container** and inspect the generated files.
3. To try the schematic-to-PCB transfer yourself, start with a copy of `fixtures/power_io`. It has the same design with an empty PCB. Choose **Design → Update PCB Document**, validate the changes and execute the ECO. [Routed Power IO](fixtures/power_io_routed/README.md) · [Empty-board walkthrough](docs/verification/gate4-power-io/README.md) · [Smaller LED example](fixtures/catalog_power_io/README.md)

## Import a KiCad project

Choose **File → Import Wizard**, select a `.kicad_pro` with its matching schematic and board, and review the proposed files and connectivity comparison. **Finish** creates a new Copperfold project. Repeated child sheets share one editor and retain their physical references. The wizard imports supported layouts by default. In development builds, review multilayer imports in **Design → Layer Stack Manager**. Check routing, manufacturing notices and optional repairs before finishing. Select **Schematics only** to start with an empty board. [Supported designs and limitations](docs/specs/kicad-project-import.md)

## Simulate a circuit

For a small first circuit, open **Generic RC/rc.edaproj** from the package or copy [the fixture](fixtures/generic_rc). Press **F9** on Sheet1 and select **OUT [V]**. Sample 30 shows the low-pass filter response at 1 kHz. Open PCB1 to see the same three components routed.

![Generic RC schematic alongside the measured 0.84673 V output at 1 kHz](docs/verification/0.4.0/rc-ac.png)


In the extracted archive, open **Power IO/power_io.edaproj** and press **F9** on the schematic. The bundled solver runs an AC sweep offline. Select **+5V [V]** and move the cursor to 1 kHz to see the bypass network’s response.

![Copperfold Simulation Dashboard showing the Power IO voltage response at 1 kHz](docs/verification/0.3.0/power-io-ac.png)

For source builds, install the ngspice executable on PATH. Open a schematic and choose **Simulate → Simulation Dashboard**. Select parts and sources, then use **Simulate → Place Probe** on a wire or pin. Press **F9** for an operating point, transient response or AC sweep. Only selected models participate. [Try a Power IO simulation](docs/specs/simulation.md)

Use **Open setup…** and **F9** with routed Power IO to try a [three-terminal divider](fixtures/simulation/power-io-divider.edasim), [supply sweep](fixtures/simulation/power-io-sweep.edasim) or [digital buffer](fixtures/simulation/power-io-logic.edasim). Compare traces with **Add waveform…**. The [simulation guide](docs/specs/simulation.md#acquire-and-verify-spice-models) covers SPICE files, model pin assignments and operating-point checks.

## Find a part

Browse the [visual catalog](docs/verification/0.4.0/generic-atlas.pdf) or open **Generic Components.html** in the extracted package to search offline. Thirty families offer alternate ANSI and IEC drawings. The rest use shared artwork. The [footprint table](docs/verification/0.4.0/footprints.md) lists nominal dimensions. Check the actual device drawing and pin order before fabrication.

In the HTML catalog, select **Footprints**, choose a size on a family card and click **Customize**. In Copperfold, open **Components → Generic Components → Pin header → Footprint Wizard**. Choose **Pattern → Pin header**, five columns and two rows. Check the housing and drill against the part drawing. **Edit as arrays** exposes individual banks, circular placement, missing sites and custom numbering. [Array settings and limits](docs/specs/generic-library.md#footprint-wizard)

![Generic header with a numbered 2 × 5 pad preview](docs/verification/0.4.0/guided-header.png)

![NAND gate configuration with symbol and SOT23-5 footprint](docs/verification/0.4.0/nand.png)


| Starting point | What to do |
| --- | --- |
| Offline generic part | In **Components → Generic Components**, type `20k tht`, `4k7 0603`, `100nF` or `555` and click a tile. Review the package and pin map, choose **Place** and click the sheet. Red placeholders need review in **Properties → Configure Generic**. [Generic library and limits](docs/specs/generic-library.md) |
| Manufacturer part number | In **Components**, type `STM32F103C8T6` and press **Enter**. Manufacturer Part Search opens the public Datasheets.md catalog without an API key. Select the STMicroelectronics row, inspect the symbol and footprint, then place it or save individual assets, including the original PDF. |
| Resistor value | Search for `20k` and filter by mount, package, tolerance and rated power. Copperfold checks individual catalog records and shows which candidates have enough data to establish a match. |
| Library or downloaded file | In **Components → Import Library Part…**, choose the LibrePCB catalog, **EasyEDA / LCSC** for online lookup, or **Import from File** for a modern KiCad symbol-and-footprint ZIP or folder, including SnapMagic downloads. Review the pin-to-pad mapping before importing. |
| Distributor information | Choose **Mouser** in Manufacturer Part Search to use a personal Search API key configured under **Preferences → Parts Providers**. **Search DigiKey** opens a browser search for the selected part. |

Model availability and supported geometry vary by part. After acquisition, the project contains the editable native models. [Provider coverage](docs/specs/part-providers.md) · [Supported library formats and limits](docs/specs/library-import.md)

## Create your own components

Choose **File → New → Component**. Draw a symbol and footprint, add 3D bodies and an optional SPICE model, then review **Pin Mapping**. Choose **Save to Project** and **Save All**. Double-click the part in Components to place it. [Custom component guide and limitations](docs/specs/component-authoring.md)

With the PCB active, press **3** to inspect it in 3D and **2** to return to layout. Use **Checks** to find missing bodies, select a component and choose **3D Body** to attach a STEP file. [Mechanical inspection and STEP export](docs/specs/mechanical.md)

![Power IO in perspective with the missing body count visible](docs/verification/0.3.0/power-io-3d.png)

Power IO demonstrates the bare board. Its 17 components have no linked 3D bodies. Use **Views** to change orientation and the projection menu to switch between orthographic and perspective. Hold **Shift** and drag with the right mouse button to orbit.

## Edit and check a design

- **Schematic.** Place and rotate parts, wire with orthogonal segments, move connected symbols, annotate designators, and navigate hierarchical sheets. Cross-probe a pin to its PCB pad. [Desktop editing](docs/specs/ui.md)
- **PCB.** Review the ECO, place footprints, route manually across copper layers, slide traces and inspect clearance feedback. During placement, wiring, footprint movement or routing, press **Tab** over the canvas to pause for Properties. Resume to continue the pending edit. **Shift+F1** shows shortcuts for the current stage. [Desktop interaction checks](docs/verification/logic-light/interactions.md)
- **Verification and outputs.** Run schematic validation and board design-rule checks, locate findings, and generate Gerber, NC drill, BOM, pick-and-place and assembly outputs through an Output Job. Assembly variants can change fitted parts and their reported values. [Output formats](docs/specs/outputs.md) · [Assembly variants](docs/specs/assembly-variants.md)

**Check coverage.** Review omitted rules and unset limits before relying on a clean result. See [rule coverage and known gaps](docs/specs/rule-coverage.md).

**Silkscreen at the board edge.** The PCB editor shows the entire footprint, including any intentional overhang such as a module antenna. When exporting top and bottom Gerbers, Copperfold clips silkscreen to the board outline. Marks entirely outside the board disappear from the plot. The footprint and component placement stay unchanged. Check your fabricator’s required edge clearance separately. [Silkscreen export details](docs/specs/outputs.md#silkscreen-at-the-board-edge)

## Track revisions with Git

Install Git and configure your author name and email. Select **Use Git version control** when creating a project, or open **Project → History & Version Control → Commit** on an existing project. Choose **Add Project to Version Control** if needed. Save All, review the listed files, enter a message and commit locally. **Show History** compares saved revisions with the editor. A remote is optional. [Branches, recovery and tagged manufacturing releases](docs/specs/version-control.md)

## Use the CLI or connect an agent

The desktop, CLI and built-in Model Context Protocol (MCP) server share one Rust engine and one project session. An attached agent can change a design while you watch and undo its edits. With the Power IO copy above, run:

```sh
./target/debug/copperfold cli "$board_dir/power_io.edaproj" drc
./target/debug/copperfold cli "$board_dir/power_io.edaproj" export "$board_dir/cam"
```

For a stdio MCP client, use the absolute path to the `copperfold` executable and pass `mcp`, the absolute manifest path, and `attach`. Use `background` to open a closed project without a window. The desktop is the default when launching Copperfold directly. [MCP tools](docs/specs/mcp.md) · [Session ownership](docs/specs/session.md)

On Linux, `python3 scripts/install_linux_desktop.py target/debug/copperfold` installs an application-menu entry and icon for the built executable.

## Development

Contributors use Altium Designer as the baseline for menus, gestures, feedback, and recovery. The contributor guide explains how to research a workflow, handle an undocumented detail, and propose a necessary departure. [Contributing to Copperfold](CONTRIBUTING.md)

Run the workspace checks from the repository root:

```sh
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
python3 scripts/smoke_mcp.py
```

The design describes the shared Rust engine and desktop-owned session. The specifications define supported behavior, and the workflow matrix links each board task to verification evidence. [Design](docs/designs/altium-eda-application.md) · [Specifications](docs/specs/README.md) · [Architecture decisions](docs/adr/README.md) · [Workflow matrix](docs/specs/workflow-matrix.md) · [Brand assets](docs/images/README.md)

## License

You may use Copperfold’s source code and project-owned artwork, including its banners, logos, and application icons, under either the MIT License or the Apache License, Version 2.0, at your option. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)

Third-party dependencies and assets retain their upstream terms. The bundled LibrePCB component, symbol, and footprint samples use CC0-1.0. [Fixture sources and licenses](fixtures/libraries/README.md)
