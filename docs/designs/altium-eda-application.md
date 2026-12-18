# Copperfold — Rust EDA Application

* **Author:** John Calcote
* **Status:** Proposed
* **Date:** 2026-11-28

**Permanent design principle.** Follow Altium’s engineering domain model and user workflows wherever practical. Substitute independent infrastructure for proprietary services while preserving the relationships, terminology and interactions that Altium users expect. [ADR 0067](../adr/0067-independent-component-infrastructure.md)

**[Permanent 1.0 release criterion](../adr/0068-permanent-release-criterion.md).** An experienced Altium Designer user must be able to complete and revise a conventional professional single-board design through manufacturing release in Copperfold without missing fundamental capabilities, extensive retraining or reliance on another EDA application.

[Roadmap to 1.0](../plans/road-to-1.0.md) · [Altium workflow parity inventory](../parity/README.md)

## Overview

This design begins an Altium Designer clone implemented as a Rust desktop EDA application. “Clone” is the product goal: in supported workflows, an Altium user should find both the needed functions and a sufficiently familiar interface and interaction pattern that choosing between the applications no longer matters in ordinary use. People and agents will work on the same project through a desktop interface, a command-line interface (CLI), and a built-in Model Context Protocol (MCP) API. The first release slice will support a complete, small two-layer board workflow on Windows, macOS, and Linux. Later slices will expand capability and experiential similarity as Altium changes.

For any supported function or interaction in this Altium Designer clone, Altium behavior is the default specification. Before deciding behavior that Altium can answer, inspect its documentation or authorized observed use. Ask the author only about choices Altium cannot settle or about a proposed departure. Record each departure with its reason and effect on an Altium user's task. Cross-platform operation and agent control add capabilities that Altium documentation may not address. The project uses its own native file format; byte-for-byte Altium file compatibility is a separate later concern.

## The Problem

EDA features depend on one another. A schematic editor, board editor, rule checker, and fabrication exporter can each appear functional while failing to carry a design safely from one stage to the next. Changes to a schematic can also damage board work if component and net identities are lost. Agent access raises the cost of an unclear edit: an automation command needs to identify what it changed, detect stale state, and offer a way to recover.

The project needs a foundation that completes one board from schematic to fabrication files, keeps saved projects usable as the feature set grows, and exposes the same design behavior through human and agent interfaces. A feature list alone would miss the intended experience: familiar screen organization, terminology, commands, editing gestures, feedback, and recovery matter to an Altium user. Progress must be measured by working design journeys and stated evidence. No fixed release can promise permanent 100% coverage of a changing Altium Designer.

## Goals

1. Complete a specified two-layer reference board from schematic capture through footprint assignment, placement, manual routing, electrical and design-rule checks, and fabrication output.
2. Make committed changes from the desktop, CLI, and MCP API produce consistent project state, validation results, and undo behavior.
3. Save and reopen native projects, retain earlier document versions, detect mismatched documents after an interrupted Save All, and support manual recovery. Define how older document versions migrate as features are added.
4. Run the first complete workflow on Windows, macOS, and Linux, with platform-specific interaction and output checks.
5. Keep specifications, architecture decisions, and meaningful tests in the repository. Require formatting, builds, tests, and Clippy with warnings denied before accepting generated or handwritten code.
6. Track Altium Designer clone fidelity with evidence. For each supported workflow, record important differences in functions, layout, commands, shortcuts, feedback, and recovery. Mark behavior inferred from documentation as provisional until it can be checked through an authorized observation path.

## Non-Goals

1. Full Altium feature coverage in the first slice. Advanced routing, broad libraries, 3D, simulation, multi-board work, and cloud workflows can enter later slices when specified.
2. A universal threshold at which all Altium users should switch to this application.
3. Mobile support in the first slice.
4. Altium project import or export in the first slice. File exchange remains a later, separately measured goal.

## Open Questions

The exact human/agent interaction policy in a visible session remains open. A human can edit while an agent is working; the engine must reject stale commands, but the UI need not lock the human out. The presentation of conflicting edits, agent activity, retries, and interruptions can be designed later. Window-close and background-session lifetime rules also remain to be specified with the launch and session commands.

Altium documentation cannot decide how this application's MCP agents share a live session. That interaction policy remains open as described above. [Altium system requirements](https://www.altium.com/documentation/altium-designer/installation-management/system-requirements)

## Critical User Journeys (CUJs)

### CUJ 1: Complete a small two-layer board

* **Given:** A new native project, symbols, footprints, and a defined two-layer power and I/O reference circuit with a power input, regulator, indicator, protection parts, test points, and multiple connectors.
* **When:** A user captures the schematic, assigns footprints, applies a reviewed schematic-to-PCB update, places and manually routes the board, runs ERC and DRC, and exports fabrication files.
* **Then:** The project reopens with the same authoritative design; missing mappings, unconnected nets, and rule violations are reported at affected objects; the outputs identify the design revision and export settings. The visible workflow is evaluated against its Altium reference for familiar actions and feedback.

