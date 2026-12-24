# N1 · Independent filename discovery

Independent discovery, 2026-12-23. Public documentation only. No live comparison, screenshots, or implementation inspection.

1. **Project identity.** The text `.PrjPCB` project lists document paths and settings. The Projects panel displays its filename. A generated `.PrjPCBStructure` file is distinct from the authored project. [Project tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) · [Creating projects and documents](https://www.altium.com/documentation/altium-designer/creating-projects-documents)
2. **New document naming.** From the project’s context menu, Add New to Project → Schematic opens `Sheet1.SchDoc` under Source Documents. Right-click → Save As starts in the project folder. Entering `Multivibrator` supplies the extension automatically. Repeat for PCB using the same stem. The downstream Design → Update PCB Document command names `Multivibrator.PcbDoc`. [Schematic tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) · [PCB tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document)
3. **Opening and attaching.** File → Open Project selects a project. File → Open or Ctrl+O opens a standalone document under Free Documents. Project → Project Documents or Ctrl+Alt+O and the folder’s Open All commands open project members. Add Existing to Project offers a file-type filter including All Files. [Opening](https://www.altium.com/documentation/altium-designer/opening-projects-documents) · [Creating](https://www.altium.com/documentation/altium-designer/creating-projects-documents)
4. **Save and recovery.** File → Save or Ctrl+S saves the active document. File or document context menu → Save As activates the new file and replaces its project link while retaining the original on disk. Save the project to persist the changed link, otherwise reopening restores the old reference. Save Copy As leaves the project link unchanged. Save Project As activates the new project. [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents)
5. **Exchange and dependencies.** Altium uses relative links within the project tree and absolute paths outside it. Test reopening a transferred project tree after removing access to its source. Symbols and footprints use separate `.SchLib` and `.PcbLib` identities. Externally standardized assets such as STEP retain their own formats. [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents) · [File-based libraries](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries)
6. **Local decisions and unknowns.** `.cfproj` and other `cf` suffixes are Copperfold choices. The reviewed pages do not settle case handling, existing or conflicting suffixes, dotted stems, overwrite and cancellation behavior, legacy migration, missing dependencies, or mismatched contents. Explicitly specify these outcomes and test preservation of original files and project links after failure. No Altium compatibility follows from filename similarity.

## Independent design comparison

Accepted be785aab. Items 1–2 map to §§1, 3–4 and REF-01–03. Item 3 maps to §§2–4 and REF-07. Item 4 maps to §§2–4 and item 5 to §§1–4. Item 6 drives §2 and §4 negative controls. Exact names, alias and migration policy, packaging, service and backend tests are local decisions. N1-AC1 requires a missing member with a valid same-stem alias on disk. The sibling must remain untouched and the missing link must stay explicit.

## Design and scenario

Independent design review accepted be785aab against 1360c1af. Items 1–2 map to N1 §§1–2, 3–4 to §§2–3 and 5–6 to §§1–4. The user selected Copperfold-specific extensions. No changes to the underlying file formats, project layout or installed file associations.

## Linux exercises · 2026-12-23

Private KWin, X11 and native Wayland at 1920×1080. The earlier b844eb12 executable displayed nold.edaproj at creation and in Projects. With the new debug build on both backends, launch without arguments, choose New Project and type ncf. Check the preview and create an empty local project. Projects shows ncf.cfproj. Choose Project → Add New to Project → Schematic, Ctrl+S, type multi and click Save. Repeat for PCB with the same stem. The dialog provides each extension separately. Verified multi.cfsch and multi.cfpcb in the tabs, tree and directory alongside symbols.cfschlib and footprints.cfpcblib. Close, relaunch with ncf.cfproj and double-click the board in Projects. Both editors showed the intended documents. Captures norig, nstart and ncheck.

The Altium tutorial uses the project context menu and Save As. This replay used the main menu and first Ctrl+S. Copperfold saves dependent new documents together. File pickers, context-menu alternatives, standalone file drops, recent entries and each individual editor were not separately replayed on both backends. No Windows or macOS interaction result.

## Project integrity

Imported the four-layer Dual KiCad fixture into a fresh directory, moved the source away, opened the project, saved and reopened it. Dual.cfproj resolves Dual.cfsch, Channel.cfsch, PCB1.cfpcb, both libraries and fabrication.cfoutjob. Project data compared equal across save. ERC, DRC and ECO were empty. Gerbonara read all 12 Gerber and drill files, each byte-identical to its pre-change counterpart. Per-import document UUIDs in reports differ. No private project data used.

The debug executable opened Power IO from the checksum-verified Linux 0.10.0 download and preserved its eda filenames across save. Exercised all six example directories from the shared packaging generator. Removing a track on a disposable new Power IO blocked delivery for VIN12. Restoring the board allowed delivery. Copied the released sources alone and repeated delivery, reproducing all 17 files byte for byte.

Legacy compatibility on both backends. Repeated the [U1](011-undo.md) F1 drag/Save/Undo/Save/Redo/Save/Undo/Save sequence on tracked Power IO copies. Each restored sheet matched the expected Git blob, f005c2c0 or d1ff4dfd, the index did not change, and history retained four archives. Captures nlegacy.

## Independent implementation review

Changes requested at cff53484. The reviewer reproduced three discrepancies against be785aab.

- §§1–2. Import a renamed Dual fixture with stem Rev.A.EDAPROJ or Rev.A.cfpcb. A source basename was mistaken for an explicit native suffix, generating an older filename or refusing import. Keep the complete source stem and append .cfproj.
- §2. Add schematic Sheet1 to a project containing Sheet1.edasch. The second filename was distinct on disk but the logical name duplicated an existing sheet and introduced an ERC finding. Prevent new collisions while retaining exact existing references.
- §§2–3. First Save Browse appended the primary suffix to an explicit X.EdASch and filtered only the primary extension. Preserve the typed suffix and offer both spellings.

The reviewer also exercised mixed-case paths, Git identity, missing references, ambiguous simulation lookup, ordinary Dual import with the source retired and the six example designs. Both backend captures showed consistent creation and reopen results. Long library names truncate in the narrow tree.

At 2d78717b the independent reviewer approved all three corrections. All 13 membership tests passed. Duplicate rejection left tracked documents unchanged and same-stem different types remained valid. All four KiCad source stems survived, with matching project data and empty ECO after retiring the source. Both extensions appear in the Browse filter by inspection and the seed regression passed. On both desktops I repeated first Ctrl+S with x.edasch typed explicitly in nfix.cfproj. The dialog displayed one extension, the tab and tree read x.edasch and both library names retained their cf prefixes. Captures nfix. The native Browse picker itself remains unexercised.

The initial manufacturing qualification script incorrectly expected the tutorial's legacy manifest to be renamed. Corrected that test to check the preserved name. Independent retest reproduced the 20-file delivery and matching ZIPs from the legacy input. On the corrected candidate, ordinary Dual import again matched all 12 CAM files. The shared example checks also covered AC sweeps with local ngspice, clean ERC and 42 planned changes on Channel Demo, four expected open connections on each bus example and RC export.

The full run found two tests expecting old names on newly generated files. The independent reviewer confirmed b7091c7d changes only these expectations from 2d78717b. The external child now expects Transient.cfsch alongside existing IO.edasch. Mask import reads Board.edaproj and checks the resulting Board.cfproj and unchanged source. Both tests passed individually. No executable change.

The manufacturing qualification suite passed including IPC-2581 validation. Windows GNU cross-check, Python tests (16 after a transient Xvfb startup failure on the first attempt), preview controls, solver check and parity validation passed. The additional CAM, rule and simulation checks ran during review. Rule exercise covered 87 linked cases and 68 engine identifiers. A new installable archive and native Windows and macOS runs remain for release qualification.

Final b7091c7d gates passed. Formatting, locked workspace build, all-target Clippy with warnings denied, 1680 tests passed and 33 ignored, MCP, X11 and native Wayland smoke. Local logs in target/retro/n1final.
