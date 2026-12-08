# Contributing to Copperfold

Copperfold is an **Altium Designer clone**. The goal is for an experienced Altium user to sit down at Copperfold and carry out a supported task using familiar commands, gestures, feedback, and recovery steps. A feature includes how a designer finds it, how it behaves during an edit, and how the designer cancels or undoes it. We build that experience one workflow at a time.

## Choosing behavior

1. **Start with the Altium task.** Describe what the designer is trying to do and check the relevant Copperfold specification and workflow-matrix entry. Look up the behavior in public Altium Designer documentation. Record the source URL and date alongside the relevant spec or matrix row. [Specifications](docs/specs/README.md) · [Workflow matrix](docs/specs/workflow-matrix.md)
2. **Follow the reference wherever it answers the question.** Preserve distinctions an Altium user relies on. For example, dragging an existing PCB track in **Push Obstacles** can stop at a fixed pad. **HugNPush** is a separate mode in which the track can bend around the pad. Both behaviors have a reproducible fixture gesture. [HugNPush verification](docs/specs/workflow-matrix.md#w08-02)
3. **Make uncertainty visible.** When the public documentation leaves a detail open, propose the smallest behavior consistent with the surrounding workflow and mark the inference provisional. When a deliberate departure is necessary, explain why, describe what the designer would do differently, and get maintainer agreement before building around it. Ordinary implementation choices can proceed within the accepted design. [Design](docs/designs/altium-eda-application.md)
4. **Keep unfinished behavior discoverable.** If the supported slice ends partway through a workflow, record the gap and a way to exercise it. Distinguish what Altium documents from what someone has verified in Copperfold. [Workflow matrix](docs/specs/workflow-matrix.md)

Use public documentation, independently licensed sources, and project-owned fixtures for reference work. Record provenance for contributed library or test data. The project has no approved procedure for using a licensed Altium installation, its generated outputs, or automated probes for competitor research. [Reference-use boundary](docs/specs/reference-provenance.md) · [Fixture provenance](fixtures/libraries/README.md)

## Submitting a change

- Describe the user task, the reference behavior, how you exercised it, and any remaining gap. For an interaction change, try the gesture on a disposable project copy and check the applicable preview, commit, cancel, and undo paths. Record two results for desktop changes. Check the electrical, geometric or saved-file result, then check how the user reached it against the documented Altium menu, keys, mouse target and feedback. Identify alternatives verified only by reading code. Screenshots help with visual changes. [Power IO walkthrough](docs/verification/catalog-power-io/README.md)
- Keep desktop, CLI, and MCP edits on the shared Rust engine and project session. Update the affected specification and verification evidence, and record lasting architectural decisions in a dated ADR. Include a regression test when existing coverage would miss the failure. [Architecture decisions](docs/adr/README.md)
- Run the pinned workspace checks before submitting. Aim for one commit on `main` per verified workflow or substantial fix. Local feature-branch checkpoints can be squashed when the change lands. [Development commands](README.md#development) · [Project instructions](AGENTS.md)