### CUJ 2: Agent edits a visible project

* **Given:** A project is open in the GUI and an agent can connect to its MCP API.
* **When:** The agent reads the project revision and commits a valid edit.
* **Then:** The open GUI shows that edit, the agent receives the new revision and changed objects, and undo can reverse the committed operation. If a human edit invalidates the agent's expected revision, the agent's stale command is rejected without changing the project.

### CUJ 3: Agent edits in the background

* **Given:** The project is closed and the agent's instructions permit a background opening.
* **When:** The agent starts the application without a window, makes a valid change through the same command engine, saves, and closes.
* **Then:** Opening the project visibly shows the saved change. A second process cannot write the project concurrently.

## Technical Plan (Architecture)

### Application and project ownership

The application runs with a visible desktop interface or in background mode, using the same project engine in both cases. If a project is already open in a visible session, an agent attaches to it; committed changes appear in that GUI. If no session exists, an agent may launch the application visibly or in background mode, according to the task and user instructions. A background session can complete work, save, and exit. Opening a window later may load the saved project; live promotion of a background process into a GUI session is not a first-slice requirement. This follows Blender's documented background-mode pattern, while attachment to an existing session is this project's own requirement. [Blender command-line arguments](https://docs.blender.org/manual/en/5.1/advanced/command_line/arguments.html)

For a visible session, closing a project with modified documents will present a save decision for the affected documents, matching Altium's documented close behavior. How an in-flight agent task is interrupted or allowed to finish remains within the deferred human/agent interaction policy. [Altium save-on-close behavior](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

One process owns a project at a time. A request for an already open project attaches to its owner instead of loading a second writable copy. If no session exists, the new process acquires exclusive ownership before loading. Project identity is based on a canonical location and persistent project ID, not only a display name. Crash recovery and lock takeover must distinguish an abandoned owner from a live one; neither can silently overwrite another session's work.

### Domain model and derived views

The engine owns project, document, library-reference, rule, and output state. Authoritative objects include schematic components and connectivity, footprint bindings, PCB components and pads, board outline and layers, tracks and vias, and rule settings. Every cross-document object has a persistent identity independent of its displayed name. Coordinates and physical values use explicit units at the command boundary. Derived connectivity, unrouted connections, check results, and render caches are rebuildable from authoritative data.

Altium links schematic and PCB components by unique identifiers rather than designators. For repeated schematic channels, its PCB identity also incorporates the parent sheet-symbol identity. The domain model must leave room for that parent context even though the first reference board is simple. [Altium component matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

The power and I/O board exercises the end-to-end design but does not cover large pin maps, multi-part components, or schematic hierarchy. The model and tests must include synthetic high-pin-count mappings and additional document relationships before claiming that later microcontroller work will avoid a redesign. Those tests can establish core invariants; they cannot prove every future Altium workflow fits the first model.

### Schematic-to-PCB changes

For the first slice, the schematic owns component instances and logical pin connectivity. The PCB owns footprint placement, board geometry, and routing. Both documents retain stable IDs for corresponding objects, separate from visible designators and net names. A compiled connectivity view can be rebuilt from the schematic; it is not an authoritative saved document.

An **Update PCB** command compares the current schematic-derived circuit with the PCB's corresponding components, pads, and nets. It produces a proposed ECO that identifies additions, removals, and changes by stable ID and states what existing placement or routing would be affected. The user or agent can inspect, enable, and validate change rows. Valid enabled rows execute as one undoable project transaction; invalid rows remain unapplied and visible for correction, as in Altium's ECO dialog. Dependencies between rows must be checked before execution so an apparently valid row cannot apply without a required change. A revision check rejects the entire ECO if any source schematic, library, constraint, or target PCB input has changed since it was prepared. The first slice does not offer arbitrary PCB-to-schematic connectivity edits; later reverse operations will require their own explicit contracts.

This follows Altium's common one-direction workflow and reviewable ECO behavior. Its documented reverse synchronization is narrower than its schematic-to-PCB path, so the first slice does not claim general two-way parity. [Altium synchronization documentation](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

### Shared command boundary

Desktop actions, CLI commands, and MCP tools send typed queries and commands through the same project engine inside the owning application process. Commands carry object IDs, units, expected project revision, and operation-specific inputs. The engine returns changed objects, the new revision, validation findings, and structured errors. A desktop drag may show temporary previews, then commits one command for undo. The owning process broadcasts committed revisions to any visible window and attached clients; each view refreshes from that authoritative session. Background mode runs this same engine without creating a window.

The initial public operations cover project and document queries, object lookup, schematic edits, footprint binding, ECO proposal and application, board placement and manual routing, ERC/DRC, undo, save, and fabrication export. CLI commands and MCP tools adapt these operations; they do not implement separate mutation rules. Long operations report progress and retain a revision reference. The MCP API must expose enough read operations for an agent to discover valid targets and interpret validation results without screen scraping.

```text
optional desktop UI ─┐
CLI client          ─┼─> owning application session ─> project engine ─> native project files
MCP client          ─┘              │                       │
                                    └<─ results/revisions ──┘

schematic ─> compiled connectivity ─> proposed ECO ─> validation ─> PCB
```

### Native files and recovery

The native project is a directory with a text manifest and separately versioned binary schematic and PCB documents. The manifest lists document references and project-level settings. Each schematic sheet can be a separate binary document; symbols and footprints live in separate library documents, with component-to-model links. A derived project-structure view can be regenerated rather than treated as authoritative. The initial manufacturing configuration is a separate text output-job document linked from the project. These broad roles follow Altium's documented project file, library, generated structure file, and ASCII OutJob. Each design file may contain many objects; no file-per-object layout is required. [Altium project file](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document?version=22) · [Altium file-based libraries](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries) · [Altium generated structure](https://www.altium.com/documentation/altium-designer/creating-projects-documents) · [Altium output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs)

Native schematic and PCB documents use the same CFB container technology as Altium. Their named streams follow Altium's observed organization: schematic object records in a main stream with separate embedded data streams, and PCB records grouped by object kind with stream headers and data. Schematic records use property maps; PCB records use the corresponding text-property or typed-binary pattern where Altium's layout is understood. Project-owned format versions and fields cover capabilities that have no Altium equivalent. The repository specifies the exact native bytes, including unknown-field behavior, and provides a text export for inspection. This keeps the native format independently defined while following Altium's document structure. [Altium SDK schematic sample](https://docs.developer.altium.com/ad-sdk-docs/samples/SaveSchDocToAscii/) · [KiCad importer format reference](https://dev-docs.kicad.org/en/import-formats/altium/index.html) · [KiCad parser source](https://docs.kicad.org/doxygen/altium__pcb_8cpp_source.html) · [Rust Altium reader](https://docs.rs/altium-format/latest/altium_format/)

For later file exchange, use the public Altium reader implementations as working evidence for supported records and investigate specific failures with published sample files. Check source licenses before copying implementation code. Native files do not promise byte-for-byte Altium compatibility.

References use persistent IDs. Each released record type defines how unknown fields and unsupported versions are handled; changes made during development are collected into a release-boundary migration when meaning changes. A released format version changes at most once for a release. Each changed document is saved through a temporary file, then replaces its working file. The previous saved version is archived in local history, enabled by default with configurable retention. A Save All operation saves modified documents in sequence, without a project-wide transaction. This follows Altium's documented local save behavior. Altium's Local History keeps prior saved document versions when enabled and uses a configurable time-based retention; its separately configured Auto Save Backup can keep up to ten versions of modified open files. [Altium save recovery](https://www.altium.com/documentation/knowledge-base/altium-designer/file-type-not-recognised-when-opening-a-pcb-document) · [Altium Local History](https://www.altium.com/documentation/altium-designer/preferences/data-management) · [Altium Auto Save Backup](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

After an interrupted save, the loader checks document integrity and compares schematic and PCB state. It reports a mismatch rather than silently reconciling or overwriting either document. A user can inspect and restore earlier versions from history and rerun comparison and validation. A coherent version set may be recoverable if the needed per-document versions still exist; per-document history alone does not guarantee that such a set is available or identify it automatically. Derived views can be regenerated after load. Altium file exchange is a later capability and does not determine native persistence. Performance checks should include generated boards with 50,000 and 500,000 saved primitive objects, including pads, track segments, vias, and graphics. The author's target is for a 500,000-object save to finish within a few seconds on a defined local test machine. The implementation plan must specify the machine, data size, exact time threshold, and whether the measurement includes durable commit. These workloads are not file-format or engine limits.

### Checks, outputs, and portability

ERC and DRC consume the same project state whether invoked from the GUI, CLI, or MCP. Findings carry rule IDs, object IDs, locations, and explanations. Fabrication export uses a checked project revision and records its settings so outputs can be traced to that revision. The first acceptance board will define the exact rule set and files needed to manufacture it; later boards expand coverage.

For supported rules, the desktop should present a table-based constraint workflow comparable to Altium's current Constraint Manager and transfer schematic-side constraints with the ECO. Altium also supports an older PCB Rules and Constraints Editor; its Constraint Manager is the documented default for eligible new projects, so it is the first-slice reference. This specifies the user workflow and a small initial rule set, not the full Constraint Manager feature set. [Altium constraint workflows](https://www.altium.com/documentation/altium-designer/sch-pcb) · [Altium new-project default](https://www.altium.com/documentation/knowledge-base/altium-designer/switch-from-constraint-manager-to-design-rules)

The first slice's output-job document names the fabrication outputs and check reports to generate, so the same saved configuration can be run from GUI, CLI, or MCP. The application also provides a first-party text export of binary schematic and PCB documents for inspection and recovery. Altium documents ASCII OutJobs and ASCII save forms for schematic and PCB files; our exported text format will be documented independently. [Altium output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) · [Altium document save filters](https://docs.developer.altium.com/ad-sdk-docs/reference/dxp/IServerDocument/)

The engine, native format, rules, and API contracts are platform independent. The desktop uses upstream egui/eframe with its wgpu renderer; project-owned UI code supplies Altium-oriented panels and schematic and PCB canvases. Windowing, dialogs, input, clipboard, display scaling, and packaging sit behind platform-facing code. A focused prototype must prove selection, zoom, pan, drag and routing previews, panel movement, text entry, and display scaling on Windows, macOS, and Linux before the first-slice shell grows. CI runs formatting, builds, tests, and Clippy with warnings denied on a pinned Rust toolchain; platform interaction checks require real GUI runs on each system. [eframe platforms and renderer](https://github.com/emilk/egui/blob/main/crates/eframe/README.md)

### Altium-oriented experience

For each supported workflow, maintain a dated reference describing Altium's visible sequence: screen organization, terminology, commands, shortcuts, object selection and editing gestures, default behavior, feedback, and recovery. Altium defines the workflow; the project documents and implements it rather than asking the author to design a replacement. Build the desktop UI to preserve those expectations where the corresponding feature exists. Record deliberate differences and their effect on a user's task. Evaluate the workflow with repeatable tasks and, when available, observation by Altium users; a screenshot match or matching command name alone does not prove the intended experience. Public documentation can guide early work, but claims based on it remain provisional until an authorized observation path is available. The target is practical substitutability for everyday work, not a permanent 100% feature count.

### Repository contracts

The repository will contain versioned specifications for project data, commands, rules, outputs, and acceptance journeys; ADRs for architecture decisions; and a workflow matrix covering both capability and user experience relative to Altium. Each implemented behavior links to meaningful tests. Documentation-based observations are provisional until verified through an authorized observation path. The application depends on no Artcraft facade or document model; a small library from that ecosystem may be evaluated for a concrete, replaceable need.

### Documentation-led decisions

| Area | Altium documentation establishes | First-slice direction |
| --- | --- | --- |
| Project files | A text project file references separate design documents and stores project options. [Project file](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document?version=22) | Text manifest, separate binary schematic and PCB documents. |
| Binary records | The schematic SDK sample identifies an OLE compound file; independent KiCad and Rust readers document CFB streams and record layouts. [SDK sample](https://docs.developer.altium.com/ad-sdk-docs/samples/SaveSchDocToAscii/) · [KiCad importer](https://dev-docs.kicad.org/en/import-formats/altium/index.html) · [Rust reader](https://docs.rs/altium-format/latest/altium_format/) | Use CFB and Altium's observed stream and record organization for native documents; specify project-owned extensions and text export. |
| Identity and updates | Component UIDs link schematic and PCB, including parent-sheet context for repeated channels; compare and ECO update the PCB. [Synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) | Stable IDs, schematic-led ECOs, and parent context in the model. |
| Saving and recovery | Per-document temporary replacement, prior-version history, and separate Save All behavior. [Recovery](https://www.altium.com/documentation/knowledge-base/altium-designer/file-type-not-recognised-when-opening-a-pcb-document) · [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents) | Per-document save and history; detect cross-document mismatch after interrupted Save All. |
| Libraries | Symbols and footprints are separate library documents; symbols link to physical models. [File-based libraries](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries) | Separate symbol and footprint library documents and links. |
| Rules | Eligible new projects default to Constraint Manager; schematic-side constraints move to PCB through ECO. [Default](https://www.altium.com/documentation/knowledge-base/altium-designer/switch-from-constraint-manager-to-design-rules) · [Transfer](https://www.altium.com/documentation/altium-designer/sch-pcb) | Altium-like constraint workflow for the first supported rule subset. |
| Outputs | ASCII OutJob files hold reusable fabrication and validation output settings. [Output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) | Separate text output-job document. |
| Closing | Closing with modified documents presents a save decision. [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents) | Visible close prompts for affected documents; agent interruption policy remains open. |

Altium documentation cannot determine this application's MCP concurrency behavior or fields needed solely for agent control. The selected power and I/O board's exact parts and the 500,000-object save threshold also require project-specific evidence rather than an Altium format choice.

## Alternatives Considered

### Build isolated features before a complete board

Independent schematic, PCB, and export features could be built and demonstrated sooner. Rejected by author for the first slice: they would not prove that identities, synchronization, rules, and outputs work together across one board. The complete reference journey gives a stronger acceptance test.

### Give desktop, CLI, and MCP separate mutation paths

Each interface could use commands tailored to its own interaction style. Rejected by author: separate mutation rules would allow different validation, undo, and project states for the same edit. Interface-specific presentation remains possible around the shared command engine.

### Encode future features in one fixed project schema

A single stable schema could simplify early tooling. Rejected by author: later Altium workflows will introduce object types and relationships that cannot be fully predicted now. Versioned records and explicit migrations make those changes reviewable, though they do not eliminate migration work.

### Start with two-way schematic and PCB logic editing

A shared logical model or two editable logical documents could support board-origin changes earlier. Deferred by author for the first slice: both approaches add reconciliation rules before the basic schematic-to-board journey works. The chosen schematic-led ECO path still needs stable IDs and preservation of board work, and later reverse updates will need explicit contracts.

### Put an independent service or shared files between clients

A separate project service could give all clients one owner, but would add an installed process and its lifecycle to each desktop platform. Independent file readers and writers would avoid that service, but would require reload or merge behavior while a GUI is open. Rejected by author for the first slice: visible and background application sessions provide the desired agent control with one project owner and a shared engine.

### Base the application on Artcraft's facade and document model

This could reuse infrastructure sooner. Rejected by author: those conventions could constrain an Altium-oriented interface and EDA-specific model. Individual libraries remain candidates when a concrete need and replacement boundary are identified.

### Use Artcraft UI or iced as the desktop stack

Artcraft's `craft-ui` adds docking, floating-window, canvas, and shell controls on egui/eframe; adopting them could save desktop work, but also brings Artcraft's focus and shortcut conventions and version coupling. Iced provides a different cross-platform state and widget model with a canvas and pane grid, but Altium-like popup and floating behavior would still need project work. The author selected upstream egui/eframe so the first desktop shell can follow Altium's interaction evidence without either layer's conventions. A later small Artcraft UI component can still be evaluated behind the project's UI boundary. [Craft UI](https://github.com/storytold/craft-libs/blob/main/docs/craft-framework.md) · [iced widgets](https://docs.rs/crate/iced/latest)

### Make every Save All a project-wide transaction

A journal, manifest pointer, or whole-project snapshot could guarantee that every document loads from one committed save set after a crash. Rejected by author for the first slice: the desired Altium-like local-file behavior saves documents individually and accepts a possible cross-document mismatch after an interrupted Save All. Local history and explicit comparison provide recovery options, but cannot guarantee that a compatible older set remains available.

### Design a new EDA interface around equivalent functions

A novel interface could simplify some tasks and give the project its own interaction style. Rejected by author as the primary direction: equivalent commands in an unfamiliar layout would miss the goal of making an Altium user comfortable in ordinary work. Deliberate improvements remain possible when they do not disrupt the familiar workflow, and deviations must be recorded in the workflow matrix.

---

## Detailed Implementation

This section is the implementation plan for the first complete power and I/O board. At drafting time, the repository contained only the draft and `concepts_brief.md`; every source, test, fixture, specification, and CI path below is to be created. The paths are the planned first-slice file inventory. A later slice adds files through a reviewed specification and ADR change rather than silently expanding this one.

### Build sequence and contracts

1. **Write the contracts and acceptance fixture.** Specify IDs, units, native documents, command results, session ownership, checks, outputs, and visible Altium workflow references before implementing their consumers. The implementation team creates the reference board with agent assistance; the author is not expected to design it. The first reference board is a two-layer 12 V input to regulated 5 V power and I/O board: two-pin input connector; fuse and input TVS; low-current regulator with input and output capacitors; power LED and resistor; test points; two-pin 5 V output; and a four-pin I/O header carrying 5 V, ground, input, and output. Choose documented components and check voltage, current, pinouts, recommended external parts, and footprints against their datasheets. The fixture specification fixes the chosen package, pin number, net, layer, board-outline, track-width, and clearance values. The schematic and PCB library fixtures make those choices explicit, with separate three-pin mapping cases in model tests even though the reference board itself does not need a transistor. This is a reproducible software coverage fixture, not a claim of electronic production suitability or a requirement to fabricate hardware.
2. **Implement the model and native files.** Store physical coordinates as signed 64-bit integers in Altium's 1/10000-mil unit; conversion to display units and fabrication precision is explicit. A project and every editable object receive persistent 128-bit IDs. The UTF-8 INI-style manifest names each document and its released format version. Each native binary design document is CFB, with separate schematic object/embedded-data streams and PCB object-kind `Header`/`Data` streams. Unknown fields in understood records are retained on read/write when possible; unsupported required record kinds or newer released versions fail with a named diagnostic instead of being silently discarded. The first release has one documented format version. An intra-release schema change does not create a public version; the release migration is finalized once before shipping.
3. **Implement one command engine.** The model holds authoritative schematic, library, PCB, rule, and output-job data. Connectivity, unrouted connections, validation results, and render batches are derived. Commands include `expected_revision` and explicit units; successful commands return new revision, changed IDs, and findings. Failure leaves state unchanged. A drag or route preview is transient, and its commit is one undo item. The initial ECO compares stable component and pin identities, reports additions/removals/changed bindings and possible damage to placement/routing, and checks the source schematic, library, constraint, and target PCB revisions before executing valid enabled rows.
4. **Add session ownership and clients.** The desktop process owns an open project; `copperfold mcp` is a stdio MCP child process that forwards commands to that owner over local same-user IPC. If no owner exists, it starts the same application engine in visible or background mode as requested. A project lock contains the owner identity and connection endpoint and is held by an OS lock; a stale file alone does not authorize takeover. Attached CLI/MCP clients use the same query and command types as the GUI. The first-slice concurrency rule is revision rejection on conflicting commits; human editing remains enabled. The finer presentation of agent activity and interruption remains the intentionally deferred interaction policy. Local stdio follows the official Rust MCP SDK's local-server transport. [MCP Rust SDK transports](https://github.com/modelcontextprotocol/rust-sdk/blob/main/README.md)
5. **Build the desktop shell and editors.** The upstream eframe/egui shell presents a Projects panel, document tabs, Properties panel, Messages panel, editor tools, status information, and an Altium-oriented 2D schematic/PCB canvas. Docked, popup, and floating panel modes, tab grouping, and editor command focus follow the dated Altium workflow reference; `egui_dock` may provide the internal split/tab model behind a project-owned panel adapter. The application owns shortcut assignment, selection semantics, drag preview, zoom/pan, and routing gestures. A small prototype tests native window behavior, IME/text entry, shortcuts, clipboard, display scaling, and canvas input on each OS before the rest of the shell is built. [Altium panels](https://www.altium.com/documentation/altium-designer/working-with-panels) · [eframe](https://github.com/emilk/egui/blob/main/crates/eframe/README.md)
6. **Verify and produce files.** First-slice ERC checks missing required pin connections, conflicting output/power pin types, duplicate designators, missing footprint bindings, and unmapped pins. DRC checks unrouted nets, copper clearance, minimum track width, drill-to-copper clearance, board-edge clearance, and tracks/vias outside the outline for the defined two-layer stack. Findings carry rule ID, object IDs, coordinates, severity, and an explanation. The output job generates top/bottom copper, top/bottom solder mask, top silkscreen, board outline Gerbers, plated/non-plated NC drill files as applicable, and a DRC report. Export records the checked project revision, settings, and output hashes in a manifest beside the files. Altium's documented first-board output path uses an OutJob with Gerber and NC Drill generation. [Altium output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) · [Altium DRC tutorial](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design)
7. **Exercise recovery, scale, and platform behavior.** Each dirty document saves to a temporary sibling, flushes it, archives the preceding version, and replaces the working file; Save All repeats this per document. Opening validates each document and reports schematic/PCB revision differences without silently repairing them. Tests interrupt each save boundary and confirm that either the last complete document or a retained prior version can be selected. A generated 50,000- and 500,000-object board measures full file serialization and durable replacement. The first performance gate is at most five seconds for the 500,000-object save on a locally documented x86-64, 8-core-or-better, 16 GiB RAM, NVMe SSD reference machine; the report records the actual CPU, OS, storage, file size, cache state, and whether durable flush completed. This is an aspirational gate: a miss is measured and addressed, not hidden by redefining objects.

### Files to create or update

| Path | Why it exists |
| --- | --- |
| `./README.md` | Explain the project target, first supported journey, build commands, and how to run desktop, CLI, and MCP modes. |
| `./Cargo.toml` | Declare the workspace and pin shared dependency families so crates use one egui, CFB, and MCP version. |
| `./Cargo.lock` | Lock the application build across developer machines and CI. |
| `./rust-toolchain.toml` | Pin the Rust toolchain used for formatting, compilation, tests, and Clippy. |
| `./.gitignore` | Exclude generated builds, local histories, output artifacts, and machine-specific UI state. |
| `./.github/workflows/ci.yml` | Run formatting, locked builds, tests, and Clippy with warnings denied on Windows, macOS, and Linux; report UI smoke checks separately when a display is required. |
| `./docs/specs/README.md` | Index the normative specifications and link each to acceptance tests and ADRs. |
| `./docs/specs/domain.md` | Specify authoritative objects, stable IDs, units, parent context, and derived views. |
| `./docs/specs/native-files.md` | Specify the text manifest, CFB stream trees, record bytes, versioning, unknown fields, save steps, history, and recovery. |
| `./docs/specs/commands.md` | Specify queries, mutations, revision checks, errors, result envelopes, and undo boundaries. |
| `./docs/specs/eco.md` | Specify compile, compare, preview, select, validate, apply, and stale-ECO behavior. |
| `./docs/specs/session.md` | Specify desktop ownership, visible/background launch, attachment, IPC, lock recovery, and close behavior. |
| `./docs/specs/mcp.md` | Map project queries and commands to MCP tools/resources, stdio lifecycle, discovery, progress, and errors. |
| `./docs/specs/ui.md` | Record Altium panel, document-tab, shortcut, canvas, selection, and recovery behavior for the first slice, with dated sources and provisional claims. |
| `./docs/specs/rules.md` | Define initial ERC/DRC rule IDs, scopes, geometry, severities, and expected findings. |
| `./docs/specs/outputs.md` | Define OutJob text syntax, Gerber/NC Drill profiles, report content, precision, and revision manifest. |
| `./docs/specs/reference-board.md` | Fix the exact power and I/O circuit, component packages, pin/pad mappings, board geometry, routing constraints, and passing/failing journeys. |
| `./docs/specs/workflow-matrix.md` | Track supported Altium workflows, capability and experience evidence, known differences, and target slices. |
| `./docs/benchmarks/reference-machine.md` | Record the actual save benchmark host, generated object counts, file sizes, timing procedure, and results. |
| `./docs/adr/0001-shared-engine.md` | Record the single project owner and command engine decision. |
| `./docs/adr/0002-native-files.md` | Record text manifest, CFB document structure, per-document saves, and released migrations. |
| `./docs/adr/0003-desktop-stack.md` | Record upstream egui/eframe and wgpu, including why the Artcraft UI layer was not selected for the first slice. |
| `./docs/adr/0004-schematic-pcb-eco.md` | Record schematic ownership of logical connectivity and reviewed ECO application. |
| `./docs/adr/0005-local-mcp.md` | Record stdio MCP bridging to the desktop-owned session and background launch. |
| `./crates/eda-model/Cargo.toml` | Define the dependency-light domain crate. |
| `./crates/eda-model/src/lib.rs` | Export the domain's public types and invariants. |
| `./crates/eda-model/src/ids.rs` | Define persistent IDs, revision IDs, and parent-context relationships. |
| `./crates/eda-model/src/units.rs` | Define exact fixed-point units and checked conversions. |
| `./crates/eda-model/src/project.rs` | Define project/document references, version metadata, and output-job state. |
| `./crates/eda-model/src/schematic.rs` | Define sheets, symbols, components, pins, wires, labels, and footprint bindings. |
| `./crates/eda-model/src/pcb.rs` | Define board stack, outline, pads, components, tracks, vias, and layers. |
| `./crates/eda-model/src/rules.rs` | Define first-slice constraints and structured findings. |
| `./crates/eda-format/Cargo.toml` | Declare CFB, text parsing, and file-system dependencies without UI dependencies. |
| `./crates/eda-format/src/lib.rs` | Expose native load/save and validation entry points. |
| `./crates/eda-format/src/manifest.rs` | Parse and write the project manifest and output-job text deterministically. |
| `./crates/eda-format/src/cfb.rs` | Read/write schematic, PCB, and library CFB streams and their native records. |
| `./crates/eda-format/src/history.rs` | Save via temporary replacement and maintain per-document prior versions. |
| `./crates/eda-format/src/migration.rs` | Gate released versions and apply tested release-to-release migrations. |
| `./crates/eda-engine/Cargo.toml` | Declare model, format, geometry, and exporter dependencies. |
| `./crates/eda-engine/src/lib.rs` | Expose one engine facade to session and UI clients. |
| `./crates/eda-engine/src/commands.rs` | Validate and commit typed mutations with revision checks. |
| `./crates/eda-engine/src/queries.rs` | Supply object discovery, project snapshots, and affected-object lookup. |
| `./crates/eda-engine/src/connectivity.rs` | Compile schematic connectivity and board unrouted connections from authoritative records. |
| `./crates/eda-engine/src/eco.rs` | Build, review, and atomically apply a schematic-to-PCB ECO in memory. |
| `./crates/eda-engine/src/checks.rs` | Run first-slice ERC/DRC and return structured findings. |
| `./crates/eda-engine/src/export.rs` | Generate Gerber, NC Drill, checks report, and output revision manifest. |
| `./crates/eda-engine/src/undo.rs` | Coalesce and reverse committed project transactions in the current session. |
| `./crates/eda-session/Cargo.toml` | Declare engine and local IPC dependencies. |
| `./crates/eda-session/src/lib.rs` | Expose the owning session interface and client adapter. |
| `./crates/eda-session/src/owner.rs` | Hold and recover project ownership without two writable copies. |
| `./crates/eda-session/src/ipc.rs` | Implement authenticated same-user local command/revision transport. |
| `./crates/eda-session/src/host.rs` | Run the engine in visible or background mode and publish committed revisions. |
| `./apps/copperfold/Cargo.toml` | Define the one application binary with desktop, CLI, and MCP dependencies. |
| `./apps/copperfold/src/main.rs` | Dispatch visible desktop, background host, CLI, and `mcp` modes. |
| `./apps/copperfold/src/cli.rs` | Adapt terminal commands to owning-session queries and mutations. |
| `./apps/copperfold/src/mcp.rs` | Expose stdio MCP tools/resources through the same session client. |
| `./apps/copperfold/src/desktop.rs` | Start eframe and connect its event loop to the owning session. |
| `./apps/copperfold/src/ui/mod.rs` | Keep UI modules private to the desktop binary. |
| `./apps/copperfold/src/ui/shell.rs` | Implement document tabs, menus, status, window close, and panel placement. |
| `./apps/copperfold/src/ui/panels.rs` | Implement Projects, Properties, Messages, and first-slice constraint panels. |
| `./apps/copperfold/src/ui/schematic.rs` | Implement schematic view, selection, wiring, placement, and edit previews. |
| `./apps/copperfold/src/ui/pcb.rs` | Implement PCB view, placement, manual routing, layer control, and previews. |
| `./apps/copperfold/src/ui/input.rs` | Translate shortcuts, pointer actions, IME, and clipboard events into preview or commit actions. |
| `./apps/copperfold/src/ui/paint.rs` | Build reusable schematic and PCB draw batches and hit-test indexes for egui/wgpu. |
| `./crates/eda-format/tests/native_roundtrip.rs` | Prove native fixture read/write, unknown-field handling, version rejection, and deterministic text export. |
| `./crates/eda-format/tests/save_recovery.rs` | Interrupt each document save boundary and verify history-based recovery. |
| `./crates/eda-engine/tests/reference_board.rs` | Complete the board from schematic through ECO, checks, save/reopen, and fabrication outputs. |
| `./crates/eda-engine/tests/eco_conflicts.rs` | Prove stale ECO rejection and preservation of unaffected placement/routing. |
| `./crates/eda-engine/tests/check_findings.rs` | Prove each initial ERC/DRC rule finds a seeded error at its affected objects. |
| `./crates/eda-session/tests/attachment.rs` | Prove visible attachment, background opening, single ownership, stale-command rejection, and revision broadcast. |
| `./apps/copperfold/tests/mcp_stdio.rs` | Start the actual MCP mode, discover tools, perform a read/edit/check/save journey, and confirm structured errors. |
| `./fixtures/power_io/README.md` | State the fixture's provenance, expected net/pin/pad map, and intended test mutations. |
| `./fixtures/power_io/power_io.edaproj` | Store the reference project's text manifest. |
| `./fixtures/power_io/power_io.edasch` | Store its native CFB schematic. |
| `./fixtures/power_io/power_io.edapcb` | Store its native CFB PCB. |
| `./fixtures/power_io/symbols.edaschlib` | Store the reference circuit's symbols and extra three-pin mapping test symbols. |
| `./fixtures/power_io/footprints.edapcblib` | Store the corresponding pads, drills, and outlines. |
| `./fixtures/power_io/fabrication.edaoutjob` | Store the first-slice Gerber, drill, and DRC output configuration. |

### Acceptance gates

* A person completes the reference board in the desktop, saves it, reopens it, inspects the ECO and checks, and produces the specified output set; a CLI and an MCP client run the same checks against the same revision and report the same findings.
* While the GUI is open, an MCP edit updates the visible object and is undoable. A simultaneous human edit makes a stale MCP command fail without changing the project. A closed project can be edited in background mode, and a second writer is refused or attached to the owner.
* Format fixtures reopen after every released migration; native file inspection reports malformed streams and unsupported required records by path and record type. Save fault tests demonstrate per-document recovery without claiming an atomic Save All.
* The output manifest names the checked revision and output hashes. A seeded unrouted connection, clearance violation, missing mapping, and wrong pin connection each produce a rule-specific, object-linked finding.
* Locked Windows, macOS, and Linux builds pass formatting, tests, and Clippy with warnings denied. Visible smoke checks record panel movement, shortcut focus, canvas drag/route preview, native dialogs, and high-DPI behavior on all three systems. The measured save report states whether the five-second, 500,000-object goal was met.

---

*Drafted with EGM*
