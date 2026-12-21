# R02d · Save and close review

0.1.0 reconstruction · 2026-12-21 · [plan](../plans/retro-0.1.0.md) · [contract](../specs/retro-02-save.md) · baseline fccbe68 · draft 3d017f13

## Design review

Public inventory, original screenshot and adjacent documentation linked under S1–5. Independent comparison requested before implementation.

The projects tree can already rename individual files. ActiveBOM and drawing contexts use a limited Save As route and independent designs have their own chooser. R02c restored ownership and coordinated draft review. Test actual bytes and session ownership through all these routes. The existing mixed close dialog groups by project and uses checkboxes. The reference screenshot shows collapsible categories, path and decision columns, selection, counts and mass actions.

## Fixtures

Two identical routed project copies, a seven-type project, independent sheets, an empty manifest, free schematic files, the original tagged routed fixture and a routed job with a required Copy Files input. Use scratch copies, isolate user settings and stage paths only inside disposable Git projects during Git verification.

| ID | Severity | Counterexample | Response in 46f95773 |
| --- | --- | --- | --- |
| D1 S4/S5 | Blocking | Two manifests in one folder could share recovery and history. Attached clients could silently follow a rename. | Distinct folders, explicit handoff, stale writer and group failure scenarios. |
| D2 S5 | Major | Ordinary tree rename cannot fork one instance of a reused child. | Three documented scopes assigned to required R07a. |
| D3 S1/S3 | Major | Both first-save tutorials use a stem without extension. Same-path, alternate format and history behavior unspecified. | Replay tutorials, native limitations, publication and backup identity checks. |
| D4 S1–3 | Major | Cannot discard a dirty library pair, and inspecting dirty IDs alone misses historical Save calls. | Paired decisions and actual MCP saves, optional revision and legacy checks. |
| D5 S1–2 | Major | Hidden category members could be lost, modal decisions could execute too soon. | Expand closure routes, settings, category scope and cancel checks. |
| D6 S5 | Minor | Rename alternate route, filename and logical title conflated. | Direct and History & Version Control paths, extension and Git case checks. |

Initial review rejected 3d017f13 after comparing public saving, opening, Projects, hierarchy, tutorials, preferences, shortcuts and screenshots linked in S1–5 and D1–6. The reviewer did not exercise native dialogs or assess hosted synchronization, recovery or migration implementation.

Independent recheck approved D1–6 at 46f95773ea089ee06d14f2920e7eda16d2877c8d against fccbe68 for A. Exercise null and malformed revisions as well as stale and wrong owner, selective library refusal and successful complete paired save. Required R07a listed in plan and PRJ-007. Recheck B–D separately against their baselines.

## A · selective save and close

First desktop build on isolated Linux X11. Launched Review.edagroup with Left, Right and seven-document Septet. The two routed copies share IDs. Two attached MCP processes changed J1, its board designator and project parameters. Inspected tools/list including the 105 historical names. For both save commands null, string and incomplete revisions returned InvalidArguments. Wrong owner and stale sequence returned StaleRevision. Unknown document failed. Compared hashes on both projects and dirty IDs after refusal. Saved only schematic, then complete owner. Verified both old no-revision calls and current-revision calls. Only the addressed file changed on selective save, only its owner on Save All.

OS close with six edits listed two projects, two sheets and two boards. Ctrl-selected PCB entries, context Don't Save, Save None. Six dirty documents remained through MCP until confirmation. Save All in the dialog then Cancel retained edits. Requested name/path/decision columns as in reference. Left Source Documents context Save All saved only the open sheet, leaving its unopened board and manifest dirty. Opened board and filtered tree by edasch. Category Close All included the hidden open board. Late client update invalidated Save None → OK without closing or losing work. Retry saved and closed Left sheet and board. Left manifest and all three Right edits remained dirty. Quick Access Save All then exit.

Repeated the two first-save tutorials in Empty/Bare. Project → Add New to Project → Schematic, tree context Save As, entered Multivibrator in the project directory. Confirmed linked publication. Project context Save Project left other file hashes unchanged. Added PCB and used Save As with the same stem. An attached client changed board size to 74 × 51 mm. Context Save changed only the PCB hash. Fresh process reopened both Multivibrator members, board extents 29133858 × 20078740 internal units, clean.

