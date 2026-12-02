![Copperfold wordmark framed by a folded copper ribbon and traces leading to a chip](docs/images/copperfold-banner.png)

# Copperfold

Copperfold is a schematic capture and PCB layout application written in Rust. Its design goal is a familiar Altium Designer experience, built one board workflow at a time. The desktop editor, command-line interface, and built-in Model Context Protocol (MCP) server share one project session. An agent can edit the board you have open, and you can inspect and undo the change in the editor.

**Current scope.** The Linux desktop can take a two-layer board from schematic capture through footprint assignment, a reviewed engineering change order (ECO), placement, manual routing, design-rule checks, and Gerber and NC drill output. The Power IO examples exercise that journey. Copperfold uses its own native project files. Altium file exchange and broader workflow parity are future work. [Desktop walkthrough](docs/verification/gate4-power-io/README.md) · [Workflow coverage and known gaps](docs/specs/workflow-matrix.md)

## Try the Power IO board

Use the pinned Rust toolchain to build from the repository root. These Linux shell commands open a writable copy of a four-net board with two headers, an LED, and a resistor. Its component models are embedded, so opening it requires no catalog account or download. [Toolchain](rust-toolchain.toml) · [Example project](fixtures/catalog_power_io/README.md)

```sh
cargo build --locked -p copperfold
board_dir=$(mktemp -d)
cp fixtures/catalog_power_io/*.eda* "$board_dir/"
./target/debug/copperfold desktop "$board_dir/design.edaproj"
```

1. Open **board.edapcb** in the Projects panel. Follow the trace from the LED **D1** to the resistor **R1**.
2. With **Select** active and **Comp Drag → Connected Tracks** selected, drag the body of D1 a short distance into clear space. Both attached traces follow the pads. Release to place it, then press **Ctrl+Z** to restore the board.
3. Open **fabrication.edaoutjob** and choose **Generate Outputs** to inspect the fabrication files. The reference board produces six Gerber films and a plated drill file. [Catalog board and output verification](docs/verification/catalog-power-io/README.md)

On Linux, run `python3 scripts/install_linux_desktop.py target/debug/copperfold` to add Copperfold to your application menu and register its taskbar icon. The menu entry opens the project chooser. To use a release build, pass `target/release/copperfold` instead.

Linux is the platform used for the desktop walkthroughs. Windows x64 has a cross-built preview. Native Windows and macOS desktop verification is pending. [Platform status](docs/verification/gate6/README.md)

## Use the CLI or connect an agent

After closing the editor, run these commands in the same shell to check the example and export it. The CLI can also attach to an open session, so checks can use the current in-memory design.

```sh
./target/debug/copperfold cli "$board_dir/design.edaproj" drc
./target/debug/copperfold cli "$board_dir/design.edaproj" export "$board_dir/cam"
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

You may use Copperfold’s source code under either the MIT License or the Apache License, Version 2.0, at your option. Third-party dependencies and assets retain their upstream terms. The bundled LibrePCB component, symbol, and footprint samples use CC0-1.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE) · [Fixture sources and licenses](fixtures/libraries/README.md)
