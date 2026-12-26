# 0189 · Menu and toolbar resources

2026-12-26 · [M4](../specs/014-m04.md) · [Shortcut ownership](0188-shortcut-ownership.md)

A designer may want the same operation on several bars, with changes to one caption or shortcut reflected everywhere. A second designer may want separately named variants. [Altium's public customization guide](https://www.altium.com/documentation/altium-designer/configuration-customization) distinguishes linked commands from duplicated definitions.

Within each editor, store the action definition separately from each menu or toolbar occurrence. Share the identity when linking. Create a new identity when duplicating, with shortcut slots initially free. Store nested menu structure by value. Copying a toolbar can therefore retain the original command links without sharing its structure. Restore composition independently from shared action metadata. Removing an occurrence leaves the definition usable. Removing a custom definition removes its occurrences and releases its keys.

Use the same command eligibility checks and dispatch for every entry. Retain stable built-in action identities even if captions change. An imported user resource can refer only to supported actions and images. Validate the editor's resource set and shortcut ownership together before activating it. Moving the profile must not enable arbitrary executable content. Keep physical workstation layout and project data separate.
