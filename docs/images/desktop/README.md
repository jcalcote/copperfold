# README screenshots

Captured on Linux using the debug desktop at `fe74f20` on 2026-12-17. The images show development builds. Keep historical verification captures in their original directories.

| Image | How to reproduce on a disposable copy |
| --- | --- |
| [Power IO](power-io.png) | Open `fixtures/power_io_preview/power_io.edaproj`. Right-click the schematic tab and choose Split Vertical. Unpin Projects and zoom each editor independently. |
| [Routing preview](auto-route.png) | Generate the [bus example](../../specs/schematic-buses.md). Open PCB1, choose Route → Auto Route → All… and run Route All in Scope with the defaults. Capture before applying. Applying the four routes produced clean DRC on this fixture. |
| [RC sweep](rc-sweep.png) | Open `fixtures/generic_rc/rc.edaproj` with ngspice available. Run F9 on Sheet1. Select OUT [V] and sample 30. Arrange the dashboard beside the circuit. |
| [NAND](nand.png) | In Components search for `nand`, choose NAND gate and keep the default ANSI drawing and SOT23-5 package. |
| [Header](header.png) | In Components search for `header`. Choose Pin header → Footprint Wizard, set Pattern to Pin header and choose five columns and two rows. |

The full windows measure 1280 × 800 pixels. The two component dialogs are matching 520 × 612 crops. These examples use project-owned fixtures and default preferences.
