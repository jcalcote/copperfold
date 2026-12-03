# 0010. Track saved document contents in the project owner

Accepted 2026-12-03.

A project can have an unsaved schematic and a saved PCB at the same session revision. Undo can restore saved contents while increasing the document revision. An attached client can also save while the desktop is idle.

The project owner keeps the last successfully saved model for each document and a set of modified document IDs. Content comparison excludes the concurrency revision. Save records a new baseline only after the writer succeeds. Save All uses the existing journal for the dirty subset. The desktop queries modified IDs even when the project revision is unchanged.

A close review sends the save and discard choices together at the reviewed revision. The owner validates the proposed restored model, writes the selected documents, then installs the discarded documents’ saved contents as a single undoable change. Other attached clients see that change. A stale review or a failed write keeps the editor open. The existing interrupted-save journal governs filesystem recovery. Holding the saved model costs one additional project snapshot in memory.

Project membership, open tabs, tree focus and object selection have different lifetimes. The desktop owns the latter three. Closing a tab leaves the native member in its project. [Session contract](../specs/session.md) · [Power IO acceptance](../verification/document-selection/README.md)
