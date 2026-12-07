# Library import samples

`LibrePCB_Base.lplib` contains the original device, component, symbol and package records for BC817, Resistor 1608 (0603) and the red 3 mm through-hole LED, their format markers, the upstream library descriptor and the CC0-1.0 license. The upstream 3D files and other devices are omitted. Keep source geometry unchanged when using these files as regression fixtures. [Pinned upstream tree](https://github.com/LibrePCB-Libraries/LibrePCB_Base.lplib/tree/dc037a238eb5efcc034dd9d62e5775d5c21e90e4) · [License](LibrePCB_Base.lplib/LICENSE.txt)

Nexperia identifies pin 1 as base, pin 2 as emitter and pin 3 as collector in Table 3. The BC817 test checks those numbers independently of the adapter, along with the selected upstream SOT23 pad positions and dimensions. [Manufacturer datasheet](https://assets.nexperia.com/documents/data-sheet/BC817_SER.pdf)

`LibrePCB_Connectors.lplib` contains the original records for the 1×02 generic 2.54 mm pin header with 1.0 mm plated holes. Open the parent `fixtures/libraries` folder as a collection to resolve both libraries. The catalog board uses these headers, the red LED and the resistor. [Pinned connector tree](https://github.com/LibrePCB-Libraries/LibrePCB_Connectors.lplib/tree/35bab14ccf56674551bf47080815db5780a8ee89) · [License](LibrePCB_Connectors.lplib/LICENSE.txt)

`copperfold-kicad-sample` contains a project-authored two-pin example for testing modern KiCad package imports with the SnapMagic adapter.

The `kicad-74lvc1g02` folder contains the KiCad team's single-gate NOR symbol extracted from the installed Fedora KiCad 10.0.6 74xGxx library. For this fixture its empty Footprint property selects the official SOT-23-5 footprint from KiCad 6.0.0. The footprint is unmodified. These files carry the KiCad libraries' CC BY-SA 4.0 license with the design exception. A STEP model is optional for this test. [Upstream symbols](https://gitlab.com/kicad/libraries/kicad-symbols) · [Upstream footprint](https://gitlab.com/kicad/libraries/kicad-footprints/-/blob/6.0.0/Package_TO_SOT_SMD.pretty/SOT-23-5.kicad_mod) · [License](kicad-74lvc1g02/LICENSE.md)
