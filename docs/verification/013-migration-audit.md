# Migration baseline · 2026-12-24

[M1 contract](../specs/013-m01.md) 596428f5 · checkout 63229179 · Linux debug executable SHA-256 `30c50f1a54cd06332aaa75b32f01b0dde0025d009c7821dfb184bdc3813a5d4e`. [Public sources 1–7](013-m01.md) reviewed 2026-12-24. Use [reference boundaries](../specs/reference-provenance.md). Older tutorial figures are provisional, including layout and default choices.

## A5 · Ordered checks specified before rehearsal

Follow sources 1–6 on independent copies of [Dual](../../fixtures/kicad_rules/) (project-owned, repository MIT OR Apache-2.0). Only the CLI subset of steps 2, 4, 5 and 6 runs in M1. Desktop, visual and compatibility checks remain queued for [M2–M12](../plans/0.13.0.md).

1. At startup and with dirty work open, use File → Import Wizard → Next → KiCad Design Files. Try File → Import separately where available. Check Tab and keyboard activation, chooser cancellation, paths with spaces, Add, remove selected, replace and re-add. Test duplicate, same-name, mixed project/loose and library-only lists. Expect explicit owners and no silent replacement.
2. Select Dual, inspect before writing, compare counts, warnings and membership to source. Expect two sheet files with three occurrences, Left/D1 and Right/D2, both K on VCC and both A free, two segments plus arc, one blind via, two copper zones and one rule area. Require visible unsupported pair-rule loss even if DRC passes.
3. Check reporting options, analysis log, proposed tree and folder picker. Revise with Back, cancel by button and Escape before writing, check no residue. Change input after review, verify disclosed snapshot or require new review. Check schematic settings, skip board choices for schematic-only input, then review board settings and mapping on full conversion. Reject copper loss.
4. Advance with Next once, watch progress, inspect completion and notices before Finish. Find diagnostics afterwards. Open linked sheets and board from Projects, fit and cross-probe. Save, move native tree away, retire source and reopen in a fresh process. Compare individual pins and pads, links, ECO and DRC, model paths and notices.
5. Place a converted library part twice offline. Select overlapping and filtered objects, move with snapping, edit properties numerically, rotate, reflect, duplicate, resize where supported, cancel, undo and redo on converted objects. Revise a linked symbol, validate and execute only intended ECO changes, reopen and compare layout, drawings, films and mechanical export. These edits apply to results, never to wizard pages.
6. Swap one K assignment to A while retaining equal group counts. Expect inspect to expose unequal membership and full conversion to fail with no destination and unchanged inputs. Separately try missing assets, malformed data, occupied and racing destinations, interrupted writes, retry and failed activation. Preserve originals, prior outputs and dirty work. Distinguish a saved but unopened project from failed publication.

## A1–A3 · Inventory in screen order

Numbers refer to [discovery](013-m01.md). Each row gives the public expectation, local evidence and remaining user task. Code inspection uses the [wizard](../../apps/copperfold/src/desktop/ui/import_wizard.rs), [CLI](../../apps/copperfold/src/main.rs) and [project reader](../../crates/eda-engine/src/kicad_project.rs). [Q01](retro-q01-wizard.md) is prior desktop and safety evidence, [Q02](retro-q02-translation.md) prior engineering evidence. No desktop gestures repeated here.

