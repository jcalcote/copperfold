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

## B · member Save As and Save Copy As

Baseline 1fe38c0, original contract 46f95773. Rechecked the public saving chapter on 2026-12-21. Save As changes which document is open. Save Copy As leaves the editor pointing to the source. Copperfold keeps project references relative and updates the saved parent link at publication. The chooser needs to explain both behaviors before the user commits.

Pre-change Linux X11 on disposable AsSeven/Septet. File had neither command for an open schematic or ActiveBOM. Sheet context showed Save and Rename with no Save As. Open BOM context had a root-only Save As stem dialog and no copy option. Esc canceled. Captured member identities, paths and hashes for all seven kinds and a second routed copy with an output dependency.

Independent design recheck rejected 46f95773 for B on 1fe38c0. The earlier inventory missed publication races (blocking), focus and context targets, independent read-only settings snapshots, draft and companion interactions, and three tutorial variants (major). Inspected the public pages linked under B1–5 and amended the contract to 0513e05e. Baseline source inspection included inconsistent BOM and drawing publication, interrupted writes and member reservations. No native Altium observation.

Independent recheck approved B1–5 at 0513e05e. Exercise unrelated dirty documents and a modified manifest separately. Their treatment differs because the latter is part of named publication.

B2 timing clarified and independently approved at 9723b6d6 after rechecking the right-click selection rule with N1/N5 and G1. Right-clicking an open inactive BOM entry activated it before menu selection as documented. Copy retains that editor. No change to right-click selection.

Linux X11 first B build. Used File → Save As on Sheet1, then tree context Save As on open BOM, drawing, PCB, job and libraries. Entered Multivibrator without extension for SCH, PCB, BOM and drawing. Each acquired the proper suffix. Confirmed Fabrication for the job file after seeing the whole-file notice. Saved the footprint library into Nested/Pads and the symbol library as SymbolsAlt. Compared SHA-256 for each original, all retained. All seven new files matched their sources byte for byte. Reopened in a new session, verified all seven IDs and new links, no modified entries.

Projects context Save Copy As created Bill, View and Assembly snapshots with dependency information. Checked the complete Fabrication file matched Assembly. This exercises backup of the job container, not creation of a second logical job. Dropped these three into Free Documents with no project open. File → Save As on the job and drawing replaced their active tabs. File → Save Copy As kept Bill active. All three remained inspection-only and all three new copies matched exactly. Direct CLI launch with a loose BOM gave usage text. Only the desktop routes were exercised successfully.

Linux X11 Pair with duplicate persistent IDs. Changed J1 and board strokes in each project via attached MCP. Right-click Peer schematic from Origin, context Save As, entered Second. While confirmation was open, changed Peer again via MCP. OK failed with Project changed. Reopen Save As. No new file. File → Save As then saved Second with that value and changed just the Peer link. Peer revision 3 → 4 with only its PCB dirty. Origin stayed at 2 with both dirty. Ctrl+Z returned KeptTwo on Second and Ctrl+Y returned AfterPicker. After another attached edit, immediate Ctrl+S reported Project changed. Review again. Repeating after refresh saved FollowOn to Second. File → Save Copy As on Origin kept sequence 2 and both dirty. Save None on exit. Fresh processes read the original value in Origin and FollowOn in Peer. In an isolated third copy substituted the backup for its source sheet and verified KeptOne. All three reopened clean.

### Independent implementation review of B

Rejected bbd6fb30 despite passing workspace gates. Independent reviewer exercised Linux X11 opening and context targeting, Copy, replacement, suffix completion and refusal. Session tests covered all seven kinds, reserved and planned paths, writer release and stale state. Limited to exercised routes, no native Windows or macOS. Three findings returned for correction.

