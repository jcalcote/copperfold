# 0009. Separate schematic page data from user preferences

Accepted 2026-12-02.

**Context.** The sheet border and title block are part of what a reviewer sees when opening a drawing. Mouse bindings and the preferred format for a new sheet belong to the designer using the workstation. Altium exposes these through Document Options and application Preferences. [Sheet setup](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) · [Preferences](https://www.altium.com/documentation/altium-designer/preferences)

**Decision.** Keep the physical dimensions, zone map and title-block parameters in the native Sheet record. Apply changes through a single revision-checked engine command. Draw the frame and title block from sheet coordinates. Store user defaults in the platform configuration directory and copy the sheet defaults into each new desktop project at creation.

**Consequences.** Opening an existing project on a second workstation reproduces its page using the saved dimensions and style. A preference change cannot rewrite existing drawings. Default style fields may be omitted from older files, which preserves the frozen Power IO fixture. The initial template is built into Copperfold. User-authored template files and linked updates require a later design. [Native fields](../specs/native-files.md) · [Desktop evidence](../verification/sheet-options/README.md)
