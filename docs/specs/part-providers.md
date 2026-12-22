# Part provider interface

Target for the 0.1.0 desktop workflow, specified 2026-12-10. The [library import profile](library-import.md) and [workflow matrix](workflow-matrix.md) describe the implemented subset.

## Designer workflow

**Manufacturer Part Search** accepts an MPN, a supplier order code, or a description with electrical filters. Enter from Components carries the existing query. A fresh install searches public sources on submission. Connected suppliers can contribute offers. Source selection is an optional filter. Each manufacturer row shows the exact MPN and package, the contributing sources, and availability of the schematic symbol, PCB footprint and datasheet. Selecting the row opens details, including supplier offers and the available choices for each asset. Supplier settings live under **Preferences → Parts Providers**. **Search DigiKey** opens the browser on click. Retail packaging choices retain their separate order codes.

**Components** places definitions already available in the project and provides library browsing, including LibrePCB. **Import from File…** accepts a supported local package, including a KiCad ZIP downloaded from SnapMagic. A file import and an online acquisition share the model preview, validation and project transaction. Placement is local after acquisition. Altium documents manufacturer-centric results, model filters, datasheets, supplier choices, direct placement and acquisition. Copperfold uses a project-owned library for offline reuse. [Altium Manufacturer Part Search, consulted 2026-12-10](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts)

## Provider asset kinds

The provider design reserves five asset kinds. Version 0.1.0 exposes three to the designer: schematic symbol, PCB footprint and datasheet. Development builds also use [STEP attachments](mechanical.md) supplied by KiCad and LibrePCB packages. Separate online 3D discovery remains deferred. Availability is recorded **per part and per asset**. A distributor can contribute purchasing information even when it supplies zero files.

| Kind | What the designer can select and download | Additional checks for use in the design |
| --- | --- | --- |
| Schematic symbol | Symbol definition, including all units and body styles of a multipart device | Preserve pin numbers, electrical roles, unit membership and artwork. |
| PCB footprint | A particular package and land-pattern variant, including its pad numbering | Verify package, mapping, dimensions and supported fabrication geometry before placement. |
| Simulation model | SPICE file and selected definition, currently from a local package or standalone file | Check digest, dialect, terminal order, operating range and [review](simulation.md) before use. |
| 3D model (package or file) | A particular mechanical model, with its source format and package association | An explicit footprint association, units and placement transform are needed to attach it. An available STEP download makes no claim about rendering support. |
| Datasheet | The selected document and representation, normally the manufacturer's original PDF. Label digitised Markdown separately when available. | Show publisher/source, document identity, revision and language when supplied. Several documents can belong to one orderable part. |

Each offered file has its own **Download** action. **Open datasheet** may also follow a public document URL. A product page or interactive supplier landing page appears as an external link. Download saves the chosen file to a designer-selected destination and leaves the project untouched. A bundled source can satisfy several selections in one request. Extract only the selected members and retain required attribution alongside them. If an asset can only be passed on as an intact archive, label the action **Download package** and list its contents. A missing footprint must still allow downloading an available symbol or PDF.

**Place** requires a compatible symbol and footprint validated by the shared engine. The designer can select compatible models from different sources after inspecting their exact package and pin-to-pad mapping. Neither a 3D model nor a datasheet is a prerequisite. Standalone file download, native model import and schematic placement are distinct actions. A supported download may still produce an unsupported native preview, with the reason shown beside the affected model.

## Engine contract for adapter authors

Use the existing Rust engine registry. Adapters own source transport, authentication, external identifiers and decoding. The coordinator owns matching, pagination across providers, results, stale-response handling and the shared detail view. Desktop, CLI and MCP should call the same engine operations. The signatures below describe the proposed boundary. Existing CLI/MCP library operations, provider keys, opaque keys, native identities and the `snapmagic` file-import alias retain their meanings.

| Operation | Inputs | Result and obligations |
| --- | --- | --- |
| Describe provider | Stable provider key | Display name, access mode (public, local file/library or personal credential), supported query modes and filters, offer support and the set of asset kinds it can ever supply. A browser-only destination has no API search operation. |
| Search | Text and query mode, category and typed filters, optional provider cursor | A bounded page of candidates and an opaque continuation. Each row carries a provider record reference, display identity and known asset availability. Keep a separate cursor for each source and query. Searching never downloads CAD or documents. |
| Get details | Provider record reference | Manufacturer identity, exact MPN, package, sourced parameters and units, offers, document choices, model variants and asset descriptors. Unknown availability can be resolved here on selection. |
| Fetch asset | Provider record reference and the selected opaque asset reference | A bounded file or package stream with format, originating source, revision/digest and applicable notices. Resolve browser-only links separately. For bundles, identify member paths, kinds and variants explicitly. Check supplied member digests and use the existing archive limits and safe-path checks. |
| Preview selection | Selected symbol and footprint, source revisions | Convert through the existing CAD adapter to a validated native `LibraryPart`, with notices and selectable variants. A failed preview preserves the results and all independent download actions. |
| Acquire selection | Reviewed native definitions and asset identities, expected project revision | The project owner commits the reviewed content through the existing import transaction. An unchanged repeated import reuses existing identities. Changed content requires explicit review. Save and reopen use the acquired content offline. |