- B1 blocking. After publication, another writer changed the destination bytes in place. The session trusted file identity alone and adopted unreadable bytes as its new disk baseline. Compare reviewed contents and identities including the manifest and peers before adoption.
- D3 major. A member with saved version 42 moved to a nested folder with independent same-ID version 314. History offered only 314. Preserve the owner's archive through the transition, including future saves and restore.
- B2 minor. Wrong extension refusal retained previous success text. Clear the outdated message.

Desktop child-sheet check on Power IO hierarchical. Opened IO through the tree, context Save As into the existing Child subfolder, entered Ports without suffix. Active tab and tree showed Child/Ports.edasch under the same parent. Original and new sheet bytes identical. Compared the sorted compiled pin groups before and after. Fresh process kept document IDs, only the child link changed, clean.

Architect Linux retest e210d29d. In the routed copy with a Copy Files input, saved HistoryOne on the original sheet. File → Save As into Nested/Retained produced the same sheet bytes. The first .bak appeared in the member-specific archive with identical SHA-256. A second Save As attempt with bad.edapcb displayed only the extension refusal. No mismatched file. Ctrl+S after a HistoryTwo edit appended a second backup under the new binding. Original sheet and its original history stayed unchanged. Independent session loaded HistoryTwo from Nested/Retained, with only that path changed in membership, same IDs and no dirty entries.

Independent retest accepted e210d29d. B1 fixed on in-place changes and same-byte replacements of destination, manifest and peer. D3 fixed. Only 42 was visible. A separate BOM test switched paths twice, removed both old files, restored quantity 1 and saved. Two prior versions remained available and interrupted-save prior reconstruction independently returned quantity 123. B2 fixed in the BOM picker test. Independent seven-kind checks and all 14 partial-session cases passed.

One minor disk-space issue remains for R02e H2 under PRJ-003. A failed relink can leave an unreferenced private archive after migration. Reclaim only after identifying abandoned versions reliably, to avoid deleting history needed by a prior manifest. No evidence of a foreign restore after correction. Final locked workspace tests 944 passed and 20 ignored. Formatting, build, Clippy with warnings denied, desktop and MCP smoke, parity dashboard and Windows GNU check passed.

## C · Save Project As

Baseline 34a7ca3 · draft c4d19c55. Revisited local Save Project As and Project Packager on 2026-12-21. The project template implementation can identify models and job inputs, rewrite names and project rules and verify staged results. Template token substitution and optional extra folder contents do not automatically belong in a working project copy. First document replacement now also has a member-history token. Verify a clone has no shared prior versions.

Prepared disposable Channels (hierarchy and four attachments), SheetSet (all seven kinds), Twin and Routed (matching IDs and job Copy Files input), RC (simulation setup), source inventories with checksums and compiled pin groups. Included an unlisted text file and an obsolete PCB in each input.

Before implementation, opened Test.edagroup on Linux X11. File had Save Project Group As and document Save As but no Save Project As. Active project context offered only Save Project.

Independent design review rejected c4d19c55. Five findings addressed by C4–8 in b5690c3f. Blocking C4, saving an altered group while cloning could commit unrelated changes. Blocking C5, the ordinary disk fingerprint omits changed support files. Major C6, selecting the wrong default simulation setup or abandoning local editors. Major C7, losing inactive inputs or reporting a stale drawing as current. Major C8, ambiguous project targeting and history. Sources include local saving, opening, Packager, templates, Workspace history and migration linked in the contract. No licensed observations.

Independent recheck approved b5690c3f. Confirm File availability with a free editor preserves G1 for other commands. A default simulation setup recorded as an attachment needs its link changed too or an explicit refusal.

Linux X11. In Test.edagroup, File → Save Project As on Routed proposed a sibling directory and listed six required files including Instructions.txt. Excluded obsolete PCB, .eda and unrelated text. Replaced Instructions.txt with identical bytes at a different inode after preview. Save refused without creating Copy1. Restored input, Escape, new review, Save. Verified new project ID, unchanged document IDs, six file payloads, pin groups and source hashes. Named group marked dirty and still contained original paths on disk.

