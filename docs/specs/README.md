# Specifications

These specifications turn the Altium Designer clone goal into observable behavior and data contracts that implementation and tests must satisfy. The [design](../designs/altium-eda-application.md) gives the architecture and planned file inventory; these documents define each first-slice contract as it is completed. Altium behavior is the default for supported workflows; document a departure instead of silently inventing one.

[Release workflow reviews](../plans/retrospective.md) · [Roadmap to 1.0](../plans/road-to-1.0.md) · [Altium workflow parity inventory](../parity/README.md)

| Specification | Status | Scope |
| --- | --- | --- |
| [Manufactured board revision](../plans/0.16.0.md) | 0.16.0 | Source changes through reviewed delivery and [local qualification](016-m14.md) |
| [Scale, reliability and recovery](../plans/0.15.0.md) | 0.15.0 | Layout, design checks and package qualification |
| [Desktop productivity](../plans/0.14.0.md) | 0.14.0 | Preferences, shortcut assignment, command surfaces and desktop workflow verification |
| [Migration](013-m01.md) | [0.13.0 milestones](../plans/0.13.0.md) | Import Wizard, conversion fidelity, portability and independent checks |
| [Print and Draftsman](technical-documentation.md) | 0.9.0 | Direct printing, linked technical drawings, PDF output, templates and automation |
| [Component management](component-management.md) | P4A–P11 | Part Choices, library revisions, sourcing and evidence |
| [Reference sources and comparison boundary](reference-provenance.md) | Project research boundary | Public-document provenance and gate before any live Altium product/output use. |
| [Desktop design environment](design-environment.md) | Chapter reviewed 2026-12-02 | Cross-editor gestures, document and panel lifecycle, selection, acceptance checks and later topic inventory. |
| [Desktop workflow and interaction](ui.md) | Draft evidence baseline | Altium-documented first-board journey and first-slice desktop obligations. |
| [Schematic editing and reuse](schematic-reuse.md) | 0.8.0 | Selection, numbering, hierarchy and reusable circuits |
| [Schematic buses](schematic-buses.md) | Implemented subset | Range labels, entries, hierarchy, member validation and scalar ECO. |
| [Schematic wiring](schematic-wiring.md) | Implemented subset | Wire modes, segment selection, anchored edits, cleanup and recovery. |
| [Layer stack](layer-stack.md) | Implemented subset | Multilayer editing, planes, via types, drill programs and transmission line estimates. |
| [PCB physical rules](physical-rules.md) | Implemented subset | Net classes, routing priorities, fabrication profiles and applicable constraints. |
| [High-speed paths and tuning](pcb-timing.md) | Implemented subset | xSignals, timing profiles, high-speed checks and single or paired accordions. |
| [Routing preflight and trials](routing-planning.md) | Implemented subset | Shared connection graph, routing constraints, candidate comparison and reviewed commit. |
| [Guided PCB routing](guided-routing.md) | Implemented subset | ActiveRoute selection, hard guides, layer distribution and coupled review. |
| [Batch routing](batch-routing.md) | Implemented subset | Placement comparison, automatic paths, coupled and timed groups, congestion analysis, named strategies, partial review and scoped application. |
| [Related PCB signals](pcb-signals.md) | Implemented subset | Differential pairs, schematic directives, multi-routing, persistent swap groups, reviewed optimization and geometric checks. |
| [PCB placement and package escape](pcb-placement.md) | Implemented subset | Placement, room copies, generated parts, pad stacks, thermal vias, fanout and shielding. |
| [Interactive PCB routing](pcb-routing.md) | Implemented subset | Track and via sizing, pushing, locks, route cleanup, un-routing and the [0.5.0 PCB plan](../plans/pcb-0.5.md). |
| [PCB graphics](board-graphics.md) | Implemented subset | Place, edit and plot artwork on both faces. |
| [Project version control](version-control.md) | Implemented subset | Local Git, visual revision review, recovery, branches and manufacturing releases. |
| [Generic components](generic-library.md) | 0.4.0 | Parametric offline parts, packages, sourcing and the [wizard roadmap](../plans/footprint-wizards.md). |
| [Parametric component packaging](parametric-packaging.md) | 0.6.0 P1 | Radial capacitor variants, mechanical fit and substitution review. |
| [Custom components](component-authoring.md) | Implemented subset | Author symbol, footprint, 3D bodies and simulation model, check assignments and reuse. |
| [Mechanical integration](mechanical.md) | Implemented subset | Attach STEP bodies, inspect PCB geometry, screen clearance and export assemblies. |
| [PCB fills and solid regions](fixed-copper.md) | Implemented subset | Draw, edit, connect, check and plot fixed copper on either signal layer. |
| [Polygon pours](polygon-pours.md) | Two-layer desktop slice | Solid, hatched and outline modes, connection styles, order, editing, derived connectivity and output. |
| [Direct PCB placement](pcb-primitives.md) | Two-layer desktop slice | Free objects, direct placement and editing |
| [Circuit simulation](simulation.md) | Scoped ngspice analyses | Models, sources, probes and results. [0.12.0 contracts](../plans/0.12.0.md) and [replay](../verification/012-replay.md). |
| [Workflow matrix](workflow-matrix.md) | Draft evidence baseline | Supported first-slice workflow, evidence, and verification status. |
| [Power ports and flags](power-ports.md) | Implemented subset | Schematic-only global supplies, grounds and ERC drive annotations. |
| [Connected selection drag](connected-drag.md) | Implemented subset | Preserve physical connectivity when moving a schematic section. |
| [Schematic colors](schematic-colors.md) | Implemented subset | Symbol fills, local overrides, recovery and net color transfer. |
| [Schematic symbol rendering](schematic-symbol-rendering.md) | Public reference and proposed rendering contract | Pin marks, placement, transformations and visual verification. |
| [Multi-part component placement](multi-part-components.md) | Implemented and exercised on the split 74HC02 | Independently placed gates and power units, package annotation, ECO and manufacturing identity. |
| [Part provider interface](part-providers.md) | Target contract, 2026-12-10 | Manufacturer search, supplier offers, independent asset downloads, matching and acquisition. |
| [KiCad project import](kicad-project-import.md) | Two-layer board and schematic conversion | Sheet instances, embedded definitions, board links and conversion acceptance. |
| [CM5 IO Board import](cm5-import.md) | Incremental | Component interoperability and fixture acceptance. |
| [Library import](library-import.md) | Implemented subset | Catalog adapters, external device resolution, native symbols, footprints and offline placement. |
| [Domain identity and authority](domain.md) | Draft contract | Persistent identity, authoritative design facts, units, derived views, and first-slice invariants. |
| [Shared commands](commands.md) | Proposed contract | Queries, mutations, revisions, errors, and undo. |
| [Schematic-to-PCB Update](eco.md) | Draft contract | ECO proposal, row validation, partial execution, stale-revision handling, and undo. |
| [Project session](session.md) | Proposed contract | Single owner, local attachment, visible/background lifecycle, and recovery entry. |
| [Built-in MCP](mcp.md) | Proposed contract | Tool discovery and mapping to shared commands. |
| [Native files](native-files.md) | Proposed contract | Manifest, CFB records, versioning, save, and recovery. |
| [Rules](rules.md) | Implemented subset | ERC/DRC checks and fixture thresholds. |
| [Rule coverage](rule-coverage.md) | Audited subset | Public reference inventory, gaps, scenario tests and CI change detection. |
| [Outputs](outputs.md) | Proposed contract | Output job, Gerber, drill, reports, and revision manifest. |
| [Output Job containers](output-containers.md) | Implemented subset | Named jobs, folder links, order and generation. |
| [Plot and drill setup](plot-drill-setup.md) | Implemented subset | Direct and job Gerber, X2 and NC registration and validation. |
| [IPC-2581 electrical review](intelligent-exchange.md) | Implemented subset | Direct revision A export for two-layer boards, independent readback and exclusions. |
| [CAM inspection](cam-inspection.md) | Implemented subset | Read exported Gerber and NC files, verify physical order and registration, inspect and measure. |
| [Electrical verification](electrical-verification.md) | Implemented subset | Testpoints, copper extraction and IPC-D-356A comparison. |
| [Manufacturing drawings](manufacturing-drawings.md) | Implemented subset | PDF containers, print profiles, variants and drawing freshness. |
| [Local release](local-release-flow.md) | Implemented subset | Validation, staging, review and reproducible folder or ZIP delivery. |
| [Manufacturing qualification](manufacturing-qualification.md) | Verification scope | Independent release, CAM, drawing and external board controls. |
| [Comprehensive audit](comprehensive-audit.md) | Verification scope | Public chapters, inventory and release evidence. |
| [Local candidate](local-candidate.md) | Verification scope | Extracted package, site and pre-publication checks. |
| [Assembly publication](assembly-publication.md) | Implemented subset | Approved alternatives, job and generator population, BOM and placement reports. |
| [Assembly variants and placement outputs](assembly-variants.md) | Implemented subset | Population management, comparison, manufacturing drawings and variant-aware purchasing and placement. |
| [Reference board](reference-board.md) | Proposed fixture | Datasheet-backed power and I/O netlist, package mappings, board constraints, and acceptance journeys. |

The [implementation sequence](../plans/first-slice.md) maps these contracts to build gates. Both the empty ECO fixture and the [routed golden board](../../fixtures/power_io_routed) have checksummed native bytes; the latter also has readable footprint geometry and board layout exports. The accepted architectural decisions are indexed in [ADRs](../adr/README.md).

The [2026-11-28 interactive desktop journey](../verification/desktop-journey-2026-11-28.md) records the partial Power IO board workflow verified through the GUI, its 40 remaining DRC findings, and independently parsed routed outputs. It supersedes the earlier source-only GUI status while leaving full-board completion open.

The [2026-11-29 routed-board check](../verification/desktop-routed-2026-11-29.md) verifies a complete board state through GUI open, inspection, DRC, outputs, save, and reopen. A full human placement/manual-route pass from the empty fixture remains open.
