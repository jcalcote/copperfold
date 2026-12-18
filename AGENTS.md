# Project instructions

This repository builds **Copperfold**, an **Altium Designer clone**. The repository and executable use the lowercase name `copperfold`. The target is Altium's functions and familiar user experience for each supported workflow, expanding slice by slice. A future Altium user should be able to perform ordinary supported work without caring which application they opened.

**Permanent design principle.** Follow Altium’s engineering domain model and user workflows wherever practical. Substitute independent infrastructure for proprietary services while preserving the relationships, terminology and interactions that Altium users expect. [ADR 0067](docs/adr/0067-independent-component-infrastructure.md)

**[Permanent 1.0 release criterion](docs/adr/0068-permanent-release-criterion.md).** An experienced Altium Designer user must be able to complete and revise a conventional professional single-board design through manufacturing release in Copperfold without missing fundamental capabilities, extensive retraining or reliance on another EDA application.

## Decision rule

- Before deciding a product function, workflow, menu, shortcut, interaction, feedback, or recovery behavior, inspect current Altium documentation or authorized observed behavior. Use Altium as the default reference. Record the source and date in the relevant specification or workflow matrix.
- If Altium does not answer a question, make a concrete, reviewable engineering proposal. Ask the author only when that choice materially changes the product goal or when a deliberate departure from Altium needs a decision. Record departures and their effect on an Altium user's task.
- The first slice is bounded, but its supported behavior should feel like Altium. Deferred features stay visible in the workflow matrix; they are not permanently excluded.
- The implementation team creates test fixtures, including the power and I/O board. Do not ask the author to design or certify a PCB test board.

## Milestone execution

- Maintain the [permanent parity inventory](docs/parity/README.md) for affected workflows. Link stable task IDs to the specifications and workflow-matrix evidence. Update scope, gaps and verification status as work progresses. Follow the [audit schedule](docs/parity/README.md#reports-and-recurring-reviews) before releases and revisit the full inventory every three to four releases.

- When the author authorizes a run of milestones, choose the next end-to-end workflow from the accepted specs and open workflow-matrix gaps. Prioritize gaps that interrupt ordinary work on Power IO.
- Implement, exercise the desktop workflow on a fixture copy, run the quality gates, record evidence and commit locally. Give a brief progress update and proceed directly to the next in-scope milestone. The author can inspect any checkpoint on demand.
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
