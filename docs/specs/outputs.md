# Fabrication outputs: first slice

**Status:** Proposed contract  
**Scope:** Reusable local output job for the two-layer reference board.

Altium's Output Job stores output selections, settings, naming, and destinations. Its tutorial configures Gerber and NC Drill in metric units and adds a DRC validation report. Direct generation from the OutJob is the first-slice reference; Altium's Workspace release process is later work. [Altium output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) · [OutJob generation](https://www.altium.com/documentation/altium-designer/preparing-your-design-for-manufacture-overview)

## Output-job document

The native `*.edaoutjob` is UTF-8 text using the same section/value grammar as the [project manifest](native-files.md). Required sections are `[job]`, `[gerber]`, `[drill]`, and `[drc]`. `[job]` stores `format_version = 1`, a persistent `id` UUID string, `document_revision = 0` initially, and `name`. `[gerber]` stores `enabled = 1`, `units = "mm"`, `precision = "4.3"`, `layers = "top_copper,bottom_copper,top_mask,bottom_mask,top_silkscreen,board_outline"`, and `mask_polarity = "openings"`. `[drill]` stores `enabled = 1`, `units = "mm"`, `precision = "4.3"`, `origin = "relative"`, and `separate_plating = 1`. `[drc]` stores `enabled = 1` and `report_format = "json"`. Boolean values are unsigned integers 0 or 1; layer lists are comma-separated identifiers in one quoted string, with no spaces or duplicates. Unknown keys outside `extension.*` fail; `extension.*` sections are retained.

The GUI exposes an Altium-like OutJob list with fabrication outputs, validation output, and destination. CLI/MCP use the same saved job ID. A generated output set is placed in a newly created destination directory or an explicitly empty directory; generation does not overwrite an unrecognized file silently.

## Checked snapshot and generation

`outputs.generate` pins one project revision and the document revision vector. It runs the configured DRC on that snapshot, then produces output files and a manifest from exactly the same snapshot. DRC errors are included in the report and mark the output set `validation_failed`; direct generation still produces files for inspection, matching Altium's distinction between generating OutJob content and passing a release validation gate. A later release workflow may refuse to publish on validation failure. [Altium output/release tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release)

Generation writes to a temporary output directory, validates the complete set, then renames the directory into place. A failed generator leaves no partial final output directory. It does not advance the design revision or dirty any design document. The result includes the checked revision, per-file SHA-256, file sizes, and DRC status.

## Files and format profiles

| File | Content |
| --- | --- |
| `top_copper.gbr`, `bottom_copper.gbr` | Copper layer images. |
| `top_mask.gbr`, `bottom_mask.gbr` | Solder-mask openings, with polarity stated in the job. |
| `top_silkscreen.gbr` | Top overlay graphics and designators selected for output. |
| `board_outline.gbr` | Closed board perimeter. |
| `plated.drl` | Plated through holes, present when such holes exist. |
| `nonplated.drl` | Non-plated holes, present only when such holes exist. |
| `drc.json` | Sorted structured DRC findings and source revision vector. |
| `output_manifest.json` | Checked revision, job ID/settings hash, validation status, and path/size/SHA-256 of every generated file. |

Gerber layers use the Ucamco Gerber layer format with embedded aperture definitions and millimeter coordinates at 0.001 mm resolution. The first slice uses the tutorial's ordinary Gerber output, not X2 attributes; X2 is a later format option. NC Drill uses metric 4:3 coordinates referenced to the board's chosen relative origin, as in Altium's tutorial. The exporter must use one origin for all layers and drill files, emit explicit units/format commands, and reject a coordinate that exceeds its representable range instead of truncating it. [Ucamco Gerber specification](https://www.ucamco.com/en/gerber/downloads/) · [Altium fabrication formats](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data) · [Altium output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release)

The JSON manifests use UTF-8, sorted keys, decimal integer native-unit coordinates where included, and lowercase hexadecimal SHA-256. The file list is sorted by path. A file hash is over exact emitted bytes; the output manifest does not hash itself. `drc.json` includes `rule_id`, severity, object IDs, coordinates, measured/required values, and checked document revisions as defined in [rules.md](rules.md).

## Verification

1. Generate the same revision/job twice in separate empty directories. All non-manifest output bytes and hashes match; the manifest differs only if explicitly documented run metadata is added (the first slice adds none).
2. Parse every Gerber with an independent Gerber parser or viewer and every drill file with an independent NC parser. Compare extracted geometry to the native board geometry within 0.001 mm output precision.
3. Seed one DRC error. `drc.json` and `output_manifest.json` report it and `validation_failed`; the output set remains inspectable.
4. Interrupt generation before final directory rename. The final destination is absent or still contains the prior complete output set, never a mix.
5. Check that the GUI, CLI, and MCP generate the same file list and hashes from the same checked revision and job.
