# Project session and local attachment: first slice

**Status:** Proposed contract with [R14 implementation notes](retro-14-session.md), 2026-12-21

One process owns one open native project. It may show the desktop or run without a window. Desktop, CLI, and MCP clients use the same engine in that owner. This is a project-specific addition to the Altium Designer clone; Altium's local document save behavior remains the visible reference. [Altium saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

## Owner lifecycle

1. Resolve the project manifest to a canonical local path and read its persistent project ID. Acquire an exclusive OS-held project lock **before** loading any editable document. A lock file alone is never proof that its recorded PID is alive.
2. Write an owner record beside the lock containing `project_id`, canonical path, `session_id`, owner PID, start time, protocol version, and a local IPC endpoint. The record is advisory; the OS lock and a successful same-user handshake establish ownership.
3. If another owner holds the lock, attach to it through the recorded endpoint. Verify that the returned project ID and session ID match the record. If the endpoint cannot be reached, wait briefly and retry the handshake; never start a second writable owner while the OS lock is held.
4. If the OS lock is free but a stale record remains, acquire the lock, replace the record, and load with recovery checks. Do not assume that an old PID alone authorizes takeover.
5. On normal close, finish or cancel in-flight commands at a transaction boundary, handle dirty documents according to visible/background mode, close the IPC endpoint, release the lock, and remove the owner record. A crash releases the OS lock; the next open runs native-file recovery.

The target endpoint is local-only, a Unix-domain socket under a user-private runtime directory on macOS/Linux and a named pipe restricted to the current user's security identifier on Windows. No TCP listener is started. The handshake checks protocol version, same-user credentials or pipe ACL, project ID, and session ID; a mismatch closes the connection without a command. Endpoint names include a digest of canonical project path and project ID to avoid collisions. The OS-specific adapter must verify these properties in integration tests; a path or PID string alone is not authentication.

## Visible and background sessions

