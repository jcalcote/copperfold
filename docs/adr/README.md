# Architecture decisions

Each dated ADR records a decision, its reason, consequences, and the specifications that make it testable. An accepted ADR states architecture direction; proposed first-slice protocol details in linked specifications still require implementation review. Superseding an ADR requires a new dated ADR and updates to the affected specification and [workflow matrix](../specs/workflow-matrix.md).

| ADR | Decision |
| --- | --- |
| [0001](0001-shared-engine.md) | One project owner and shared command engine. |
| [0002](0002-native-files.md) | Native text manifest, binary CFB documents, and per-document save. |
| [0003](0003-desktop-stack.md) | Upstream egui/eframe desktop stack. |
| [0004](0004-schematic-pcb-eco.md) | Schematic-owned connectivity with reviewed Update PCB ECO. |
| [0005](0005-local-mcp.md) | Local stdio MCP attached to the owner. |
| [0006](0006-schematic-edit-transactions.md) | Placed schematic edits use shared undoable commands. |
| [0007](0007-library-sources.md) | Component catalog adapters resolve devices into project-owned library definitions. |
| [0008](0008-routing-displacement.md) | Route placement and track displacement share one preview computation and undo transaction. |
| [0009](0009-sheet-and-user-settings.md) | Schematic pages travel with the document. User defaults and mouse bindings use the platform configuration directory. |
| [0010](0010-document-save-state.md) | The project owner tracks saved contents and resolves desktop save/discard choices. |
| [0011](0011-assembly-variants.md) | Manifest-owned component variations and an independently pinned Output Job. |
| [0012](0012-hierarchical-schematic-documents.md) | Separate schematic files share one project graph and preserve identities during transfers. |
| [0013](0013-physical-package-and-schematic-parts.md) | Independent schematic occurrences share a stable physical package identity across sheets, PCB and assembly. |
| [0014](0014-explicit-sheet-channels.md) | Explicit sibling sheet symbols share a logical document and compile to stable physical channels. |
| [0015](0015-derived-polygon-copper.md) | A persisted pour plan drives derived copper, connectivity and CAM. |
| [0016](0016-silkscreen-export.md) | Clip silkscreen at export while preserving full footprint geometry. |
| [0017](0017-scoped-simulation.md) | Explicit schematic scopes and typed, reusable test setups run in batch ngspice. |
| [0018](0018-simulation-probes-and-runtime.md) | Package the batch solver and keep physical probe selections in each simulation setup. |
| [0019](0019-simulation-assets.md) | Keep SPICE candidates with symbols and reviewed assignments with experiments. |
| [0020](0020-simulation-channels.md) | Assign channels independently and measure shared physical pins once. |
| [0021](0021-project-git.md) | Review and commit native projects with Git and build manufacturing releases from tags. |
| [0022](0022-authored-components.md) | Validate linked custom component models in one project transaction. |
| [0023](0023-mechanical-assembly.md) | Share mechanical geometry, retain STEP source and export placed assemblies. |
| [0024](0024-board-graphics.md) | Keep artwork as board geometry with explicit copper, overlay or solder mask semantics. |
| [0025](0025-rule-coverage.md) | Track public rule coverage separately from executable diagnostic evidence. |
| [0026](0026-power-ports.md) | Store power ports as typed schematic identifiers and resolve ERC flags after connectivity. |
| [0027](0027-schematic-captions.md) | Keep manual schematic text positions in owner coordinates. |
| [0028](0028-connected-selection-drag.md) | Validate physical islands and recover exact geometry on a reverse schematic drag. |
| [0029](0029-schematic-colors.md) | Separate display defaults, drawing overrides and physical net colors. |
| [0030](0030-symbol-style-review.md) | Review fills across providers and retain project styling on matching reimport. |
| [0031](0031-schematic-wire-spans.md) | Select spans at real junctions and normalize wires inside the originating edit. |
| [0032](0032-generic-components.md) | Materialize offline families and keep ratings and review per instance. |
| [0033](0033-generic-symbol-modes.md) | Inherit a generic symbol style or save an override per placement. |
| [0034](0034-generic-pad-arrays.md) | Retain editable array parameters alongside generated generic footprint geometry. |
| [0035](0035-footprint-artwork.md) | Separate assembly, courtyard and printed footprint artwork. |
| [0036](0036-schematic-lead-routing.md) | Reroute a moved schematic lead up to its first fixed electrical node. |
| [0037](0037-route-legs.md) | Keep track width and exit via dimensions with each draft leg. |
| [0038](0038-via-shove.md) | Settle displaced through vias and tracks in one routing transaction. |
| [0039](0039-pcb-loop-removal.md) | Replace only an unambiguous route span and save per-net loop protection. |
| [0040](0040-copper-locks.md) | Protect track and via geometry through routing, cleanup and ordinary edits. |
| [0041](0041-pcb-net-antennae.md) | Measure open and via-ended stubs independently of automatic cleanup. |
| [0042](0042-fixed-copper.md) | Preserve fixed fills and solid regions across repours and join same-net contacts. |
| [0043](0043-patterned-pours.md) | Share patterned copper across connectivity, display and manufacturing. |
| [0044](0044-board-primitives.md) | Preserve free PCB objects without creating library or schematic parts. |
| [0045](0045-layer-stack.md) | Separate copper identity from stack order and drill span. |
| [0046](0046-lamination-review.md) | Warn about mechanical drill dependencies and conflicting core positions. |
| [0047](0047-routing-policy.md) | Resolve ordered physical rules and opt-in fabrication limits on the PCB. |
| [0048](0048-kicad-physical-import.md) | Preserve KiCad routing preferences, inherited bounds and editable board geometry. |
| [0049](0049-local-routing-edits.md) | Keep local routing assistance reversible and separate saved favorites from board rules. |
| [0050](0050-placement.md) | Match channel identities and materialize package routing as editable board copper. |
| [0051](0051-related-signals.md) | Transfer differential intent by identity and measure ordinary routed copper. |
| [0052](0052-signal-timing.md) | Measure explicit paths, use supplied propagation profiles and tune ordinary tracks. |
| [0053](0053-plane-copper.md) | Derive plane copper and commit individual stitching and shielding vias. |
| [0054](0054-routing-planning.md) | Share connection planning and validate revision-bound routing trials. |
| [0055](0055-guided-routing.md) | Review and commit via-free guided selections as one edit. |
| [0056](0056-batch-routing.md) | Run speculative routing passes and replay reviewed additions atomically. |
| [0057](0057-global-routing.md) | Negotiate congestion and optimize only the current job’s routes on private branches. |
| [0058](0058-electrical-routing.md) | Validate coupled and timed groups together and separate reusable strategies from board-specific limits. |
| [0059](0059-placement-routing.md) | Bound placement search by designer intent and compare layouts before committing geometry. |
| [0060](0060-swap-permissions.md) | Declare interchangeability separately from placement, routing and reviewed changes. |
| [0061](0061-schematic-buses.md) | Resolve schematic buses as separate named signals across sheet boundaries. |
| [0062](0062-portable-kicad-import.md) | Preserve drill processes, local dependencies and source review evidence on project import. |
| [0063](0063-physical-package-recipes.md) | Freeze physical package recipes, lands and envelopes per footprint revision. |
| [0064](0064-calculated-surface-lands.md) | Preserve calculated surface land inputs, override status and applied geometry per footprint. |
| [0065](0065-generated-package-bodies.md) | Generate local package solids from a project-owned recipe and preserve explicit STEP overrides. |
| [0066](0066-footprint-batches.md) | Preview and apply project footprint batches as one library change. |
| [0067](0067-independent-component-infrastructure.md) | Preserve Altium engineering relationships and workflows across independent infrastructure. |
| [0068](0068-permanent-release-criterion.md) | Require a complete professional single-board workflow through manufacturing and subsequent revisions for 1.0. |
| [0069](0069-library-update-review.md) | Review logical component updates and physical consequences across the entire project. |
| [0070](0070-constraint-resolution.md) | Share physical rule resolution across the net grid and routing, preserve ECO review and keep waivers separate from raw checks. |
| [0071](0071-schematic-reuse.md) | Separate shared schematic paths, portable copies and sheet presentation. |
| [0072](0072-technical-drawing.md) | Version linked drawings in the Output Job and share physical vector pages across print and export. |
| [0073](0073-desktop-windows.md) | Centralize desktop window construction, sizing and cancellation. |
| [0074](0074-draftsman-editor.md) | Use ordinary drawing tabs and isolate direct print from job configuration. |
| [0075](0075-feature-conformance.md) | Require a source inventory, lifecycle checks, independent review and tutorial evidence for major subsystems. |
| [0076](0076-drawing-publication.md) | Resolve visible drawing references and check geometry and content before publication. |
| [0077](0077-document-rename.md) | Preserve source identity and pending work across local and Git-managed renames. |
| [0078](0078-drawing-labels.md) | Keep view titles and assembly captions local to the drawing while sharing print geometry. |
| [0079](0079-independent-drawings.md) | Save PCB drawings as independent project sources. |
| [0080](0080-drawing-relationships.md) | Separate sheet formatting, datum identity and output routing. |
| [0081](0081-milestone-reviews.md) | Independently review the specification before implementation and test the result against the accepted contract. |
| [0082](0082-output-job-containers.md) | Separate logical jobs, generator settings and ordered folder links. |
| [0083](0083-plot-drill-registration.md) | Couple Gerber and NC registration within a job and retain physical foil intent. |
| [0084](0084-imported-bore-spacing.md) | Preserve nonplated hole clearance independently from mask and drill size. |
| [0085](0085-local-starter-publication.md) | Publish the local starter without overwriting an occupied destination. |
| [0086](0086-local-project-parameters.md) | Resolve project parameters in title fields without replacing stored expressions. |
| [0087](0087-explicit-document-membership.md) | Declare intentional document absence and couple first saves with project membership. |
| [0088](0088-local-template-ownership.md) | Reuse native projects without taking ownership of shared template files. |
| [0089](0089-local-document-defaults.md) | Apply a reviewed schematic default without importing a circuit or linking the destination to the source. |
| [0090](0090-local-board-defaults.md) | Reuse physical PCB configuration with destination rules and existing job layer migration. |
| [0091](0091-local-job-defaults.md) | Preserve plotting intent across projects and reject nonportable Output Job references. |
| [0092](0092-local-drawing-defaults.md) | Bind fabrication drawings to the destination stack independently of viewing direction. |
| [0093](0093-footprint-library-views.md) | Separate the reusable footprint authoring profile from part geometry. |
| [0094](0094-local-symbol-options.md) | Keep local symbol authoring settings independent of electrical definitions. |
| [0095](0095-active-bom-ownership.md) | Separate purchasing layouts and production quantity from approvals and per-board manufacturing. |
| [0096](0096-constraint-workflows.md) | Keep the constraint workflow with the project and transfer source requirements through review. |
| [0097](0097-project-handoff.md) | Preserve unsaved work until a new project session is ready. |
| [0098](0098-document-activation.md) | Keep member, view and activation history independent of tab position. |
| [0099](0099-project-library-ownership.md) | Keep project library browsing and linked edits under session ownership. |
| [0100](0100-free-document-ownership.md) | Distinguish independent copies from existing project members and aliases. |
| [0101](0101-independent-document-save.md) | Reserve independent native edits and protect project members across processes. |
| [0102](0102-free-symbol-definitions.md) | Keep unbound symbol definitions with independent schematic files. |
| [0103](0103-local-project-attachments.md) | Separate project attachments and display order from electrical membership. |
| [0104](0104-independent-schematic-roots.md) | Preserve independent schematic roots and review connectivity on transfer. |
| [0105](0105-open-project-sessions.md) | Address projects by live session in shared navigation and close review. |
| [0106](0106-local-group-files.md) | Save local group references separately from personal layout and recent items. |
| [0107](0107-project-transfers.md) | Keep transferred sources and acquired logical definitions independent. |
| [0108](0108-save-review.md) | Review linked changes before saving or closing. |
| [0109](0109-member-copy.md) | Replace a document link or save an independent copy. |
| [0110](0110-save-project-as.md) | Open an independent project copy while retaining other live owners and group edits. |
| [0111](0111-rename-ownership.md) | Preserve the open design through project, document and group renames. |
| [0112](0112-recovery-history.md) | Separate periodic recovery copies from previous saved versions. |
| [0113](0113-storage-history.md) | Bind history operations and comparisons to the reviewed owner and event. |
| [0114](0114-recover-copy.md) | Distinguish verified prior files from independent recovery candidates. |
| [0115](0115-missing-members.md) | Keep incomplete projects under their original owner and review member repairs together. |
| [0116](0116-panel-layout.md) | Keep docked and floating panel layouts independent of document ownership. |
| [0117](0117-document-regions.md) | Arrange open documents across regions while keeping session ownership stable. |
| [0118](0118-project-order.md) | Track addition order independently of manual tree and drawing order. |
| [0119](0119-stackup-editor.md) | Edit stack construction separately from PCB transfer and disk publication. |
| [0120](0120-native-schematic-connectivity.md) | Separate supply and label keys in new native designs and preserve existing connectivity on reopen. |
| [0122](0122-validation-targets.md) | Stage project validation options together and preserve placed pin identities in findings. |
| [0123](0123-component-links.md) | Preserve explicitly unlinked PCB packages for relinking and review source deletion separately. |
| [0124](0124-pad-faces.md) | Preserve local pad face overrides separately from scalar expansion and board rules. |
| [0125](0125-routing-clicks.md) | Commit each interactive routing click with its via, loop replacement and displacement. |
| [0126](0126-output-validation.md) | Distinguish board validation from electrical checks and warnings in generated output manifests. |
| [0127](0127-background-session-close.md) | Preserve unsaved background edits in a separate native project and isolate standalone CLI saves. |
| [0128](0128-import-publication.md) | Publish the reviewed KiCad project and its report separately from activation. |
| [0129](0129-power-port-conversion.md) | Guard power port conversion against changes in electrical membership. |
| [0130](0130-manual-caption-rotation.md) | Retain upright legacy captions and store newly authored orientations with each instance. |
| [0131](0131-generic-review-intent.md) | Require fresh confirmation when revising approved generic requirements. |
| [0132](0132-schematic-print-modes.md) | Resolve inherited presentation on the desktop print snapshot while keeping output jobs reproducible. |
| [0133](0133-manual-terminal-marks.md) | Preserve existing placements when correcting terminal marks on manual arrays. |
| [0134](0134-package-mark-validation.md) | Check polarity and clear directions for explicit package marks. |
| [0135](0135-fixed-fill-geometry.md) | Preserve four physical corners and the fill constraint through rotation. |
| [0136](0136-unassigned-through-vias.md) | Preserve physical through vias independently of net assignment. |
| [0137](0137-pcb-dimension-references.md) | Resolve PCB measurements in the same transaction as their owners. |
| [0138](0138-occupied-drill-pairs.md) | Preserve occupied drill pairs and land geometry when publishing a stack. |
| [0139](0139-effective-routing-limits.md) | Compose routing limits before fitting preferred sizes to the actual drill process. |
| [0140](0140-generated-terminal-copper.md) | Retire only generated terminal copper with established host links. |
| [0141](0141-room-ownership.md) | Separate PCB room geometry, membership locks and routing ownership. |
| [0142](0142-pour-policy.md) | Keep legacy pour behavior and distinguish via center measurements from shield edge gaps. |
| [0143](0143-routing-intent.md) | Persist terminal roles and bind routing reviews to transient inputs. |
| [0144](0144-batch-review.md) | Compare reviewed geometry and ownership with replay before committing a batch. |
| [0145](0145-reviewed-assignment.md) | Check the exact reviewed optimizer action and support reversal of a pending exchange. |
| [0146](0146-stock-terminals.md) | Separate new generic placements from saved earlier terminal artwork. |
| [0147](0147-document-drop.md) | Resolve document drops using receiving-window input and local targets. |
| [0148](0148-document-guides.md) | Preview pane collapse and insertion before committing a document drop. |
| [0149](0149-layer-width-inheritance.md) | Keep shared preferred widths intact under a stronger local minimum. |
| [0150](0150-waiver-evidence.md) | Resolve individual waivers before filtering and preserve review attribution with the reason. |
| [0151](0151-native-undo-save.md) | Preserve native bytes when saving a reversed schematic or PCB edit. |
| [0152](0152-native-names.md) | Generate Copperfold extensions and preserve existing project paths. |
| [0153](0153-virtual-simulation-parts.md) | Keep generated simulation symbols virtual until a checked physical replacement. |
| [0154](0154-simulation-scope.md) | Recompile scoped connectivity and check terminal identity before binding the experiment. |
| [0155](0155-stimulus-snapshots.md) | Save stimulus ownership, attachment and imported samples in the experiment. |
| [0156](0156-probe-identity.md) | Separate active measurements, solver sensors and schematic annotations. |
| [0157](0157-study-measurements.md) | Preserve per-analysis outcomes, waveform units and actual sampling coordinates. |
| [0158](0158-simulation-data.md) | Preserve measured responses independently of presentation. |
| [0159](0159-agent-simulation.md) | Keep agent model estimates and review distinct. |
| [0160](0160-exact-signal-names.md) | Retain exact electrical identifiers on fresh KiCad design imports. |
| [0161](0161-bus-members-and-classes.md) | Preserve shared bus definitions and generated net class ownership through ECO. |
| [0162](0162-symbol-display-modes.md) | Keep placed drawings, physical terminals and library defaults distinct. |
| [0163](0163-component-participation.md) | Separate PCB, purchase, population and unit simulation choices. |
| [0164](0164-symbol-lettering.md) | Preserve parameter and pin lettering independently of electrical identity. |
| [0165](0165-pin-functions.md) | Keep electrical pin assignments separate from temporary and multiple display names. |
| [0166](0166-sheet-drawings.md) | Keep paths, curves and fills editable without changing electrical connectivity. |
| [0167](0167-schematic-class-ownership.md) | Preserve graphical scope and review schematic contributions to PCB classes. |
| [0168](0168-power-contacts.md) | Separate power contact, electrical role and source presentation. |
| [0169](0169-sheet-text-and-tables.md) | Retain editable sheet text, frame layout and table structure. |
| [0170](0170-schematic-images.md) | Preserve embedded schematic images independently of their original files. |
| [0171](0171-via-process-intent.md) | Separate via processes from mask openings and retain override provenance. |
| [0172](0172-board-captions.md) | Keep editable board strings and component captions independent of purchasing data. |
| [0173](0173-copper-text.md) | Review substituted metal and exterior fabrication notes separately. |
| [0174](0174-embedded-footprint-identity.md) | Keep the schematic footprint request, board identity and physical membership distinct. |
| [0175](0175-internal-connections.md) | Distinguish assembled connections, PCB metal and discrete wire jumpers. |
| [0176](0176-custom-land.md) | Preserve custom pad metal and separate mask artwork. |
| [0177](0177-linked-hardware.md) | Synchronize pinless hardware without inventing contacts. |
| [0178](0178-component-angles.md) | Preserve placed component orientation and local geometry. |
| [0179](0179-board-profiles.md) | Preserve source controls and distinguish machining from markings. |
| [0180](0180-import-models.md) | Separate model custody, display and solid exchange. |
| [0181](0181-migration-process.md) | Keep source manufacturing choices separate from effective output. |
| [0182](0182-offline-component-references.md) | Retain component source documents separately from approved model assignments. |
| [0183](0183-tuning-patterns.md) | Keep editable tuning relationships and actual routed members together. |
| [0184](0184-import-evidence.md) | Keep unresolved terminals in the design independently of migration reports. |
| [0185](0185-migration-ownership.md) | Separate migration jobs from active project ownership and preserve progress inspection. |
| [0186](0186-conditional-lands.md) | Resolve conditional copper lands independently of physical drill spans. |
| [0187](0187-portable-preferences.md) | Stage selected portable settings independently of workstation state. |
| [0188](0188-shortcut-ownership.md) | Resolve general shortcut ownership within an editor while protecting active tools. |
| [0189](0189-command-resources.md) | Share command definitions across menu and toolbar occurrences and validate them together with editor shortcuts. |
| [0190](0190-linux-drop-delivery.md) | Deliver full native Linux file lists to the intended editor or batch dialog. |
| [0191](0191-location-marks.md) | Keep board locations across reopen and scope transient schematic marks to the document. |
| [0192](0192-update-activation.md) | Switch the stable application entry after a verified sibling acknowledges startup. |
| [0193](0193-hatch-contact-policy.md) | Store automatic hatch contacts with the pour to keep prior artwork reproducible. |
| [0194](0194-board-assembly-bodies.md) | Own independent STEP occurrences in the PCB, retain accepted geometry offline and distinguish actual fit from bounds. |
| [0195](0195-sheet-numbering.md) | Keep sheet numbering and compiled overrides separate from board identities. |
| [0196](0196-physical-schematic-output.md) | Select schematic occurrences independently of which names to expand on each page. |
| [0197](0197-portable-batches.md) | Publish local definitions independently of project updates and require affirmative review of changed terminal functions. |
| [0198](0198-physical-assembly-variants.md) | Bind assembly choices to physical occurrences and apply shared option changes to their subscribers. |
| [0199](0199-source-width-sets.md) | Preserve layer ownership and active set definitions through width synchronization. |
| [0200](0200-manufacturer-comparison.md) | Compare manufacturer width limits independently of ordinary routing and board health. |
| [0201](0201-drawing-references.md) | Keep drawing refresh independent and use unresolved geometry only to guide repair. |
| [0202](0202-output-job-identity.md) | Preserve the default job while editing, moving and generating other job documents independently. |
| [0203](0203-local-revision-review.md) | Keep historical inspection, object references and recovery independent of the active edit. |
| [0204](0204-local-release-replay.md) | Separate the portable local delivery recipe from the execution report. |
