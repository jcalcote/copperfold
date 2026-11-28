# Goldfish Review Report — Stage 5: Initial Zoom Out

**Target:** `docs/designs/altium-eda-application.md` (lines 1–294)  
**Goldfish context:** `concepts_brief.md` (lines 1–51)  
**Scope:** Full design document. External URL pages were not part of the reading list.

## Reviewer Status

| Reviewer | Status | Result |
| --- | --- | --- |
| `egm-zoom-out` | completed | Two major findings and one nit; searched the repository for reuse candidates and found no source implementation to reuse. |
| `egm-inventive-catalyst` | completed | One major advisory false-compromise finding. |

## Prioritized Findings

### 1. Native format inherits Altium record complexity — Severity: Major

* **Reviewer lens:** `egm-zoom-out`
* **Affected scope:** [Design lines 104–108](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:104), [136–137](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:136), [193–194](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:193); [concept brief lines 12, 51](/home/jcalcote/dev/git/eda2/concepts_brief.md:12).
* **Evidence and discrepancy:** The first-slice native format is required to use CFB, Altium-like stream organization, schematic property maps, PCB record patterns, and retention of unknown fields where possible. The concept brief says native byte matching is unnecessary and specifically set aside making editor development depend on Altium serialization. The first reference board does not need Altium file exchange ([design lines 28–34](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:28)).
* **Rationale and recommendation:** These record-level constraints add implementation and fixture work to the critical schematic-to-fabrication journey without showing how they improve that journey. Specify a project-owned, versioned serialization around the required first-slice objects and recovery behavior. Treat CFB and Altium-like records as a separate, evidence-backed choice only if a measured native-format need warrants them; address Altium file exchange in its later slice.

### 2. Save All accepts a recoverability gap as inherent — Severity: Major (advisory)

* **Reviewer lens:** `egm-inventive-catalyst`
* **Affected scope:** [Design lines 110–112](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:110), [177–179](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:177), [199](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:199).
* **Evidence and false compromise:** The design explicitly chooses sequential per-document Save All and accepts a possibly mismatched schematic and PCB after interruption, with manual restoration only if compatible history remains. Its stated goal is to reopen a coherent authoritative project and support recovery ([lines 21–23, 45–47](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:21)). Separate local document files do not by themselves require publishing an incomplete Save All set as the current project.
* **Proposed resolution:** Consider immutable document generations plus a small manifest pointer to the last complete saved set. Write and durably commit new document generations first; publish the set by replacing the pointer after all succeed. Keep individual document saves and local history. An interruption before that final replacement could reopen the previous coherent set while retaining newer generations for inspection. This is a **Beforehand Cushioning / intermediary** pattern, not a claim that every possible disk failure is solved.
* **Secondary liabilities:** More disk space and writes, generation cleanup, extra recovery states and tests, and another durable commit step. Measure its effect against the proposed five-second save target before choosing it. If exact Altium-like interrupted-save behavior is itself a product requirement, state that explicitly and accept the documented recovery gap as a deliberate user-facing tradeoff.

### 3. Large-board save target precedes workload evidence — Severity: Major

* **Reviewer lens:** `egm-zoom-out`
* **Affected scope:** [Design lines 112](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:112), [199](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:199), [290](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:290).
* **Evidence and discrepancy:** The first slice includes generated 50,000- and 500,000-object boards and a five-second durable-save gate on a specified workstation. The first acceptance journey is a small two-layer power and I/O board ([lines 43–47, 193](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:43)); neither it nor the concept brief establishes a 500,000-object user workload or latency requirement.
* **Rationale and recommendation:** A scale gate this early may steer serialization and recovery choices before the complete first board workflow is proven. Record baseline size and save time for the reference board, then add a larger-board target when a representative project and user need are defined. Keep the generated-board measurement as exploratory if it is useful for spotting a severe scaling problem.

### 4. Future hierarchy coverage enters the first slice — Severity: Nit

* **Reviewer lens:** `egm-zoom-out`
* **Affected scope:** [Design lines 75–77](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:75), [193](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:193), [231](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:231).
* **Evidence and discrepancy:** The plan reserves repeated-channel parent identity and requires synthetic high-pin-count and extra mapping fixtures, though it says the reference board does not cover hierarchy or large pin maps.
* **Rationale and recommendation:** Stable IDs should allow later parent context, but implementation and test obligations for undefined journeys expand first-slice scope. Keep the identity contract extensible; require hierarchy-specific and high-pin fixtures when those workflows receive acceptance criteria. Retain a small mapping test only if it verifies a concrete first-slice invariant.

## Review Boundary

The workspace currently contains the design and concept documents but no source implementation, so the zoom-out reviewer found no existing module or utility to reuse. The findings assess the stated plan and local concept brief; linked external documentation was not reviewed in this stage.
