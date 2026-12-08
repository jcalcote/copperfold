# Library import

## Place a catalog part

On a schematic, open **Components → Import Library Part…**. Leave the source at its default, `official:all`, to fetch the full LibrePCB format-2 Library Manager catalog on the first search. Alternatively, browse to a LibrePCB library directory or the directory containing its dependency libraries. Enter a device name or manufacturer part number and select **Search**. A blank search browses all devices, 100 per page. Select a result to inspect its schematic symbol and top-view land pattern side by side. Select a pin, pad or mapping label to highlight both models. Choose a footprint to inspect its land and drill dimensions, and review any omissions. **Import into project** adds the definitions and selects the part in Components. **Place** uses the imported designator prefix and the footprint selected for placement. The default and compatible alternatives remain available in the local Components panel after reopening offline. Each instance gets persistent pin bindings. **Update PCB** presents the ordinary reviewed ECO. Use **Save All** to persist changes to both library documents and any placed instances.

The desktop performs catalog lookups off the UI thread. Only import edits the project. Desktop, CLI and MCP use the same provider registry and project command. Use **Refresh official libraries** or the CLI action `library-refresh` to check for updates. The following commands use the current catalog. For an entirely offline first run, replace `official:all` with `fixtures/libraries/LibrePCB_Base.lplib` from the repository root.

```sh
copperfold cli design.edaproj library-search librepcb official:all BC817
copperfold cli design.edaproj library-preview librepcb official:all a30db46d-fbc1-410c-950a-d1354cef9aa1
copperfold cli design.edaproj library-import librepcb official:all a30db46d-fbc1-410c-950a-d1354cef9aa1
```

CLI import saves when it started the project owner. When attached to an existing owner it leaves the edit in that session. MCP exposes `eda.library_search(provider, source, query, offset?)`, `eda.library_preview(provider, source, key)`, and `eda.library_import(provider, source, key, expected_revision)`. Preview returns native definitions and notices. Import returns the transaction, revision, and changed IDs.

## Provider contract

A provider registers a key, label, locator description and constructor, then implements `LibrarySource::search` and `resolve`. Keys and revision strings are opaque outside the adapter. Resolve produces a native symbol with stable IDs, artwork, pins, default footprint identity and designator prefix, plus the default footprint and a list of compatible alternatives with numbered pads. This version supports a one-to-one electrical mapping. The provider resolves external connectivity and assigns the corresponding physical pad number to each native pin. Shared validation checks the mapping before committing either document. Undo restores both definitions in one transaction. Definitions shared across devices are reused when their identities and contents agree. Placement uses the definitions saved in the project. [Interface](../../crates/eda-engine/src/library/mod.rs) · [Tests](../../crates/eda-engine/tests/library_import.rs)

## LibrePCB profile

- Reads format 2 device, component, symbol and package records by UUID. A collection can supply dependencies from sibling libraries. Missing or ambiguous records produce diagnostics. Search matches device names, listed manufacturer part numbers or exact UUIDs. CLI search accepts an optional zero-based offset after the query.
- Resolves the complete chain from symbol pin through gate pin, component signal and device mapping to the physical package pad. The provider hashes the four length-prefixed source files in device, component, symbol, package order using SHA-256 and records the digest on the native symbol. The optional `official:base` source downloads the 12.8 MB upstream archive over HTTPS into a temporary installation, verifies the selected records against a pinned SHA-256 file manifest, and publishes the cache by directory rename. Subsequent searches use the OS user cache. Local folder sources work without first contacting a service.
- Selects the variant named `default`, then `European`, then a sole variant. The adapter uses the first footprint in the serialized LibrePCB package as the initial model and preserves compatible alternatives in source order. An unsupported initial model blocks import. An unsupported alternative is identified by name in the preview.
- Covers single-gate devices with passive/input/output electrical roles, orthogonal pin leads, straight and curved symbol outlines, circles and convex fills. The schematic converts upward source Y to downward sheet Y. Copper pad positions retain the source XY coordinates for fabrication. Native lands support rectangles, fixed quarter-short-side corner radii, obrounds and circles. A single centered round plated hole with compatible copper and paste settings produces a pad on both copper layers. Top legend polygon strokes retain source widths. Curves are segmented within 0.005 mm sagitta. Quarter-turn pad rotation exchanges the dimensions when needed.
- Offset or slotted holes, standalone mechanical holes in imported footprints, custom copper, unsupported radii, unmapped pads, multiple pads per signal, and multi-gate devices need additional model support. The preview identifies unsupported cases. Unrepresented filled top legend polygons, circles and text are identified in preview notices. Bottom legend, package-level manufacturing rules, 3D data and supply-chain information are outside this profile.

