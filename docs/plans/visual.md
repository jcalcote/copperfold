# Desktop visual conformance

2026-12-22 · after retrospective 0.5 and before retrospective 0.6. [Review and evidence](../verification/visual.md). Serial work. Keep product changes local. Compare public desktop footage with disposable Copperfold fixtures only.

## V1 · Common appearance and schematic grid
65f9caf · [contract](../specs/visual-v1.md) 643839e4 · accepted 819abebe, see review.

## V2 · Panels
4bdee91 · [spec](../specs/visual-v2.md) 10d4abf2 · reviewed 0929f77e · panel chrome, docking commands, shared toolbars and search.

## V3 · Projects
54e8aee · [spec](../specs/visual-v3.md) 1736596c · reviewed 14d34d9f · compact hierarchy, file and status icons, focus and empty state.

## V4 · Create Project
6456cd2 · [contract](../specs/visual-v4.md) 8250d33e · reviewed c8b12851 · local template and destination selection, creation and first document.

## V5 · Editor
15f9216 · [contract](../specs/visual-v5.md) 6af8fdee · reviewed 2b29571f · tabs and floating editing commands, preserve DC-253.

## V6 · Properties
1ce20da · [contract](../specs/visual-v6.md) ad25d64e · reviewed e5e75448 · document and selection properties and page setup. Also rebuild Preferences navigation as a searchable, collapsible category tree with a selected settings page, per author reference 162052. Distinguish global user settings from document Properties.

## V7 · Components
0bf372f · [contract](../specs/visual-v7.md) 59276855 · reviewed 66c166d8 · search, filtering and results with local and supplier capabilities distinguished.

## V8 · Visual regression
a0a652c · [contract](../specs/visual-v8.md) 73ab0ad5 · reviewed d48f0370 · repeatable screenshot checks across the integrated journey.

### V5 interaction reference · 2026-12-22

Apply the author's [Santos and Aguiar Drag-And-Dock pattern](https://plopcon.org/proceedings/plop/2006/Connection_to_the_Earth/a25-santos.pdf) sections 6–7. A mediator resolves the recipient, which validates placement, indicates the destination and supplies the precise drop. [Altium panel guides](https://www.altium.com/documentation/altium-designer/working-with-panels) apply to tools. [Visual Studio guides](https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio) illustrate a provisional solution for document regions. Preserve separate tool and editor destinations. Give users a visible moving tab, center stacking, supported side splits, indicated insertion and honest outside-window feedback. Preserve DC-253 release authority and compositor limits. Use the V3 icons on matching toolbar actions per enlarged File screenshot.
