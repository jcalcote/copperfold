# KiCad project import

Altium's Import Wizard scans related schematic and PCB files, reports problems, presents the proposed output project and preserves the links between schematic and board components. The Copperfold target is an editable native project in a new destination. The original KiCad project supplies the reference for comparisons before and after native save/reopen. Public reference reviewed 2026-12-13. [Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import)

## Reading a saved design

`copperfold project inspect-kicad <file.kicad_pro>` reads a modern project with a same-basename schematic, optional board and project-local child sheets. Its JSON report lists the source files and hierarchy paths, physical references and units, board pad numbers and net assignments, counts of board copper objects, component-link diagnostics and the result of passing each linked part through the native library reader. A readable part can still have fidelity notices. Inspection leaves the source files alone.

A shared child file is parsed once and traversed at each placement. The project name and UUID path select the annotation record for each symbol occurrence. An unnamed project record can supply the annotation when the named record has no match. Embedded symbol overrides select the local definition. PCB footprint paths attach to the corresponding schematic occurrence. Footprints without schematic paths remain visible in the report. A cyclic hierarchy or ambiguous annotation fails the read.

In a native project, choose **Components → Import Library Part… → Import from File → Open File…** and select the source project. Search by reference, value, symbol or footprint and inspect the pin mapping. **Import into project** acquires the embedded symbol and the linked saved footprint for that occurrence. Board modifications to the footprint survive acquisition independently of the installed library. Front-side pads and fixed text are transformed to local orientation. Nets, original placement and reference stay with the source occurrence. Each acquired placed footprint has its own stable identity and can be reimported. Back-side placements undo the placement mirror and layer swap before library acquisition. Unsupported geometry reports errors.

## Import Wizard · 2026-12-13

Open **File → Import Wizard** with or without a project. Enter or browse to a modern `.kicad_pro` with a same-basename schematic and PCB. Choose **Next**, inspect the counts, proposed project structure and import messages, then specify a new destination folder. **Back** returns to the source selection. **Cancel** leaves the preview in memory only until dismissal. **Finish** saves a separate native project and requests opening it through normal desktop project switching. Existing folders are refused. The source design stays untouched. This is a subset of the [Altium Import Wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import).

The optional **Schematics only** path is available via `copperfold project import-kicad-schematic <file.kicad_pro> <new-directory>`. Its JSON includes physical pin groups and comparison counts. Only connected groups with multiple distinct reference/pin pairs are compared with linked board pad groups. Net spellings, placement and copper geometry are outside that check. Review disagreements before proceeding. Use **Design → Update PCB Document** to stage components on the empty PCB.

- Preserve source sheet filenames with the native extension. Resolve root and direct child sheets, including repeated leaves, straight and angled wires, junctions, port direction, sheet entries, single-unit placed symbols and their referenced library parts. Physical overrides retain original references when a shared drawing is compiled. [Channel annotation](../adr/0014-explicit-sheet-channels.md)
- Global labels retain their label type. Stock `power:` symbols become [power ports](power-ports.md) at the source anchor with the value as the exact net name. The library identifier selects a stock glyph. Unknown power styles use a rail glyph. `power:PWR_FLAG` becomes a local ERC drive annotation. Arbitrary custom library geometry is outside this mapping. A global name takes precedence over a local alias. Explicit local conflicts remain ERC findings. Unnamed multi-pin connections receive a compiled name such as `NetR7_1` from the first physical reference and pin in lexical order. This adds no visible label. [Altium net naming](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)
- No-connect flags attached to one visible pin produce an X tied to its pin number. ERC reports subsequent wiring to a marked pin. Remove the mark through component Properties → Imported no-connect pins. An ambiguous mark produces an import notice.
- Nested children, buses, off-board devices and separate multi-unit placements are outside this conversion. Free text, drawing objects and non-A4 page styling are incomplete. Siblings share the first instance's footprint geometry, including any local edits. Review library notices, particularly unsupported fabrication geometry. In schematic-only mode the new board uses native defaults.

## Whole-project acceptance

