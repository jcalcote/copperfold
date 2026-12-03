# 0011. Keep assembly variations in the project and bind the release by identity

Accepted 2026-12-03.

One routed board can be purchased and loaded several ways. The base schematic owns connectivity and the base PCB owns copper. A variant in the project manifest records exceptions to the base population by schematic component UUID. Reannotation keeps those exceptions attached. A new component initially inherits the base. Removing a source makes its variation dormant, so a restored source with the same identity can recover its settings. A new source reusing the former designator receives its own identity.

The desktop chooses an inspection variant for the current view. The Output Job separately records the UUID to use for a release. Renaming an assembly preserves both references. A missing job target after partial save or recovery stays visible and blocks generation until repaired. The release manifest identifies the chosen variant and its source manifest revision. A physical assembly output for a named variant checks source-to-board correspondence before writing files.

Older projects without variation sections use the base population. An assembly change uses the existing revision checks, undo history and per-document save. A fitted-state change does not require an electrical ECO. [Variant management](https://www.altium.com/documentation/altium-designer/variant-management-dialog) · [Variant output selection](https://www.altium.com/documentation/altium-designer/variants-in-design)
