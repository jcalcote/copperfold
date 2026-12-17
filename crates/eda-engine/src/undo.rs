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
            Self::PlaceSheetInstance { .. } => "Create Sheet Symbol From Sheet",
            Self::AddChildSheet { .. } => "Add child schematic",
            Self::SetSheetGeometry { .. } => "Edit sheet geometry",
            Self::RefactorToSheet { .. } => "Move selection to different sheet",
            Self::TransferToSheet { .. } => "Move selection to child sheet",
            Self::PlaceSheetTerminal { .. } => "Place sheet terminal",
            Self::EditSheetTerminal { .. } => "Edit sheet terminal",
            Self::SynchronizeSheetTerminals { .. } => "Synchronize sheet entry and port",
            Self::RestoreBoard { .. } => "Restore board",
            Self::RestoreSchematic { .. } => "Restore schematic",
            Self::SetPadProbeAccess { .. } => "Set assembly probe access",
            Self::SetTestpoint { .. } => "Edit testpoint",
            Self::ManageTestpoints { .. } => "Manage testpoints",
            Self::ArrangeComponents { .. } => "Align components",
            Self::SetProbeStyle { .. } => "Set testpoint style rule",
            Self::SetProbeUsage { .. } => "Set testpoint usage rule",
            Self::SetViaTenting { .. } => "Set via tenting",
            Self::SetPadExpansions { .. } => "Set pad mask expansions",
            Self::SetDesignatorStroke { .. } => "Set designator stroke widths",
            Self::SetDesignatorStyle { .. } => "Edit PCB designator",
            Self::SetViaDimensions { .. } => "Resize via",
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
            Self::SetErcMode { .. } => "Set ERC mode",
            Self::AnnotateSchematic { .. } => "Annotate schematic",
            Self::BreakWire { .. } => "Break wire",
            Self::MoveBoardEdge { .. } => "Move board edge",
            Self::SetPolygons { .. } => "Edit polygons",
            Self::SetBoardOutline { .. } => "Edit board shape",
            Self::MoveBoard { .. } => "Move board",
            Self::SetViaDrills { .. } => "Set via drills",
            Self::UnrouteConnection { .. } => "Unroute connection",
            Self::SetCopperLocked { .. } => "Change copper lock",
            Self::SetPreserveLoops { .. } => "Change loop protection",
            Self::UnrouteNet { .. } => "Unroute net",
            Self::DeleteRoutedCopper { .. } => "Delete routed copper",
            Self::SetTrackWidths { .. } => "Set track widths",
            Self::SetComponentValues { .. } => "Set component values",
            Self::AcquireResistor { .. } => "Acquire manufacturer part",
            Self::SetStepModel { .. } => "Change footprint STEP body",
            Self::MechanicalRules { .. } => "Change mechanical rules",
            Self::SaveCustomPart { .. } => "Save custom component",
            Self::PutGeneric { .. } => "Configure generic component",
            Self::ImportLibraryPart { .. } => "Import library part",
            Self::AddComponent { .. } => "Add component",
            Self::UpdateLibraryUnits { .. } => "Edit library parts",
            Self::SetSchematicAppearance { .. } => "Change schematic colors",
            Self::SetSchematicTextPositions { .. } | Self::SetSchematicTextPosition { .. } => {
                "Position schematic text"
            }
            Self::SetSymbolMode { .. } => "Change symbol mode",
            Self::SetPartOptions { .. } => "Edit package annotation options",
            Self::PackComponents { .. } => "Pack schematic components",
            Self::StageBoardGateSwap { .. } => "Swap PCB gates",
            Self::ResolveBoardGateSwap { .. } => "Resolve board gate swap",
            Self::SwapPackageUnits { .. } => "Swap package gates",
            Self::SetComponentUnit { .. } => "Change schematic part",
            Self::SetComponent { .. } => "Edit component properties",
            Self::RepositionSchematicSelection { .. } => "Reposition schematic selection",
            Self::PasteSchematicSelection { .. } => "Paste schematic selection",
            Self::TransformSchematicComponent { .. } => "Transform schematic component",
            Self::MoveSchematicComponent { .. } => "Move schematic component",
            Self::SetSchematicPage { .. } => "Set schematic page",
            Self::SetSchematicGrid { .. } => "Set schematic grid",
            Self::DeleteSchematicSelection { .. } => "Delete schematic selection",
            Self::DeleteSchematicComponent { .. } => "Delete schematic component",
            Self::PlaceWire { .. } => "Place wire",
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
            Self::SetConstraint { .. } => "Set constraint",
            Self::SetOutputJob { .. } => "Set output job",
            Self::DragPcbComponent { .. } => "Drag PCB component",
            Self::MovePcbComponent { .. } => "Move PCB component",
            Self::GlossTracks => "Gloss tracks",
            Self::DeformRouteCorner { .. } => "Deform route corner",
            Self::DragRouteJunction { .. } => "Drag route junction",
            Self::DragVia { .. } => "Drag via",
            Self::SlideTrackSegment { .. } => "Slide track segment",
            Self::CommitRoute { .. } => "Route track",
            Self::CommitRouteWithVias { .. } => "Commit route with vias",
            Self::ApplyEco { .. } => "Execute ECO",
            Self::Undo { .. } => "Undo",
            Self::Redo { .. } => "Redo",
        }
    }
}
