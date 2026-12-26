//! Read the placed occurrences from a KiCad project before translating geometry.
use crate::library::{LibraryEntry, LibraryPart, LibrarySource, kicad, sexpr::Node};
use anyhow::{Context, Result, bail, ensure};
use eda_model::Id;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Default, Serialize)]
pub struct Inspection {
    pub input: Input,
    pub annotation_notices: BTreeMap<String, BTreeSet<PathBuf>>,
    pub sheets: Vec<SheetInstance>,
    pub symbols: BTreeMap<String, PlacedSymbol>,
    pub board: Option<Board>,
    pub diagnostics: Vec<String>,
    pub part_check: BTreeMap<Id, PartCheck>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartCheck {
    Readable { notices: Vec<String> },
    Blocked(String),
}

#[derive(Serialize)]
pub struct SheetInstance {
    pub name: String,
    pub file: PathBuf,
    pub instance_path: String,
}

#[derive(Serialize)]
pub struct PlacedSymbol {
    pub reference: String,
    pub unit: u32,
    pub style: u16,
    pub value: String,
    pub lib_id: String,
    pub embedded_symbol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub datasheet: Option<String>,
    #[serde(skip)]
    parameters: BTreeMap<String, String>,
    pub sheet_file: PathBuf,
    pub footprint: String,
    pub on_board: bool,
    pub in_bom: bool,
    pub in_pos_files: bool,
    pub dnp: bool,
    pub exclude_from_sim: bool,
}

#[derive(Serialize)]
pub struct Board {
    pub footprints: Vec<PlacedFootprint>,
    pub segments: usize,
    pub arcs: usize,
    pub vias: usize,
    pub copper_zones: usize,
    pub rule_areas: usize,
}

#[derive(Serialize)]
pub struct PlacedFootprint {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub values: BTreeSet<String>,
    pub uuid: Id,
    pub library_id: String,
    pub reference: String,
    pub schematic_path: Option<String>,
    pub board_only: bool,
    pub pads: Vec<Pad>,
}

#[derive(Serialize)]
pub struct Pad {
    pub kind: String,
    pub no_connect: bool,
    pub number: String,
    pub net: Option<String>,
}

pub(crate) mod names;
fn document(path: &Path, kind: &str) -> Result<Node> {
    document_with_notices(path, kind, &mut BTreeSet::new())
}
fn document_with_notices(path: &Path, kind: &str, notes: &mut BTreeSet<String>) -> Result<Node> {
    let data = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    batch::observe(path, data.as_bytes());
    let mut node = Node::parse(&data).with_context(|| format!("parsing {}", path.display()))?;
    ensure!(
        node.atom(0)? == kind,
        "expected {kind} in {}",
        path.display()
    );
    if kind == "kicad_pcb" {
        if node.children("setup").next().is_none()
            && let Node::List(fields) = &mut node
        {
            fields.push(Node::List(vec![Node::Atom("setup".into())]));
        }
        legacy::normalize(&mut node, notes)
            .with_context(|| format!("Check board {} and retry", path.display()))?;
        validate_net_syntax(&node)?;
        assign_groups(&mut node)?;
        names::board(&mut node).with_context(|| format!("Reading {}", path.display()))?;
    }
    Ok(node)
}

fn named_net_syntax(doc: &Node) -> bool {
    doc.scalar("version")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .is_some_and(|v| v >= 20260206)
}

// Inspect the token while quotes are available. After this check, keys in
// table-based files are IDs and keys in tableless files are literal names.
// The latter can include a numeric name, even "0". Never reinterpret an
// undeclared numeric code as a net name in a partial or damaged board.
fn validate_net_syntax(doc: &Node) -> Result<()> {
    let table = doc.children("net").next().is_some();
    let modern = named_net_syntax(doc);
    for field in doc.children("net") {
        ensure!(
            matches!(field.items().get(1), Some(Node::Atom(_))),
            "Expected numeric PCB net ID"
        );
    }
    for item in doc.items().iter().skip(1).chain(
        doc.children("footprint")
            .flat_map(|fp| fp.items().iter().skip(2)),
    ) {
        for field in item.children("net") {
            let key = field.atom(1)?;
            let quoted = matches!(field.items().get(1), Some(Node::QuotedNet(_)));
            let pad = item.atom(0)? == "pad";
            if table || (pad && field.items().len() == 3) {
                ensure!(
                    !quoted && (!pad || field.items().len() == 3),
                    "Expected a numeric PCB net ID and a name on pads"
                );
                continue;
            }
            if key.parse::<f64>().is_err() {
                continue;
            }
            let keepout = item.children("keepout").next().is_some();
            let artwork = matches!(item.atom(0)?, "gr_poly" | "fp_poly");
            if keepout || artwork {
                ensure!(
                    !quoted && key == "0",
                    "Unexpected net on keepout or graphic copper"
                );
            } else {
                ensure!(
                    modern && quoted,
                    "Ambiguous or unknown PCB net ID {key} without a net table. Save the design in modern KiCad first."
                );
            }
        }
    }
    Ok(())
}

fn property<'a>(node: &'a Node, name: &str) -> Result<&'a str> {
    let mut values = node
        .children("property")
        .filter(|p| p.atom(1).is_ok_and(|key| key.eq_ignore_ascii_case(name)));
    let value = values
        .next()
        .with_context(|| format!("missing property {name}"))?
        .atom(2)?;
    ensure!(values.next().is_none(), "Ambiguous property {name}");
    Ok(value)
}

pub(crate) fn parameters(node: &Node) -> BTreeMap<String, String> {
    node.children("property")
        .filter_map(|p| {
            let (key, value) = (p.atom(1).ok()?, p.atom(2).ok()?);
            (!matches!(key, "Reference" | "Value" | "Footprint")
                && (!matches!(value.trim(), "" | "~") || references::relevant(key)))
            .then(|| (key.into(), value.into()))
        })
        .collect()
}

pub(crate) mod legacy;
pub(crate) mod references;
pub use legacy::companions;
mod annotations;
pub use annotations::{Prior, PriorProjects};
struct Reader<'a> {
    files: legacy::Files,
    legacy: bool,
    annotations: annotations::Annotations,
    root: &'a Path,
    project: &'a str,
    loose: bool,
    documents: BTreeMap<PathBuf, Rc<Node>>,
    visiting: BTreeSet<PathBuf>,
    document_ids: BTreeSet<Id>,
    report: Inspection,
}

/// KiCad keeps the first Component Class active. Give later occurrences
/// ordinary, distinct field names before reading either metadata or artwork.
/// Other duplicate instance fields still follow the normal validation path.
fn rename_duplicate_component_classes(doc: &mut Node) {
    let Node::List(nodes) = doc else { return };
    for node in nodes
        .iter_mut()
        .filter(|n| n.atom(0).ok() == Some("symbol"))
    {
        let mut used: BTreeSet<_> = node
            .children("property")
            .filter_map(|p| p.atom(1).ok().map(str::to_owned))
            .collect();
        let Node::List(items) = node else { continue };
        let mut suffix = 0;
        for entry in items
            .iter_mut()
            .filter(|n| {
                n.atom(0).ok() == Some("property") && n.atom(1).ok() == Some("Component Class")
            })
            .skip(1)
        {
            let Node::List(row) = entry else { continue };
            loop {
                suffix += 1;
                let name = format!("Component Class_{suffix}");
                if used.insert(name.clone()) {
                    row[1] = Node::Atom(name);
                    break;
                }
            }
        }
    }
}

