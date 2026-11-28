# Goldfish Review Report — Stage 7 Critic Review

**Target:** `docs/designs/altium-eda-application.md`, FeatureRange lines 1–186  
**Mode:** REVIEW, uninterrupted single pass  
**Goldfish context:** `concepts_brief.md` only; no external URL pages opened  
**Standard:** `feature-spec-standard.md` for the design and structural lenses; no standard assigned to the style lens

## Reviewer Status

| Reviewer | Status | Raw findings |
| --- | --- | ---: |
| `egm-design` | Completed | 6 Major |
| `egm-structural` | Completed | 1 Blocker, 1 Major |
| `egm-style` | Completed | 3 Major, 3 Nit |

All three reviewers returned completed, read-only reviews. The prioritized list below combines overlapping findings about native-format commitments and performance targets. It contains **1 Blocker, 8 Major, and 3 Nit** findings.

## Prioritized Findings

### 1. Risks and mitigations are incomplete — Severity: Blocker

* **Reviewer lens:** `egm-structural`
* **Affected scope:** `docs/designs/altium-eda-application.md:61–186`, especially lines 69, 110–112
* **Discrepancy:** The feature specification has no explicit Risks & Mitigations treatment. Recovery and save performance appear in the architecture narrative, but the specification does not identify security implications, scalability limits, and mitigations together. The feature-spec standard explicitly requires failure modes, security implications, scalability limits, and responses.
* **Rationale and recommendation:** Add a Risks & Mitigations section within the feature range. For each material risk, name the failure mode, affected workflow, detection method, mitigation, and remaining limit. Include client access, concurrent editing, cross-document recovery, native-format corruption, and interactive scale.

### 2. Attached clients have no defined access boundary — Severity: Major

* **Reviewer lens:** `egm-design`
* **Affected scope:** `docs/designs/altium-eda-application.md:65–69, 89–91`
* **Discrepancy:** CLI and MCP clients can attach to the owning process and issue mutations, saves, and exports, but the design does not define how that process is discovered or reached, how clients are authenticated, or which projects and operations each client may access.
* **Rationale and recommendation:** Specify the transport and local or remote exposure policy, client identity and authorization checks, project-scoped permissions, and protections for mutation and export operations. State how an unauthorized request fails without changing project state.

### 3. First-slice human and agent contention remains unresolved — Severity: Major

* **Reviewer lens:** `egm-design`
* **Affected scope:** `docs/designs/altium-eda-application.md:37, 49–53, 67, 83, 89–91`
* **Discrepancy:** The first slice requires visible shared editing, an undoable ECO, and long operations, while the human/agent interaction policy is deferred. Expected-revision checks reject stale writes but do not define transaction order, whether undo is global or actor-specific, cancellation, close behavior, or what happens if state changes during an ECO or export.
* **Rationale and recommendation:** Define the first-slice command serialization, undo ownership, long-operation revision pinning, cancellation and completion semantics, and user-visible conflict handling. Later interaction refinements can remain open after these state guarantees are fixed.

### 4. Save recovery cannot reliably classify or restore document sets — Severity: Major

* **Reviewer lens:** `egm-design`
* **Affected scope:** `docs/designs/altium-eda-application.md:104, 110–112`
* **Discrepancy:** A schematic–PCB comparison after load cannot distinguish an interrupted Save All from an intentionally saved schematic awaiting an ECO. The proposed check also omits library, rule, and output-job relationships. Per-document history may contain no coherent restoration set.
* **Rationale and recommendation:** Persist document or save lineage, including source revision references. Define which cross-document invariants the loader checks, how it reports a pending ECO versus an inconsistent save set, and how a user identifies and restores a coherent set when one exists.

### 5. Altium-like CFB is selected without a format trade-off — Severity: Major

* **Reviewer lenses:** `egm-design`; `egm-style` for the undefined record-pattern claim
* **Affected scope:** `docs/designs/altium-eda-application.md:106, 147–183`
* **Discrepancy:** The native format commits to CFB streams and Altium-like records although Altium file exchange is deferred. The alternatives section does not compare that choice with simpler project-owned serialization. At line 106, “where Altium's layout is understood” does not identify the supported record families or the encoding used when the layout is unknown.
* **Rationale and recommendation:** Compare CFB with at least one conventional, versioned native container on implementation cost, save/load performance, corruption and recovery behavior, migrations, inspection, and possible later exchange. State the first-slice benefit that justifies CFB. Specify supported record families and a fallback encoding rule for project-owned and undocumented records. **Style action:** CALIBRATE the line 106 commitment to the records actually specified.

