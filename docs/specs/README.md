# Specifications

These specifications turn the Altium Designer clone goal into observable behavior and data contracts that implementation and tests must satisfy. The [design](../designs/altium-eda-application.md) gives the architecture and planned file inventory; these documents define each first-slice contract as it is completed. Altium behavior is the default for supported workflows; document a departure instead of silently inventing one.

| Specification | Status | Scope |
| --- | --- | --- |
| [Desktop workflow and interaction](ui.md) | Draft evidence baseline | Altium-documented first-board journey and first-slice desktop obligations. |
| [Workflow matrix](workflow-matrix.md) | Draft evidence baseline | Supported first-slice workflow, evidence, and verification status. |
| [Domain identity and authority](domain.md) | Draft contract | Persistent identity, authoritative design facts, units, derived views, and first-slice invariants. |
| [Shared commands](commands.md) | Proposed contract | Queries, mutations, revisions, errors, and undo. |
| [Schematic-to-PCB Update](eco.md) | Draft contract | ECO proposal, row validation, partial execution, stale-revision handling, and undo. |
| [Project session](session.md) | Proposed contract | Single owner, local attachment, visible/background lifecycle, and recovery entry. |
| [Built-in MCP](mcp.md) | Proposed contract | Tool discovery and mapping to shared commands. |
| [Native files](native-files.md) | Proposed contract | Manifest, CFB records, versioning, save, and recovery. |
| [Rules](rules.md) | Proposed contract | First-slice ERC/DRC checks and fixture thresholds. |
| [Outputs](outputs.md) | Proposed contract | Output job, Gerber, drill, reports, and revision manifest. |
| [Reference board](reference-board.md) | Proposed fixture | Datasheet-backed power and I/O netlist, package mappings, board constraints, and acceptance journeys. |

The [implementation sequence](../plans/first-slice.md) maps these contracts to build gates. Format golden files and exact fixture geometry remain implementation artifacts called out in the native-file and reference-board specifications. The accepted architectural decisions are indexed in [ADRs](../adr/README.md).
