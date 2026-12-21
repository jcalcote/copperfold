# 0117 · Separate document arrangement from editing ownership

Accepted 2026-12-21 · [R03b](../specs/retro-03-windows.md)

A split can contain two schematic sheets from separate copies of the same project. A fixed schematic and PCB pair cannot distinguish those sheets. Native document windows can also contain work from several sessions.

Keep one navigation order across the workspace. Each design window arranges its existing views in a tree of splits and tab groups. Refer to live project views by owner session and editor identity. Distinguish the selected tab in each region from the single focused editor. Reconcile restored arrangements against eligible open documents. A stale layout cannot open files or transfer ownership.

Moving a tab changes its location only. A window close must identify its documents before delegating to the existing review and save paths. No window owns a separate copy of project data. Panel windows remain governed by [0116](0116-panel-layout.md).
