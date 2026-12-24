# Desktop reference index

For architects, second-pass design review and implementation review. This annotated index contains expectations. Withhold it during independent discovery. [Source boundary](../specs/reference-provenance.md). Recheck the linked page and applicable version before reuse. Keep reference images and private paths outside the repository.

## Project setup and schematic editing

Checked 2026-12-22. [TechEdKirsch desktop tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI), published 2026-04-15. Chapter times identify starting states, not exact clicks. Reference captures were supplied by the author. Installed build unknown. Use [Power IO](../../fixtures/power_io_hierarchical/README.md) on a disposable copy for equivalent states.

| ID | Public evidence and state | What to compare and what remains uncertain |
| --- | --- | --- |
| REF-01 | [2:13](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=133s), [2:39](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=159s), [3:13](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=193s) | Desktop Projects before creation, empty and populated. Check group, file hierarchy, icons, dirty and open columns. The first frame still shows Extensions. |
| REF-02 | [Local PCB dialog](https://files.doc.altium.com/sites/default/files/wiki_attachments/322143/Dlg_CreateProject_LocalPCBTemplate_AD23_7.webp), [Workspace tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) | Compare Locations, Project Type and fields. Distinguish local storage and hosted project options. Ignore explanatory outlines. |
| REF-03 | [Projects and status](https://www.altium.com/documentation/altium-designer/managing-project-documents), [creation commands](https://www.altium.com/documentation/altium-designer/creating-projects-documents) | Compare nested sheet rows, open and VCS indicators, icons across tree, tabs and File → New. Additional enlarged user references show a Workspace tree and menu. Exact version and original links unknown. |
| REF-04 | [4:32](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=272s) | Manufacturer Part Search, filter chips and result columns. Distinguish provider-specific capabilities. |
| REF-05 | [10:38](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=638s), [18:19](https://www.youtube.com/watch?v=mbP7m_QsJWI&t=1099s), [sheet setup](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) | Compare editing grid, active toolbar, Properties and page options. Apparent pitch cannot establish snap distance. |
| REF-06 | [Preferences](https://www.altium.com/documentation/altium-designer/preferences), [System](https://www.altium.com/documentation/altium-designer/preferences/system) | Global category tree, selection, edited markers and reset scopes. Compare separately with document Properties. |
| REF-07 | [Panels](https://www.altium.com/documentation/altium-designer/working-with-panels), [document regions](https://www.altium.com/documentation/altium-designer/opening-projects-documents) | Group and tool drag, dock, split, cancel and recover. Static frames do not establish motion. [Santos and Aguiar](https://plopcon.org/proceedings/plop/2006/Connection_to_the_Earth/a25-santos.pdf) and [Visual Studio](https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio) describe independent design alternatives only. |

For additional workflows append stable IDs, access dates, URLs and timestamps, applicable product surface, observed state and limits. Link matching Copperfold exercises from each milestone review. Avoid copying the same reference table into every specification.

V5 · 2026-12-22 · [tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI) local capture times 16:05:29 active SchLib with Save All tooltip, 16:05:49 dirty schematic with Manufacturer Part Search, 16:31:20 File → New cascade. Playback times unknown. Compare tab contrast, dirty marker, compact icons, bar placement and disabled history. No docking motion shown.

REF-08 · 2026-12-22 · [W01 inventory](retro-w01-physical.md#initial-independent-inventory) frames 2, 4, 6 and 8. AD24 floating generic, selected Properties, raw and calculated footprint wizards. Static public images. Schematic recipe is local.

REF-09 · 2026-12-22 · [W02 inventory](retro-w02-bodies.md#independent-discovery). Public footprint generation, model positioning and STEP export images. Static desktop frames. No timing evidence.

REF-10 · 2026-12-22 · [W03 inventory](retro-w03-batches.md#independent-discovery). File-based footprint library and batch creation, static public frames. Distinguish list and options from the single-package wizard.

REF-11 · 2026-12-22 · [W04 inventory](retro-w04-solutions.md#independent-discovery). ActiveBOM and solution controls in public static illustrations.

REF-12 · 2026-12-22 · [W05 inventory](retro-w05-revisions.md#independent-discovery). Component revision publication, comparison and placement. Static public documentation.

REF-13 · 2026-12-22 · [W06 inventory](retro-w06-drawings.md#independent-discovery). Package dimensions and datasheet workflows.

REF-14 · 2026-12-22 · [W07 inventory](retro-w07-updates.md#independent-discovery). Library updates and parameter differences.

REF-15 · 2026-12-22 · [W08 inventory](retro-w08-replace.md#independent-discovery). Regular and generic component replacement.

REF-16 · 2026-12-22 · [X01 inventory](retro-x01-width.md#independent-discovery). Physical width selection, layer table, verification and recovery.

REF-17 · 2026-12-22 · [X02 inventory](retro-x02-sources.md#independent-discovery). Connection Matrix, Error Reporting and source repair.

REF-18 · 2026-12-22 · [X03 inventory](retro-x03-integrity.md#independent-discovery). Electrical, permitted sides, acute angle and SMD to plane screens.

REF-19 · 2026-12-22 · [X04 inventory](retro-x04-waivers.md#independent-discovery). Setup, panel, Messages, violation details, waiver and report views.

REF-20 · 2026-12-23 · [X05 inventory](retro-x05-widths.md#independent-discovery). Source physical settings, power class, ECO status.

REF-21 · 2026-12-23 · [X06 inventory](retro-x06-spacing.md#independent-discovery). Binary scope, matrix, routing feedback, checks and repair.

REF-22 · 2026-12-23 · [X07 inventory](retro-x07-process.md#independent-discovery). Mask, paste, relief, plane escape, review and release.

REF-23 · 2026-12-23 · [X08 inventory](retro-x08-signals.md#independent-discovery). Topology, exposure and pairs.

REF-24 · 2026-12-23 · [X09 inventory](retro-x09-exit.md#independent-discovery). Published board rule verification and layer-specific correction.

REF-25 · 2026-12-23 · [Y01 inventory](retro-y01-duplicate.md#independent-discovery). Schematic editing, repeated placement and selecting connections.

REF-26 · 2026-12-23 · [Y02 inventory](retro-y02-annotation.md#independent-discovery). Ordering and locks.

REF-27 · 2026-12-23 · [Y03 inventory](retro-y03-channels.md#independent-discovery). Physical tabs and sibling entry synchronization.

REF-28 · 2026-12-23 · [Y04 inventory](retro-y04-harness.md#independent-discovery). Harness connector, entry and port interactions.

REF-29 · 2026-12-23 · [Y05 inventory](retro-y05-snippets.md#independent-discovery). Local snippet discovery, panel layout and intervening states.

REF-30 · 2026-12-23 · [Y06 inventory](retro-y06-drawing.md#independent-discovery). Decorative objects, sheet and template settings.

REF-31 · 2026-12-23 · [Z01 inventory](retro-z01-print.md#independent-discovery). Schematic Print General and Drawings, Output Job distinction, preview and downstream handoff.

REF-32 · 2026-12-23 · [Z02 inventory](retro-z02-board.md#independent-discovery). Direct PCB printing, composite layers, order, properties and adjacent job routes.

REF-33 · 2026-12-23 · [Z03 inventory](retro-z03-files.md#independent-discovery). Drawing file lifecycle and renaming.

REF-34 · 2026-12-23 · [Z04 inventory](retro-z04-views.md#independent-discovery). Views, titles and source updates.

REF-35 · 2026-12-23 · [Z05 inventory](retro-z05-edit.md#independent-discovery). Navigation, selection and editing.

REF-36 · 2026-12-23 · [Z06 inventory](retro-z06-dimensions.md#independent-discovery). Dimensions, tolerance controls and PCB references.

REF-37 · 2026-12-23 · [Z07 inventory](retro-z07-graphics.md#independent-discovery). Graphics, callouts and DXF.

REF-38 · 2026-12-23 · [Z08 inventory](retro-z08-publication.md#independent-discovery). Tables, formats, templates and publication.

REF-39 · 2026-12-23 · [Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) · [M02 inventory](011-m02.md) · Track sliding, routing options, crosshair and room context, boundary and lock decisions. Exact modal layout is local.

REF-39 addition · 2026-12-23 · [Route → Un-Route submenu](https://files.doc.altium.com/sites/default/files/wiki_attachments/323246/Menu-Unroute.webp) · public PCB editor screenshot checked at full resolution. All separated from Net, Connection, Component and Room. Underlined mnemonics visible. No inference about the following modal.

REF-40 · 2026-12-23 · [Rules to Check](https://files.doc.altium.com/sites/default/files/wiki_attachments/323239/Tutorial_Dlg_DesignRuleChecker_RulesToCheck_BatchDRC_UsedOn_AD26_9.webp) and [Constraint Manager](https://files.doc.altium.com/sites/default/files/wiki_attachments/324374/UnroutedNetRule-CM.webp). PCB desktop, rule grid context and Un-Routed Net selected. Category tree, separate Online and Batch checkbox columns and rule-specific option. See [M03 inventory](011-m03.md) for marker and alternate entry references. Stills establish no latency expectations.

REF-41 · 2026-12-23 · [Simulation Dashboard verification](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Verification_ComponentsWithoutModels_AD23_2.webp), [AC setup](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_Pnl_SimulationDashboard_AnalysisSetupRun_ACSweep_Configured_AD24_2.webp?VersionId=NINaABMEFcVkh.sV6qN4HucUiX.xm_rm) and [Sim Data](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_SDF_ACSweep_Measurements.webp?VersionId=oi_I_063OQDIijYwi2RfDRHJsAsfdH5C). Public desktop stills inspected at source resolution. Compact dock with scope above numbered expandable stages, green completion and amber model warnings, individual Add Model beside affected component and group Assign Automatically. AC settings above expression rows with plot number and color, Run beside each analysis. Sim Data shows A/B readings, difference and interval statistics alongside a logarithmic chart. Colored callouts and composite whitespace are editorial. No timing, focus or narrow layout inference. [Inventory](012-s01-discovery.md).

REF-41 addition · 2026-12-23 · [Completed filter](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_CompletedSchematic_AD23.webp) shows C2 returning to VSS and U1 labeled 1Meg. [Manufacturer search](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_ManufacturerPartSearch_HasSimulation_AD23_3.webp) shows a side filter, active chip and green model indicators in a results table. Desktop stills. Orange emphasis is editorial.

REF-42 · 2026-12-23 · [Model error and editor](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Verification_ModelSyntaxError_AD24_0.webp). Composite of desktop verification and Sim Model editor. Group expands to R1 and Edit Model. Left source tabs, mapping table and preview, right Parameters / Model File / Stress tabs and error strip, OK and Cancel at foot. Green pointer and orange outlines are annotations. No evidence of decoding UI.

REF-43 · 2026-12-23 · [Components column chooser](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Components_SelectSimulationColumn_AD23_3.webp) shows a library selector, search, table, right Details pane and context → Select Columns with visibility controls, OK and Cancel. Composite desktop still. Orange and green marks are editorial. No narrow-dock behavior inferred.

REF-44 · 2026-12-24 · [AKO cycle](https://files.doc.altium.com/sites/default/files/wiki_attachments/324498/Dlg_SIMModel_AKO_InfRecursion_AD24_3.webp) and [missing base](https://files.doc.altium.com/sites/default/files/wiki_attachments/324498/Dlg_SIMModel_AKO_MissingBaseModel_AD24_3.webp) reviewed full-size. Desktop Sim Model, source and mapping left, monospace Model File above a red diagnostic naming model and cause. Orange border is editorial. Does not establish whether OK is enabled.

REF-45 · 2026-12-24 · [Pin mapping](https://files.doc.altium.com/sites/default/files/wiki_attachments/323378/Dlg_SimModel_PinMapping_AD24_0.webp) and [Model File](https://files.doc.altium.com/sites/default/files/wiki_attachments/323378/Dlg_SimModel_AD24.webp). Sim Model desktop editor, source, pin map, unused offset pins, part arrows and Exclude above a symbol on left. Right shows parameter, file and stress tabs. Ignore annotation arrows. Single unit pictured, so changes on switching units are inferred. Compare U1/U2 in S4.

REF-46 · 2026-12-24 · [Parameters to component](https://files.doc.altium.com/sites/default/files/wiki_attachments/323378/SCE_AddingComponentLevelParams_AD24.webp) and [multipart exclusion](https://files.doc.altium.com/sites/default/files/wiki_attachments/323316/1e9b4b7481301bd701397ea5b00b1e10.jpeg), reviewed at 1173×796 and 394×205. Desktop component parameter list beside the Sim Model editor, filters and checked exposure column. Second still is a crop of a scrollable mapping table with blank symbol entries, disabled previous and active next under Part 1/5, checked exclusion. Ignore colored arrows, underline and callouts. No timing, focus order or hidden override semantics established.

REF-47 · 2026-12-24 · [Installed models](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Components_InstallSimModelFile_AD24_3.webp), [generic devices](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Components_SimulationGenericComponentsLib_AD24_3.webp), [placement](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_Pnl_Components_Place.webp), [amplifier properties](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_Pnl_Properties_SGC_OpAmp.webp) and [complete filter](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_CompletedSchematic_AD23.webp). Desktop composites. Distinguish model libraries from the generic source, placement menu from editor, part fields from gain, signal pins from rails. Compare the tutorial's placement and follow-on edits. No inference about hardware accuracy from schematic appearance.

REF-48 · 2026-12-24 · XSpice Model Wizard [start](https://files.doc.altium.com/sites/default/files/wiki_attachments/324498/Dlg_SpiceModelWizard_Welcome_AD23.webp), [extraction](https://files.doc.altium.com/sites/default/files/wiki_attachments/324498/Dlg_SpiceModelWizard_ExtractData_AD23.webp) and [source preview](https://files.doc.altium.com/sites/default/files/wiki_attachments/324498/Dlg_SpiceModelWizard_ModelPreview_AD23.webp). Compare dark dialog, heading, input grid with Clear Fields and Import Data, overlaid calculated and datasheet curves, RMS, IS/N/RS adjustment and Restore, model editor and bottom navigation row. These stills establish neither solver algorithm nor validation thresholds.

REF-49 · 2026-12-24 · [Affect](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Affect_AD23_2.webp), [Start Verification](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_StartVerification_AD23.webp), [success](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Verification_NoViolation_AD23_3.webp) and [duplicate designator](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Verification_DuplicateDesignators_AD23_2.webp). Compact dark panel, document and project choices with names above four numbered groups. Centered first-run instruction, then separate ERC and model status rows with right-side checks, Details to Messages on error. Highlight borders and arrows are editorial.

REF-50 · 2026-12-24 · Compile Mask [before](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/CompileMask_SimulationEx1.webp) and [after](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/CompileMask_SimulationEx2.webp), [selected handles](https://files.doc.altium.com/sites/default/files/wiki_attachments/324378/Sch_CompileMask-Edit.webp), [Properties](https://files.doc.altium.com/sites/default/files/wiki_attachments/324378/CompileMask_Prop_AD21.webp) and [dialog](https://files.doc.altium.com/sites/default/files/wiki_attachments/324378/Compile_Mask_Obj_20.webp). Upper-left red triangle and light active frame, covered objects greyed. Corners and midpoints, location pair above size, border and fill, Collapsed and Disabled. A and B handle callouts are explanatory. No timing or undocumented boundary rules inferred.

REF-51 · 2026-12-24 · [Source preparation](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project). Desktop stills, no timing. [File](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Propreties_Source_File_AD23.webp) [PWL](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Propreties_Source_PWL_AD23.webp) [Sinusoidal](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_Propreties_Source_Sinusoidal_AD23_3.webp) [NeedToAddSource](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Preparation_NeedToAddSource_AddSource_AD23_3.webp) [SimulationSources](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Preparation_SimulationSources_AD23_3.webp) Empty and populated Add menu, Properties links, type, preview, parameter rows, file example. Colored tutorial outlines do not represent controls. Local reference copies target/r12/refs/s7.

REF-52 · 2026-12-24 · [Probes](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) and [DC labels](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running). Desktop stills. [AddProbe](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Preparation_AddProbe_AD23_3.webp) [Probes](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Preparation_Probes_AD23_3.webp) [Probes_InteractiveMode](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Pnl_SimulationDashboard_Preparation_Probes_InteractiveMode_AD23_3.webp) [Simulation_OP_CircuitAndConfiguration](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Simulation_OP_CircuitAndConfiguration_AD23.webp) [Simulation_OP_Results](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Simulation_OP_Results_AD23.webp) [Simulation_ProbeAfterSimRun](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Simulation_ProbeAfterSimRun_AD23_3.webp) [Simulation_ProbeExamples](https://files.doc.altium.com/sites/default/files/wiki_attachments/322428/Simulation_ProbeExamples_AD23_3.webp) Add, populated list and interactive toggle, miss, Properties and waveform, operating point controls and colored labels. No animation or timing evidence. Ignored target/r12/refs/s8.

**REF-53** · 2026-12-24 · [S9](../specs/012-s09.md). [Dlg_AdvancedAnalisysSettings_Advanced_AD24](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Dlg_AdvancedAnalisysSettings_Advanced_AD24.webp) [Dlg_AdvancedAnalisysSettings_GlobalParameters_AD24](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Dlg_AdvancedAnalisysSettings_GlobalParameters_AD24.webp) [Pnl_SimulationDashboard_AnalysisSetupRun_AD23_3](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Pnl_SimulationDashboard_AnalysisSetupRun_AD23_3.webp) [Pnl_SimulationDashboard_AnalysisSetupRun_Transient_IntervalMode_AD23_3](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Pnl_SimulationDashboard_AnalysisSetupRun_Transient_IntervalMode_AD23_3.webp) [Pnl_SimulationDashboard_AnalysisSetupRun_Transient_PeriodMode_AD23_3](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Pnl_SimulationDashboard_AnalysisSetupRun_Transient_PeriodMode_AD23_3.webp) [Pnl_SimulationDashboard_ConfigureOutputExpression_AD23](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Pnl_SimulationDashboard_ConfigureOutputExpression_AD23.webp) [Pnl_SimulationDashboard_Measurements_AD24_1](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Pnl_SimulationDashboard_Measurements_AD24_1.webp) [Simulation_DCSweep_CircuitAndConfiguration_AD23](https://files.doc.altium.com/sites/default/files/wiki_attachments/322382/Simulation_DCSweep_CircuitAndConfiguration_AD23.webp) [Pnl_SimData_WaveformMeasurements_AD23](https://files.doc.altium.com/sites/default/files/wiki_attachments/322474/Pnl_SimData_WaveformMeasurements_AD23.webp) [Simulation_SDF_2Cursors_1Wave_AD23](https://files.doc.altium.com/sites/default/files/wiki_attachments/322474/Simulation_SDF_2Cursors_1Wave_AD23.webp) [Simulation_SDF_2Cursors_2Waves_AD23](https://files.doc.altium.com/sites/default/files/wiki_attachments/322474/Simulation_SDF_2Cursors_2Waves_AD23.webp) Dashboard headers, interval and period, DC setup, expression fields, measurements, global and advanced settings, paired cursors on one and two waveforms. Stills only, timing unknown. Local reference cache target/r12/refs/s9.

REF-53 supplemental · 2026-12-24 · [Sim_ExGuide_Dlg_AddOutputExpression_ACSweep_VIN_Magnitude](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_Dlg_AddOutputExpression_ACSweep_VIN_Magnitude.webp) [Sim_ExGuide_SDF_ACSweep_Measurements](https://files.doc.altium.com/sites/default/files/wiki_attachments/324476/Sim_ExGuide_SDF_ACSweep_Measurements.webp) Expression and Measurements tabs, complex function chooser, dashed guides, A/B and selected statistics.
