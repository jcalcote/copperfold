# R02c · Project groups review

2026-12-21 · [contract](../specs/retro-02-groups.md) · base 02cacab · draft b12bdea5

## Design review

Independent review approved af5e1de4 on 02cacab after rechecking D1–6. Group rename and category Close All remain mandatory in R02d.

| Severity | ID | Counterexample | Amendment af5e1de4 |
| --- | --- | --- | --- |
| Major | G2/G4 | Group startup and document restoration conflated. | D1 independent options, four combinations and Ctrl |
| Blocking | G2/G5 | Reopening after saving loads stale membership or document data. | D2 revalidate after saves and preserve on failure |
| Major | G5 | Window close scopes and free tabs unclear. | D3 close commands and local replacement policy |
| Major | G1/G2/G6 | Panel Save or drag could act on the wrong owner. | D4 specific disk and dirty checks |
| Blocking | G6 | Old placement fallback conflicts with last active schematic across owners. | D5 E6 precedence and terminal checks |
| Major | G3/G4 | Mixed picker and drop semantics ambiguous. | D6 explicit precedence and history |

## Fixtures

Separate Left and Right copies of routed Power IO with identical project ID, document IDs and J1 component ID, plus a seven-document set, empty project, independent multi-sheet set and free sheets. Capture SHA-256 baselines and exercise two attached clients by explicit path under isolated desktop settings.

The independent reviewer approved af5e1de42abd073c5be1de2d63a452771b752f3e after rechecking all six findings. Group Rename and category Close All remain in R02d. Transfer and placement must fail safely until C.

### A · first Linux desktop pass

- Launched Left/Power, changed J1 via MCP, dropped Right/Power, changed J1 through a second explicit client. Both projects and document IDs and J1 IDs identical, session IDs distinct. Ctrl+S cleared Left only. Clicking the inactive Right open row revealed RightEdit on the canvas. Ctrl+Tab returned to Left.
- Ctrl+Alt+O → All Projects. Ctrl-selected the two boards. Both opened and the title indicated Right, the last selected owner. Dropped Alpha, Septet project and Beta in a batch. Window listed two schematic copies, two boards, the new owner's first sheet and both independent files, with Beta active.
- Window → Close All. Changed inactive Left through MCP during review. Don't Save All then OK refused stale decisions and retained both edits. Retry via Window → Close Documents, unchecked Left. Left reverted to LeftEdit, Right saved RightEdit. All owners remained, selecting Left activated it with no documents open.
- Ctrl+Alt+O → All Projects, Shift-click range of eleven. Last PCB library in Septet activated. Ctrl+Tab wrapped to Left's SCH library. Edited both schematics through MCP, Quick Access Save All, OS close. Fresh sessions returned LeftAll and RightAll, clean. The active-project marker had a missing glyph and full absolute paths made tabs excessively wide. Requested corrections.

Second desktop launch, mixed drop of Right sheet before Left and Right manifests plus separate Beta. Each project had one live tab and Beta appeared separately. Labels showed Left/Power and Right/Power with a readable active marker. Right-click inactive Right → Project Options did not present options until the user manually activated Right. Returned to implementer. Right-click inactive Right → Close Project removed only Right's tab, retaining Left and Beta.

Build 3 retest. Inactive Right → Project Options opened immediately on the correct owner. Window listed short distinct labels. Window → Close All returned to blank Project Group 1. Focus and labels fixed in architect walkthrough.

Tried to drop a third manifest held by a background MCP owner. Desktop refused with the owner conflict in the status area. The original session still returned the edited J1 value Attached at sequence 1 and its one dirty sheet. This is distinct from attaching MCP clients to the two desktop-owned sessions above.

Initial gate run on staged 43a25c64. Workspace format, locked build, all-target Clippy with warnings denied, 909 tests passed and 20 ignored, MCP and desktop smoke, parity generation and Windows GNU compile check passed. No native Windows or macOS exercise.

D4 supplemental check. Edited both manifest parameters and both J1 values through MCP. Clicked Right project caption while Left sheet was active. Panel Save wrote RightCheck into only Right's manifest. Ctrl+S then cleared only Left's sheet. Each client's dirty document list contained precisely the other change. Save All completed before exit.

### A · independent implementation review

Rejected staged 43a25c64 despite the passing suite. Returned to implementation.

| ID | Severity | Reproduction |
| --- | --- | --- |
| A1 G5 | Blocking | Empty project, add unsaved sheet and board, Close All of Same Editor on sheet, decline sheet. Both drafts disappeared. |
| A2 G1/G3 | Major | With Right active, focus Left title, double click open Left sheet via Project Documents. Panel Save left that sheet dirty. |
| A3 G1 | Major | First right click on inactive open document changed owner and lost the context menu. |
| A4 G1/G5 | Major | Save inactive tab with invalid Save All intent. Error was visible only upon later activation. |
| A5 G3 | Major | Batch with corrupt Cancel.edaproj suppressed subsequent valid paths as if canceled. |
| A6 G5 | Major | Disconnected secondary with other owners could prevent group closure. |

