# 0105 · Route group actions by live session

Accepted 2026-12-21 · [R02c](../specs/retro-02-groups.md) · [session](../specs/session.md)

Two separately saved directories can contain the same project, document and component UUIDs. These identifiers express persistent design relationships. Alone, none can select which live editor to update.

Keep the existing owner per project and identify its views with the owner's session ID and local view key. A single Projects tree, document navigation and free file set serve the group. Preserve each project's own tool state, undo chain and client connection during activation. A focused project can differ from the active editor. Resolve each command against its intended owner, including close review and every asynchronous result. Explicit command-line and MCP paths retain their own identity and never follow desktop focus.

Collect modified owners and independent files before destructive group operations. Validate revisions again after saves and stage discards under local owner locks before applying them. A partially successful Save All remains a collection of per-document saves. Report retained saves and remaining work on failure. Closing a secondary view must not discard work held by a separate primary owner.
