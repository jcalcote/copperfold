# R02a · Finding and opening a local project

Baseline baee93a · [contract](../specs/retro-02-open.md) · PRJ-001 PRJ-005 · W01 W12 · 2026-12-21

## Initial inventory and design review

Independent challenge requested on ca4f90a62e113436ae41a52a0cee89ef36e36d72.

- Startup and editor call a native picker. Successful activation writes one short recents list. Opened and closed projects cannot have distinct orders. Read failures can silently clear the displayed history.
- Startup::loading already uses a background worker. Inspect cancellation, dropped workers, old and new owners, interrupted save recovery and pending changes after review. Preserve editor draft resolution from R01e.
- open_visible can attach to another visible owner. A duplicate view does not own that session. Distinguish closing a view from terminating an owner and do not discard shared changes on failed loads.

r02a_design requested changes after public chapter, screenshots, preferences and recovery inventory. Architect checked [walkthrough](https://www.altium.com/documentation/altium-designer/design-environment), closing commands, missing documents, [System](https://www.altium.com/documentation/altium-designer/preferences/system) and session contract. Revised to eca408c4.

| Finding | Disposition proposed |
| --- | --- |
| D1 blocking O4 single edit cannot prove mixed decisions | Dirty two docs, failed and cancelled target, unnamed drafts, owner handoff and stale actor test required |
| D2 major O4 valid manifest, missing sheet | Require safe failure and retry now, assign repair UI and dependency portability to R02e |
| D3 major O2–4 missing menu and exit routes | Both close routes and application exit now, generic Open routes including project in R02b |
| D4 major O3 tenth closed project unreachable | Separate durable ordered history, migration and longer project list now. Mixed dialog in R02c |
| D5 major O3–4 startup reopening | Group and document restore options, focus and override required in R02c |
| D6 minor O1 folder and search | Explicit folder behaviors, distinct search and breadcrumb, follow environment walkthrough |

D1–6 resolved at design review by r02a_design on eca408c4d461901f1922e5d172a168bc04c18b4b. Full grouped selective-save dialog and bulk decisions belong to R02d.

## Baseline failure · Linux X11

baee93a, disposable v0.1.0 routed Power IO, two edits via attached MCP. Set J1 to SUPPLY and PCB J1 designator stroke to 0.13 mm. Revision sequence 2, two dirty documents. File → Open Project, selected malformed Bad.edaproj from local GTK portal. Cleared PCB then Save selected and discard others. Open failed. Old session still active but sequence 3 and zero dirty documents. The unchecked PCB change had been discarded without a successful handoff.

## Linux desktop pilot · 2026-12-21

Disposable X11 display and XDG profile, GTK portal. Tagged power_io_routed A.01, Power IO hierarchical Bêta, seven-default Assembly, ten copies named Control0 through Control9, invalid Bad.edaproj and absent gone.edaproj. No production files.

- O1. Startup Open Project and File → Open Project. Recent initially retained previous openings. Local Projects started at configured folder. Enter on A.01 descended. Selected its manifest, Browse and Escape from GTK retained selection and Project Info. Alt+Up, mixed-case Assembly search, double-click folder then Septet, double-click BOM. Repeated File entry at startup, sorted Local both ways by time and again by name. Selected A.01 remained selected. Open descended. Searched by filename and double-clicked. Opened PCB then File → Open Project and × returned to PCB. Selected a closed path then filtered to zero and hit Enter. Stayed in dialog with no selection.
- O2–3. Real two-URI GTK drag to startup refused. Single project drop opened. Successful editor drop to Bêta after retry. Ordered two desktop launches per pair across ten Control copies, exited second then first by WM_DELETE_WINDOW. Observed opened tail 9,8,7,6,5,4,3,2,1,0 versus closed 8,9,6,7,4,5,2,3,0,1 with older entries retained. File → Recent Projects showed nine indexed paths, More Recently Closed Projects exposed older choices. Search BÊTA, select, Enter opened the hierarchical project, double-click IO.edasch, Project → Close Project. Dirty A.01 via attached MCP then File → Recent Projects → Bêta, changed value again via MCP while confirmation visible. Discard reported changes during review. Cancel preserved NEW-AGENT in active session. Project context Close Project, Save, fresh process read NEW-AGENT.
- O4. Repeated original J1 edits on tagged A.01. Dropped malformed Bad, chose only schematic. Failed switch kept original session ID with PCB dirty. Sheet bytes changed, PCB SHA-256 matched original. No closed path recorded. Dropped valid Bêta, confirmed discard of PCB alone. Bêta tree included IO.edasch, window title changed. Fresh A.01 read SUPPLY with no dirty members.
- Pilot corrections. First picker showed no controls due to unbounded height. Second hid paths for same-named projects. Rechecked with full rows, sortable Last Modified column and metadata folders hidden. Prior sort glyph rendered as a box, replaced with text.

## Implementation challenge

First diff b426e261, updated 73fefd1f including resolution Escape and alignment. Initial locked gates 845 passed, 20 ignored. Findings require retest.

| Finding | Remedy and architect evidence |
| --- | --- |
| I1 blocking O2–4 switch target changed to point to active project | Validate selected file and path in worker, refuse same-session handoff. Opened disposable Race, hid status bar, attached MCP changed J1 to RETAIN-ME, dropped Other. Replaced destination manifest by symlink to Race during dirty confirmation. Discard left active revision, session, dirty sheet and value intact. |
| I2 major O4 attached owner retiring | Recheck accepting state of a destination attachment. Editor read alone can succeed while the destination retires. Secondary window exit after loss of owner passed, initial suspicion of blocked close withdrawn after checking actual process exit. |
| I3 major O1/O4 invisible status feedback | Separate dismissible message. With status hidden, confirmed visible changed-selection error and missing IO.edasch path, restored member and retried. Only successful switch discarded RETAIN-ME. Fresh read of Race gave previous saved NEW-AGENT. |
| I4 minor O4 repeated error text | Pilot saw same missing path four times through nested causes. Correct display and recheck. |

I4 fixed in bd46ec70. Hid status and repeated missing IO.edasch test through real drop, path and error shown once, Dismiss available. Restored IO. Started new empty TempSwitch from editor, added schematic and PCB, dropped Other. Confirm selected saves then Cancel naming retained both dirty tabs and libraries. Only the manifest on disk. Repeated and accepted grouped Save As. Other opened. Closed it. Confirmed both documents and libraries written alongside TempSwitch manifest. Separate CLI reopen on A.01, Other and TempSwitch each returned zero ERC, DRC and ECO rows with no unavailable reason.

Paired application launches used real window manager delete events on a virtual display, no physical display or machine reboot. Cross-platform dialogs, OS file associations, interrupted power and exhaustive alternate editor combinations unverified. Background refusal and retry, disconnected secondary exit, atomic history updates, hidden feedback and late owner mutations have automated coverage. No PCB representation changed.

Independent approval by r02a_review on bd46ec700ec61e8426b7ea0e6fe4ed19b9d404b4. I1–4 fixed. Independent Xvfb reproduction in the reverse direction retained dirty sheet, undo and revision without false close and allowed retry. Retiring target test passed. Hidden-status error and startup each displayed missing path once. Reviewer ran 15 startup and five attachment tests.

Accepted 2026-12-21. Pinned fmt, locked workspace build, workspace tests (848 passed, 20 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity inventory, Windows GNU all-target compile and whitespace checks passed.
