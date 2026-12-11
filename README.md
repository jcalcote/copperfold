![Copperfold wordmark framed by a folded copper ribbon and traces leading to a chip](docs/images/copperfold-banner.png)

# Copperfold

Copperfold is a free, open-source schematic capture and PCB layout application written in Rust. It is an independent project for people who want to design their own boards locally using workflows familiar to Altium Designer users. That goal shapes how you drag a wired component, review an engineering change order (ECO), or cross-probe a schematic pin to find its PCB pad.

**Developer preview.** On Linux you can take a two-layer board from schematic capture and footprint assignment through ECO review, placement, manual routing, design-rule checks, and Gerber and NC drill output. Copperfold saves projects in its own native format. Altium file exchange is future work. [Desktop walkthrough](docs/verification/gate4-power-io/README.md) · [Workflow coverage and known gaps](docs/specs/workflow-matrix.md)

The desktop editor, command-line interface, and built-in Model Context Protocol (MCP) server share one project session. An agent can edit the board you have open, and you can inspect and undo its change in the editor.

## Build your first board

Start Copperfold and choose **New Project…**. The Logic Light walkthrough takes you from a blank sheet to a five-part indicator board. It lists the actual pin connections, shows how to route a via using the layer tabs, and shows what a clean ECO and finished output job look like. [Build Logic Light](docs/verification/logic-light/README.md)

Search for an orderable part by entering its manufacturer part number in **Components** and pressing **Enter**. The Datasheets.md public catalog works without an API key. Try `STM32F103C8T6` to preview its symbol and footprint, download its datasheet or place it on the sheet. [Catalog workflow](docs/specs/library-import.md#datasheetsmd-public-catalog)

## Try the Power IO board

![Power IO schematic and routed PCB open side by side in Copperfold](docs/verification/paired-editors/restored-layout.png)

The Power IO reference design has 17 components and seven nets on a 50 × 30 mm two-layer board. To try it on Linux, run these commands from the repository root with Rust installed. They build Copperfold and open a writable copy of the routed example. [Pinned Rust toolchain](rust-toolchain.toml) · [Routed Power IO project](fixtures/power_io_routed/README.md)

```sh
cargo build --locked -p copperfold
board_dir=$(mktemp -d)
cp fixtures/power_io_routed/*.eda* "$board_dir/"
./target/debug/copperfold "$board_dir/power_io.edaproj"
```

1. With **power_io.edasch** open, right-click its document tab and choose **Split Vertical** to see the schematic and PCB side by side.
2. In the schematic pane, choose **Tools → Cross Probe** and click pin 1 of **J3**, the connector at the lower right of the sheet. The PCB pane centers on its +5V pad. Press **Esc** to leave the tool.
3. In the Projects panel, double-click **fabrication.edaoutjob** and choose **Generate content** under **Output Container** to inspect the Gerber and NC drill files.

To try **Update PCB** from the beginning, substitute `fixtures/power_io` in the copy command above. That version has the populated schematic and an empty PCB. [Power IO starter](fixtures/power_io/README.md) · [Desktop walkthrough](docs/verification/gate4-power-io/README.md)

On a schematic, open **Components → Import Library Part…**. Choose **EasyEDA / LCSC** to search online by manufacturer part number (try `ESP32-C3`) or LCSC number (try `C2838500`). Select the result with the package you want, inspect its symbol, footprint and pin mapping, then choose **Import into project → Place**. Imported parts stay in the project for offline use.

The same dialog offers the official LibrePCB catalog and **Import from File → Open ZIP…** for a modern KiCad symbol and footprint package, including downloads from SnapMagic. Choose **Folder…** for an extracted package. [Library coverage and limitations](docs/specs/library-import.md)

For a smaller routing example, open a copy of `fixtures/catalog_power_io/design.edaproj` with its sibling documents. This is the four-component LED board with two headers, **D1**, and **R1**. [LED example](fixtures/catalog_power_io/README.md) · [Track and component drag examples](docs/verification/catalog-power-io/README.md)

Launch Copperfold and choose **New Project…**, enter a name and click **Create** to open a blank schematic. **Open Project…** opens an existing design. You can also pass a project file to the executable to open it directly. To start a project session without a window, use `copperfold --background <project.edaproj>`.

On Linux, run `python3 scripts/install_linux_desktop.py target/debug/copperfold` to add Copperfold to your application menu and register its taskbar icon. The menu entry opens the Projects screen. To use a release build, pass `target/release/copperfold` instead.

Linux is the platform used for the desktop walkthroughs. Windows x64 has a cross-built preview. Native Windows and macOS desktop verification is pending. [Platform status](docs/verification/gate6/README.md)

## Use the CLI or connect an agent

After closing the editor, run these commands in the same shell to check the example and export it. The CLI can also attach to an open session, so checks can use the current in-memory design.

```sh
./target/debug/copperfold cli "$board_dir/power_io.edaproj" drc
./target/debug/copperfold cli "$board_dir/power_io.edaproj" export "$board_dir/cam"
```

For an MCP client, set the stdio server command to the absolute path of the built `copperfold` executable. Pass `mcp`, the absolute path to the project manifest, and `attach` as three arguments to work in the open desktop session. Use `background` to allow the server to open a closed project without a window. The `eda.project_get` tool returns the project and revision; edits carry the revision they were based on. [MCP tools](docs/specs/mcp.md) · [Session ownership](docs/specs/session.md)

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
