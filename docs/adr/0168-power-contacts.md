# 0168. Separate electrical contact, power role and symbol presentation

2026-12-25 · [M8K3](../specs/013-m08k3.md) · [Review](../verification/013-m08k3.md)

An imported supply can place its contact away from its drawing origin. A library name can describe the wrong electrical role. Even a drawing used for a supply can belong to an actual component that must remain in the design.

Use the transformed active pin for attachment. Preserve source graphics and fields relative to that contact. Determine scope, drive and component participation separately using the source definition, active pin role and virtual reference. A drive assertion affects only its attached net. A style change, hidden caption or switch to plain labels must preserve connectivity.

Store the source presentation in native data for offline edits. Preserve existing native styles and require an explicit choice to substitute one for a custom drawing. Keep unsupported legacy ambiguities visible. Compare both pin groups and rendered output during migration tests because neither alone detects all losses.
