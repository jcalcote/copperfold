![Copperfold](docs/images/copperfold-banner.png)

# Copperfold EDA

Copperfold is a free, open-source schematic and PCB editor for Linux, Windows and macOS, written in Rust. Draw a circuit, simulate it, review changes before transferring them to the board, and generate manufacturing files. The desktop, command line and built-in MCP server work on the same project.

Copperfold is an independent project. It is not affiliated with, sponsored by or endorsed by Altium. The editor follows familiar Altium Designer conventions. It uses its own project format and can import supported KiCad projects. Native Altium file import and export are still planned.

[Website](https://jcalcote.github.io/copperfold/) · [Component atlas](https://jcalcote.github.io/copperfold/atlas/) · [Download the latest preview](https://github.com/jcalcote/copperfold/releases/latest) · [Build your first board](docs/verification/logic-light/README.md) · [Join Discord](https://discord.gg/G2psDGFWH2) · [Report a bug](https://github.com/jcalcote/copperfold/issues)

![Power IO in split view, with its schematic on the left and the routed two-layer PCB on the right](docs/images/desktop/power-io.png)

<!-- parity:start -->
## Progress toward 1.0

The development branch tracks **143 workflows in 13 areas**. The [latest download](https://github.com/jcalcote/copperfold/releases/latest) may have fewer features. The latest audit snapshot is dated 2026-12-28.

| Workflow status | All tracked | Required for 1.0 |
| --- | ---: | ---: |
| Verified | 42 | 42 |
| Implemented | 4 | 4 |
| Partial | 82 | 76 |
| Absent | 4 | 0 |
| Deferred | 11 | 0 |
| **Total** | **143** | **122** |

Verified means the recorded example passed its design and interaction checks. Scope is still open for 10 workflows. Counts cover the inventoried tasks only.

[Interactive dashboard](https://jcalcote.github.io/copperfold/progress/) · [Guide for Altium users](docs/for-altium-users.md) · [Roadmap](docs/plans/road-to-1.0.md) · [Workflow inventory](docs/parity/README.md)

Know a workflow that behaves differently? Choose **Report a discrepancy** on the dashboard or [open an issue](https://github.com/jcalcote/copperfold/issues/new) for a missing task.
<!-- parity:end -->

## Preview status

The [0.16.0 developer preview](https://github.com/jcalcote/copperfold/releases/tag/v0.16.0) link is staged for publication. [Try a board revision](docs/releases/0.16.0.md#try-a-board-revision) on Power IO. Move a track, find and repair a broken connection and compare the new Gerber with the original. Review check coverage and variant outputs before creating a local release. Always inspect the generated files independently. Imported pours can differ even when there are no pending engineering changes.

For a published build use [GitHub Releases](https://github.com/jcalcote/copperfold/releases/latest). See the [0.15.0 notes](docs/releases/0.15.0.md) for project recovery, hatched copper and enclosure checks. The [0.14.0 desktop preview](https://github.com/jcalcote/copperfold/releases/tag/v0.14.0) includes [bulk editing](docs/releases/0.14.0.md#try-a-bulk-edit). For KiCad designs see the [0.13.0 import walkthrough](docs/releases/0.13.0.md#try-an-import).

## Get started

**Filename change in 0.11.0.** New Copperfold projects use `.cfproj`, schematics use `.cfsch` and PCBs use `.cfpcb`. Older projects still open and keep their existing filenames when saved. Use the file as named in your download. If a guide shows `.cfproj` and you have the 0.10.0 archive, look for `.edaproj`.

Already have a KiCad design? Start with [the Import Wizard](https://jcalcote.github.io/copperfold/start/projects/) and compare the schematic connections with the board before continuing in Copperfold.

### Run a download

**Back up your entire project before saving with a newer build.** Keep your existing installation. From 0.13.0 or earlier, download the latest published archive manually. Extract each archive into a fresh folder. Keep the bundled ngspice simulator with the application.

- On Linux x86-64 run `./copperfold`. On Windows x86-64 open `copperfold.exe`. On Apple silicon move **Copperfold.app** to your own Applications folder and open it there.
- Stay portable or choose **Help → Install Copperfold…** for a per-user copy. Use the new shortcut and keep working copies of the examples outside the installation.
- Starting with 0.14.0, the desktop checks GitHub at startup by default. Cancel and use **Help → Check for Updates…** later. **Update now** verifies the matching download against a signed manifest. After restart choose **Done** in 0.15.0 and later or **Keep previous** in 0.14.0. **Help → Installation & Recovery…** can roll back the program. Your documents keep their saved changes.

New features may require a newer file format. Saving an older project keeps its filenames but may prevent an earlier application from opening it.

Linux tests used locally signed update packages. Public delivery of 0.16.0 and native Windows and macOS installation remain unverified. Windows Smart App Control may block the unsigned executable. The Mac app lacks Developer ID signing and notarization. Respect OS restrictions. See [installation and recovery](docs/for-altium-users.md) for the manual fallback.

Choose **New Project…** to start from scratch. The location you select is the parent folder for the new project directory. Choose **Open Project…** to open an existing `.cfproj` or legacy `.edaproj`.

| To try… | Open in the extracted folder |
| --- | --- |
| Comparing eight physical channels, a bus and an SPI harness | **Channel Demo/controller.cfproj** |
| Routing four signals across a four-layer board | **Bus Demo/bus.cfproj** |
| Following signals across Sheet1 and Receiver | **Hierarchical Bus/bus.cfproj** |
| A completed two-layer board | **Power IO/power_io.cfproj** |
| A small LED circuit | **Catalog Power IO/design.cfproj** |
| Filter response and waveform cursors | **Filter/Filter.cfproj** |
| Relay supply sweep | **Relay/Relay.cfproj** |
| An AC simulation | **Generic RC/rc.cfproj** |
| The offline library catalog | **Generic Components.html** |

### Run from source

From the repository root with Rust installed through rustup, run the following command. The [toolchain file](rust-toolchain.toml) selects the Rust version.

```sh
cargo run --locked -p copperfold
```

Install ngspice on your `PATH` for simulation. On Linux, `python3 scripts/install_linux_desktop.py target/debug/copperfold` installs an application-menu entry and icon for the built executable.

### Work with multiple projects

Choose **File → Open Project** again or drop several local `.cfproj` files into the window. The Projects panel lists them under **Project Group 1**. Press **Ctrl+Alt+O**, choose **All Projects**, and Ctrl-click sheets from different projects. The last selected sheet becomes active. Use **Ctrl+Tab** to switch between open documents.

**Ctrl+S** saves the active document. To save another project’s settings, right-click its name and choose **Save Project**. **Save All** covers every project and free document. **Window → Close Documents** keeps the projects loaded. **Window → Close All** closes the projects too. Review the checked items before confirming. Unchecked changes are discarded when the close succeeds, except for changes retained by a separate owning window.

Use **File → Save Project Group As** to put the ordered project list in a new local `.cfgroup` file. This saves references only. Keep the relative folder layout intact if you move the group. Projects on other volumes may use absolute paths. **Save All** also updates a previously saved group when membership changes. **Open Project Group** replaces the open projects after save review and keeps unrelated free files open.

**File → Recent Project Groups → All Recent Documents and Projects** shows local close history. The indexed menus show up to nine items each. Under **Preferences**, enable **General → Reopen Last Project Group** and **View → Restore open documents** independently. Both default to off. Hold Ctrl during launch to suppress document restoration. Launching a project or group by path bypasses both options. Desktop history and named tab paths stay in the user configuration directory.

Drag an independent document onto another project or one of its folders. Review the path, dependencies and connectivity before saving. **Copy** creates an independent file. **Move** saves that copy first, then excludes the original without deleting it. If exclusion fails, both projects keep their copies. Resolve the source issue and use **Remove from Project → Exclude** on the original. For a free file, **Add to Project** names the active project. Drag it onto a different project name to choose that destination.

In a project’s **SCH Library**, **Place** targets the most recently active open schematic across projects and free documents. With no sheet open, it creates a free sheet. Cross-project placement copies the logical symbol on click and leaves the footprint unassigned. Press **Esc** to cancel before placing, or undo after placing. Use **Save All** to save new symbols together with the sheet and project settings. [Project group workflow](docs/specs/retro-02-groups.md)

### Explore Power IO

Power IO has 17 parts and seven nets on a 50 × 30 mm board. The checkout examples below keep their older filenames. In archives from 0.11.0 onward use `power_io.cfproj`, `power_io.cfpcb` and `fabrication.cfoutjob` instead. On Linux or macOS, run the following commands in one shell.

```sh
board_dir=$(mktemp -d)
cp fixtures/power_io_preview/*.eda* "$board_dir/"
cp fixtures/simulation/power-io-bypass.edasim "$board_dir/power_io.edasim"
cargo run --locked -p copperfold -- "$board_dir/power_io.edaproj"
```

On Windows, copy [power_io_preview](fixtures/power_io_preview) to a writable folder and open `power_io.edaproj`. For the AC example, put [the bypass setup](fixtures/simulation/power-io-bypass.edasim) beside it as `power_io.edasim`.

1. In **Projects**, double-click **power_io.edapcb** to open the board alongside the schematic tab. Right-click the schematic tab and choose **Split Vertical**. Activate the schematic, choose **Tools → Cross Probe** and click pin 1 of **J3**. The board centers on the corresponding +5V pad. Press **Esc** to finish.
2. Activate the PCB and press **3** for 3D layout. Hold **Shift** and drag with the right mouse button to orbit. This example has no component bodies, so you’ll see the bare board. Press **2** to return to layout.
3. If the view is split, right-click a document tab and choose **Merge All**. In **Projects**, double-click **fabrication.edaoutjob**. Confirm the assembly variant, then scroll to **Output Container** if needed and choose **Generate content**. Inspect the generated files.

To try transferring a schematic to an empty PCB, copy [power_io](fixtures/power_io) instead. Choose **Design → Update PCB Document**, validate the engineering change order (ECO), then execute it. [Power IO walkthrough](docs/verification/gate4-power-io/README.md)

During placement or routing, press **Tab** over the canvas to pause for Properties. Press **Shift+F1** for shortcuts available at that step. [Desktop controls](docs/specs/ui.md)

To build a board yourself, follow the [illustrated Logic Light walkthrough](docs/verification/logic-light/README.md). It covers placing five parts, wiring, routing a via, and generating a bill of materials and fabrication files.

## Try buses and routing

Open **Bus Demo/bus.cfproj** from a writable copy of the download. To generate the same four-layer example from source, choose a directory that doesn’t already exist.

```sh
cargo run --locked -p eda-engine --example bus_reference -- bus-demo
cargo run --locked -p copperfold -- bus-demo/bus.cfproj
```

1. Open **Sheet1**. Follow the four independent signals in `D[0..3]` from J1 to J2. Each side uses diagonal entries. Use **Place → Bus**, **Bus Entry** and **Net Label** to draw your own. [Schematic buses](docs/specs/schematic-buses.md)
2. Open **PCB1.cfpcb**. Inspect the four copper layers in **Design → Layer Stack Manager**. Close the manager without making changes.
3. Choose **Route → Auto Route → All…**. If the preflight report appears, review it and choose **Continue to Auto Route All…**. Keep the default settings and click **Route All in Scope**. Review the proposed copper and completion count. Choose **Apply reviewed routes** to commit the four routes to the design, or **Esc** to discard the preview. Run design-rule checks after applying.

The router protects existing copper and can return a partial solution. Check unresolved connections before accepting a result. For more control, select airwires and press **Shift+A** for ActiveRoute, or route individual traces with **Ctrl+W**.

![Copperfold PCB editor showing the four-layer Raspberry Pi Compute Module 5 IO Board](docs/images/desktop/cm5-io.png)

*Routing on the [Raspberry Pi CM5 IO Board](docs/images/desktop/README.md). Polygon pours are hidden to show the traces.*

| Board task | Guides |
| --- | --- |
| Configure layers, planes, via spans and drill outputs | [Layer stack](docs/specs/layer-stack.md) · [Polygon pours](docs/specs/polygon-pours.md) · [Fixed copper](docs/specs/fixed-copper.md) |
| Place components and plan escape routes | [Placement and fanout](docs/specs/pcb-placement.md) · [Routing preflight](docs/specs/routing-planning.md) |
| Route and revise copper | [Interactive routing](docs/specs/pcb-routing.md) · [ActiveRoute](docs/specs/guided-routing.md) · [Auto Route](docs/specs/batch-routing.md) |
| Route related signals and tune paths | [Differential pairs, multi-routing and swaps](docs/specs/pcb-signals.md) · [Length and delay tuning](docs/specs/pcb-timing.md) |

### Explore a signal harness

Open **Channel Demo/controller.cfproj** and double-click **Interfaces.cfsch**. Compare the numbered bus wires with the four separately named SPI signals.

![MOSI, MISO, SCLK and CS on a typed SPI harness between two connectors](docs/images/desktop/spi-harness.png)

## Simulate a circuit

Open **Generic RC/rc.cfproj** from the download or `rc.edaproj` in a copy of [generic_rc](fixtures/generic_rc). Press **F9** on Sheet1, select **OUT [V]** and set **Sample** to **30**. At 1 kHz the low-pass filter passes about 0.847 V of the 1 V AC input.

![Generic RC schematic with an output probe and the Simulation Dashboard showing 0.846733 V at 1 kHz](docs/images/desktop/rc-sweep.png)

In the extracted archive, open **Filter/Filter.cfproj** and press **F9**. In **AC Sweep**, use the two waveform cursors to find the −3 dB point near 20.1 kHz. For a hierarchical example, open **Relay/Relay.cfproj**, open **Channel.cfsch** and press **F9**. Check the second supply step for a **LOAD** plateau near 11.995 V. Both are simulation exercises with virtual parts.

For a design of your own, open **Simulate → Simulation Dashboard** to select models and sources. Use **Simulate → Place Probe** on a wire or pin. Press **F9** to run an operating point, DC sweep, transient response or AC sweep. Save the experiment in a `.cfsim` file. Save a Simulation Data document separately as `.cfsdf` to reopen its results. Lock a baseline before changing the circuit.

An MCP client can check intended wiring against the schematic, verify a setup and measure a specific run. Review any proposed diode model against its source curve and withheld samples before applying it. The fit covers forward DC at 27 °C.

Power IO includes an AC bypass example. Use **Open setup…** to try a [three-terminal divider](fixtures/simulation/power-io-divider.edasim), [supply sweep](fixtures/simulation/power-io-sweep.edasim) or [digital buffer](fixtures/simulation/power-io-logic.edasim). [Simulation and SPICE model guide](docs/specs/simulation.md)

## Find or create a part

Open **Components** and search for `20k tht`, `4k7 0603`, `100nF`, `555` or `nand`. Select a generic tile to review the symbol, footprint, ratings and pin map. Choose **Place** and click the sheet. Revisit red placeholders through **Properties → Configure Generic**.

| NAND gate with an ANSI symbol and SOT23-5 footprint | Pin header with a custom 2 × 5 pad array |
| --- | --- |
| ![NAND symbol, pin assignments and five surface-mount pads](docs/images/desktop/nand.png) | ![Header preview with odd and even pad rows on a 2.54 mm pitch](docs/images/desktop/header.png) |

To reproduce the header, search for `header`, select **Pin header**, open **Footprint Wizard** and choose **Pattern → Pin header**. Set five columns and two rows. **Edit as arrays** exposes individual banks, circular placement, missing sites and custom numbering. Check dimensions and pin order against the actual part drawing.

[Interactive component atlas](https://jcalcote.github.io/copperfold/atlas/) · [Try the footprint wizard](https://jcalcote.github.io/copperfold/atlas/#wizard) · [Generic library and wizard](docs/specs/generic-library.md)

| Starting point | Where to look |
| --- | --- |
| Manufacturer part number | Type an MPN such as `STM32F103C8T6` in Components and press **Enter**. Manufacturer Part Search can query the public Datasheets.md catalog without an API key. Inspect the available models and datasheet before placing the part. |
| Electrical requirements | Search for `20k` and filter by mount, package, tolerance and rated power. Check whether the catalog record supplies enough information to verify the match. |
| Library or downloaded file | **Components → Import Library Part…** offers LibrePCB, EasyEDA / LCSC and **Import from File** for supported KiCad symbol-and-footprint ZIPs or folders, including SnapMagic downloads. |
| Distributor information | Configure a personal Mouser Search API key in **Preferences → Parts Providers**. **Search DigiKey** opens a browser search. |
| Custom part | Choose **File → New → Component**. Draw the symbol and footprint, attach a STEP body or SPICE model, review **Pin Mapping**, then choose **Save to Project** and **Save All**. |

[Part providers](docs/specs/part-providers.md) · [Library import limits](docs/specs/library-import.md) · [Component editor](docs/specs/component-authoring.md) · [3D bodies and STEP export](docs/specs/mechanical.md)

### Component management

Use **Configure Generic → Review datasheet dimensions** to check a package against a drawing. Use **Tools → Footprints Batch Generator** for related sizes. Save reusable generic designs as `.cfrev` files and browse them in **Components → Manage, create and import → Component revisions**.

**Tools → Update From Libraries** compares revisions across sheets. To substitute another project device, right-click the symbol, choose **Replace Component** and map the pins. In either case choose **Finish** to validate, then **Back** to revise or **Apply Changes** to update the schematic. Review the PCB ECO separately. [Try a drawing on two projects](docs/for-altium-users.md)

**Project → ActiveBOM** lets you review manufacturer alternatives, supplier offers and order quantities for the selected variant. Stock and price observations need manual refresh. See the [component workflow](docs/specs/component-management.md) and [package calculations](docs/specs/parametric-packaging.md).

## Import a KiCad design or libraries

Start with a project, a standalone document or a set of library files. Copperfold writes a new native project and leaves the KiCad sources in place. A `.kicad_pro` imports the linked design. A `.kicad_sch` imports the root and supported children with unbound symbols. A `.kicad_pcb` imports the layout and embedded footprints with native rule defaults. Standalone files ignore neighboring projects and companion designs. Review missing footprints or unavailable source rules in the import report. ECO requires both a schematic and a PCB.

For several projects, add all the paths and check how the wizard groups them. A schematic and board with the same base name in the same directory can form one design. Select **Standalone** to import a document separately. Review each destination under the shared output folder. If you cancel partway through, completed projects remain on disk.

For a single design, follow these steps.

1. Choose **File → Import Wizard**. Use **Add…** or paste the path and check the detected design. For a project, check the matching schematic and board. The project option **Schematics only** starts with an empty board and still needs linked footprints for placed parts in the source PCB.
2. For libraries alone, leave the design empty. Choose **Next** for **KiCad Library Files**. Use **Add…** to select multiple `.kicad_sym` or `.kicad_mod` files, or paste each path and press Enter. Open `.pretty` folders to select individual footprints. This page is optional with a design.
3. Choose **Next** to review logging in **General Options**. Choose **Next** again to analyze. Check the source files, model links and notices. After editing the source, go back to **KiCad Library Files** and repeat the analysis.
4. In **General Import Options**, enter a new folder under an existing parent. Check the project tree and choose **Next**. For a schematic, review **Schematic Import Options**. Defaults keep pin roles, recognize global power symbols and retain supported RGB colors. Forcing passive pins can hide electrical conflicts. For a board, use **PCB Import Options** to enter exact, case-sensitive testpoint references separated by semicolons, or leave blank. Choose a native stroke font and test stage. Each reference needs one eligible pad on the component face. Inspect **Current Board Layer Mapping**. Select an available inner layer and choose a destination to exchange artwork. **Reset to source order** restores the original assignments. Choose **Next** and review connectivity, any changed stack implications and optional repair.
5. On **Review Conversion**, **Next** saves the analyzed snapshot and `KiCad import.txt`. **Finish** opens the saved project. If another project document is active, it stays active with its unsaved edits. Select the imported document tab to switch. Closing the wizard after saving leaves the new files in place.

Open **Projects → Libraries** to inspect the [converted definitions](docs/specs/library-import.md#convert-kicad-library-files). Focus the destination sheet before placing a symbol. Assign any missing footprint in **Properties**.

For [KiCad 4 and 5 projects](docs/specs/kicad-project-import.md#legacy-kicad-projects-and-libraries), select the original `.pro`, root `.sch` or `.kicad_pcb`. Keep cache libraries alongside the design. You can also add EESchema `.lib` files on the library page.

To inspect a design from the command line, run `copperfold project inspect-kicad <source>`. To convert it, run `copperfold project import-kicad <source> <new-directory>`. For repeatable imports, see [local CLI and MCP migration jobs](docs/specs/mcp.md#local-migration-jobs).

Repeated child sheets share an editor and retain their physical references. Inspect imported multilayer stackups in **Design → Layer Stack Manager**. Check indexed buses, groups and aliases against their expanded net names. Compare regenerated copper with a fresh source refill before manufacturing. [Supported designs and limitations](docs/specs/kicad-project-import.md)

## Check a design and generate outputs

Run schematic validation and PCB design-rule checks. Review [rule coverage and known gaps](docs/specs/rule-coverage.md) and confirm the fabrication limits for your board. A clean result covers only the enabled checks.

Use an Output Job to generate Gerbers, NC drill files, BOM, pick-and-place and assembly outputs. Copperfold clips silkscreen to the board outline during Gerber export. The editor keeps the original footprint geometry, including overhangs. Check the fabricator’s edge clearance separately. [Output formats](docs/specs/outputs.md) · [Assembly variants](docs/specs/assembly-variants.md)

### Print and prepare drawings

Open **Power IO/power_io.cfproj** (or **power_io.edaproj** in 0.9.0 and 0.10.0) and choose **File → New → Draftsman Document → Board documentation**. Review the fabrication, assembly and parts sheets. Use **Save All** to keep the drawing and project together. Choose **File → Export to PDF** for the active drawing or configure Draftsman PDF in the Output Job. See the [printing and drawing guide](https://jcalcote.github.io/copperfold/guide/#print-and-prepare-drawings).

Use **Ctrl+P → Pages** to order the layers of a PCB print. For 1:1 output choose **General → Actual Size** with a scale of 1×. The [transition guide](docs/for-altium-users.md#print-and-prepare-drawings) covers dimension repair, multi-leader callouts and table reflow. [Linux verification and remaining gaps](docs/specs/workflow-matrix.md#z01--direct-schematic-print)

## Track revisions with Git

Install Git and configure your author name and email. Select **Use Git version control** when creating a project, or open **Project → History & Version Control → Commit** on an existing project. Choose **Add Project to Version Control** if needed. Save All, review the listed files, enter a message and commit locally. **Show History** compares saved revisions with the editor. A remote is optional. [Branches, recovery and tagged manufacturing releases](docs/specs/version-control.md)

## Use the CLI or connect an agent

The desktop, CLI and built-in Model Context Protocol (MCP) server share one Rust engine and one session per open project. An attached agent can change a design while you watch and undo its edits. With the Power IO copy above, run:

```sh
./target/debug/copperfold cli "$board_dir/power_io.edaproj" drc
./target/debug/copperfold cli "$board_dir/power_io.edaproj" export "$board_dir/cam"
```

For a stdio MCP client, set the executable to the absolute path of `copperfold`. Pass three arguments in order, for example `["mcp", "/absolute/path/to/power_io.cfproj", "attach"]`. Choose the last argument according to how you want to work.

- `attach` requires an open session.
- `visible` opens a window for a closed project.
- `background` opens a closed project without a window. This is the default for `mcp`.

[MCP tools](docs/specs/mcp.md) · [Session ownership](docs/specs/session.md)

## Community and development

Follow **#announcements** on [Discord](https://discord.gg/G2psDGFWH2) for releases and use **#general** for questions. For bugs, [open an issue](https://github.com/jcalcote/copperfold/issues) with the Copperfold version, operating system and steps to reproduce.

Contributors use Altium Designer as the baseline for menus, gestures, feedback, and recovery. The contributor guide explains how to research a workflow, handle an undocumented detail, and propose a necessary departure. [Contributing to Copperfold](CONTRIBUTING.md)

Run the workspace checks from the repository root:

```sh
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
python3 scripts/smoke_mcp.py
```

The design describes the shared Rust engine and desktop-owned session. The specifications define supported behavior, and the workflow matrix links each board task to verification evidence. [Design](docs/designs/altium-eda-application.md) · [Specifications](docs/specs/README.md) · [Architecture decisions](docs/adr/README.md) · [Workflow matrix](docs/specs/workflow-matrix.md) · [Brand assets](docs/images/README.md)

## License

You may use Copperfold’s source code and project-owned artwork, including its banners, logos, and application icons, under either the MIT License or the Apache License, Version 2.0, at your option. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)

Third-party dependencies and assets retain their upstream terms. The bundled LibrePCB component, symbol, and footprint samples use CC0-1.0. [Fixture sources and licenses](fixtures/libraries/README.md)
