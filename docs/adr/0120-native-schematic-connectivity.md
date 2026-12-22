# 0120 · Qualify label and supply matching by project generation

2026-12-21 · Qualifies [0026](0026-power-ports.md) for new native designs. See [R06](../specs/retro-06-wiring.md), [Creating Circuit Connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) and [Project Options](https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options), reviewed 2026-12-21.

A disconnected ordinary label can have the same text as a power port. Treating the text as a single key can short two islands during compilation and PCB transfer. Changing the interpretation of existing files on open could instead disconnect working circuits.

New native projects set `mode = 1` in the manifest section `[extension.schematic_connectivity]`. Omission preserves the existing rules, including vertex contacts, supply lookup and unnamed net fallback. KiCad conversion deliberately omits the setting and retains its own sheet flags. Unknown modes fail on load. No save or page edit upgrades a project.

- Ordinary labels match case-insensitively within their sheet, except when Automatic selects Global scope. There they also link across independent sheets. Explicit power ports and hidden supplies use a separate global exact-name key. Wiring can join these namespaces.
- Distinct islands can carry identical display names. Preserve source names and identities. Block ambiguous PCB net updates until the source is resolved. Unnamed multi-pin groups derive a compiled name from the lexically first designator and pin number.
- A collinear handle inside an uninterrupted run does not join a crossing. Wire ends, corners, explicit junctions, terminals and visible pins still make contact. Refuse a new ambiguous scalar label or power-port attachment, including a change that strands such a label at a crossing. Power flags remain passive.

The mode belongs to the destination project. Sheet attachment inherits that project's scope and interpretation. A standalone sheet has no project mode of its own. Cross-version editing in an older executable that ignores this extension is unsupported.