impl Reader<'_> {
    fn sheet(&mut self, file: &Path, name: &str, parent_path: Option<&str>) -> Result<()> {
        if self.legacy {
            legacy::inside(self.root, file)?;
        }
        let file = file
            .canonicalize()
            .with_context(|| format!("opening {}", file.display()))?;
        let relative = file
            .strip_prefix(self.root)
            .context("sheet outside the project directory")?;
        ensure!(
            self.visiting.insert(file.clone()),
            "recursive sheet {}",
            file.display()
        );
        ensure!(
            self.visiting.len() <= 64 && self.report.sheets.len() < 4096,
            "sheet hierarchy too large"
        );
        let sheet = match self.documents.get(&file) {
            Some(node) => Rc::clone(node),
            None => {
                let mut node = if self.legacy {
                    ensure!(
                        legacy::ext(&file, "sch"),
                        "Expected legacy .sch child {}",
                        file.display()
                    );
                    self.files.sheet(self.root, &file)?
                } else {
                    document(&file, "kicad_sch")?
                };
                rename_duplicate_component_classes(&mut node);
                let node = Rc::new(node);
                let id = node
                    .scalar("uuid")
                    .and_then(|raw| Ok(raw.parse::<Id>()?))
                    .with_context(|| format!("Invalid sheet UUID in {}", relative.display()))?;
                ensure!(
                    !id.is_nil() && self.document_ids.insert(id),
                    "Missing or duplicate schematic document UUID {id}"
                );
                self.documents.insert(file.clone(), Rc::clone(&node));
                node
            }
        };
        let instance = match parent_path {
            Some(path) => path.to_owned(),
            None => format!("/{}", sheet.value("uuid")?.parse::<Id>()?),
        };
        // KiCad board paths omit the root sheet UUID.
        let (_, board_prefix) = instance[1..].split_once('/').unwrap_or(("", ""));
        self.report.sheets.push(SheetInstance {
            name: name.into(),
            file: relative.to_owned(),
            instance_path: instance.clone(),
        });
        for symbol in sheet.children("symbol") {
            let id = symbol.scalar("uuid")?.parse::<Id>()?;
            ensure!(!id.is_nil(), "Invalid symbol UUID");
            let mut keys = BTreeSet::new();
            for property in symbol.children("property") {
                ensure!(
                    keys.insert(property.atom(1)?) && property.atom(2).is_ok(),
                    "Invalid or duplicate symbol parameter on {id}"
                );
            }
            let mut style = None;
            for field in ["convert", "body_style"] {
                if symbol.children(field).next().is_some() {
                    let selected = symbol
                        .scalar(field)
                        .and_then(|v| Ok(v.parse::<u16>()?))
                        .with_context(|| {
                            format!(
                                "{} {instance}/{id} · invalid {field}. Correct and rescan.",
                                relative.display()
                            )
                        })?;
                    ensure!(
                        selected > 0 && style.is_none_or(|v| v == selected),
                        "{} {instance}/{id} · conflicting or invalid body_style / convert. Correct and rescan.",
                        relative.display()
                    );
                    style = Some(selected);
                }
            }
            let source = symbol.value("lib_id")?;
            let key = if board_prefix.is_empty() {
                format!("/{id}")
            } else {
                format!("/{board_prefix}/{id}")
            };
            let (reference, unit) = if self.legacy {
                if symbol.children("legacy_ar").next().is_some() {
                    let mut found = symbol
                        .children("legacy_ar")
                        .filter(|a| a.atom(1).ok() == Some(&key));
                    let value = found.next().with_context(|| {
                        format!(
                            "Missing AR path {key} in {}. Reannotate and retry.",
                            file.display()
                        )
                    })?;
                    ensure!(found.next().is_none(), "Conflicting AR records for {key}");
                    (value.atom(2)?.to_owned(), value.atom(3)?.parse()?)
                } else {
                    ensure!(
                        !self
                            .report
                            .sheets
                            .iter()
                            .rev()
                            .skip(1)
                            .any(|s| s.file == relative),
                        "Repeated sheet {} requires AR paths for {key}",
                        file.display()
                    );
                    (
                        symbol.scalar("legacy_ref")?.to_owned(),
                        symbol.scalar("unit")?.parse()?,
                    )
                }
            } else if self.loose
                && symbol.children("instances").next().is_none()
                && parent_path.is_none()
            {
                let unit = if symbol.children("unit").next().is_some() {
                    symbol.scalar("unit")?.parse()?
                } else {
                    1
                };
                (property(symbol, "Reference")?.to_owned(), unit)
            } else {
                self.annotations.read(
                    symbol.one("instances")?,
                    self.project,
                    relative,
                    &instance,
                    id,
                    Some(key.clone()),
                )?
            };
            ensure!(!reference.trim().is_empty(), "Empty component reference");
            // Keep inspecting other symbols for the analysis log. Any diagnostic
            // blocks conversion before an inspected value can be placed.
            let mut role = |name, default| {
                schematic::flag(symbol, name, default).unwrap_or_else(|error| {
                    self.report.diagnostics.push(format!(
                        "{} {reference} unit {unit} at {key}: {error}. Set {name} to yes or no and rescan",
                        relative.display()
                    ));
                    default
                })
            };
            let embedded_symbol = symbol
                .children("lib_name")
                .next()
                .map(|p| p.atom(1))
                .transpose()?
                .unwrap_or(source);
            let exclude_default = if symbol.children("exclude_from_sim").next().is_none() {
                sheet
                    .children("lib_symbols")
                    .flat_map(|n| n.children("symbol"))
                    .find(|s| s.atom(1).ok() == Some(embedded_symbol))
                    .map(|s| schematic::flag(s, "exclude_from_sim", false))
                    .transpose()?
                    .unwrap_or_default()
            } else {
                false
            };
            let part = PlacedSymbol {
                style: style.unwrap_or(1),
                reference: reference.clone(),
                unit,
                value: property(symbol, "Value")?.into(),
                lib_id: source.into(),
                embedded_symbol: embedded_symbol.into(),
                sheet_file: relative.into(),
                parameters: parameters(symbol),
                datasheet: property(symbol, "Datasheet").ok().map(str::to_owned),
                footprint: if !keys.iter().any(|k| k.eq_ignore_ascii_case("Footprint")) {
                    String::new()
                } else {
                    property(symbol, "Footprint")?.into()
                },
                on_board: role("on_board", true),
                in_bom: role("in_bom", true),
                in_pos_files: role("in_pos_files", true),
                dnp: role("dnp", false),
                exclude_from_sim: role("exclude_from_sim", exclude_default),
            };
            ensure!(
                self.report.symbols.insert(key.clone(), part).is_none(),
                "{}: duplicate symbol path {instance}/{id}. Repair the UUID in KiCad and retry.",
                relative.display()
            );
        }
        let mut children = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut links = sheet.children("sheet").collect::<Vec<_>>();
        links.sort_by_key(|s| {
            (
                property(s, "Sheetname").unwrap_or_default().to_lowercase(),
                s.value("uuid").unwrap_or_default(),
            )
        });
        for child in links {
            let id = child.scalar("uuid")?.parse::<Id>()?;
            ensure!(
                !id.is_nil() && children.insert(id),
                "{} {instance}: Invalid or duplicate sheet link {id}. Repair the link in KiCad and retry.",
                relative.display()
            );
            ensure!(
                names.insert(property(child, "Sheetname")?.to_lowercase()),
                "{} {instance}: duplicate sibling sheet name. Rename one sheet symbol and retry.",
                relative.display()
            );
            let link = property(child, "Sheetfile")?;
            ensure!(
                !link.is_empty()
                    && !link.contains([':', char::from(92)])
                    && Path::new(link).components().all(|c| matches!(
                        c,
                        std::path::Component::Normal(_)
                            | std::path::Component::CurDir
                            | std::path::Component::ParentDir
                    )),
                "{} {instance}/{id}: Unsafe child sheet path {link}. Use a file within the project directory and retry.",
                relative.display()
            );
            if child.children("instances").next().is_some() {
                self.annotations.read(
                    child.one("instances")?,
                    self.project,
                    relative,
                    &instance,
                    id,
                    None,
                )?;
            }

            let child_file = file.parent().context("missing sheet directory")?.join(link);
            let child_name = format!(
                "{}/{}",
                name.trim_end_matches('/'),
                property(child, "Sheetname")?
            );
            let path = format!("{instance}/{id}");
            self.sheet(&child_file, &child_name, Some(&path))
                .with_context(|| format!("Check {} at {path} and retry", child_file.display()))?;
        }
        self.visiting.remove(&file);
        Ok(())
    }
}

