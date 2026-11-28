# Goldfish Review Report — Stage 9: Implementation Readiness

**Target:** `docs/designs/altium-eda-application.md`, Detailed Implementation, lines 187–294  
**Goldfish context:** `concepts_brief.md` only; no external URL pages reviewed.  
**Assessment:** Not implementation ready under the Implementation Readiness Standard's zero-decision rule. The plan names the intended artifacts and outcomes, but leaves core contracts and acceptance values for future specification work.

## Reviewer Status

| Reviewer lens | Status | Required material read |
| --- | --- | --- |
| `egm-implementation-readiness` | completed | Persona, implementation-readiness standard, target range, concepts brief |
| `egm-codebase-details` | completed | Persona, implementation-readiness standard, target range, concepts brief |
| `egm-style` | completed | Persona, target range, concepts brief; no standard assigned |

## Prioritized Findings

### 1. Reference-board fixture requires design choices — Blocker

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `docs/designs/altium-eda-application.md:193`, `:221`, `:276–282`
* **Evidence:** The plan describes a circuit and says a future fixture specification will fix package, pin, net, outline, width, and clearance values. It does not give those values or the expected passing board state.
* **Rationale and recommendation:** Different implementers can produce different boards and test fixtures while following the plan. Supply the exact bill of materials, symbol and footprint IDs, pin-to-pad and net maps, outline coordinates, layer stack, widths, clearances, and seeded fault edits with expected results in a completed normative contract before implementation.

