# KiCad file compatibility checks

2026-12-27 · IO-001 · [Import contract](../specs/kicad-project-import.md) · [Board inventory](external-boards.md) · [M13](016-m13.md)

## Where to look

Use the [KiCad releases](https://www.kicad.org/blog/) for changes users see and the [format documentation](https://dev-docs.kicad.org/en/file-formats/) for the general grammar. The more precise change logs live in the source. Each entry identifies a serialized file revision. The installed application version alone cannot identify what an old file means.

- [Symbols and schematics](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/eeschema/sch_file_versions.h) track separate version series. [Schematic reader](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp) covers additional aliases and old defaults.
- [PCB and footprint history](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.h#L72-L207) includes legacy cutoffs. Compare the [PCB reader](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp) for conversions.
- [Drawing sheets](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/include/drawing_sheet/ds_file_versions.h) have a separate history. Check the project JSON settings migrations and legacy project readers separately.

The 10.0.6 and 10.0.9 schematic and PCB headers agree on the latest symbol (20251024), schematic (20260306) and board (20260206) revisions. This comparison does not establish parser equivalence. Local execution here used KiCad 10.0.6.

## Initial comparison cases

| Evidence | Test on each side of the boundary | Current disposition |
| --- | --- | --- |
| [Sheet aliases](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp#L2352-L2366) | Try both spaced and compact name and filename fields, mixed case and conflicting duplicates. Limit aliasing to sheet objects. | HackRF One fails at both preflight and direct import. DC-529. |
| [Old arcs](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp#L3262) through 20210925 | Compare endpoints, signed sweep and plotted shape against start/mid/end geometry. | Historical boundary unverified. |
| [Legacy net ties](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp#L5686-L5704) through 20220815, explicit groups 20220818 | Verify permitted pad groups and intentional copper joins without merging logical nets. Include an unrelated short. | Explicit groups block Glasgow and One-Air-Max. Legacy inference unverified. |
| [Pad properties](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp#L6164-L6193) through 20240201 | Compare inherited and explicit zero mask, paste margin and ratio under nonzero parent defaults. Verify stencil and mask plots. | Version boundary unverified. |
| 20240929 pad stacks, 20241006 via stacks, 20250926 via types | Compare each layer's shape, drill span and actual copper contact. | Require layer-specific witnesses. |
| [Variant BOM semantics](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp#L3423-L3433) from 20260306 | Check populated, DNP and BOM exclusion independently in symbols and repeated sheets. | A successful native variant exercise leaves source-version conversion unverified. |

## Repeat at the next importer audit

1. Pin both upstream tags and the local KiCad CLI version. Diff these headers, the corresponding readers and writers and the project settings migration steps. Search for version comparisons, legacy tokens, renamed keys and changes to missing or zero fields. Review bug fixes even if the header version stayed constant.
2. Record the actual file versions for each input, including child sheets and libraries. Use separate untouched older and newer specimens. Never simulate a migration by changing only a date.
3. Run inspection, direct import and wizard on copies. Check diagnostics, failed destination cleanup and safe retries. Independently compare KiCad netlists, board geometry, checks and plots against native save/reopen after retiring the source. Verify edits, undo and regenerated outputs.
4. Link evidence or a named gap to the workflow matrix. Block unsupported electrical or manufacturing semantics explicitly. Compare implementation behavior without copying upstream source into Copperfold.