fn board(pcb: &Node) -> Result<Board> {
    let mut nets = BTreeMap::new();
    for net in pcb.children("net") {
        ensure!(
            net.atom(1)? != "0" || net.atom(2)?.is_empty(),
            "Net 0 must have an empty name"
        );
        ensure!(
            nets.insert(net.atom(1)?, net.atom(2)?).is_none(),
            "duplicate PCB net ID"
        );
    }
    let mut footprints = Vec::new();
    for fp in pcb.children("footprint") {
        ensure!(
            fp.children("path").count() <= 1,
            "ambiguous path for PCB footprint {}. Repair the link and retry.",
            property(fp, "Reference")?
        );
        let mut pads = Vec::new();
        for pad in fp.children("pad") {
            let net = if pad.children("net").next().is_some() {
                let net = pad.one("net")?;
                // KiCad 9 uses numeric ID and name. KiCad 10 stores the name directly.
                let name = if net.items().len() == 3 {
                    let declared = if net.atom(1)? == "0" {
                        ""
                    } else {
                        nets.get(net.atom(1)?)
                            .copied()
                            .context("undeclared PCB net")?
                    };
                    ensure!(
                        declared == net.atom(2)?,
                        "pad net disagrees with PCB net table"
                    );
                    declared
                } else {
                    ensure!(net.items().len() == 2, "invalid pad net");
                    net.atom(1)?
                };
                (!name.is_empty()).then(|| name.to_owned())
            } else {
                None
            };
            pads.push(Pad {
                kind: pad.atom(2)?.into(),
                no_connect: pad
                    .scalar("pintype")
                    .is_ok_and(|s| s.split('+').any(|x| x == "no_connect")),
                number: pad.atom(1)?.into(),
                net,
            });
        }
        let values = fp
            .children("fp_text")
            .chain(fp.children("property"))
            .filter(|field| {
                field
                    .atom(1)
                    .is_ok_and(|name| name.eq_ignore_ascii_case("value"))
            })
            .map(|p| p.atom(2).map(str::to_owned))
            .collect::<Result<_>>()?;
        footprints.push(PlacedFootprint {
            values,
            // Inspect links before resolving parts. Attribute syntax belongs
            // to the per-part diagnostics so an invalid part can be identified.
            board_only: fp.children("attr").any(|attr| {
                attr.items()
                    .iter()
                    .skip(1)
                    .any(|v| matches!(v,Node::Atom(name) if name=="board_only"))
            }),
            uuid: fp.scalar("uuid")?.parse()?,
            library_id: fp.atom(1)?.into(),
            reference: property(fp, "Reference")?.into(),
            schematic_path: fp
                .children("path")
                .next()
                .map(|p| p.atom(1))
                .transpose()?
                .filter(|p| !p.is_empty())
                .map(str::to_owned),
            pads,
        });
    }
    let rule_areas = pcb
        .children("zone")
        .filter(|z| z.children("keepout").next().is_some())
        .count();
    Ok(Board {
        footprints,
        segments: pcb.children("segment").count(),
        arcs: pcb.children("arc").count(),
        vias: pcb.children("via").count(),
        copper_zones: pcb.children("zone").count() - rule_areas,
        rule_areas,
    })
}

pub mod batch;
mod settings;
mod standalone;
pub use kicad::selection::{convert_selection, convert_selection_with_prior, library_kind};
pub use standalone::Input;

mod analysis;
pub use analysis::{inspect_analysis, refusal};
pub fn inspect(project: &Path) -> Result<Inspection> {
    inspect_with_prior(project, Prior::Automatic)
}
pub fn inspect_with_prior(project: &Path, prior: Prior<'_>) -> Result<Inspection> {
    let kind = Input::detect(project)?;
    let mut source = raw_inspection(project, prior)?;
    if kind != Input::Project {
        let (_, conversion) = convert_project_with_prior(project, prior)?;
        source.report.diagnostics = conversion.notices.into_iter().collect();
    }
    Ok(source.report)
}
fn raw_inspection(project: &Path, prior: Prior<'_>) -> Result<Source> {
    let mut source = Source::open_with_prior(project, prior)?;
    for entry in source.search("")? {
        let status = match source.resolve(&entry.key) {
            Ok(part) => PartCheck::Readable {
                notices: part.notices,
            },
            Err(error) => PartCheck::Blocked(format!("{error:#}")),
        };
        source.report.part_check.insert(entry.key.parse()?, status);
    }
    Ok(source)
}

mod contacts;
pub use contacts::{Membership, portable_notice};
pub(crate) struct Source {
    packages: std::cell::RefCell<legacy::Snapshot>,
    files: legacy::Files,
    max_error_nm: Option<u32>,
    kind: Input,
    root: PathBuf,
    report: Inspection,
    sheets: BTreeMap<PathBuf, Rc<Node>>,
    footprints: BTreeMap<Id, Node>,
    embedded: Node,
}