The default graphical launch opens a project-free Projects screen with New Project and Open Project actions. File → New → Project opens the same local creation form used inside the editor. The Parent folder field and Browse button explain the named subfolder on hover. The dialog previews the project file path as the name or parent changes. The parent folder defaults to Copperfold Projects under Documents (or the home directory), and a named subfolder contains the project. For new projects the manifest uses the project name with the .edaproj extension. The desktop defaults to **<Empty>**, which opens only the project tree. The selectable Copperfold starter still opens Sheet1.edasch alongside PCB1.edapcb, libraries and the Output Job. Choosing an existing manifest attaches through the usual owner logic. Canceling a picker leaves the start screen available. [Creating projects and documents](https://www.altium.com/documentation/altium-designer/creating-projects-documents), reviewed 2026-12-20.

### Finding and switching local projects

[PRJ-001 and PRJ-005 R02a](retro-02-open.md), 2026-12-21. File → Open Project and the startup button show Recent, Local Projects and Recently Closed. Recent preserves the existing opened list. File → Recent Projects indexes nine closed projects and leads to the longer closed list. Both histories retain up to 64 distinct paths in separate user files. A close event means this window left the project. The current path is omitted from closed choices. Modification times use local 24-hour time with seconds. A desktop drop accepts one local project. Browse opens the system picker.

A visible project switch uses [ADR 0097](../adr/0097-project-handoff.md). For a project or window close, the desktop submits reviewed choices through `PrepareClose` with the observed revision and any required names. The owner validates the choices and performs selected saves while retaining unselected work. Successful saves survive cancellation or failure of the switch. Closing a modified tab uses the same review. The desktop stages discards under the participating owner locks and applies them after all saves succeed.

During load a newly acquired visible host allows initial snapshot and document reads and rejects other operations with `SessionUnavailable`. Cancelling drops this candidate without enabling writes. An existing visible target continues to serve its owner. After reading the destination editor state, the old owner compares the reviewed revision (or the response revision after saves) and stops accepting writes under the same mutex as command dispatch. A mismatch keeps the original editor and requires review. Success releases the old view and enables the new owner. A secondary window never retires the primary session. Its unselected changes remain with that owner.

### Saving reviewed changes

[PRJ-001–005 R02d A](retro-02-save.md), 2026-12-21. Both MCP save tools accept an optional `expected_revision` object containing exactly a UUID `session_id` and an unsigned integer `sequence`. Omitting the object saves current changes in the attached session. Null and malformed objects are invalid. `SaveCurrent` compares a supplied revision under the owner lock. A mismatch returns `StaleRevision` before any write.

`eda.document_save` requires a known `document_id`. It rejects changes requiring another dirty document with `LinkedDocuments`. The historical first publication of one named addition includes its manifest and automatically provisioned resources. Name interactive drafts in the desktop first. `eda.project_save_all` publishes all dirty documents in that session, including paired libraries. Read `eda.document_status` to check remaining dirty IDs. A partially written group retains its intent. Fix the write error and retry Save All before editing. The live owner checks the prior project fingerprint, each intended target and the bytes remaining on disk before resuming. Unknown bytes still require recovery.

### Adding root documents

[PRJ-001 R01c](retro-01-empty.md), 2026-12-21. Use File → New or Add New to Project in Projects or the Project menu. A new root opens immediately, using current new-sheet preferences or a 6 × 4 inch board. The first schematic or board also provisions the catalog libraries. An Output Job File can be added independently. Use that file's controls for additional logical jobs. Additional schematic files use the existing Add Child Schematic workflow.

The owner accepts revision-checked `AddDocument`. Only desktop drafts can omit the name. MCP `eda.document_add` takes `expected_revision`, `kind` (schematic, pcb or output_job) and a project-relative `name`. Issue `eda.document_save` or `eda.project_save_all` to publish the addition. CLI `add-document <kind> <relative-name>` obtains the revision before adding and saves automatically when it started the background owner. Snapshots omit inactive document fields. The manifest is authoritative for availability. `EditorDocuments` returns state, history, pending membership and dirty IDs at one revision. Pending membership maps draft IDs to whether interactive naming is still required.

Direct reports use temporary settings when no Output Job File exists. A BOM requires a schematic. Pick and place and direct fabrication require a PCB. The output manifest identifies the temporary settings profile, while the document revisions list only project documents.

CLI owner responses remain JSON on standard output. An owner error such as a missing document or failed export produces a nonzero exit status. Completed ERC and DRC runs return zero even when they report violations. Inspect the result array for findings.

Toolbar Save, Ctrl+S and File → Save target the active tab. The Projects Save control follows panel focus. Root Save includes project changes. The first save of any draft or its project includes every draft and the supporting libraries. Save As gathers all required names before sending one revision-checked `SaveNamed`. Cancel sends nothing. Noninteractive saves cannot supply implicit names. A separate named document still saves independently. Close review can discard the group and retain project options. Mixed choices within the group are rejected. Discard a new PCB with its linked drawings and a new root schematic with its child sheets. A request that would strand a dependent file fails before the owner writes or discards anything. Membership changes form a boundary for undo history. Ordinary design edits after addition can be undone and redone across first save, retaining the published filenames.

[R01a local creation](retro-01-create.md), 2026-12-20. After the revision-checked close review, save the chosen project in a fresh sibling directory. Publish the directory only if the requested name is still free. Before publication verify the directory identity, file identities and rendered contents. On failure remove only unchanged files created by this request and empty staging directories. Report any remaining directory for inspection. Windows closes the handles before moving the finished directory and retains it for inspection if the move fails. This handles ordinary failures without a crash recovery guarantee for unpublished work. Optional Git setup runs after publication. If Git setup or opening fails, keep the prior editor and report the path for recovery with File → Open Project. Creation is outside design undo.

- `copperfold <project.edaproj>` (also `copperfold desktop <project>`) attaches to an existing visible owner or becomes the owner and opens a window. If the current owner is background-only, it returns `BackgroundOwnerActive`; the caller can ask that owner to save and close, then open visibly. First-slice live promotion of a background owner into a window is not required.
- `copperfold --background <project>` (also `copperfold background <project>`) attaches if an owner exists; otherwise it starts an owner without a window. A background owner may save and exit. First-slice live promotion from background to a new GUI window is not required; a later visible open loads the saved project after the background owner exits.
- `copperfold mcp` is a stdio MCP server process. It forwards tool requests to the owning application session over local IPC. If no owner exists and the request permits opening, it starts the owner visibly or in background mode according to the request. It does not open an independent writable copy.
- `copperfold cli` uses the same attachment path and command contract. A read-only query may attach to a visible or background owner, but opening a project with no owner still acquires the owner lock before reading a coherent snapshot.

## Concurrent work and close

The owner orders commits and checks expected revisions. The desktop polls for revisions. Attached clients query the current state. Humans remain free to edit while an agent works; a stale agent command fails and returns the current revision. The UI shows committed changes, including agent changes, through the same model snapshot. Presentation of in-flight agent activity is a later UI refinement, but the engine must show a concise origin label in undo and Messages for committed work. [Command contract](commands.md)

Consult [progress and cancellation limits](mcp.md#progress-and-safety-of-results) before interrupting a request. A visible close waits for the current commit boundary and reviews dirty documents. [Altium saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

### Background shutdown and discovery

[ADR 0127](../adr/0127-background-session-close.md), 2026-12-21. For `background` or `--background`, an existing owner is verified and reported, then the launcher exits. To close a new background owner press Ctrl+C. For background MCP, EOF also closes the owner. An unsaved project is preserved under the original project's `.eda/unsaved-<UUID>/`. Open the reported manifest to recover it. If preservation fails the owner remains available. Resolve the cause and press Ctrl+C to retry, or explicitly run `copperfold cli <original.edaproj> save` if you intend to publish all pending changes. A forced kill loses unsaved state.

A standalone CLI invocation does not advertise an editable session. DRC and production commands publish temporary read-only status as described below. Successful standalone library import and apply-eco save before exit. The same operations against an existing owner remain pending. For library-refresh, library-search and library-preview the historical project argument is a positional placeholder. Provider operations do not open or inspect it.

On attachment and every MCP project_open the client verifies a live response against the canonical manifest, recorded session and project IDs, credentials, endpoint, mode, PID and protocol version. Discovery waits up to two seconds for a missing record. Each identity exchange has a two-second deadline. A desktop may authenticate before activation to load its initial snapshot. CLI and MCP wait for activation by polling readiness for up to five seconds on that same session. Only the readiness query is repeated. Every project_open checks activation again. Project and document status reads allow five seconds. Other commands allow 120 seconds per exchange or complete progress frame. A timeout stops waiting and leaves the outcome unknown. Reconnect and read the current state. No command is automatically resubmitted after sending it.

Linux uses a namespaced local socket with Unix peer credential checks and a token in a private runtime directory. macOS uses a filesystem socket and Windows uses a named pipe. The platform targets above require separate verification. The record does not include a start time.

## Failure cases

| Condition | Required result |
| --- | --- |
| Two processes race to open the same project | Exactly one acquires the OS lock; the other attaches or receives `OwnerStarting`, then retries. |
| Owner record exists, OS lock free | New owner replaces stale record after recovery checks. |
| OS lock held, endpoint unreachable | No second writable load; return `OwnerUnavailable` after bounded retry. |
| Endpoint project/session mismatch | Close connection and return `WrongOwner`; never send a mutation. |
| Different local user attempts IPC | Deny at socket/pipe access and handshake; leave project unchanged. |
| Window closes while unsaved edits exist | Present the affected documents and save/discard/cancel choices. |
| Agent sends stale mutation after human edit | `StaleRevision`, no mutation, current revision returned. |
| Crash during per-document save | Release OS lock through process death; next owner runs [recovery](native-files.md). |

The test target covers Windows, macOS, and Linux with real processes and the platform's actual IPC primitive. The exact retry deadline is an implementation parameter recorded in the test harness; it must be bounded and not change the one-owner guarantee.

The owner returns modified document IDs from `DocumentStatus`. A tab close review submits `ResolveDocuments` with its observed project revision and disjoint arrays of dirty IDs to save and discard. The owner holds the project lock across validation, the selected save, and restoration. Cancel sends no operation. A disk error leaves pending discard choices unapplied. [Save-state decision](../adr/0010-document-save-state.md)

During a contested visible open, the desktop confirms that the recorded owner answers a project query before attaching. If an exiting owner still holds the lock after its listener closes, the desktop retries normal lock acquisition for up to two seconds. On Linux the desktop smoke check holds the retiring lock through startup and verifies that a new visible session owns the saved board after release.

### Document renaming

PRJ-001, 2026-12-19. [Managing Project Documents](https://www.altium.com/documentation/altium-designer/managing-project-documents) describes Projects → right-click → Rename and case-only changes. [Hierarchical design](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs) separately describes updating all referring sheet symbols when renaming a child.

Right-click a saved schematic, PCB, schematic or PCB library, ActiveBOM, drawing, Output Job, project or named group in Projects and choose Rename or History & Version Control → Rename. Edit the selected stem and press Enter or OK. Cancel, Escape and unchanged names leave the file alone. Save new files first. Embedded drawings and virtual rules have no independent file to rename. Use the drawing or job editor to change a title.

[PRJ-001 · S5](retro-02-save.md#d--rename-in-projects), 2026-12-21. The session checks revision, ownership and external changes. A saved source changes on disk immediately. References use IDs, including repeated sheet instances. Logical titles and designators stay the same. Design undo and redo retain the new path. Rename again to reverse the move. Resolve attachment and Copy Files dependencies first.

Project rename keeps the directory owner, live design and default simulation setup together. Reopen the renamed project in attached clients to reconnect. A named group updates the matching saved reference only. Save Group separately to retain pending membership changes. Group rename preserves saved contents. Other groups on disk may need a manual reference update.

[ADR 0077](../adr/0077-document-rename.md) describes Git and filesystem limits. Review the deleted and added paths and manifest together under Commit. Track the group file separately. Nothing is automatically staged, committed or pushed. On interrupted publication, preserve all copies. Use the paths in the reported `.eda/rename.intent` or `.eda/group-rename.intent` to reconcile the project, setup and group references before clearing the marker and reopening. Unsaved edits exist only in the live session. Child duplication and Workspace synchronization remain outside this workflow.

## Production progress and model refresh

[M10 B6–7](013-m10.md) · 2026-12-26. DRC, Output Job generation, direct fabrication, direct reports and IPC-2581 can send correlated working frames every five seconds. CLI and MCP report progress on standard error. Only a complete frame with the current request, project and session resets the wait. A single reader retains buffered bytes across frames. The exchange deadline bounds a stalled or incomplete reply on both socket and named pipe clients. A disconnected client can leave an operation running. There is no implicit cancellation or replay.

Use `copperfold cli PROJECT operation-status` or `eda.operation_status` on the same live owner. The running entry and up to 32 recent receipts include the request, project, owner revision, task and destination where applicable. A successful check may still report violations. Compare the current revision, review the findings and inspect the actual output before use. Status history ends with the owner. If the owner has closed or an entry is absent, the outcome is unknown. Inspect the saved output before retrying. The one-shot CLI owner for drc, export or ipc2581 admits only identity, readiness and status reads from other clients. Normal owner writes remain revision checked. A busy response requires a new review after completion.

Each attached client holds verified model strings from the last snapshot. It advertises their SHA-256 digests on subsequent snapshot requests. The owner compares the actual bytes before reusing a digest. It transfers new contents once per digest and resends all names, binding, placement and visibility data every time. The client validates received strings, reconstructs hidden and original bodies as well as replacements, and rejects missing or mismatched references. A fresh attachment starts cold. A legacy peer can still return a full state. An unchanged model placement edit may refer to current owner bytes at the checked revision. Model data on disk and normal JSON responses are unchanged. Set `COPPERFOLD_IPC_METRICS=1` to print request and response sizes and elapsed time on standard error.