A **record reference** consists of provider key, source locator and opaque record key. An **asset reference** adds kind, opaque asset or member key, variant, format and revision when known. Each descriptor distinguishes availability unknown, available, unavailable and external-link-only. Details may return several assets of one kind. Attribute each file, including individual bundle members, to its source and preserve any supplied rights notices. Acquiring a selected model records the source revision or content digest actually used. A key or temporary download URL cannot serve as a durable content revision.

Group records only on a known manufacturer and exact orderable MPN. Preserve the supplied spelling and every package, temperature and packing suffix. Allow explicitly mapped manufacturer aliases. A family name, matching footprint name or distributor code alone cannot establish cross-source equivalence. Keep incomplete identities and conflicting package claims visible separately. Keep competing model variants and conflicting values traceable to their source. The designer selects the actual model and supplier offer independently.

Run network work off the UI thread. Ignore late responses after query, selection or project changes. Show partial results with source-specific feedback for unavailable services, missing credentials, quota and unsupported features. Allow explicit retry for the affected source. An unapplied filter must be identified; only verified normalized values count toward a filtered match. Preserve the previous local library on failed acquisition. Credentials stay in the user's credential store. Live stock, pricing and unselected records stay transient. The public desktop uses direct public or per-designer access and DigiKey browser search. Maintainer-only API experiments stay outside the default provider list.

## Adapter mapping

| Source | Role in the target interface |
| --- | --- |
| LibrePCB | Browse official or local libraries and resolve supported symbol/footprint variants. Expose other files only when identified for the selected device. |
| KiCad files, including SnapMagic downloads | Local acquisition with no supplier credentials. Enumerate symbol and footprint choices. The existing file importer can retain an associated STEP member in a bundled package. Preserve file provenance and the existing native IDs. |
| EasyEDA / LCSC | Manufacturer discovery and model resolution by LCSC C-number. Search-index failure leaves exact C-number lookup usable. A 3D reference alone does not establish a downloadable file. |
| Mouser | Optional personal-key supplier search, offers, product links and published datasheet links. Attach compatible CAD from an independently matched source. |
| DigiKey | Browser handoff using the selected DigiKey order code or exact MPN. No shared proxy or application credential. |
| Datasheets.md | Public manufacturer catalog, documents and available CAD. The adapter implements discovery, asset enumeration and download. The shared KiCad reader handles CAD conversion. |

### Datasheets.md example

