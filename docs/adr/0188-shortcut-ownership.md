# 0188 · Shortcut ownership

2026-12-26 · [Editor contract](../specs/014-m03.md)

A combination can start one command on the schematic, start another on the PCB and control an active tool. Keep the editor and current interaction stage as part of dispatch. Each supported command has a stable identity shared between gestures, menu entries and toolbar affordances. Changing the displayed caption should preserve assignment.

Keep global actions protected. Resolve collisions between primary and alternative shortcuts within the editor and show the displaced action. Persist a takeover as one operation, including the removal of the displaced default. Explicit clearing must survive upgrades and profile transfers. Reject ambiguous stored assignments before activation. Neither project revisions nor engineering undo record changes to desktop input.

The public [shortcut guidance](https://www.altium.com/documentation/altium-designer/shortcut-keys) describes conflict feedback. Assignment persistence on command confirmation and the recovery policy are local choices. Extending the catalog requires checking both reserved chords and links to existing user commands.
