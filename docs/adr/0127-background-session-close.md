# 0127 · Preserve unsaved work when a background owner exits

2026-12-21 · [W12 and W13](../specs/retro-14-session.md)

A background owner can receive edits from several adapters. Closing the launching client's input does not authorize publishing those changes to project files. Discarding them could lose another participant's work. The [public Altium MCP setup](https://docs.developer.altium.com/ad-mcp-docs/multiple-instances/) addresses live instances. Copperfold defines its local offline lifecycle independently.

On stdio EOF or Ctrl+C the background owner checks dirty documents under the command lock. For a dirty project, write and reopen a separate native project under a fresh `.eda/unsaved-<UUID>/` directory and print its manifest path to stderr. Stop accepting edits before releasing the lock. If this fails, report the location and stay available for an explicit save or retry. Clean owners exit directly. Losing an attached client has no close effect on the primary owner. A visible owner retains desktop close review.

A short-lived standalone CLI command holds the same exclusive lock but uses private connection details outside normal discovery. Its automatic save therefore covers only its own operation. A command attached to an existing session leaves changes in that session unless the caller explicitly asks to save.

The recovery copy represents native project documents. It does not carry session history, external dependencies or job state. Process death still relies on previously published files and normal interrupted-save recovery. An interrupted request may already have committed. Inspect live state or the recovery copy before deciding whether another edit is needed.
