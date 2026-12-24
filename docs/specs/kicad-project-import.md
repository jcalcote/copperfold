# KiCad project import

2026-12-22 · [U05](retro-u05-wires.md). Hierarchical label angles 0°, 90°, 180° and 270° specify text direction. The corresponding Copperfold port tips point Left, Down, Right and Up. Direction of electrical flow is separate.

2026-12-17 · Preserve board footprint position locks on the placed component. [W08-34](workflow-matrix.md#w08-34) checks a disposable Dual import and repeated channel identity. Native room membership, height limits, per-pad inner diameter recipes, fanout recipes and shield associations are not inferred from KiCad placement or routing. Existing physical tracks and vias retain their normal import rules.

Altium's Import Wizard scans related schematic and PCB files, reports problems, presents the proposed output project and preserves the links between schematic and board components. The Copperfold target is an editable native project in a new destination. The original KiCad project supplies the reference for comparisons before and after native save/reopen. Public reference reviewed 2026-12-13. [Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import)

## Linked mounting holes

2026-12-20 · [IO-001.C3](cm5-c3.md) · A linked pinless symbol with artwork and circular nonplated bores keeps its own component identity. The placed symbol must be on the board, marked DNP and excluded from the BOM. The footprint must also declare DNP and both BOM and position-file exclusions. Explicit simulation participation is unsupported. A missing simulation flag results in a notice about exclusion. Review the component preview for drawing paths. The courtyard centerline bounds define the selection rectangle. The drill, mask and copper clearance follow each bore independently. Variant overrides cannot add assembly rows. See the [shared checks](cm5-import.md) for the distinction between readable parts and full conversion.

## Reading a saved design

`copperfold project inspect-kicad <file.kicad_pro>` reads a modern project with a same-basename schematic, optional board and project-local child sheets. Its JSON report lists the source files and hierarchy paths, physical references and units, board pad numbers and net assignments, counts of board copper objects, component-link diagnostics and the result of passing each linked part through the native library reader. A readable part can still have fidelity notices. Inspection leaves the source files alone.

A shared child file is parsed once and traversed at each placement. The project name and UUID path select the annotation record for each symbol occurrence. An unnamed project record can supply the annotation when the named record has no match. Embedded symbol overrides select the local definition. PCB footprint paths attach to the corresponding schematic occurrence. Footprints without schematic paths remain visible in the report. A cyclic hierarchy or ambiguous annotation fails the read.

In a native project, choose **Components → Import Library Part… → Import from File → Open File…** and select the source project. Search by reference, value, symbol or footprint and inspect the pin mapping. **Import into project** acquires the embedded symbol and the linked saved footprint for that occurrence. Board modifications to the footprint survive acquisition independently of the installed library. Front-side pads and fixed text are transformed to local orientation. Nets, original placement and reference stay with the source occurrence. Each acquired placed footprint has its own stable identity and can be reimported. Back-side placements undo the placement mirror and layer swap before library acquisition. Unsupported geometry reports errors.

2026-12-22 · [Q02 K1/K3](retro-q02-translation.md). When Project Components lists several definitions with the same name, each row includes a short identifier. Hover for the saved source key, default footprint and dimensions of up to six pads when available. New placement and repeat placement reserve physical references from all compiled channels. For example, a root placement on Dual starts at D3 because Left and Right already use D1 and D2. The [ECO](eco.md) checks duplicate references before transfer.

## Import Wizard · 2026-12-22

[IO-001 Q01 contract and dated sources](retro-q01-wizard.md) · [Altium Import Wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import)

Open **File → Import Wizard** with or without a project. Enter or browse to one modern `.kicad_pro` with a same-basename schematic and PCB. **Clear** removes the selection. A cancelled picker keeps it. Both conversion modes require linked board footprints for ordinary placed parts. Inspection can still read the schematic without a PCB. A readable library part alone does not establish that the entire design will convert.

Choose **Next** to analyze in memory. Review input counts, group matches, copper mapping, proposed project files and notices. For full imports, resolve discrepancies in connected pad membership before continuing. Choose a new destination under an existing directory. Browse selects its parent. **Back** discards the snapshot and resets repair and microvia choices. Escape or **Cancel** dismisses the wizard before publication.

Choose **Next** again to publish exactly the reviewed snapshot plus any selected repair. Later changes to the KiCad source require a fresh analysis. The desktop and both project conversion commands stage native files and `KiCad import.txt` in a separate sibling folder, validate the saved project and rename exclusively. Occupied destinations are refused. Wait for publication to finish. If it fails, check the indicated folder and retry. If it succeeds, review the saved path and report. **Finish** requests normal project opening. Both the original manifest file and imported project ID must still match. If the saved folder has moved or its manifest has been replaced, locate the original and use **File → Open Project**. Cancelling the switch or failing to open leaves the saved project and report available. The text report uses the manifest filename and relative source filenames. It records conversion-time findings separately from live ERC and DRC. Keep it with the folder when moving the project.

The optional **Schematics only** path is available via `copperfold project import-kicad-schematic <file.kicad_pro> <new-directory>`. Its JSON includes physical pin groups and comparison counts. Only connected groups with multiple distinct reference/pin pairs are compared with linked board pad groups. Net spellings, placement and copper geometry are outside that check. Review disagreements before proceeding. Use **Design → Update PCB Document** to stage components on the empty PCB.

- Preserve source sheet filenames with the native extension. Resolve root and direct child sheets, including repeated leaves, straight and angled wires, junctions, port direction, sheet entries, single-unit placed symbols and their referenced library parts. Physical overrides retain original references when a shared drawing is compiled. [Channel annotation](../adr/0014-explicit-sheet-channels.md)
- Global labels retain their label type. Stock `power:` symbols become [power ports](power-ports.md) at the source anchor with the value as the exact net name. The library identifier selects a stock glyph. Unknown power styles use a rail glyph with a review notice. Embedded project-library definitions also qualify when marked as global power with one recognized power pin at the origin. Unsupported local scope stops conversion. Review [power port checks](retro-u01-power.md). `power:PWR_FLAG` becomes a local ERC drive annotation. Arbitrary custom library geometry is outside this mapping. A global name takes precedence over a local alias. Explicit local conflicts remain ERC findings. Unnamed multi-pin connections receive a compiled name such as `NetR7_1` from the first physical reference and pin in lexical order. This adds no visible label. [Altium net naming](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)
- No-connect flags attached to one visible pin produce an X tied to its pin number. ERC reports subsequent wiring to a marked pin. Remove the mark through component Properties → Imported no-connect pins. An ambiguous mark produces an import notice.
- Indexed [buses](schematic-buses.md) preserve paths, branch junctions, range labels and diagonal entries. Resolve entry direction from the bus contact and round the opposite endpoint after adding the KiCad size. Preserve representable explicit bus and entry widths and RGB. Report substitutions for unsupported widths, stroke patterns and opacity. Reject bus aliases and grouped syntax including hierarchical terminals. See [V02](retro-v02-buses.md), 2026-12-22.
- Nested children remain outside this conversion. [C6](cm5-c6.md) supports split packages and pinless BOM-only hardware. Require a unique document UUID per source file and reject case-only interface or label differences that would merge distinct identifiers. Reject alternate placed body styles. A declared pin list must match the active unit or the complete package. Free text, drawing objects and non-A4 page styling are incomplete. Review library notices, particularly unsupported fabrication geometry. In schematic-only mode the new board uses native defaults.

## Repeated footprint checks · 2026-12-22

[IO-001 Q02 contract and dated references](retro-q02-translation.md) · Both project conversion modes use one library definition for each part on a shared drawing. Compare the supported local footprint geometry of every linked occurrence before sharing. Check pad dimensions, shapes, layers, clearances, mask and paste openings, holes, slots, keepouts, artwork, drawings and legend. Preserve the association between each copper region or slot and its pad, including repeated pad numbers. Compare [fixed overlay strings](cm5-c5.md) including hidden strings and duplicates, regardless of order. Names and occurrence IDs alone do not establish geometry. Some equivalent shapes with reordered source vertices or paths can fail this conservative comparison.

For back-side parts, undo the face swap and mirror and reverse the pad's rotation relative to its parent. This keeps asymmetric custom polygons in the correct local frame. A disagreement stops conversion before publication. Reconcile the source footprints or use **Import Library Part** by reference for separate definitions. A readable part can still differ from its sibling.

## Whole-project acceptance

- Keep one editable document for each logical sheet. Give every instance a distinct physical component identity, reference, PCB placement and local connectivity. Verify repeated channels by changing a shared value and checking the resulting BOM and ECO. Altium supports individual sheet symbols referencing the same child and indexed Repeat symbols. [Altium multi-channel design](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design)
- Translate drawing geometry, ports, labels, power symbols, intentional no-connects and unnamed nets. Compare compiled pin memberships against an independently exported KiCad netlist. Read the layout's saved land geometry and validate pad numbers, coordinates, orientation, copper outlines and drills.
- Preserve board-only items, tracks, vias, filled zones, rule areas and scoped design rules. Compare the saved native geometry and manufacturing artwork with the original fabrication layers and plated and nonplated drills. Record unsupported objects before offering a converted project.
- Reopen the new project offline, compare schematic and PCB identities and connectivity, and verify that updating the PCB does not offer to remove or recreate the imported layout. Exercise edits in each repeated channel. The [workflow matrix](workflow-matrix.md#kicad-schematic-conversion-and-channel-annotation--2026-12-13) records current schematic evidence. Layout and fabrication equivalence remain future gates.

## Placed footprint geometry · 2026-12-13

The reader preserves filled straight-sided front copper regions with optional pad ownership, rectangular anchors with filled polygon primitives on front copper, explicit mask and paste polygons on these footprints, centered oval plated drills and filled front silk polygons with zero stroke width. A custom primitive transforms from its pad frame into footprint coordinates once. Standalone copper retains no assigned pin. Slot dimensions follow the local pad orientation. The preview and PCB use this local geometry. Valid numeric User.1 footprint text survives as a technical drawing. Unsupported technical text such as a missing effects block produces a review notice. [Altium custom pad stacks](https://www.altium.com/documentation/altium-designer/pcb/custom-pad-stack)

Native Footprints/Data record 30 uses field 7 only when these details are present. Earlier projects default to empty details. Older readers reject the required field. The December 13 copper workflow places custom copper, filled legend and plated slot geometry for CAM. Final checks include regions against ordinary copper and slot-aware bore spacing. Interactive routing still uses anchors and round drills. Review complex custom artwork and slot geometry separately.

## Native channel rehearsal · 2026-12-13

In a disposable copy of the earlier single-zone reconstruction, moved its 23 components, 79 wires and 34 labels into one native child and added four explicit instances. The ECO executed 196 rows. Native reopen yielded 115 PCB components, 130 independent nets, the original 38 tracks and no further ECO rows. Editing one resistor changed five BOM references. This isolated trial has no parent supply wiring or copied routing. Original KiCad channel annotation, full geometry translation and netlist equivalence remain conversion gates. [Native channel workflow](ui.md#explicit-multi-channel-design)

## Transfer pours onto a saved routed copy · 2026-12-13

`copperfold project import-kicad-pours native.edaproj source.kicad_pro new-directory` reads a saved PCB and writes a new native project. The destination must be new. The input board must have no polygons and match the source straight Edge.Cuts extents, with its lower left at the native origin. Confirm placement correspondence separately. This operation transfers zones onto existing routing. It does not recreate tracks or add missing connections.

Resolve nets by exact name, reflect Y and normalize the origin. Read straight boundaries on one or more copper layers with solid or supported hatched fill, priority, clearance, neck thickness, relief settings, island policy and pour keepouts. Ignore cached fill geometry and placement-only areas. Read project minimum clearance, track width, hole-to-copper and edge distances and Default class clearance. Support the exact same-footprint pair condition with a millimeter minimum clearance in the companion rules file. Standalone transfer rejects other custom expressions, non-Default assignments, inline classes, footprint zones and local clearance or thermal overrides that cannot be mapped onto existing routing. Use full conversion for review of those policies. A preferred width remains distinct from a minimum. Compare copper gaps rounded to native resolution.

[Q04 transfer checks](retro-q04-pours.md), 2026-12-22. Standalone transfer uses the larger of project and Default clearance. The supported internal pair exception is limited to one uniquely matched footprint and cannot reduce the project minimum. Existing native routing preferences remain separate. Reject ambiguous source IDs, missing or duplicate physical names, malformed or negative required minima, locked pours and smoothed zone boundaries. Island mode 0 removes contact-free copper, 1 retains it and 2 removes it below the converted square-millimeter threshold. Review the CLI notices before relying on regenerated copper. Extents alone cannot establish identical board shapes or component registration. The full project importer retains its own rule mapping and report.

## Transfer solder mask settings · 2026-12-13

Run `copperfold project import-kicad-masks native.edaproj source.kicad_pro new-directory` against a saved, registered copy. The adjacent KiCad board supplies the straight-edge extents and explicit setup tenting. This replaces tenting on **all** destination vias, including rerouted ones, and sets future routing defaults. Review any native overrides first. Source per-via overrides and nonzero global mask clearance stop transfer. The CLI requires a readable JSON project object and its sibling board. Duplicate or unsupported face settings stop transfer. Use a new folder under an existing parent. The staged project must reopen before the folder is published.

Each native mounting hole must uniquely match a single round NPTH pad at its footprint origin by center and drill diameter within two native units. Both pad dimensions must equal the unoffset drill. Transfer front, back or both mask layers. Unmatched destination holes, duplicates and custom margins stop transfer before mutation. Other footprint bores and stencil artwork remain with the existing footprint definitions. Check registration separately. Matching extents alone cannot establish that the two layouts correspond.

## Routed board import · 2026-12-13

Following the [Altium KiCad wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), File → Import Wizard defaults to importing both drawings and the board. Next builds the candidate in a worker. Back, Escape and Cancel discard the proposal without creating a destination. A second Next saves the reviewed copy. The CLI equivalent `copperfold project import-kicad source.kicad_pro new-directory` preserves the source dimensions and reports findings. It never adds repair tracks.

The schematic ECO owns native identities. Match by linked occurrence, pad number and local center. Reject conflicting net merges, ambiguous placement, missing routed nets, unsupported layer names, degenerate arcs and disconnected board boundaries. Import a single closed straight perimeter or rectangle, orthogonal placements, straight tracks, three-point circular tracks, contiguous via spans, supported holes, rules, pours and tenting. Current scope requires explicit tenting, project minima and a Default class. Check local edits across repeated instances. Native output defaults add inner copper plots to the original nine plots. Multilayer inputs use F.Cu, In1.Cu through InN.Cu and B.Cu. Read standard single-material gaps and foil thicknesses when supplied. Review estimated thicknesses if no stackup exists. Map adjacent microvias to a separate drill program. Keep an explicit process on each via when a span has mixed drilling. KiCad plot preferences, detailed laser parameters and arbitrary fabrication rules do not transfer. See [layer stack limits](layer-stack.md).

Microvias require explicit acknowledgement in the wizard. The preview describes the unmodified board. For a sole unrouted finding between nearby pads of one part, the wizard may offer an unchecked short 45/90 link. Offer only if the whole repoured trial passes DRC. This Copperfold-specific choice never changes the source or the schematic. Review schematic notices independently.

2026-12-20 · IO-001.C5. Project and library imports keep literal footprint user strings on front and back silkscreen in `FootprintDetails.legend_text`. [KiCad text effects](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/#text-effects) specify height before width. The reader resolves upright orientation before removing the parent transform. Visible strings use the native stroke font, so check spacing against the source before release. The strokes move and rotate with their component and cannot be edited independently. Older files without this metadata retain their original strokes.

Board silk lines and text are translated to strokes. Text uses the Copperfold glyph set, approximate line spacing and alignment. Check unsupported marks, text box borders, graphic-only footprints and font substitutions manually. Reference placement remains editable. Board strokes translate with Move Board.

## Schematic paper · 2026-12-14

Each imported drawing retains its physical page dimensions. Named paper uses landscape unless marked portrait. Custom paper uses the supplied width and height in millimeters in that order. Repeated instances share their source document's page. Changing paper never rescales or rotates electrical objects. The importer and Page Options share the standard sizes. An unknown name yields an A4 landscape fallback with a notice. Invalid dimensions and malformed orientation tokens fail conversion, including malformed orientation on an unknown paper name. Copperfold supplies the border and title block. Printing remains separate work.

References reviewed 2026-12-14 include [KiCad file syntax](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/), [KiCad paper dimensions and serialization](https://github.com/KiCad/kicad-source-mirror/blob/master/common/page_info.cpp) and [Altium schematic Page Options](https://www.altium.com/documentation/altium-designer/schematic).

### Footprint reference orientation · 2026-12-14

Import the rotation KiCad plots for a footprint reference. For the supported quarter turns its default Keep Upright rule maps 180° to 0° and 270° (including −90°) to 90°. An explicit unlocked field or the older inline unlocked token retains the literal angle. Resolve the angle before calculating the local baseline, accounting for component rotation and bottom-side reflection. Preserve the source center. This resolves the initial orientation once. Later edits follow ordinary editable Copperfold designator behavior. Free text and previously saved native projects are unchanged.

The [Altium KiCad importer](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) does not specify a mapping for this flag. Altium documents [automatic and manual positioning](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) and [independent designator rotation](https://www.altium.com/documentation/altium-designer/pcb/placing-components). For the source semantics see KiCad 9 [footprint text parsing](https://github.com/KiCad/kicad-source-mirror/blob/9.0/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp#L3445-L3534) and [draw rotation](https://github.com/KiCad/kicad-source-mirror/blob/9.0/pcbnew/pcb_text.cpp#L182-L200), reviewed 2026-12-14.

## Board artwork · 2026-12-14

[Altium’s graphics workflow](https://www.altium.com/documentation/altium-designer/pcb/including-barcodes-logos) and [logo placement guide](https://www.altium.com/documentation/knowledge-base/altium-designer/place-a-logo-graphic-into-a-pcb) (consulted 2026-12-14) describe non-electrical graphics on the active PCB layer. Copperfold maps KiCad board gr_poly and padless, unlinked footprint fp_poly on F.SilkS and B.SilkS into board ink. This mapping is an engineering choice. A logo adds no BOM entry, designator, placement or net.

Apply board origin and footprint quarter-turn placement once. Use the saved polygon side and coordinates. Preserve positive stroke widths as closed lines. Resolve retraced bridges by even-odd fill and triangulate the remaining ink, keeping cutouts transparent even over other ink. Move Board translates the result. Both PCB views and perimeter-clipped silk plots use the same geometry. Review notices give polygon counts. Other standalone footprint primitives remain omitted. Only straight polygon edges are supported.

[T10 reference and artwork controls](retro-t10-artwork.md) · 2026-12-22. Convert the plotted reference angle once, including the source Keep Upright and unlocked settings. Preserve the center even for half turns. Retain height for non-square text and warn that native glyph widths differ. Check registration after conversion. See [PCB graphics](board-graphics.md) for placing new images.

### Editable graphic materials · 2026-12-14

[PCB graphics](board-graphics.md) supersedes the earlier placement backlog. Import filled, straight-edged gr_poly and padless unlinked fp_poly on F/B.SilkS, F/B.Cu and F/B.Mask. Group filled islands of each unlinked footprint by face and material for editing. Earlier imported objects stay independent until reimport. Positive-width silk strokes remain separate. Stroked mask and copper polygons or assigned copper nets require review and halt conversion.

2026-12-16 · Preserve segment and via locks in PCB conversion. Recognize the bare `locked` token and explicit `(locked yes)` / `(locked no)` fields. An absent flag means unlocked. An unrecognized explicit state stops conversion. See [copper locks](pcb-routing.md#lock-routed-copper).

## Physical PCB import · 2026-12-17

[ADR 0048](../adr/0048-kicad-physical-import.md) · [Desktop and CAM evidence](workflow-matrix.md#w08-31)

Use **File → Import Wizard** on a modern KiCad project. Leave Schematics only unchecked. The preview counts arcs, keepout objects, classes, rules and profiles after conversion. Review constraint messages before saving. An unsupported custom condition may leave the resulting board less constrained even with zero DRC findings. Standalone import-kicad-pours transfers zones and associated copper keepouts with the existing basic settings. It does not replace a project's ordered routing policy.

- Convert routed start/mid/end arcs through their circumcentre after Y reflection. Store net, width, face, sweep and lock in an editable PCB arc. Reject degenerate geometry. Keep endpoints within two native units of the circular projection exact. Mark imported route arcs as routed for Board Information and net-wide unroute. Direct curve sliding remains incomplete.
- A zone with a teardrop attribute needs one saved filled contour on the specified layer. Preserve its clipped outline as a fixed teardrop region during full import. Missing or multiple fills require review. Pad generation parameters alone do not generate copper. Standalone pour import rejects teardrop zones. Review these regions after rerouting. See [W08-33](workflow-matrix.md#w08-33).
- Read fill mode from the fill record. Edge hatching alone does not imply patterned copper. Map 0° and 45° modulo 90° to crossing grids with pitch equal to line width plus open gap. Refill against native geometry. The hatch origin, border, smoothing, island and thermal results can differ. Unsupported angles, multiple contours and curved zone edges stop conversion.
- Split a layer set into independent per-layer objects. Translate track, via, pad and copper-pour prohibitions into native keepout regions. Pad prohibition selects both SMD and plated pads. Report footprint-placement prohibitions for manual review. Copper-area restrictions can also constrain fixed copper in Copperfold. The schematic reader recognizes project-library global power definitions with an anchored power input or PWR_FLAG output. Local power needs separate sheet scope.
- Materialize named classes from saved net lists, direct assignments and case-insensitive wildcard patterns using * and ?. Sort explicit classes by ascending priority, with source order breaking ties. Default supplies missing values. Review unsupported patterns, unresolved nets and future membership changes. Pattern expressions do not run again after import.
- Import width and via defaults as preferred sizes. The last matching source custom rule has priority. Translate single-net and class predicates on A using NetName, NetClass or inNetClass, supported conjunctions, exact layers and inner/outer layer groups. Supported literal mm and mil constraints include track_width, via_diameter, via-only hole_size and minimum clearance. Unsupported pairs, area queries, non-error severities and expressions require review. The older exact same-footprint clearance exception remains a separate internal pad check. The more restrictive clearance on a shared layer wins.
- Keep minimum via diameter and minimum through drill as independent lower bounds. Equal limits are valid even though actual vias must leave an annular ring. Apply the corresponding laser or mechanical diameter and drill minima independently.
- Four positive minima for track width, clearance, through drill and annular width create an active **KiCad board limits** profile. Use through-only when both blind/buried and microvia permissions explicitly say no. Otherwise keep construction advisory. The [through-hole drill floor](../adr/0139-effective-routing-limits.md) on new imports excludes laser vias. Review mechanical mounting holes, pad rings and saved profiles from older imports separately. Partial data does not imply a complete process profile. Track and clearance minima and available via-size lower bounds still transfer. Policy dimensions round to whole µm. Class diff_pair_width and diff_pair_gap become ordered [pair preferences](pcb-signals.md). Confirm pair identities in the PCB editor. Pair-specific custom expressions remain open.

For labels and no-connect markers directly on a visible pin, compare source coordinates in nanometers before rounding. A unique matching anchor can correct a one-unit difference caused by rounding the symbol origin and its pin offset separately. Leave wired labels on the wire. This correction does not reroute wires or apply a proximity snap to nearby labels.

Public references reviewed 2026-12-17 include the [Altium KiCad Import Wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), [KiCad board syntax](https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/) and [KiCad PCB Editor manual](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html). The detailed translation choices are Copperfold's. No licensed Altium session or output was used.

2026-12-17 · Exact A.NetName equality on a two-pad net can transfer error-level, layer-independent length bounds and maximum via count to an [xSignal](pcb-timing.md). Review the import notice because Copperfold uses path length with barrel travel and assigned package lengths. Compound, unresolved or broader timing scopes and KiCad skew rules require manual review.

### Zone attachment · 2026-12-17

For supported zones, translate `connect_pads thru_hole_only` into relief for drilled component pads and direct surface-pad attachment. Carry thermal gap and bridge width into the native polygon. Explicit imported pad styles still win over the zone default. Regenerate contours from the authored outline and inspect them after import. Copperfold does not infer a linked stitching or shielding field from ordinary imported vias. See [polygon controls](polygon-pours.md#plane-and-polygon-workflows).

## Project-owned dependencies · 2026-12-17

A converted design must remain usable after moving the native project directory and removing the source. Copy supported design assets into the project at import. A source path may identify provenance but must never be required to reopen, render or manufacture the project. Keep web citations as informational URLs. Import must not fetch a URL or rely on network access.

[Altium 3D Bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) (consulted 2026-12-17) describes embedding and linking. Copperfold always embeds imported STEP/STP contents, basename and placement in the native project library. The footprint resolves its model through the library identity. No source-side edits are propagated. Repeated channels currently share their first library definition.

Local KiCad projects resolve relative model paths, `KIPRJMOD`, and KiCad model roots (`KISYS3DMOD` or versioned `KICADn_3DMODEL_DIR`, with platform installation defaults). Enforce canonical containment and the existing 16 MiB text STEP reader. Downloads and ZIPs cannot initiate host model lookup. Missing, unsupported or out-of-root models produce notices instead of live external links. Preserve HTTP(S) datasheet properties as source notices. Other datasheet values are reported for review. Local PDF attachment and general KiCad simulation-file conversion remain open.

### Electrical review · 2026-12-17

Record applied single-constraint internal pad exceptions without also claiming they failed to transfer. Keep source DRC exclusions verbatim in the board routing import notes, for review only. Source IDs and checker semantics differ, so they cannot safely waive native violations. On identical terminal names with different directions, ERC reports both directions and both sheets. Do not normalize the user's port directions during import.

### Drawings and placement · 2026-12-17

Sheet text uses non-electrical, zoom-scaled annotations (Main record 1 field 24). Preserve the source anchor, font height, justification and quarter turn. Text boxes and unsupported styles still require review. Keep the filled interior and stroke of supported front silk polygons. Footprint technical paths stay in local coordinates for library preview. Assembly SVG uses front fabrication paths and placement uses courtyard extents. Arbitrary technical text styling is approximate.

[IO-001.C4](cm5-c4.md) · 2026-12-20. In Components → Preview models, Eco1.User (User.Eco1) appears turquoise and Eco2.User (User.Eco2) pink. Both layers remain unpaired and excluded from manufacturing plots. The reader preserves the spelling and ordered local paths for each footprint. When repeated channels disagree on a path or its layer spelling, reconcile the footprint copies in the source before importing again.

Enabled sheet placement areas become rooms with sheet-based membership. KiCad placement guidance does not impose containment. Clear **Allow members outside** for a strict room. Preserve group membership by mapping source object IDs to native components, straight tracks, vias, room names and expanded board legend strokes. The layout dialog lists imported groups and selects component members. Nested groups, general group manipulation and live repair of membership after object replacement remain open.

### I4 · Component parameters and attachments · 2026-12-17

[Altium component parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) are the reference for retaining manufacturer, sourcing, documentation and simulation fields. For KiCad projects the placed schematic properties take precedence over footprint properties in the project-local library. Empty values and placeholders are skipped. Properties → Imported parameters displays the original values. Treat Sim.Pins as source metadata until the electrical mapping has been reviewed.

Symbols/Data record 20 holds parameters in field 20 and optional binary PDF bytes in field 21. Local PDF references within the project (up to 16 MiB, PDF signature required) are embedded and available through Save datasheet copy. Remote citations are never fetched. Resolve project-local Sim.Library and Spice_Lib_File with the restricted SPICE reader. Embed accepted definitions without activating them. Missing, unsafe and unsupported files are reported without creating a live link. These mappings supersede the earlier PDF deferral.

### I5 · Manufacturing comparison · 2026-12-17

For full import, transfer min_hole_to_hole to the project and applied PCB hole spacing. Keep min_hole_clearance separate for drill-to-copper checks. Store a positive min_via_annular_width as a via-specific limit even when incomplete fabrication data prevents creation of a profile. A stricter applied ring minimum still wins. Review mixed processes in lamination and the selected via's Properties panel.

Run `python scripts/verify_kicad_import.py /absolute/path/to/project.kicad_pro` with a debug workspace build, KiCad CLI and Gerbonara 1.6.3. Use a dedicated source directory. The test copies it to temporary storage, exports reference plots, imports and saves the native design, removes the disposable source and reopens the moved project. It expects full group matching, empty ECO, no DRC errors or warnings, expected ERC findings and successful CAM validation.

The reference profile expects two layers, straight board edges and separate plated and nonplated drill files. Compare line endpoints and widths, outline, mask/paste and copper flash centers, drills and slot endpoints within one micrometre per coordinate. The two silk layers are parsed only. Repeated --expect-erc RULE options declare the expected multiset. Repeated --extra-copper-stroke top or bottom options declare additional counts for separately reviewed outlines. Review the coordinates in the report each time. The script does not certify copper region equivalence, trace connectivity through planes, mask openings or manufacturability.

### 0.7.0 rule transfer

Reviewed [KiCad 9 custom rules](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html) on 2026-12-18. Translate one unconditional track_angle with an integer minimum in degrees to the straight-track rule. Leave multiple, scoped, upper-bound or compound declarations for review. Report unsupported conditions including mismatched exclusions. A footprint's current side is placement data, not evidence of a permitted-side rule. Do not infer a no-net pad policy or maximum SMD-to-plane route from connectivity or clearances. KiCad exclusions remain review notices.
[X03](../verification/retro-x03-integrity.md), 2026-12-22. Unsupported track_angle declarations get an explicit review note. A minimum needs a named rule and one integer between 1 and 180. No placement preference or maximum plane reach is inferred from existing geometry.

### Fabrication settings · 2026-12-20

[Plot registration](plot-drill-setup.md) records the KiCad 10.0.6 export options checked for M3. The importer reports saved PCB plot settings and auxiliary origins as unmapped. They cannot move native geometry or select an output origin. Confirm settings before generating outputs. The disposable Dual fixture test in `crates/eda-engine/tests/kicad_rules.rs` compares board outline, via position and route vertices with and without an auxiliary origin and checks native save/reopen.

A via must specify a single round drill diameter, a single land diameter and exactly two copper endpoints. A blind declaration conflicting with a through span or laser process blocks conversion. Correct the source instead of assuming a diameter, endpoint or technology.

## Hierarchical packages and mechanical hardware

2026-12-20 · IO-001.C6 · [Contract and references](cm5-c6.md) · [Owned regression](../../crates/eda-engine/tests/kicad_project.rs)

The source sheet name supplies the display designator. The document path uses the source file stem. A KiCad hierarchical label can connect to an exact local label on its own sheet. This source-specific conversion extends the [Altium connectivity reference](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity). Schematic Main record 1 field 26 stores this rule. Absent means ordinary native port behavior. A matching name alone cannot connect different child sheets.

Units of the same physical package use the linked footprint's library family and a shared native package ID. Require identical embedded definitions and consistent placed properties. No-connect marks remain local to a unit. Part options store independent DNP and BOM exclusion flags. An included DNP item remains in the BOM with Not Fitted status. Pinless Mechanical items store their source parameters in part options and use an artwork-only native symbol. No PCB or simulator model is created.

Sheet polylines become individual native solid lines. The wizard reports default color, 0.15 mm when width is unspecified and loss of dash and fill styles. IO-001 0.13.0 retains source line styling and grouping as open work. Recheck these differences before final qualification.

## Rounded board transfer · 2026-12-20

[IO-001.C7](cm5-c7.md) · [numerical limits and plot checks](../verification/cm5-c7-conversion.md). Full import accepts a single closed outline of lines and three-point arcs. It approximates the curves with straight segments including their extrema, with a 1 µm deviation budget. The wizard identifies registration targets separately. Review its exterior copper note before closing, since manufacturing text outside the board does not print on the copper. Plain unfilled silk rectangles become lines. Source class patterns use source names before schematic alias resolution. Compare memberships and inspect unmatched names, DRC and copper after repour before fabrication. KiCad generated tuning lengths remain physical routes without interactive tuning handles. Standalone overlay commands still require the registration they document.

### Embedded symbol identity · 2026-12-22

When resolving a placed part or recovering its background, require a single matching embedded definition on the source sheet. Duplicate matches in that sheet are ambiguous. Reuse on a different sheet does not create a conflict. [U04 design](retro-u04-styles.md).

### Board profile and aperture import · 2026-12-22

[V07](retro-v07-profiles.md) covers a single exterior with independent enclosed Edge.Cuts profiles. Preserve an internal rectangle as a cutout and a parallel pair with matching semicircular ends as a routed slot. Refuse open, crossing, touching, nested or separate exterior contours. Import filled zero-stroke F.Mask, B.Mask, F.Paste and B.Paste rectangles as positive process openings on their source face. Reject unsupported strokes. A mirrored B.SilkS plot may be preserved as individual strokes. Dwgs.User dimensions reported as omitted have no editable native measurement. See the [disposable Dual probes](../verification/retro-v07-profiles.md).

## Repeated channels and portable dependencies · 2026-12-22

[V17 contract and public references](retro-v17-portability.md) · [Linux evidence](../verification/retro-v17-portability.md).

Both project modes share one library definition for repeated physical components. Match the effective component fields, PDF bytes, simulation assets, model contents and placements across occurrences before publishing. If incompatible, review the references and named fields. Correct the source data or split the differing sheet definitions and analyze again. A single shared definition cannot hold independent occurrence models. Preserve unavailable datasheet references as plain metadata and surface the affected reference in import notices. Use Properties → Imported parameters → Save datasheet copy to recover an embedded PDF. Choose another destination after a write error.

Imported back-side model placement compensates for KiCad's opposite local flip axis before board rotation. Check the orientation in 3D and compare assembly STEP against the intended board datum. Existing native projects retain saved placements. On a repeated interface error double-click the port in Messages to inspect the compiled occurrence. Change a single entry on its parent, or use the shared editor for a change to all instances.

For mixed drills the two-layer comparator reads the source via process and layer pair independently. Match L1–L2 laser coordinates and diameters, then match remaining mechanical plated hits and slots separately. Run `python scripts/test_verify_kicad_import.py` in the same environment to exercise exchanged processes and endpoint errors.

## Copper pair minimums · 2026-12-23

[X06](retro-x06-spacing.md) requires an exact whole-micrometre value for an object pair. A 0.42 mm Pad/Via floor translates to 420 µm. A 0.2002 mm minimum cannot be represented in that field. Review and resolve flagged rules before relying on spacing. An unsupported scope or precision must never produce an approximate or broader rule. See [control imports](../verification/retro-x06-spacing.md).

## Repeated placement corrections · IO-001 · 2026-12-23

[Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and [3D Bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) guide reporting and model embedding. The following rules are Copperfold translation choices. See [Q02](retro-q02-translation.md) and [C2f](cm5-c2.md).

- Placed footprint keepout vertices in the tested KiCad 9 board use board coordinates. Subtract the footprint origin before native rounding, invert the quarter turn, then undo the side mirror and layer swap. Compare the resulting local shapes and restrictions. Standalone library coordinates and board-level zones use their own existing paths.
- A repeated footprint may have different literal `${REFERENCE}` placeholder annotations on F.Fab or B.Fab. Share the first definition and report differing occurrences for assembly drawing review. Per-occurrence Fab layout overrides are unavailable. Keep fixed drawing text, technical artwork, copper and silkscreen checks intact. This exception does not change physical designator visibility.
- For a project with repeated placements of the same STEP asset, retain an open-shell attachment and its transforms, and warn that the model has no usable solid. Report it as missing in the mechanical scene. Never invent volume or imply complete mechanical clearance or export. Keep malformed transforms, unrelated parse errors, distinct assets and expansion limits blocking. Standalone library acceptance is unchanged.