### 6. The reference-board acceptance journey is not reproducible — Severity: Major

* **Reviewer lens:** `egm-design`
* **Affected scope:** `docs/designs/altium-eda-application.md:21, 43–47, 116, 145`
* **Discrepancy:** The goal calls the board “specified,” but the document supplies only a broad circuit description. Exact parts, pin-to-pad mappings, board constraints, required ERC/DRC rules, and fabrication outputs are left for later.
* **Rationale and recommendation:** Add or link a versioned reference fixture with the circuit, libraries and mappings, board outline and stack, required operations, expected negative checks, and exact output files and settings. Define pass criteria so the complete journey can be repeated on each platform.

### 7. Performance limits cover saving but not the editing workflow — Severity: Major

* **Reviewer lenses:** `egm-design`; `egm-style` for the unmeasurable save-time phrase
* **Affected scope:** `docs/designs/altium-eda-application.md:89–91, 112, 122`
* **Discrepancy:** The only scale target is a 500,000-object save “within a few seconds,” with the exact threshold postponed. Load time, memory, canvas response, hit testing, ECO diffing, ERC/DRC, and revision broadcasts have no stated limits despite being necessary for the desktop and client journeys.
* **Rationale and recommendation:** Define supported first-slice project sizes and measurable latency, memory, and responsiveness targets on named platforms and hardware. Give the save test a numeric threshold and an explicit durability boundary, or mark that threshold as open. Identify indexing, incremental processing, or backpressure where needed. **Style action:** CALIBRATE the line 112 performance claim.

### 8. Alternative decisions use unsupported author attribution — Severity: Major

* **Reviewer lens:** `egm-structural`
* **Affected scope:** `docs/designs/altium-eda-application.md:149–183`, especially lines 151, 155, 159, 163, 167, 171, 179, 183
* **Discrepancy:** Alternatives repeatedly say “Rejected by author” or “Deferred by author” without a linked issue, discussion, or PR. The feature-spec standard disallows attributing a rejection to a maintainer without such a link.
* **Rationale and recommendation:** State each technical or scope trade-off as the document's decision without author attribution, or link the decision record that supports the attribution. Preserve the concrete reasoning already present.

### 9. The Open Questions section repeats its own unresolved policy — Severity: Major

* **Reviewer lens:** `egm-style`
* **Affected scope:** `docs/designs/altium-eda-application.md:37–39`
* **Discrepancy:** Line 39 repeats the live-session question from line 37. Its Altium system-requirements citation does not support or clarify this application's MCP session policy.
* **Rationale and recommendation:** Keep the concrete open items in line 37 and remove the repeated line 39 and unrelated citation. **Style action:** DROP.

### 10. A generic future-proofing caveat adds no design decision — Severity: Nit

* **Reviewer lens:** `egm-style`
* **Affected scope:** `docs/designs/altium-eda-application.md:77`
* **Discrepancy:** “Those tests can establish core invariants; they cannot prove every future Altium workflow fits the first model” repeats the preceding sentence's limited test scope without changing a current implementation decision.
* **Rationale and recommendation:** Retain the concrete synthetic-test requirement and remove the final sentence. **Style action:** DROP.

### 11. The observation qualification appears in three places — Severity: Nit

* **Reviewer lens:** `egm-style`
* **Affected scope:** `docs/designs/altium-eda-application.md:26, 126, 130`
* **Discrepancy:** The requirement to treat documentation-based behavior as provisional until authorized observation is repeated in Goals, Altium-oriented experience, and Repository contracts.
* **Rationale and recommendation:** Keep the full rule at line 126, where workflow evaluation is defined, and use a brief cross-reference elsewhere only if needed. **Style action:** RELOCATE.

### 12. Native-format versus file-exchange caveats are repeated — Severity: Nit

* **Reviewer lens:** `egm-style`
* **Affected scope:** `docs/designs/altium-eda-application.md:11, 108, 112`
* **Discrepancy:** Line 11 establishes that native persistence and byte-for-byte Altium compatibility are separate. Lines 108 and 112 repeat that boundary without adding a new first-slice decision.
* **Rationale and recommendation:** Retain the overview boundary and the actionable later file-exchange work in line 108; remove the repeated compatibility caveats in lines 108 and 112. **Style action:** DROP.

## Other Review Results

The structural reviewer found the heading hierarchy and Markdown list, table, code-fence, and link syntax conformant within lines 1–186. No reviewer examined or edited the detailed implementation range. This report records findings; the target document was not changed.