impl Source {
    pub(crate) fn open(project: &Path) -> Result<Self> {
        Self::open_with_prior(project, Prior::Automatic)
    }
    fn open_with_prior(project: &Path, prior: Prior<'_>) -> Result<Self> {
        Self::open_selection(project, prior, &[], None)
    }
    fn open_selection(
        project: &Path,
        prior: Prior<'_>,
        libraries: &[PathBuf],
        pair: Option<&Path>,
    ) -> Result<Self> {
        let kind = Input::detect(project)?;
        ensure!(
            !legacy::old(project) || !project.symlink_metadata()?.is_symlink(),
            "Select the original legacy source instead of a link"
        );
        let project = project.canonicalize()?;
        ensure!(
            Input::detect(&project)? == kind,
            "Source link changes KiCad format"
        );
        let legacy = legacy::old(&project);
        let mut files = legacy::Files::new(&project)?;
        let kind = if let Some(board) = pair {
            let board = board.canonicalize()?;
            ensure!(
                kind == Input::Schematic
                    && Input::detect(&board)? == Input::Board
                    && board.parent() == project.parent()
                    && board.file_stem() == project.file_stem(),
                "Pair a root schematic and PCB of the same name in one folder"
            );
            files.board = board;
            Input::Project
        } else {
            kind
        };
        if legacy {
            ensure!(
                files.sheet.is_file(),
                "Missing {}. Restore the root schematic and retry.",
                files.sheet.display()
            );
            files.libraries(&project, libraries)?
        }
        let mut max_error_nm = None;
        if kind == Input::Project {
            let settings: serde_json::Value = settings::read(&project)?;
            if let Some(max) = settings.pointer("/board/design_settings/rules/max_error") {
                let mm = max.as_f64().context("Check KiCad max_error in mm")?;
                ensure!((0.000001..=1.).contains(&mm), "Check KiCad max_error in mm");
                max_error_nm = Some((mm * 1e6).round() as u32);
            }
            ensure!(settings.is_object(), "invalid KiCad project settings");
        }
        let mut reader = Reader {
            files,
            legacy,
            annotations: Default::default(),
            loose: kind == Input::Schematic,
            root: project.parent().context("missing project directory")?,
            project: project
                .file_stem()
                .and_then(|s| s.to_str())
                .context("invalid project name")?,
            documents: BTreeMap::new(),
            visiting: BTreeSet::new(),
            document_ids: BTreeSet::new(),
            report: Inspection {
                input: kind,
                ..Default::default()
            },
        };
        if kind != Input::Board {
            reader.sheet(&reader.files.sheet.clone(), "/", None)?;
        }
        let report = &mut reader.report;
        let board_path = reader.files.board.clone();
        let pcb_node = if kind != Input::Schematic && board_path.try_exists()? {
            if legacy {
                reader.files.snapshot.capture(&board_path)?;
            }
            let mut notes = BTreeSet::new();
            let node = document_with_notices(&board_path, "kicad_pcb", &mut notes)?;
            if legacy {
                reader.files.snapshot.capture_models(&node, reader.root)?;
                for note in notes {
                    report
                        .annotation_notices
                        .entry(note)
                        .or_default()
                        .insert(board_path.strip_prefix(reader.root)?.to_owned());
                }
            }
            Some(node)
        } else {
            None
        };
        if kind == Input::Project && !legacy {
            for note in contacts::exclusions(&settings::read(&project)?, pcb_node.as_ref())? {
                report
                    .annotation_notices
                    .entry(note)
                    .or_default()
                    .insert(PathBuf::from(project.file_name().unwrap()));
            }
        }
        let mut pcb = pcb_node.as_ref().map(board).transpose()?;
        if let (Some(root), Some(board)) = (report.sheets.first(), pcb.as_mut()) {
            for fp in &mut board.footprints {
                if fp.board_only
                    && let Some(path) = &fp.schematic_path
                {
                    bail!(
                        "{} · board_only conflicts with schematic path {path}. Reconcile the footprint attribute and link before importing.",
                        fp.reference
                    );
                }
                if let Some(path) = &mut fp.schematic_path
                    && let Some(short) = path.strip_prefix(&root.instance_path)
                    && short.starts_with('/')
                    && report.symbols.contains_key(short)
                {
                    ensure!(
                        !report.symbols.contains_key(path),
                        "Ambiguous rooted PCB path {path}"
                    );
                    *path = short.into();
                }
            }
        }
        reader
            .annotations
            .resolve(report, prior, &project, &reader.documents, pcb.as_ref())?;
        for symbol in report.symbols.values_mut() {
            symbol.on_board &= !symbol.reference.starts_with('#');
        }
        if legacy {
            for note in &reader.files.notes {
                report
                    .annotation_notices
                    .entry(note.clone())
                    .or_default()
                    .insert(PathBuf::from(project.file_name().unwrap()));
            }
            legacy::merge_units(report)?;
        }
        if legacy || !report.annotation_notices.is_empty() {
            let mut packages = BTreeMap::new();
            let mut units = BTreeSet::new();
            for (key, s) in &report.symbols {
                if s.reference.starts_with('#') {
                    continue;
                }
                let name = s.reference.to_lowercase();
                ensure!(
                    units.insert((name.clone(), s.unit))
                        && packages.insert(name, s).is_none_or(|other| other.reference
                            == s.reference
                            && other.lib_id == s.lib_id
                            && other.value == s.value
                            && other.footprint == s.footprint
                            && other.parameters == s.parameters
                            && other.on_board == s.on_board),
                    "{} {}{key}: conflicting package {} unit {}. Check annotations in KiCad and retry.",
                    s.sheet_file.display(),
                    report.sheets[0].instance_path,
                    s.reference,
                    s.unit
                );
            }
        }
        if let Some(pcb) = pcb {
            let ids: BTreeSet<_> = pcb.footprints.iter().map(|f| f.uuid).collect();
            ensure!(
                ids.len() == pcb.footprints.len(),
                "duplicate placed footprint UUID"
            );
            let mut linked = BTreeSet::new();
            let mut linked_refs = BTreeSet::new();
            for fp in &pcb.footprints {
                let Some(path) = &fp.schematic_path else {
                    continue;
                };
                match report.symbols.get(path) {
                    None => report.diagnostics.push(format!(
                        "Footprint {} has unresolved schematic path {path}",
                        fp.reference
                    )),
                    Some(s) => {
                        if !s.on_board {
                            report.diagnostics.push(format!("{} {} at {path}: excluded from PCB but a linked footprint remains. Reconcile on_board and the PCB link before importing.",s.sheet_file.display(),s.reference));
                        }
                        if !linked.insert(path) {
                            bail!("multiple footprints link to {path}");
                        }
                        if fp.reference != s.reference {
                            report.diagnostics.push(format!(
                                "Footprint {} links to schematic {} at {path}",
                                fp.reference, s.reference
                            ));
                        }
                        for value in &fp.values {
                            if value != &s.value && !matches!(value.as_str(), "%V" | "${VALUE}") {
                                let board_file = board_path.strip_prefix(reader.root)?;
                                let note = format!(
                                    "{} · Value disagreement. {} has {:?} and {} has {:?}. The schematic controls the component value. Review the PCB legend and assembly before release.",
                                    fp.reference,
                                    s.sheet_file.display(),
                                    s.value,
                                    board_file.display(),
                                    value
                                );
                                report
                                    .annotation_notices
                                    .entry(note)
                                    .or_default()
                                    .extend([s.sheet_file.clone(), board_file.to_owned()]);
                            }
                        }
                        linked_refs.insert(s.reference.as_str());
                    }
                }
            }
            // A multi-unit package has one footprint for several placed symbols.
            let missing: BTreeSet<_> = report
                .symbols
                .values()
                .filter(|s| s.on_board && !linked_refs.contains(s.reference.as_str()))
                .map(|s| &s.reference)
                .collect();
            report.diagnostics.extend(
                missing
                    .into_iter()
                    .map(|r| format!("No linked board footprint for {r}")),
            );
            report.board = Some(pcb);
        }
        let mut footprints = BTreeMap::new();
        let version = pcb_node
            .as_ref()
            .and_then(|n| n.value("version").ok())
            .and_then(|v| v.parse::<u32>().ok());
        let mut embedded = Vec::new();
        if let Some(Node::List(mut items)) = pcb_node {
            items.retain_mut(|n| {
                if n.atom(0).ok() == Some("embedded_files") {
                    embedded.push(std::mem::replace(n, Node::List(vec![])));
                    false
                } else {
                    true
                }
            });
            for mut fp in items
                .into_iter()
                .filter(|n| n.atom(0).ok() == Some("footprint"))
            {
                // Embedded footprints follow the board format, even if copied from older libraries.
                if let Node::List(fields) = &mut fp {
                    fields.retain(|f| f.atom(0).ok() != Some("version"));
                    if let Some(v) = version {
                        fields.push(Node::List(vec![
                            Node::Atom("version".into()),
                            Node::Atom(v.to_string()),
                        ]));
                    }
                }
                footprints.insert(fp.value("uuid")?.parse()?, fp);
            }
        }
        let sheets = reader
            .documents
            .into_iter()
            .map(|(p, n)| Ok((p.strip_prefix(reader.root)?.to_owned(), n)))
            .collect::<Result<_>>()?;
        Ok(Self {
            files: reader.files,
            packages: Default::default(),
            max_error_nm,
            kind,
            root: reader.root.to_owned(),
            report: reader.report,
            sheets,
            embedded: Node::List(embedded),
            footprints,
        })
    }
}

fn hardware(fp: &Node) -> Result<eda_model::pcb::Hardware> {
    let flags = kicad::footprint_attrs(fp)?;
    Ok(eda_model::pcb::Hardware {
        exclude_from_bom: flags.contains("exclude_from_bom"),
        exclude_from_pos_files: flags.contains("exclude_from_pos_files"),
        dnp: flags.contains("dnp"),
    })
}

