# 0166. Preserve a drawing as one ordered sheet object

2026-12-25 · [M8K](../specs/013-m08k.md) · [Native format](../specs/native-files.md#ordered-sheet-graphics--2026-12-25)

Store the original points of each drawing and its style, including intermediate control points, independent fill, line pattern, visibility of the stroke and opacity. A joined line has a single editable point at a bend. A polygon's last edge returns to its first point. An open line may still have a filled interior. Never create an extra visible stroke from implicit fill closure. Do not infer connected figures from coincident segments in older projects. These objects do not contribute electrical contacts or routing obstacles.

Use analytic primitives and ordered vertices as the editable geometry. Generate the tessellation and hatch segments as needed. Preserve holes with even-odd fill. Drawing order applies within the sheet drawing layer. Keep the native conductors and their labels readable over imported artwork. Source colors are resolved once, including inherited stroke colors and legacy defaults.

Use required field 29 in place of field 25 when the old list would lose information. Never store both. An older reader must stop at an unknown required field. Full style preservation also applies to templates and the shared editing API.
