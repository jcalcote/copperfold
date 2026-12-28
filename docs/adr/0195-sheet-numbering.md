# 0195 · Distinguish logical and compiled sheet numbers

2026-12-27 · [M2](../specs/016-m02.md) · SCH-016

One schematic document can be used in several physical channels. The sheet number on a printed diagram may identify a specific occurrence. Reordering the diagram must leave the manufactured board's physical references intact.

Store project-wide numbering choices and display order with the project. Key logical values by sheet ID and compiled overrides by stable occurrence identity. Keep the individual document number in its existing page field, with explicit blank distinct from an inherited filename. Preserve unnumbered historical projects and leave electrical identities alone. Use one resolver for screen and publication, with the requested occurrence and pagination supplied by the caller.

Altium stores compiled numbering in an Annotation sidecar. Copperfold keeps these relationships inside its versioned project, so there is no separate sidecar to transfer or repair. Moving an individual source document to another project carries its document number. The receiving project supplies ordering, counts and occurrence overrides. A replacement with the same name cannot inherit the previous instance's override.
