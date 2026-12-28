# Fabrication outputs: first slice

**Status:** Proposed contract  
The reference job starts with two copper layers. See [multilayer jobs](layer-stack.md#data-and-outputs) for ordered plots and separate drill spans.

Altium's Output Job stores output selections, settings, naming, and destinations. Its tutorial configures Gerber and NC Drill in metric units and adds a DRC validation report. Direct generation from the OutJob is the first-slice reference; Altium's Workspace release process is later work. [Altium output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) · [OutJob generation](https://www.altium.com/documentation/altium-designer/preparing-your-design-for-manufacture-overview)

## Output-job document

[Documentation outputs](technical-documentation.md#automation-and-output) add optional direct and job PDFs, stored print settings and linked drawings.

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

The first-slice Excellon header uses `METRIC,TZ`, `;FILE_FORMAT=4:3`, and `G90` before the header terminator. The explicit format comment is needed for independent parsers to decode integer coordinates without guessing.

The JSON manifests use UTF-8, sorted keys, decimal integer native-unit coordinates where included, and lowercase hexadecimal SHA-256. The file list is sorted by path. A file hash is over exact emitted bytes; the output manifest does not hash itself. `drc.json` includes `rule_id`, severity, object IDs, coordinates, measured/required values, and checked document revisions as defined in [rules.md](rules.md).

## Preserving pad contacts on output · 2026-12-24

[M8F](013-m08f.md) adds metric 4:6, a 1 nm grid for both Gerber and NC Drill. Automatic setup uses this precision for a placed eccentric land, an oblique noncircular land or a rotated slot. KiCad conversion saves that setting in the job. With no explicit registration, ordinary boards keep their legacy files. For an existing job without a registration section the editor, MCP and generation resolve the automatic setting from the placed geometry. Direct setup starts with its own independent default and honors saved direct preferences. The generated manifest records the resolved registration and grid for high-precision plots. Explicit job or direct settings take priority.

The 2.54 nm native unit still limits source conversion. Plotting rounds the transformed center, dimensions, corner radius and slot endpoints separately. Independent rounding on the old 1 µm grid could remove a contact or bridge a gap at a rotated edge. For each plotted copper foil, compare contacts of oblique and displaced flashes with lands, via flashes and drawn tracks before and after encoding. Use the emitted tool dimensions and count a touching track once across all its segments. A changed contact blocks publication. Select metric 4:6 or revise the overlap or gap and regenerate all companions. An existing open remains eligible for inspection and DRC reporting. This check does not establish polygon, pour or detached electrical equivalence. [Submicron overlap and gap regressions](../../crates/eda-engine/tests/pad_frames.rs)

## Verification

1. Generate the same revision/job twice in separate empty directories. All non-manifest output bytes and hashes match; the manifest differs only if explicitly documented run metadata is added (the first slice adds none).
2. Parse every Gerber with an independent Gerber parser or viewer and every drill file with an independent NC parser. Compare extracted geometry to the native board geometry within 0.001 mm output precision.
3. Seed one DRC error. `drc.json` and `output_manifest.json` report it and `validation_failed`; the output set remains inspectable.
4. Interrupt generation before final directory rename. The final destination is absent or still contains the prior complete output set, never a mix.
5. Check that the GUI, CLI, and MCP generate the same file list and hashes from the same checked revision and job.

**Independent parser evidence, 2026-11-28:** `scripts/verify_outputs.py`, run with gerbonara 1.6.3, applied the ECO to a copy of the checked-in fixture and parsed six Gerbers and one Excellon file. It checked 11 plated holes, four board-outline segments, the 50 × 30 mm board extent including the 0.1 mm outline stroke, and every listed output size and SHA-256. The unplaced, unrouted post-ECO board reported `validation_failed`, as expected. This establishes parser acceptance and selected geometry only. The complete placed/routed geometry comparison, a non-plated-hole case, and GUI/MCP output equivalence remain pending. [Gerbonara documentation](https://gerbolyze.gitlab.io/gerbonara/)

**Routed-board evidence, 2026-11-29:** The separate [routed golden fixture](../../fixtures/power_io_routed) has zero ERC/DRC findings and an included `passed` output manifest. After rebuilding its routes with 0/45/90-degree segments, the same independent parser read six Gerbers, 144 top-copper and 41 bottom-copper objects, 19 plated holes, and matching file hashes. A disposable [desktop run](../verification/desktop-routed-2026-11-29.md) generated another `passed` set with matching Gerber and drill bytes; its DRC and manifest bytes differ only by the new session ID and derived hash. This closes syntax, selected count/extent, and hash checks for a complete board state; a full geometric equivalence comparison of every copper primitive at 0.001 mm, non-plated drills, physical footprint verification, and GUI/MCP output equivalence remain pending. [Gerbonara documentation](https://gerbolyze.gitlab.io/gerbonara/)

**Gate 5, 2026-11-30.** A round mechanical hole contributes a drill hit to the separate non-plated drill file. Its mask settings are independent of drilling. Plated pad and via drills retain their existing file. The default job omits an empty drill class. The acceptance run compared the entire generated Power IO geometry to the saved native model, including separate drill hits, and compared the complete output sets from desktop, CLI and MCP in the same session. This supersedes the pending software geometry and adapter comparisons above. [Run, archive and reproduction](../verification/gate5-power-io/README.md) · [Altium NC Drill Setup options, checked 2026-11-30](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data)

On 2026-12-01 the catalog fixture added independent checks of obround header pads, through-hole LED polarity, post-ECO resistor lands, top legend stroke coordinates and six plated hits. [Catalog board evidence](../verification/catalog-power-io/README.md)

An Output Job can include `pick-place.csv`. Each placed PCB component contributes its designator, schematic comment, footprint name, reference position in millimeters, rotation in degrees, and board side. The job includes its byte count and SHA-256 in the generated manifest.

The optional project BOM groups schematic parts by library symbol, comment and footprint. The preview and `bill-of-materials.csv` share the same groups, quantities, and ordered designator lists. Components without a footprint remain in the report. A sourced part also groups by its selected purchasing identity. BOMs containing sourced rows append Manufacturer, Manufacturer Part Number, Supplier and Supplier Order Code. The consolidated BOM retains separate quantities for distinct order codes. Value-only designs keep their existing columns.

### Mask expansion per side

The applied project rules `MASK_EXPANSION_TOP` and `MASK_EXPANSION_BOTTOM` give independent radial offsets in mm or mil. Missing or zero offsets reproduce the original land contours. Negative offsets contract openings and suppress fully closed apertures. Rounded lands retain their offset corner radius down to zero. Copper and drills keep their native geometry. A local pad expansion overrides the project offset. A tented via suppresses its opening on that face. A positive radial mask offset rounds sharp rectangular corners by the expansion distance. Explicit windows and stencil shapes remain independent.

### Two-sided assembly artwork and drill tooling, 2026-12-03

The Output Job offers top and bottom paste and bottom silkscreen alongside the existing layers. Each stencil flashes the undrilled, single-sided component lands on its face. The project’s signed paste expansion transfers through ECO independently for each side. A closed aperture drops out. Footprint graphics follow placement, and bottom designators are mirrored in board coordinates. View Configuration can overlay each stencil on the board. [Altium mask rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/mask) · [Altium fabrication outputs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data)

When NC Drill produces a program it also writes `drill-report.csv`. Each program numbers its own tools in ascending diameter. The report lists diameter, hits, and XY travel between consecutive rounded hit coordinates for each tool, excluding tool changes. The PCB Hole Size Editor can copy the same report before export. [Altium NC Drill report](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data)

A drill-only Output Job stores an empty Gerber layer list. It reopens with zero Gerber layers and generates the enabled drill files and tool report alongside the output manifest. Readers, writers and generators reject unknown or duplicate layer names. The fabrication regression exercises an empty list, a trailing empty entry, an unknown layer and a repeated layer.

Named assembly releases can contain a fitted placement table, a grouped or annotated BOM, an all-populations quantity table, an HTML variation report and printable top and bottom SVG assembly drawings. A population-specific stencil is opt-in per variant. [Assembly contract and column definitions](assembly-variants.md) · [Two independently checked desktop releases](../verification/power-io-variants/README.md)

## Electrical test access

A PCB pad or via can carry independent fabrication and assembly assignments on both faces. Properties and Tools → Testpoint Manager edit the same PCB fields. The manager can assign one accessible point per listed net on the chosen face, retain existing assignments, clear scoped assignments, show uncovered nets and locate a site. Assignment uses exposed copper and the largest accessible minor dimension, with name and ID tie breaks. The component mounting face requires an explicit assembly-access declaration on the pad. Check the physical assembly before enabling it. Tenting, side changes and closing a mask can invalidate an existing point. DRC locates those sites. An enabled OutJob report emits a CSV per stage with board coordinates, side, net, site, ID and current access status. An empty report retains its header. The copper remains electrically unchanged.

Reference checked 2026-12-03. [Assigning Testpoints on the Board](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints) and [Assembly Outputs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data).

## Drill drawings, guides and electrical netlists

The fabrication OutJob can plot independent top and mirrored bottom SVG drawings, a top-view crosshair drill guide, and a CSV in NC tool and hit order. Drawings and hit lists use the NC program's quantized diameters and positions. Letter assignments remain stable when filtering plating. Each plated and nonplated program has its own tool numbers. Options include true hole size, mil readouts and plating filters. Drill table counts and tool letters appear beside the drawing. The desktop preview supports both views, tool highlighting and locating a hit in the PCB. Plating filters apply only to these drawings and the coordinate list.

IPC-D-356A output describes placed electrical pads and vias in inch mode, including net, reference, pin, layer access, mask, oriented land dimensions and hole. It includes unconnected pads by default. The job can omit them. Extended net aliases preserve distinct long names. Values outside fixed field widths fail the release before publication. The records describe nominal board geometry. Mechanical mounting holes are represented in the NC programs. Blind/buried spans, conductor outlines and adjacency records remain open.

References checked 2026-12-03. [Drill tables](https://www.altium.com/documentation/altium-designer/draftsman/tables), [drill drawing views](https://www.altium.com/documentation/altium-designer/draftsman/views/additional) and [electrical test reports](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints).

From the PCB editor, File → Fabrication Outputs or Assembly Outputs → Test Point Report opens the current stage’s assigned sites. Filter by net or site, face or illegal access. The report supports mm and mil, copying or saving the displayed CSV, and locating a row on its copper face. By default the saved OutJob exports all usable faces in mm. The optional coverage CSV includes every board net at each stage, counts physical sites across faces once, and records explicit requirements and uncovered nets. The independent Power IO readback includes an uncovered assembly net and a two-site fabrication requirement. [Reviewed release](../verification/power-io-test/README.md)

Altium documents direct report entry points and stage-specific reporting. Copperfold’s interactive filters, table and CSV subset are its current implementation. Reference checked 2026-12-03. [Assigning testpoints on the board](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints)

[W09 report settings, 2026-12-21](retro-12-checks.md). Use OK to remember direct choices per project and stage. Configure the OutJob generator separately and save the job. Each offers both faces, top or bottom, mm or mil, absolute coordinates or a snapshot of Edit → Origin at the time Relative is chosen. Reselect Relative to capture a changed origin. Bottom coordinates are never mirrored. Locate always uses the physical position.

Displayed CSV and clipboard actions include only visible rows with their access status, including diagnostic rows when shown. Saving a displayed CSV requires a new file. The OutJob ignores the preview text and illegal-only filters, excludes unusable contacts and preserves the chosen side. Missing required sites and illegal assignments remain DRC errors. Optional uncovered nets remain visible in coverage. A two-sided site has two contact rows and counts once toward usage.

## Desktop job configuration, 2026-12-07

The single-folder job distinguishes adding an optional output to a category from enabling its checkbox for generation. Assembly drawings, placement, assembly and fabrication testpoints, BOM, consolidated BOM and variant reports support this sequence. Older jobs with these outputs enabled display them immediately. Clearing the checkbox keeps the entry available. Gerber layers, drill and DRC are supplied by the template. **Generate content** runs the configured job and displays its files and validation status. [Altium Output Jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs)

## Positive polygon and extended footprint output · 2026-12-13

[Solid polygon pours](polygon-pours.md) use explicit closed Gerber regions with dark and clear polarity before primitive copper. Transform imported filled legend and copper regions with each occurrence. Emit plated oblong bores as G85 slots under the minor-diameter tool. The tool report counts one hit per slot at the center. Drill diagrams and center-based reports do not describe the complete routed slot path.

Run `python scripts/verify_poured_copper.py path/to/project.edaproj output-folder` with Gerbonara 1.6.3 and Shapely 2.2.0 after saving and exporting. Use the same revision for both arguments. The verifier reads native terminals via the cam_reference example, reconstructs copper in polarity order, subtracts drill apertures, and joins both sides at plated terminals. It samples a 1 µm rim at bores and uses polygon approximations for curves. It fails on missing terminal copper, splits or shorts between assigned nets. It does not certify track widths, unassigned copper, thermal performance, masks, silk or assembly.

## Silkscreen at the board edge

Implemented 2026-12-13. Copperfold automatically clips both silkscreen Gerbers to the board perimeter during export. The editor continues to show the full footprint. For example, an antenna can overhang the edge while its printed outline ends at the edge. Regenerate the Output Job to update existing files.

Clipping applies to the printed area of strokes, dots, designators and filled artwork, including stroke width and round ends. Marks outside the outline disappear. A notch can divide one stroke into separate regions. The exporter uses the plotted board outline at 1 µm resolution. For outlines containing sloped edges it reserves 1 µm when clipping to account for coordinate rounding. No component, library object or PCB primitive moves. Review text that straddles the edge since clipping can leave a partial character.

Wide clipped round ends use finer chords as their diameter increases. See [film measurements](../verification/retro-q05-fabrication.md) for tolerance checks on both overlays.

[Altium Silkscreen Preparation](https://www.altium.com/documentation/altium-designer/preparing-silkscreen-pcb), reviewed 2026-12-13, describes an undoable board edit under **Tools → Silkscreen Preparation**. Copperfold's export-only behavior is a deliberate difference. It does not set a fabrication clearance, move text or clear ink from solder mask apertures and holes. Those preparation controls remain open. See [ADR 0016](../adr/0016-silkscreen-export.md).

## Via tenting and mounting holes · 2026-12-13

[Altium pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias), reviewed 2026-12-13, describes face-specific tenting and separate mask and paste controls. Copperfold takes new routing via defaults from the board and retains each placed via's flags. Tenting suppresses that via's own flash. Other overlapping openings remain.

In **Design → Mounting Holes…**, select a hole, choose **Top** and **Bottom** under **Solder mask openings**, then **Apply Changes**. New holes in this dialog start open on both sides. A checked face creates a circular opening at drill diameter plus twice the face expansion. The same openings enter sliver checks. They add no copper or paste. The dedicated dialog is a Copperfold shortcut for this mechanical case. For compatibility, omitting the optional top/bottom pair `mask_open` in `eda.pcb_set_mounting_hole` preserves an existing hole or creates a closed one.

### Board primitives · 2026-12-16

See [direct PCB placement](pcb-primitives.md). Enable mechanical_1 explicitly to plot mechanical strokes, annotations and dimensions independently. Board outlines include internal routed profiles. Free plated pads share the plated drill file. Surface paste, mask windows and overlay strings use their respective side-specific job outputs. Recheck board profile closure and polarity after adding physical voids.

### Version 2 job layouts · 2026-12-20

The [named job editor](output-containers.md) upgrades the document on the first layout edit. Version 1 retains its flat generation path, serialization and manifest. Version 2 adds a required `[layout]` section with `jobs` as JSON encoded in a quoted string. Its active profile identifies the logical job, added generators and selected folder. Existing top-level settings belong to this job. Inactive profiles carry their settings without nested layouts. All share the native document UUID, revision and save boundary. Each folder has a UUID, name, child and ordered generator links. Paths accept a single portable ASCII child (letters, digits, spaces, dots, hyphen, underscore, up to 120 bytes) or blank for root. Device names, trailing dots, outer whitespace and the reserved `revision-` prefix are unavailable. Reruns use a fresh revision directory inside the selected folder.

The configured manifest records the logical `job_id`, full settings hash and a `container` with selected ID, names, actual relative directory and ordered sequence. The document revision map retains the native file identity. File entries remain sorted. The [MCP examples](mcp.md#named-jobs-and-output-folders--2026-12-20) cover job selection and editing.

### Configured plots and NC Drill · 2026-12-20

[Gerber and NC Drill setup](plot-drill-setup.md) extends the legacy profile. On the PCB use **File → Fabrication Outputs** to generate one inspection set in a new or empty folder. Successful direct settings are local to the user, manifest path and project UUID. Moving or copying a project starts a fresh profile. The direct profile uses the base board. It defaults to all physical copper, both masks, top legend and outline. Changing the reference, units or grid requires regenerating companion sets. Direct results carry `not_checked` and their destination in the manifest.

In an Output Job configure the Gerber or NC Drill row, then link the required outputs. Both rows share origin and precision within that job. **Select Used** evaluates artwork for the active population. Empty or omitted inner layers still require a plot for a full release. Every PCB file is unmirrored. X2 adds single-board file attributes only. Net and component attributes are unavailable. Mechanical artwork uses Other. Review polarity and registration in CAM and inspect clearances, especially after choosing a coarse grid. Profile checks cannot establish all manufacturing margins.

An optional `[registration]` section stores the active settings in a quoted JSON `settings` value, with matching units, precision and origin in the Gerber and drill sections. See [MCP fields](mcp.md#plot-registration--2026-12-20). Inactive jobs store their own registration. Removing a conflicting field or choosing an unsupported format is an error. With no registration section the legacy metric plots and NC files retain their historical encoding.

The configured manifest adds `fabrication` with the registration, effective `grid_nm`, emitted layer keys and NC programs indexed by filename. Each program gives the physical first and last foil numbers, plated and laser flags, tool numbers, diameters in nm and hit counts. Slot hits count once. The configured CSV uses travel between successive emitted centers for each tool, with G85 centers taken halfway between emitted endpoints. Legacy jobs retain the rounded pad center. The SVG guide and coordinate list restore the board origin. Composed drawing page registration is tracked separately in M8.

Build with `cargo build --locked -p copperfold`, then run `python3 scripts/verify_registration.py` at the repository root with Gerbonara 1.6.3 and the default debug target. The two- and four-foil controls cover 42 combinations including reversed inner identities, clear cutouts, mask polarity, duplicate hits, G85 endpoints and tool travel. The [asymmetric coupon](016-m10.md) adds 24 direct and reopened job sets. Gerbonara checks each against the [physical ledger](../../scripts/registration_coupon.py). Copperfold CAM separately checks registration of the plated hole after moving the entire top copper image.

Use `--keep-coupon target/my-coupon` with a new destination to retain all cases. Under `classic-Mm43-SuppressLeading` and `x2-Inch25-SuppressLeading`, inspect `native/coupon.edaproj`, `job`, `job-translated` and `job-restored`. Each job has top and bottom copper, mask and paste, the board outline, plated and nonplated drills, the drill report and the manifest. The `direct` folder stages identical payloads with both original manifests from `plot` and `nc` under separate names. The native project reuses Power IO documents as a fixture skeleton. The schematic is unrelated to the coupon and release validation is disabled. Classic mask polarity relies on opening conventions. X2 declares negative mask files. Review independently before manufacture.

### Local handoff and validation · 2026-12-21

[R13](retro-13-outputs.md) · [ADR 0126](../adr/0126-output-validation.md) · [Altium Output Jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs)

In a named job, clear **Enabled** to disconnect a generator from the selected folder. **Remove** or the row context **Remove Output** deletes that generator from the job and every mapping in it, including report configuration and the row's population choice. Shared registration and layer selections survive. Undo restores the row and links together. The same operation is available as `eda.outputs_edit` with `{"action":"remove","generator":"gerber"}`. Print and documentation generators retain their own controls.

A configured numerical origin belongs to the direct profile or logical job. **Copy PCB origin** takes the current editor origin once, rounded to nanometres. Changing the editor origin later leaves the output origin unchanged. Plots, NC and IPC subtract the configured origin before rounding. Drill drawings and hit lists restore absolute board coordinates from the NC grid. Placement coordinates use the native board frame. The placement Y-flip option is independent.

The generated manifest's `checks` map contains the individual JSON report statuses for enabled checks. Missing entries in newly generated files indicate skipped checks. Any failed check gives `validation_failed`, otherwise any warning gives `warnings`. Clean DRC gives `passed` when every other enabled check is clean. Without DRC, a clean ERC alone or no checks gives `not_checked`. The desktop shows both the summary and the individual statuses. Generation is synchronous. Cancel setup before applying to discard a draft. An interrupted staging operation cannot publish a partial set.

The manifest and any DRC and ERC JSON reports share one document revision vector. Each physical schematic document contributes its file UUID and revision, including child files whose edits leave the root unchanged. Reused sheet instances share the same file entry.

### Process check precision

[X07](../verification/retro-x07-process.md), 2026-12-23. Native paste bridge checks distinguish touching windows from a gap of one native unit (2.54 nm). Metric 4:3 Gerber rounding can close that gap. Inspect plotted webs even after native checks pass. DC-296 tracks validation at plot precision. An opening that rounds to zero size blocks generation.

### Final paste separation

[0.11.0 M01](011-m01.md) · 2026-12-23. Both direct and job Gerber generation reject newly touching or overlapping paste apertures after output rounding. Aperture sizes and locations round independently. Compare only enabled geometry on the same film. A native DRC minimum cannot guarantee a positive printed separation. Increase spacing or precision and regenerate. Existing native contact is still a design check.

### Via process schedule · 2026-12-25

[M8L](013-m08l.md) · [Resolution and handoff](../../crates/eda-engine/src/export/protection.rs)

When any via requires covering, plugging, filling, capping or review of a requested treatment on an absent face, generate `via-process.csv` with Gerber, NC Drill and fabrication group output. The OutJob shows the schedule once in the affected folder’s planned contents even when multiple generators use it. The manifest records its size and digest. Use the schedule from the same output revision. Each positive choice carries the via UUID, X and Y in mm from CAM origin at output precision, drill diameter in mm, physical layer pair, drill technology, scope, feature, source and status. L1 is the top foil. Capping and filling apply to the span.

Only **Required** rows request special processing. Confirm them with the fabricator. Tenting rows refer to the mask films, where other overlapping openings can still expose copper. A blind or buried via cannot receive a physical face treatment on a face it does not reach. An inherited positive choice there is **Inactive**. An explicit positive choice there is **Review required**. Neither issues a fabrication instruction. Confirm any treatment during subassembly separately. No IPC class, material or manufacturer capability is inferred.

## Overlay text · 2026-12-25

[M8M](013-m08m.md) uses one stroke geometry for editable overlay strings in the workspace, 3D model, plot proofs and Gerbers. The custom single-line font supports printable ASCII, line breaks and µ. Check the converted shape, especially mixed case, descenders, multiline spacing, justification and mirrored text. Nominal imported height measures cap centerlines. Round stroke caps extend the printed height by the stroke diameter. Conversion stores the effective [KiCad stroke width](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/common/eda_text.cpp#L424-L440) in the editable stroke property. Automatic thickness uses one eighth of the character width, or one fifth for bold. A named custom field with omitted thickness starts at 0.15 mm. With no effects block, a custom field uses a 1 mm square character size. Reference, Value, user and free text default to 1.27 mm square with automatic thickness. An effects block without a size uses 1.524 mm square. A positive thickness overrides automatic weight. Imported thickness is limited to one quarter of the smaller character dimension. Resizing a converted string keeps its stroke width until edited.

Unknown or cyclic variables, expansion limits, unsupported expressions or styling, and missing glyphs show a review marker. Selecting a string shows the reason. A visible unresolved string prevents generating the affected film and sets that include it. Other films stay available. Use **Properties** to correct the expression or variable, substitute a native literal, or turn off visibility. Recheck board-edge clipping before regeneration.

## Signal layer text and fabrication notes · 2026-12-25

[M8M2](013-m08m2.md) plots positive, unassigned circular-pen strokes on the selected physical foil. Hidden or blank text deposits nothing. Visible native copper must fit inside the board material. Unresolved lettering or pending imported decisions block the affected copper proof and Gerber, including the original foil when changing layers. Other films and NC drilling remain separately available. The Gerber writer checks contacts between the lettering and other copper and rechecks pen coverage against profiles on the output grid. A review cannot waive a short or an under-clearance DRC result.

Each confirmed exterior note on a requested copper layer goes into the separate UTF-8 file `fabrication-notes.txt` beside the Gerbers. The manifest includes its length and digest. Entries retain the UUID, native layer, PCB position in mm, rotation and resolved lines including blanks. No exterior strokes go into the film. Supply the companion file to fabrication along with the artwork.

DRC, routing obstacles, pours, 3D and films use the same unassigned strokes. Glyph joins within one string are exempt from self-clearance. For the supported clearance matrix these strokes use the track category. At an internal cutout or routed slot apply the greater of unassigned electrical clearance and edge clearance. The outer perimeter uses edge clearance. This local mapping does not model the full Text matrix, cavities or negative planes. Run DRC separately for positive gaps below the applicable minimum.

Select Used retains a layer whose only output is a proposed or confirmed exterior note. Pending review still blocks generation. Contact checks include rounded region outlines, artwork pens and polygon fills on the chosen Gerber grid.

## Process notes and copper pad functions

[M8Q Q1, Q2 and Q8](013-m08q.md) · 2026-12-25. Inspect `process-notes.txt` with the Gerber set for current stack and finish data and separately labeled original process declarations. Original settings are historical, even after accepting a replacement. Only the effective construction and selected job determine current geometry and registration.

X2 copper flashes distinguish ordinary SMD pads, BGA pads, heatsink pads and component pads in the aperture key, even where dimensions match. A reduced effective mask opening yields `SMDef` instead of `CuDef` on applicable surface pads. KiCad 10.0.6 still emitted `CuDef` for the negative 0.05 mm mask control. Copperfold uses the effective mask geometry. Region artwork has no corresponding flash attribute. This classification never changes pad geometry, electrical type, relief or clearance checks. Classic output carries no X2 classification.

Overlay graphics recover connected contours before rounding and clip to the board. Regions with internal voids use positive pieces to avoid clearing other ink. Unconfigured complex overlay plots default to metric 4:6. If a requested coarse grid collapses a contour or displaces a complex boundary beyond 0.1 µm, select 4:6 and retry before publication.
