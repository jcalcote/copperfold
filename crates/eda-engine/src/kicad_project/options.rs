//! Apply schematic choices to an analyzed snapshot. No source files are consulted.
use super::*;
use eda_model::{ElectricalType, ProjectState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SchematicOptions {
    pub force_passive: bool,
    pub recognize_power: bool,
    pub use_colors: bool,
}

impl Default for SchematicOptions {
    fn default() -> Self {
        Self {
            force_passive: false,
            recognize_power: true,
            use_colors: true,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct SchematicReview {
    pub options: SchematicOptions,
    pub effects: Vec<String>,
    // Capture before merging independent library selections. Include unplaced
    // units of the design's packages, even where no component refers to them.
    #[serde(skip)]
    definitions: BTreeSet<Id>,
}

impl SchematicReview {
    pub(super) fn analyze(state: &ProjectState) -> Self {
        let mut definitions: BTreeSet<_> = state
            .schematic
            .components
            .iter()
            .map(|c| c.symbol_id)
            .collect();
        let families: BTreeSet<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| definitions.contains(&s.id))
            .filter_map(|s| s.unit.map(|u| u.family))
            .collect();
        definitions.extend(
            state
                .symbols
                .symbols
                .iter()
                .filter(|s| s.unit.is_some_and(|u| families.contains(&u.family)))
                .map(|s| s.id),
        );
        let mut review = Self {
            options: SchematicOptions::default(),
            effects: vec![],
            definitions,
        };
        review.describe(state);
        review
    }
    fn describe(&mut self, source: &ProjectState) {
        let options = self.options;
        let mut pins = Vec::new();
        for symbol in &source.symbols.symbols {
            if self.definitions.contains(&symbol.id) {
                for pin in symbol.pins.iter().filter(|p| !p.hidden) {
                    for f in symbol.functions(pin).iter().filter(|f| {
                        !matches!(
                            f.electrical_type,
                            ElectricalType::Passive | ElectricalType::NoConnect
                        )
                    }) {
                        pins.push(format!(
                            "{}.{} · {} ({:?})",
                            symbol.name, pin.number, f.name, f.electrical_type
                        ));
                    }
                }
                for pin in symbol.pins.iter().filter(|p| eligible(p)) {
                    pins.push(format!(
                        "{}.{} ({:?})",
                        symbol.name, pin.number, pin.electrical_type
                    ));
                }
            }
        }
        let schematic = &source.schematic;
        let ports: Vec<_> = schematic
            .labels
            .iter()
            .filter(|l| l.power.is_some() && !l.is_power_flag())
            .map(|l| l.name.as_str())
            .collect();
        let flags = schematic
            .labels
            .iter()
            .filter(|l| l.is_power_flag())
            .count();
        let wires = schematic.wires.iter().filter(|w| w.color.is_some()).count();
        let labels = schematic
            .labels
            .iter()
            .filter(|l| l.color.is_some())
            .count();
        let buses = |entry| {
            schematic
                .sheets
                .iter()
                .flat_map(|s| &s.buses)
                .filter(|b| b.entry == entry && b.color.is_some())
                .count()
        };
        let figures = schematic.sheets.iter().flat_map(|s| &s.graphics);
        let borders = figures.clone().filter(|g| g.style.border).count();
        let fills = figures.clone().filter(|g| g.style.fill.is_some()).count();
        let total = figures.count();
        let on = |v| if v { "On" } else { "Off" };
        let mut lines = vec![
            format!("Force passive pin types · {} · {} of {} eligible definition pins changed", on(options.force_passive), if options.force_passive {pins.len()} else {0}, pins.len()),
            "Applies to all placements and channels. Hidden pins, NoConnect, power identifiers and separate library files retain their types.".into(),
            format!("Recognize Power Ports · {} · {} of {} supply symbols replaced by plain labels at their contacts (artwork and fields omitted, scope retained) · {flags} local ERC flags retained", on(options.recognize_power), if options.recognize_power {0} else {ports.len()}, ports.len()),
            format!("Use KiCad colors · {} · RGB {} on {wires} wires, {labels} labels, {} buses and {} entries",on(options.use_colors), if options.use_colors {"retained"} else {"reset to native defaults"}, buses(false), buses(true)),
            "Power symbols retain independent artwork and field colors when enabled. Turning colors off keeps transparency. External themes are omitted.".into()
        ];
        let directives = schematic
            .sheets
            .iter()
            .map(|p| p.directives.len())
            .sum::<usize>();
        if directives != 0 {
            lines.push(format!("{directives} directives and rule areas · colors {}. Check generated classes and exclusions in Properties.",if options.use_colors{"retained"}else{"reset"}));
        }
        let texts = schematic
            .sheets
            .iter()
            .map(|s| s.notes.len())
            .sum::<usize>();
        if texts > 0 {
            lines.push(format!(
                "{texts} text objects · colors {} including frames and tables. Opacity retained.",
                if options.use_colors {
                    "retained"
                } else {
                    "reset"
                }
            ));
        }
        if total > 0 {
            lines.push(format!("{total} editable drawings · RGB {} on {borders} borders and {fills} fills including hatches. Opacity retained.",if options.use_colors{"retained"}else{"reset to native defaults"}));
        }
        if options.force_passive {
            lines.push("Warning · Passive pins can suppress ERC conflicts and change driver checks. Validate the project before PCB update.".into());
        }
        if !ports.is_empty() {
            lines.push(format!("Power names · {}", ports.join(", ")));
        }
        if !pins.is_empty() {
            lines.push(format!("Eligible source pins · {}", pins.join(", ")));
        }
        self.effects = lines;
    }
}

fn eligible(pin: &eda_model::schematic::Pin) -> bool {
    !pin.hidden
        && pin.hidden_net.is_none()
        && !matches!(
            pin.electrical_type,
            ElectricalType::NoConnect | ElectricalType::Passive
        )
}

/// Always pass the original analysis, including any independent libraries.
pub fn configure_schematic(
    source: &ProjectState,
    analysis: &Conversion,
    options: SchematicOptions,
) -> Result<(ProjectState, Conversion)> {
    let mut report = analysis.clone();
    let review = report
        .schematic
        .as_mut()
        .context("No schematic in this selection")?;
    ensure!(
        review.options == SchematicOptions::default(),
        "Use the original schematic analysis"
    );
    review.options = options;
    review.describe(source);
    let mut state = source.clone();
    if options.force_passive {
        for symbol in &mut state.symbols.symbols {
            if review.definitions.contains(&symbol.id) {
                for pin in symbol.pins.iter().filter(|p| !p.hidden) {
                    if let Some(defs) = symbol.display.pin_functions.get_mut(&pin.id) {
                        for f in &mut defs.alternatives {
                            if f.electrical_type != ElectricalType::NoConnect {
                                f.electrical_type = ElectricalType::Passive;
                            }
                        }
                    }
                }
                for pin in symbol.pins.iter_mut().filter(|p| eligible(p)) {
                    pin.electrical_type = ElectricalType::Passive;
                    pin.required = true;
                }
            }
        }
    }
    let schematic = &mut state.schematic;
    if !options.recognize_power {
        for label in &mut schematic.labels {
            if !label.is_power_flag()
                && let Some(port) = label.power.take()
            {
                label.style.rotation = (360 - port.rotation) % 180;
                if let Some(art) = port.custom {
                    label.color = art
                        .symbol
                        .display
                        .fields
                        .iter()
                        .find(|f| f.key == "Value")
                        .and_then(|f| f.font.color);
                }
            }
        }
    }
    if !options.use_colors {
        for a in schematic
            .labels
            .iter_mut()
            .filter_map(|l| l.power.as_mut()?.custom.as_mut())
        {
            a.annotation_colors.fill(None);
            for fig in &mut a.figures {
                fig.line_override = false;
                fig.fill_override = false;
            }
            for g in &mut a.symbol.artwork {
                g.ink.line = None;
                g.ink.fill = None;
            }
            for f in &mut a.symbol.display.fields {
                f.font.color = None;
            }
            for t in a.symbol.display.pin_text.values_mut() {
                t.name.font.color = None;
                t.number.font.color = None;
            }
        }
        for d in schematic.sheets.iter_mut().flat_map(|p| &mut p.directives) {
            d.color = [208, 31, 39];
            match &mut d.kind {
                eda_model::directives::Kind::Blanket(b) => {
                    if let Some(fill) = &mut b.style.fill {
                        fill.color = [255; 3]
                    }
                }
                eda_model::directives::Kind::Set(p) => {
                    for f in &mut p.fields {
                        f.font.color = None
                    }
                }
            }
        }
        fn reset(t: &mut eda_model::schematic::SymbolText) {
            if let Some(d) = &mut t.sheet {
                d.color = None;
                if let Some(f) = &mut d.frame {
                    f.outline.color = [34, 58, 107];
                    if let Some(fill) = &mut f.outline.style.fill {
                        fill.color = [255, 244, 181];
                    }
                }
                if let Some(table) = &mut d.table {
                    table.separators.color = [34, 58, 107];
                    for c in &mut table.cells {
                        reset(&mut c.text);
                    }
                }
            }
        }
        for t in schematic.sheets.iter_mut().flat_map(|s| &mut s.notes) {
            reset(t);
        }
        for g in schematic.sheets.iter_mut().flat_map(|s| &mut s.graphics) {
            g.color = [34, 58, 107];
            if let Some(fill) = &mut g.style.fill {
                fill.color = if fill.style == eda_model::schematic::FillStyle::Solid {
                    [255, 244, 181]
                } else {
                    g.color
                };
            }
        }
        for sym in &mut state.symbols.symbols {
            for f in &mut sym.display.fields {
                f.font.color = None;
            }
            for pin in sym.display.pin_text.values_mut() {
                pin.number.font.color = None;
                pin.name.font.color = None;
            }
        }
        for c in &mut schematic.components {
            for f in &mut c.part_options.fields {
                f.font.color = None;
            }
        }
        for w in &mut schematic.wires {
            w.color = None;
        }
        for l in &mut schematic.labels {
            l.color = None;
        }
        for b in schematic.sheets.iter_mut().flat_map(|s| &mut s.buses) {
            b.color = None;
        }
    }
    // The compiler returns stable ordering by object ID. Keep names and
    // every physical pin and drawing identity, including pinless islands.
    let topology = |s: &ProjectState| {
        crate::connectivity::compile(s)
            .into_iter()
            .map(|n| {
                let pins: Vec<_> = n
                    .pins
                    .into_iter()
                    .map(|p| (p.component_id, p.symbol_pin_id))
                    .collect();
                (n.names, n.drawing_ids, pins)
            })
            .collect::<Vec<_>>()
    };
    ensure!(
        topology(source) == topology(&state),
        "These settings would change connections. Check differently cased supply names or retain power recognition"
    );
    eda_format::project_io::validate_project(&state)?;
    report.membership.terminals.clear();
    report
        .membership
        .terminals(&crate::channels::expanded(&state));
    Ok((state, report))
}
