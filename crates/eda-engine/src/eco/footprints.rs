//! Read-only Footprint Manager projection. Keep occurrence IDs for probing,
//! even when multiple schematic gates share one physical package.
use super::*;
use eda_model::{Component, DocumentKind};

#[derive(Debug)]
pub struct Gate {
    pub source: Id,
    pub channel: Option<Id>,
    pub sheet: String,
    pub symbol: String,
    pub mapping: String,
}
#[derive(Debug, Default)]
pub struct Owner {
    pub reference: String,
    pub value: String,
    pub gates: Vec<Gate>,
    pub board: Option<Id>,
    pub board_reference: String,
    pub hint: Option<String>,
    pub current: Option<Id>,
    pub installed: Option<Id>,
    pub issues: Vec<String>,
    pub board_status: String,
}
impl Owner {
    pub fn models(&self) -> impl Iterator<Item = Id> {
        self.current
            .into_iter()
            .chain(self.installed.filter(|id| Some(*id) != self.current))
    }
    fn add_gate(&mut self, s: &ProjectState, c: &Component, source: Id, channel: Option<Id>) {
        let mut mapping = vec![];
        let mut symbol = String::new();
        if let Some(sym) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) {
            symbol = sym.name.clone();
            if let Some(u) = sym.unit {
                symbol.push_str(&format!(" · {}", u.label()));
            }
            let model = s
                .footprints
                .footprints
                .iter()
                .find(|f| Some(f.id) == c.footprint_id);
            for p in &sym.pins {
                let ids = mapped_footprint_pads(s, c.id, p.id, &p.number);
                let numbers = model
                    .into_iter()
                    .flat_map(|f| &f.pads)
                    .filter(|p| ids.contains(&p.id))
                    .map(|p| p.number.as_str())
                    .collect::<Vec<_>>();
                if numbers.is_empty()
                    && model.is_some_and(|m| m.details.unplaced_terminals.contains(&p.number))
                {
                    self.issues.push(format!(
                        "{} pin {} missing. Correct the model and revalidate before manufacture.",
                        self.reference, p.number
                    ));
                }
                mapping.push(format!(
                    "{} : {}",
                    p.number,
                    if numbers.is_empty() {
                        "missing".into()
                    } else {
                        numbers.join(", ")
                    }
                ));
            }
        }
        self.gates.push(Gate {
            source,
            channel,
            sheet: s
                .schematic
                .sheets
                .iter()
                .find(|sh| sh.id == c.sheet_id)
                .map(|sh| sh.name.clone())
                .unwrap_or_default(),
            symbol,
            mapping: mapping.join("   "),
        });
    }
}

pub fn inspect(project: &ProjectState) -> Vec<Owner> {
    let state = crate::channels::expanded(project);
    let mut rows = Vec::<Owner>::new();
    let mut by_package = HashMap::<Id, usize>::new();
    let parts: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c))
        .collect();
    for (source, package, channel, reference) in
        crate::channels::physical_occurrences(&project.schematic)
    {
        let scope = crate::channels::drawing_scope(&project.schematic, channel);
        let id = scope.map_or(source.id, |scope| crate::channels::scoped(scope, source.id));
        let Some(&c) = parts.get(&id) else {
            continue;
        };
        let i = *by_package.entry(package).or_insert_with(|| {
            let mut row = Owner {
                reference,
                value: c.value.clone(),
                hint: c.part_options.source_footprint.clone().or_else(|| {
                    project
                        .manifest
                        .extensions
                        .get("extension.kicad_footprint_hints")?
                        .get(&c.symbol_id.to_string())
                        .and_then(|v| serde_json::from_str(v).ok())
                }),
                current: c.footprint_id,
                board_status: if !c.part_options.on_board() {
                    "Excluded from PCB"
                } else if !project.manifest.has(DocumentKind::Pcb) {
                    "No PCB document"
                } else {
                    "No linked PCB component"
                }
                .into(),
                ..Default::default()
            };
            if let Some(issue) = links::mapping_issue(&state, c) {
                row.issues.push(issue);
            }
            if c.footprint_id.is_none() {
                row.issues
                    .push("Unbound · assign a footprint in Properties".into());
            }
            rows.push(row);
            rows.len() - 1
        });
        rows[i].add_gate(&state, c, source.id, channel);
    }
    for b in &state.pcb.components {
        let row = if let Some(&i) = by_package.get(&b.source_component_id)
            && rows[i].board.is_none()
        {
            &mut rows[i]
        } else {
            rows.push(Owner {
                reference: b.designator.clone(),
                current: Some(b.footprint_id),
                ..Default::default()
            });
            rows.last_mut().unwrap()
        };
        row.installed = Some(b.footprint_id);
        row.board = Some(b.id);
        row.board_reference = b.designator.clone();
        row.board_status = if row.gates.is_empty() {
            "PCB only · no schematic pin check"
        } else if row.current != row.installed || row.reference != b.designator {
            "Differences · compare with ECO"
        } else {
            "Linked PCB"
        }
        .into();
        let model = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == b.footprint_id);
        let pads: Vec<_> = state
            .pcb
            .pads
            .iter()
            .filter(|p| p.component_id == b.id)
            .collect();
        if model.is_none_or(|f| {
            f.pads.len() != pads.len()
                || f.pads.iter().any(|p| {
                    !pads
                        .iter()
                        .any(|q| p.id == q.footprint_pad_id && p.number == q.number)
                })
        }) {
            row.issues.push(
                "Missing PCB model or inconsistent installed pad membership · compare with ECO"
                    .into(),
            );
        }
    }
    for row in &mut rows {
        let issues = row
            .models()
            .filter_map(|id| state.footprints.footprints.iter().find(|f| f.id == id))
            .flat_map(|f| f.unit_issues())
            .collect::<Vec<_>>();
        row.issues.extend(issues);
    }
    rows.sort_by(|a, b| a.reference.cmp(&b.reference));
    rows
}
