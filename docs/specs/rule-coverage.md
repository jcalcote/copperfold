# Electrical and PCB rule coverage

Reviewed 2026-12-18, revisited for [T11](retro-t11-coverage.md) on 2026-12-22 using only Altium’s public [PCB rule index](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types), [electrical rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical), [manufacturing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) and [schematic validation reference](https://www.altium.com/documentation/altium-designer/schematic/design-validation). The following IDs follow the index order and the named validation entries in the violation appendix. Titles describe the engineering intent. The snapshot includes constraints that drive layout rather than emit a separate violation. It excludes the separate harness-design editor. Recheck the indexes before each release. No live comparison has been performed.

2026-12-26 · Rechecked the four public indexes above for migration. SCH54/55 cover net parameter names and values. SCH69 covers floating directives, with narrower local coverage. PCB21 includes checks beyond minimum mask sliver. The [release review](../verification/0.13.0-readiness.md) records the instrumented controls.

**Covered** means a tested local predicate for the supported scope. **Partial** identifies narrower behavior, alternate enforcement or missing interactions. **Gap** applies to an existing workflow and has no equivalent check. **Deferred** requires unsupported design constructs, advanced analysis or an external service. None of these states implies identical defaults, priorities, scoping or UI. A zero count covers enabled checks with applicable constraints only.

## PCB reference

| ID | Check or constraint | Status | Engine coverage or missing behavior |
| --- | --- | --- | --- |
| PCB01 | Spacing of conductors | Partial | DRC_CLEARANCE, DRC_DRILL_COPPER and DRC_POLYGON_CLEARANCE. Symmetric floors for 15 object pairs. Drill and internal package exceptions remain separate |
| PCB02 | Surface leakage path | Deferred | No surface path solver |
| PCB03 | Changed pour | Partial | Pours recomputed from state. No stale flag |
| PCB04 | Electrical shorts | Partial | DRC_CLEARANCE also catches contact at zero configured gap. No permitted short scopes |
| PCB05 | Unassigned pad | Partial | DRC_UNCONNECTED_PIN on component pads without a net or connecting track (including continuous pad extensions), opt-in |
| PCB06 | Disconnected copper | Partial | DRC_UNROUTED groups tracks, lands, continuous filled pad extensions, fixed copper and assigned pours. [M03](011-m03.md), 2026-12-23, adds the optional batch diagnostic DRC_INCOMPLETE_CONNECTION under the same Un-Routed Net control. It reports poor contacts without splitting nets. Detached custom pad fragments need review |
| PCB07 | Vertical electrical separation | Deferred | No stack clearance solver |
| PCB08 | Daisy chain branch distance | Partial | DRC_DAISY_STUB measures a free end or terminal load to the first junction. A dangling extension past a load is excluded. No arc or via barrel length |
| PCB09 | Total signal distance | Partial | DRC_HIGH_SPEED · Endpoint length including traversed barrels and supplied pin lengths |
| PCB10 | Group length matching | Partial | DRC_HIGH_SPEED · Group range against length and delay budgets |
| PCB11 | Backdrill stub | Deferred | Partial spans supported, no backdrill analysis |
| PCB12 | Via budget | Partial | DRC_HIGH_SPEED · Traversed vias per path |
| PCB13 | Parallel run coupling | Partial | DRC_HIGH_SPEED sums same-layer exposure by net pair along an xSignal. Differential pairs excluded. No adjacent-layer check or field solver |
| PCB14 | Reference continuity | Partial | DRC_HIGH_SPEED · Projected reference pour and return via checks |
| PCB15 | Via beneath surface pad | Partial | DRC_ROUTING_PLAN optional overlap prohibition |
| PCB16 | Sharp internal corner | Partial | DRC_ACUTE_ANGLE at straight track junctions including T branches |
| PCB17 | Distance to perimeter | Partial | DRC_BOARD_EDGE and DRC_OUTSIDE_BOARD. Independent containment at zero. No arbitrary object class scopes |
| PCB18 | Bore limits | Covered | DRC_MIN_HOLE_SIZE and DRC_MAX_HOLE_SIZE use drill diameter with [process-specific imported floors](../verification/retro-v09-rules.md) |
| PCB19 | Spacing between bores | Covered | DRC_HOLE_CLEARANCE covers plated, nonplated and slotted bores |
| PCB20 | Allowed drill spans | Partial | Via definitions, DRC_VIA_LAMINATION and DRC_FABRICATION_SPAN. No arbitrary layer-pair predicates |
| PCB21 | Mask web | Partial | DRC_MASK_SLIVER across openings. DRC_MASK_BRIDGE checks exposed foreign copper and same-footprint permissions. No internal neck analysis |
| PCB22 | Plated rim | Partial | DRC_ANNULAR_RING includes slot endpoints. Composite pad outline not measured |
| PCB23 | Dangling copper | Partial | DRC_NET_ANTENNAE for free and via-ended track and routed arc stubs. Arbitrary near contacts remain open |
| PCB24 | Legend spacing | Partial | DRC_SILK_CLEARANCE across distinct owners on one side, including non-text overlay graphics |
| PCB25 | Legend versus exposed areas | Partial | DRC_SILK_MASK compares openings including filled artwork. Exposed-copper mode pending (DC-173) |
| PCB26 | Stencil sizing | Partial | DRC_PROCESS_OPENING and DRC_PASTE_BRIDGE check collapsed component land openings and touching stencil owners. Confirm variants separately |
| PCB27 | Mask sizing | Partial | DRC_PROCESS_OPENING checks collapsed land apertures. Explicit closed windows remain intentional |
| PCB28 | Package separation | Partial | DRC_PLACEMENT on same-side courtyard or fallback bounding boxes. Separate [assembly fit checks](../../crates/eda-engine/tests/assembly_fit.rs) cover scoped body clearance in PCB 3D. Batch DRC alone does not verify fit |
| PCB29 | Allowed orientation | Deferred | Altium placement reference explicitly says DRC does not observe this rule |
| PCB30 | Package height | Partial | DRC_PLACEMENT compares explicit heights against room limits |
| PCB31 | Placement net exclusions | Deferred | Placement alternatives lack a net exclusion rule for scoring |
| PCB32 | Placement side restrictions | Partial | DRC_PLACEMENT on component-specific permitted sides |
| PCB33 | Placement rooms | Partial | DRC_PLACEMENT checks member containment and exclusive rooms |
| PCB34 | Coupled traces | Partial | DRC_DIFFERENTIAL_PAIR checks straight runs, gap, track width, mismatch, via spans and uncoupled length. Arcs require review |
| PCB35 | Escape routing | Partial | Explicit grouped pad offsets and via rules. Automatic planning open |
| PCB36 | Bend style | Partial | Interactive corner modes only |
| PCB37 | Routing layer permission | Partial | Per-net allowlist on signal layers. No class inheritance |
| PCB38 | Local neck width | Partial | Threshold and narrow run length. No subminimum width waiver |
| PCB39 | Net routing order | Partial | Preflight and batch passes respect net priority. No class inheritance |
| PCB40 | Connection order | Partial | Airwire topology, explicit From-Tos and measured daisy stubs. No full physical path order check |
| PCB41 | Via dimensions | Partial | Scoped routing diameter and drill limits, profile, hole and rim checks. Templates remain open |
| PCB42 | Trace dimensions | Partial | DRC_TRACK_WIDTH and DRC_TRACK_WIDTH_MAX with scoped widths. Preferred width guides routing |
| PCB43 | Wire bonds | Deferred | No die bonding editor |
| PCB44 | Pour attachment | Partial | DRC_THERMAL_SPOKES checks requested centerlines against rebuilt contours. DRC_HATCH_CONNECTION and DRC_HATCH_RELIEF check local hatch contact and relief. No minimum post-etch spoke width |
| PCB45 | Negative plane spacing | Deferred | Positive pours only |
| PCB46 | Negative plane attachment | Deferred | Positive pours only |
| PCB47 | Falling signal delay | Deferred | No board SI solver |
| PCB48 | Rising signal delay | Deferred | No board SI solver |
| PCB49 | Controlled impedance | Partial | DRC_HIGH_SPEED · External profile width and preferred gap checks. No impedance solver |
| PCB50 | Falling transition excess | Deferred | No board SI solver |
| PCB51 | Rising transition excess | Deferred | No board SI solver |
| PCB52 | Low signal level | Deferred | No board SI solver |
| PCB53 | Excitation | Deferred | No board SI solver |
| PCB54 | High signal level | Deferred | No board SI solver |
| PCB55 | Falling slew | Deferred | No board SI solver |
| PCB56 | Rising slew | Deferred | No board SI solver |
| PCB57 | Rail classification for SI | Deferred | No board SI solver |
| PCB58 | Falling transition undershoot | Deferred | No board SI solver |
| PCB59 | Rising transition undershoot | Deferred | No board SI solver |
| PCB60 | Approach angle at SMD pad | Partial | Optional axial entry on track endpoints |
| PCB61 | Narrowing near SMD pad | Partial | Narrow run limit. No pad width ratio exception |
| PCB62 | First bend at SMD pad | Partial | First bend edge distance on endpoint tracks |
| PCB63 | SMD escape to plane | Partial | DRC_SMD_TO_PLANE on centerline paths to drilled plane contacts |
| PCB64 | Probe geometry and access | Partial | DRC_TESTPOINT_ACCESS for assigned pads and vias |
| PCB65 | Probe requirements | Partial | DRC_TESTPOINT_USAGE by stage and net |

## Schematic reference

| ID | Validation intent | Status | Engine coverage or missing behavior |
| --- | --- | --- | --- |
| SCH01 | Bus member outside range | Partial | ERC_BUS checks labeled direct and diagonal taps |
| SCH02 | Bus notation syntax | Partial | ERC_BUS checks indexed ranges using double dots |
| SCH03 | Invalid index limits | Partial | ERC_BUS bounds unsigned spans |
| SCH04 | Conflicting index direction | Partial | ERC_BUS_ORDER on reversed declarations |
| SCH05 | Bus size disagreement | Partial | ERC_BUS checks conflicting declarations and interface extents |
| SCH06 | Scalar placed on vector or inverse | Partial | ERC_BUS_SCALAR checks scalar sheet interfaces on a bus without a wire. ERC_BUS checks detached ranges and unlabeled members |
| SCH07 | Mixed bus naming conventions | Partial | ERC_BUS rejects colon ranges. Other notation remains open |
| SCH08 | Removed managed part | Deferred | Workspace catalog |
| SCH09 | Model terminal mapping | Partial | ERC_UNMAPPED_PIN for footprint bindings. Simulation has separate preflight |
| SCH10 | Disallowed component state | Deferred | Managed lifecycle |
| SCH11 | Stale managed revision | Deferred | Managed lifecycle |
| SCH12 | Repeated package unit | Partial | ERC_PACKAGE_CONFLICT checks duplicate slots, overlapping nonshared pins and package consistency. Channel variations need review |
| SCH13 | Repeated pin identifier | Partial | Conflicting bindings checked. Shared terminals require review |
| SCH14 | Reference uniqueness | Covered | ERC_DUPLICATE_DESIGNATOR across physical parts |
| SCH15 | Extra alternate-view pin | Deferred | No display mode comparison |
| SCH16 | Generic managed component | Partial | ERC_GENERIC_COMPONENT flags local placeholders until explicit review. Managed Workspace classification remains open |
| SCH17 | Hidden connection mismatch | Partial | ERC_HIDDEN_NET · Shared package pin hidden supply names |
| SCH18 | Inconsistent visibility | Partial | ERC_PIN_VISIBILITY · Shared physical pin across placed units |
| SCH19 | Part model unavailable | Partial | ERC_MISSING_FOOTPRINT. Mechanical and simulation review separate |
| SCH20 | Absent alternate-view pin | Deferred | No display mode comparison |
| SCH21 | Repeated entry on a sheet symbol | Covered | ERC_DUPLICATE_TERMINAL per symbol |
| SCH22 | Repeated channel index | Partial | Explicit instances and annotation guards only |
| SCH23 | Pending annotation | Covered | ERC_UNANNOTATED blank or question-mark suffix |
| SCH24 | Unplaced units | Partial | ERC_UNUSED_SUBPART for recognized package families |
| SCH25 | Ambiguous shared sheet path | Deferred | No managed device sheets |
| SCH26 | Recursive hierarchy | Partial | ERC_SHEET_REFERENCE detects recursive symbol paths in the loaded graph. File loading can reject invalid documents earlier |
| SCH27 | Missing subordinate document | Partial | ERC_SHEET_REFERENCE locates unresolved child references in memory. Missing files may stop project loading first |
| SCH28 | Ambiguous hierarchy root | Partial | ERC_MULTIPLE_ROOTS · Hierarchical projects with multiple roots |
| SCH29 | Child port missing parent | Covered | ERC_SHEET_INTERFACE includes direction |
| SCH30 | Parent entry missing child | Covered | ERC_SHEET_INTERFACE includes direction |
| SCH31 | Duplicate logical sheet name | Partial | ERC_SHEET_NAME · Duplicate source sheet names |
| SCH32 | Harness definition collision | Deferred | Harness |
| SCH33 | Harness type spelling | Deferred | Harness |
| SCH34 | Invalid harness endpoint | Deferred | Harness |
| SCH35 | Untyped harness | Deferred | Harness |
| SCH36 | Mixed harness types | Deferred | Harness |
| SCH37 | Unused harness entry | Deferred | Harness |
| SCH38 | Undefined harness type | Deferred | Harness |
| SCH39 | Implicit hidden supply net | Partial | Compilation only |
| SCH40 | Hidden supply attachment | Partial | Compilation only |
| SCH41 | Bus attached to bundle | Deferred | Harness and bus |
| SCH42 | Reversed pair polarity | Deferred | Explicit positive and negative nets lack a separate expected device polarity declaration |
| SCH43 | Pair missing at device | Deferred | No required device pair declarations to compare against net membership |
| SCH44 | Invalid pair binding | Partial | ERC_PAIR_MEMBER on missing or reused explicit compiled members. No naming inference |
| SCH45 | Repeated net identifiers | Partial | ERC_DUPLICATE_NET · Separate compiled nets sharing an exact name |
| SCH46 | External name drift | Deferred | External net service |
| SCH47 | Unattached net name | Covered | ERC_FLOATING_NET_LABEL at anchor |
| SCH48 | Unattached supply symbol | Partial | Only labels and modeled pins |
| SCH49 | Supply scope change | Partial | ERC_POWER_PORT_SCOPE · Optional warning on global rails reaching sheet interfaces. Global semantics remain unchanged |
| SCH50 | Bundle attached to bus | Deferred | Harness and bus |
| SCH51 | Bundle attached to scalar | Deferred | Harness |
| SCH52 | Pair lacking minus | Partial | ERC_PAIR_MEMBER on missing or reused explicit compiled members. No naming inference |
| SCH53 | Pair lacking plus | Partial | ERC_PAIR_MEMBER on missing or reused explicit compiled members. No naming inference |
| SCH54 | Unnamed net property | Gap | Parameter sets exist. No dedicated net property name check |
| SCH55 | Empty net property | Gap | Parameter sets exist. No dedicated net property value check |
| SCH56 | Isolated input | Partial | ERC_FLOATING_INPUT or ERC_REQUIRED_PIN_UNCONNECTED |
| SCH57 | Repeated terminal classes | Partial | ERC_OUTPUT_CONFLICT for strong drivers |
| SCH58 | Conflicting net aliases | Partial | ERC_MULTIPLE_NET_NAMES for compiled labels |
| SCH59 | Missing source | Partial | ERC_UNDRIVEN_NET opt-in. Terminal nets excluded, so interface matching cannot prove a driver exists upstream |
| SCH60 | Single contact | Partial | ERC_SINGLE_PIN_NET for attached pins |
| SCH61 | Incompatible connections | Partial | ERC_PIN_CONFLICT · Pin type and Unconnected matrix with separate output and no-connect rules. Port cells pending |
| SCH62 | Port matching | Partial | Parent-child interfaces only |
| SCH63 | Reused differential member | Partial | ERC_PAIR_MEMBER on missing or reused explicit compiled members. No naming inference |
| SCH64 | Repeated port identifier | Covered | ERC_DUPLICATE_TERMINAL per sheet |
| SCH65 | Disconnected electrical object | Partial | Required pins, optional inputs, wires and interfaces only |
| SCH66 | Free wires | Partial | ERC_FLOATING_WIRE checks pinless wire networks without terminals |
| SCH67 | Repeated file membership | Partial | Native project checks outside ERC |
| SCH68 | Alternate part addition | Partial | Variant editor checks separately |
| SCH69 | Orphan directive | Partial | ERC_DIRECTIVE reports unattached parameter sets during project validation. No general probe and No ERC marker parity claim. |
| SCH70 | Broken variant reference | Partial | Variant validation outside ERC |
| SCH71 | Object outside drawing page | Partial | ERC_OUTSIDE_SHEET · Electrical drawing anchors and wire or bus vertices |
| SCH72 | Grid mismatch | Partial | ERC_OFF_GRID · Opt-in snap-grid anchor diagnostic |
| SCH73 | Property type disagreement | Deferred | No typed parameter comparison |
| SCH74 | Property value disagreement | Deferred | No parameter conflict policy |

## Executable evidence

Run `python3 scripts/verify_rule_coverage.py --exercise` for the instrumented suite. Every link below must pass in the named Cargo target and test. Two consecutive raw checks in that test and domain must share project and document IDs. The rule must be available in both, with a finding in exactly one. ERC checks the report mode or availability of an explicit matrix cell. For `ERC_PIN_CONFLICT` and `ERC_OUTPUT_CONFLICT`, both observations must also retain the same complete matrix overrides, including No Report cells. DRC uses the engine’s limit and applicability checks before desktop filtering and waivers. A project with the same IDs can still be a different copy. The guard cannot infer whether the edit was relevant, prove the same objects were tested, or verify every assertion. Review the changed inputs and assertions separately. Production builds leave the rule-audit feature off.

[T11 review](../verification/retro-t11-coverage.md) · 2026-12-22 · RUL-004/005. The active controls include snapping an off-grid anchor back to grid, detaching a port from a global rail, changing a pin while retaining its matrix override, adding a via to reach the plane and narrowing oversized tracks to the maximum. Other controls attach the missing unit to the same package, bind the second differential member to a distinct wired net, reconcile the hidden supply names and move the imported keepout while retaining its restrictions. A change from Warning to No Report does not count as a repair. Run `python3 scripts/test_verify_rule_coverage.py` for negative controls on matrix suppression, disabled checks and wrong attribution. The geometric pair matrix moves the second owner while retaining both IDs. The threshold sweeps change the limit on fixed geometry. The empty-frame control widens a centered stroke to touch both walls and expects one witness. At zero surface clearance a zero gap meets the limit. Copper short detection remains independent.

Tests live in crates/eda-engine/tests except for the pours unit test. It injects a stale island into a thread-local test cache, detects a foreign trace and verifies the fault clears on repour. See [0.7.0 verification](../verification/0.7.0-rules.md) and the [scope limits](rules.md#r14r16-validation-controls).

| Engine identifier | Scenario |
| --- | --- |
| `DRC_PROCESS_OPENING` | `fabrication_rules::mask_and_paste_process_faults_recover_without_changing_copper` |
| `DRC_PASTE_BRIDGE` | `fabrication_rules::mask_and_paste_process_faults_recover_without_changing_copper` |
| `DRC_THERMAL_SPOKES` | `polygons::thermal_spokes_detect_clipped_arm_after_repours` |
| `DRC_HATCH_CONNECTION` | `polygons::hatch_obstruction_rejects_only_blocked_links_and_reports_local_failures` |
| `DRC_HATCH_RELIEF` | `polygons::hatch_oversized_spokes_cannot_short_the_relief` |
| `DRC_DAISY_STUB` | `planning::daisy_branch_length_follows_bends_and_stops_at_first_junction` |
| `DRC_DIFFERENTIAL_PAIR` | `signals::partial_pair_gap_excess_is_not_masked_by_a_good_run` |
| `ERC_PACKAGE_CONFLICT` | `rule_coverage::multipart_units_keep_distinct_slots_and_consistent_bindings` |
| `ERC_SHEET_REFERENCE` | `buses::scalar_terminal_and_child_reference_faults_are_independent` |
| `ERC_BUS_SCALAR` | `buses::scalar_terminal_and_child_reference_faults_are_independent` |
| `DRC_ROUTING_VIA_STYLE` | `routing_styles::via_size_modes_and_existing_copper_use_the_same_limits` |
| `DRC_VIA_LAMINATION` | `stack::lamination_checks_placed_spans_and_recovers` |
| `DRC_FABRICATION_SPAN` | `physical::profile_rejects_blind` |
| `DRC_ANNULAR_RING` | `fabrication_rules::annular_ring_equality_passes_and_smaller_rings_identify_the_vias` |
| `DRC_ANNULAR_RING` | `rule_coverage::slot_end_controls_annular_ring` |
| `DRC_BOARD_EDGE` | `reference_board::board_graphics_persist_plot_on_the_selected_layer_and_check_clearance` |
| `DRC_HIGH_SPEED` | `timing::timing_and_tuning` |
| `DRC_ROUTING_PLAN` | `planning::planning_constraints` |
| `DRC_DIFFERENTIAL_PAIR` | `signals::limits_and_skew` |
| `DRC_UNCONNECTED_PIN` | `planning::no_net_pin_requires_absent_copper_and_side_constraints_persist` |
| `DRC_PLACEMENT` | `planning::no_net_pin_requires_absent_copper_and_side_constraints_persist` |
| `DRC_ACUTE_ANGLE` | `planning::track_angles_use_the_same_junctions_in_interactive_and_batch` |
| `DRC_SMD_TO_PLANE` | `planning::plane_reach_counts_bends_and_requires_actual_contact` |
| `DRC_PLACEMENT` | `placement::room_limits` |
| `DRC_CLEARANCE` | `reference_board::board_graphics_persist_plot_on_the_selected_layer_and_check_clearance` |
| `DRC_CLEARANCE` | `reference_board::routed_power_io_reports_exact_faults_and_clears_after_repair` |
| `DRC_CLEARANCE` | `rule_coverage::all_copper_and_mechanical_pairs_detect_overlap_and_repair` |
| `DRC_CLEARANCE` | `planning::scoped_pair_floor_is_symmetric_and_agrees_with_preview` |
| `DRC_CLEARANCE` | `planning::region_pair_broad_phase_and_preview_use_scoped_reach` |
| `DRC_DRILL_COPPER` | `rule_coverage::all_copper_and_mechanical_pairs_detect_overlap_and_repair` |
| `DRC_BOARD_KEEPOUT` | `primitives::selective_keepout_uses_layer_and_object_type` |
| `DRC_FOOTPRINT_KEEPOUT` | `library_import::footprint_rules_and_process_artwork_follow_the_placed_component` |
| `DRC_HOLE_CLEARANCE` | `fabrication_rules::hole_spacing_threshold_and_repair` |
| `DRC_HOLE_CLEARANCE` | `rule_coverage::all_copper_and_mechanical_pairs_detect_overlap_and_repair` |
| `DRC_MASK_SLIVER` | `fabrication_rules::filled_artwork_checks_separation_containment_faces_and_repair` |
| `DRC_MAX_HOLE_SIZE` | `fabrication_rules::drill_range_includes_nonplated_holes_and_accepts_the_limits` |
| `DRC_MIN_HOLE_SIZE` | `fabrication_rules::drill_range_includes_nonplated_holes_and_accepts_the_limits` |
| `DRC_MIN_HOLE_SIZE` | `physical::imported_profile_separates_mechanical_and_laser_minima_on_the_same_span` |
| `DRC_ROUTING_VIA_STYLE` | `physical::imported_profile_separates_mechanical_and_laser_minima_on_the_same_span` |
| `DRC_OUTSIDE_BOARD` | `reference_board::drc_rejects_track_crossing_outline_with_midpoint_inside` |
| `DRC_POLYGON_CLEARANCE` | `pours::stale_pour_catches_foreign_track_and_repour_recovers` |
| `DRC_SILK_CLEARANCE` | `fabrication_rules::filled_artwork_checks_separation_containment_faces_and_repair` |
| `DRC_SILK_MASK` | `fabrication_rules::clear_center_of_a_mask_frame_remains_clear` |
| `DRC_SILK_MASK` | `fabrication_rules::filled_artwork_checks_separation_containment_faces_and_repair` |
| `DRC_SILK_TEXT_WIDTH` | `fabrication_rules::silk_checks_use_plotted_strokes_and_separate_board_faces` |
| `DRC_TESTPOINT_ACCESS` | `testpoints::tenting_after_assignment_locates_the_fault_and_removal_recovers` |
| `DRC_TESTPOINT_USAGE` | `testpoints::usage_override_counts_distinct_sites_across_faces_and_detects_prohibition` |
| `DRC_TRACK_WIDTH` | `reference_board::schematic_constraint_reaches_pcb_only_through_eco` |
| `DRC_TRACK_WIDTH_MAX` | `fabrication_rules::maximum_track_width_reports_wide_copper_and_preferred_width_is_advisory` |
| `DRC_NET_ANTENNAE` | `polygons::net_antennae_follow_actual_pour_contacts_on_the_other_layer` |
| `DRC_NET_ANTENNAE` | `routing_styles::net_antennae_measure_an_open_branch_through_bends_and_a_terminal_via` |
| `DRC_NET_ANTENNAE` | `reference_board::routed_power_io_reports_exact_faults_and_clears_after_repair` |
| `DRC_INCOMPLETE_CONNECTION` | `polygons::incomplete_connections_test_centers_on_common_foil_without_splitting_the_net` |
| `DRC_UNROUTED` | `rule_coverage::pad_extension_needs_continuous_copper_to_the_land` |
| `DRC_UNROUTED` | `reference_board::routed_power_io_reports_exact_faults_and_clears_after_repair` |
| `DRC_UNROUTED` | `routed_board_revision::adding_a_surface_test_point_keeps_every_original_route_and_placement` |
| `ERC_DUPLICATE_DESIGNATOR` | `rule_coverage::annotation_mapping_package_and_interface_defects_are_located` |
| `ERC_DUPLICATE_TERMINAL` | `rule_coverage::annotation_mapping_package_and_interface_defects_are_located` |
| `ERC_FLOATING_INPUT` | `rule_coverage::pin_wire_and_mode_recovery` |
| `ERC_BUS` | `buses::bus_diagnostics` |
| `ERC_BUS_ORDER` | `buses::bus_diagnostics` |
| `ERC_HIDDEN_NET` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_PIN_VISIBILITY` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_MULTIPLE_ROOTS` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_SHEET_NAME` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_DUPLICATE_NET` | `rule_coverage::separate_port_nets_and_power_scope_are_independent` |
| `ERC_POWER_PORT_SCOPE` | `rule_coverage::separate_port_nets_and_power_scope_are_independent` |
| `ERC_PAIR_MEMBER` | `rule_coverage::pair_members_require_distinct_compiled_nets` |
| `ERC_PIN_CONFLICT` | `rule_coverage::connection_matrix_scopes_modes_and_reopens` |
| `ERC_OUTSIDE_SHEET` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_OFF_GRID` | `rule_coverage::source_checks_distinguish_instances_and_geometry` |
| `ERC_FLOATING_NET_LABEL` | `rule_coverage::power_flags_drive_only_the_attached_net_without_joining_crossings` |
| `ERC_FLOATING_NET_LABEL` | `reference_board::editing_net_labels_preserves_identity_and_checks_the_local_anchor` |
| `DRC_MASK_BRIDGE` | `pad_frames::custom_mask_permission_never_clears_foreign_track` |
| `DRC_TEARDROP_HOST` | `kicad_zone_revision::missing_route_is_reported_per_region_and_blocks_films` |
| `DRC_PAD_CONNECTIONS` | `connections::unresolved_terminal_numbers_clear_after_repair` |
| `ERC_PIN_CONNECTIONS` | `connections::unresolved_terminal_numbers_clear_after_repair` |
| `ERC_DIRECTIVE` | `directives::validate_detects_detached_directive_until_reattached` |
| `ERC_COMPILE_MASK` | `simulation_scope::mask_validation_preserves_automatic_hierarchy` |
| `ERC_MASK_SCOPE` | `simulation_scope::mask_validation_preserves_automatic_hierarchy` |
| `ERC_VIRTUAL_COMPONENT` | `simulation_replay::release_erc_identifies_virtual_placements` |
| `ERC_FLOATING_WIRE` | `rule_coverage::pin_wire_and_mode_recovery` |
| `ERC_MISSING_FOOTPRINT` | `reference_board::missing_footprint_stays_editable_and_ecos_partial_valid_rows` |
| `ERC_MULTIPLE_NET_NAMES` | `reference_board::explicit_junction_connects_crossing_wires` |
| `ERC_NO_CONNECT_WIRED` | `fabrication_rules::connected_no_connect_and_mixed_drivers_are_reported` |
| `ERC_NO_CONNECT_WIRED` | `kicad_project::two_instances_use_their_saved_annotations_and_board_land_patterns` |
| `ERC_OUTPUT_CONFLICT` | `fabrication_rules::connected_no_connect_and_mixed_drivers_are_reported` |
| `ERC_OUTPUT_CONFLICT` | `rule_coverage::every_pair_is_checked_in_both_orders` |
| `ERC_REQUIRED_PIN_UNCONNECTED` | `rule_coverage::pin_wire_and_mode_recovery` |
| `ERC_SHEET_INTERFACE` | `hierarchical_sheet::split_routed_power_io_repair_interface_and_reopen` |
| `ERC_SINGLE_PIN_NET` | `rule_coverage::pin_wire_and_mode_recovery` |
| `ERC_GENERIC_COMPONENT` | `generic::reviewed_order_identity_and_shared_definitions` |
| `ERC_UNANNOTATED` | `rule_coverage::annotation_mapping_package_and_interface_defects_are_located` |
| `ERC_UNDRIVEN_NET` | `rule_coverage::power_flags_drive_only_the_attached_net_without_joining_crossings` |
| `ERC_UNDRIVEN_NET` | `rule_coverage::pin_wire_and_mode_recovery` |
| `ERC_UNMAPPED_PIN` | `rule_coverage::annotation_mapping_package_and_interface_defects_are_located` |
| `ERC_UNUSED_SUBPART` | `rule_coverage::annotation_mapping_package_and_interface_defects_are_located` |

### Supplemental checks

These historical links exercise configuration, imports, partial predicates or related interactions. Keep them as supplementary evidence outside the paired gate. They receive no paired observation credit.

| Diagnostic | Test module · case |
| --- | --- |
| `DRC_CLEARANCE` | `fabrication_rules · zero_spacing_does_not_permit_a_short` |
| `DRC_CLEARANCE` | `net_change_eco · unnamed_identity_choice_is_reviewed_and_stale_or_skipped_rows_cannot_change_copper` |
| `DRC_DRILL_COPPER` | `reference_board · mounting_hole_checks_copper_and_failed_drill_leaves_no_output_set` |
| `DRC_MASK_SLIVER` | `fabrication_rules · mask_sliver_uses_each_sides_actual_openings` |
| `DRC_POLYGON_CLEARANCE` | `polygons · same_net_neighbors_share_their_edge_and_clip_at_the_board` |
| `DRC_SILK_CLEARANCE` | `fabrication_rules · silk_checks_use_plotted_strokes_and_separate_board_faces` |
| `DRC_SILK_MASK` | `fabrication_rules · silk_checks_use_plotted_strokes_and_separate_board_faces` |
| `DRC_SILK_TEXT_WIDTH` | `fabrication_rules · manual_legend_round_trips_and_follows_component_without_changing_connectivity` |
| `DRC_TRACK_WIDTH` | `net_change_eco · merging_cannot_retire_a_net_with_a_scoped_rule` |
| `DRC_TRACK_WIDTH` | `reference_board · explicit_power_net_width_overrides_the_fixture_default_only_after_transfer` |
| `DRC_TRACK_WIDTH` | `reference_board · track_width_rule_distinguishes_below_and_at_threshold` |
| `DRC_UNROUTED` | `kicad_project · two_instances_use_their_saved_annotations_and_board_land_patterns` |
| `DRC_UNROUTED` | `polygons · same_net_neighbors_share_their_edge_and_clip_at_the_board` |
| `ERC_DUPLICATE_DESIGNATOR` | `multipart · split_quad_nor_uses_one_package_across_sheets_and_reopens_offline` |
| `ERC_FLOATING_WIRE` | `reference_board · editing_net_labels_preserves_identity_and_checks_the_local_anchor` |
| `ERC_MULTIPLE_NET_NAMES` | `multipart · shared_pin_conflicts_and_declared_hidden_supplies_follow_the_physical_pad` |
| `ERC_NO_CONNECT_WIRED` | `rule_coverage · every_pair_is_checked_in_both_orders` |
| `ERC_REQUIRED_PIN_UNCONNECTED` | `library_import · kicad_stacked_supply_connects_both_lands_and_preserves_process_windows` |
| `ERC_SHEET_INTERFACE` | `hierarchical_sheet · five_channels_share_one_editor_and_keep_independent_pcb_links` |
| `ERC_SINGLE_PIN_NET` | `library_import · shared_switch_contacts_remain_distinct_and_follow_their_terminal_net` |
| `ERC_UNDRIVEN_NET` | `rule_coverage · every_pair_is_checked_in_both_orders` |

### Pin and physical object matrices

- `rule_coverage::every_pair_is_checked_in_both_orders` constructs two pins and a real wire for all 12 × 12 entries, including 78 unordered cases. The independent expected rows live in that test. Output and power output are strong drivers. Two such contacts conflict. NoConnect objects wired to anything report individually. The undriven advisory treats passive, free, unspecified and input-only combinations as lacking an explicit source. Open collectors, open emitters and tri-state pins can drive but are not assumed to be driving simultaneously. Other cells are silent under current policy. Project Options can override individual pin pairs. Named power ports can join matching supplies but do not themselves drive the net. A power flag marks the attached supply as driven without joining crossings. Port and sheet entry electrical pair checks and context-sensitive pull-ups remain open. This is Copperfold policy, not an observed Altium default matrix.
- Required disconnected contacts are errors. Isolated optional inputs, nets attached to only one physical contact and wire networks with no pin or terminal warn. Pin-only checks avoid duplicate shared contacts, intentional NCs and unresolved hierarchy boundaries. Unused units and undriven-net messages default to No Report. Enable them under Project Options → Error Reporting. The mode round trip covers every ERC registry entry. There is no equivalent per-rule DRC severity control.
- `rule_coverage::all_copper_and_mechanical_pairs_detect_overlap_and_repair` covers all 21 pairs of tracks, vias, unassigned pads, footprint regions, board copper graphics and nonplated holes with touching interiors and spatial separation. Same-net exemptions, opposite faces, plated slots, pours, keepouts and silk/mask use additional targeted tests. The matrix does not claim every orientation, primitive shape, topology, route preview or same-net exception.
- Surface checks compare distinct owners on the same side, including filled geometry, wide edges, label strokes and custom openings. They use the closest witness per owner pair before perimeter clipping. They do not compute a Boolean union of every aperture or check narrow webs within one graphic. A graphic that straddles the perimeter needs plot inspection. Post-edit copper and drill checks do not imply full interactive avoidance.
- For releases, inspect the Gap and Partial rows, set the applicable numeric limits, run unfiltered checks, inspect the actual plots and independently verify manufacturing constraints. DRC and ERC cannot establish circuit intent or suitability for fabrication.

## Change detection

Linux CI compares the reference row sets, registry, quoted ERC and DRC identifiers across eda-engine/src, live scenario links and the following reviewed declaration members. This lightweight guard reads rustfmt-formatted declarations. It does not detect semantic changes inside an existing variant, prove the tests are sufficient or fetch vendor updates. For new primitives update the relevant pair tests and explain any exclusions before revising these entries. For new rules add a scenario and classify the corresponding public reference.

| Declaration | Reviewed members |
| --- | --- |
| `Board` | `assembly location_marks drops stack_details timing signals placement primitives fixed_copper graphics legend id outline routing stack copper_layers pours via_tenting mounting_holes allow_soldermask_bridges_in_footprints drawings land_policies parameters patterns via_process` |
| `NetClass` | `name nets` |
| `Policy` | `via_ring_um import_notes planning generated classes rules profiles active component_classes generated_classes kicad_default user_classes checker sets` |
| `Rule` | `laser name disabled class net exclude_nets component layer width diameter drill clearance pair_um opposing_net class_default manufacturing ordered_clearance id set imported` |
| `Profile` | `mechanical_drill_only name width clearance drill ring build` |
| `Build` | `Review Standard Reversed ThroughOnly` |
| `StackDetails` | `symmetry masks foils implicit_gap finish source` |
| `StackLayer` | `via_types layer name copper_um dielectric_um material dk_milli plane` |
| `ViaType` | `end micro lands_um` |
| `Pcb` | `id revision board components pads nets tracks vias applied_constraints` |
| `BoardGraphic` | `material id bottom triangles locked` |
| `GraphicMaterial` | `Overlay Copper SolderMask` |
| `PadFaces` | `solder tented no_paste` |
| `PcbPad` | `faces assembly_accessible testpoints mask_expansion paste_expansion id component_id footprint_pad_id number net_id source_nc source_tenting` |
| `Track` | `locked id net_id layer width vertices width_nm` |
| `Via` | `micro locked testpoints tented id net_id position diameter drill layer_mask diameter_nm drill_nm protection` |
| `Zone` | `Pour Cutout Keepout` |
| `Layer` | `Inner TopCopper BottomCopper TopSilkscreen BottomSilkscreen Outline` |
| `MountingHole` | `mask_open id position diameter` |
| `Polygon` | `same_net kicad_thermals voids thermal_angle relief surface pattern id name zone layer outline priority shelved clearance gap width spokes pads vias neck remove_dead min_area kicad locked` |
| `Schematic` | `id revision sheets components wires junctions labels bindings` |
| `Footprint` | `details paste_artwork mask_artwork keepouts holes process_windows legend id name pads` |
| `FootprintDetails` | `view step_before_override captions mounting_hole drawings assembly courtyard pad_arrays physical step slots copper top_legend allow_soldermask_bridges dimensions duplicate_pad_numbers_are_jumpers exclude_from_bom jumper_pad_groups jumpers kicad_id legend_text units unplaced_terminals zone_connect` |
| `FootprintPad` | `package_um clearance paste_expansion zone_connect thermal_angle footprint_only corner_radius process mask_expansion id number position width height drill layer_mask shape custom frame mask_side source_tenting zone_rules` |
| `PadShape` | `Rectangle RoundedRectangle Obround Circle` |
| `Aperture` | `Land Closed Window` |
| `FootprintKeepout` | `polygon layers tracks vias pads pours footprints` |
| `ElectricalType` | `Bidirectional Input Output Passive PowerInput PowerOutput NoConnect OpenCollector OpenEmitter TriState Free Unspecified` |
| `PortDirection` | `Unspecified Input Output Bidirectional` |
| `RuleSettings` | `antenna_tolerance default_track_width via_diameter via_drill preferred_track_width maximum_track_width power_track_width copper_clearance drill_copper_clearance annular_ring minimum_hole maximum_hole top_mask_expansion bottom_mask_expansion top_paste_expansion bottom_paste_expansion silk_mask_clearance silk_clearance silk_text_width mask_sliver hole_clearance board_edge_clearance` |
| `Shape` | `Circle Rect RoundedRect Capsule Oriented` |
| `Copper` | `clearance object_id net_id layers shape drill` |
| `Item` | `Region Clear Flash RoundedFlash Draw` |
| `Artwork` | `slots regions` |
| `Region` | `id net bit legend points width filled pad_clearance` |

2026-12-16 · Generic pad arrays are construction metadata. ERC, DRC, ECO and CAM use the materialized pins, electrical lands, slots and non-plated holes. Array generation rejects touching or overlapping bounding boxes and inadequate drill margins before placement. Board rules still apply independently. See `generic::composed_pad_arrays_and_invalid_inputs` and `generic::array_slot_and_mounting_hole_reach_separate_drill_outputs`.

2026-12-16 · Assembly and courtyard paths are mechanical references. The wizard clips body silk to pad and hole envelopes. Board-level DRC uses axis-aligned courtyard envelopes as of 2026-12-17. `array_mechanical_artwork_isolated_in_cam` checks separation from electrical and drill outputs.

2026-12-16 · Track and via locks restrict editing. Locked copper participates in the same DRC, connectivity checks and manufacturing outputs as unlocked copper. See [W08-12](workflow-matrix.md#w08-12) and `copper_locks`.

2026-12-18 · `FootprintDetails.physical` stores a package recipe and drawing evidence. The recipe drives generation and fit review. Board checks and plots use the applied geometry. See [generic tests](../../crates/eda-engine/tests/generic.rs), especially `radial_checks_limits_drill_pitch_and_polarity`, `density_change_reaches_cam_only_after_reviewed_eco` and `physical_qfn_exports_windowed_paste_and_keeps_the_center_pad_electrical`. A successful generation does not certify mechanical fit or add a new board rule.

2026-12-20 · Import fields reconciled during the [candidate check](../verification/0.10.0-readiness.md). These affect geometry and design inputs without adding violation IDs.

- Polygon `same_net` controls same-net overlap and distinguishes legacy island filtering. Recheck connectivity and clearance after changing the policy. [V13](../verification/retro-v13-planes.md) covers object contact, competing ranks, area and pad reachability. See [tests](../../crates/eda-engine/tests/polygons.rs) `same_net_overlap_samples_on_lower_priority_pour` and `clearing_an_unreachable_middle_rank_restores_a_higher_connection`.
- Polygon `kicad_thermals` enables imported solid-pour treatment for orthogonal rectangular surface pads without an explicit relief override. Native and diagonal cases remain separate. See [polygons](../../crates/eda-engine/tests/polygons.rs) `imported_thermal_rechecks_neck_and_disconnected_neighbors`.
- Footprint `FootprintDetails.captions` records local overlay text, including hidden entries. A linked `mounting_hole` can survive reopen without becoming a placed assembly part. See [KiCad checks](../../crates/eda-engine/tests/kicad_rules.rs) `repeated_overlay_text_keeps_multiplicity_on_shared_footprints` and `mounting_pair_is_linked_after_reopen_but_never_assembled`.
- Footprint pad `package_um` is optional pin package length. See [library import](../../crates/eda-engine/tests/library_import.rs) `library_bores_follow_source_version_and_survive_reopen` and [ECO](../../crates/eda-engine/src/eco.rs) for positive values. Import alone establishes no timing margin.


2026-12-22 · T11 review of changed inputs since the previous inventory.

- `Board.drops` records settings and ownership for generated terminal copper. DRC still checks the actual fixed region once. Project validation rejects stale host references. [V10 controls](../../crates/eda-engine/tests/route_edit.rs) cover changed land geometry and retirement without adopting unrelated regions.
- `Board.stack_details` stores symmetry, mask construction, foil and gap metadata. Stack editing validates these fields. Layer assignments and the applied stack still determine electrical layers, via spans and plane checks. Mask material and thickness do not define lateral aperture expansion.
- `PcbPad.faces` changes mask and paste geometry. [Local face resolution](../../crates/eda-engine/src/solder_mask.rs) accounts for a flipped component, inherited margins, tenting and disabled paste. [Process controls](../../crates/eda-engine/tests/fabrication_rules.rs) verify that intentional closure clears the corresponding aperture finding while the other process is still checked.
- `FootprintDetails.view` holds editor display settings. `step_before_override` keeps the previous 3D body for restoration. Neither field changes the placed electrical or fabrication geometry. A clean board check gives no assurance of 3D fit.
- [Preview controls](../../crates/eda-engine/tests/preview_board.rs) compare the two Power IO copies, including designator offsets, coincident vias, drill coordinates, tenting and effective project limits. The fixtures intentionally share a project ID. The preview is a separate regression scenario outside the paired observation table.

### Explicit project validation · 2026-12-24

Validate Project always warns about each active or disabled compile mask. Masking the last sheet entries under automatic scope blocks validation if it changes the connectivity mode. These two diagnostics have no reporting override. The audit observes them separately from ordinary ERC, which still checks the full design for manufacturing.

### Migration field review · 2026-12-26

- Board and footprint bridge permissions affect mask checks within an owner. Custom pads, local frames, oriented shapes, side windows, zone overrides, clearance and tenting affect the manufactured geometry. Exercise both mask permissions and a foreign track in the same aperture.
- Land policies, pad and pin group declarations, duplicate jumpers and unplaced terminals change connectivity or the physical land set. Check missing terminal numbers before and after repair. The detached teardrop case checks the original board and a copy with the orphan removed. Neither local suppression nor a source waiver repairs a host.
- Track widths, via drill and diameter precision, process, protection, stack finish and source metadata require checks against the actual output. Artwork locks, hatch settings and drawing parameters affect editability or generated geometry. Rule classes, defaults, ordered spacing and manufacturing settings require resolved constraints. See [M9](../verification/013-m09.md) and [M12](../verification/013-m12.md) for independent comparisons and remaining bounds.
- Library identity, units, dimensions, legends, BOM exclusion and source no-connect annotations retain source intent. They do not by themselves clear ERC or DRC. The rule audit counts validation-only checks separately from the nested circuit ERC pass. Structural diagnostics are recorded without adding user-selectable rule settings.

### PCB location marks · 2026-12-26

[Numbered marks](014-m07.md) store navigation coordinates in `Board.location_marks`. They have no electrical, clearance or fabrication meaning. No additional ERC or DRC rule applies. The [board history test](../../crates/eda-engine/tests/command_revisions.rs) checks that only the marks and revision differ after save and reopen.

### Rule sets and board health · 2026-12-27

[M7](016-m07.md) · [Evidence](../verification/016-m07.md) · [Engine controls](../../crates/eda-engine/tests/rule_sets.rs). Policy sets and checker settings select passes. Rule ID, set and imported status govern membership and ownership. Track width and maximum keep their existing identifiers. A forced finding retains the set identity separately so a waiver does not cross passes. Suspended or capped required comparisons cannot certify full coverage. Shelved pour readiness is an output check independent of the DRC predicate inventory.
