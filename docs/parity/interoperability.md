# Design interoperability

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**IO · Baseline review 2026-12-18. Scope limited to the tasks below.** Migration review completed 2026-12-26. See the [qualification report](../verification/013-m12.md).

[M10 independent import repeat](../verification/0.10.0-m10.md) · IO-001 · 2026-12-20. The original full CM5 IO archive was blocked by STEP topology. [M8](../verification/013-m08.md) addressed surface rendering and [M12](../verification/013-m12.md) verified full project import and offline reopen.

[M1 audit](../verification/013-migration-audit.md) · [Acceptance](../specs/workflow-matrix.md#m1-migration-baseline) · 2026-12-24. IO-001–006 retain their status. DC-412–415 track preflight, conversion controls and two-net clearance. The later CM5 run supersedes the earlier import blocker. M8 still needs the full assembly comparison.

[M2 wizard](../verification/013-m02.md) · [Acceptance](../specs/workflow-matrix.md#m2-migration-wizard) · 2026-12-24. IO-001/002. Single linked KiCad project, staged review and offline reopen.

[M3 standalone files](../verification/013-m03.md) · [Acceptance](../specs/workflow-matrix.md#m3-standalone-migration) · 2026-12-24. IO-001/002. Independent modern documents with explicit missing counterpart restrictions.

[M4 library migration](../verification/013-m04.md) · [Acceptance](../specs/workflow-matrix.md#m4-library-migration) · 2026-12-24. IO-005. Project-owned independent symbol and footprint import.

[M5 layer mapping](../verification/013-m05.md) · [Acceptance](../specs/workflow-matrix.md#m5-layer-mapping) · 2026-12-24. IO-001/002. Safe inner artwork exchange with fixed physical stack. DC-417 covers independent mechanical layers.

[M6 schematic migration](../verification/013-m06.md) · [Acceptance](../specs/workflow-matrix.md#m6-schematic-migration) · 2026-12-24. IO-001/002. Source colors, role and power options, local and global supplies, connected rotation. DC-418 tracks overlapping aliases.

## Starting points

[External board regression inventory](../verification/external-boards.md)

- Copperfold specifications — [reference provenance](../specs/reference-provenance.md) · [kicad project import](../specs/kicad-project-import.md) · [library import](../specs/library-import.md) · [native files](../specs/native-files.md)
- [Workflow matrix](../specs/workflow-matrix.md) — Routed KiCad wizard
- Record permission and provenance before using any third-party design or reference artifact.

[CM5 IO Board component and project checks](../verification/cm5-import.md) · [IO-001 subtask plan](../plans/0.10.0.md#cm5-io-board-side-project--io-001)

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

[M7 board migration](../verification/013-m07.md) · [Acceptance](../specs/workflow-matrix.md#m7-board-migration) · 2026-12-24. IO-001/002. Exact testpoint designators and font, physical captions, named clearances and differential constraints. Review scope and precision notices before routing.

[M8 mechanical migration](../verification/013-m08.md) · [Acceptance](../specs/workflow-matrix.md#m8-mechanical-migration) · 2026-12-24. IO-004 and IO-001. Verified preview-only surface placements and retained route joins. DC-419 tracks multiple distinct assets per footprint.

[M8A multiple mechanical dependencies](../verification/013-m08a.md) · [Acceptance](../specs/workflow-matrix.md#m8a-multiple-mechanical-dependencies) · 2026-12-24. IO-001/002/004/005. Occurrence-specific STEP transforms, opacity, source scope, preview and partial export.

[M8b mechanical drawings](../verification/013-m08b.md) · [Acceptance](../specs/workflow-matrix.md#m8b-mechanical-drawings) · 2026-12-24. IO-001/002/005. Named and paired drawing layers, independent artwork and isolated print. See DC-417.

[M8c shared label anchors](../verification/013-m08c.md) · [Acceptance](../specs/workflow-matrix.md#m8c-shared-label-anchors) · 2026-12-24. IO-001. Automatic and manual label justification with connected editing and independent PDF bounds.

[M8d import loss audit](../verification/013-m08d.md) · [Acceptance](../specs/workflow-matrix.md#m8d-import-loss-audit) · 2026-12-24. IO-001/002/004/005. Release-blocking migration findings and controls, no new parity credit.

[M8e imported rule precision](../verification/013-m08e.md) · [Acceptance](../specs/workflow-matrix.md#m8e-imported-rule-precision) · 2026-12-24. IO-001/002. Exact scalar checks, scoped rules and reviewed manufacturing bounds.

[M8f oriented and eccentric lands](../verification/013-m08f.md) · [Acceptance](../specs/workflow-matrix.md#m8f-oriented-and-eccentric-lands) · 2026-12-24. IO-001/002/005. Editable pad frames, slots and contact-preserving fabrication checks.

[M8g nested and renamed designs](../verification/013-m08g.md) · [Acceptance](../specs/workflow-matrix.md#m8g-nested-and-renamed-designs) · 2026-12-24. IO-001/002. Hierarchy, occurrence selection and matching prior projects.

[M8h exact scalar names](../verification/013-m08h.md) · [Acceptance](../specs/workflow-matrix.md#m8h-exact-scalar-names) · 2026-12-24. IO-001/002. Migrated spelling and scope checked against KiCad XML, ECO and offline project data. Grouped signal declarations continue in M8I.

[M8i grouped buses and classes](../verification/013-m08i.md) · [Acceptance](../specs/workflow-matrix.md#m8i-grouped-buses-and-classes) · 2026-12-24. IO-001/002 and SCH-004. Grouped signals and section classes, alias validation and offline ECO. Source conflicts require explicit repair.

[M8j symbol display modes](../verification/013-m08j.md) · [Acceptance](../specs/workflow-matrix.md#m8j-symbol-display-modes) · 2026-12-24. IO-001/002/005. Imported drawings switch without changing physical contacts. Tested paired placement, reuse after source retirement and schematic PDF paths. Field placement remains open in M8J3.

[M8j2 component participation](../verification/013-m08j2.md) · [Acceptance](../specs/workflow-matrix.md#m8j2-component-participation) · 2026-12-24. IO-001/002. Verified independent board projection, BOM, fitting, simulation and variant refit. Original paired Minima still requires artwork and board handling.

[M8j3 component lettering](../verification/013-m08j3.md) · [Acceptance](../specs/workflow-matrix.md#m8j3-component-lettering) · 2026-12-25. IO-001/002/005. Verified stock fields, pin labels and persisted edits with independent plot controls. Alternate functions remain M8J4.

[M8j4 pin functions](../verification/013-m08j4.md) · [Acceptance](../specs/workflow-matrix.md#m8j4-pin-functions) · 2026-12-25. IO-001/002/005. Retain placed electrical and graphic assignments separately from displayed pin names. Paired XML, ERC, printed output, reviewed definition changes and native desktop edits exercised.

[M8k sheet drawings](../verification/013-m08k.md) · [Acceptance](../specs/workflow-matrix.md#m8k-sheet-drawings) · 2026-12-25. IO-001/002/005. Editable paths, curves, hatch and fill retention. Original Minima sheet agrees on all 221 pin groups and the isolated logo mask. Text, images and paired board checks remain.

[M8k2 schematic directives](../verification/013-m08k2.md) · [Acceptance](../specs/workflow-matrix.md#m8k2-schematic-directives) · 2026-12-25. IO-001/002/005. Retain graphical assignments and area exclusions, review board class changes and verify resolved clearances. Guard unresolved expressions.

[M8K3 power port artwork](../verification/013-m08k3.md) · [Acceptance](../specs/workflow-matrix.md#m8k3-power-port-artwork) · 2026-12-25. IO-001/002/005. Custom artwork, contact and drive, renamed flags, field visibility and offline output. Font metrics and compact Properties differ.

[M8K4 sheet text and tables](../verification/013-m08k4.md) · [Acceptance](../specs/workflow-matrix.md#m8k4-sheet-text-and-tables) · 2026-12-25. IO-001/002/005. Source styles, wrapping, tables and expression edits. Logical print uses the first occurrence. [DC-447](../verification/016-m03.md) physical output preserves path-specific variables.

[M8K5 schematic images](../verification/013-m08k5.md) · [Acceptance](../specs/workflow-matrix.md#m8k5-schematic-images) · 2026-12-25. IO-001/002/005. Embedded raster placement and replacement, overlap, offline PDF and 26 import controls. Explicit replacement and size limits.

[M8L via and pad protection](../verification/013-m08l.md) · [Acceptance](../specs/workflow-matrix.md#m8l-via-and-pad-protection) · 2026-12-25. IO-001/002/005. Board and object settings, independent mask and drill comparisons and process schedule. Pending stock blockers DC-435 and DC-449.

[M8M board strings](../verification/013-m08m.md) · [Acceptance](../specs/workflow-matrix.md#m8m-board-strings) · 2026-12-25. IO-001/002/005. Owner captions and board expressions, offline edits and both overlay films. Stroke font substitution. DC-427 stays open for copper in M8M2.

[M8M2 copper lettering](../verification/013-m08m2.md) · [Acceptance](../specs/workflow-matrix.md#m8m2-copper-lettering) · 2026-12-25. IO-001/002. Physical lettering and review of substituted source strokes. Exterior note handoff. 3D display scaling DC-165, edge matrix DC-285.

[M8N footprint identity](../verification/013-m08n.md) · [Acceptance](../specs/workflow-matrix.md#m8n-footprint-identity) · 2026-12-25. IO-001/002/005. Compare embedded geometry, pin mapping and schematic hints offline. Full PIC acceptance remains open.

[M8N2 internal connections](../verification/013-m08n2.md) · [Acceptance](../specs/workflow-matrix.md#m8n2-internal-connections) · 2026-12-25. IO-001/002/005. Internal pin and pad declarations, discrete jumpers, transfer, visibility and open checks. PIC qualification still pending.

[M8N3 custom lands](../verification/013-m08n3.md) · [Acceptance](../specs/workflow-matrix.md#m8n3-custom-lands) · 2026-12-25. IO-001/002/005. JP1 contours, independently editable window and assigned-net exposure passed. H101 identified as DC-454 for M8N4.

[M8N4 mechanical hardware](../verification/013-m08n4.md) · [Acceptance](../specs/workflow-matrix.md#m8n4-mechanical-hardware) · 2026-12-25. IO-001/002/005. Linked pinless hardware, plated stacks, stencil windows and independent mounting contacts. One footprint dimension remains for M8O.

[M8N5 placed component angles](../verification/013-m08n5.md) · [Acceptance](../specs/workflow-matrix.md#m8n5-placed-component-angles) · 2026-12-25. IO-001/002/005. Signed placement, rotation, flip, group pivot and off-center pickup verified. DC-458–460 retained.

[M8O board annotations and geometry](../verification/013-m08o.md) · [Acceptance](../specs/workflow-matrix.md#m8o-board-annotations-and-geometry) · 2026-12-25. IO-001/002/004/005. Dimensions, registration marks, drawings and profiles verified on controls. DC-430/456 still block complete stock qualification.

[M8P supplied 3D models](../verification/013-m08p.md) · [Acceptance](../specs/workflow-matrix.md#m8p-supplied-3d-models) · 2026-12-25. IO-001/002/004/005. Offline WRL and STEP control geometry and assembly export. Open stock stops, latency and plot precision tracked separately.

[M8Q fabrication and placement](../verification/013-m08q.md) · [Acceptance](../specs/workflow-matrix.md#m8q-fabrication-and-placement) · 2026-12-25. IO-001/002/004/005. Preserved process facts, registration, placement flags, X2 classifications and fine overlay contacts. CM5 IO STEP verified separately from timed-out job transport.

[M8R zones and teardrops](../verification/013-m08r.md) · [Acceptance](../specs/workflow-matrix.md#m8r-zones-and-teardrops) · 2026-12-25. IO-001/002/004/005. 126 pad and island probes, five threshold controls, source priority ties, 165 attached tapers and owner edits. Full PIC and Minima follow in M9.

[M8S legacy migration](../verification/013-m08s.md) · [Acceptance](../specs/workflow-matrix.md#m8s-legacy-migration) · 2026-12-25. IO-001/002/004/005. Legacy .pro, .sch and .lib including offline re-use and matched ECC83 connectivity. Review actual pours and DC-466 before relying on artwork.

[M8T offline references](../verification/013-m08t.md) · [Acceptance](../specs/workflow-matrix.md#m8t-offline-references) · 2026-12-25. IO-001/002/004/005. Component Links and References, byte comparisons after source retirement and explicit model review. Authoring and IBIS execution remain DC-467/468.

[M8U tuning patterns](../verification/013-m08u.md) · [Acceptance](../specs/workflow-matrix.md#m8u-tuning-patterns) · 2026-12-25. IO-001/002/004/005. Reopen, revise and remove imported patterns with actual routed members. See LAY-006 for native editing. M9 retains the paired Minima and thermal checks.

[M9 migration evidence](../verification/013-m09.md) · [Acceptance](../specs/workflow-matrix.md#m9-migration-evidence) · 2026-12-26. IO-001/002. Compare source groups and physical sites before publication. Import history and live diagnostics remain distinct. Exact contact membership does not imply identical CAM or rule results.

[M10 batch migration](../verification/013-m10.md) · [Acceptance](../specs/workflow-matrix.md#m10-batch-migration) · 2026-12-26. IO-001/002. Batch wizard, CLI and scoped MCP rechecked, including stale dependency, offline recovery and output. Open results individually. See evidence for desktop and platform limits.

[M11 format feasibility](../verification/013-m11.md) · [Acceptance](../specs/workflow-matrix.md#m11-format-feasibility) · 2026-12-26. IO-003/006. Reviewed migration prerequisites, paired recovery and population evidence. Future options remain unverified.

[M12 migration qualification](../verification/013-m12.md) · [Acceptance](../specs/workflow-matrix.md#m12-migration-qualification) · 2026-12-26. IO-001/002. Conditional lands and drill spans, repeated model ownership, project defaults, solid legend and history contention. Compare regenerated copper with fresh source fills before manufacturing.

[0.16.0 M13](../verification/016-m13.md) · [Matrix](../specs/workflow-matrix.md#2026-12-28--0160-m13--imported-board-revision) · IO-001 remains partial. CM5 IO and multichannel mixer passed the revision exercise with release blocked by checks. Glasgow, One-Air-Max and HackRF One cannot yet complete import. DC-529–536 and [format comparison](../verification/kicad-format-history.md).

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| IO-001 Import a hierarchical KiCad project | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) 2026-12-22 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/kicad_project.rs) | [M13](../verification/016-m13.md) [Matrix](../specs/workflow-matrix.md#i5--private-two-layer-import-acceptance--2026-12-17) [V17](../verification/retro-v17-portability.md) [N1](../verification/011-names.md) [Repeated placements](../verification/external-boards.md#repeated-placement-retest) | [Final replay](../verification/013-m12.md) covered seven public designs on Linux, 28 offline reopen paths, repeated channels and [layer mapping](../verification/013-m02.md). [Surface-only STEP](../verification/013-m08.md) now renders with limits on clearance and solid export. Full artwork equivalence, arbitrary rules and other platforms remain unverified. |
| IO-002 Review unsupported objects and missing dependencies | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) 2026-12-18 | Yes | Partial | Alternative | [Spec](../specs/kicad-project-import.md) | [Matrix](../specs/workflow-matrix.md#i4--project-owned-component-data--2026-12-17) | [Wizard review](../verification/013-m02.md) and [batch recovery](../verification/013-m10.md) cover analysis, stale input, logs and retry. [Source comparison](../verification/013-m09.md) preserved differences and exclusions for review. Missing models cannot be reconstructed and equivalence of all source settings remains unverified. |
| IO-003 Migrate an Altium project under the reference policy | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing) 2026-12-18 | Undecided | Absent | — | [Spec](../specs/reference-provenance.md) | Unverified | Copperfold migration goal. AD documentation covers its own import tools. No native Altium reader found. [Independent evidence and boundary](../verification/013-format-feasibility.md). |
| IO-004 Exchange PCB geometry with a mechanical editor | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/mechanical.md) | [Matrix](../specs/workflow-matrix.md#mechanical-inspection-and-step--2026-12-14--linux) [T08](../verification/retro-t08-mechanical.md) | STEP assembly export. General DXF exchange remains open. |
| IO-005 Import an external component library | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing) [AD2](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/library_import.rs) | [Matrix](../specs/workflow-matrix.md#kicad-library-import-compatibility--2026-12-10) | [Library conversion](../verification/013-m04.md) supports independent symbols and footprints. [Batch review](../verification/013-m10.md) exercised placement and BOM. Check unsupported artwork and missing footprint assignments. Other library formats still have separate limits. |
| IO-006 Migrate an OrCAD design with variants | [AD](https://www.altium.com/documentation/altium-designer/new) 2026-12-20 | Undecided | Absent | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | No OrCAD variant reader found. [Destination checks only](../verification/013-format-feasibility.md). |
