# 0086 · Store design parameters with the project

Accepted 2026-12-21 · [R01b](../specs/retro-01-options.md)

A user can edit design metadata at creation and later through Project Options. Carry these ordered name/value pairs in a validated manifest extension. Reuse the native quoted string encoding for the JSON payload so punctuation does not become syntax. Only the manifest is dirty when values change. Existing projects without this section continue to display literal title fields.

Keep references such as `=Designer` in the sheet. Resolve them at rendering time against the current manifest, once per field. Canvas and schematic PDF use the same resolution and title line fitting. This preserves the original reference after deletion and lets undo restore its value. Avoid automatic substitution in electrical names or output paths.

The default document directory belongs to the local user. Never copy this setting into a portable project.