1. Search `GET /api/v1/public/search/` with `q`, `offset` and `limit`. Keep the component UUID as the record key. Use the returned manufacturer and part number as the display and matching identity.
2. Fetch `/api/v1/public/components/{uuid}/` for details. Use the selected document UUID with `download-pdf/` or `download-markdown/` under that component. The UUID identifies the document even when the component has several.
3. Request `cad/realize/?tool=kicad` on the selected UUID for its inline symbol and footprint. Check the returned component UUID and each export member's SHA-256. Report missing or unsupported assets individually. The desktop saves each selected original file, enclosing supplied rights notices when present. The shared KiCad reader converts the validated pair into project-owned definitions.
4. The Linux desktop test on 2026-12-10 acquired STMicroelectronics `STM32F103C8T6` under component UUID `f94c4eb9-2ff8-4d76-a776-036103df0dfb`. The main PDF, symbol and LQFP-48 footprint were saved individually. The rendered CAD also supplied the native placement and PCB ECO. The integrated document action currently supports PDF. [Public REST contract](https://datasheets.md/docs/api/rest) · [Machine-readable API](https://api.datasheets.md/api/v1/docs.json) · [Workflow evidence](workflow-matrix.md#part-provider-integration--2026-12-10)

## Acceptance before release

| Scenario | Required evidence |
| --- | --- |
| Fresh installation | Search for `20k` and a second resistance absent from the examples. Filter by mount, package, tolerance and power. Place a real matching part, verify its orderable identity in the BOM, and reopen offline. Record actual provider coverage. |
| Datasheets.md desktop demonstration | Search an exact IC MPN without credentials. Inspect its datasheet and independently download the symbol, footprint and PDF. Compare file identities with the selected source. Preview the CAD, place the IC, execute its ECO, save and reopen offline with the same package and numbered pads. |
| Partial coverage | Use a fixture with only a datasheet and another with a symbol but no footprint. Download available files. Verify that disabled or absent model actions identify the missing prerequisite. Exercise multiple documents and two footprint variants. |
| Cross-source identity | Join a verified exact manufacturer/MPN offer and model pair. Keep neighboring package suffixes separate. Changing supplier packaging changes the chosen order code while retaining the selected CAD. |
| Recovery and compatibility | Exercise a failed second provider, stale asynchronous reply, canceled download, bad member digest and unsupported native geometry. Verify intact design files and usable remaining results. Repeat an old CLI/MCP import and reopen an existing project. |

Record both design evidence and observed desktop gestures in the [workflow matrix](workflow-matrix.md). Public catalog transport and a successful file download alone do not complete the release demonstration.

### Distribution review · 2026-12-10

| Provider | Scope of the 0.1.0 candidate |
| --- | --- |
| Datasheets.md | The public REST API serves interactive catalog queries and selected downloads. The candidate includes no catalog mirror, manufacturer PDF or downloaded catalog CAD. Each downloaded asset keeps the supplied source notice. Community contributions and manufacturer documents can carry different rights. Review the specific asset before redistributing it with a design. [API](https://datasheets.md/docs/api/rest) · [Terms §§3–5](https://datasheets.md/terms) |
| EasyEDA / LCSC | Text discovery queries the tscircuit index. Inspecting a chosen C-number requests that single component from EasyEDA. The terms distinguish ordinary individual downloads from systematic automated collection. This review did not establish a general license to redistribute model collections or an agreement guaranteeing the component endpoint to third-party clients. [Index](https://github.com/tscircuit/jlcsearch) · [EasyEDA terms](https://easyeda.com/page/legal) |
| Mouser | An optional user-supplied Search API key belongs to the enrolled application. Keep the supplier identified on its results. The package includes no key, pricing or stock snapshot. [Search API terms](https://www.mouser.com/apiterms/) |
| DigiKey | Search DigiKey opens the user's browser. The sandbox option requires separate developer credentials. Production API access is a nondefault development feature. The candidate carries no shared client secret. [Developer agreement](https://developer.digikey.com/api-user-agreement) |
| LibrePCB and local files | The Catalog Power IO example embeds the identified CC0 LibrePCB models. The archive includes their license. Designers supply their own KiCad downloads, including those obtained from SnapMagic. The source archive's rights travel separately from Copperfold's software licenses. [Fixture provenance](../../fixtures/libraries/README.md) · [LibrePCB libraries](https://librepcb.org/libraries/) |

The [desktop evidence](workflow-matrix.md#part-provider-integration--2026-12-10) covers the exact-MPN and two resistance searches through Datasheets.md. The resistor BOM contained the manufacturer identifiers. Supplier SKU selection for those two records, automatic joins across sources, multiple CAD variants and broader parametric coverage remain unverified.

## Simulation attachments (2026-12-14)

LibrarySource::simulation_models returns candidates for a record, empty by default. A KiCad archive or folder can supply lib, mod, mdl, ckt, sub, cir, sp, spi and spice files. Resolve Sim.Library or Spice_Lib_File inside the package, preferring an exact path over a unique basename. Otherwise match the stem to MP or symbol key. Sim.Name or Spice_Model selects a definition. Sim.Pins supplies suggested terminal mapping. Limit candidates to 64 definitions and 2 MiB of aggregate source per part. Invalid explicit associations produce a notice and leave CAD import available. Preview offers **Save model as…** independently of project import.

The [Datasheets.md REST reference](https://datasheets.md/docs/api/rest) reviewed 2026-12-14 did not document a dedicated SPICE download. No online adapter advertises standalone SPICE retrieval. A datasheet link alone gives no evidence of model availability.

## R04 acquisition checks · 2026-12-21

Follow [Searching for and placing components](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) and [Manufacturer Part Search](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts), consulted 2026-12-21. The [acquisition tutorial](https://www.altium.com/documentation/altium-designer/tutorial/searching-acquiring-components) uses a managed destination. Copperfold imports the reviewed definitions into the current project. The later schematic placement tutorial is a separate check.

- Place → Part, P,P, canvas Place → Part and the Active Bar focus Components. A plain project query finds a fragment. An asterisk matches any sequence within a full name pattern. Clear resets the text. History recalls recent queries in this window. Enter in search forwards the query to Manufacturer Part Search. Enter on a focused project row, double-click, context Place and Details Place begin placement. A drop places only once and requires the same session, sheet, selected symbol and revision.
- Both Panels menus open Manufacturer Part Search directly. The public source supports compact rows, selected-item inspection and separate downloads. Only one inline symbol and footprint can be identified in the current rendering contract. Reject ambiguous exports independently. Choose alternative land patterns in supported local packages. Inspecting a new project revision requires a fresh review.
- [Public catalog browsing and filtering](https://datasheets.md/docs/api/rest#browse-and-filter), consulted 2026-12-21. Query the resistance facet in pages of 40, with electrical characteristics and package information. Confirm exact resistance, mounting type, package, tolerance and power from the record before counting matches. Fetch documents on selection and recheck the record against the chosen row. Search literal MPNs separately. A public CAD result supplies no verified supplier order. For purchasing identity use an explicit project catalog offer. Never combine competing package or rating claims into one offer list.
- Supplier sources remain independent. Clearing a search invalidates pending results. Changing source starts a separate review. Full catalog facets, simultaneous supplier aggregation, managed release and standalone alternative CAD discovery remain outside this single-source workflow.

[Simulation acquisition review](retro-t01-assets.md), 2026-12-22. Treat model files independently. Reject an unsupported file as a unit, retain other valid candidates, and report the source and reason. Resolve child overrides before inherited properties. Conflicting associations on one symbol require correction. Preserve the usable CAD even when no simulation source is usable. Use UTF-8 including ASCII and bound an individual file to 256 KiB.
