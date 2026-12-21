# R02b3b · Free editing

Baseline 241be08 · [contract](../specs/retro-02-edit-files.md) · 2026-12-21 · E1–4.

## Baseline and independent design review

At 241be08 the integrated reader can inspect loose geometry, switch among sheets and identify unresolved model references. The free editor has no write gestures. The v0.1.0 executable had no separate editor for loose geometry. Saving was tied to a project. Architect verified both proposed fixtures directly with the engine methods in the contract. No installed Altium, foreign files or changes in project examples. Review requested on 726d1686.

The reviewer required changes on 726d1686. Architect checked wire chapter lines 409–414, PCB interactive routing lines 625–633, saving lines 29–58 and host launch, current editor leases, CFB unknown preservation and history policy. Reviewed public reference links dated in contract. No specific end-to-end free editing tutorial established.

| Finding | Severity | Amendment cf12438b |
| --- | --- | --- |
| E1/E3 Desktop-only guard misses background writer | Blocking | Explicit host ordering, aliases, handoff and replacement tests |
| E1/E4 Reviewed discard can precede failed second prompt or load | Blocking | Staged decisions, fallback refusal and single-document recovery |
| E3 Same-ID backups collide and sync can fail after rename | Blocking | Isolated histories, durability and exact retry checks |
| E2 Unclear pickup and conflict rules | Major | Exact geometry, cancellation, locks, rule source, named R06/R11 gestures |
| E3/E4 Save targeting and unnamed source | Major | Active vs focused Save, first Save As, group boundaries and E6 first publication |
| E5/E6 cross-project placement | Follow-up | Deferred until separate required review with L6 reconciliation |

Independent design recheck approved cf12438bccd92407e45f817ba1a556a2b93924d3 for E1–4. E5–6 needs its own review.

## Implementation review and corrections

Initial staged a1a3bd3d. Independent implementation reviewer approved 5edef5b3 after reproducing and retesting three major issues on isolated Linux X11.

| Requirement | Finding | Status |
| --- | --- | --- |
| E2 major | Undo on another legacy sheet left stale geometry on Sheet1 while clearing dirty state | Fixed. Both reviewer and architect returned to Sheet1 and inspected the original x=1500 mil. |
| E3 major | Ctrl+Shift+S published and Ctrl+Shift+Z stepped backward | Fixed. Reviewer repeated both modified shortcuts with no save or Undo. |
| E1/E3 major | Save As via an inactive tab could publish while Place Wire blocked switching to the replacement | Fixed. Reviewer repeated blocked command and then Escape and successful Save As. Activated new file, original bytes matched, revision 1 and x=16338550 native. |
| E2 architect | Selection changed property and tree widths, shifting the wire under the pointer | Fixed. Immediate second drag passed in both layouts. |
| E4 architect | Yes/No instructions disagreed with GTK Save and Discard labels | Fixed. Observed matching GTK buttons. |

## Integrated Linux X11 checks · 2026-12-21

Disposable native sheets generated with the v0.1 journey engine's current empty-project helper. Each independent geometry fixture has an Archive/Note stream. The separate verifier reads native bytes and checks that stream, document UUID, revision and vertices. No user work or supplier data.

- File Open by Ctrl+O and GTK picker, then mixed drop with same-name and same-ID siblings. The source sheet's 19.685 mil grid produced x=15944850 native. Explicit 10 mil fixture hit x=16000000. Undo/redo, File → Save Copy As without extension kept the original dirty at revision 0, x=1500 mil on disk. Save As selected the newly named clean file. Both new copies decoded at revision 1 with endpoints fixed, x=1600 mil on both middle vertices.
- Dropped independent PCB, dragged unselected horizontal segment, Ctrl+S. Decode returned (300,400), (650,750), (1100,750), (1450,400) mil and revision 1. Attached Power IO edit changed J1 to TestDraft. A second free slide and a schematic edit coincided with that unsaved project edit. OS close refused before losing any edits. Undo of the slide and Ctrl+S on the schematic left PCB revision 1 unchanged and advanced the free sheet to revision 2. MCP saw the same project session and J1 draft. Project Undo restored 12V INPUT and clean state. All 22 input hashes matched.
- With a background MCP host open, an independent inspection tab coexisted with project Save All to x=1700 mil. Reverse order exercised a manifest arriving after a free drag. The MCP host failed to start with the conflicting path identified. Direct Save warned of new membership. Save As rescued x=1600 mil at revision 1, leaving the member at x=1500 mil revision 0. The project could then open via MCP. Ctrl+Z, Ctrl+F4, Escape and Ctrl+Y recovered the clean editor.
- Repeated selection and immediate same-position drag after fixing panel widths, both alone and with Power IO. No lateral jump. In the two-sheet fixture moved Sheet1 to x=16535400 native, switched to Other circuit, Ctrl+Z, returned to Sheet1 and read x=15000000 for both interior vertices in Properties. Ctrl+Y restored the dirty edit. GTK Close now identifies Save, Discard and Cancel without referring to different labels.
- OS exit with Extra and Multi dirty. Discard Extra then Cancel Multi retained both dirty editors. Replaced Multi on disk and retried Save then Save. Extra published at revision 1 with its original optional field 6060 (sixteen 0x05 bytes) and Archive/Note intact. Multi remained dirty and the external replacement matched byte for byte. Discarded only this temporary Multi edit on the next exit.

- Six same-ID files A–F, five dirty at once. Inactive tab Save A left E active, tree context Save B, Projects Save C, clean toolbar Save, then toolbar Save All. Decoded x=1760, 1700, 1650, 1600, 1550 mil respectively, all revision 1. Read-only F stayed at revision 0 and x=1500. Independent reviewer also exercised filtered Close All with a hidden dirty editor, search-field shortcut isolation, overwrite refusal and a competing process.
- Engine and desktop tests cover T branches with labels, obstacles, locks, cancelled and motionless releases, optional fields and records, isolated pruning and injected sync failure. Actual disk sync failure was not induced. Mixed dirty workspace Save All and exit require individual resolution pending R02d. R06 and R11 retain the unsupported whole-wire, vertex and advanced slide gestures. Grouped tabs, native Windows and macOS, case-only aliases on insensitive filesystems and every alternate menu route remain unverified.

## Integrated gates

The parallel workspace gate failed on symbol_library_legacy_and_hidden_pins with an unexpected busy file. Added explicit unlock on last reservation drop. A duplicate OS descriptor can survive an editor while a child process starts. The new regression keeps duplicate descriptors alive across clone, replacement, contention, release and promotion. Independent reviewer approved 7be3d2ae after 32 parallel library repetitions, 22 affected desktop tests and the full binary and session suites. Linux formatting, locked workspace build, all-target Clippy with warnings denied, locked tests (878 passed, 20 ignored), desktop and MCP smoke, parity and Windows GNU compile checks passed. No new PCB primitive or import semantic.