With Routed moved offline, Copy1 returned no ECO, DRC or ERC rows. Export passed. Compared all eleven files. Six Gerbers, plated drill, drill report and Instructions.txt identical. Only DRC session and output manifest project ID, session and resulting DRC digest differed.

RC → Amplified displayed and remapped rc.edasim to Amplified.edasim. With original moved offline the default CLI sim-verify deck was byte-identical. Inactive Twin edited via MCP. Its project context Save Project As reviewed only its two dirty members. Save then Escape in chooser left the original Twin saved with HelloClone and the RC copy active. Retrying from context activated Twin2 in place of Twin. Channels → Multi preserved ten required files including four attachments. SheetSet → Bundle preserved all seven native members. Both retained document IDs and compiled pin groups. No automatic group write. File → Save Project Group saved all five new links. Moved all five original directories away, opened the group and observed five independent tabs. No ECO rows on Multi, Copy1 or Twin2. Amplified simulation deck still matched.

Workspace R03 follow-up. With tabs wider than the strip, the horizontal scrollbar expands over part of their label. Clicking near y=66 can leave the previous owner active. Clicking higher at y=60 works. Confirmed target owner from title and copy preview. C preview initially showed a missing glyph for the change of setup filename and suggested Refresh where the user must reopen the preview. Returned for wording fixes.

Retested on aaf9cc8a. With Alpha active in Free Documents, File → Save Project As was disabled. The project retained its last active status. Project context opened its chooser. Created a second root simulation setup Next.edasim before review and requested Next as the copy name. The chooser warned about the secondary setup becoming the default. No Next directory was created. Typed SafeTest instead and confirmed. The copy kept Next.edasim and remapped the original default to SafeTest.edasim. The mapping was readable. Replacement sheet active, free tab retained. Locked workspace tests including extra fixtures passed 949, 20 ignored. Formatting, locked build, Clippy with warnings denied, both smokes, dashboard and Windows GNU check passed.

Independent implementation review rejected aaf9cc8a. C7 blocking, synthetic credentials.json copied in separate tests via a required Copy Files entry and a recorded attachment. C3/C6 major, pending stack change could be abandoned. Confirmed on X11 by changing top foil 35 to 45 µm then invoking File → Save Project As. Chooser opened with unsaved draft behind it. Escape retained the edit. C6 major, clearing an additional plot changed what the dashboard would save without changing its setup struct. Independent checks passed for simultaneous edits and independent reopen, Escape, symlink refusal and a new simulation setup preventing adoption.

Linux X11 stack retest. Opened the board in Twin2, Design → Layer Stack Manager, moved the window so File was accessible, edited top copper thickness from 35 to 45 µm. File → Save Project As left the 45 µm editor and 1.610 mm total visible. The notice told me to apply or cancel Layer Stack Manager. After Cancel, the chooser opened normally and Escape dismissed it.

Final C7 X11 exercise on a synthetic project attachment named credentials.json containing only {}. Save Project As identified the offending path, explained removal and did not open the copy chooser. This is a filename check, not a content scanner. The Layer Stack Manager must be applied or canceled while open.

C3/C6/C7 independently fixed on 0fb3c956. All 22 isolated checks passed, including clean editors, saved plot selection, pending stack and waveform edits, ordinary guide and sensitive-name refusals in both dependency roles. Final Linux workspace gates with extra projects passed, 952 tests passed, 20 ignored. Locked build, formatting, warnings-denied Clippy, MCP and desktop smokes, parity dashboard and Windows GNU compile check passed. Native macOS and Windows, unexercised alternative routes and process-level races beyond injected tests remain unverified.

## D · Projects Rename

Design reviewed 2026-12-21 on b02eabc. Independent review of 493fef50 against public Document Renaming, dialog screenshot, Git, Opening Projects, hierarchical design, shortcuts and Storage Manager identified six omissions. Independent recheck approved [044cf9a2](../specs/retro-02-save.md). Dispositions below concern design only. Implementation and integration checks remain open.

