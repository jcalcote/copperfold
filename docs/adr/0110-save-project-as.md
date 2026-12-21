# 0110 · Save a project under another name

Accepted 2026-12-21 · [S4 and C1–8](../specs/retro-02-save.md) · [open projects](0105-open-project-sessions.md) · [groups](0106-local-group-files.md)

A designer needs an independent working copy that opens in place of the original. A second manifest beside the original would share documents and local recovery data. Use a new directory and project identity. Keep persistent member IDs so the schematic, PCB, drawings, constraints and release jobs can still refer to the same design objects. Require a self-contained copy with all recorded inputs. The public Save Project As description specifies the replacement. The directory and dependency rules are Copperfold decisions.

Check local edits independently of disk state. Some editor drafts have yet to reach the engine. The ordinary project fingerprint omits files such as simulation setups and job inputs. Verify each dependency and the reviewed file set before adopting the staged copy.

The replacement gets a fresh session. A client attached to the old project must explicitly connect again. Update group membership in memory. Publishing the group in the same operation could save unrelated changes. Keep the two decisions separate.

Apply the sensitive filename checks to required attachment and Copy Files roles as well as ordinary folder discovery. Report the flagged path and refuse the copy. Silently excluding the dependency would yield an incomplete project. This check recognizes suspicious names. It cannot determine whether arbitrary user-authored documents contain confidential information.

Before changing the active owner, compare pending editor settings with what the editor would actually persist. For a simulation this includes selected plot traces. Refuse active editing tools with uncommitted state and explain how to finish or cancel them.
