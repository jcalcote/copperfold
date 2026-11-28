# Altium Designer clone

This project aims to reproduce the familiar Altium Designer experience, one working design journey at a time. The first planned slice covers a two-layer power and I/O board from schematic capture through PCB layout, checks, and fabrication outputs. A shared Rust engine will serve the desktop, CLI, and built-in MCP API.

**Current state:** Design and first-slice specifications are in the repository; application code has not started.

- [Concept brief](concepts_brief.md)
- [Design](docs/designs/altium-eda-application.md)
- [Specifications](docs/specs/README.md)
- [Architecture decisions](docs/adr/README.md)
- [Implementation sequence](docs/plans/first-slice.md)

The project instructions in [AGENTS.md](AGENTS.md) establish Altium as the default reference for supported product behavior. The [workflow matrix](docs/specs/workflow-matrix.md) tracks evidence and implementation status.
