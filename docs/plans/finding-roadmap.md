# Finding roadmap to 1.0

The [retrospective register](deferred-capabilities.md) supplies the user impact, evidence, owner and closure check for each DC number. This is the working queue for the [release roadmap](road-to-1.0.md). A milestone groups related tasks around one demonstrable result. It can span several releases. Numbering suggests work order within a topic. Pull a later topic forward when its release comes up, subject to prerequisites. Owners retain their original review assignments.

## 0.16.0 engineering revisions

[Revision sequence](0.16.0.md). Twelve initial closure candidates span logical and physical numbering (DC-008, DC-050, DC-062, DC-329, DC-447), per-channel variants (DC-103, DC-104), constraint transfer (DC-068), jobs and reports (DC-101, DC-102), fabrication (DC-130) and historical comparison (DC-151). Keep each original assignment until its closure check passes independently.

## 0.14.0 desktop scope

[Sequence](0.14.0.md) · [Desktop audit](../verification/014-desktop-audit.md). At 2732b7a2 the live assignments include 12 workspace and input findings and 15 navigation and editing findings. Five are required for 1.0. Reconcile DC-003 with ENV-004 and keep the historical baseline below intact. M13 separately revisits editor-specific feedback. DC-471–475 are later discoveries, distinct from this baseline.

## 0.13.0 migration scope

[Sequence](0.13.0.md) · [Qualification](../verification/013-m12.md). All eight original M21 assignments reviewed. Across the register, 17 prior findings and 48 new ones reached Verified. Eleven new follow-ups concern editing, physical output, simulation and narrow layouts (DC-436, 447, 448, 450, 458–461, 467, 468, 470). The open count fell from 358 to 352. See the individual rows for the remaining acceptance checks.

## 0.12.0 simulation scope

[Sequence](0.12.0.md) · [Audit](../verification/012-s01-audit.md). Review all 18 original M19–20 assignments, plus library revision, global variables and solver settings. M31 and M14 contribute repeatable agent experiments and readable local circuits. The five additions DC-386–390 are separate from the historical counts below. Specialist work retains its classification until independently retested.

## Proposed 0.11.0 scope

Revise an already routed multilayer board. Start with controlled Power IO cases and repeat the relevant operations on a disposable CM5 carrier copy. Capture the starting connectivity, violations and protected copper so pre-existing differences are visible. Use synthetic fixtures for edge conditions the boards lack.

1. **M01, before changing routing.** Check plotted paste separation at actual export precision (DC-296) and snapshot retention on rapid saves (DC-190). Test direct and job outputs, concurrent saves and genuine lock contention. Investigate any lost history or false clean result before proceeding.
2. **M02, change the route.** Check metric pitch over distance (DC-084). Slide past pads and vias (DC-204), reproduce grazing contacts (DC-206), remove only redundant arms (DC-208) and selectively unroute around protected boundaries (DC-090). Exercise cancel, undo and redo. Qualify ordinary dense edits first. Arbitrary obstacle sequences still need the full DC-204 check before closing that finding.
3. **M03, prove the result.** Compare live and batch diagnostics (DC-207) with fragile and sound copper connections (DC-284). Repair, save, reopen and regenerate manufacturing outputs. Compare nets, changed geometry, protected features and final plots. Record desktop interaction and engineering results separately under the milestone process.

These nine are the proposed core. The other ten M02–03 items are adjacent work. Pull them in only when needed to finish the journey. The remaining 335 stay assigned below. This plan authorizes no change of status or release date.

## How to read the queue

At the 2026-12-23 baseline, 354 open findings and 22 verified findings were reconciled against 86665f9f. Counts here describe that baseline. The dashboard tracks the live assignments. Each item has one primary area even when multiple teams are involved. For example PCB dimensions belong to Drawings and net label justification to Schematic.

| Work group | Open | Required for 1.0 | Planning use |
| --- | ---: | ---: | --- |
| M01–03 | 19 | 9 | 0.11.0 core and adjacent work |
| M04–08 | 56 | 11 | Follow-on board geometry, stack, placement, routing and constraints |
| M09–13 | 46 | 9 | Engineering changes and libraries |
| M14–18 | 58 | 6 | Schematic revision and reuse |
| M19–20 | 18 | 0 | 0.12.0 simulation review |
| M21 | 8 | 0 | 0.13.0 migration review |
| M22–23 | 24 | 4 | 0.14.0 desktop review |
| M24–31 | 96 | 5 | Output, documentation, mechanical and revision work. Recheck recovery in 0.15.0 |
| M32–36 | 29 | 0 | Specialist and automation follow-ups |
| Total | 354 | 44 | Requalify all remaining required work before 1.0 |

**Class** describes the dominant user problem. Fundamental covers a missing step in ordinary work. Usability covers friction or unfamiliar interaction. Advanced extends engineering depth. Specialized serves a particular production process or organization. Verification needs a reproducer or independent comparison before assuming a feature is missing. A verification item may close without a code change.

**Need** applies [ADR 0068](../adr/0068-permanent-release-criterion.md) to the specific gap. Required (44) means resolve or prove the conventional workflow safe and familiar before 1.0. Desirable (246) has a usable alternative or narrower audience. Post-1.0 (47) can wait while conventional single-board work remains independent. Undecided (17) needs evidence before scheduling. None of these labels changes the [parity inventory](../parity/README.md). A confirmed correctness or data loss problem takes priority regardless of its label.

For instance DC-071 affects ordinary reverse engineering changes from PCB to schematic. DC-073 has a clipboard alternative for reporting them. DC-105 needs managed infrastructure outside that journey. For each undecided item, use the register's closure check on a representative board, record whether a safe workaround exists and reassess need. In particular test whether an existing shortcut suffices for DC-092, whether DC-282 can miss an unsafe narrow connection and whether DC-130 affects ordinary fabrication exports. Recheck each decision during design review.

**Size** estimates scope of closure including tests. Small is a local change or narrow check. Medium spans one workflow with several cases. Large crosses tools, persisted data or several workflows. Architectural requires a new representation, service or subsystem. These estimates do not predict elapsed time. Prerequisites name other findings whose result must be available first. A dash means no known hard dependency among these findings. Related work in one milestone can share tests without being blocked. For example DC-078 needs the rigid-flex portion of DC-012, but can proceed before every other stack type is proven. DC-277 can use an existing multipart device without new authoring tools. Only selective adoption (DC-375) depends on the reviewed template revision and reopen path (DC-345).

