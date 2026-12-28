use super::*;
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) struct Row {
    tab: Tab,
    document: Id,
    file: String,
    designator: Option<String>,
    pub id: Id,
    pub kind: &'static str,
    pub name: String,
    pub fields: [&'static str; 3],
    pub values: [String; 3],
    pub at: Point,
    pub references: [Option<Id>; 3],
    pub(super) layers: u64,
    search: String,
}
impl Row {
    fn references(mut self, keys: [Option<Id>; 3]) -> Self {
        self.references = keys;
        self
    }
    fn new(
        id: Id,
        kind: &'static str,
        name: String,
        at: Point,
        layers: u64,
        fields: [&'static str; 3],
        values: [String; 3],
    ) -> Self {
        let search = format!("{kind} {name} {}", values.join(" ")).to_lowercase();
        Self {
            tab: Tab::Pcb,
            document: Id::nil(),
            file: String::new(),
            designator: None,
            id,
            kind,
            name,
            at,
            layers,
            references: [None; 3],
            fields,
            values,
            search,
        }
    }
}
fn side(mask: u64) -> &'static str {
    match mask {
        1 => "Top Layer",
        2 => "Bottom Layer",
        _ => "Multi-Layer",
    }
}
pub(super) fn pcb_rows(s: &ProjectState) -> Vec<Row> {
    let pcb = &s.pcb;
    let mut rows = Vec::new();
    let net: HashMap<_, _> = pcb.nets.iter().map(|n| (n.id, &n.name)).collect();
    let net_name = |id: Option<Id>| {
        id.and_then(|id| net.get(&id).copied())
            .cloned()
            .unwrap_or_else(|| "No Net".into())
    };
    let comps: HashMap<_, _> = pcb.components.iter().map(|c| (c.id, c)).collect();
    let fp: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, &f.name))
        .collect();
    let pads: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| (p.id, p))
        .collect();
    for c in &pcb.components {
        let mask = if c.bottom { 2 } else { 1 };
        rows.push(
            Row::new(
                c.id,
                "Component",
                c.designator.clone(),
                c.position,
                mask,
                ["Footprint", "Layer", "Rotation"],
                [
                    fp.get(&c.footprint_id).map_or("", |s| s.as_str()).into(),
                    side(mask).into(),
                    format!("{}°", c.rotation),
                ],
            )
            .references([Some(c.footprint_id), None, None]),
        );
    }
    for p in &pcb.pads {
        let (Some(c), Some(land)) = (comps.get(&p.component_id), pads.get(&p.footprint_pad_id))
        else {
            continue;
        };
        let mask = if c.bottom {
            ((land.layer_mask & 1) << 1) | ((land.layer_mask & 2) >> 1)
        } else {
            land.layer_mask
        };
        let mask = pcb.board.expand(mask);
        let local = eda_engine::geometry::rotate(land.position, c.rotation, c.bottom);
        let at = Point::new(c.position.x + local.x, c.position.y + local.y);
        rows.push(
            Row::new(
                p.id,
                "Pad",
                format!("{}-{}", c.designator, p.number),
                at,
                mask,
                ["Layer", "Net", "Hole (mm)"],
                [
                    side(mask).into(),
                    net_name(p.net_id),
                    selection::width_mm(land.drill),
                ],
            )
            .references([None, p.net_id, None]),
        );
    }
    for t in &pcb.tracks {
        if let Some(&at) = t.vertices.first() {
            let layer = t.layer.bit();
            rows.push(
                Row::new(
                    t.id,
                    "Track",
                    net_name(Some(t.net_id)),
                    at,
                    layer,
                    ["Layer", "Net", "Width (mm)"],
                    [
                        pcb.board.title(t.layer),
                        net_name(Some(t.net_id)),
                        selection::scalar_mm(t.width, t.width_nm),
                    ],
                )
                .references([None, Some(t.net_id), None]),
            );
        }
    }
    for v in &pcb.vias {
        rows.push(
            Row::new(
                v.id,
                "Via",
                net_name(Some(v.net_id)),
                v.position,
                pcb.board.expand(v.layer_mask),
                ["Net", "Diameter (mm)", "Hole (mm)"],
                [
                    net_name(Some(v.net_id)),
                    selection::scalar_mm(v.diameter, v.diameter_nm),
                    selection::scalar_mm(v.drill, v.drill_nm),
                ],
            )
            .references([Some(v.net_id), None, None]),
        );
    }
    for f in &pcb.board.fixed_copper {
        if let Some(&at) = f.vertices.first() {
            rows.push(Row::new(
                f.id,
                fixed::guarded_kind(f.kind),
                net_name(f.net_id),
                at,
                f.layer.bit(),
                ["Layer", "Net", "Locked"],
                [
                    pcb.board.title(f.layer),
                    net_name(f.net_id),
                    f.locked.to_string(),
                ],
            ));
        }
    }
    for o in &pcb.board.primitives {
        if let Some(&at) = o.points.first() {
            let kind = if o.keepout() {
                "Keepout"
            } else {
                primitive::guarded_kind(o.kind)
            };
            rows.push(Row::new(
                o.id,
                kind,
                if o.annotation() {
                    o.lettering().into()
                } else {
                    net_name(o.net_id)
                },
                at,
                o.layers(),
                ["Layer", "Net", ""],
                [format!("{:?}", o.face), net_name(o.net_id), String::new()],
            ));
        }
    }
    for z in &pcb.board.pours.polygons {
        if !z.shelved
            && let Some(&at) = z.outline.first()
        {
            rows.push(Row::new(
                z.id,
                "Polygon",
                z.id.to_string(),
                at,
                z.layer.bit(),
                ["Layer", "", ""],
                [pcb.board.title(z.layer), String::new(), String::new()],
            ));
        }
    }
    for h in &pcb.board.mounting_holes {
        rows.push(Row::new(
            h.id,
            "Mounting hole",
            "Nonplated".into(),
            h.position,
            3,
            ["Diameter (mm)", "Plating", "Layer"],
            [
                selection::width_mm(h.diameter),
                "Nonplated".into(),
                side(3).into(),
            ],
        ));
    }
    qualify(&mut rows, s, pcb.id, Tab::Pcb);
    rows
}
fn schematic_rows(s: &ProjectState) -> Vec<Row> {
    sheet_objects(s, &s.schematic)
}
pub(super) fn sheet_objects(s: &ProjectState, sch: &eda_model::Schematic) -> Vec<Row> {
    let mut rows = Vec::new();
    let fp: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, &f.name))
        .collect();
    let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|f| (f.id, &f.name)).collect();
    let sheets: HashMap<_, _> = sch.sheets.iter().map(|f| (f.id, &f.name)).collect();
    let sheet = |id| sheets.get(&id).map_or("", |v| v.as_str()).to_owned();
    for c in &sch.components {
        rows.push(
            Row::new(
                c.id,
                "Component",
                s.symbols
                    .symbols
                    .iter()
                    .find(|sym| sym.id == c.symbol_id)
                    .map_or_else(
                        || c.designator.clone(),
                        |sym| sym.part_designator(&c.designator),
                    ),
                c.position,
                0,
                ["Symbol", "Value", "Footprint"],
                [
                    symbols.get(&c.symbol_id).map_or("", |v| v.as_str()).into(),
                    c.value.clone(),
                    c.footprint_id
                        .and_then(|id| fp.get(&id).copied())
                        .cloned()
                        .unwrap_or_default(),
                ],
            )
            .references([Some(c.symbol_id), None, c.footprint_id]),
        );
    }
    for (row, c) in rows.iter_mut().zip(&sch.components) {
        row.designator = Some(c.designator.clone());
    }
    for page in &sch.sheets {
        for port in &page.ports {
            rows.push(Row::new(
                port.id,
                "Port",
                port.name.clone(),
                port.position,
                0,
                ["Sheet", "", ""],
                [page.name.clone(), String::new(), String::new()],
            ));
        }
        for sym in &page.symbols {
            rows.push(Row::new(
                sym.id,
                "Sheet Symbol",
                sheet(sym.child),
                sym.position,
                0,
                ["Sheet", "", ""],
                [page.name.clone(), String::new(), String::new()],
            ));
            for e in &sym.entries {
                rows.push(Row::new(
                    e.id,
                    "Sheet Entry",
                    e.name.clone(),
                    e.position,
                    0,
                    ["Sheet", "", ""],
                    [page.name.clone(), String::new(), String::new()],
                ));
            }
        }
    }
    for d in sch.sheets.iter().flat_map(|p| &p.directives) {
        rows.push(
            Row::new(
                d.id,
                d.name(),
                match &d.kind {
                    eda_model::directives::Kind::Set(p) => p.caption.clone(),
                    eda_model::directives::Kind::Blanket(b) => {
                        if b.collapsed {
                            "Disabled".into()
                        } else {
                            "Active".into()
                        }
                    }
                },
                d.origin(),
                0,
                ["Sheet", "Source", "Locked"],
                [
                    sheet(d.sheet_id),
                    d.source.clone().unwrap_or_default(),
                    d.locked.to_string(),
                ],
            )
            .references([Some(d.sheet_id), None, None]),
        );
    }
    for m in sch.sheets.iter().flat_map(|p| &p.masks) {
        rows.push(
            Row::new(
                m.id,
                "Compile Mask",
                if m.collapsed { "Disabled" } else { "Active" }.into(),
                m.start,
                0,
                ["Sheet", "Border (µm)", "Locked"],
                [
                    sheet(m.sheet_id),
                    m.width_um.to_string(),
                    m.locked.to_string(),
                ],
            )
            .references([Some(m.sheet_id), None, None]),
        );
    }
    for b in sch.sheets.iter().flat_map(|p| &p.buses) {
        let kind = if b.entry { "Bus Entry" } else { "Bus" };
        let name = sch
            .labels
            .iter()
            .find(|l| {
                !b.entry
                    && l.sheet_id == b.sheet_id
                    && eda_engine::bus::indexed(&l.name)
                    && eda_engine::bus::hit(b, l.position)
            })
            .map_or(kind, |l| l.name.as_str());
        rows.push(
            Row::new(
                b.id,
                kind,
                name.into(),
                b.vertices[0],
                0,
                ["Sheet", "Vertices", "Width (µm)"],
                [
                    sheet(b.sheet_id),
                    b.vertices.len().to_string(),
                    b.width_um.to_string(),
                ],
            )
            .references([Some(b.sheet_id), None, None]),
        );
    }
    for w in &sch.wires {
        if let Some(&p) = w.vertices.first() {
            let length: f64 = w
                .vertices
                .windows(2)
                .map(|ab| {
                    (ab[1].x.abs_diff(ab[0].x) as f64).hypot(ab[1].y.abs_diff(ab[0].y) as f64)
                        * 0.00000254
                })
                .sum();
            rows.push(
                Row::new(
                    w.id,
                    "Wire",
                    "Wire".into(),
                    p,
                    0,
                    ["Sheet", "Vertices", "Length (mm)"],
                    [
                        sheet(w.sheet_id),
                        w.vertices.len().to_string(),
                        format!("{length:.6}"),
                    ],
                )
                .references([Some(w.sheet_id), None, None]),
            );
        }
    }
    for j in &sch.junctions {
        rows.push(
            Row::new(
                j.id,
                "Junction",
                "Junction".into(),
                j.position,
                0,
                ["Sheet", "X (mm)", "Y (mm)"],
                [
                    sheet(j.sheet_id),
                    selection::width_mm(j.position.x),
                    selection::width_mm(j.position.y),
                ],
            )
            .references([Some(j.sheet_id), None, None]),
        );
    }
    for l in &sch.labels {
        rows.push(
            Row::new(
                l.id,
                l.kind(),
                l.name.clone(),
                l.position,
                0,
                ["Sheet", "Name", "Y (mm)"],
                [
                    sheet(l.sheet_id),
                    l.name.clone(),
                    selection::width_mm(l.position.y),
                ],
            )
            .references([Some(l.sheet_id), None, None]),
        );
    }
    qualify(&mut rows, s, sch.id, Tab::Schematic);
    rows
}
fn qualify(rows: &mut [Row], s: &ProjectState, id: Id, tab: Tab) {
    let file = s
        .manifest
        .documents
        .iter()
        .find(|d| d.id == id)
        .map_or_else(|| id.to_string(), |d| d.path.clone());
    for row in rows {
        row.document = id;
        row.tab = tab;
        row.file = file.clone();
    }
}
mod columns;
mod edit;
mod expression;
mod grid;
mod paste;
use columns::*;
use eda_engine::commands::cells::{Edit, Field};
use edit::*;
use grid::*;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct ObjectList {
    key: Option<(ProjectRevision, Tab)>,
    pub(super) visibility: Option<selection::Visibility>,
    pub(super) excluded: HashSet<Id>,
    pub rows: Vec<Row>,
    grid: Grid,
    matches_requested: bool,
}
impl ObjectList {
    pub(super) fn show_matches(&mut self) {
        self.matches_requested = true;
    }
    pub(super) fn clear_limits(&mut self) {
        self.matches_requested = false;
        self.grid.trim = None;
        self.grid.matches_only = false;
    }
    pub(super) fn single_dialog(&self) -> bool {
        self.grid.property_dialog()
    }
    pub(super) fn cancel_transaction(&mut self) {
        self.grid.cancel();
    }
    pub fn update(&mut self, s: &ProjectState, rev: ProjectRevision, tab: Tab) {
        if self.key == Some((rev, tab)) {
            return;
        }
        self.rows = match tab {
            Tab::Pcb => pcb_rows(s),
            Tab::Schematic | Tab::Child(_) => schematic_rows(s),
            Tab::Symbols
            | Tab::Footprints
            | Tab::Stackup
            | Tab::Bom
            | Tab::OutputJob(_)
            | Tab::Drawing(_) => Vec::new(),
        };
        for row in &mut self.rows {
            row.tab = tab;
        }
        self.key = Some((rev, tab));
        self.visibility = None;
    }
}
impl Row {
    pub(super) fn pickable(
        &self,
        tab: Tab,
        pcb: SelectionFilter,
        sch: SchematicFilter,
        visible: u64,
    ) -> bool {
        if tab == Tab::Pcb && self.layers != 0 && self.layers & visible == 0 {
            return false;
        }
        match (tab, self.kind) {
            (Tab::Pcb, "Component") => pcb.components,
            (Tab::Pcb, "Pad" | "Mounting hole") => pcb.pads,
            (Tab::Pcb, "Polygon") => pcb.polygons,
            (Tab::Pcb, "Via") => pcb.vias,
            (Tab::Pcb, "Track" | "Arc") => pcb.tracks,
            (Tab::Pcb, "Fill" | "Region" | "Teardrop") => pcb.fixed,
            (Tab::Pcb, "String") => pcb.string,
            (Tab::Pcb, "Mask") => pcb.mask,
            (Tab::Pcb, "Paste") => pcb.paste,
            (Tab::Pcb, "Slot") => pcb.slot,
            (Tab::Pcb, "Cutout") => pcb.cutout,
            (Tab::Pcb, "Dimension") => pcb.dimension,
            (Tab::Pcb, "Keepout") => pcb.other,
            (
                Tab::Schematic | Tab::Child(_),
                "Parameter Set" | "KiCad rule area" | "Label parameters" | "Blanket",
            ) => sch.directives,
            (Tab::Schematic | Tab::Child(_), "Compile Mask") => sch.masks,
            (Tab::Schematic | Tab::Child(_), "Component") => sch.components,
            (Tab::Schematic | Tab::Child(_), "Wire") => sch.wires,
            (_, "Bus" | "Bus Entry") => sch.buses,
            (_, "Port") => sch.ports,
            (_, "Sheet Entry" | "Sheet Symbol") => sch.interfaces,
            (_, "Power Port" | "Power Flag") => sch.power,
            (Tab::Schematic | Tab::Child(_), "Net Label") => sch.labels,
            (Tab::Schematic | Tab::Child(_), "Junction") => sch.junctions,
            _ => true,
        }
    }
}
impl DesktopApp {
    pub(super) fn select_off_grid_pads(&mut self) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        self.object_list.update(s, rev, self.tab);
        let pitch = pcb_pitch(self.grid);
        let origin = self.pcb_ui.origin;
        let aligned = |position: i64, offset: i64| {
            let index = ((position as f64 - offset as f64) / pitch).round() as i64;
            grid_coordinate(offset, pitch, index) == position
        };
        let mut ids: Vec<_> = self
            .object_list
            .rows
            .iter()
            .filter(|r| {
                r.kind == "Pad" && (!aligned(r.at.x, origin.x) || !aligned(r.at.y, origin.y))
            })
            .map(|r| r.id)
            .collect();
        ids.sort_unstable();
        self.selection.replace(None);
        self.selection.ids = ids;
        self.status = format!(
            "{} pads off the current snap grid",
            self.selection.ids.len()
        );
        self.reveal(PanelTab::Properties);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_resolve_transformed_pads_and_preserve_duplicate_component_values() {
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let rows = pcb_rows(&s);
        assert_eq!(rows.len(), 95);
        let copper = eda_engine::geometry::copper(&s);
        for r in rows.iter().filter(|r| r.kind == "Pad") {
            let c = copper.iter().find(|v| v.object_id == r.id).unwrap();
            assert_eq!(r.at, c.shape.center());
            assert_eq!(r.layers, c.layers);
        }
        assert_eq!(
            rows.iter()
                .filter(|r| r.kind == "Via" && r.search.contains("gnd"))
                .count(),
            8
        );
        let sch = schematic_rows(&s);
        assert_eq!(
            sch.iter().filter(|r| r.kind == "Wire").count(),
            s.schematic.wires.len()
        );
        assert_eq!(sch.iter().filter(|r| r.kind == "Component").count(), 17);
    }
}
