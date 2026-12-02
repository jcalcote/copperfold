# Catalog Power IO board

On 2026-12-01 the Linux desktop completed a four-net board using two 2.54 mm headers, a red 3 mm LED and a 1 kΩ 0603 resistor. J1 supplies +5V and GND. J2 carries +5V and IO_IN. R1 connects IO_IN to the LED anode, and the cathode returns to GND. This is a software verification fixture. Physical fabrication and assembly have not been tested. [Saved project](../../../fixtures/catalog_power_io/design.edaproj) · [Source records and licenses](../../../fixtures/libraries/README.md)

| Task | Observed result |
| --- | --- |
| Catalog and capture | Components displayed the LED symbol and footprint together. Selecting the cathode highlighted its land. The horizontal 0.5 mm offset option could be placed as a temporary D2 and undone. The saved reference circuit and numeric placement coordinates were prepared through the shared command session. [Model selection](selected.png) |
| PCB synchronization and routing | Update PCB added the four linked parts and nets. All four routes were drawn pad to pad in the PCB editor. [Routed board](routed.png) |
| Change after routing | Schematic Properties changed R1 from density B to A. The ECO identified lands 1 and 2 and zero routes at risk. Validate and Execute preserved all four tracks and both members of every net. A second proposal was empty. [Reviewed change](eco.png) |
| Save and reopen | File → Save All persisted the project. A fresh desktop process opened a copy with an empty catalog cache. The four tracks and four two-pad nets remained. Attached ERC, DRC and ECO queries returned no findings or pending changes. [Reopened schematic](reopened.png) |
| Fabrication | Generate Outputs wrote six Gerber films, a plated drill file, DRC JSON and a manifest. Desktop, CLI and MCP generated identical bytes for all nine files at revision 13 of the same session. [Output job](outputs.png) |

Gerbonara 1.6.3 matched every native copper, mask, outline and legend primitive to 0.001 mm. Independent fixture expectations also checked header pin-one orientation and obround pin-two lands on both films, four 1.0 mm header holes, two 0.8 mm LED holes, the cathode-side legend and the new 0.95 × 0.90 mm resistor lands. The captured output manifest SHA-256 was `1a7fc2749c4a10ed0635f8187e9c09cbc9c8bb94b66142b26efa5323b406c7b4`. A fresh session receives a new session ID.

## Reproduce on Linux

From the repository root, build the desktop and native geometry reference, then open a disposable copy.

```sh
cargo build --locked --workspace --all-targets
work=$(mktemp -d)
cp -r fixtures/catalog_power_io "$work/board"
target/debug/copperfold desktop "$work/board/design.edaproj"
```

In the open desktop select the fabrication Output Job and click **Generate Outputs**. Leave the project open while comparing the three adapters. In a shell with the same `work` path, run the checks below using Python with `gerbonara==1.6.3` installed.

```sh
python3 scripts/verify_catalog_board.py "$work/board/design.edaproj" "$work/board/outputs"
python3 scripts/verify_output_adapters.py "$work/board/design.edaproj" "$work/board/outputs"
```

The interaction evidence is from Linux using software rendering. Native Windows and macOS behavior and direct Altium interaction comparison remain unverified. The references for the model preview and reviewed footprint update are public documentation. [Library Importer](https://www.altium.com/documentation/altium-designer/components-libraries/importing-existing-libraries-workspace) · [Keeping schematics and PCB synchronized](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)
