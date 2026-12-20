# 0079 Independent drawing documents

Accepted 2026-12-19. [Draftsman setup](https://www.altium.com/documentation/altium-designer/draftsman/setting-up) and the [PCB drawing tutorial](https://www.altium.com/documentation/altium-designer/tutorial/pcb-drawing) treat drawings as source documents.

Store each drawing as a versioned JSON .edadwf project document identified by UUID, using normal manifest, save journal, history and revision tracking. Keep output preferences in the job. Read embedded development drawings until an edit migrates them together. Keep the old file on Save As. Rename moves the file. Both preserve identity. Single-board projects determine the only eligible source. The shared session owns undo and discard.