- Blocking. A second writer during project handoff or ambiguous restart could lose edits. Fixed in N6 with continuous ownership, stale endpoint and fault checks.
- Blocking. Cleanup after manifest failure could remove another file. Fixed in N7 including replacement before rollback and changed hard links.
- Major. Git could lose the original manifest deletion after multiple renames. Fixed in N8 with restart and scoped checkout checks.
- Major. A copied project could update the wrong saved reference or adopt a different simulation setup. Fixed in N9 with divergent live and saved membership tests.
- Major. Inline F2 in Storage Manager omitted. Fixed in N5 and carried to required R02e H3. Separate R07a still covers sheet symbol actions.
- Major. Logical editor titles could trigger physical extraction. Fixed in N5 with legacy and virtual target tests.

Linux X11 architect exercise on disposable fixtures. Initial active project context showed two History & Version Control menus. Consolidated before review. On the rebuilt binary I found one submenu containing both Rename and Git actions.

- With duplicate Power IO copies edited A's J1 through attached MCP, renamed its schematic through History & Version Control, checked the session ID and unsaved value, used Ctrl+Z, renamed the project, used Ctrl+Y and Ctrl+S. J1 returned to Shifted and the new path became clean. Dropped C and renamed group Two to Pending. A and B stayed on disk until Save Group added C. Other project files matched original hashes.
- Opened five owners with 28 native members from an isolated Git repository. Changed case on Copy1's closed PCB without opening it. Renamed Copy1 to First. Pasting Second.edaproj showed a protected extension error. Correcting to Second worked. Renamed closed Multi/IO.edasch to Channel. Compiled pin groups, unchanged member bytes, all IDs, group paths and Git index matched expected state. Renamed Orig.edagroup to BoardGroup and restarted. The project title remained Copy1.
- History & Version Control → Commit displayed exactly four project paths after restart. Local commit in the disposable repository preserved unrelated staged external.txt and left Multi and group changes outside the commit. A fresh clone contained only Second.edaproj for Copy1 and compiled to the original routed pin groups.
- Renamed inactive Amplified to Passive. Passive.edasim moved with the project and sim-verify returned the original RC deck byte for byte. Renamed the open nested Retained sheet to NestedSheet under the same directory.

Implementation review on 34e29e8d required corrections despite 958 passing workspace tests. Linux reviewer reproduced all three major issues via Projects on isolated Git copies.

1. D-I1 N4/N8. A missing tracked Missing.edasch did not block missing.edasch on a case-folding Git index. Git omitted the new member.
2. D-I2 N3/N9. With no original setup a missing tracked adopt.edasim could later become the renamed project's default unexpectedly.
3. D-I3 N2/N4. Renaming a closed PCB also referenced by a neighboring manifest broke that project on reopen.

On revised 4db09c0d simulated interrupted states by placing a durable rename marker in seven fresh RC copies, with varying old and new setup and manifest links, old or updated group reference and partial old-name retirement. All eleven attempts to open a surviving manifest via CLI refused with the interrupted paths and retained the marker. This tests restart against prepared disk states. It does not simulate a hardware power failure, verify every OS sync error or restore unsaved edits after process death.

D-I1 through D-I3 fixed and independently rechecked on 4db09c0d. All three original reproductions refused safely in the Linux UI with byte-identical project files and index. Removing the shared reference allowed retry. Both projects reopened. Reviewer ran 17 matching tests on five fixture copies. Builder isolated competing scratch repositories after two initial Git test failures. Final locked workspace build, fmt, all-target Clippy with warnings denied, workspace tests (961 passed, 20 ignored), MCP and desktop smoke, parity and Windows GNU compile check passed. No native Windows or macOS test. Interaction evidence is limited to the listed routes. Recovery, Storage Manager and separate child actions remain open.

Separate work tracked under [DC-009](../plans/deferred-capabilities.md) covers retargeting one reused sheet independently of its siblings.
