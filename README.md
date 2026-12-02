# Copperfold

Copperfold is a schematic capture and PCB layout application written in Rust. It aims to reproduce the familiar Altium Designer experience, one working design journey at a time. The first planned slice covers a two-layer power and I/O board from schematic capture through PCB layout, checks, and fabrication outputs. A shared Rust engine serves the desktop, CLI, and built-in MCP API.

**Current state:** The first-slice Rust implementation includes native project files, a shared command engine, ECO, checks, a local desktop, CLI, and stdio MCP. The separate [routed Power IO fixture](fixtures/power_io_routed) opens in the desktop with all seven nets connected, clean ERC/DRC, and a passing eight-file Output Job; its Gerber and drill output parses independently. The earlier [empty-board journey](docs/verification/desktop-journey-2026-11-28.md) covers human placement and one manual route. A full human route from the empty PCB and Altium experience parity remain open; live Altium comparison is outside the current [reference-use boundary](docs/specs/reference-provenance.md).

## Build and run

The pinned Rust toolchain is in [rust-toolchain.toml](rust-toolchain.toml).

```sh
cargo build -p copperfold
target/debug/copperfold project create my-board "My Board"
target/debug/copperfold desktop my-board/design.edaproj
```

Open the **catalog Power IO board** on Linux with `./target/debug/copperfold desktop fixtures/catalog_power_io/design.edaproj`. Select the PCB tab to see the routed headers, LED and resistor. Their symbol and footprint models are embedded for offline editing. [Board and verification record](docs/verification/catalog-power-io/README.md)

For the checked-in reference project, open [power_io.edaproj](fixtures/power_io/power_io.edaproj) in the desktop or run `target/debug/copperfold cli fixtures/power_io/power_io.edaproj erc`. `target/debug/copperfold mcp <project.edaproj> [attach|background|visible]` serves local stdio MCP; the default is `background`. The CLI can propose and apply an ECO, run ERC/DRC, save, and generate outputs. An interrupted Save All can be inspected with `target/debug/copperfold recover inspect <project.edaproj>`; an incomplete save blocks writable open until its files are reviewed and restored.

Run `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `python3 scripts/smoke_mcp.py` for the current checks.

- [Concept brief](concepts_brief.md)
- [Design](docs/designs/altium-eda-application.md)
- [Specifications](docs/specs/README.md)
- [Architecture decisions](docs/adr/README.md)
- [Implementation sequence](docs/plans/first-slice.md)

The project instructions in [AGENTS.md](AGENTS.md) establish Altium as the default reference for supported product behavior. The [workflow matrix](docs/specs/workflow-matrix.md) tracks evidence and implementation status.

To try external component libraries, open **Components → Import Library Part…** on a schematic and search the default LibrePCB source for **BC817**. Local and offline sources, the adapter interface and agent commands are documented in [Library import](docs/specs/library-import.md).

## License

You may use the project’s own source code under either the MIT License or the Apache License, Version 2.0, at your option. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)

Third-party dependencies and assets retain their upstream licenses. The bundled LibrePCB component, symbol, and footprint samples are provided under CC0-1.0. [Fixture sources and license texts](fixtures/libraries/README.md)
