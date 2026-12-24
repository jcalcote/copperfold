# Project instructions

This repository builds **Copperfold**, an **Altium Designer clone**. The repository and executable use the lowercase name `copperfold`. The target is Altium's functions and familiar user experience for each supported workflow, expanding slice by slice. A future Altium user should be able to perform ordinary supported work without caring which application they opened.

**Permanent design principle.** Follow Altium’s engineering domain model and user workflows wherever practical. Substitute independent infrastructure for proprietary services while preserving the relationships, terminology and interactions that Altium users expect. [ADR 0067](docs/adr/0067-independent-component-infrastructure.md)

**[Permanent 1.0 release criterion](docs/adr/0068-permanent-release-criterion.md).** An experienced Altium Designer user must be able to complete and revise a conventional professional single-board design through manufacturing release in Copperfold without missing fundamental capabilities, extensive retraining or reliance on another EDA application.

## Decision rule

- Before deciding a product function, workflow, menu, shortcut, interaction, feedback, or recovery behavior, inspect current Altium documentation or authorized observed behavior. Use Altium as the default reference. Record the source and date in the relevant specification or workflow matrix.
- If Altium does not answer a question, make a concrete, reviewable engineering proposal. Ask the author only when that choice materially changes the product goal or when a deliberate departure from Altium needs a decision. Record departures and their effect on an Altium user's task.
- The first slice is bounded, but its supported behavior should feel like Altium. Deferred features stay visible in the workflow matrix; they are not permanently excluded.
- The implementation team creates test fixtures, including the power and I/O board. Do not ask the author to design or certify a PCB test board.

## Feature completeness and conformance

Apply all four checks to every major subsystem, including substantial revisions. Keep a dated, linked record in the repository. For existing implementations, audit retrospectively before extending them. [ADR 0075](docs/adr/0075-feature-conformance.md)

1. **Inventory before implementation.** Read the relevant public Altium chapter and its child pages, tutorials, shortcut tables, preferences, dialogs and object properties. Before writing code, map each documented capability to a stable workflow or subtask ID. Assign one explicit disposition to each capability. Implement now, defer to a named milestone, substitute an independent equivalent with the user-visible difference recorded, or investigate a specific unanswered question. Record sources, dates and exclusions. Keep deferred work visible in the parity inventory and workflow matrix.
2. **Check depth separately from presence.** For every supported object, examine creation and all normal placement paths, single/multiple/filtered/overlapping selection, interactive and numerical editing, movement, snapping and attachments, rotation and reflection, resizing, duplication and repeated placement, dependencies after source changes, cancellation, invalid input, undo/redo, save/reopen, compatibility and output. Record evidence, gaps and unverified paths separately. Explain inapplicable operations. A working command or passing unit test alone cannot establish workflow completeness.
3. **Obtain independent reviews.** A design author cannot be the sole reviewer of their specification. An implementer cannot approve their own work. For 0.10.0 use the two reviews below. Outside that trial retain the independent post-implementation comparison of public documentation against code and behavior under ADR 0075 unless a subsequent decision changes the process. Record outstanding reviews explicitly.
4. **Run tutorial-based acceptance.** Reproduce the relevant published tutorials on disposable Copperfold fixtures. List the expected operations before testing. Follow the documented order, menus, keys, pointer targets, feedback, completion and recovery. Check saved state and outputs. Record each result, including blockers, workarounds, substitutions and untested steps. Continue independent steps where possible. When no tutorial exists, derive and label a representative scenario from public references. Link the results to both workflow-matrix acceptance checks and the release review.

## 0.10.0 milestone trial

For authorized feature milestones use [$copperfold-milestone](.agents/skills/copperfold-milestone/SKILL.md). Read it directly if discovery has not refreshed. [ADR 0081](docs/adr/0081-milestone-reviews.md)

- The primary agent writes the specification and resolves questions using public Altium documentation. Spawn a fresh design reviewer to compare that documentation with the draft before any implementation. Record findings, recheck corrections and pin the accepted contract.
- Spawn a fresh implementer, then a separate fresh implementation reviewer to test the result against that contract. Use independent contexts for all three roles. Assigned agents perform only their role. The architect resolves findings, has corrections independently retested and owns final acceptance.
- Run one feature at a time. While an agent works, the architect can research and draft the next authorized specification. Keep later implementations waiting until the current feature is accepted and committed. Follow the requested stopping point.

## Milestone execution

- Maintain the [permanent parity inventory](docs/parity/README.md) for affected workflows. Link stable task IDs to the specifications and workflow-matrix evidence. Update scope, gaps and verification status as work progresses. Follow the [audit schedule](docs/parity/README.md#reports-and-recurring-reviews) before releases and revisit the full inventory every three to four releases.

- When the author authorizes a run of milestones, choose the next end-to-end workflow from the accepted specs and open workflow-matrix gaps. Prioritize gaps that interrupt ordinary work on Power IO.
- Implement, exercise the desktop workflow on a fixture copy, run the quality gates, record evidence and commit locally. Give a brief progress update and proceed directly to the next in-scope milestone. The author can inspect any checkpoint on demand.
- Run Linux desktop acceptance under both X11 and native Wayland. For changed interaction paths, replay the relevant gestures on each backend and record separate results. Follow [Linux desktop acceptance](docs/verification/linux-desktop.md).
- For each supported desktop workflow, record two acceptance checks in the workflow matrix. First, exercise the task on a fixture copy and verify its design result (connectivity, geometry, saved state or output). Second, exercise the Altium-documented interaction: normal menu and context-menu entry, default keys, mouse target, feedback, completion and recovery. Record the public source and date, tested platform, observed result and any remaining differences for each check. Report an untested alternate entry as unverified.
- For every PCB phase, check the KiCad representation of each new feature and update the importer where practical. Exercise a disposable import, verify native save/reopen and record any unsupported semantics or losses in the workflow matrix. If KiCad has no equivalent, record that finding. Never silently widen a rule or replace unsupported copper with different geometry.
- End the run at its requested finish line or when the author asks to pause. Escalate a material product decision, an action requiring separate authorization, or a blocker that prevents further in-scope progress.

## Architecture and quality

- Follow the accepted [design](docs/designs/altium-eda-application.md) and [specification index](docs/specs/README.md). Desktop, CLI, and built-in MCP use one Rust project engine and one desktop-owned project session, visible or background. Use upstream egui/eframe, keep the core independent of Artcraft, and target Windows, macOS, and Linux.
- Native files are project-owned: a text manifest and binary schematic/PCB documents using CFB and Altium-like organization. Altium import/export is later work. Preserve the accepted per-document save/history approach and the 500,000-object save measurement target unless a new decision supersedes them.
- Write and maintain in-repo specifications and dated ADRs as behavior changes. Keep tests meaningful; Rust code must pass formatting, builds, tests, and Clippy with warnings denied on the pinned toolchain.
- Do not consult `../eda` as source material for this project. Its earlier direction is not the target.

## Local commits

- Aim for one commit on `main` per verified end-to-end workflow or substantial fix. Include the implementation, relevant tests, and matching specification or workflow-matrix updates. A related backlog note can travel with that commit.
- For work spanning several days, use a local feature branch for checkpoint commits and squash those checkpoints when the verified feature lands on `main`.
- Make routine local commits autonomously. Publishing to GitHub requires separate authorization.

## Private regression material

Keep proprietary designs, their screenshots, artwork, identifiers, example values and derived fixtures outside the repository, public site and distributions. Use separately authorized, disposable copies outside the checkout for private testing only. Record anonymized outcomes. Reproduce issues independently with synthetic or appropriately licensed fixtures before adding regression tests.