**Maintenance.** When adding or reopening a finding, add its assignment here in the same change. When verified, keep the register row and evidence, remove its assignment here and leave any satisfied prerequisite references intact. Split mixed findings before closing only part. Run `python3 scripts/parity.py` to validate and refresh the local report, then check both dashboard builds with `python3 scripts/verify_parity.py` after building the site.

## Milestone outcomes

| Milestone | Acceptance scenario |
| --- | --- |
| M01 · Output and recovery checks | Reproduce a disappearing paste gap at export precision and stress rapid saves. Compare final apertures and retained history independently. Escalate confirmed loss immediately. |
| M02 · Routing continuity | Revise a dense route around a pad and verify connectivity, cleanup and undo after reopen. |
| M03 · Live board checks | Compare online and batch violations before and after repairing a weak connection. |
| M04 · Board geometry | Revise a board outline and validate its cutouts, slots and exclusions in CAM. |
| M05 · Stack and pours | Edit a multilayer stack and repour in priority order while checking returns and thermals. |
| M06 · Placement and reuse | Reposition a connected group and copy a room while preserving nets and orientation. |
| M07 · Interactive routing depth | Revise a differential pair through a constrained escape and verify phase and spacing. |
| M08 · Constraint transfer | Transfer schematic classes and layer-specific constraints and inspect resolved rules on the board. |
| M09 · Revision and ECO | Change the board and reconcile the schematic with a reviewable comparison and reversible ECO. |
| M10 · Pin and gate exchange | Swap a compatible group and confirm pin identity and labels on both documents. |
| M11 · Library authoring | Create a multipart device with a nontrivial pad map and verify placement and outputs. |
| M12 · Part discovery and replacement | Acquire a part and replace an instance without silently changing hidden pins or models. |
| M13 · Library production | Build and check a batch library with traceable generated artwork. |
| M14 · Schematic wiring | Edit crowded buses and crossings and confirm compiled connectivity and live diagnostics. |
| M15 · Hierarchy and annotation | Retarget one channel, renumber and verify unaffected siblings and printed references. |
| M16 · Schematic presentation | Produce a template with legible annotations, editable graphics and repeatable alignment. |
| M17 · Reusable circuits | Copy a circuit between projects with conflicting library names and inspect all bindings. |
| M18 · Harness signals | Reuse a harness definition and verify composite member names through hierarchy. |
| M19 · Simulation models | Bind a vendor model and verify terminal mapping and rejected syntax. |
| M20 · Simulation studies | Compare two study runs with repeatable probe settings and reference results. |
| M21 · Migration | Open a standalone KiCad document and verify layer mapping and a loss report. |
| M22 · Workspace and input | Move a profile between workstations and reproduce drag, shortcut and dialog behavior. |
| M23 · Navigation and editing | Locate matching objects across documents and edit a filtered selection in bulk. |
| M24 · Board artwork and fabrication | Compare edited artwork, apertures and clearances with independently plotted geometry. |
| M25 · Release and variants | Regenerate variant jobs and verify design and assembly data against the selected population. |
| M26 · BOM and sourcing | Reconcile BOM groups, quantities and quotes after a part change. |
| M27 · Board mechanics | Align a separate body and inspect clearance and mechanical export. |
| M28 · Print workflow | Print selected sheets at scale and verify physical page order and settings. |
| M29 · Drawing views | Recover a missing drawing and verify updated assembly, fabrication and drill views. |
| M30 · Drawing editing | Revise a datum, edit a schedule and compare regenerated drawing pages. |
| M31 · Automation and version history | Recover a command receipt after reconnecting and compare saved revisions. |
| M32 · Test and assembly | Assign probes and verify test coverage against exported tester data. |
| M33 · Advanced fabrication | Qualify specialist layer constructions with reopened stack and fabrication data. |
| M34 · Routing automation | Repeat breakout and optimization with a recorded setup and protected copper. |
| M35 · Managed collaboration | Compare controlled revisions and adopt selected library and drawing changes. |
| M36 · System design | Reuse defaults for harness and multi-board designs and verify drawing source selection. |

## Assignments

