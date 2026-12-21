# R01d2b · Local PCB default review

0.1.0 retrospective · 2026-12-21 · [plan](../plans/retro-0.1.0.md) · [contract](../specs/retro-01-pcb-default.md) · baseline 47f673f

## Design review

Independent r01d2b_design requested changes to a69f96e. Public sources, tutorial and screenshots dated 2026-12-21 in contract. PCB menu evidence establishes access. Exact inheritance remains a Copperfold choice. No Workspace or live comparison.

| Finding | Decision and independent recheck |
| --- | --- |
| D01 blocking P3/P5 | A slot removes material, a pour exclusion does not. Require both substrate cuts and separate layer-aware restrictions. Verify Gerber, drill and DRC controls. |
| D02 major P3/P5 | Rule copy via configured empty board documented separately. Disclose source rule exclusions even without copper. Test conflicting clearances. |
| D03 major P4/P5 | Valid old layer references can still omit both new inner layers. Apply existing job migration semantics and test discard, failure and incomplete release. |
| D04 minor P1/P2/P5 | Exercise parent interactions including context Replace and first-save cancel. Retain destination units, grid and origin. Implicit stack retains destination mechanical thickness override for 3D, default 1600 µm. |

All four fixed on recheck. Approved 8cfc098271423c055cabbad0542c47cdf48c9dd9. Additional case for destination override assigned. Implementer r01d2b_implement.

## Baseline checks

Before changing code imported disposable fixtures/kicad_rules/Dual.kicad_pro. One matching group, three occurrences, two components, two tracks, one via, two polygons, one arc, two keepouts. Report includes estimated missing stackup and unsupported pair scope. Compare again with both defaults enabled. Prepared disposable Power IO with 17 components, 35 tracks, asymmetric six-vertex outline, four layers, mechanical hole with one mask opening, slot, cutout, inner keepout and asymmetric via tenting.

## Linux pilot · 2026-12-21

- P1/P2 interaction. With the reviewed schematic still active, startup Preferences → Data Management → Templates → Defaults → Add → From File → PCB via GTK. Preview listed 111.76 × 73.66 mm, six vertices, four layer names and keys, asymmetric tenting, one hole, two cuts, one keepout, source population and omitted policies. Missing separator glyph reported to implementer. Confirm default → OK, restarted on a Sheet1 project with an existing saved two-foil campaign. Right-click project → Add New to Project → PCB opened editable PCB1 with four tabs and marked campaign dirty. Ctrl+S described job migration. Canceled, compared all five disk hashes, Ctrl+S → Multivibrator → Enter → Ctrl+S.
- P3/P4 design. CLI attached to dirty desktop at revision 1. Closed and reloaded separately. Verified exact native coordinates, stack, mask, tenting, primitive restrictions and fresh board, PCB, mounting and primitive IDs. No components, nets, tracks, vias or pads. DRC returned no findings. Campaign expanded to include both inner layers. Exported stackup.csv showed Data return on L2 and dielectric thicknesses 487/487/486 µm. Four copper plots. Board Gerber retained negative minimum (-10.16, -7.62) mm, step profile, slot contour and separate rectangular cutout. Single NPTH hit 2.540 mm at (73.66, 17.78) mm, corresponding top-only mask flash, no duplicated drill. Original file hashes unchanged.
- P5 KiCad. Repeated disposable Dual CLI import with both preferences active. Report byte-identical. Reopened both, equal four-vertex outline, four-layer stack, track/via/polygon counts. Three primitives and one fixed copper feature. KiCad support for actual project data remains independent of local creation preferences. No KiCad preference migration tested.
- P2/P5. Separate disposable Power IO with intentional PCB and job absence. File → New → PCB, switched back to schematic, Design → Update PCB Document PCB1.edapcb, Validate and Execute. 24 done, zero pending/skipped. Dragged J3 onto the board and observed Ctrl+Z and Ctrl+Y reverse and restore placement. Ctrl+S → Enter. After close/reopen 17 components, seven nets, J3 at (13960600, 11023600) native units and ECO rows empty. No output job added.
- P1. Reopened editor Preferences, right-click PCB default → Replace, selected the imported Dual PCB. Summary showed 30 × 20 mm, four layers and two excluded pours. Confirmed then canceled Preferences. Original was still active. Revoke, Apply, Cancel retained registration and schematic choice, cleared only the PCB default.
- Restart after Revoke showed registered source without My Default. Used Defaults context Add → From File → PCB and picker to restore. Reran creation via Project → Add New to Project → PCB in a second project with saved Campaign. Save As showed the four selected copper files. CON failed visibly with no new board on disk. Retried FourFoils and exported after independent reopen. All Gerbers, NC drill, drill report and stackup identical between the two projects. DRC and manifest metadata contained different session and document IDs.

## Implementation review

r01d2b_review · first diff e52c370d81e110bdffb13aad7de578e623574106 (apps, crates and layer-stack.md). Changes requested.

- I01 major P4/P5. Reviewer saved top-only Fab, duplicated as Unrelated without saving then added a four-layer board. Saving only that board committed the unaffected job too. Require destination ownership and selective save.
- I02 minor P4. Discard only the migrated job and generic advice mentions a selection unavailable in that dialog. Require an actionable recovery route.
- I03 integrated. Linux workspace failed at templates.rs picker.ready immediately after releasing a lock. 14 parallel reruns and 25 traced reruns passed. Git children create a window for inheriting descriptors before exec. Isolated fork and descriptor test reproduced continued contention after closing a parent handle and immediate availability on explicit unlock. This explains a possible mechanism, not a confirmed trace of the original failure.

Independent probes additionally verified Multi restrictions on four foils, rejection of coupled relief and exact Dual native round trip. Explicit ProjectLock unlock on scope exit passed the Unix duplicate-descriptor check and reviewer repeated the 14 template checks 20 times on 12 threads. These tests verify lock lifetime without timing assumptions.

## Acceptance

Fixed I01/I02. Independent reviewer approved e19f5ce919cd9e55a8d0417ef2719a71457a078d. 32 targeted tests and eight probes passed. Board-only save left Unrelated dirty and Fabrication on disk. Adding and removing inner layers updated save coupling, standalone discard explained the recovery path and combined discard restored the original. I03 lock lifetime corrected and retested above. The private EditorDocuments response carries the coupled job ID. Restart older session hosts before using the updated desktop.

Architect repeated the Project menu add on the corrected build. Ctrl+S showed both new inner layers. After saving and reopening, all Gerber, NC drill, drill report and stack files matched the earlier export byte for byte. Full locked workspace build, tests (787 passed and 20 ignored), all-target Clippy with warnings denied, fmt, desktop and MCP smoke, parity and Windows GNU check passed. Linux X11 only. Windows and macOS runtime, alternate picker implementations and live Altium behavior unverified.
