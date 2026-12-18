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

## P5 and P6 · Identity and approval

Open **Project → ActiveBOM**, **File → New → ActiveBOM Document** or **Components → Part Choices**. These entries open one project view of the output variant. Copperfold stores the data with the project library instead of creating a separate BomDoc. Select the designators. A design key groups the symbol family, assigned footprint, effective value and electrical requirements. It excludes supplier, price and review state. Distinct legacy orders can still produce distinct BOM rows for the same design. Choices apply to the whole design key. A different value or footprint gets an independent key. Reverting recovers the earlier choices.

Use **Add Part Choice** for reusable candidates and **Add Manufacturer Link** for project-only candidates. **Manufacturer Part Search** can bring back catalog identities or resistor offers for review. Enter the source, drawing details, electrical specifications and offers. Save a candidate even if incomplete. Manufacturer names ignore ASCII case and MPNs retain case and orderable suffixes. Within a choice, offers are identified by supplier and order code. Remote references are metadata. No online service is required to reopen or select a saved choice.

Approval requires a source, matching value text and assigned footprint, sufficient stated ratings, and explicit pin and physical checks. Unknown requirements are displayed as zero. The designer must check any requirements expressed only in free text. The checks cannot certify the datasheet or infer pin or mechanical compatibility from the MPN. Approval binds the manufacturer information, design, pins and footprint. A changed engineering record needs fresh approval. Editing only offers preserves approval. Prefer moves an approved choice first. Withdraw or remove it to use the next approved choice. With no approved solution, BOM export retains any legacy assignment and ActiveBOM warns about missing approval.

## P8 · ActiveBOM

The table follows the selected output variant. DNP lines have zero demand and are excluded from order review. Board count scales demand in the view. **Export order review** writes a separate CSV. The manufacturing and consolidated BOMs use one board per variant. No purchase is made. The first approved manufacturer wins. Lifecycle is advisory. For that manufacturer prefer sufficient reported stock, then unknown stock, then insufficient stock. Among equal availability use the lowest extended price if currencies agree, otherwise keep input priority. Round demand up to MOQ and order multiple before checking stock or cost. Zero MOQ or multiple uses the ordinary single-unit minimum. Record currency, observation date and source for supplier pricing and stock. Prices use millionths per unit. Refresh observations manually. No currency conversion, price breaks, consolidated buy across design keys, stock reservations or background pricing service.

MCP **eda.active_bom** accepts optional boards and returns lines, checks, solutions and procurement CSV. **eda.edit_solutions** takes expected_revision, design_id and an edit. Save accepts a choice with a null index for insertion or a zero-based index for replacement. Separate approve, withdraw, prefer and remove edits take an index. An approval supplied in a draft is ignored. Standard project history covers every change.