fn validate_hole(instance: &Node, placed: &Node, symbol: &PlacedSymbol) -> Result<()> {
    ensure!(
        symbol.on_board && symbol.unit == 1 && instance.children("pin").next().is_none(),
        "expected a pinless on-board single unit"
    );
    let mut references = placed
        .children("property")
        .filter(|p| p.atom(1).ok() == Some("Reference"));
    let reference = references.next().context("Missing board reference")?;
    ensure!(references.next().is_none(), "ambiguous board reference");
    reference.scalar("layer")?;
    if reference.children("hide").next().is_some() {
        ensure!(
            matches!(reference.scalar("hide")?, "yes" | "no"),
            "invalid board reference visibility"
        );
    }
    if placed.children("locked").next().is_some() {
        placed.scalar("locked")?;
    }
    placed.scalar("path")?;
    placed.scalar("layer")?;
    hardware(placed)?;
    ensure!(
        placed
            .children("pad")
            .all(|p| matches!(p.atom(2), Ok("np_thru_hole" | "thru_hole"))
                && layout::pad_key(p).is_none()
                && p.children("pinfunction").next().is_none()
                && p.children("pintype").next().is_none()),
        "only non-electrical round holes are supported. Remove pad nets and pin claims or supply a matching electrical symbol and retry"
    );
    layout::copper_locked(placed)?;
    let at = placed.one("at")?;
    ensure!(
        matches!(at.items().len(), 3 | 4),
        "invalid footprint location"
    );
    layout::xy(at)?;
    if at.items().len() == 4 {
        layout::angle(at.atom(3)?)?;
    }
    schematic::symbol_transform(instance)?;
    Ok(())
}

