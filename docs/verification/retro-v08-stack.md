# V08 · Stack and via spans

2026-12-22 · [Contract](../specs/retro-v08-stack.md) · [Plan](../plans/retro-0.5.0.md). Linux. Separate routed Power IO copies.

## Earlier baseline on fc55b97

Stdio MCP with native reopen. Four foils retained 35 tracks and clean DRC. Microvia at (7,5.5) mm had mask 5. Independent Gerbonara reads found 1.0 and 0.65 mm flashes on L1 and L2, absent on L3 and L4. One 0.3 mm L1–L2 hit, 19 separate plated hits. GND plane increased L3 plot geometry with clean DRC. This alone does not qualify the isolation or connectivity of that plane.

Six foils with unused mechanical L2–4 and L3–5 definitions had no DRC complaints. With both placed, one unrouted finding and three lamination findings. Separate span drill files and a plated file. Reopened masks 28 and 56.

Repeated on f968576. Same foil and drill measurements. The standalone microvia produces an expected DRC_UNROUTED before routing. Invalid count 65, duplicate layer identity and case/space-equivalent names refused.

A 64-foil stack yielded 64 copper files, 35 tracks and clean DRC. Independent union of the four-foil L3 plane Gerber found the principal area spanning (0.25,0.25) to (49.75,29.75) mm. J1 GND at (3,14.54) joined that area. VIN12 at (3,12) was a separate island with a measured 0.200 mm gap.

L2 blocker. On the four-layer copy with a placed microvia, either removing the type or changing it to mechanical using pcb_set_stack moved the hit from micro-L1-L2.drl to plated-L1-L2.drl without review. Undo restored all PCB fields except revision. A 300 µm land equal to bore and a reorder breaking adjacency refused atomically.

## Independent design review

Returned 59f93bab. Blocking L2/L3 change of drill technology confirmed. L1 insertion and guarded removal, L2 type recovery, mirror and direction, L3 routing layer commands, transition choices and retained clicks, L4 plane entry and measured geometry, L5 repeated warnings and repair distinctions incorporated. The [amendments](../specs/retro-v08-stack.md) distinguish workflows owned by V09 and V13 from adjacent capabilities. Public documentation only.
Independent design recheck approved 7e042b8a.

## Linux X11 and interchange controls on f968576

From the PCB opened Design → Layer Stack Manager → Presets → 4 Layers. Ctrl+Q three times switched mil to mm. A review row appeared when construction thickness diverged from 1.600 mm. With 0.035 mm foil, three 0.200 mm gaps, Dk 4.2, 200 µm width and 100 mm length, the Impedance tab showed 66.62 Ω and 544.5 ps on the outside, 42.28 Ω and 683.6 ps inside. Increasing length to 200 mm doubled unrounded delay. Independent calculation used natural logs, Dk effective 2.665 and 4.2 and the speed of light in mm/ps. At 0.201 mm middle gap both inner estimates remained, at 0.202 mm both reported asymmetric spacing outside estimate. Ctrl+F4 → Save None → OK returned to the two-layer board, revision 0.

On independent L3 plane output a 4 × 3 cutout and 3 × 2 keepout removed initially solid metal with nearest gap 0.249 and 0.199 mm respectively at plot resolution. No DRC findings. Renaming the foil left the plotted union unchanged. Disposable KiCad Dual extended with the repository stack test input read back copper 35/18/18/35 µm, 200/1094/200 gaps, 12/15 masks and mechanical L1–2 tented both sides after moving the source directory.

## Candidate 9c0e16de · returned

- L1. Linux X11, layer tab context → Layer Stack Manager, right-click L2 → Insert Layer Below → Plane → GND. Ctrl+Z then Ctrl+Y restored the insertion between Foil 2 and Foil 3. Layer Down moved the new plane below Foil 3. Ctrl+S transferred the draft. Attached read confirmed five foils, stable inner_1 and inner_2, plane on inner_3 at L4, original micro span, 35 tracks, clean DRC. Saved the PCB and confirmed the remaining job on exit. Fresh read matched.
- L2. On a different four-layer stack, Properties → Stack Symmetry identified an outer gap mismatch. Mirror top half down then Via Types → Micro 1:2 → Properties → Mirror produced a separate L3–4 laser pair with the 650 µm override on L3. The Mirror action disabled for this pair afterward. Ctrl+S and Save All. Reopened PCB data matched attached read. Pair numbering shows physical positions only.
- L3. Ctrl+W from Foil 2, J1 VIN12. Ctrl+L listed four numbered signals. While still over the through start, changing foil switched directly. Shift+V offered a 1.0/0.3 mm preset but displayed 0.999998 mm. After a click, keypad minus floated Micro 1:2. Row 8 offered through or micro and Esc closed that choice. Row 6 cycled and returned. Two Backspaces restored 36 tracks/eight vias then 35/eight with clean DRC. Toggled look-ahead off with 1. Clicked (7,5.5), keypad minus, clicked the via then (10,5.5), Enter and Esc. Attached read showed a gold inner run then red top run, 37 tracks, nine vias and the deliberate antenna. Ctrl+Z removed the final run only, Ctrl+Y restored it. Saved and reopened state equal. Independent drill read measured one 0.300 mm L1–2 micro hit at the intended coordinates plus 19 plated hits. Land flashes matched the earlier MCP witness on all four plots.
- L4. Activated Reference (L3), double-clicked copper and chose +5V in Split Plane → Connect to Net. Cancel kept GND and revision zero. Repeated with OK. Attached read confirmed +5V, revision one, clean DRC. Undo restored GND. Shift+S isolated the green plane, 3 showed the substrate with the physical opening, 2 returned to artwork.
- L5. MCP repeatedly placed L2–4, L3–5, L2–4. Two span warnings and one conflict referenced respectively the correct pair of IDs, singleton and all three. JSON report messages matched reads. Separate controls covered disjoint reversed pairs, opposite alignments, odd counts, shared endpoints and excluded lasers. Explicitly changed two conflicting spans to L2–5 and L2–3. Undo restored a finding, Redo cleared it. Removing obsolete definitions then reopening retained masks 60 and 12. Drill reads measured one hit per named pair plus 19 through.