| Check · source | Documented target | Baseline, consequence and disposition |
| --- | --- | --- |
| A1a · 1 | File → Import for individual formats or Import Wizard → Welcome → Next → type and description list → KiCad Design Files. Get More Importers opens Extensions and Updates, then reopen after installing. | Wizard menu and Q01 show direct KiCad source. Built-in substitutes for extension setup. M2 review missing orientation and selection. Dedicated KiCad File → Import, shortcut, context command and drop unconfirmed. Test keyboard traversal separately. |
| A1b · 2 | Through KiCad 8.x per format table. Modern .kicad_pro, .kicad_sch, .kicad_pcb. | Wizard filters project only. [Project tests](../../crates/eda-engine/tests/kicad_project.rs) and Q01 show sibling discovery, placed parts need board geometry even in Schematics only. M2 show dependencies, M3 DC-114 open standalone files with explicit link limits. M12 qualify versions. Dual's synthetic 20250114 sheet and 20241229 board stamps establish no release range. |
| A1c · 2 | Legacy .pro, .sch, .lib. | Neither project reader nor [library adapter](../../crates/eda-engine/src/library/kicad/mod.rs) supplies this route. DC-116 detection and upgrade guidance M3/M4, legacy translation post-1.0. |
| A1d · 3 | Design paths list, Add and selected Remove, multiple inputs, separate projects for different names. | Wizard Browse, path and Clear replace one input (Q01). M2 review list, M10 DC-117 isolate batches. Grouping same names across folders, duplicate or overlapping loose paths, hierarchy and implicit discovery unspecified. Preview ownership and reject ambiguous merges before writing. |
| A1e · 2–3 | Separate optional library list with Add and Remove, .kicad_sym and .kicad_mod, library-only reuse. | [Library tests](../../crates/eda-engine/tests/library_import.rs) and adapter cover modern component lookup with a symbol source. No wizard bulk list or independent footprint-only result. M4 DC-115 resolve duplicate identities and place offline. Managed Workspace publication is separate, defer to managed library work. |
| A2a · 4 | General Options error, warning, event switches → Log of Analyzing listing scan errors and warnings. | Wizard analysis combines notices under manual review and advisories, errors can stop conversion (Q01). M2 expose blockers and retry. M9 DC-119 configure detail and destination while retaining material loss. M9 DC-412 compare actual members during inspection, see rehearsal. |
| A2b · 4 | General Import Options, output directory and Browse, source to proposed project/document tree, Back, Cancel, Next. | Wizard proposes fresh folder, listed files and snapshot warning (Q01). M2 check hierarchy, Back clearing consent, changed inputs and no writes on cancellation. Overwrite, scan gating and interruption policy unknown. Locally require exclusive staged publication, failure cleanup, race rejection and safe retry. Q01 exercised staged failure, no crash guarantee. M10 isolate partial batch failures. |
| A2c · 5 | Schematic Import Options for passive pins, power-port recognition and KiCad colors. | No corresponding toggles in wizard. [Sheet reader](../../crates/eda-engine/src/kicad_project/schematic.rs) and Q02 cover selected translations only. M6 DC-413 compare hierarchy, annotation, graphics, electrical types, power membership and ERC under each choice. DC-175 vendor-specific custom power artwork stays with additional schematic translators after M11 feasibility. |
| A2d · 5 | With PCB only, PCB Import Options for semicolon-separated testpoint names and font, then Current Board Layer Mapping with sort key, source and destination. | Wizard and Q01 show fixed copper order, no testpoint/font choices or editable table. M5 DC-118 validate plane versus signal, polarity, mechanical versus electrical, dielectric estimates and film consequences. M7 DC-414 verify testpoint identity and text in outputs. Historical defaults and control details unverified. |
| A3a · 6 | Final Next, progress bars to 100%, completion, Finish closes, Messages and Projects with generated .PrjPcb. | Wizard and Q01 show activity, completion report and Finish activating .cfproj. Local log substitutes for Messages. M2 check progress accuracy, prevent double publish, preserve saved path on failed activation. M9 recover messages after reopening. M12 compare left tree, central routed board and constrained windows on X11 and native Wayland. |
| A3b · 6 | Fit Document, check links, cross-navigation, update PCB by ECO. Reuse libraries and revise offline as derived checks. | [Matrix](../specs/workflow-matrix.md), Q01 and Q02 cover selected edits and reopen. M4 verify pin mapping after library placement, M6 repeated sheet changes, M8 model paths and transforms after relocation, M12 execute step 5 with saved output. |
| A3c · 6 | [Guide p. 14](https://files.resources.altium.com/sites/default/files/2022-11/Migration%20Guide%20KiCad%20Layout%20to%20Altium%20Designer-2.pdf#page=14) covers outline and cutouts, netlist, rule coverage and DRC, polygon island removal and minimum primitive size, thermal relief versus direct connection, power nets, planes and pullback, solder and paste masks, via tenting, testpoints, documentation layers, text and legends. Compare component and net totals and check that all nets are routed. | [Layout](../../crates/eda-engine/src/kicad_project/layout.rs), [zones](../../crates/eda-engine/src/kicad_project/zones.rs), [rule tests](../../crates/eda-engine/tests/kicad_rules.rs), Q02 and CM5 below are partial. M7 verify geometry and films, DC-299 pair gap, layer and uncoupled scope without widening, DC-384 per-placement Fab reference visibility, rotation and position in PDF. M9 compare loss explicitly, M12 require independent evidence. |

### A3 · Prior controls only

[CM5 IO Rev 2, RP-008099-DD-1](../specs/cm5-import.md) remains external under [Raspberry Pi terms](https://www.raspberrypi.com/licensing/) subject to archive and third-party asset checks before reuse. [Earlier qualification](0.10.0-m10.md) blocked the complete archive at Module1 shell #57467. Without vendor models four sheets matched 210 XML groups including 50 singletons and 160 PCB multi-pin groups. No opens, one ERC and ten clearance findings, including four additional track/pad discrepancies. Release was blocked. Sampled films and drill counts cannot qualify the entire board.

[Later model-inclusive retest](external-boards.md#repeated-placement-retest) reopened offline with 79 footprints, 705 vias, 160 matched multi-pin groups, empty ECO, one ERC warning and ten clearance findings. XML was not repeated. [Model handling](../../crates/eda-engine/src/kicad_project/models.rs) and retest distinguish retaining a surface-only connector asset at two transforms from displaying its mesh or proving solids. M8 repeat the pinned archive and verify model resolution, export and omission notices. DC-385 remains with M27 Board mechanics for surface display and clearance limitations. Neither the old failure nor electrical success settles mechanical equivalence.

## A4 · Source 7 and M11 feasibility

Directions below describe [Altium's table](https://www.altium.com/documentation/altium-designer/design-tools-interfacing), relative to Altium. Local inspection of CLI dispatch, wizard and Rust reader names found no corresponding general migration routes beyond KiCad. [IO inventory](../parity/interoperability.md) and [prior audit](0.10.0-audit.md) give no independent validation for those absent readers. Each row is an M11 investigation, with no new reader authorized. Require format identification beyond suffix, independent specifications, permission for each sample, tool and output, and an independent oracle before qualifying a route. All such permissions and feasibility remain unestablished here.

| ID | Family and direction | Missing evidence and user consequence |
| --- | --- | --- |
| A4a | Protel/Altium earlier documents and libraries, 99SE database, DOS, Tango, Autotrax PCB (listed as Autorax), CircuitMaker, CircuitStudio and PCBWorks in. CircuitMaker and CircuitStudio PCB and Protel PCB 2.8 ASCII out | IO-003 direct Altium migration is a local goal. Native CFB proves no compatibility. Require cleared independent records and linked project tests under the reference boundary. |
| A4b | OrCAD through 17.4 Capture DSN/OLB, Layout MAX/LLB, binary CIS DBC, SDT in, selected SDT/Capture out. PCB Editor uses Allegro. | IO-006 verify variant identity, fitted states, alternates and BOM against an authorized independent example. Variant transfer cannot be inferred from base design support. |
| A4c | Allegro through 17.4 in | [Prerequisites](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/allegro-import) distinguish ASCII ALG from BRD/DRA requiring proprietary translation. Investigate independent ASCII evidence first. |
| A4d | EAGLE XML 6.4–9.4 schematic, PCB and library in. LTspice ASC and ASY in | Verify independent schemas and paired symbols. BRD can be Allegro and ASC can be PADS. |
| A4e | PADS VX2.x Layout and Logic ASCII designs, decals and part types in, Logic 5 out. DxDesigner VX2.x and xDX EE7.9.4 designs and libraries in. Xpedition VX2.x PRJ/PCB/LMC in | Establish project and library dependencies, including [DxDesigner with PADS Layout](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/xdx-designer-import) and mixed OrCAD/PADS pairings. Verify annotation joins. |
| A4f | CADSTAR through 2018 CSA/CPA and LIB, CR-5000 design and library file sets in. P-CAD 15–17 depending on document, ASCII/binary and PDIF in, selected ASCII and V16 out | Identify archive versions, companion files and encoding before assuming readable geometry or library links. |
| A4g | KiCad in only in this table. Simbeor layer stack out, netlists and mechanical exchange separate | Evaluate possible KiCad export locally against independent reopen and semantic comparison. No reverse path established. [Mechanical verification](retro-t08-mechanical.md) supports selected STEP workflows only. IO-004 general DXF remains separate mechanical exchange work. |

## A5 · Executed CLI subset

Run from checkout root with Bash and GNU sed. Compare the two inspection JSON files, conversion JSON, failure text, saved logs and moved/KiCad import.txt. Use a new temporary root each time.

```bash
d=$(mktemp -d /var/tmp/cfaudit.XXXXXXXX)
set -eu
cf="$PWD/target/debug/copperfold"
cp -R fixtures/kicad_rules "$d/source"
cp -R fixtures/kicad_rules "$d/bad"
cd "$d"
sed -i '0,/pad A/{s/1 0 90)(size 2 1)/1 0 90)(size 2 1)(net 1 VCC)/;}' bad/Dual.kicad_pcb
sed -i '0,/pad K/{s/(size 3 1)(net 1 VCC)/(size 3 1)/;}' bad/Dual.kicad_pcb
sha256sum source/* bad/* > before
"$cf" project inspect-kicad source/Dual.kicad_pro > inspection
"$cf" project import-kicad source/Dual.kicad_pro out > conversion
"$cf" project inspect-kicad bad/Dual.kicad_pro > discrepancy
if "$cf" project import-kicad bad/Dual.kicad_pro refused > failure 2>&1; then exit 1; else echo "$?"; fi
test ! -e refused
sha256sum -c before
mv source retired
mv out moved
for op in project eco drc save project; do
  "$cf" cli moved/Dual.cfproj "$op" > "$op.log"
done
```

- Step 2 matched source occurrences, pad assignments and object counts. Both parts readable. Inspection diagnostics were empty. Conversion reported one exact group of one per side, two tracks, one arc, one via, two polygons and two keepouts from the multi-layer barrier. Four ordered copper layers, estimated stack, fixed teardrops and regenerated pours need physical review.
- Steps 4–5 produced two native sheets, PCB1, fabrication output job and symbol and footprint libraries. After relocation and source retirement separate CLI sessions showed empty ECO rows, empty DRC, save true and reopened Dual manifest. The retained report and conversion JSON flag Dual.kicad_dru Unsupported pair (two-net clearance scope, no broader override). Inspection alone did not flag it. Dual has no GND on its board, so this tests rule syntax and omission reporting only. M7 [DC-415](../plans/deferred-capabilities.md#discovered-during-0130) needs live VCC and GND plus an unrelated control net. Check both pair orders below, at and above 3 mm, unchanged unrelated clearances and precedence after reopen. DC-299 concerns differential pairs separately. No independent native pad extraction, geometry measurement, edit or manufacturing qualification in this run.
- Step 6 changed only the first footprint's A and K nets. Inspection succeeded with the two raw pad values swapped and still no diagnostic. Full conversion exited 1 with zero exact matches, one unmatched group each side and no member list. No refused destination. All ten source hashes passed. Safety refusal passed, inspection feedback remains incomplete. Other negative paths await replay.

## A6 · Traceability

[Register](../plans/deferred-capabilities.md) and [plan](../plans/0.13.0.md) own decisions. IO-001 covers A1a–d, A2 and A3 through M2, M3, M5–M7, M10 and M12. IO-002 covers A2a–b, A3 and A5 discrepancies through M2, M8–M10 and M12. IO-005 covers A1c/e and A3b through M4 and M12. IO-004 covers A3b, CM5 and A4g through M8 and M12. IO-003 and IO-006 map to A4a–c and M11. DC-114–119, 175, 299, 384 and 385 retain their individual checks above. No new parity credit. DC-412 covers preflight membership feedback separately from reporting preferences and unsupported scope translation. DC-413 and DC-414 cover schematic and board choices separately from layer mapping. DC-415 covers A3c and the A5 clearance example under IO-001/002 in M7.