Public Altium documentation describes model transfer, preview and validation. The project-owned destination and LibrePCB adapter are deliberate extensions. Official LibrePCB libraries are CC0. The bundled fixture records its upstream revision and includes its license. Third-party libraries retain their own license terms. Sources checked 2026-12-01. [Altium Library Importer](https://www.altium.com/documentation/altium-designer/components-libraries/importing-existing-libraries-workspace) · [LibrePCB library license](https://librepcb.org/license/) · [Fixture provenance](../../fixtures/libraries/README.md)


## Official catalog and release verification

The default provider reads LibrePCB’s format-2 registry and downloads every listed library, including dependencies with no devices. It checks archive size, SHA-256, format version and library UUID before activating a complete catalog. An interrupted refresh leaves the previous catalog available. The user cache retains each full source ZIP, including any upstream 3D assets. Imported projects currently contain the supported native 2D models. [LibrePCB registry](https://api.librepcb.org/api/v1/libraries/v2) · [Server API](https://github.com/LibrePCB/LibrePCB/blob/master/dev/doxygen/pages/server_api.md)

For the 0.1.0 preview, report catalog acquisition and successful project imports separately. Search the full catalog, import and place a device outside Base on Power IO, and report counts and reasons for unsupported devices against the tested snapshot. [Desktop evidence](workflow-matrix.md#official-librepcb-catalog)

## Import a KiCad package from file

In **Components → Import Library Part…**, select **Import from File**. Pick **Open ZIP…** or **Folder…** for a modern KiCad package from any source, including SnapMagic. The reader recognizes the symbol library and footprint files inside the package. A single match previews immediately. For multiple devices, choose a row by part, manufacturer and footprint. Inspect the mapping, then use **Import into project → Place** and the ordinary PCB ECO. File import works offline. The shared CLI and MCP provider key is `kicad`. The former `snapmagic` key remains an alias. Reimporting identical definitions into older projects preserves their original library identities. Supply the package path as the source and the opaque key returned by search for preview/import. Example from the repository root:

```sh
copperfold cli design.edaproj library-search kicad fixtures/libraries/copperfold-kicad-sample CF-D2
```

The adapter binds the symbol’s Footprint property to a unique footprint definition and maps pins by exact pad number. It reads single- and multi-unit modern KiCad symbols, rectangle, polyline and three-point arc artwork, orthogonal plain, clock, inverted and inverted-clock pins, front-side SMD and centered plated through-hole pads, and top silkscreen lines, circles and arcs. Silkscreen arcs retain their width and sweep as polylines with a 0.005 mm sagitta tolerance. The importer accepts both modern three-point arcs and older KiCad center-and-angle footprint arcs. Supported electrical roles include input, output, bidirectional, passive, power input/output and no-connect. Native placement preserves pad-specific mask margins. Unsupported electrical or manufacturing features produce diagnostics. Inherited definitions resolve geometry and properties from their source parents. Unit-zero fields and artwork belong to each unit. Named hidden power-input pins can supply a net without a visible wire. The adapter offers explicit footprint selection when the source has an empty Footprint property. Known gaps include hidden non-power pins, repeated physical footprint pad numbers, offset or multiple stencil windows, and arbitrary manufacturing polygons.

The preview lists numbered package lands that lack a source symbol pin. ECO retains these as physical pads with no schematic net. Every source pin still needs a unique matching land. The importer does not infer a missing pin’s function. [Logic package checks](schematic-symbol-rendering.md#logic-package-checks-2026-12-06)

A hidden power-input pin can share the name and hotspot of a visible power input. One schematic wire connects every numbered pad in that stack. An unwired required stack produces one unconnected-pin finding. The desktop shows visible pin numbers and uses the symbol’s explicit pin-name offset for names inside the body. Public reference checked 2026-12-05. [Altium pin names, designators and mapping](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol)

Rounded-rectangle copper uses the source radius. An SMD pad can open its mask and paste independently. A filled process polygon centered on exactly one pad can supply a single rectangular or rounded-rectangular opening, including its edge stroke. The importer fits the outline within 0.001 mm and rejects unsupported shapes. Explicit footprint windows retain their size through board rotation and side changes. Land-derived openings continue to use pad or board expansion. [KiCad format reference](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) · [ESP32-C3 verification](workflow-matrix.md#snapmagic-downloaded-part-import)

A matching packaged STEP file travels with the imported definition and default footprint. The reader matches an explicit model filename or, for exports with no reference, a STEP basename equal to the manufacturer part number. The preview reports unavailable references. Each recognized source file is limited to 8 MiB, the package to 32 MiB of recognized files and 4,096 entries. Older KiCad symbol exports require a fresh modern-format download. Sources checked 2026-12-05. [SnapMagic export formats](https://changelog.snapmagic.com/snapeda-now-supports-kicad-v6-native-format-251075) · [Altium library importer](https://www.altium.com/documentation/altium-designer/components-libraries/importing-existing-libraries-workspace)

## Find an EasyEDA part

Select **EasyEDA / LCSC** in **Components → Import Library Part…**. Submit a manufacturer part number to search tscircuit’s jlcsearch index. The list shows up to 80 candidates with manufacturer part number, package and LCSC order code. Exact manufacturer numbers sort first. Entering a C-number goes directly to an EasyEDA lookup when you select the result. A candidate can lack usable models. Selecting it reports the missing model or unsupported feature in the dialog and leaves the other results available.

Select the desired device to preview its EasyEDA Standard symbol, footprint, pin mapping, source notices and known graphical omissions. **Import into project** retains that preview in the project library. Use **Place**, then **Design → Update PCB Document** to review and execute the placement ECO. Reopening and placing further instances uses the project files offline. CLI and MCP share provider `easyeda`, source `online` and the LCSC order code as the device key.

```sh
copperfold cli design.edaproj library-search easyeda online ESP32-C3
copperfold cli design.edaproj library-preview easyeda online C2838500
copperfold cli design.edaproj library-import easyeda online C2838500
```

The adapter converts EasyEDA’s 10-mil units relative to each model origin. It supports single-unit symbols with straight pin leads and rectangular, elliptical or polygonal artwork, orthogonal rectangular, circular and obround lands, concentric round plated drills, and centered rectangular stencil cutouts. Every schematic pin must match a numbered physical land. It checks this mapping and the fabrication geometry before enabling import. Hidden pins, multipart symbols, arbitrary pad polygons, slots, and nonrectangular independent stencil regions are outside this profile. Decorative text and filled silkscreen limitations appear in preview. Named 3D references appear as notices. Imported models keep their source terms, order code and content revision. [EasyEDA Standard primitive format](https://docs.easyeda.com/en/DocumentFormat/EasyEDA-Format-Standard/)

Search and single-part preview are user-initiated HTTPS requests with a 20-second timeout. The external search index and EasyEDA service can have different coverage and availability. Neither request used credentials in the tested workflow. The adapter has no shared maintainer account, bulk downloader or paid fallback. No service-level commitment or published quota has been verified. The release review should confirm terms for standalone desktop use and onward distribution of acquired models. [jlcsearch API](https://github.com/tscircuit/docs/blob/main/docs/web-apis/jlcsearch-api.md) · [EasyEDA terms](https://easyeda.com/page/legal) · [Altium manufacturer search and acquisition](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components)

## 0.1.0 release gate and planned sources

**0.1.0 requires in-app catalog search by manufacturer part number.** On a clean desktop profile, search for a known part such as ESP32-C3, choose its exact package, preview the symbol and footprint, import and place it, execute its PCB ECO, and reopen the saved project offline. Record the tested part and workflow evidence. Local ZIP import is an internal milestone.

SnapMagic support covers designer-downloaded ZIPs and folders. For integrated catalog search, use an openly distributable catalog or provider-supported access that assigns any usage charges to the individual designer. A shared maintainer account would pool usage across installations and expose the maintainer to the resulting costs. [Library source decision](../adr/0007-library-sources.md)

The ESP32-C3 search, placement, PCB transfer and offline reopen passed on Linux on 2026-12-07. The release gate still needs platform verification and the provider terms review above. [Desktop evidence](workflow-matrix.md#easyeda-manufacturer-part-search)
