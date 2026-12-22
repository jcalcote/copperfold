use crate::Command;
use eda_model::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Desktop,
    Cli,
    Mcp,
    #[default]
    Unspecified,
}
impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Cli => "CLI",
            Self::Mcp => "MCP",
            Self::Unspecified => "Client",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct HistoryAction {
    pub transaction_id: Id,
    pub origin: Origin,
    pub label: String,
}
impl Command {
    pub(crate) fn history_label(&self) -> &'static str {
        match self {
            Self::Hierarchy { .. } => "Edit sheet interface",
            Self::PlaceSheetInstance { .. } => "Create Sheet Symbol From Sheet",
            Self::AddChildSheet { .. } | Self::AddFormattedChildSheet { .. } => {
                "Add child schematic"
            }
            Self::SetSheetGeometry { .. } => "Edit sheet geometry",
            Self::RefactorToSheet { .. } => "Move selection to different sheet",
            Self::TransferToSheet { .. } => "Move selection to child sheet",
            Self::PlaceSheetTerminal { .. } => "Place sheet terminal",
            Self::EditSheetTerminal { .. } => "Edit sheet terminal",
            Self::SynchronizeChannelEntries { .. } | Self::SynchronizeSheetTerminals { .. } => {
                "Synchronize sheet entry and port"
            }
            Self::RestoreBoard { .. } => "Restore board",
            Self::RestoreSchematic { .. } => "Restore schematic",
            Self::SetPadProbeAccess { .. } => "Set assembly probe access",
            Self::SetTestpoint { .. } => "Edit testpoint",
            Self::ManageTestpoints { .. } => "Manage testpoints",
            Self::ArrangeComponents { .. } => "Align components",
            Self::SetProbeStyle { .. } => "Set testpoint style rule",
            Self::SetProbeUsage { .. } => "Set testpoint usage rule",
            Self::SetViaTenting { .. } => "Set via tenting",
            Self::SetPadFaces { .. } | Self::SetPadExpansions { .. } => "Set pad mask expansions",
            Self::SetDesignatorStroke { .. } => "Set designator stroke widths",
            Self::SetDesignatorStyle { .. } => "Edit PCB designator",
            Self::SetViaDimensions { .. } => "Resize via",
            Self::EditPrimitive { .. } => "Edit PCB primitive",
            Self::SetFixedCopper { .. } => "Place or edit fixed copper",
            Self::RemoveFixedCopper { .. } => "Delete fixed copper",
            Self::SetBoardGraphic { .. } => "Edit PCB graphic",
            Self::SetMountingHole { .. } => "Set mounting hole",
            Self::RemoveMountingHole { .. } => "Remove mounting hole",
            Self::CreateVariant { .. } => "Create assembly variant",
            Self::EditVariant { .. } => "Edit assembly variant",
            Self::DeleteVariant { .. } => "Delete assembly variant",
            Self::VaryComponents { .. } => "Edit component variations",
            Self::SetVariantPaste { .. } => "Set variant stencil policy",
            Self::SetOutputVariant { .. } => "Set Output Job variant",
            Self::SetFabricationOutput { .. } => "Set fabrication output",
            Self::AddJobOutput { .. } => "Add output to job",
            Self::SetAssemblyOutput { .. } => "Set assembly output",
            Self::MoveJunction { .. } => "Move junction",
            Self::DeleteJunction { .. } => "Delete junction",
            Self::SetDrcWaiver { .. } => "Edit DRC waiver",
            Self::SetProjectOptions { .. } => "Set project options",
            Self::SetProjectParameters { .. } => "Set project parameters",
            Self::SetErcMode { .. } => "Set ERC mode",
            Self::PlaceWithCaptions { .. } => "Place component",
            Self::ReviewAnnotation { .. } | Self::AnnotateSchematic { .. } => "Annotate schematic",
            Self::SetWireWidth { .. } => "Wire width",
            Self::SetLabelStyle { .. } => "Label appearance",
            Self::PlaceStyledLabel { .. } => "Place net label",
            Self::CutWire { .. } | Self::BreakWire { .. } => "Break wire",
            Self::MoveBoardEdge { .. } => "Move board edge",
            Self::CopperTools { .. } => "Manage copper",
            Self::SignalTools { .. } => "Edit related signals",
            Self::BoardTools { .. } => "Edit board layout",
            Self::ApplyLayoutBatch { .. } => "Optimize Placement and Routing",
            Self::ApplyRouteBatch { .. } => "Auto Route",
            Self::ApplyGuidedRoutes { .. } => "ActiveRoute selected connections",
            Self::ApplyRouteTrial { .. } => "Apply reviewed route",
            Self::SetRoutingPlan { .. } => "Edit routing plan",
            Self::SetRoutingPolicy { .. } => "Edit physical constraints",
            Self::PublishStack { .. } | Self::SetStack { .. } => "Edit layer stack",
            Self::SetPolygons { .. } => "Edit polygons",
            Self::SetBoardOutline { .. } => "Edit board shape",
            Self::MoveBoard { .. } => "Move board",
            Self::SetViaDrills { .. } => "Set via drills",
            Self::UnrouteComponent { .. } => "Unroute component",
            Self::UnrouteConnection { .. } => "Unroute connection",
            Self::SetCopperLocked { .. } => "Change copper lock",
            Self::SetPreserveLoops { .. } => "Change loop protection",
            Self::CleanNets { .. } => "Clean duplicate tracks",
            Self::UnrouteAll { .. } => "Unroute all",
            Self::UnrouteNet { .. } => "Unroute net",
            Self::DeleteRoutedCopper { .. } => "Delete routed copper",
            Self::SetTrackWidths { .. } => "Set track widths",
            Self::SetComponentValues { .. } => "Set component values",
            Self::AcquireResistor { .. } => "Acquire manufacturer part",
            Self::SetStepModel { .. } => "Change footprint STEP body",
            Self::MechanicalRules { .. } => "Change mechanical rules",
            Self::DeleteCustomParts { .. } => "Delete custom components",
            Self::SaveCustomPart { .. } => "Save custom component",
            Self::UpdateFromLibraries { .. } => "Update from libraries",
            Self::UseRevision { .. } => "Use component revision",
            Self::SetActiveBom { .. } => "Edit ActiveBOM settings",
            Self::EditSolutions { .. } => "Edit Part Choices and Manufacturer Links",
            Self::GenerateFootprints { .. } => "Generate library footprints",
            Self::PutGeneric { .. } => "Configure generic component",
            Self::ImportLibraryPart { .. } => "Import library part",
            Self::PlaceLibrarySnapshot { .. } | Self::AddComponent { .. } => "Add component",
            Self::UpdateLibraryUnits { .. } => "Edit library parts",
            Self::SetSchematicAppearance { .. } => "Change schematic colors",
            Self::SetSchematicCaptions { .. }
            | Self::SetSchematicTextPositions { .. }
            | Self::SetSchematicTextPosition { .. } => "Position schematic text",
            Self::SetSymbolMode { .. } => "Change symbol mode",
            Self::SetPartOptions { .. } => "Edit package annotation options",
            Self::PackComponents { .. } => "Pack schematic components",
            Self::InteractiveGateSwap { .. } | Self::StageBoardGateSwap { .. } => "Swap PCB gates",
            Self::ResolveBoardGateSwap { .. } => "Resolve board gate swap",
            Self::SwapPackageUnits { .. } => "Swap package gates",
            Self::SetComponentUnit { .. } => "Change schematic part",
            Self::SetComponent { .. } => "Edit component properties",
            Self::OrientSchematicSelection { .. } | Self::RepositionSchematicSelection { .. } => {
                "Reposition schematic selection"
            }
            Self::PasteSchematicSelection { .. } => "Paste schematic selection",
            Self::TransformSchematicComponent { .. } => "Transform schematic component",
            Self::MoveSchematicComponent { .. } => "Move schematic component",
            Self::SetSheetDrawing { .. } => "Edit sheet drawing",
            Self::SetSchematicPage { .. } => "Set schematic page",
            Self::SetSchematicGrid { .. } => "Set schematic grid",
            Self::DeleteSchematicSelection { .. } => "Delete schematic selection",
            Self::DeleteSchematicComponent { .. } => "Delete schematic component",
            Self::PlaceSignalHarness { .. } => "Place signal harness",
            Self::SetSchematicBus { .. } => "Edit bus",
            Self::PlaceInterfaceWire { .. }
            | Self::PlaceBranchedWire { .. }
            | Self::PlaceWire { .. } => "Place wire",
            Self::SetWireVertices { .. } => "Set wire vertices",
            Self::MoveSchematicWireSegment { .. } => "Move schematic wire segment",
            Self::DeleteWireSegments { .. } => "Delete wire segments",
            Self::DeleteSchematicWire { .. } => "Delete schematic wire",
            Self::PlaceJunction { .. } => "Place junction",
            Self::PlacePowerPort { .. } => "Place power port",
            Self::SetPowerPort { .. } => "Edit power port",
            Self::PlaceNetLabel { .. } => "Place net label",
            Self::SetNetLabel { .. } => "Set net label",
            Self::DeleteNetLabel { .. } => "Delete net label",
            Self::RemoveConstraint { .. } => "Remove constraint",
            Self::ReplaceRequirements { .. } => "Save source constraints",
            Self::SetConstraint { .. } => "Set constraint",
            Self::SetDocumentation { .. } => "Edit technical documentation",
            Self::EditOutputs { .. } => "Edit Output Job",
            Self::SetOutputJob { .. } => "Set output job",
            Self::DragPcbComponent { .. } => "Drag PCB component",
            Self::MovePcbComponent { .. } => "Move PCB component",
            Self::EditRoutes { .. } => "Edit selected routing",
            Self::UnwindRoutes { .. } => "Unwind routing",
            Self::GlossTracks => "Gloss tracks",
            Self::DeformRouteCorner { .. } => "Deform route corner",
            Self::DragRouteJunction { .. } => "Drag route junction",
            Self::DragVia { .. } => "Drag via",
            Self::SlideTrackSegment { .. } => "Slide track segment",
            Self::CommitRoute { .. } => "Route track",
            Self::InteractiveDrag { .. } => "Move or slide copper",
            Self::ReviseRouting { .. } => "Revise routing",
            Self::RouteStep { .. } => "Interactive routing",
            Self::CommitRouteWithVias { .. } => "Commit route with vias",
            Self::SetComponentLinks { .. } => "Edit component links",
            Self::ApplyEco { .. } => "Execute ECO",
            Self::Undo { .. } => "Undo",
            Self::Redo { .. } => "Redo",
        }
    }
}