Second build, Confirm Save on OS close. Clicking the left edge of one PCB row and Shift-clicking the other, then context Don't Save, changed counts to four saves and two discards. OK changed only the two manifests and two schematics out of twelve hashed files. Both projects reopened clean with distinct edited J1 values. The new name and path cells intercepted clicks over the text. Returned for correction.

Retested the hit targets in a fresh Linux build. Click over the first PCB filename, Shift-click inside the second path, right-click over the first filename. Both highlighted. Don't Save and OK again changed only the two sheets and two manifests. A client received SessionUnavailable during close. Both fresh sessions then reported no dirty documents and their respective fifth J1 edits.

Sixth edits. Save on Left's modified document tab changed only that sheet. Ctrl+Alt+S and Ctrl+Shift+F4 on Right left the tab and edits in place. Editor toolbar Save then changed only Right's sheet. OS close showed the other four edits. Save None followed by Esc retained both manifests and boards as dirty. File → Save All cleared those four and allowed exit.

### Independent implementation review of A

Rejected 4050910f. Fourteen group tests and two concurrent routed MCP sessions passed, including stale and foreign revisions and independent reopen. No independent native desktop exercise. The reviewer reproduced two blockers in separate deterministic harnesses.

- A1 S1/S2/D4. Failed write after only one linked library reached disk. Save None on tab close cleared both dirty IDs and prevented retry. Exit left an interrupted save. Check journal under the owner lock at retirement and discard as well as during save.
- A2 S2/D5. With a dirty schematic marked for discard and a constraint editor marked for saving, a client changed the schematic after the initial check. A refresh during constraint apply accepted the later revision. Exit lost the late edit. Verify the reviewed revision through each operation.

The first gate exposed an egui test harness failure dropping unapplied textures. The second picked up a review-only failing reproduction from a shared Cargo target directory. Rebuild the repository binaries and repeat the entire gate on the corrections.

Architect retest of A1 on ac24afb6. Used a fresh routed copy with schematic under Sheets/ and the project in its parent. Changed J1 and a parameter over MCP. Placed a regular file at the scratch project's .eda/history. Quick Access Save All changed only the schematic hash. The journal remained. On window close, Save None → OK was refused and the window stayed open. Both dirty IDs and the edited J1 remained available to the attached process. Moved the obstruction aside and selected Save All → OK in the same dialog. The window closed. The manifest changed, the already-written schematic hash stayed identical, the journal retired and a new process reported ActualRetry with no dirty IDs.

A3 S1. During that exercise the status notice correctly showed saved and unsaved paths, then listed both as unsaved in its summary. Requested separate language for files still participating in a retry.

A1–3 independently fixed on fc4f09fe. Twenty-two isolated checks included original tab and exit failures, retained library pair, successful retry and reopen, LATE before applying a draft, immediately before guard and after returned guard revision. All stale exits refused. Independent A3 assertions and Linux desktop repetition on a separate project distinguished the saved sheet from the pending retry list. Quick Access retry then reopen returned SecondTry clean. Workspace tests 935 passed, 20 ignored. Smoke, lint, format, locked build, dashboard and Windows GNU check passed.

A4 S2 minor. Inserting LATE immediately after SetRoutingPolicy but before refresh refused exit. Saving on renewed review required a second explicit Refresh of the already-applied draft. The reviewer exercised the Refresh handler and verified both edits survived. Requested direct retry with renewed consent.

A4 fixed in 38f42445. Independent isolated review reran 25 checks including both original blockers, feedback assertions, consent and a new conflict. Re-review and Save persisted both changes without Refresh. A genuinely different rule blocked publication and kept both local drafts, the client's edit and the original files. These interleavings were exercised through editor handlers. Native gesture timing, macOS and Windows remain unverified.

Final A gates on Linux 2026-12-21. Formatting, locked workspace build, all-target Clippy with warnings denied, locked workspace tests (937 passed, 20 ignored), desktop smoke with routed DRC and reopen, MCP smoke including routing and dependencies, 121-workflow parity check and Windows GNU compile check passed. Interaction evidence above is limited to the exercised entries. Native Alt+F4 and unexercised alternates remain unverified for integrated retest.
