# 0007 · Component library source adapters

Accepted 2026-12-01.

Users need real symbols and footprints from independently available libraries. Catalogs can contain millions of ordering codes, and providers differ in how they identify a device and associate it with an electrical model.

Each provider implements the Rust `LibrarySource` interface. Search takes a query and returns display names and opaque keys. Resolve takes one key and returns a complete native symbol, footprint, source identity and import notices. The registry describes how to connect and how the desktop should present the source locator. A future service adapter owns its network and catalog details. Desktop, CLI and MCP submit the same revision-checked import command.

LibrePCB is the first adapter. It fetches and caches a pinned official Base library on demand. It also reads local library folders, including collections that share package and symbol dependencies. The project stores only selected devices. Designs can reopen, place parts, and update the PCB offline. A repeated identical import is a no-op. Replacing an existing definition with different content requires a future update workflow. Catalog browsing, procurement and native model editing can evolve independently.

Altium’s public importer documentation informed the preview, validation and default footprint behavior. The local project destination and available LibrePCB subset are project decisions. [Altium Library Importer](https://www.altium.com/documentation/altium-designer/components-libraries/importing-existing-libraries-workspace) · [Library import specification](../specs/library-import.md)

On 2026-12-01 the catalog board established that the import transaction should retain all supported footprints sharing the device's pin-to-pad mapping. Each instance selects one footprint and the native library stores the others for offline use. Changing an instance after routing follows the existing reviewed ECO path. A second explicit import may enrich a prior subset with newly supported artwork or alternatives if the existing definitions agree.

On 2026-12-05 the default LibrePCB source expanded to its complete official format-2 catalog. Each verified release archive stays in the user cache and one manifest selects the active set. Search results are paginated. The original plan prioritized SnapMagic Search, then EasyEDA. Source-specific accounts, quotas and optional paid access belong to each provider. [Acquisition and planned access](../specs/library-import.md)

On 2026-12-05 Copperfold added a local SnapMagic download adapter for modern KiCad packages. Acquisition and conversion remain separate so authenticated online acquisition can reuse the native import transaction. The initial 0.1.0 plan assumed designer-supplied credentials for SnapMagic search. [Acceptance criteria](../specs/library-import.md#010-release-gate-and-planned-sources)


On 2026-12-05 the ESP32-C3 export established two native requirements. A schematic contact can represent multiple individually bound physical pins, and a footprint can define its mask and stencil separately from its copper. The engine retains the numbered pins and the footprint-local openings so ECO, fabrication and offline reopen preserve those distinctions. [Verified package and limits](../specs/library-import.md#import-a-kicad-package-from-file)

On 2026-12-05 the maintainer reviewed the provider’s integration application. A personal API token for each designer is unconfirmed. The maintainer declined the partner-token integration because usage from every installation would accrue to one account. Copperfold supports local SnapMagic downloads. The 0.1.0 search requirement is provider-independent and any usage-based billing must belong to individual designers. [Provider integration program](https://www.snapeda.com/get-api/)

On 2026-12-06 the SN74LVC1G14DBVR download established a distinction between schematic pins and package-only lands. The import preview identifies each unmatched physical land and ECO transfers its geometry without a source pin or net. The one-to-one mapping still applies to every source pin. [Logic package evidence](../specs/schematic-symbol-rendering.md#logic-package-checks-2026-12-06)

On 2026-12-07 Copperfold added EasyEDA as the first online manufacturer number search path. The desktop asks tscircuit’s public jlcsearch index for candidates and retrieves models from EasyEDA only for an explicitly selected LCSC number. A known order code works independently of the index. This avoids a shared billing account and keeps catalog availability separate from saved project data. The app retains source rights notices with the imported definition. [Access, provider terms and supported geometry](../specs/library-import.md#find-an-easyeda-part)

On 2026-12-07 the local package source became **Import from File**. KiCad identifies the file format. SnapMagic is one distributor of those files. Altium's import wizard likewise identifies KiCad files by format. Copperfold accepts ZIPs and extracted folders from the Components dialog. [Altium KiCad importer](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import)

On 2026-12-07 a four-pad C&K switch established the model for several physical lands assigned to one component signal. One native pin carries the list of land numbers across its compatible footprints. Each placed land gets a separate binding and PCB identity. This preserves the two editable schematic terminals and allows ECO to transfer their nets to all four pads. [Pin mapping and evidence](../specs/library-import.md#librepcb-profile)

### Distributor identities and CAD · 2026-12-08

A supplier adapter searches orderable manufacturer parts. The existing CAD adapters acquire symbols and footprints. The symbol library records each selected ordering choice alongside its typed electrical parameters and references the chosen native CAD models. This allows reel and cut-tape ordering, multiple manufacturer parts per land pattern and offline design sharing. Newly acquired records, footprints and first placements with cross-file references participate in related-document saving. The DigiKey adapter targets the designer's sandbox application while production distribution and data-sharing terms remain open. [Sourcing workflow and evidence](../specs/library-import.md#fixed-resistor-sourcing--2026-12-08)

On 2026-12-08 Copperfold added direct desktop search with a designer-owned Mouser Search API key. Credentials belong in per-user OS credential storage. The engine receives the key for a request and returns transient catalog results. The desktop can identify an independently sourced local design part by manufacturer and MPN. Mouser restricts storage of its returned content, so live results and local design records have separate lifetimes. [Search and placement specification](../specs/library-import.md#mouser-catalog-search--2026-12-08) · [Mouser terms](https://www.mouser.com/en/apiterms/)

### Independent asset downloads · 2026-12-10

Providers can supply a symbol, footprint, 3D model and datasheet independently for an orderable part. Search and download are read-only with respect to the design. The shared import transaction still requires a validated symbol and compatible footprint for placement. This allows the same manufacturer row to combine CAD, documents and supplier offers while preserving source identity on each selection. The public Datasheets.md adapter uses the component UUID for discovery and native model identity. The adapter reads the KiCad rendering manifest and checks each selected CAD member independently. [Part provider interface](../specs/part-providers.md)

The 0.1.0 provider milestone covers symbols, footprints and datasheets. A later milestone can expose the reserved 3D model kind when Copperfold supports a mechanical-model workflow.