A1 architect X11 retest. Added a new schematic and PCB to Bare, invoked Close All of Same Editor on the schematic tab. Review covered PCB1, project settings and Sheet1. Declining just Sheet1 refused the mixed decision and kept both dirty tabs with only the original manifest on disk. Retry accepting all wrote both named documents and libraries, left the board open and closed only the sheet tab.

Recheck db5962ba. Architect X11. A2 reselected Left via Ctrl+Alt+O double click and verified panel Save cleared Left sheet dirty state through its client. A3 single right click on the inactive project's open sheet retained the menu. A4 injected a malformed intent into inactive Left. Tab context Save showed the full Left path and invalid intent while Right stayed active. Removed the injected fault and retried Save All. A5 dropped malformed Cancel.edaproj, Right/Power and Alpha.edasch in one batch. Both valid items opened, Alpha active and the failed path visible. A6 covered in automated tests. Workspace format, locked build, Clippy all targets with warnings denied, 914 tests passed with 20 ignored, both smoke scripts, parity and Windows GNU compile passed.

Independent reviewer approved A db5962ba on af5e1de4 after reproducing A1–6 on Linux X11. In particular A6 saved the connected owner, identified the disconnected view and allowed closing it. Full disconnected exit checked by test only. Independent locked build and 183 UI tests passed, two ignored. Architect accepts A. Retest native multi-file picker, background completion and navigation preference combinations in the integrated group exercise. Windows and macOS remain unverified.

### B · saved groups and recents

Independent design recheck approved af5e1de4 against 923ed3a. Include valid empty group and first project, closing the last project with free tabs and cancellation at final reset. Reopen identical-ID copies after changing the foreground owner. Check owner paths and tab identities across new sessions, deterministic close order and active tab.

B desktop Linux X11 on disposable routed copies. Dropped an empty group and canceled Add Existing Project in its context menu, added Left by drop, saved as Watch from the group menu and checked relative manifest references. Added Right and an independent Alpha, changed Left J1 remotely and opened Watch again. Review listed both membership and sheet. Saving reopened both owners plus Alpha. Watch had both relative paths. Client session ID survived reload with advanced revision, J1 SavedA and clean status.

- Malformed, newer, duplicate via physical alias, missing and non-local group references did not remove the current work. Replaced One.edagroup with identical bytes under a different inode after review opened. Declining to save Right retained its edit. First build misreported cancellation. Retest showed Group changed and Right's remaining work, MCP still returned the pending edit.
- Dropped eleven saved groups. MRU11 active, ten retained, File → Recent Project Groups showed nine starting with MRU10. In All Recent selected Alpha and Watch with Ctrl. Final group Watch preview, unrelated file ignored, Open Selected Documents retained the dialog.
- Enabled General → Reopen Last Project Group and View → Restore open documents. Initial OS close overwrote the saved layout with an empty one. Corrected build saved three paths and active index 1. Relaunched with no arguments and verified Left, Right, Alpha in order, Right active. Dirty exit review also preserved the named group. Held Ctrl under Xvfb without a window manager did not suppress document restoration. Returned for correction.

Retest with native Ctrl check under Xvfb. Started with both restore options enabled and the saved three-tab layout. Held left Ctrl before launch until after window creation. Both project paths returned and no editor tabs appeared. Inspected the stored active index on exit, null as expected.

On 928f0985 launched One explicitly, dropped Beta, closed the last project via Project → Close Project. One remained dirty with Beta open. Closing Beta prompted about empty membership. Cancel retained both. Retrying with No preserved One's original disk contents and reset to Project Group 1. File → Open Project Group via native picker loaded Watch. Ctrl+O and GTK Ctrl+A opened Alpha, Beta and Gamma together. After OS exit and restart all five tabs restored, Gamma active.

First B run 928f0985 passed workspace fmt, locked build/test, all-target Clippy with warnings denied, MCP and desktop smoke, parity and Windows GNU check. 918 passed, 20 ignored.

With only Restore open documents enabled, Left and Right reopened as independent inspection tabs alongside Alpha, Beta and Gamma under Project Group 1. No project was implicitly attached.

### B · independent implementation review

Rejected 928f0985. Independent locked build and 195 package tests passed with two ignored. Linux X11 on independent copies.

| ID | Severity | Reproduction |
| --- | --- | --- |
| B1 D2/G2/G5 | Blocking | Replace Right sheet on disk under another desktop. Open recent group including Right, discard pending Before. Before retired but Right was stale. |
| B2 D1/G2/G4 | Major | Replace Left sheet under open tab, exit and restore. Same-ID substitution silently accepted. Also edit membership while closed, silent change of projects on restart. |
| B3 G5 | Major | Inspection of Save All with only independent tabs and dirty group. Early document failure could be obscured by a later membership save. |

Independent retest edd35bca passed B1–3. A second application with stale Right was rejected before any prompt, and Before's session and dirty sheet survived. A replaced same-ID sheet was skipped with warning. Changed membership required explicit review. Failure saving a changed free wire reported both outstanding items without modifying the group. A read-only group allowed the free save then reported only membership outstanding. Retry saved the empty group.

