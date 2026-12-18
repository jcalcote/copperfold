# Component management

## P4A · Reference audit and contract

Public documentation reviewed 2026-12-18. [Permanent design principle](../adr/0067-independent-component-infrastructure.md). No licensed reference installation or output used.

| Reference | Copperfold contract |
| --- | --- |
| [Manufacturer Part Search](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) | A provider can supply a suggestion, reference or model. Make acquisition explicit. Keep manufacturer plus MPN independent of distributor plus order code. |
| [File-based and database libraries](https://www.altium.com/documentation/altium-designer/components-libraries/linking-supply-chain-data-database-file-based) | Reusable Part Choices travel with a design definition. Manufacturer Links apply in the project. Each approved manufacturer part can have several offers. Keep existing file-based workflows usable without a hosted library. |
| [Part Choice revision control](https://www.altium.com/documentation/knowledge-base/altium-designer/how-to-control-and-track-part-choice-changes-in-altium-designer) | Review changes explicitly, preserve previous versions and keep project copies usable offline. Copperfold uses local revisions instead of a managed Workspace. |
| [ActiveBOM](https://www.altium.com/documentation/altium-designer/activebom) and [solutions](https://www.altium.com/documentation/altium-designer/activebom/managing-solutions) | Rank eligible choices and offers, surface purchasing risks and feed the selected solution into BOM outputs. Supplier observations can be stale. No availability inference from missing data. |
| [Variant Manager](https://www.altium.com/documentation/altium-designer/variant-manager) | Respect fitted state and effective value. A substitution affecting connectivity, models or lands requires design review. An equivalent sourcing choice does not rewrite a schematic or create an assembly variant. |
| [Component acquisition](https://www.altium.com/documentation/altium-designer/tutorial/searching-acquiring-components) | Agent-assisted preparation is a Copperfold extension. Show the source, extracted dimensions and proposed model before any application. Never infer approval from a successful import. |

The earlier GenericRatings and CatalogPart fields preserve legacy assignments. Their single manufacturer and supplier pair cannot represent alternatives. Use typed relationships, separate review and purchasing state and shared engine operations for desktop and MCP. P10 verifies offline survival, ambiguity, stale revisions, undo, model isolation and BOM output.
