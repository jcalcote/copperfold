# 0077 · Rename project sources by document identity

Accepted 2026-12-19 · [Session](../specs/session.md#document-renaming)

A rename is an immediate project file operation. Publish the saved file under the requested name before replacing the manifest using its normal backup and atomic save. Keep the old directory entry until the new manifest is durable. A crash can leave an extra filename. Ordinary moves require same-directory hard link support. A case-only change on a case-insensitive volume can use the filesystem rename since both spellings resolve.

Preserve document IDs, directory, extension, saved bytes and pending edits. Carry the new path into undo and redo snapshots. Reverse a rename by renaming again. Embedded drawing titles use normal drawing edits.

Keep the Git index untouched. Copperfold already considers paths in both HEAD and the current manifest for a project commit, so Git can detect the move. Block staging conflicts and ignored destinations for tracked files. With Git case folding enabled use an intermediate name and separate commits. Historical restore and merge across different document lists still require a separate checkout.
