# README screenshots

Unless otherwise noted, captured on Linux using the debug desktop at `fe74f20` on 2026-12-17. The images show development builds. Keep historical verification captures in their original directories.

| Image | How to reproduce on a disposable copy |
| --- | --- |
| [Power IO](power-io.png) | Open `fixtures/power_io_preview/power_io.edaproj`. Right-click the schematic tab and choose Split Vertical. Unpin Projects and zoom each editor independently. |
| [CM5 IO](cm5-io.png) | 2026-12-20, Copperfold Linux release build, 0.10.0 candidate. Open the [CM5 IO Board electrical import](../../verification/cm5-import.md), PCB1, hide grid and connection lines, Tools → Polygon Pours → Shelve All. Capture the window and discard edits. The KiCad logo is on the original silkscreen. [Reference board by Raspberry Pi](https://www.raspberrypi.com/news/compute-module-5-on-sale-now/) under its [design-file terms](https://www.raspberrypi.com/licensing/). Only a Copperfold screenshot is included. No vendor models, board files or endorsement. |
| [Routing](routing.png) | 2026-12-18, Linux debug desktop `eb3dc70`. On a disposable fresh KiCad import of HVACcine Rev A, open PCB1, unpin Projects, hide grid and connection lines, and use Tools → Polygon Pours → Shelve All. Zoom to J11, U2, U3 and U4. Discard the temporary changes. Only the owner-authorized screenshot is included. The source project is private. |
| [Auto Route exercise](auto-route.png) | 2026-12-18, Linux debug desktop `80b6f18`. Use the [three-header fixture](../../../crates/eda-engine/examples/routing_showcase.rs) below. Open routing.edaproj → PCB1, choose Route → Auto Route → All… and run Route All in Scope with defaults. Hide connection lines via View → Connections → Hide All, unpin Projects and frame the board beside the review dialog. Captured 32 of 32 connections, 68 bends and no vias. Applied and saved separately to confirm clean DRC. The example is synthetic and separate from the packaged Bus Demo. |
| [RC sweep](rc-sweep.png) | Open `fixtures/generic_rc/rc.edaproj` with ngspice available. Run F9 on Sheet1. Select OUT [V] and sample 30. Arrange the dashboard beside the circuit. |
| [NAND](nand.png) | In Components search for `nand`, choose NAND gate and keep the default ANSI drawing and SOT23-5 package. |
| [Header](header.png) | In Components search for `header`. Choose Pin header → Footprint Wizard, set Pattern to Pin header and choose five columns and two rows. |

The [Auto Route exercise](auto-route.png) is a separate test. Generate it with `cargo run --locked -p eda-engine --example routing_showcase -- routing-demo` and open `routing-demo/routing.edaproj`.

The full windows measure 1280 × 800 pixels. The two component dialogs are matching 520 × 612 crops. These examples use project-owned fixtures and default preferences.

## 0.7.0 constraint review

[Physical by Net](constraint-grid.png) and [Applicable Rules](applicable-rules.png) were captured on Linux on 2026-12-18 with the d18544a debug desktop. Open a routed Power IO test copy with a 250 µm IO_IN top override and transferred preferred and maximum widths of 400 and 500 µm. Choose Design → Constraint Manager → Physical by Net, then click IO_IN. The shipped example starts with its own settings.

## 0.8.0 schematic reuse

[Channel view](channel-demo.png) and [SPI harness](spi-harness.png) were captured on Linux X11 on 2026-12-23 using local release build 6f86ce5b and the packaged Channel Demo. On IO.edasch select BankB_Zone4, fit and zoom twice near the driver. On Interfaces.edasch zoom into the lower connector pair. Both images show the full client area. See [Y07](../../verification/retro-y07-exit.md).
