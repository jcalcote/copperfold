# 0116 · Keep panel layout separate from project and document ownership

Accepted 2026-12-21 · [R03a](../specs/retro-03-panels.md)

A working desktop can span several native windows and several projects. A panel has one place in a layout. Each dock edge or floating window hosts tab stacks and splits. Moving the panel changes its host after drawing the current frame so a widget cannot be registered in two layers at once. Retain the location of closed and temporarily ineligible panels. Keep data, edit buffers and command targets bound to the correct owner as the user switches between editors.

Keep explicit presets separate from automatic desktop snapshots. Save geometry and panel arrangement independently of document activation. Applying a layout must not reopen an intentionally closed document. Import existing local layouts, keep named presets and share portable arrangements as Copperfold layout files. Reject unreadable state without silently overwriting it.

[Working with Panels](https://www.altium.com/documentation/altium-designer/working-with-panels) and [System preferences](https://www.altium.com/documentation/altium-designer/preferences/system), read 2026-12-21. Host window placement, compositing and keyboard focus depend on the operating system. Record native results per platform.
