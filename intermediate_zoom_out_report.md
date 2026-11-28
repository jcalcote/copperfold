# Goldfish Review Report — Stage 8: Intermediate Zoom Out

**Target:** `docs/designs/altium-eda-application.md`, full file, lines 1–294  
**Goldfish context:** `concepts_brief.md`  
**Earlier reports audited:** `zoom_out_report.md`, `comprehension_report.md`, `critic_report.md`  
**Mode:** REVIEW. No external URL pages were opened.

## Verdict

The objective is understandable and the end-to-end reference board remains the right organizing unit: one authoritative engine, one schematic-to-PCB path, and the same checked outputs across desktop, CLI, and MCP ([design lines 7–26](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:7), [81–100](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:81)). The concept brief supports that direction ([brief lines 8–22](/home/jcalcote/dev/git/eda2/concepts_brief.md:8)).

The Stage 6 and 7 reviews did **not** expose a new independent high-level contradiction in the design. They sharpened three existing choices that still need resolution: Altium-shaped native serialization, incomplete cross-document save recovery, and a large synthetic-board performance gate. The recommendations in those reports also risk expanding the first slice if copied into the plan without regard to the local-only MCP boundary and small reference board. Findings below distinguish a fresh Stage 8 observation from confirmations of prior reports.

## Findings

### 1. Native persistence still inherits an unneeded external format — Major; confirmed

* **Affected scope:** [Design lines 104–108](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:104), [136–137](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:136), [193–194](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:193), [213, 225, 237–240](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:213); [brief lines 12, 51](/home/jcalcote/dev/git/eda2/concepts_brief.md:12).
* **Simplicity rationale:** CFB streams, Altium-like record groupings, unknown-field round trips, a text export, and fixed first-slice format files are required even though Altium exchange is deferred. Those choices pull format investigation into the critical board journey. Stage 7's proposal to specify yet more supported Altium record families and fallback encodings would deepen the commitment before its benefit is shown.
* **Action:** Decide the native format against the first-slice needs—round trips, released migrations, inspection, and recovery—using a simpler project-owned encoding as a real alternative. If CFB wins, record a concrete first-slice benefit. Keep Altium import/export evidence and record compatibility in their later slice. This confirms Stage 5 finding 1 and Stage 7 finding 5; it is not an additional defect count.

### 2. Recovery detects an inconsistent set but cannot necessarily restore one — Major; confirmed false compromise

* **Affected scope:** [Design lines 21–23](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:21), [81–83](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:81), [110–112](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:110), [177–179](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:177), [199](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:199).
* **Simplicity rationale:** Sequential document replacement is presented as the price of local files and Altium-like behavior, although the product requirement is a coherent, recoverable native project. Per-document history may omit a compatible set. Stage 6 and 7 also show that mere schematic/PCB revision differences cannot classify a crash versus an ordinary pending ECO. Adding more comparison and lineage machinery while retaining an inherently uncertain current set could be more complex than publishing only complete save generations.
* **Action:** Set the actual recovery guarantee first. Compare (a) sequential document saves with explicit saved-set lineage and a stated manual-recovery limit against (b) immutable document generations plus one manifest pointer for a coherent Save All. Preserve individual document saves if required; the mechanism for Save All need not mimic Altium's interruption behavior. This confirms Stage 5 finding 2, Stage 6 finding 1, and Stage 7 finding 4. No second false compromise was found.

### 3. The scale gate can drive premature architecture — Major; confirmed

* **Affected scope:** [Design lines 43–47](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:43), [112](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:112), [193](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:193), [199](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:199), [223, 290](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:223).
* **Simplicity rationale:** The required first journey is a small power and I/O board, yet an aspirational five-second durable save of 500,000 synthetic primitives is a first-slice gate. Stage 7 broadens the proposed remedy to load, memory, hit testing, ECO, checks, broadcast latency, indexing, incremental processing, and backpressure. The design has no representative large-board user journey or measured bottleneck that would justify all of those mechanisms now.
* **Action:** Measure the actual reference board and set only the interaction and save limits needed to make that journey usable. Keep larger generated-board measurements exploratory until a representative workload establishes a product threshold. Add indexing or incremental processing only for a measured failure. This confirms Stage 5 finding 3 and the useful measurement part of Stage 7 finding 7; it rejects speculative implementation work implied by that recommendation.

### 4. The critic's security remedy would exceed the local attachment boundary — Nit; new cross-review scope risk

* **Affected scope:** [Design lines 65, 69, 89–91](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:65), [196](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:196), [255, 260](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:255); Stage 7 finding 2.
* **Simplicity rationale:** The plan says MCP uses local stdio and same-user IPC to the one owning process; it does not propose a network listener or multi-user server. Stage 7 is right that an endpoint and authorization boundary must be specified, but a general remote-exposure policy and project-scoped permission system would solve a future service problem, not the stated first-slice client path.
* **Action:** Specify how the local owner endpoint is discovered, prove that only the intended same-user process can connect, and ensure rejected requests leave state untouched. State that the first slice exposes no remote endpoint. Add roles or per-project permissions only when a concrete multi-user or remote workflow is proposed. This finding concerns the *proposed remediation*, not a newly discovered requirement to build an authorization service.

### 5. The file inventory hardens implementation details before the contracts are settled — Nit; new

* **Affected scope:** [Design lines 187–199](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:187), [201–282](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:201).
* **Simplicity rationale:** The implementation plan enumerates exact crates, module filenames, five ADR numbers, fixtures, and test files before the native format, recovery guarantee, session policy, and reference-board specification have been decided. Several entries already bake in contested choices (`cfb.rs`, CFB fixtures, the save benchmark). The high-level contracts and build sequence are useful; exact filenames do not help decide whether the architecture solves the root problem.
* **Action:** Treat the inventory as provisional, especially the format and recovery rows. Keep required deliverables and module boundaries, and let the approved contracts determine exact files. This is an altitude issue, not a request to remove a detailed implementation plan.

## Cross-review disposition

* **Stage 6 validation and undo ambiguities; Stage 7 contention:** These are genuine first-slice behavior gaps ([design lines 37, 49–53, 83, 89–91](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:37)). Define which findings block commits, whether undo is session-wide, how commands serialize, and how long operations bind to a revision. They refine the shared-engine contract; they do not call for a second mutation path or a new service.
* **Stage 6 and 7 reference-board gaps:** The reference fixture must include the test points promised in CUJ 1 or remove them from that journey ([design lines 45–47, 193, 221](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:45)). Fixing the fixture is essential to the existing end-to-end goal, not scope expansion.
* **Stage 5 hierarchy concern:** The synthetic high-pin and parent-context obligations remain premature for a board that excludes hierarchy ([design lines 75–77, 193, 231](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:75)). Keep stable IDs extensible; require later workflow fixtures when those workflows enter scope. No new contradiction follows from this earlier nit.
* **Stage 7 risks section and style findings:** A concise risk treatment for the actual local session, save recovery, native files, and first-board usability would improve the feature specification. The repeated wording and unsupported “Rejected by author” attribution are editorial matters; they do not change the architectural verdict.

## Reuse and evidence boundary

A repository search found no Rust source, `Cargo.toml`, or existing module to reuse; the workspace currently holds design and review artifacts. The report therefore does not claim a code reuse opportunity. The design names upstream egui/eframe and the official Rust MCP SDK as candidate infrastructure ([design lines 122, 196](/home/jcalcote/dev/git/eda2/docs/designs/altium-eda-application.md:122)); external pages were excluded from this Stage 8 review, so their present capabilities were not independently verified.