impl LibrarySource for Source {
    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>> {
        let Some(board) = &self.report.board else {
            return Ok(Vec::new());
        };
        let query = query.to_lowercase();
        let mut entries = Vec::new();
        for fp in &board.footprints {
            if let Some(symbol) = fp
                .schematic_path
                .as_ref()
                .and_then(|p| self.report.symbols.get(p))
            {
                let name = format!(
                    "{} · {} · {} · {}",
                    symbol.reference, symbol.value, symbol.embedded_symbol, fp.library_id
                );
                if name.to_lowercase().contains(&query) {
                    entries.push(LibraryEntry {
                        key: fp.uuid.to_string(),
                        name,
                    });
                }
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn resolve(&self, key: &str) -> Result<LibraryPart> {
        self.resolve_with_review(key, &mut Default::default())
    }
    fn resolve_with_review(
        &self,
        key: &str,
        review: &mut crate::simulation::spice::SourceReview,
    ) -> Result<LibraryPart> {
        let id: Id = key.parse()?;
        let board = self.report.board.as_ref().context("Project has no PCB")?;
        let fp = board
            .footprints
            .iter()
            .find(|f| f.uuid == id)
            .context("Unknown placed footprint")?;
        let symbol = fp
            .schematic_path
            .as_ref()
            .and_then(|p| self.report.symbols.get(p))
            .context("No linked schematic symbol")?;
        ensure!(
            fp.reference == symbol.reference,
            "Footprint links to a different designator"
        );
        let embedded = self.sheets[&symbol.sheet_file].one("lib_symbols")?;
        let mut definitions = embedded
            .children("symbol")
            .filter(|s| s.atom(1).ok() == Some(&symbol.embedded_symbol));
        let definition = definitions
            .next()
            .context("Missing embedded symbol definition")?;
        ensure!(
            definitions.next().is_none(),
            "Ambiguous embedded symbol definition {}",
            symbol.embedded_symbol
        );
        let placed = self
            .footprints
            .get(&id)
            .context("missing board footprint")?;
        let model = kicad::local_models(placed, Some(&self.embedded), &self.root)?;
        let mut part = kicad::placed_part(definition, placed, key, model)
            .with_context(|| format!("{} · PCB model {}", fp.reference, fp.library_id))?;
        let missing = &part.footprint.details.unplaced_terminals;
        if !missing.is_empty() {
            self.confirm_package(symbol,placed, &part.footprint).with_context(||format!("{} · unmatched symbol pin {}: no electrical pad with that number in {}. Check the source symbol and pad numbers, correct the mapping and retry or open the standalone schematic.",fp.reference,missing.join(", "),fp.library_id))?;
            for number in missing {
                part.notices.push(format!("{}.{number} · Unmapped terminal in {}. Both local package and PCB omit the pad. Correct the footprint or pin mapping and revalidate before manufacture.",fp.reference,fp.library_id));
            }
        }
        if let Some(error) = self.max_error_nm {
            for p in part
                .footprint
                .pads
                .iter_mut()
                .filter(|p| p.custom.is_some())
            {
                p.frame.max_error_nm = Some(error);
            }
            crate::custom_land::validate(&part.footprint)
                .with_context(|| format!("Check {} custom pad geometry", fp.reference))?;
        }
        if fp.library_id != symbol.footprint {
            part.notices.push(format!("{} · Schematic hint {:?} differs from PCB {:?}. Retained linked PCB geometry by source path. Original library not validated.",fp.reference,symbol.footprint,fp.library_id));
        }
        if part.footprint.details.mounting_hole {
            let path = placed.value("path")?;
            let uuid: Id = path
                .rsplit('/')
                .next()
                .context("Missing symbol UUID")?
                .parse()?;
            let instance = self.sheets[&symbol.sheet_file]
                .children("symbol")
                .find(|n| n.value("uuid").ok().and_then(|s| s.parse::<Id>().ok()) == Some(uuid))
                .context("Missing linked hole symbol")?;
            validate_hole(instance, placed, symbol)
                .with_context(|| format!("Mounting hole {}", fp.reference))?;
            let b = hardware(placed)?;
            part.notices.push(format!("{} · Linked pinless hardware. Schematic BOM {}, Not Fitted {}, positions {}, simulation excluded {}. PCB BOM {}, Not Fitted {}, positions {}. No simulation terminals. Purchasing follows schematic, placement follows PCB.",fp.reference,symbol.in_bom,symbol.dnp,symbol.in_pos_files,symbol.exclude_from_sim,!b.exclude_from_bom,b.dnp,!b.exclude_from_pos_files));
        }
        let mut keys = BTreeSet::new();
        for field in placed.children("property") {
            let key = field.atom(1)?;
            ensure!(
                keys.insert(key) && field.atom(2).is_ok(),
                "{}: invalid or duplicate footprint parameter {key}",
                fp.reference
            );
        }
        let mut fields = parameters(placed);
        references::overlay(
            &mut fields,
            parameters(definition)
                .into_iter()
                .filter(|(k, _)| references::relevant(k))
                .collect(),
        );
        references::overlay(&mut fields, symbol.parameters.clone());
        let mut units = vec![part.symbol];
        units.append(&mut part.other_units);
        part.notices
            .retain(|n| !n.starts_with("Simulation model skipped"));
        part.notices.extend(
            self.scope(symbol, definition)
                .attach(&mut units, fields, review)?,
        );
        part.symbol = units.remove(0);
        part.other_units = units;
        if part.footprint.details.mounting_hole
            && part.symbol.import.as_ref().is_some_and(|o| {
                o.parameters
                    .keys()
                    .any(|k| references::relevant(k) && k != "Datasheet")
            })
        {
            part.notices.push(format!("{} · Electrical model cannot run without terminals. Restore the pins or remove the model.",fp.reference));
        }
        for note in &mut part.notices {
            if note.contains("source unit metadata")
                || note.starts_with("Body #")
                || note.starts_with("STEP ")
                || note.starts_with("Embedded STEP ")
                || note.starts_with("Model reference outside")
            {
                *note = format!("{} · {note}", fp.reference);
            }
        }
        // Each paired definition belongs to a particular physical device. Its
        // value can differ from both the library name and the source default.
        part.symbol.display.placement_value = Some(symbol.value.clone());
        // Placed overrides belong to the device, independent of its display.
        for unit in &mut part.other_units {
            unit.display.placement_value = Some(symbol.value.clone());
        }
        Ok(part)
    }
}

pub(crate) mod models;
mod schematic;
pub use schematic::{Conversion, convert_schematic, convert_schematic_with_prior};

/// Transfer positive copper into a routed, origin-normalized board copy.
pub fn import_pours(state: &mut eda_model::ProjectState, path: &Path) -> Result<()> {
    import_pours_with_notices(state, path).map(drop)
}
pub fn import_pours_with_notices(
    state: &mut eda_model::ProjectState,
    path: &Path,
) -> Result<BTreeSet<String>> {
    ensure!(
        Input::detect(path)? == Input::Project,
        "Overlay requires a .kicad_pro project"
    );
    let pcb = document(&path.with_extension("kicad_pcb"), "kicad_pcb")?;
    read_pours(state, path, &pcb, None).map(|(notes, _)| notes)
}
fn internal_gap(rule: &Node) -> Option<(&str, eda_model::Microns)> {
    if rule.items().len() != 4 {
        return None;
    }
    let cond = rule.scalar("condition").ok()?;
    let name = cond.split('\'').nth(1)?;
    if cond != format!("A.memberOfFootprint('{name}') && B.memberOfFootprint('{name}')")
        || rule.children("layer").next().is_some()
        || rule.children("severity").next().is_some()
    {
        return None;
    }
    let c = rule.one("constraint").ok()?;
    if c.items().len() != 3 || c.atom(1).ok()? != "clearance" {
        return None;
    }
    let raw = c.scalar("min").ok()?;
    let gap = eda_model::Microns::parse(raw, "")?;
    (gap <= eda_model::Microns::MAX).then_some((name, gap))
}

fn read_pours(
    state: &mut eda_model::ProjectState,
    path: &Path,
    pcb: &Node,
    source: Option<(&BTreeMap<String, Id>, &mut Conversion)>,
) -> Result<(BTreeSet<String>, zones::Saved)> {
    use eda_model::pcb::BoardRules;
    let overlay = source.is_none();
    let loose = source.as_ref().is_some_and(|(_, report)| {
        report.input == Input::Board || Input::detect(path).ok() == Some(Input::Schematic)
    });
    let inline = !overlay && (legacy::ext(path, "pro") || legacy::pcb_rules(pcb));
    let mut inline_notes = BTreeSet::new();
    let mut profile_eligible = true;
    let project: serde_json::Value = if inline {
        ensure!(
            loose || legacy::old(path),
            "Both modern project settings and legacy PCB rules are present. Reconcile the file generations before import."
        );
        legacy::policy(pcb, &mut inline_notes).with_context(|| {
            format!(
                "Check inline PCB setup and net classes in {} and retry",
                path.display()
            )
        })?
    } else if loose {
        serde_json::Value::Null
    } else {
        let mut project = settings::read(path)?;
        if !overlay {
            let rules = &project["board"]["design_settings"]["rules"];
            profile_eligible = [
                "min_track_width",
                "min_clearance",
                "min_through_hole_diameter",
                "min_via_annular_width",
            ]
            .iter()
            .all(|key| rules.get(*key).is_some());
            settings::complete_board_settings(&mut project, &mut inline_notes)?;
        }
        project
    };
    let (left, bottom) = board_origin(state, pcb)?;
    ensure!(
        state.pcb.board.pours.polygons.is_empty(),
        "Destination already contains polygons"
    );
    let rules = &project["board"]["design_settings"]["rules"];
    let read_limit = |key: &str| -> Result<Option<eda_model::Microns>> {
        if !overlay && rules[key].is_null() {
            Ok(None)
        } else {
            policy::json_dimension(&rules[key]).map(Some)
        }
    };
    let mut minima = eda_model::pcb::Minima {
        width: read_limit("min_track_width")?,
        clearance: read_limit("min_clearance")?,
        edge: read_limit("min_copper_edge_clearance")?,
        hole: read_limit("min_hole_clearance")?,
        ..Default::default()
    };
    let default = if loose && !inline {
        None
    } else {
        Some(
            project["net_settings"]["classes"]
                .as_array()
                .context("no net classes")?
                .iter()
                .find(|c| c["name"] == "Default")
                .context("no Default net class")?,
        )
    };
    let mut internal = BTreeMap::new();
    let dru = path.with_extension("kicad_dru");
    let doc = if !loose && !legacy::old(path) && dru.exists() {
        let text = fs::read_to_string(&dru)?;
        batch::observe(&dru, text.as_bytes());
        let text = text
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        Node::parse(&format!("(rules {text}\n)"))?
    } else {
        Node::List(vec![])
    };
    if overlay {
        zones::validate_policy(&project["net_settings"], &doc)?;
        zones::validate_inline_rules(pcb)?;
    }
    for rule in doc.children("rule") {
        if let Some((name, gap)) = internal_gap(rule)
            && let Some(part) = state.pcb.components.iter().find(|p| p.designator == name)
        {
            if overlay {
                ensure!(
                    state
                        .pcb
                        .components
                        .iter()
                        .filter(|p| p.designator == name)
                        .count()
                        == 1
                        && !internal.contains_key(&part.id),
                    "Ambiguous footprint rule for {name}"
                );
            }
            let floor = gap.max(minima.clearance.unwrap_or_default());
            minima.internal.insert(part.id, floor);
            internal.insert(part.id, floor.native());
        } else if overlay {
            bail!(
                "Unsupported or unmatched custom rule {}. Use full project import and review constraints",
                rule.atom(1)?
            );
        }
    }
    let mut plan = eda_model::pcb::PourPlan {
        imported_rules: if loose && !inline {
            None
        } else {
            if overlay {
                let class =
                    policy::json_dimension(&default.context("no Default net class")?["clearance"])?;
                minima.clearance = minima.clearance.max(Some(class));
            }
            Some(BoardRules {
                internal,
                clearance: minima.clearance.unwrap_or_default().native(),
                edge: minima.edge.unwrap_or_default().native(),
                hole: minima.hole.unwrap_or_default().native(),
                min_track: minima.width.unwrap_or_default().native(),
                minima: Some(minima),
            })
        },
        polygons: vec![],
    };
    let mut objects = zones::Objects {
        implicit_no_net: !overlay && named_net_syntax(pcb),
        // Validated in Source::open. A loose PCB cannot read a sibling project.
        max_error_nm: rules["max_error"]
            .as_f64()
            .map(|mm| (mm * 1e6).round() as u32),
        overlay,
        ..Default::default()
    };
    let mut zone_notes = BTreeSet::new();
    if loose && !inline && pcb.children("zone").next().is_some() {
        zone_notes.insert("Standalone PCB · Partial rules. Explicit positive zone clearance controls refill where no project clearance is supplied. Native DRC still checks its fallback. Import the project to verify clearance classes.".into());
    }
    let mut existing = BTreeMap::new();
    if source.is_none() {
        existing.extend(state.pcb.nets.iter().map(|n| (n.name.clone(), n.id)));
    }
    let names = source.as_ref().map_or(&existing, |(names, _)| *names);
    let mut table = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for n in pcb.children("net") {
        let (key, name) = (n.atom(1)?, n.atom(2)?);
        let previous = table.insert(key, name);
        if overlay {
            let id = key.parse::<u32>().context("Invalid KiCad net ID")?;
            ensure!(
                n.items().len() == 3 && id.to_string() == key && previous.is_none(),
                "Ambiguous KiCad net ID {key}"
            );
            if id == 0 {
                ensure!(name.is_empty(), "Nonempty name for unconnected net");
            } else {
                ensure!(
                    !name.trim().is_empty() && seen.insert(name),
                    "Missing or duplicate KiCad net name"
                );
            }
        }
    }
    if overlay {
        ensure!(
            existing.len() == state.pcb.nets.len() && existing.keys().all(|n| !n.trim().is_empty()),
            "Missing or duplicate native net name"
        );
        zone_notes.insert("Regenerated zones on existing routing by net name and board extents. Verify alignment, pad overrides, contacts and island removal. This overlay uses native dead copper removal even on wholly floating zones. Cached fills, routing preferences and placement rules do not transfer.".into());
    }
    for z in pcb.children("zone") {
        if overlay {
            zones::validate_overlay(z)?;
            if z.children("keepout").next().is_none()
                && z.children("net").next().is_none()
                && !table.is_empty()
            {
                ensure!(
                    seen.contains(z.scalar("net_name")?),
                    "Zone name missing from source net table"
                );
            }
        }
        zones::read(
            z,
            (left, bottom),
            &state.pcb.board,
            (names, &table),
            &mut plan,
            &mut objects,
            &mut zone_notes,
        )?;
    }
    let zones::Objects {
        keepouts,
        drops,
        cache,
        ..
    } = objects;
    ensure!(
        plan.valid(&state.pcb.nets)
            && (!overlay || !plan.polygons.is_empty() || !keepouts.is_empty()),
        "Invalid or missing polygons"
    );
    if overlay {
        ensure!(
            !keepouts.iter().any(|k| state
                .pcb
                .board
                .primitives
                .iter()
                .any(|p| p.keepout() && p.face == k.face && p.points == k.points)),
            "Destination already contains this rule area"
        );
    }
    ensure!(
        !overlay || drops.is_empty(),
        "Use full project import for teardrop copper"
    );
    crate::teardrops::attach(state, drops, &mut zone_notes);
    state.pcb.board.primitives.extend(keepouts);
    state.pcb.board.pours = plan;
    if let Some((_, report)) = source {
        if let Some(spacing) = rules.get("min_hole_to_hole").filter(|v| !v.is_null()) {
            let gap = policy::json_dimension(spacing)
                .context("Invalid minimum hole spacing")?
                .mm();
            // Replace the empty-project default in both copies so the next ECO is empty.
            for constraints in [
                &mut state.manifest.constraints,
                &mut state.pcb.applied_constraints,
            ] {
                let rule = constraints
                    .iter_mut()
                    .find(|c| c.scope_kind == "project" && c.rule_id == "DRC_HOLE_CLEARANCE")
                    .context("Missing project hole clearance")?;
                rule.value = gap.to_string();
                rule.unit = "mm".into();
            }
        }
        layers::inspect_rules(&doc, &mut report.layers);
        let mut project_notes = inline_notes;
        let mut rule_notes = BTreeSet::new();
        if !loose || inline {
            policy::read(
                &mut state.pcb,
                &project,
                &doc,
                names,
                &mut project_notes,
                &mut rule_notes,
                profile_eligible,
            )?;
        }
        // Native policy review and conversion history share the same
        // source evidence. Never add a second warning for a policy copy.
        state.pcb.board.routing.import_notes.extend(
            report
                .notices
                .iter()
                .filter(|note| note.starts_with("Source DRC exclusion "))
                .cloned(),
        );
        let filename = Path::new(path.file_name().context("Missing project name")?);
        for (extension, notes) in [
            ("kicad_pcb", std::mem::take(&mut zone_notes)),
            ("kicad_pro", project_notes),
            ("kicad_dru", rule_notes),
        ] {
            for note in notes {
                report
                    .notice_sources
                    .entry(note.clone())
                    .or_default()
                    .insert(if extension == "kicad_pcb" || inline {
                        report
                            .board_path
                            .clone()
                            .unwrap_or_else(|| filename.to_owned())
                    } else {
                        filename.with_extension(extension)
                    });
                report.notices.insert(note);
            }
        }
    }
    Ok((zone_notes, cache))
}

fn board_origin(state: &eda_model::ProjectState, pcb: &Node) -> Result<(f64, f64)> {
    let mm = |v: f64| (v / 0.00000254).round() as i64;
    if pcb
        .children("gr_arc")
        .any(|n| n.value("layer").ok() == Some("Edge.Cuts"))
    {
        let (origin, outline, profiles, _) = edges::outline(pcb)?;
        ensure!(
            profiles.iter().all(|hole| state
                .pcb
                .board
                .primitives
                .iter()
                .any(|p| p.kind == hole.kind && p.path() == hole.path())),
            "Use full project conversion for internal edge profiles"
        );
        ensure!(
            outline == state.pcb.board.outline,
            "Curved board overlay requires the same imported outline. Use full project conversion"
        );
        return Ok((
            origin.x as f64 * 0.00000254,
            -(origin.y as f64) * 0.00000254,
        ));
    }
    let mut bbox = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for edge in pcb
        .items()
        .iter()
        .filter(|e| matches!(e.atom(0), Ok("gr_line" | "gr_rect")))
        .filter(|e| e.value("layer").ok() == Some("Edge.Cuts"))
    {
        for tag in ["start", "end"] {
            let a = edge.one(tag)?;
            ensure!(a.items().len() == 3, "Invalid edge coordinates");
            layout::xy(a)?;
            let x = a.atom(1)?.parse()?;
            let y = a.atom(2)?.parse()?;
            bbox = [
                bbox[0].min(x),
                bbox[1].min(y),
                bbox[2].max(x),
                bbox[3].max(y),
            ];
        }
    }
    let [left, top, right, bottom] = bbox;
    let board = &state.pcb.board;
    ensure!(
        left.is_finite()
            && board.outline.iter().map(|p| p.x).min() == Some(0)
            && board.outline.iter().map(|p| p.y).min() == Some(0)
            && board
                .outline
                .iter()
                .map(|p| p.x)
                .max()
                .is_some_and(|v| v.abs_diff(mm(right - left)) <= 2)
            && board
                .outline
                .iter()
                .map(|p| p.y)
                .max()
                .is_some_and(|v| v.abs_diff(mm(bottom - top)) <= 2),
        "Board extents differ or missing straight Edge.Cuts"
    );
    Ok((left, bottom))
}

/// Apply source-wide defaults to an already routed board, including replacement
/// vias. Only match standalone round hole footprints by center and diameter.
pub fn import_masks(state: &mut eda_model::ProjectState, path: &Path) -> Result<()> {
    ensure!(
        Input::detect(path)? == Input::Project,
        "Overlay requires a .kicad_pro project"
    );
    let pcb = document(&path.with_extension("kicad_pcb"), "kicad_pcb")?;
    read_masks(state, &pcb, true)
}
fn zero_margin(node: &Node, key: &str) -> Result<()> {
    if node.children(key).next().is_some() {
        ensure!(
            node.scalar(key)?.parse::<f64>()? == 0.,
            "Nonzero {key} requires manual review"
        );
    }
    Ok(())
}

fn hole_position(node: &Node) -> Result<(f64, f64)> {
    let at = node.one("at")?;
    ensure!(matches!(at.items().len(), 3 | 4), "Invalid hole position");
    if at.items().len() == 4 {
        ensure!(
            at.atom(3)?.parse::<f64>()?.is_finite(),
            "Invalid hole angle"
        );
    }
    layout::xy(at)?;
    Ok((at.atom(1)?.parse()?, at.atom(2)?.parse()?))
}

fn read_masks(state: &mut eda_model::ProjectState, pcb: &Node, overlay: bool) -> Result<()> {
    let (left, bottom) = board_origin(state, pcb)?;
    let setup = pcb.one("setup")?;
    let (tent, _) = kicad::protection::setup(setup)?;
    let key = "allow_soldermask_bridges_in_footprints";
    if !overlay && setup.children(key).next().is_some() {
        state.pcb.board.allow_soldermask_bridges_in_footprints = match setup.scalar(key)? {
            "yes" => true,
            "no" => false,
            _ => bail!("Check setup {key}. Use yes or no"),
        };
    }
    if overlay {
        // Q05 transfers only a board-wide mask and registered holes. Never
        // infer individual via identities from array order.
        setup.one("tenting")?;
        ensure!(
            pcb.children("via")
                .all(|v| v.children("tenting").next().is_none()),
            "Per-via tenting overrides require manual review"
        );
        for owner in std::iter::once(setup).chain(pcb.children("via")) {
            ensure!(
                ["covering", "plugging", "capping", "filling"]
                    .iter()
                    .all(|key| owner.children(key).next().is_none()),
                "This mask-only overlay cannot transfer via fabrication processes"
            );
        }
        ensure!(
            pcb.children("footprint")
                .flat_map(|fp| fp.children("pad"))
                .all(|pad| pad.children("tenting").next().is_none()
                    && pad.children("padstack").next().is_none()),
            "This mask-only overlay cannot transfer pad tenting"
        );
    }
    if overlay {
        zero_margin(setup, "pad_to_mask_clearance")?;
    } else if setup.children("pad_to_mask_clearance").next().is_some() {
        let value = setup.scalar("pad_to_mask_clearance")?;
        let expansion = eda_model::units::parse_length(value, eda_model::Unit::Millimeter)
            .context("Check setup pad_to_mask_clearance in mm")?;
        ensure!(
            expansion.unsigned_abs() <= 100_000_000,
            "Check mask expansion range"
        );
        if expansion != 0 {
            for rule_id in ["MASK_EXPANSION_TOP", "MASK_EXPANSION_BOTTOM"] {
                for rules in [
                    &mut state.manifest.constraints,
                    &mut state.pcb.applied_constraints,
                ] {
                    rules.retain(|r| r.rule_id != rule_id || r.scope_kind != "project");
                    rules.push(eda_model::project::Constraint {
                        id: Id::new_v4(),
                        rule_id: rule_id.into(),
                        scope_kind: "project".into(),
                        scope_id: state.manifest.id,
                        value: value.to_owned(),
                        unit: "mm".into(),
                    });
                }
            }
        }
    }
    use layout::mm;
    let mut faces = BTreeMap::new();
    for fp in pcb.children("footprint") {
        let Ok(pad) = fp.one("pad") else { continue };
        if pad.atom(2)? != "np_thru_hole" || pad.atom(3)? != "circle" {
            continue;
        }
        let (px, py) = hole_position(fp)?;
        if hole_position(pad)? != (0., 0.) {
            continue;
        }
        let x = mm(px - left)?;
        let y = mm(bottom - py)?;
        let drill = pad.scalar("drill")?.parse::<f64>()?;
        let dia = mm(drill)?;
        ensure!(dia > 0, "Invalid mounting hole diameter");
        let mut matching = state.pcb.board.mounting_holes.iter().filter(|h| {
            h.position.x.abs_diff(x) <= 2
                && h.position.y.abs_diff(y) <= 2
                && h.diameter.abs_diff(dia) <= 2
        });
        let Some(hole) = matching.next() else {
            continue;
        };
        ensure!(matching.next().is_none(), "Ambiguous mounting hole");
        let size = pad.one("size")?;
        ensure!(
            size.items().len() == 3
                && size.atom(1)?.parse::<f64>()? == drill
                && size.atom(2)?.parse::<f64>()? == drill,
            "Custom hole mask dimensions require manual review"
        );
        for node in [pad, fp] {
            zero_margin(node, "solder_mask_margin")?;
        }
        let layers = pad.one("layers")?;
        ensure!(layers.items().len() > 1, "Missing mounting hole layers");
        let mut mask = [false; 2];
        for i in 1..layers.items().len() {
            match layers.atom(i)? {
                "*.Mask" if mask == [false; 2] => mask = [true; 2],
                "F.Mask" if !mask[0] => mask[0] = true,
                "B.Mask" if !mask[1] => mask[1] = true,
                "*.Cu" | "F.Cu" | "B.Cu" => (),
                name => bail!("Unsupported or duplicate mounting hole layer {name}"),
            }
        }
        ensure!(
            faces.insert(hole.id, mask).is_none(),
            "Duplicate source hole"
        );
    }
    ensure!(
        faces.len() == state.pcb.board.mounting_holes.len(),
        "Could not match every native mounting hole to a standalone round KiCad hole"
    );
    for h in &mut state.pcb.board.mounting_holes {
        h.mask_open = faces[&h.id];
    }
    state.pcb.board.via_tenting = tent;
    if overlay {
        for via in &mut state.pcb.vias {
            via.tented = tent;
            via.protection.inherit_tenting = [true; 2];
        }
    }
    state.pcb.revision += 1;
    Ok(())
}

mod drawings;
pub(crate) mod edges;
mod layers;
mod options;
pub use options::{SchematicOptions, SchematicReview, configure_schematic};
mod layout;
pub(crate) mod marks;
mod process;
pub use layers::{LayerMapping, MappingRow, remap_layers};
mod policy;
mod probes;
pub use probes::PcbOptions;
mod review;
mod zones;
use eda_model::Layer;
pub(crate) use layout::convert_design_selection;
pub use layout::{convert_project, convert_project_with_prior, suggested_link};
pub(crate) use schematic::convert_sheet_selection;
pub(crate) fn copper_layer(s: &str) -> Option<Layer> {
    match s {
        "F.Cu" => Some(Layer::TopCopper),
        "B.Cu" => Some(Layer::BottomCopper),
        _ => Some(Layer::Inner(
            s.strip_prefix("In")?.strip_suffix(".Cu")?.parse().ok()?,
        )),
    }
}

/// Normalize only unambiguous package assignments before inspecting or
/// materializing the board. Preserve numeric keys and quoted names.
fn assign_groups(doc: &mut Node) -> Result<()> {
    let Node::List(fields) = doc else {
        return Ok(());
    };
    for fp in fields
        .iter_mut()
        .filter(|n| n.atom(0).ok() == Some("footprint"))
    {
        let spec = kicad::connections(fp, "pad")?;
        if spec.absent() {
            continue;
        }
        let name = property(fp, "Reference").unwrap_or("footprint").to_owned();
        let mut pads = Vec::new();
        for (i, p) in fp
            .items()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.atom(0).ok() == Some("pad"))
        {
            pads.push((p.atom(1)?, i));
        }
        let (grouped, _) = spec.resolve(pads);
        let Node::List(parts) = fp else { continue };
        for members in grouped {
            let mut assigned = None;
            for &i in &members {
                if let Some(net) = parts[i].children("net").next()
                    && !net.atom(1)?.is_empty()
                    && !(net.items().len() == 3 && net.atom(1)? == "0" && net.atom(2)?.is_empty())
                {
                    ensure!(
                        assigned.as_ref().is_none_or(|a| a == net),
                        "{name} · conflicting PCB nets on internally connected pads {}. Correct the assignments or Pad Connections and retry.",
                        members
                            .iter()
                            .map(|&j| parts[j].atom(1).unwrap_or("?"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    assigned = Some(net.clone());
                }
            }
            if let Some(net) = assigned {
                for i in members {
                    let pad = &mut parts[i];
                    ensure!(
                        pad.children("net").count() <= 1,
                        "{name} has multiple pad net fields"
                    );
                    if let Node::List(items) = pad {
                        items.retain(|n| n.atom(0).ok() != Some("net"));
                        items.push(net.clone());
                    }
                }
            }
        }
    }
    Ok(())
}
