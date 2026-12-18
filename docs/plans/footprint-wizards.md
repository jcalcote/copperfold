# Parametric footprint wizards · 0.4.0 through 0.6.0

M1, M2 and M3a implemented and locally verified on Linux, 2026-12-16. The 0.5.0 cutoff below records the M3b subset. The 0.6.0 [physical package foundation](../specs/parametric-packaging.md) covers radial electrolytics, axial parts, film capacitors, chips, terminal blocks, DIP, SOIC and QFN. See [P1 verification](../specs/workflow-matrix.md#physical-packages--2026-12-17). Check off a row only after recording evidence in the [workflow matrix](../specs/workflow-matrix.md). If a row misses the 0.4.0 cutoff, move it to the front of 0.5.0 with its remaining checks. Release notes describe verified behavior only.

## Starting point

Commit `54613d9` implements the [generic array editor](../specs/generic-library.md#footprint-wizard) and offline HTML simulator. All 61 stock patterns seed editable rectangular banks. A single pad is a 1 × 1 bank. At that baseline limits were 16 banks and 256 positions including holes. Existing presets and composed banks can approximate many packages. A guided package wizard also needs family-specific inputs, artwork and validation.

Keep [ADR 0034](../adr/0034-generic-pad-arrays.md) as the baseline. Generate ordinary native primitives through the shared Rust engine, retain editable settings, preserve saved geometry on reopen and require ECO review for board changes. Keep the generic component entry point and independent custom copies.

## Altium reference

Public documentation reviewed 2026-12-16. [Creating a PCB footprint](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) describes the standard wizard with 12 pattern choices, the IPC wizard with 30 family entries and the batch generator. The standard wizard takes land and overlay dimensions. The IPC wizard works from component dimensions and tolerances. [Paste Array](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) documents linear and circular replication with designator increments. Copperfold applies these concepts inside generic components. General clipboard replication remains separate. Recheck the relevant public pages before implementing each interaction.

## 0.4.0 target

### M1 · Pad placement and numbering

- [x] Add circular placement with center, radius, start angle, angular step, direction and pad orientation. Verify an eight-pad ring closes without duplicating the start.
- [x] Add staggered rows and columns, omitted sites and BGA coordinate numbering. Verify an asymmetric grid with a missing corner and an interior gap. Keep physical coordinates stable across gaps.
- [x] Add explicit designator sequences. Diagnose duplicates and incompatible symbol mappings before placement. Retain existing numbering modes.
- [x] Raise the capacity after measuring preview, editing and save/reopen on a grid exceeding 256 positions. Document tested limits and reject oversized inputs before allocation.

### M2 · Footprint artwork

- [x] Generate body and assembly outlines, silkscreen, pin-one and polarity marks from explicit mechanical inputs. Keep orientation consistent through rotation, reflection and placement.
- [x] Generate courtyards with configurable clearances. Check silk against exposed pads and holes. Report impossible clearances and preserve the last valid design.
- [x] Check a polarized radial part and an asymmetric connector against dimensioned fixtures. Inspect native layers, reopened geometry and exported silk. Verify mechanical artwork stays off copper and drill outputs.

### M3a · First guided package families

- [x] Headers, sockets and terminal blocks. Exercise a 2 × 5 header and a 5.08 mm terminal block with a specified housing.
- [x] Axial and radial passives. Exercise lead spacing, drill, body size and polarity where applicable.
- [x] DIP and SIP. Check DIP-14 numbering from the top and the SIP pin-one end.
- [x] Small-outline packages. Start with SOIC, SOP and TSSOP. Verify row span, pitch and land dimensions independently.

Each family should collect only relevant dimensions, preview the complete footprint and allow correction before placement. Preserve **Components → Generic Components → Footprint Wizard** and **Properties → Configure Generic**. Include these families in the offline atlas. See the [guided patterns](../specs/generic-library.md#guided-patterns) for behavior and limitations.

## 0.5.0 cutoff and follow-up

2026-12-17 · Ship the verified M3b subset in W08-35. Carry remaining M3b work, M4 and M5 into the next planning cycle. The package starters are editable nominal geometry. There is no IPC compliance claim.

### M3b · Remaining package families and library entry

2026-12-17 · [W08-35](../specs/workflow-matrix.md#w08-35) covers eight starting patterns, editable dimensions, omitted grid sites, slots, stencil windows, upper-left numbering checks, atlas examples and project library creation. Remaining items below include staggered patterns, leadless carriers, edge connectors, full asymmetric geometry checks and standalone library context access.

- [x] Provide SOT, DPAK, QFP, QFN, DFN, BGA, PGA and LGA starting patterns and project library creation.
- [ ] Complete the remaining exposed-pad variants and verify the additional package options.
- [ ] Complete staggered variants where applicable. Cover edge connectors and leadless chip carriers. Test a deliberately asymmetric example per family to catch mirrored numbering.
- [ ] Verify the matching context entry for **Tools → Footprint Wizard**. Verify creation without a schematic instance, naming, destination, cancel and reuse. Track remaining differences against Altium's pattern list.

### M4 · IPC land-pattern calculations

- [x] Establish the standard revision, permitted references and independent worked examples before claiming compliance. Altium documents IPC-7351B. Record assumptions and coverage per family.
- [x] Accept package dimensions and tolerances, fabrication and placement tolerances, and least, nominal and most material variants. Show calculated lands, naming and overrides. Distinguish user overrides from verified results.
- [x] Start with a two-terminal chip and a gull-wing package. Compare dimensions and courtyard against independent calculations at all three densities. Expand by verified family.

2026-12-18 · [P2 calculations and independent examples](../specs/parametric-packaging.md#calculated-surface-lands--p2) cover full-width chips and SOIC. See [verification](../specs/workflow-matrix.md#p2-calculated-surface-lands). Formal compliance and other families remain open.

### M5 · Batch creation and optional 3D bodies

- [x] [P4](../specs/parametric-packaging.md#footprints-batch-generator--p4) · Generate named library footprints from parameter tables across supported families and density levels. Preview conflicts and invalid rows, report results per row and verify repeatable reruns against single-wizard output.
- [x] [P3](../specs/parametric-packaging.md#generated-package-bodies--p3) · Generate optional simple package bodies, preview alignment and verify STEP dimensions, orientation and standoff after reopening. Keep 2D generation independent of 3D availability. A general 3D editor is outside this plan.

## Evidence required for each increment

1. **Design result.** Use project-owned fixtures and disposable project copies. Compare geometry and pin mapping with independent expected values. Exercise MCP and desktop, save/reopen, ECO isolation and applicable manufacturing outputs. Keep old recipes readable. For new generic controls update the HTML simulator and extend `scripts/verify_array_wizard.py` alongside engine tests.
2. **Interaction.** Record source, date and platform. Exercise documented menus, context entries, keys, mouse targets, live feedback, completion, cancellation and recovery from invalid inputs. Mark untested paths and deliberate differences explicitly.

Run formatting, workspace build and tests, Clippy with warnings denied, and the affected preview and output checks. Update the specification, matrix and any changed design decisions with each verified workflow.
