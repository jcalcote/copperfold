# Filter expressions

Copperfold 0.14 source build · 2026-12-26 · [M9](specs/014-m09.md) · [Guide](for-altium-users.md#find-similar-objects-and-reuse-filters-current-source-build)

The desktop, CLI filter and `eda.filter_objects` use the same [engine](../crates/eda-engine/src/filter.rs). The table describes Copperfold's supported subset, based on [Find Similar Objects](https://www.altium.com/documentation/altium-designer/using-find-similar-objects-tools) and [Working with the Query Language](https://www.altium.com/documentation/altium-designer/query-language), checked 2026-12-26. The public language is broader. The compatibility choices below apply to Copperfold only.

## Try Power IO

| Expression | Expected result on the routed fixture |
| --- | --- |
| `IsPart And Designator Like 'J?'` | Schematic J1, J2 and J3 |
| `InComponent('J3')` | Four J3 pads on the board |
| `IsTrack And InNet('GND')` | Ground tracks |
| `(IsPad Or IsVia) And InNet('GND')` | Ground pads and ground vias |
| `IsPad Or (IsVia And InNet('GND'))` | Every pad, plus ground vias |
| `AsMM(HoleDiameter) > 0` | Drilled items |
| `IsTrack And AsMils(Width) >= 10` | Tracks at least 0.254 mm wide |
| `Has(Net) And Not (Net Like 'G*')` | A defined net whose name does not start with G |

## Supported grammar and binding order

The rows below run from highest to lowest priority. Use parentheses to make combinations explicit.

| Syntax | Meaning | Example |
| --- | --- | --- |
| `( … )` | Group a complete expression | `(IsTrack Or IsVia)` |
| Predicate, comparison or boolean literal | Evaluate a typed test on one row. Text accepts `=`, `<>` and `Like`. Flags accept `=` and `<>`. Numbers accept `=`, `<>`, `<`, `>`, `<=` and `>=`. | `Locked = False`, `Rotation <> 90`, `IsPad`, `True` |
| `Not` | Invert the next test | `Not IsPad` excludes every pad |
| `And` | Both tests must pass | `IsPart And Selected` |
| `Or` | Either test may pass | `IsWire Or IsJunction And Selected` includes all wires |

Use single quotes for text. Double a literal apostrophe, as in `Value = 'D''Arcy Ω'`. Only `Like` treats `*` as zero or more characters and `?` as one. Equality compares these characters literally. Keywords and ordinary text ignore ASCII case. Wildcards perform Unicode lowercase matching. Imported exact-name projects preserve case for nets and the names of net labels and power ports.

Use decimal numbers without scientific notation. Rotation uses degrees. Wrap lengths explicitly in `AsMM(...)` or `AsMils(...)`. Comparisons round to native coordinates (0.0001 mil). Imported nanometre overrides do not provide additional query precision. Scalar literals allow up to six fractional places and magnitude 10¹⁰. Find Similar also accepts a suffix such as `10mil` or `0.254 mm` in a length field.

A missing field fails a comparison, including inequality. `Not` inverts a complete result, so guard negatives with `Has(field)` to exclude missing values. Find Similar generates this guard for Different. `Selected` and `Has(Selected)` require an interactive selection snapshot. The CLI and MCP report an error for either. An explicit Apply resamples the selection. A refresh after an edit or Undo reuses the original snapshot.

## Addressable fields

| Field or function | Coverage |
| --- | --- |
| `All`, `True`, `False`, `ObjectKind` | One result per independently addressable row. Use `ObjectKind = 'Part'` for schematic components. |
| Schematic kinds | `IsPart`, `IsWire`, `IsJunction`, `IsBus`, `IsBusEntry`, `IsNetLabel`, `IsPowerPort`, `IsPowerFlag`, `IsPort`, `IsSheetSymbol`, `IsSheetEntry`, `IsParameterSet`, `IsBlanket`, `IsCompileMask`. The parameter set and blanket tests also include the corresponding imported directive kinds. |
| PCB kinds | `IsComponent`, `IsPad`, `IsVia`, `IsTrack`, `IsArc`, `IsFill`, `IsRegion`, `IsString`, `IsPolygon`, `IsKeepout`, `IsDimension`, `IsMask`, `IsPaste`, `IsSlot`, `IsCutout`, `IsTeardrop`, `IsMountingHole`. Polygons exclude shelved pours. |
| Text | `Name`, `Designator`, `Symbol`, `Footprint`, `Value`, `Comment`, `Sheet`, `Layer`, `Net`, `Owner`, `Source`, `IO`, `Shape`, `Pour`, `PinName` where defined. Comment falls back to the part value. Pin and pad numbers use Name. |
| Relationship keys | `SymbolId`, `FootprintId`, `SheetId`, `NetId`, `OwnerId`, `LayerId`. Find Similar can emit a key when different owners, layers or definitions share a name. Keys are project-specific. LayerId is the decimal copper mask in quotes. |
| Membership | `InNet('GND')`, `InComponent('J3')`, `InAnyNet`, `InAnyComponent`, `OnLayer('Top Layer')`, `ExistsOnLayer('Bottom Layer')`. OnLayer compares the assigned layer. ExistsOnLayer includes a spanning object. A pad may belong to both a net and a component. Free means outside a component. |
| Numbers | `Rotation`, `Vertices`, `Priority`. Length fields include `X`, `Y`, `Width`, `Height`, `Length`, `Diameter`, `HoleDiameter`, `Clearance`, `Gap`. Coordinates refer to the placement anchor or first point. Width on schematic wires requires a stored override. |
| Flags | `Locked`, `Selected`, `Mirrored`, `Collapsed`, `Jumper`, `Custom`, `TentedTop`, `TentedBottom`. Also `IsJumperComponent`, `IsCustomShapePad`, `IsCustomPadShapeOnLayer('Top Layer')`, `IsSMTPin`, `IsThruPin`. |
| Test points | `IsTestpoint`, `Testpoint`, `IsFabTestpoint`, `IsAssyTestpoint`, `TestpointFab`, `TestpointAssy`, `TestpointTop`, `TestpointBottom`, `TestpointFabTop`, `TestpointFabBottom`, `TestpointAssyTop`, `TestpointAssyBottom`. |
| Project libraries | Symbol pins use `IsPin`. Footprint rows use `IsPad` or ObjectKind with Pad, Hole, Line, String, Window, Keepout, Mask, Paste, Overlay, Copper, Drawing, Assembly or Courtyard. Results refer to a definition and revision. Row numbers are temporary. |

The desktop additionally enforces visibility and Selection Filter settings. The saved-data evaluator has no canvas. There are no implied parent, child, net or sheet-instance expansions. A physically repeated sheet retains its source-document identity. Internal symbol graphics, pin subshapes, component text without separate IDs, primitive subsegments, rooms, bodies, template colors, fonts, harness metadata, computed polygon areas and full pour settings are outside this subset. An absent property is omitted from the template. Expressions beyond 4096 UTF-8 bytes, 256 tokens or 32 nested terms, arithmetic and unsupported functions give a diagnostic. Rule creation, the instant Filter toolbar and spreadsheet edits are separate workflows.
