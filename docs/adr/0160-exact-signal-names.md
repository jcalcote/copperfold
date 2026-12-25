# 0160. Keep exact electrical names on KiCad project conversion

2026-12-24 · [M8H and dated public references](../specs/013-m08h.md) · IO-001/002 · DC-423

Case folding during import can short independent circuits. A project must also retain the comparison used to check its wiring after the KiCad files are gone. Use the manifest's existing `extension.schematic_connectivity` section, including for loose design imports. An older reader rejects an unknown mode before it can recompile with different rules.

| Stored mode | Identifier semantics | Wire contact semantics |
| --- | --- | --- |
| Section absent | Existing legacy compiler, including prior KiCad imports | Existing drawn vertices |
| 1 | Ordinary native sheet scope and existing power-name handling | Ignore inline handles |
| 2 | KiCad exact names for imported and newly placed identifiers | Same drawn vertices as earlier KiCad imports |

Keep this a project invariant. The import report and label editor identify case-sensitive behavior. There is no conversion switch. A local label meets a global identifier or hidden supply with the same name at a site on its own sheet. Its other local aliases do not propagate to unrelated sheets. Resolve entries against the actual instance. Compare schematic and board groups by physical reference and pin, counting common package pins once per net. A slash in an identifier never supplies an instance boundary. Compiled names that collide on different local networks use the existing stable object suffix. Resolve classes and exact custom net rules to board IDs, and block ambiguous board tables for review.

Decode source electrical fields at their parsing boundary. Keep decoded Unicode and whitespace in native strings. Interpret balanced `~{…}` as both part of the identifier and a caption span. Explicit overline remains an independent drawing style. In graphics, a tab appears as an arrow and a name containing only spaces as dots. The editor accepts pasted characters and shows escaped whitespace for inspection. The KiCad 10.0.6 XML controls in [the contract](../specs/013-m08h.md) also informed these checks.

- `P{quote}Q`, `P{dollar}Q`, `P{brace}Q` and `P{tab}Q` join the corresponding literal characters. `P{return}Q` joins `PQ`. Reject an empty result and identify the source.
- Preserve structural markup and report unsupported formatting. KiCad's XML rendering can lose distinctions. For example, `P{brace}space}Q` and `P Q` can print alike yet remain separate. Decode once and warn on nested escape spellings. KiCad treats slashes specially. After decoding, encode schematic slashes as `{slash}` and resolve remaining `{slash}` tokens unless preceded by `~`, `_`, `^` or `$`. Thus `P{brace}slash}` joins `P/`, `~/` joins `~{slash}`, and `X{dollar}/Q` joins `X${slash}Q`. Keep grouped buses and aliases for M8I.
- At sheet entries prefer label positions outside the sheet rectangle. Paint the opaque sheet background first so that labels remain visible and users can select the caption separately from its electrical anchor.
- A legacy custom supply lacking a power declaration requires consistent embedded and placed power references, no footprint, matching values and a single numbered, hidden, zero-length power input at the origin. Check the placed pin against the active body. Report the resulting global power port. A physical symbol with an implicit supply retains its package. Do not infer an ERC driver or a PCB component from this conversion.

[Regression builders](../../crates/eda-engine/tests/kicad_names.rs) and [power controls](../../crates/eda-engine/tests/kicad_options.rs) cover save/reopen, class and rule membership, editing and ECO. See [review](../verification/013-m08h.md) for independent verification and remaining gaps.
