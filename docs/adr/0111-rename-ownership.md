# 0111 · Preserve the open design through a file rename

Accepted 2026-12-21 · [Rename](../specs/retro-02-save.md) · extends [0077](0077-document-rename.md) and [0106](0106-local-group-files.md)

A designer renaming a project expects to continue editing the same design. Keep its writer and live history through the change. Protect saved files and the new paths while installing the renamed entries and updating links. Identify references by physical path because separately open copies can share member IDs. Preserve pending membership changes independently of the saved group file. Keep the default simulation setup associated with the project. Refuse a change that would break a known consumer or acquire another setup.

Record an intent before changes that span files. Retire only verified paths and preserve uncertain copies for explicit repair. An interruption can leave multiple files. The marker identifies a reconciliation task and cannot recover unsaved edits after process death. Require clients to reconnect when the manifest moves. Preserve the original tracked paths for scoped Git review across repeated renames. Group changes remain separate because a group can span multiple repositories.

[Altium Document Renaming](https://www.altium.com/documentation/altium-designer/managing-project-documents), checked 2026-12-21, supplies the interaction. Local ownership, recovery and commit scope are Copperfold decisions.