Architect retested B1 using two X servers sharing the session directory. Opening Right via group drop identified Right's external change before prompting. Left MCP returned KeepLeft under the same session at revision 1 with the sheet dirty. For B2 substituted Left's sheet under an open tab and restarted. Right reopened and the missing or replaced Left path was named. After changing membership offline, restart warned and opened the remaining named sheet for independent inspection.

Accepted B on 923ed3a against af5e1de4. Workspace fmt, locked build, tests (921 passed, 20 ignored), Clippy all targets with warnings denied, both smoke scripts, parity and Windows GNU check passed. Independent package tests 198 passed, two ignored. Native Windows, macOS, Wayland, large group responsiveness, every alternate picker and preference combination and concurrent recent history across all types remain unverified. Group loading is synchronous. Recheck A and B with placement and transfers in C.

### C · cross-project editing and integrated checks

Independent design recheck of af5e1de4 on 6e8db66 confirmed G6. Re-read the Projects panel and SCH Library Place instructions on 2026-12-21. Test empty and wrong category drops, source exclusion failure after publication, cancellation and restart. Place a symbol missing from the target, including a multipart unit. Invalidate a floating preview by external edits. Verify source independence with fresh sessions and overlapping document IDs.

Architect Linux X11 first C build. Two same-ID Bare projects. Dragged Beta to empty project name, inspected Copy default and Move source comparison. Escape left disk untouched but switched to a blank editor. Dragged again onto Settings. Copy created Beta under Source Documents and the library pair. Offline compile gave Q3.2/Q4.2 in the target and Q1.2 through Q4.2 still connected in the source. Then moved open Alpha. Destination became the four-pin group, source retained the two-pin group. Original Alpha remained on disk and detached. Restart restored Beta, active Alpha in destination and original free Alpha in order.

Activated the two-pin Beta, opened Power IO's symbols library, filtered 74HC02, selected B then Place. Target owner and unbound status shown, U1B followed the pointer. Esc returned without a new definition. Repeated placement, clicked B and C, Esc, undo, redo. Ctrl+S refused a split save. Save All wrote both definitions, leaving every native source file byte-identical. Requested clearer status after successful retry. Moved source directory offline. Fresh desktop showed U1B and U1C. Independent native load confirmed 4/5/6 and 8/9/10, one U1 package, two new symbols, import metadata and provenance, original Q3.2/Q4.2 group unchanged. Validate Project identified unassigned footprints including U1. This destination has no board.

Additional routed Power IO target. With B floating over the target, edited source J1 over MCP. Click refused and named the changed source. Target retained revision zero and no dirty documents. Undid source edit. On the revised build placed B/C as U3. Ctrl+S identified the required Save All for U3. Save All cleared the complaint. Source hashes and the routed design's connected pin groups stayed unchanged. Reopened native data held 4/5/6 and 8/9/10 under a single U3 package. From clean ERC and empty ECO, the unbound pair produced missing-footprint diagnostics and exactly one invalid add-component proposal for U3, still invalid after MCP validation. No PCB update executed.

cbbde7fe workspace fmt, locked build/test (925 passed, 20 ignored), all-target Clippy with warnings denied, both smoke scripts, parity and Windows GNU compile passed. Linux desktop reverse-direction drag to empty project name then Esc restored Alpha visibly. With Gamma free, context Add to Project indicated Bare · Copy (active). Dropping Gamma on Bare in New proposed New/Gamma.edasch. Canceled.

### C · independent implementation review

Rejected cbbde7fe after 23 focused tests passed. Two major Linux X11 findings.

- C1 G6/D5. Returning to the library after canceling an Output Job drag restored the visible tab, yet Place chose the temporary destination's sheet. Architect retested the changed history handling. The same symbol targeted Logic before and after canceling the drag to Alpha.
- C2 G6/M4/M6. A normal Save All following 74HC02 B/C placement left an old file reservation. Move duplicated the sheet successfully then exclusion and manual Exclude both failed with File changed during open. Original and copy retained identical bytes.

C2 architect retest 0ceb3da7. In Transfer group placed B and C from Logic onto Move/Alpha, undid and redid both, saved all, then added empty Receiver. Dragged Alpha onto its Settings and confirmed Move. Receiver owned the sheet and Move had just Beta. Both Alpha files remained byte-identical and the original stayed open independently. Receiver native data contained pins 4/5/6 and 8/9/10 under one package, with Logic library ID and filename. Saved the group. Restart restored all four tabs with Receiver/Alpha active and rendered both gates. Workspace fmt, locked build, 926 tests passed with 20 ignored, all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU compile passed.

Independent Linux X11 recheck approved 0ceb3da7 on af5e1de4. C1 retained J4 as target. C2 completed with real reservations, original free file in inspection mode with missing definitions identified, destination sole member, byte-identical files. Both earlier directories offline, package identity, terminal numbers and all three provenance entries survived. Locked build and 24 focused tests passed.

Architect accepts the tested local A–C paths. No AD observation. Concurrent external changes at every handoff, all preference permutations, large synchronous group loads, inactive long-running job progress and non-X11 platforms remain unverified. Include outstanding navigation and loading coverage in R03, placement and package continuation in R04–05 and concurrent client stress in R14 before concluding R02 integration.
