# R02b3 · General Open and free documents

On 2026-12-21 at 96b20ed a Linux GTK file drop of a copied loose IO.edasch on the hierarchical desktop displayed “Drop one local .edaproj file at a time.” Ctrl+O on the project UI opened no chooser. The v0.1.0 File menu in both startup and editor had Open Project, with no generic command. At 3e68ecd startup still restricts drops to one project. Project libraries now have real tabs and ownership guards that general Open must preserve.

## Independent design review

3e68ecd · 2026-12-21. Reviewer inspected the public chapters and images for Quick Access, Project Documents and tab menu. No generic picker screenshot or definitive handling of aliases located. Architect checked opening chapter lines 173 and 250–270, saving chapter lines 35–45, project management and current editor routes. Initial draft 1b24acc1 returned for changes. Recheck requested on 9f9b46a0.

| Finding | Severity | Amendment |
| --- | --- | --- |
| F2–6 second writer across standalone, free and owned files | Blocking | Match physical and reserved paths. Preserve drafts through failure, switch and Save As |
| F3 close scopes | Major | Individual, category, project and startup tests. Mixed bulk review in R02d |
| F1–5 navigation and open ambiguity | Major | Repeat N1–5, distinguish hotkeys and document multi-selection, filter and drop order |
| F4–6 ambiguous dependencies and hidden commands | Major | Permit explicit missing model display, require typed inspection and isolation. F6 is a required separate editing review |

Independent reviewer approved 9f9b46a0d6eccd1e7dfd511cc5510a566fa4d6ae for R02b3a F1–5 after rechecking all four findings. F6 remains required and separately reviewed.

## Integration setup

Use a separate XDG profile on X11. A is Power IO hierarchical plus the project-owned KiCad 74HC02 sample. B contains a schematic, board, libraries, Output Job, BOM and drawing. Loose holds separate copies of all seven kinds without a project manifest. Other holds another IO.edasch and power_io.edapcb with identical IDs. Add an 800-byte truncated schematic and a schematic copied under a PCB suffix, one symbolic link to A's child and a hard link to its PCB. Record all native file hashes before opening. Use separate files with no project geometry dependencies for the independent editing gate.

## Architect desktop checks in progress

Linux X11, initial implementation. Ctrl+O from startup opened the native GTK chooser, selected Loose/IO.edasch, observed a Free Documents child with explicit unresolved symbol message. Dropped twelve same- and different-name files covering all seven native kinds, repeated IO.edasch and two isolated geometry examples. The last target Trace.edapcb was active with a red track and outline. A mislabeled PCB, truncated CFB and required field 6060 failed in order. The optional field opened. A manifest plus a symbolic link to its child and hard link to its board opened the members and focused the board. Ctrl+Alt+O in the free library view listed only real project members. Attached engine revision stayed at zero. Closing the project left the free views. Source hashes unchanged.

Returned the overgrown tree, twelve rows of full-path tabs, missing icon glyphs, clipped edge labels and raw settings displays to the implementer. Requested the project-only close action with explicit draft recovery.

Retest. Dirty copy of A. Dropped twelve design files. The scrolling strip retained room for the board and showed the last track tab. Short titles distinguished IO.edasch · Loose from IO.edasch · Other. Clicked copper, inspected object and sent Delete, Ctrl+Z, Ctrl+S and Ctrl+P. Attached MCP had changed J1 to ReviewTest. It remained dirty at sequence 1 and no print dialog appeared. Ctrl+Shift+Tab went back to the isolated wire. Alt+Left returned to the trace. Dropping the dirty sheet file selected its starred live tab. Dropping its manifest with a free BOM displayed the BOM, quantity 25 with actual column settings. Switching to B and cancelling preserved the edit. Selecting Discard on a switch to a malformed manifest also preserved it on failure and the queued extra sheet did not open. Retried B with B's sheet and the separate Loose IO in one drop, selected Save. B opened, Loose IO active, prior free items retained. Fresh A copy inspection found ReviewTest and clean status. Hashes for untouched A, B, Loose and Other matched.

Quick Access folder on A opened GTK. Two sheets in a single legacy native file showed a three-segment wire on Sheet1 and a single vertical wire on Other circuit, with no overlay. Project → Close Project Documents closed the project tab and retained the free sheet. Ctrl+F4 returned to the empty project editor. Requested shorter unresolved labels where two long values overlap.

With the revised binary used File → Open then Escape at startup. Dropped A's child, its separate loose copy and A's symbol library, then A's manifest. The child and symbol library switched to live project members, while the independent child stayed a read-only snapshot. All four directories' original hashes still matched. The Open button now has a drawn folder.

Read-only inspection is an intermediate step. This gate does not authorize claiming editor parity, complete artwork or resource reconstruction. Current file limit for snapshot inspection is 256 MiB per file. Refresh requires reopening. Inspect dependent settings instead of executing them. Unobserved preference permutations, non-Linux input, bulk dirty close and free editing remain unverified. F6 and R02d own the latter tasks.

## Independent implementation review

Initial staged implementation 50f38441. Major F3/N4. With the last-active preference enabled, after opening ten free tabs and closing the project, Ctrl+Tab stayed on the same free tab. Also possible on initial multi-drop with no activation history. Returned for correction and independent retest.

The reviewer also found that standalone tabs after the sixth could show only ellipses. Architect retest of ce5aeadc with last-active and previous-close enabled. Twelve files without a project displayed legible names in one horizontally scrolling strip, with Trace active. Ctrl+Tab activated Wire and repeated Ctrl+Tab returned to Trace. Filtered the tree to Trace. PCB category → Close All removed even the other two hidden boards. Clearing the filter confirmed the nine remaining documents with Wire active. All source and isolated geometry hashes matched.

F5. The reviewer exercised a delivered X11 drop where the middle path vanished after selection and before drop. Valid first and third targets opened, the last was active and the missing file reported by path. Corrupt and unsupported members likewise produced errors in order. Two manifests were refused. A separate X11 limitation occurs before delivery if a path is already nonexistent at URI parsing time. The [pinned winit X11 parser](https://docs.rs/crate/winit/0.30.13/source/src/platform_impl/linux/x11/dnd.rs) canonicalizes every path and rejects the list on error. event_processor.rs does not send those paths to Copperfold. This case did not pass. R03 desktop input follow-up under PRJ-001 should reassess after backend changes. Retry with existing files in the picker. No fork of the windowing library in this milestone.

Independent reviewer approved ce5aeadc79dbc36f9d146ed631b07b9e7c39d533 after retesting both navigation regressions, including Trace/Wire after closing the project. Reviewed the save and lease guards by inspection. Dirty standalone Save As races and complete filter permutations not independently exercised. Architect ran locked workspace build, fmt, tests (869 passed, 20 ignored), all-target Clippy with warnings denied, MCP and desktop smoke, parity generation and Windows GNU check. No native Windows or macOS observation.
