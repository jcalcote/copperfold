# Altium Designer clone workflow matrix: first slice

**Status:** Draft evidence baseline  
**Reference checked:** Altium Designer documentation available 2026-11-28

This matrix tracks the first complete board journey. “Documented” means Altium's public documentation supports the reference action; it does **not** mean our application implements it. “Provisional” means the exact user experience still needs authorized observation. Implementation status stays “planned” until a working build and repeatable evidence exist. Later Altium capabilities belong in additional rows when their slices are specified.

| ID | Workflow | Altium evidence | First-slice target | Reference confidence | Implementation |
| --- | --- | --- | --- | --- | --- |
| W01 | Create local PCB project and add documents | [Project creation](https://www.altium.com/documentation/altium-designer/creating-projects-documents) | Local project, schematic and PCB documents, Projects tree, separate saves | Documented; dialog details provisional | Planned |
| W02 | Place and edit schematic components | [Schematic capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic) | Components/Properties panels, designators, footprint binding, placement gestures | Documented; local-library panel behavior provisional | Planned |
| W03 | Wire pins and label nets | [Schematic capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic) | Wire placement, corners, junctions, labels, cancel | Documented | Planned |
| W04 | Validate schematic | [Project validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) | Supported ERC findings, Messages, object navigation | Documented; rule subset project-defined | Planned |
| W05 | Set schematic-side board constraints | [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) | Table-style first-slice constraints, save and ECO transfer | Documented; first-slice table details provisional | Planned |
| W06 | Review and apply Update PCB ECO | [PCB transfer](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document), [ECO dialog](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) | Compare, inspect, enable, validate, execute valid rows, retain failed rows; stable IDs and stale-revision rejection | Documented for visible row behavior; agent revision rule project-specific | Planned |
| W07 | Place PCB components | [Placement and routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board) | Drag, rotate, snap, connection lines | Documented | Planned |
| W08 | Route a two-layer PCB manually | [Placement and routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board) | Track/via preview and commit, layer choice, cancel, undo | Documented for core gestures; advanced route modes later | Planned |
| W09 | Run DRC and locate violations | [Board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design) | Supported DRC findings, Messages, report, navigation | Documented; rule subset project-defined | Planned |
| W10 | Configure and generate fabrication outputs | [Output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release), [OutJob generation](https://www.altium.com/documentation/altium-designer/preparing-your-design-for-manufacture-overview) | OutJob, Gerber, NC Drill, DRC report, revision manifest | Documented for Altium OutJob; revision manifest project-specific | Planned |
| W11 | Arrange supported panels | [Panels](https://www.altium.com/documentation/altium-designer/working-with-panels) | Docked, pop-out, floating, tab grouping | Documented; exact default arrangement provisional | Planned |
| W12 | Agent edits visible or background project | [Project design](../designs/altium-eda-application.md) | Same engine and revision-checked MCP commands | No Altium equivalent | Planned |
| W13 | Undo a committed agent edit in a visible project | [Project design](../designs/altium-eda-application.md), [shared command contract](commands.md) | One project-wide transaction history; undo the current tip by ID, with the action's origin shown | Project-specific concurrency behavior; Altium comparison not applicable | Planned |

For each implemented row, record the tested build, platform, fixture, observed result, and any departure in a dated evidence entry. A departure must state its impact on the Altium user's task. [Desktop workflow specification](ui.md)
