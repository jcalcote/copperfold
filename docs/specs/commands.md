# Shared engine commands: first slice

**Status:** Proposed contract  
**Scope:** One open project owned by one session; desktop, CLI, and MCP are adapters to this contract.

Altium defines the visible editing workflow, validation, and ECO review. The concurrency envelope below is project-specific because Altium has no agent-attached session. [Altium validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Altium ECO](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Identity, revisions, and snapshots

- IDs are lowercase canonical UUID text at protocol boundaries and 16 bytes in native records. Object and document IDs are stable across save/reopen. See [domain.md](domain.md).
- `ProjectRevision` is `{session_id: UUID, sequence: u64}`. `session_id` is newly generated when the owning process opens the project. `sequence` starts at zero and increases by one for each accepted design mutation, including undo. Thus a token from a closed owner can never authorize a mutation in a later owner, even when unsaved edits were discarded.
- Each document has a persistent `document_revision: u64`, incremented once per accepted transaction that changes it. A save does not increment it. On load, the stored value is authoritative for that document. An ECO records its input document revisions; a fabrication run records the checked revision token **and** document revision vector so the result remains traceable after the owner exits.
- A query reads one consistent snapshot. Its result includes `ProjectRevision`, the requested document revisions, and source revision keys for derived views. A client must re-query after a `StaleRevision` error. The engine does not silently retry a mutation against newer state.

## Request and result envelope

Every query has `request_id: UUID`, `project_id: UUID`, `operation`, and typed arguments. Every mutation additionally has `expected_revision: ProjectRevision`. The GUI fills this from its current session snapshot at dispatch time; CLI and MCP callers supply the revision they observed. An absent expected revision is `MissingRevision`, not “latest.”

A successful query returns `request_id`, `project_revision`, `document_revisions`, `value`, and optional `findings`. A successful mutation additionally returns `transaction_id`, `previous_revision`, `new_revision`, `changed_object_ids`, `changed_document_ids`, and findings calculated from the committed state. Findings include `rule_id`, `severity`, affected object IDs, optional document and coordinates, and an explanation. Errors return a stable code, human-readable message, affected IDs, and the actual revision when relevant. No error may report success after partial mutation.

## First-slice operations

| Operation | Required arguments beyond envelope | Result / effect |
| --- | --- | --- |
| `project.get` | None | Project and document tree, IDs, types, paths, dirty flags, revisions. |
| `document.get` | `document_id` | Document metadata and typed objects, paged when requested. |
| `object.get` | `object_id` | Object properties, location, relationships, and revision. |
| `object.find` | `document_id`, type/filter, page cursor | Stable-ID discovery for people and agents. |
| `schematic.add_component` | sheet ID, symbol ID, position, rotation, designator | New component and pin-instance IDs; one undo item. |
| `schematic.set_component` | component ID and changed fields | Designator/value/footprint binding update, preserving component ID. |
| `schematic.place_wire` | sheet ID and ordered integer-unit vertices | Wire segment IDs and derived connectivity update. |
| `schematic.place_net_label` | sheet ID, anchor, name | Label ID and derived connectivity update. |
| `constraints.set` | scope ID, supported rule ID, typed value and unit | Constraint-state update. |
| `eco.propose` | schematic/PCB IDs | Read-only proposal with input revisions and row IDs. |
| `eco.validate` | proposal ID and enabled row IDs | Read-only per-row results and dependency status. |
| `eco.execute` | proposal ID and enabled row IDs | Valid rows execute as one transaction; invalid rows stay pending; [eco.md](eco.md). |
| `pcb.move_component` | component ID, position, rotation, side | Placement update, not footprint-library mutation. |
| `pcb.commit_route` | PCB ID, net ID, layer/width, ordered vertices and via transitions | One route transaction; preview points are never committed commands. |
| `checks.run_erc` | schematic scope | Read-only findings from one snapshot. |
| `checks.run_drc` | PCB ID, ruleset ID | Read-only findings from one snapshot. |
| `history.undo` | expected revision, transaction ID | Reverses the current tip transaction as one new mutation. |
| `document.save` | document ID | Persists one dirty document; does not change design revision. |
| `project.save_all` | None | Saves dirty documents sequentially; returns per-document outcomes. |
| `outputs.generate` | output-job ID, destination path, checked revision | Generates reports, Gerbers, drill, and manifest from one checked snapshot. |

`project.create`, `document.add`, and library-object creation use the same mutation envelope once the project owner exists; their detailed form is fixed by the native file and fixture specs. The first desktop slice must expose these actions even if CLI/MCP initially use only project/document queries and editing operations. No UI gesture may bypass the engine to modify authoritative model data.

## Commit versus finding

- Reject before commit: stale revision; unknown ID; wrong object/document type; malformed geometry; unit overflow; missing required library object; impossible pin-to-pad binding; duplicate persistent ID; unsupported required file record; violated internal invariant. Return an error and keep the previous revision and undo history.
- Commit and report findings: duplicate visible designator, missing footprint binding on an otherwise editable component, unconnected required pin, incompatible electrical pin types, unrouted net, insufficient copper clearance, narrow track, or other DRC violation. These are design states a user must be able to create and correct. Altium's validation and DRC report such conditions while editing remains possible. [Schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design)
- ECO execution is special: rows with failed mapping or missing dependencies remain unapplied; independent valid rows may execute. `StaleEco` rejects every row. See [eco.md](eco.md).
- A command that does not change authoritative state returns a no-op result with the unchanged revision and no undo item. A route preview, selection change, pan, zoom, or panel move is transient UI state, not a design command.

## Serialization, undo, and long operations

The owner serializes commits in arrival order. Queries may run concurrently only against immutable snapshots. A long read operation pins its input revision and returns that revision with its result. If a long mutation cannot commit against its original revision, it fails as stale. Progress events identify `request_id`, phase, completed work, and total work when known.

The first slice uses one project-wide linear transaction history because one ECO can touch several documents and an MCP edit must be undoable from the visible desktop. `history.undo` requires the current revision and the ID of the latest transaction; it never silently undoes an older or another actor's intervening edit. The GUI labels the pending undo with its action and origin (desktop, CLI, or MCP). Undo selection and conflict presentation may be refined later without changing this engine rule. History is in-memory for the owning session; saved local versions provide recovery after close. This project-specific concurrency rule has no Altium counterpart and is recorded as a deliberate first-slice difference in the workflow matrix.

## Contract cases

1. Two clients read revision R. A desktop command commits at R, producing R+1. The MCP command carrying R returns `StaleRevision`, with no changed IDs or undo item.
2. Place a component with a duplicate designator. The edit commits, then ERC reports the duplicate. Fixing the designator clears the finding.
3. A malformed pad mapping request returns `InvalidMapping` before commit. An unbound footprint may exist as an editable schematic state and yields a finding.
4. Undo the latest agent edit in the visible session. The object reverts, a new revision is broadcast, and both CLI and MCP query the same result.
5. A background save persists the current document revisions. Reopening creates a new `session_id`, so an old expected-revision token is rejected even if its sequence equals the new session's sequence.
6. Run DRC at revision R, then edit to R+1. The R result remains labeled R and cannot be misrepresented as current. Output generation requires an explicit checked revision and records the source document vector.