- Keep one editable document for each logical sheet. Give every instance a distinct physical component identity, reference, PCB placement and local connectivity. Verify repeated channels by changing a shared value and checking the resulting BOM and ECO. Altium supports individual sheet symbols referencing the same child and indexed Repeat symbols. [Altium multi-channel design](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design)
- Translate drawing geometry, ports, labels, power symbols, intentional no-connects and unnamed nets. Compare compiled pin memberships against an independently exported KiCad netlist. Read the layout's saved land geometry and validate pad numbers, coordinates, orientation, copper outlines and drills.
- Preserve board-only items, tracks, vias, filled zones, rule areas and scoped design rules. Compare the saved native geometry and manufacturing artwork with the original fabrication layers and plated and nonplated drills. Record unsupported objects before offering a converted project.
- Reopen the new project offline, compare schematic and PCB identities and connectivity, and verify that updating the PCB does not offer to remove or recreate the imported layout. Exercise edits in each repeated channel. The [workflow matrix](workflow-matrix.md#kicad-schematic-conversion-and-channel-annotation--2026-12-13) records current schematic evidence. Layout and fabrication equivalence remain future gates.

## Placed footprint geometry · 2026-12-13

The reader preserves filled straight-sided front copper regions with optional pad ownership, rectangular anchors with filled polygon primitives on front copper, explicit mask and paste polygons on these footprints, centered oval plated drills and filled front silk polygons with zero stroke width. A custom primitive transforms from its pad frame into footprint coordinates once. Standalone copper retains no assigned pin. Slot dimensions follow the local pad orientation. The preview and PCB use this local geometry. Numeric user-layer text is omitted with a notice. [Altium custom pad stacks](https://www.altium.com/documentation/altium-designer/pcb/custom-pad-stack)

Native Footprints/Data record 30 uses field 7 only when these details are present. Earlier projects default to empty details. Older readers reject the required field. The December 13 copper workflow places custom copper, filled legend and plated slot geometry for CAM. Final checks include regions against ordinary copper and slot-aware bore spacing. Interactive routing still uses anchors and round drills. Review complex custom artwork and slot geometry separately.

## Native channel rehearsal · 2026-12-13

In a disposable copy of the earlier single-zone reconstruction, moved its 23 components, 79 wires and 34 labels into one native child and added four explicit instances. The ECO executed 196 rows. Native reopen yielded 115 PCB components, 130 independent nets, the original 38 tracks and no further ECO rows. Editing one resistor changed five BOM references. This isolated trial has no parent supply wiring or copied routing. Original KiCad channel annotation, full geometry translation and netlist equivalence remain conversion gates. [Native channel workflow](ui.md#explicit-multi-channel-design)

## Transfer pours onto a saved routed copy · 2026-12-13

`copperfold project import-kicad-pours native.edaproj source.kicad_pro new-directory` reads a saved PCB and writes a new native project. The destination must be new. The input board must have no polygons and match the source straight Edge.Cuts extents, with its lower left at the native origin. Confirm placement correspondence separately. This operation transfers zones onto existing routing. It does not recreate tracks or add missing connections.

Resolve nets by exact name, reflect Y and normalize the origin. Read single-layer solid straight boundaries, priority, clearance, neck thickness, relief settings, island policy and pour keepouts. Ignore cached fill geometry and placement-only areas. Read project minimum clearance, track width, hole-to-copper and edge distances and Default class clearance. Support the exact same-footprint pair condition with a millimeter minimum clearance in the companion rules file. Other custom expressions and net class mappings need separate review. A preferred width remains distinct from a minimum. Compare copper gaps rounded to native resolution.

## Transfer solder mask settings · 2026-12-13

Run `copperfold project import-kicad-masks native.edaproj source.kicad_pro new-directory` against a saved, registered copy. The adjacent KiCad board supplies the straight-edge extents and explicit setup tenting. This replaces tenting on **all** destination vias, including rerouted ones, and sets future routing defaults. Review any native overrides first. Source per-via overrides and nonzero global mask clearance stop transfer.

Each native mounting hole must uniquely match a single round NPTH pad at its footprint origin by center and drill diameter within two native units. Both pad dimensions must equal the unoffset drill. Transfer front, back or both mask layers. Unmatched destination holes, duplicates and custom margins stop transfer before mutation. Other footprint bores and stencil artwork remain with the existing footprint definitions. Check registration separately. Matching extents alone cannot establish that the two layouts correspond.

## Routed board import · 2026-12-13

Following the [Altium KiCad wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), File → Import Wizard defaults to importing both drawings and the board. Next builds the candidate in a worker. Back, Escape and Cancel discard the proposal without creating a destination. Finish writes the reviewed copy. The CLI equivalent `copperfold project import-kicad source.kicad_pro new-directory` preserves the source dimensions and reports findings. It never adds repair tracks.

The schematic ECO owns native identities. Match by linked occurrence, pad number and local center. Reject conflicting net merges, ambiguous placement, missing routed nets, inner layers, curved tracks and disconnected board boundaries. Import a single closed straight perimeter or rectangle, orthogonal placements, straight tracks, two-face vias, supported holes, rules, pours and tenting. Current scope requires explicit tenting, project minima and a Default class. Check local edits across repeated instances. Native output defaults enable all nine two-layer plots. KiCad plot preferences, laser process attributes and arbitrary fabrication rules do not transfer.

Microvias require explicit acknowledgement in the wizard. The preview describes the unmodified board. For a sole unrouted finding between nearby pads of one part, the wizard may offer an unchecked short 45/90 link. Offer only if the whole repoured trial passes DRC. This Copperfold-specific choice never changes the source or the schematic. Review schematic notices independently.

Board silk lines and text are translated to strokes. Text uses the Copperfold glyph set, approximate line spacing and alignment. Check unsupported marks, text box borders, graphic-only footprints and font substitutions manually. Reference placement remains editable. Board strokes translate with Move Board.

## Schematic paper · 2026-12-14

Each imported drawing retains its physical page dimensions. Named paper uses landscape unless marked portrait. Custom paper uses the supplied width and height in millimeters in that order. Repeated instances share their source document's page. Changing paper never rescales or rotates electrical objects. The importer and Page Options share the standard sizes. An unknown name yields an A4 landscape fallback with a notice. Invalid dimensions or an orientation the reader cannot interpret on a named standard fail conversion. Copperfold supplies the border and title block. Printing remains separate work.

References reviewed 2026-12-14 include [KiCad file syntax](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/), [KiCad paper dimensions and serialization](https://github.com/KiCad/kicad-source-mirror/blob/master/common/page_info.cpp) and [Altium schematic Page Options](https://www.altium.com/documentation/altium-designer/schematic).

### Footprint reference orientation · 2026-12-14

Import the rotation KiCad plots for a footprint reference. For the supported quarter turns its default Keep Upright rule maps 180° to 0° and 270° (including −90°) to 90°. An explicit unlocked field or the older inline unlocked token retains the literal angle. Resolve the angle before calculating the local baseline, accounting for component rotation and bottom-side reflection. Preserve the source center. This resolves the initial orientation once. Later edits follow ordinary editable Copperfold designator behavior. Free text and previously saved native projects are unchanged.

The [Altium KiCad importer](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) does not specify a mapping for this flag. Altium documents [automatic and manual positioning](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) and [independent designator rotation](https://www.altium.com/documentation/altium-designer/pcb/placing-components). For the source semantics see KiCad 9 [footprint text parsing](https://github.com/KiCad/kicad-source-mirror/blob/9.0/pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp#L3445-L3534) and [draw rotation](https://github.com/KiCad/kicad-source-mirror/blob/9.0/pcbnew/pcb_text.cpp#L182-L200), reviewed 2026-12-14.

## Board artwork · 2026-12-14

[Altium’s graphics workflow](https://www.altium.com/documentation/altium-designer/pcb/including-barcodes-logos) and [logo placement guide](https://www.altium.com/documentation/knowledge-base/altium-designer/place-a-logo-graphic-into-a-pcb) (consulted 2026-12-14) describe non-electrical graphics on the active PCB layer. Copperfold maps KiCad board gr_poly and padless, unlinked footprint fp_poly on F.SilkS and B.SilkS into board ink. This mapping is an engineering choice. A logo adds no BOM entry, designator, placement or net.

Apply board origin and footprint quarter-turn placement once. Use the saved polygon side and coordinates. Preserve positive stroke widths as closed lines. Resolve retraced bridges by even-odd fill and triangulate the remaining ink, keeping cutouts transparent even over other ink. Move Board translates the result. Both PCB views and perimeter-clipped silk plots use the same geometry. Review notices give polygon counts. Other standalone footprint primitives remain omitted. Only straight polygon edges are supported.

Direct image placement remains open. The reference interaction is Place → Graphics from the menu or context menu (P, H), two corners, then file selection and Import Image with inversion, quality and optional Union. Fit proportionally and support dragging and resizing the union.

### Editable graphic materials · 2026-12-14

[PCB graphics](board-graphics.md) supersedes the earlier placement backlog. Import filled, straight-edged gr_poly and padless unlinked fp_poly on F/B.SilkS, F/B.Cu and F/B.Mask. Group filled islands of each unlinked footprint by face and material for editing. Earlier imported objects stay independent until reimport. Positive-width silk strokes remain separate. Stroked mask and copper polygons or assigned copper nets require review and halt conversion.

2026-12-16 · Preserve segment and via locks in PCB conversion. Recognize the bare `locked` token and explicit `(locked yes)` / `(locked no)` fields. An absent flag means unlocked. An unrecognized explicit state stops conversion. See [copper locks](pcb-routing.md#lock-routed-copper).