### 2. Native-file schema and compatibility rules are unspecified — Blocker

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`; preservation wording also flagged by `egm-style`
* **Affected scope:** `:194`, `:213`, `:237–242`
* **Evidence:** “UTF-8 INI-style” and “CFB” identify containers, while stream paths, record framing and field encodings, manifest keys, IDs, version gates, and migration behavior are left to a future spec. “Unknown fields ... retained ... when possible” permits an undefined data-loss case.
* **Rationale and recommendation:** File writers and readers cannot interoperate or be tested deterministically from this plan. Define the version-one text and byte schemas, exact read/write and rejection behavior, preservation conditions, and released migration fixtures. Require a named failure when an unknown field cannot be preserved.

### 3. Command, query, undo, and ECO contracts are incomplete — Blocker

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `:195`, `:214–215`, `:245–251`
* **Evidence:** The plan requires revision-checked commands and a reviewed ECO but does not enumerate command/query variants, typed payloads, result and error fields, revision identity, undo boundaries, or ECO comparison and selected-apply rules.
* **Rationale and recommendation:** These are core state-transition choices, including how changed bindings affect placement and routing. Define the first-slice API and transaction rules, plus exact stale-command, stale-ECO, partial-selection, and preservation cases.

### 4. Rule predicates and fabrication profiles cannot yield deterministic results — Blocker

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `:198`, `:219–220`, `:249–250`, `:289`
* **Evidence:** ERC/DRC names and output categories are listed, but rule thresholds, geometry calculations and exclusions, severities, Gerber and drill units and precision, output names, and manifest schema are unspecified.
* **Rationale and recommendation:** Checkers and exporters can disagree while satisfying the prose. Define each predicate and finding shape, the complete fabrication profile, and machine-checkable expected findings and output assertions for the fixed fixture.

### 5. Session ownership and MCP attachment protocol remain open — Major

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `:196`, `:216–217`, `:252–260`
* **Evidence:** “Local same-user IPC” does not select transports, endpoint naming, authentication, lock contents, startup-race handling, stale-owner recovery, or close behavior. The concrete MCP tool/resource mapping is deferred.
* **Rationale and recommendation:** Specify the Windows, macOS, and Linux protocol and failure transitions, visible/background launch semantics, and first-slice MCP names and schemas.

### 6. UI interactions and panel implementation retain design choices — Major

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `:197`, `:218`, `:261–268`
* **Evidence:** `egui_dock` “may” be used; the panel layout, command focus, shortcuts, selection, drag, and route gestures are referred to a future UI spec or dated reference without an event/state contract.
* **Rationale and recommendation:** Choose the panel approach and specify the first-slice focus, hit-test, input, preview, commit, and cancellation states, including the exact shortcut and gesture behavior required for the reference journey.

### 7. Save and recovery state machine is incomplete — Major

* **Reviewer lens:** `egm-codebase-details`
* **Affected scope:** `:199`, `:213`, `:241`, `:270`, `:288`
* **Evidence:** The plan gives a temporary-file/archive/replace outline but not archive naming or retention, the complete interruption boundaries, or how a user restores a coherent set after a partial Save All.
* **Rationale and recommendation:** Define each save transition, durable flush and rename outcome, history selection rule, and cross-document mismatch behavior; pair each interruption point with the exact expected recoverable version.

### 8. Phases and tests lack intermediate pass conditions — Major

* **Reviewer lenses:** `egm-implementation-readiness`, `egm-codebase-details`
* **Affected scope:** `:191–200`, `:269–275`, `:284–290`
* **Evidence:** Seven numbered steps lead to final acceptance gates, but no step states the buildable deliverable and test gate it leaves behind. Several test rows say what to “prove” without concrete setup, action, and assertions.
* **Rationale and recommendation:** Partition the work into stable, buildable phases and specify happy-path and edge-case inputs and expected states or files for each test, including stale revisions and save faults.

### 9. Dependency selection and adapter boundaries remain open — Major

* **Reviewer lens:** `egm-implementation-readiness`
* **Affected scope:** `:206`, `:226`, `:237`, `:243`, `:252`, `:257`
* **Evidence:** The inventory calls for CFB, geometry, export, IPC, MCP, and desktop dependencies, but does not pin the first-slice crates and versions or define the project-owned adapters. The panel dependency is optional in line 197.
* **Rationale and recommendation:** Record the selected dependency set and its versions, or fully specify a project-owned implementation and interface where no dependency is chosen.

### 10. Performance gate conflicts with its acceptance wording — Major

* **Reviewer lenses:** `egm-codebase-details`, `egm-style`
* **Affected scope:** `:199`, `:290`
* **Evidence:** Five seconds is called the “first performance gate” and then “aspirational”; the acceptance gate only requires reporting whether it was met.
* **Rationale and recommendation:** State whether a miss blocks completion. If it does, specify remediation and retest criteria; if it does not, call it a measured target and give the decision rule for proceeding.

### 11. Cross-platform visible smoke checks have no pass criteria — Major

* **Reviewer lens:** `egm-style`
* **Affected scope:** `:197`, `:290`
* **Evidence:** The plan asks smoke checks to “record” panel movement, focus, drag/route preview, dialogs, and high-DPI behavior but does not say what must pass on each OS. The concepts brief calls for actual window and canvas behavior on all three before the first slice is complete.
* **Rationale and recommendation:** Define observable pass/fail outcomes for each behavior on Windows, macOS, and Linux, and the disposition of a failure.

### 12. Three-pin fixture wording is ambiguous — Nit

* **Reviewer lens:** `egm-style`
* **Affected scope:** `:193`
* **Evidence:** “Transistor-sized three-pin test symbols” could refer to graphic size, package size, or only pin count.
* **Rationale and recommendation:** Name the intended three-pin mapping cases and dimensions, or use “three-pin test symbols” if only pin mapping matters.

### 13. Test descriptions overstate their evidence — Nit

* **Reviewer lens:** `egm-style`
* **Affected scope:** `:269–275`
* **Evidence:** Repeated “Prove” suggests that finite fixture tests establish general behavior beyond their cases.
* **Rationale and recommendation:** Use “verify” or “exercise” and state the exact asserted cases.

## Triage Note

The file inventory is explicitly presented as proposed first-slice paths in line 189. Their current absence is not a finding. The `codebase-details` reviewer also questioned the “create or update” heading; line 189 says the listed paths are to be created, so that wording alone is not treated as a separate defect.
