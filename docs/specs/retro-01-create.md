# R01 · Create a local PCB project

0.1.0 retrospective · 2026-12-20 · architect · 59bb19c · PRJ-001, W01 · [review](../verification/retro-01-create.md)

## Outcome and reference inventory

Starting from no project or an open project, create a named local PCB design, open its starter schematic, and reopen it without losing prior work. Existing startup.rs shares a dialog but has only Create and window close, accepts nonportable paths and can leave an occupied partial destination after a save error.

Public references checked 2026-12-20.

| ID | Source | Requirement and limits |
| --- | --- | --- |
| C1 | [Create Project](https://www.altium.com/documentation/altium-designer/creating-projects-documents) | File → New → Project. Local PCB only. Workspace root context command has no account equivalent. |
| C2 | [Tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) | Name, storage browser, same-name folder, Create and Projects feedback. Tutorial uses Workspace. Local path preview, validation and recovery below are Copperfold decisions. |
| C3 | [Projects](https://www.altium.com/documentation/altium-designer/managing-project-documents) and [session](session.md) | Show project and documents. Our starter supplies Sheet1 and PCB1 instead of requiring manual addition. |

## Requirements and paired acceptance

- R01.1 Both File menus and startup New Project open the same Local Projects PCB form. Name, parent, Browse with explanatory hover, destination preview, optional local Git off initially. Default parent per session spec. Explicit Cancel, title close and Escape dismiss without creating anything. Cancelling Browse leaves fields intact. Reopen without stale errors. Prevent editor shortcuts from firing through the dialog. No inferred Altium hotkey.
- R01.2 Preview the exact parent/name/name.edaproj as fields change. Require a nonempty parent and a single trimmed portable name. Reject dot entries, separators, controls, Windows forbidden punctuation, reserved device names even with extensions, trailing dot and overlong manifest leaf (255 bytes UTF-8 including suffix). Preserve Unicode and inner spaces. Reject existing destinations including dangling links. Explain invalid input beside controls and disable Create. Recheck on submit. Do not change existing import names or published projects.
- R01.3 Create only a fresh directory. Keep all existing files intact including a destination appearing after preview. Recover from parent or initial save failure with visible actionable feedback, correction and retry. No partial project after ordinary failed first save. Never recursively erase preexisting or foreign data. A Git setup failure after successful save must identify the saved path and recovery. Retain preference sheet format and normal Git initialization.
- R01.4 Success activates once in the same window, new project in Projects, clean empty schematic, board and output job, matching names and stable identities after reopen. Preserve open project and unsaved work on cancel, failure and successful switch. Creation is a filesystem action outside design undo. No new MCP, CLI, import, electrical or PCB semantics.

Exercise on disposable directories and Power IO. Test invalid → valid, occupied sentinel, unavailable parent, rollback, Git, save/reopen and both menu contexts. Record GUI actions separately from file and engine assertions. No hosted creation, external VCS service, template catalog or constraint mode selection in this local starter. Track these PRJ-001 differences. Subsequent document management belongs to R02.

## R01 review amendment · 2026-12-20

- R01.4 superseding switch wording. Follow the existing single-window [close review](session.md), not unconditional saving implied by early ui.md. [Opening](https://www.altium.com/documentation/altium-designer/opening-projects-documents) and [saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents) reviewed today. Before writing a new project, resolve current dirty documents through revision-checked review, defaulting to saving all. Explicit discard remains intentional. Review cancel or failed current save keeps the old project active with no new files. Never let the covered creation form mutate a pending request. Later creation or host/attach failure retains the old editor and reports recovery including the new manifest path when saved. Test dirty Power IO cancel, failed save, retry and reopen both projects.
- R01.1–3 exercise the tutorial in order. File → New → Project, Local PCB in place of Workspace, name Multivibrator, inspect Parent and Browse hovers, select local parent, inspect destination, Create, inspect Projects and starter sheet. No Workspace synchronization icons. Introduce a foreign sentinel during failed first save and verify preservation. Do not promise crash atomicity.
- C1–2 Workspace naming guidance does not dictate portable local names. Allow Rev.A, 50% and Unicode locally. PRJ-001 follow-up **Project setup and templates** owns Description, parameters, configurable default locations, manual empty template and constraint selection. **Connected project creation** owns Workspace and external service setup and synchronization. No claims of support in this starter or dedicated creation shortcut.

## Documentation-first scope correction · 2026-12-20

Reopened before acceptance. The narrow R01.1–4 contract above governs **R01a**, safe creation of the existing populated starter. It alone cannot close project creation. Replace the broad Project setup and templates deferral with these required independently reviewed milestones. No capability below can be checked off by the existence of a navigation label. Require actual project content, reopen, follow-on edit, cancellation and failure tests.

| Source-derived capability | Current gap and required result |
| --- | --- |
| C4 [Local dialog screenshot](https://files.doc.altium.com/sites/default/files/wiki_attachments/322143/Dlg_CreateProject_LocalPCBTemplate_AD23_7.webp) · Local Projects, PCB type, name, Folder, browse, Parameters, Create, Cancel, X | R01a covers the existing starter, fields and safe publication. R01b must organize local creation by location and type and implement a collapsible editable parameter table and persistence. No Description or Constraint Management in this local screenshot. Do not import Workspace-only fields by analogy. |
| C5 [System → Default Locations](https://www.altium.com/documentation/altium-designer/preferences/system#default_locations) · Document Path | R01b must let users browse, apply and reset the default, respecting it from editor and startup after restart. Project folder as Document Path default is an inference. R02 must also use it for Open Project. |
| C6 [Filter tutorial](https://www.altium.com/documentation/altium-designer/circuit-simulation) · local PCB → <Empty> → Filter → Create → project context Add New to Project → Schematic → Save As | R01c must support true empty project, first schematic and PCB document addition and initial save, keeping the populated starter available. Model currently requires these documents. Do not hide placeholders while exporting a fictitious board. Verify independently at empty, sheet-only and complete stages including reopen, agent queries and rejecting unavailable operations. |
| C7 [Creating a Local Project Template and Automated Document Naming](https://www.altium.com/documentation/altium-designer/creating-project-template) | R01d must discover native local templates under configurable Data Management → Templates, show source grouping and let users instantiate a separate project with template contents, options and [ProjectName] document substitution including suffixes. Exercise independence, name collisions, auxiliary files, identity, broken sources, folder changes, reopening and reuse. |
| C8 Same image shows alternate types and server-backed sources | Multiboard, harness, remote templates and enterprise creation are separate product workflows outside single local PCB design. Record in parity inventory. No claim of availability. |

These are discovery requirements. Each child needs its own full contract and adversarial reviews before implementing. Repeat the integrated tutorial including every branch before accepting R01.

**C9 · Required R01e.** [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) checked 2026-12-20 explicitly ties the PCB project's rules interface to Constraint Management at creation, with the advanced setting controlling the default. This supersedes any inference from its absence in the older local screenshot C4. Copperfold currently mixes rules and manager surfaces. Specify and implement the saved choice, defaults, and effective Design menu and editing consequences together for supported rules with R08. Preserve older project behavior. An inert checkbox is unacceptable. Keep R01 open for this branch. R01b also includes design-side parameter readback and editing. R01d must seed editable parameters from templates and retain chosen overrides.

R01d also requires template source visibility settings. R01b and R01d must test edits, removal and overrides of template parameters without changing the source.
