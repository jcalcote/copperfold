# Q05 · Mask, legend, stencil and drill controls

[Contract](../specs/retro-q05-fabrication.md) · Linux x86-64 · 2026-12-22 · baseline 6e69c64.

Design review returned 216b5708. Major F3 direct and job comparison, F1/F4 default propagation and old data, F2 clipping tolerance. Minor missing ownership of adjacent goals. All addressed in approved cee6eea7 and DC-128–130 with DC-079.

## Baseline exercises

Project-owned Q04 transferred Power IO, six vias. Added a 2 mm mounting bore at (4,4) mm through MCP. Without mask_open both flags false, then [true,false], then omit on update. Saved and reopened top only. Source origin (10,40) in KiCad with Y inverted. A single NPTH at (14,36), B.Mask, transfers bottom only. Gerbonara read one 2 mm NPTH at (4,4). Bottom opened at radius 0.999 but closed at 1.001. At (33.5,10) transfers with front, both, neither and back tenting opened bottom, neither, both and top respectively. At (24.5,20) the top pad still exposes metal even when its via flash disappears.

F1 X11. Design → Mounting Holes… opens with both faces checked for a new hole. Picked existing row and observed focus on bore and bottom only. Checked Top and applied, escaped, saved. Attached export changed only top mask among plots and drills. Ctrl+Z and save restored all films and drills byte for byte. Report revisions changed as expected.

F3 X11. File → Fabrication Outputs → Gerber Files, origin (1,2) mm, metric 4:3. NC Drill inherited registration. Same destination refused as nonempty. Appended d, retried successfully. Outline starts (−1,−2), B.Mask flash and 2 mm NPTH both at (3,2). Opened fabrication.edaoutjob in Projects, double-clicked Gerber, entered same origin and applied. Double-clicked NC Drill and verified relative, metric 4:3. Both already linked to Folder Structure. Saved, F9 generated ten files, validation passed. Six Gerbers and two drill programs identical to direct exports.

F4. Baseline silently accepted a misspelled mask layer, duplicate front setting and conflicting duplicate solder_mask_margin. A missing .kicad_pro also reported success with its sibling PCB.

F1/F4. Removed the J1–F1 track on a separate transferred copy. Reopened the board, selected Bottom and Ctrl+W, started on J1 at (3,12), clicked (5,12), keypad multiply and click, finished at F1 and escaped. Attached MCP read top tented and bottom open on this seventh via. Selected Via from the overlapping track chooser. In Properties cleared Tent top and saved. From J1 ground placed another layer transition at (3,18.5) and escaped. It inherited top tented, bottom open. After desktop save and close, offline export flashed both masks at the first via and only bottom at the second. DRC returned no findings.

## Independent film measurements

Disposable derivations of [registration_reference](../../crates/eda-engine/examples/registration_reference.rs) with relative origin (0.254,−0.508) mm, metric 4:3. Gerbonara read a plated G85 slot from (−4.953,5.334) to (−4.191,5.334), cutter 0.508 mm. In a second control replaced the slotted land with a top rectangle, 2.286 × 1.524 mm and paste expansion −0.1016 mm. Mask retained original dimensions. Paste measured 2.083 × 1.321 mm centered at (−4.572,5.334), within 0.001 mm per edge. Bottom paste empty.

F2. Both overlays had 2.54 mm strokes crossing the left edge, the interior cutout and the right edge. Intersected ideal round-ended lines with the expected board minus void in Shapely, applied plot polarity to actual ink and compared both directions within 0.001 mm. No missing or excess area beyond tolerance on either face. Used 180 segments per quadrant for reference and uncut round end evaluation. The default 16 segments created a spurious deficit around the uncut caps.

## Implementation review and corrections

Candidate 71d30189. Reviewer independently measured the two cut faces and maximum cap deviation under 0.61 µm, compared a separate reduced stencil (2.032 × 1.016 to 1.778 × 0.762 mm), verified slivers, omitted flags, invalid diameter rollback and a registered rotated slot and hole. Two-unit registration tolerance accepted, three rejected. Major F4. Running the documented CLI from the project directory with a bare native filename failed while the same name with ./ worked. Fixed both overlay loads in 7ac72776. Reviewer repeated both with bare filenames, reopened and exported, compared source hashes and confirmed refusal on forced write failure and occupied destination. Mask films and drills matched the successful explicit-path control.

Architect repeated the four transfer combinations, wildcard and all malformed controls on 7ac72776. No bad destination created. Confirmed a saved zero-face bore and board reopen as false on both faces. These encode without fields 4 and 5, the same missing-field representation as old records. This checks decoding rather than an archived user file. X11 observations above on baseline exercise unchanged editor paths. Platform, hardware input and unexercised context alternatives remain unverified.

Final grouped gates on 7ac72776 (target/retro/q05A) passed. Pinned fmt, locked build and workspace tests (1165 passed, 20 ignored), all-target Clippy with warnings denied, Linux desktop and MCP smoke, parity, Windows GNU compile. Independent verify_registration decoded 36 combinations and detected ten negative controls. verify_outputs matched both stencil and mirrored legend and drill program at 0.001 mm.