| ID | Task | Area | Class | Need | Size | Milestone | Prerequisites |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DC-204 | Slide across complex obstacles | PCB | Fundamental | Required | Large | M02 · Routing continuity | - |
| DC-205 | Extend object locking | PCB | Usability | Desirable | Medium | M02 · Routing continuity | - |
| DC-092 | Distinguish physical keypad keys | Desktop | Verification | Undecided | Small | M02 · Routing continuity | - |
| DC-094 | Extend unassigned copper routing | PCB | Advanced | Desirable | Medium | M02 · Routing continuity | - |
| DC-282 | Check effective copper width | Rules | Advanced | Undecided | Large | M03 · Live board checks | - |
| DC-209 | Scope dangling copper limits | Rules | Advanced | Desirable | Medium | M03 · Live board checks | - |
| DC-286 | Inspect copper contour angles | Rules | Advanced | Desirable | Medium | M03 · Live board checks | - |
| DC-291 | Customize violation markers | Rules | Usability | Desirable | Medium | M03 · Live board checks | - |
| DC-382 | Separate patches on a nonconvex island | Rules | Advanced | Desirable | Large | M03 · Live board checks | - |
| DC-290 | Review multiple waivers | Rules | Usability | Desirable | Medium | M03 · Live board checks | - |
| DC-295 | Explain winning binary rules | Rules | Usability | Desirable | Medium | M03 · Live board checks | - |
| DC-076 | Convert board boundaries | PCB | Fundamental | Desirable | Large | M04 · Board geometry | - |
| DC-077 | Draw arbitrary curved edges | PCB | Fundamental | Required | Large | M04 · Board geometry | - |
| DC-079 | Define holes and plated slots | PCB | Fundamental | Required | Large | M04 · Board geometry | - |
| DC-210 | Edit curved regions | PCB | Advanced | Desirable | Large | M04 · Board geometry | - |
| DC-211 | Convert pads and vias | PCB | Usability | Desirable | Medium | M04 · Board geometry | - |
| DC-212 | Convert selections to keepouts | PCB | Usability | Desirable | Medium | M04 · Board geometry | - |
| DC-214 | Exclude components by area | PCB | Fundamental | Required | Medium | M04 · Board geometry | - |
| DC-285 | Allow controlled boundary overhang | Rules | Fundamental | Required | Medium | M04 · Board geometry | - |
| DC-213 | Inspect native CAM arcs | Manufacturing | Advanced | Undecided | Large | M04 · Board geometry | - |
| DC-220 | Compensate cutter paths | PCB | Specialized | Post-1.0 | Large | M04 · Board geometry | - |
| DC-010 | Mirror the layer stack | PCB | Usability | Desirable | Medium | M05 · Stack and pours | - |
| DC-011 | Qualify stack materials | PCB | Advanced | Desirable | Large | M05 · Stack and pours | - |
| DC-014 | Reuse stack templates | PCB | Usability | Desirable | Large | M05 · Stack and pours | - |
| DC-124 | Construct and reshape polygons | PCB | Usability | Desirable | Medium | M05 · Stack and pours | - |
| DC-125 | Convert and combine pours | PCB | Usability | Desirable | Large | M05 · Stack and pours | - |
| DC-127 | Manage pour priority in bulk | PCB | Fundamental | Required | Medium | M05 · Stack and pours | - |
| DC-153 | Orient thermal spokes | PCB | Advanced | Desirable | Medium | M05 · Stack and pours | - |
| DC-239 | Scope thermal and connection policies | Rules | Advanced | Desirable | Large | M05 · Stack and pours | - |
| DC-099 | Diagnose plane and thermal faults | Rules | Verification | Required | Large | M05 · Stack and pours | - |
| DC-289 | Verify plane escape depth | Rules | Verification | Undecided | Large | M05 · Stack and pours | - |
| DC-237 | Author negative planes | PCB | Advanced | Post-1.0 | Architectural | M05 · Stack and pours | - |
| DC-040 | Place PCB-only parts | PCB | Fundamental | Required | Medium | M06 · Placement and reuse | - |
| DC-081 | Save layer order and visibility | PCB | Usability | Desirable | Medium | M06 · Placement and reuse | - |
| DC-082 | Place from assembly coordinates | PCB | Advanced | Desirable | Medium | M06 · Placement and reuse | - |
| DC-083 | Guide placement optimization | PCB | Advanced | Desirable | Medium | M06 · Placement and reuse | - |
| DC-226 | Move routed components together | PCB | Fundamental | Desirable | Large | M06 · Placement and reuse | - |
| DC-227 | Exchange component locations | PCB | Usability | Desirable | Medium | M06 · Placement and reuse | - |
| DC-228 | Construct and arrange rooms | PCB | Advanced | Desirable | Large | M06 · Placement and reuse | - |
| DC-229 | Propagate rotated room layouts | PCB | Advanced | Desirable | Large | M06 · Placement and reuse | - |
| DC-250 | Edit nested board groups | PCB | Usability | Desirable | Large | M06 · Placement and reuse | - |
| DC-025 | Locate physical channels | PCB | Usability | Desirable | Medium | M06 · Placement and reuse | - |
| DC-026 | Inspect overlapping board objects | PCB | Usability | Desirable | Medium | M06 · Placement and reuse | - |
| DC-183 | Edit individual net overrides | PCB | Usability | Desirable | Medium | M06 · Placement and reuse | - |
| DC-185 | Preserve layer cues under highlights | PCB | Usability | Desirable | Small | M06 · Placement and reuse | - |
| DC-458 | Mirror a component on the same side | PCB | Advanced | Desirable | Medium | M06 · Placement and reuse | - |
| DC-086 | Qualify coupled and bundle routing | PCB | Verification | Required | Large | M07 · Interactive routing depth | - |
| DC-093 | Follow curved obstacles | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-379 | Extend room traversal through protected junctions | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-381 | Revise track endpoint coordinates | PCB | Usability | Required | Medium | M07 · Interactive routing depth | - |
| DC-223 | Shrink tracks within rooms | PCB | Advanced | Desirable | Medium | M07 · Interactive routing depth | - |
| DC-224 | Control gloss and retrace | PCB | Usability | Desirable | Large | M07 · Interactive routing depth | - |
| DC-225 | Extend teardrop geometry | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-233 | Resume partial coupled routes | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-234 | Generate multi-chip signal paths | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-236 | Regenerate linked via arrays | PCB | Advanced | Desirable | Large | M07 · Interactive routing depth | - |
| DC-238 | Shield curved routes | PCB | Advanced | Post-1.0 | Large | M07 · Interactive routing depth | - |
| DC-240 | Verify custom routed paths | Rules | Advanced | Undecided | Large | M07 · Interactive routing depth | - |
| DC-297 | Check adjacent-layer coupling | Rules | Advanced | Post-1.0 | Large | M07 · Interactive routing depth | - |
| DC-298 | Limit vias by class | Rules | Advanced | Desirable | Medium | M07 · Interactive routing depth | - |
| DC-176 | Transfer supply directives | Schematic | Advanced | Desirable | Medium | M08 · Constraint transfer | - |
| DC-222 | Transfer rule libraries | Rules | Advanced | Desirable | Large | M08 · Constraint transfer | - |
| DC-232 | Define classes under blankets | Rules | Advanced | Desirable | Large | M08 · Constraint transfer | - |
| DC-292 | Preserve impedance by layer | Rules | Advanced | Undecided | Large | M08 · Constraint transfer | - |
| DC-293 | Distinguish object clearance types | Rules | Fundamental | Required | Large | M08 · Constraint transfer | - |
| DC-294 | Select connected copper in rules | Rules | Advanced | Desirable | Large | M08 · Constraint transfer | - |
| DC-243 | Manage component classes | PCB | Usability | Desirable | Medium | M08 · Constraint transfer | - |
| DC-069 | Browse document differences | Project | Usability | Desirable | Large | M09 · Revision and ECO | - |
| DC-070 | Compare physical revisions | Project | Advanced | Desirable | Large | M09 · Revision and ECO | - |
| DC-071 | Back-annotate PCB changes | Project | Fundamental | Required | Large | M09 · Revision and ECO | - |
| DC-072 | Customize comparison policy | Project | Advanced | Desirable | Medium | M09 · Revision and ECO | - |
| DC-073 | Print change reports | Project | Usability | Desirable | Small | M09 · Revision and ECO | - |
| DC-075 | Match independent component comments | Project | Fundamental | Desirable | Medium | M09 · Revision and ECO | - |
| DC-184 | Synchronize PCB color changes | Project | Usability | Desirable | Medium | M09 · Revision and ECO | - |
| DC-049 | Reannotate from the board | Project | Fundamental | Desirable | Large | M09 · Revision and ECO | - |
| DC-074 | Swap across packages in batches | Project | Advanced | Desirable | Large | M10 · Pin and gate exchange | - |
| DC-246 | Confirm hardware and firmware permissions | PCB | Verification | Undecided | Large | M10 · Pin and gate exchange | - |
| DC-247 | Configure swap groups in bulk | PCB | Advanced | Desirable | Medium | M10 · Pin and gate exchange | - |
| DC-248 | Swap interactively while routing | PCB | Advanced | Desirable | Large | M10 · Pin and gate exchange | - |
| DC-249 | Choose label back-annotation | PCB | Advanced | Desirable | Medium | M10 · Pin and gate exchange | - |
| DC-015 | Edit library pins and artwork | Library | Fundamental | Required | Large | M11 · Library authoring | - |
| DC-467 | Author component links and contextual help | Library | Usability | Desirable | Medium | M11 · Library authoring | - |
| DC-016 | Transform footprint primitives | Library | Fundamental | Required | Large | M11 · Library authoring | - |
| DC-018 | Extract reusable libraries | Library | Fundamental | Desirable | Large | M11 · Library authoring | - |
| DC-154 | Manage multipart models | Library | Fundamental | Required | Large | M11 · Library authoring | - |
| DC-450 | Extend Footprint Manager to batch changes | Library | Advanced | Desirable | Large | M12 · Part discovery and replacement | DC-154 |
| DC-155 | Map logical pins to multiple pads | Library | Fundamental | Required | Large | M11 · Library authoring | - |
| DC-192 | Draw alternate symbol views | Library | Advanced | Desirable | Medium | M11 · Library authoring | - |
| DC-193 | Select multipart presentation | Library | Usability | Desirable | Medium | M11 · Library authoring | - |
| DC-194 | Paste special into footprints | PCB | Usability | Desirable | Medium | M11 · Library authoring | - |
| DC-195 | Configure standalone wizard units | Library | Usability | Desirable | Medium | M11 · Library authoring | - |
| DC-196 | Orient custom lands and slots | Library | Advanced | Desirable | Large | M11 · Library authoring | - |
| DC-197 | Extend package wizard families | Library | Advanced | Desirable | Large | M11 · Library authoring | - |
| DC-198 | Check generated placement clearances | Library | Verification | Required | Large | M11 · Library authoring | - |
| DC-199 | Generate library reports | Library | Usability | Desirable | Medium | M11 · Library authoring | - |
| DC-230 | Generate IPC and custom packages | Library | Advanced | Post-1.0 | Large | M11 · Library authoring | - |
| DC-041 | Find independent mechanical models | Library | Usability | Desirable | Medium | M12 · Part discovery and replacement | - |
| DC-042 | Filter by electrical ratings | Library | Fundamental | Required | Large | M12 · Part discovery and replacement | - |
| DC-043 | Compare catalog providers | Library | Usability | Desirable | Large | M12 · Part discovery and replacement | - |
| DC-044 | Choose alternative CAD exports | Library | Usability | Desirable | Medium | M12 · Part discovery and replacement | - |
| DC-274 | Update multiple designs from a library | Library | Advanced | Desirable | Large | M12 · Part discovery and replacement | - |
| DC-276 | Set library update policies | Library | Advanced | Desirable | Medium | M12 · Part discovery and replacement | - |
| DC-277 | Replace complex multipart packages | Library | Fundamental | Required | Large | M12 · Part discovery and replacement | - |
| DC-278 | Edit placed part terminals | Library | Advanced | Desirable | Medium | M12 · Part discovery and replacement | - |
| DC-279 | Acquire models during replacement | Library | Usability | Desirable | Large | M12 · Part discovery and replacement | - |
| DC-254 | Extract embedded models | Library | Usability | Desirable | Medium | M13 · Library production | - |
| DC-256 | Read spreadsheet package data | Library | Usability | Desirable | Medium | M13 · Library production | - |
| DC-257 | Partition batch library output | Library | Advanced | Desirable | Medium | M13 · Library production | - |
| DC-258 | Export mechanical models in bulk | Library | Advanced | Desirable | Medium | M13 · Library production | - |
| DC-259 | Save batch HTML reports | Library | Usability | Desirable | Small | M13 · Library production | - |
| DC-260 | Trim generated artwork | Library | Advanced | Desirable | Large | M13 · Library production | - |
| DC-261 | Administer standalone footprint libraries | Library | Advanced | Desirable | Large | M13 · Library production | - |
| DC-262 | Check existing library components | Library | Fundamental | Desirable | Large | M13 · Library production | - |
| DC-052 | Tune automatic wire search | Schematic | Usability | Desirable | Medium | M14 · Schematic wiring | - |
| DC-053 | Convert junctions in bulk | Schematic | Usability | Desirable | Medium | M14 · Schematic wiring | - |
| DC-057 | Draw oblique crossover bridges | Schematic | Usability | Desirable | Small | M14 · Schematic wiring | - |
| DC-063 | Set net scope exceptions | Schematic | Advanced | Desirable | Large | M14 · Schematic wiring | - |
| DC-066 | Place targeted ERC exceptions | Schematic | Fundamental | Required | Medium | M14 · Schematic wiring | - |
| DC-067 | Configure port and entry checks | Schematic | Fundamental | Desirable | Medium | M14 · Schematic wiring | - |
| DC-182 | Adjust schematic drag behavior | Schematic | Usability | Desirable | Medium | M14 · Schematic wiring | - |
| DC-186 | Highlight connected sheet objects | Schematic | Usability | Desirable | Medium | M14 · Schematic wiring | - |
| DC-187 | Configure automatic junctions | Schematic | Usability | Desirable | Medium | M14 · Schematic wiring | - |
| DC-188 | Edit schematic lists | Schematic | Usability | Desirable | Large | M14 · Schematic wiring | - |
| DC-201 | Inspect closely spaced signals | Schematic | Verification | Required | Medium | M14 · Schematic wiring | - |
| DC-202 | Exchange schematic coordinates | Schematic | Advanced | Desirable | Medium | M14 · Schematic wiring | - |
| DC-283 | Report live schematic violations | Rules | Fundamental | Required | Large | M14 · Schematic wiring | - |
| DC-009 | Retarget one shared sheet | Schematic | Fundamental | Desirable | Large | M15 · Hierarchy and annotation | - |
| DC-059 | Convert parts to hierarchy | Schematic | Advanced | Desirable | Large | M15 · Hierarchy and annotation | - |
| DC-060 | Round-trip device sheets | Schematic | Specialized | Post-1.0 | Large | M15 · Hierarchy and annotation | - |
| DC-064 | Rename across shared workspaces | Schematic | Advanced | Undecided | Large | M15 · Hierarchy and annotation | - |
| DC-065 | Place detached sheet symbols | Schematic | Usability | Desirable | Medium | M15 · Hierarchy and annotation | - |
| DC-120 | Index repeated channels | Schematic | Advanced | Desirable | Large | M15 · Hierarchy and annotation | - |
| DC-121 | Configure channel numbering | Schematic | Advanced | Desirable | Medium | M15 · Hierarchy and annotation | - |
| DC-123 | Remove or promote saved channels | Schematic | Fundamental | Required | Large | M15 · Hierarchy and annotation | - |
| DC-181 | Transform sheet groups | Schematic | Usability | Desirable | Large | M15 · Hierarchy and annotation | - |
| DC-251 | Override individual channels | Schematic | Advanced | Desirable | Large | M15 · Hierarchy and annotation | - |
| DC-252 | Edit placed pin visibility | Schematic | Usability | Desirable | Medium | M15 · Hierarchy and annotation | - |
| DC-300 | Resolve duplicate gesture ambiguity | Schematic | Verification | Undecided | Small | M15 · Hierarchy and annotation | - |
| DC-301 | Persist extended annotation settings | Schematic | Usability | Desirable | Medium | M15 · Hierarchy and annotation | - |
| DC-302 | Pack by custom parameters | Schematic | Advanced | Desirable | Medium | M15 · Hierarchy and annotation | - |
| DC-019 | Author sheet templates | Schematic | Fundamental | Desirable | Large | M16 · Schematic presentation | - |
| DC-031 | Select child annotations | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-056 | Update template parameters | Schematic | Advanced | Desirable | Medium | M16 · Schematic presentation | - |
| DC-174 | Extend power port styles | Schematic | Advanced | Desirable | Medium | M16 · Schematic presentation | - |
| DC-177 | Align selected schematic items | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-178 | Manage component parameters | Schematic | Fundamental | Required | Medium | M16 · Schematic presentation | - |
| DC-179 | Style schematic typography | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-180 | Configure schematic locks | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-316 | Edit polyline vertices | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-318 | Resize rich notes | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-319 | Transform styled text | Schematic | Usability | Desirable | Medium | M16 · Schematic presentation | - |
| DC-320 | Evaluate text parameters | Schematic | Advanced | Desirable | Medium | M16 · Schematic presentation | - |
| DC-321 | Draw additional sheet primitives | Schematic | Fundamental | Desirable | Large | M16 · Schematic presentation | - |
| DC-047 | Preserve cross-project clipboard identity | Desktop | Fundamental | Required | Large | M17 · Reusable circuits | - |
| DC-310 | Insert reusable PCB snippets | Schematic | Advanced | Desirable | Large | M17 · Reusable circuits | - |
| DC-311 | Reuse snippets as hierarchy | Schematic | Advanced | Desirable | Large | M17 · Reusable circuits | - |
| DC-312 | Revise snippet content | Schematic | Usability | Desirable | Large | M17 · Reusable circuits | - |
| DC-313 | Delete local snippets | Schematic | Usability | Desirable | Small | M17 · Reusable circuits | - |
| DC-314 | Search multiple snippet roots | Schematic | Usability | Desirable | Medium | M17 · Reusable circuits | - |
| DC-303 | Edit connector bodies and entries | Schematic | Advanced | Desirable | Large | M18 · Harness signals | - |
| DC-304 | Store harness definitions | Schematic | Advanced | Desirable | Large | M18 · Harness signals | - |
| DC-305 | Browse reusable harness libraries | Schematic | Advanced | Desirable | Medium | M18 · Harness signals | - |
| DC-306 | Support composite harness members | Schematic | Advanced | Post-1.0 | Large | M18 · Harness signals | - |
| DC-307 | Override harness net names | Schematic | Advanced | Desirable | Medium | M18 · Harness signals | - |
| DC-308 | Style harness entries | Schematic | Usability | Desirable | Medium | M18 · Harness signals | - |
| DC-392 | Place semiconductor passives | Simulation | Advanced | Desirable | Large | M19 · Simulation models | - |
| DC-393 | Extend parameter wizard families | Simulation | Advanced | Desirable | Large | M19 · Simulation models | - |
| DC-394 | Extract additional characteristic curves | Simulation | Advanced | Desirable | Large | M19 · Simulation models | - |
| DC-468 | Simulate imported IBIS models | Simulation | Advanced | Desirable | Large | M19 · Simulation models | - |
| DC-395 | Style and filter simulation drives | Simulation | Advanced | Desirable | Medium | M19 · Simulation models | - |
| DC-411 | Disambiguate shared-return source and differential overlays | Simulation | Usability | Desirable | Medium | M19 · Simulation models | - |
| DC-396 | Control sources through four terminals and nonlinear functions | Simulation | Advanced | Desirable | Large | M19 · Simulation models | - |
| DC-135 | Add specialist analyses | Simulation | Advanced | Post-1.0 | Architectural | M20 · Simulation studies | - |
| DC-148 | Extend parameter and variation sweeps | Simulation | Advanced | Post-1.0 | Large | M20 · Simulation studies | - |
| DC-149 | Run event-driven digital studies | Simulation | Specialized | Post-1.0 | Architectural | M20 · Simulation studies | - |
| DC-398 | Refine schematic probe previews and interactive acquisition | Simulation | Advanced | Desirable | Medium | M20 · Simulation studies | - |
| DC-399 | Variable passives | Simulation | Advanced | Desirable | Large | M20 · Simulation studies | - |
| DC-400 | Graphical initial conditions | Simulation | Advanced | Desirable | Large | M20 · Simulation studies | - |
| DC-401 | Simulation measurement catalog | Simulation | Advanced | Desirable | Large | M20 · Simulation studies | - |
| DC-402 | Extended solver options | Simulation | Advanced | Desirable | Large | M20 · Simulation studies | - |
| DC-403 | Locate the first invalid dependency in global formulas | Simulation | Usability | Desirable | Small | M20 · Simulation studies | - |
| DC-404 | Advanced chart and source editing | Simulation | Advanced | Post-1.0 | Medium | M20 · Simulation studies | - |
| DC-405 | SimData document and navigation preferences | Simulation | Advanced | Post-1.0 | Medium | M20 · Simulation studies | - |
| DC-406 | SimData WDF interchange | Simulation | Advanced | Post-1.0 | Medium | M20 · Simulation studies | - |
| DC-407 | Simulation chart printing | Simulation | Advanced | Post-1.0 | Medium | M20 · Simulation studies | - |
| DC-408 | Monte Carlo histograms | Simulation | Advanced | Post-1.0 | Medium | M20 · Simulation studies | - |
| DC-175 | Translate custom power symbols | Schematic | Specialized | Post-1.0 | Large | M21 · Migration | - |
| DC-472 | Select localized resources | Desktop | Usability | Undecided | Large | M22 · Workspace and input | - |
| DC-473 | Configure file associations | Desktop | Usability | Desirable | Medium | M22 · Workspace and input | - |
| DC-474 | Configure startup screens | Desktop | Usability | Desirable | Small | M22 · Workspace and input | - |
| DC-476 | Extend editable command coverage | Desktop | Usability | Undecided | Large | M22 · Workspace and input | - |
| DC-477 | Configure interactive shortcut tables | Desktop | Specialized | Desirable | Medium | M22 · Workspace and input | - |
| DC-478 | Navigate specialist popup families | Desktop | Usability | Desirable | Large | M22 · Workspace and input | - |
| DC-479 | Search the command surface | Desktop | Usability | Desirable | Medium | M22 · Workspace and input | - |
| DC-480 | Assign personal command bitmaps | Desktop | Specialized | Post-1.0 | Medium | M22 · Workspace and input | - |
| DC-481 | Receive local files in independent editor hosts | Desktop | Usability | Desirable | Medium | M22 · Workspace and input | - |
| DC-482 | Verify standalone window close after external drop | Desktop | Verification | Undecided | Medium | M22 · Workspace and input | - |
| DC-255 | Verify chooser ownership | Desktop | Verification | Required | Medium | M22 · Workspace and input | - |
| DC-315 | Reproduce rapid Wayland selection | Desktop | Verification | Required | Medium | M22 · Workspace and input | - |
| DC-483 | Select or deselect the active PCB layer | Desktop | Usability | Desirable | Medium | M23 · Navigation and editing | - |
| DC-484 | Select free PCB primitives | Desktop | Usability | Desirable | Medium | M23 · Navigation and editing | - |
| DC-485 | Select connections wholly inside a room | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-486 | PCB Filter toolbar | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-487 | Create Rule from PCB Filter | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-488 | Extended query language | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-489 | Library zoom and filter controls | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-490 | Matrix and Builder organization | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-491 | Shortcut for a favorite query | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-492 | Library Lists | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-493 | Smart Grid Insert | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-494 | List Reports | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-495 | Owner and child List navigation | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-496 | Additional writable List attributes | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-497 | Advanced column sets | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-498 | Advanced probe modes | Desktop | Usability | Desirable | Medium | M23 · Navigation and editing | - |
| DC-499 | Project component and net folders | Desktop | Usability | Desirable | Medium | M23 · Navigation and editing | - |
| DC-500 | Flat off-sheet connectors | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-501 | External clipboard tables and images | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-502 | Library-aware paste | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-503 | Harness Smart Paste | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-504 | Bulk schematic Replace Text | Desktop | Advanced | Desirable | Medium | M23 · Navigation and editing | - |
| DC-475 | Configure clipboard monitoring | Desktop | Usability | Undecided | Medium | M23 · Navigation and editing | - |
| DC-128 | Review clipped silkscreen | Manufacturing | Fundamental | Required | Medium | M24 · Board artwork and fabrication | - |
| DC-129 | Control mask expansion | Manufacturing | Fundamental | Required | Large | M24 · Board artwork and fabrication | - |
| DC-168 | Separate artwork groups | PCB | Usability | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-169 | Inspect PCB unions | PCB | Usability | Desirable | Large | M24 · Board artwork and fabrication | - |
| DC-170 | Import alternate logo formats | PCB | Advanced | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-171 | Avoid artwork during routing | PCB | Advanced | Desirable | Large | M24 · Board artwork and fabrication | - |
| DC-172 | Check artwork feature widths | PCB | Verification | Required | Large | M24 · Board artwork and fabrication | - |
| DC-173 | Distinguish openings from exposed metal | Rules | Advanced | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-217 | Format board text | PCB | Usability | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-218 | Extend PCB dimension types | Drawings | Advanced | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-219 | Edit polygonal mask openings | PCB | Advanced | Desirable | Large | M24 · Board artwork and fabrication | - |
| DC-459 | Check angled IPC placement and pad representations | PCB | Advanced | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-020 | Reuse output job definitions | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-264 | Set provider preferences | Library | Usability | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-265 | Map supplier parameters | Library | Advanced | Desirable | Large | M26 · BOM and sourcing | - |
| DC-266 | Rank manufacturer choices | Library | Advanced | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-267 | Allocate among suppliers | Library | Advanced | Desirable | Large | M26 · BOM and sourcing | - |
| DC-268 | Compare price breaks | Library | Advanced | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-269 | Configure BOM check policies | Library | Advanced | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-270 | Edit extra BOM lines and fields | Library | Fundamental | Desirable | Large | M26 · BOM and sourcing | - |
| DC-271 | Split purchasing groups | Library | Advanced | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-272 | Cross-probe BOM rows | Library | Usability | Desirable | Medium | M26 · BOM and sourcing | - |
| DC-156 | Sketch additional body shapes | Library | Advanced | Desirable | Medium | M27 · Board mechanics | - |
| DC-160 | Align mechanical references | PCB | Advanced | Desirable | Large | M27 · Board mechanics | - |
| DC-162 | Configure mechanical exports | PCB | Advanced | Desirable | Large | M27 · Board mechanics | - |
| DC-163 | Match planar orientation | PCB | Usability | Desirable | Medium | M27 · Board mechanics | - |
| DC-164 | Inspect board sections | PCB | Advanced | Desirable | Large | M27 · Board mechanics | - |
| DC-165 | Save presentation settings | PCB | Usability | Desirable | Medium | M27 · Board mechanics | - |
| DC-166 | Support 3D input devices | PCB | Specialized | Post-1.0 | Medium | M27 · Board mechanics | - |
| DC-167 | Export presentation media | PCB | Specialized | Post-1.0 | Large | M27 · Board mechanics | - |
| DC-322 | Configure native print devices | Drawings | Usability | Desirable | Large | M28 · Print workflow | - |
| DC-323 | Exchange spool files | Drawings | Specialized | Post-1.0 | Medium | M28 · Print workflow | - |
| DC-324 | Align printed pages | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-325 | Select schematic print content | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-326 | Show preview guides | Drawings | Usability | Desirable | Small | M28 · Print workflow | - |
| DC-327 | Capture preview images | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-328 | Configure default print sets | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-332 | Select PCB print regions | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-333 | Print multiple PCB composites | Drawings | Usability | Desirable | Large | M28 · Print workflow | - |
| DC-334 | Generate preset print sets | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-335 | Filter by mounting type | Drawings | Advanced | Desirable | Medium | M28 · Print workflow | - |
| DC-336 | Print pad and net captions | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-337 | Show drill-pair overlays | Drawings | Advanced | Desirable | Medium | M28 · Print workflow | - |
| DC-338 | Set primitive print modes | Drawings | Advanced | Desirable | Medium | M28 · Print workflow | - |
| DC-339 | Show unfitted parts and variants | Drawings | Advanced | Desirable | Medium | M28 · Print workflow | - |
| DC-340 | Include keepouts on paper | Drawings | Usability | Desirable | Small | M28 · Print workflow | - |
| DC-341 | Substitute print fonts | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-342 | Restore board print colors | Drawings | Usability | Desirable | Medium | M28 · Print workflow | - |
| DC-343 | Export navigable Smart PDF | Drawings | Advanced | Desirable | Large | M28 · Print workflow | - |
| DC-346 | Resolve drawing path parameters | Drawings | Advanced | Desirable | Medium | M29 · Drawing views | - |
| DC-347 | Recover missing drawing files | Drawings | Fundamental | Required | Medium | M29 · Drawing views | - |
| DC-348 | Set drawing object defaults | Drawings | Usability | Desirable | Medium | M29 · Drawing views | - |
| DC-350 | Group component display settings | Drawings | Usability | Desirable | Large | M29 · Drawing views | - |
| DC-351 | Combine drawing layers | Drawings | Advanced | Desirable | Large | M29 · Drawing views | - |
| DC-352 | Cut physical sections | Drawings | Advanced | Post-1.0 | Large | M29 · Drawing views | - |
| DC-353 | Extend detail sources | Drawings | Advanced | Desirable | Medium | M29 · Drawing views | - |
| DC-354 | Generate specialized views | Drawings | Advanced | Post-1.0 | Large | M29 · Drawing views | - |
| DC-355 | Configure drill pairs and symbols | Drawings | Advanced | Desirable | Large | M29 · Drawing views | - |
| DC-356 | Customize isometric visibility | Drawings | Advanced | Desirable | Medium | M29 · Drawing views | - |
| DC-357 | Select embedded array members | Drawings | Specialized | Post-1.0 | Large | M29 · Drawing views | - |
| DC-358 | Navigate continuous sheets | Drawings | Usability | Desirable | Large | M30 · Drawing editing | - |
| DC-359 | Configure drawing gestures | Drawings | Usability | Desirable | Small | M30 · Drawing editing | - |
| DC-360 | Edit mixed drawing selections | Drawings | Usability | Desirable | Large | M30 · Drawing editing | - |
| DC-361 | Rotate by arbitrary angles | Drawings | Usability | Desirable | Medium | M30 · Drawing editing | - |
| DC-362 | Configure snap targets | Drawings | Usability | Desirable | Medium | M30 · Drawing editing | - |
| DC-363 | Dimension from repeated datums | Drawings | Advanced | Desirable | Large | M30 · Drawing editing | - |
| DC-364 | Create coordinate scales | Drawings | Advanced | Desirable | Medium | M30 · Drawing editing | - |
| DC-365 | Extend dimension references | Drawings | Advanced | Desirable | Large | M30 · Drawing editing | - |
| DC-366 | Set measurement defaults | Drawings | Usability | Desirable | Medium | M30 · Drawing editing | - |
| DC-367 | Expand leader sources | Drawings | Advanced | Desirable | Medium | M30 · Drawing editing | - |
| DC-368 | Extend inspection frames | Drawings | Advanced | Post-1.0 | Large | M30 · Drawing editing | - |
| DC-369 | Draw curved regions | Drawings | Advanced | Desirable | Large | M30 · Drawing editing | - |
| DC-370 | Search and edit rich notes | Drawings | Usability | Desirable | Large | M30 · Drawing editing | - |
| DC-371 | Exchange additional DXF entities | Drawings | Advanced | Desirable | Large | M30 · Drawing editing | - |
| DC-372 | Expose drawing tool flyouts | Drawings | Usability | Desirable | Medium | M30 · Drawing editing | - |
| DC-373 | Edit tables as cells | Drawings | Usability | Desirable | Large | M30 · Drawing editing | - |
| DC-374 | Configure and paginate schedules | Drawings | Advanced | Desirable | Large | M30 · Drawing editing | - |
| DC-376 | Validate archival PDF and job variants | Drawings | Advanced | Post-1.0 | Large | M30 · Drawing editing | - |
| DC-383 | Compare membership order after adding a sheet | Project | Verification | Undecided | Medium | M31 · Automation and version history | - |
| DC-106 | Verify MCP setup and permissions | Project | Advanced | Undecided | Medium | M31 · Automation and version history | - |
| DC-107 | Switch active agent sessions | Project | Advanced | Desirable | Medium | M31 · Automation and version history | - |
| DC-108 | Navigate and capture via MCP | Project | Advanced | Desirable | Medium | M31 · Automation and version history | - |
| DC-409 | Inspect ERC details and filter findings via MCP | Project | Advanced | Desirable | Medium | M31 · Automation and version history | - |
| DC-109 | Query compiled designs and script actions | Project | Advanced | Post-1.0 | Large | M31 · Automation and version history | - |
| DC-111 | Verify agent-created symbols and pinouts | Project | Advanced | Undecided | Large | M31 · Automation and version history | - |
| DC-112 | Audit drawing automation | Project | Verification | Undecided | Large | M31 · Automation and version history | - |
| DC-113 | Persist job receipts | Project | Advanced | Desirable | Large | M31 · Automation and version history | - |
| DC-150 | Select individual Git paths | Project | Usability | Desirable | Large | M31 · Automation and version history | - |
| DC-095 | Qualify physical probe constraints | Manufacturing | Advanced | Post-1.0 | Large | M32 · Test and assembly | - |
| DC-096 | Check branch access and route probes | Manufacturing | Advanced | Post-1.0 | Large | M32 · Test and assembly | - |
| DC-097 | Export tester programs | Manufacturing | Specialized | Post-1.0 | Large | M32 · Test and assembly | - |
| DC-215 | Assign fabrication testpoints | Manufacturing | Advanced | Desirable | Large | M32 · Test and assembly | - |
| DC-012 | Model specialist board constructions | PCB | Specialized | Post-1.0 | Architectural | M33 · Advanced fabrication | - |
| DC-013 | Qualify HDI spans and impedance | PCB | Advanced | Post-1.0 | Architectural | M33 · Advanced fabrication | - |
| DC-078 | Edit rigid-flex regions | PCB | Specialized | Post-1.0 | Architectural | M33 · Advanced fabrication | - |
| DC-089 | Import via templates | PCB | Advanced | Desirable | Medium | M33 · Advanced fabrication | - |
| DC-448 | Author IPC-4761 via protection | PCB | Advanced | Desirable | Large | M33 · Advanced fabrication | - |
| DC-288 | Model die and bond wires | Rules | Specialized | Post-1.0 | Architectural | M33 · Advanced fabrication | - |
| DC-231 | Automate pad escape | PCB | Advanced | Post-1.0 | Large | M34 · Routing automation | - |
| DC-241 | Archive routing setup | PCB | Usability | Desirable | Small | M34 · Routing automation | - |
| DC-242 | Extend automatic route optimization | PCB | Advanced | Post-1.0 | Large | M34 · Routing automation | - |
| DC-244 | Configure routing passes | PCB | Advanced | Post-1.0 | Large | M34 · Routing automation | - |
| DC-245 | Optimize escaped subnet placement | PCB | Advanced | Post-1.0 | Large | M34 · Routing automation | - |
| DC-038 | Publish managed libraries | Library | Specialized | Post-1.0 | Architectural | M35 · Managed collaboration | - |
| DC-105 | Release to a managed workspace | Project | Specialized | Post-1.0 | Architectural | M35 · Managed collaboration | - |
| DC-110 | Review hosted revisions | Project | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-152 | Manage shared designs | Project | Specialized | Post-1.0 | Architectural | M35 · Managed collaboration | - |
| DC-158 | Apply managed part templates | Library | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-191 | Reuse managed symbol templates | Library | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-273 | Compare managed component revisions | Library | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-275 | Update database libraries | Library | Specialized | Post-1.0 | Architectural | M35 · Managed collaboration | - |
| DC-309 | Share snippet lifecycles | Schematic | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-345 | Track managed drawing formats | Drawings | Specialized | Post-1.0 | Large | M35 · Managed collaboration | - |
| DC-375 | Adopt controlled template changes | Drawings | Specialized | Post-1.0 | Large | M35 · Managed collaboration | DC-345 |
| DC-021 | Configure harness document defaults | Desktop | Specialized | Post-1.0 | Medium | M36 · System design | - |
| DC-022 | Configure multi-board defaults | Desktop | Specialized | Post-1.0 | Medium | M36 · System design | - |
| DC-344 | Select multiple source boards | Drawings | Specialized | Post-1.0 | Architectural | M36 · System design | - |
| DC-505 | Document line style definitions | Drawings | Advanced | Desirable | Medium | M30 · Drawing editing | - |
| DC-508 | Package a project and selected dependencies | Project | Advanced | Desirable | Large | M31 · Automation and version history | - |
| DC-509 | Reconcile ECAD and MCAD changes | Project | Specialized | Post-1.0 | Architectural | M35 · Managed collaboration | - |
| DC-511 | Revisit optional stacks beyond 64 foils | PCB | Specialized | Post-1.0 | Architectural | M33 · Advanced fabrication | - |
| DC-512 | Match 3D body routes and model controls | PCB | Advanced | Desirable | Large | M27 · Board mechanics | - |
| DC-513 | Match interactive component clearance rules | PCB | Advanced | Desirable | Large | M27 · Board mechanics | - |
| DC-514 | Filter component columns by values and operators | Library | Advanced | Desirable | Medium | M12 · Part discovery and replacement | - |
| DC-515 | Refresh managed definition templates and models | Library | Advanced | Desirable | Large | M12 · Part discovery and replacement | - |
| DC-516 | Extend variant columns, properties and reports | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-517 | Edit compiled fields and customize population markings | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-518 | Review model-changing alternates | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-519 | Define nested variant inheritance | Manufacturing | Specialized | Post-1.0 | Large | M25 · Release and variants | - |
| DC-520 | Share differential and composite physical rule sets | Rules | Advanced | Desirable | Large | M08 · Constraint transfer | - |
| DC-521 | Extend grouped rule families and checker settings | Rules | Advanced | Desirable | Large | M03 · Live board checks | - |
| DC-522 | Extend board health diagnostics and fixes | Rules | Advanced | Desirable | Large | M03 · Live board checks | - |
| DC-523 | Clarify route transition status | PCB | Usability | Desirable | Small | M07 · Interactive routing depth | - |
| DC-524 | Extend film and NC profiles | Manufacturing | Advanced | Desirable | Large | M24 · Board artwork and fabrication | - |
| DC-525 | Save and compare edited CAM data | Manufacturing | Advanced | Desirable | Large | M24 · Board artwork and fabrication | - |
| DC-526 | Extend CAM layer panel navigation | Manufacturing | Usability | Desirable | Medium | M24 · Board artwork and fabrication | - |
| DC-527 | Configure job validation policies and families | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-528 | Provision default jobs and parameterized copies | Manufacturing | Advanced | Desirable | Large | M25 · Release and variants | - |
| DC-529 | Accept legacy sheet metadata | Schematic | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-530 | Preserve net tie pad groups | PCB | Advanced | Desirable | Large | M21 · Migration | - |
| DC-531 | Reproduce stencil pad margins | Manufacturing | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-532 | Import custom paste arcs | Manufacturing | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-533 | Retain pad fabrication properties | PCB | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-534 | Handle filled logo contours | PCB | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-535 | Diagnose degenerate graphics | PCB | Advanced | Desirable | Medium | M21 · Migration | - |
| DC-536 | Convert literal copper in footprints | PCB | Advanced | Desirable | Large | M21 · Migration | - |