Independent review returned L1 (Top and Bottom subset lost after 4→2→4), L2/L3 (undersized inner annulus, implicit through, single-point transition and destination net rule bypass). Grouped with the via size readout.

## Corrections · 34021ab1aabeac64402fc2c763c837af5b7554c5

Independent retest approved. Minimum ring 100 µm, 300 µm hole, 320 µm inner land or 350 µm default through land. Manual and interactive refusals, reassignment against the new net's limits and mixed technology overrides passed. Checked both active and inactive job shrink, undo, redo, native reopen and reordered expansion. Explicit selections stayed narrow and a complete active job followed order. Locked drills, plane probes and lamination grouping passed.

Replayed stdio and CAM with the corrected binary. Rejected both technology changes, land change, stale update, missing type and broken adjacency without revision or copper/drill changes. A rename survived Undo/Redo and reopen with identical drill and copper files. Rejected the three undersized annulus cases in a separate CLI run and accepted a 650 µm control. Top and Bottom only selection on four layers remained exactly two copper files at two foils and after closing, reopening and expanding. Repeated plane/exclusions, KiCad, 64 foil output, 65 refusal, lamination and repaired drill checks.

X11 on the six-foil conflict control showed three yellow Via Types findings. Removed the L2–4 definition and tried Ctrl+S. The editor identified the affected via and suggested restoring the definition. The original three warnings remained. Attached read still had both spans, ten vias and revision zero. Tools → Create Via Types from Used Vias requested restoration of the edited span. This is different from recovery of an already unmatched legacy hole. Ctrl+Z recovered the draft. Num Lock on, keypad 3 selected Foil 3. Shift+V showed a 1 / 0.3 preset.

v08A full run returned a regression after fmt, build and lint passed. Discarding a new PCB with saved inactive jobs restored the foil set but displaced Bottom Copper after the non-copper entries in an existing job.

67c58d54 fixed regular-order rollback and passed the focused PCB defaults checks and integration replay. The independent reviewer reproduced order drift on active and inactive jobs with Bottom Copper before Top Copper. a7835807 fixed direct discard but a second stack change before discard bypassed restoration. Kept these under L1.

Additional Linux X11 checks. Reopened mirrored four-foil project, right-click L2 and insert signal below. Two symmetric inner foils appeared. Ctrl+S transferred six foils in order Top, inner_1, inner_4, inner_3, inner_2, Bottom with both external laser definitions intact and clean DRC. Route → Interactive Routing at J1, 4 changed the size source to Rule Minimum. Ctrl+Shift+wheel moved among signal tabs. In Xvfb, XTest button 5 press and release each delivered a wheel step (verified separately). Physical wheel detent count unverified. Keypad minus advanced one foil in reverse.

A separate required-field probe demoted Board/Data 40.10 on six foils, Vias/Data 45.6 on two and six foils and 45.14 on an imported Dual variant with both hole processes on L1–2. The baseline reader accepted all three downgraded markers. The two-layer fixture omits 40.10 legitimately.

7afc82b8 added draft history coverage for repeated migrations and explicit subset edits. The implementer's 27 targeted checks passed. Repeated the independent MCP and CAM suite. All three required-field downgrades rejected, including the mixed-process override. Dual imported from a separate source and reopened independently. Gerbonara read one plated hit at (18,9) mm with diameter 0.30 mm and one laser hit at (20,9) with diameter 0.15 mm on the same foil pair. The small variant produced DRC_MIN_HOLE_SIZE and DRC_ROUTING_VIA_STYLE as expected. These are intentionally adverse inputs. No physical fabrication, depth measurement in 3D, native Windows/macOS gestures or additional hardware key variants were exercised.

Independent retest approved 7afc82b84eac9c97a7c5c7edadcde80d2bfa1c48. Active and inactive jobs recovered exact order on expansion, shrink, reorder, Undo and Redo. Unsaved names, edits and subsets persisted. Undo of a manual plot choice recovered automatic restoration and Redo retained the choice. The reviewer independently rejected downgraded markers, missing spans and both process mutations, reopened implicit two-layer Power IO and repeated ring, locked via, plane, lamination and job controls.

v08B passed on that candidate. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,357 tests passed and 33 ignored, MCP and desktop smoke, parity generation, Windows GNU cross-check and all 84 paired rule probes. Local logs under target/retro/v08B.
