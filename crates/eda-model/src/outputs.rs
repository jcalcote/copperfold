//! Logical jobs share the native document's identity, history and save boundary.
use crate::{Id, OutputJob};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Generator {
    Gerber,
    Drill,
    Drc,
    Erc,
    CopyFiles,
    PickPlace,
    Bom,
    Fabrication,
    FabTests,
    AssemblyTests,
    Drawings,
    Consolidated,
    Variants,
    Pdf,
    SchematicPrints,
    PcbPrints,
    Draftsman,
}
impl Generator {
    pub fn removable(self) -> bool {
        self != Self::Pdf && !self.print()
    }

    pub fn assembly(self) -> Option<crate::project::AssemblyOutput> {
        use crate::project::AssemblyOutput as A;
        Some(match self {
            Self::PickPlace => A::PickPlace,
            Self::Bom => A::BillOfMaterials,
            Self::AssemblyTests => A::AssemblyTestpoints,
            Self::Drawings => A::AssemblyDrawings,
            Self::Consolidated => A::ConsolidatedBom,
            Self::Variants => A::VariantReport,
            Self::FabTests => A::FabricationTestpoints,
            _ => return None,
        })
    }

    pub const ALL: [Self; 17] = [
        Self::Gerber,
        Self::Drill,
        Self::Fabrication,
        Self::FabTests,
        Self::PickPlace,
        Self::AssemblyTests,
        Self::Drawings,
        Self::Bom,
        Self::Consolidated,
        Self::Variants,
        Self::Drc,
        Self::Erc,
        Self::CopyFiles,
        Self::Pdf,
        Self::SchematicPrints,
        Self::PcbPrints,
        Self::Draftsman,
    ];
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfSettings {
    pub filename: String,
    pub separate: bool,
    pub release_managed: bool,
}
impl Default for PdfSettings {
    fn default() -> Self {
        Self {
            filename: "{ContainerName}.pdf".into(),
            separate: false,
            release_managed: true,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfSettings>,
    pub id: Id,
    pub name: String,
    pub child: String,
    pub links: Vec<Generator>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// None preserves legacy stack migration until standalone adoption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_copper: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prints: std::collections::BTreeMap<Generator, serde_json::Value>,
    #[serde(default)]
    pub publication: Publication,
    pub id: Id,
    pub rows: Vec<Generator>,
    pub selected: Id,
    pub folders: Vec<Folder>,
}
impl Profile {
    pub fn new(id: Id, selected: Id) -> Self {
        Self {
            id,
            selected,
            all_copper: None,
            copies: vec![],
            prints: Default::default(),
            publication: Publication::default(),
            rows: vec![],
            folders: vec![Folder {
                manual: false,
                pdf: None,
                id: selected,
                name: "Folder Structure".into(),
                child: String::new(),
                links: vec![],
            }],
        }
    }
    pub fn folder(&self) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == self.selected)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub active: Profile,
    // Inactive snapshots always have layout=None. The outer document owns revision.
    pub inactive: Vec<(Profile, OutputJob)>,
}

pub fn valid_child(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let base = s.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    !s.to_ascii_lowercase().starts_with("revision-")
        && s.len() <= 120
        && s.trim() == s
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-.".contains(&b))
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit())
}
fn unique(names: &mut HashSet<String>, name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !name.chars().any(char::is_control)
        && names.insert(name.to_lowercase())
}
fn distinct(rows: &[Generator]) -> bool {
    rows.iter().copied().collect::<HashSet<_>>().len() == rows.len()
}
impl OutputJob {
    pub fn check_layout(&self) -> Result<(), &'static str> {
        if self.registration.is_some_and(|r| !r.valid()) {
            return Err("Invalid Gerber/NC origin");
        }
        let Some(l) = &self.layout else { return Ok(()) };
        if l.inactive.iter().any(|(_, j)| j.layout.is_some()) {
            return Err("Nested output layout");
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for (p, j) in
            std::iter::once((&l.active, self)).chain(l.inactive.iter().map(|(p, j)| (p, j)))
        {
            if j.registration.is_some_and(|r| !r.valid())
                || j.id != self.id
                || j.extensions.iter().any(|(k, v)| {
                    !k.starts_with("extension.")
                        || k.contains(['\n', '\r'])
                        || v.iter().any(|(name, value)| {
                            name.is_empty()
                                || name.contains(['=', '\n', '\r'])
                                || value.contains(['\n', '\r'])
                                || (serde_json::from_str::<String>(value).is_err()
                                    && value.parse::<u64>().is_err())
                        })
                })
                || !Self::valid_layers(&j.gerber_layers)
                || !distinct(&p.rows)
            {
                return Err("Invalid job settings, rows or folder selection");
            }
            if p.publication.variants.keys().any(|g| !g.population())
                || p.publication.reports.keys().any(|g| {
                    !matches!(
                        g,
                        Generator::Bom
                            | Generator::PickPlace
                            | Generator::FabTests
                            | Generator::AssemblyTests
                    )
                })
            {
                return Err("Invalid assembly row");
            }
            for (generator, report) in &p.publication.reports {
                if (report.pdf || report.template.is_some()) && *generator != Generator::Bom {
                    return Err("Only a BOM supports PDF report templates");
                }
                if let Some(template) = &report.template {
                    template.check(&report.columns)?;
                }
            }
            let selected = p.folder().ok_or("Missing selected folder")?;
            if Generator::ALL.into_iter().any(|g| {
                let enabled = match g {
                    Generator::Drill => j.drill_enabled,
                    Generator::Drc => j.drc_enabled,
                    _ => match g.assembly() {
                        Some(a) => j.assembly_enabled(a),
                        None => return false,
                    },
                };
                enabled != selected.links.contains(&g)
            }) {
                return Err("Output enable flags conflict with the selected folder links");
            }
            if !unique(&mut names, &j.name) {
                return Err("Choose a unique nonempty job name without surrounding spaces");
            }
            if p.id.is_nil() || !ids.insert(p.id) {
                return Err("Duplicate or invalid job ID");
            }
            if !p.folders.iter().any(|f| f.pdf.is_none())
                || p.prints.keys().any(|g| !g.print() || !p.rows.contains(g))
            {
                return Err("Missing folder or invalid print row");
            }
            let mut folders = HashSet::new();
            let mut paths = HashSet::new();
            for f in &p.folders {
                if f.id.is_nil() || !ids.insert(f.id) {
                    return Err("Duplicate or invalid folder ID");
                }
                if !unique(&mut folders, &f.name) {
                    return Err("Choose a unique nonempty folder name without surrounding spaces");
                }
                if f.pdf.is_none()
                    && (!valid_child(&f.child) || !paths.insert(f.child.to_lowercase()))
                {
                    return Err(
                        "Choose a distinct portable subfolder (letters, digits, spaces, dots, - or _) or leave blank for root",
                    );
                }
                if !distinct(&f.links)
                    || f.links
                        .iter()
                        .any(|g| !p.rows.contains(g) || !g.compatible(f.pdf.is_some()))
                {
                    return Err("Duplicate link or output missing from this job");
                }
            }
        }
        Ok(())
    }
}

/// Plot and NC coordinates always share an effective grid. Origin is in nm
/// so project serialization, comparisons and undo never depend on float text.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub format: Grid,
    pub zeroes: Zeroes,
    pub x2: bool,
    pub absolute: bool,
    pub origin_nm: [i64; 2],
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Grid {
    Mm42,
    #[default]
    Mm43,
    Mm44,
    Mm46,
    Inch23,
    Inch24,
    Inch25,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Zeroes {
    Keep,
    #[default]
    SuppressLeading,
    SuppressTrailing,
}

impl Grid {
    pub const ALL: [Self; 7] = [
        Self::Mm42,
        Self::Mm43,
        Self::Mm44,
        Self::Mm46,
        Self::Inch23,
        Self::Inch24,
        Self::Inch25,
    ];
    pub fn digits(self) -> (usize, usize) {
        match self {
            Self::Mm42 => (4, 2),
            Self::Mm43 => (4, 3),
            Self::Mm44 => (4, 4),
            Self::Mm46 => (4, 6),
            Self::Inch23 => (2, 3),
            Self::Inch24 => (2, 4),
            Self::Inch25 => (2, 5),
        }
    }
    pub fn units(self) -> &'static str {
        if self.digits().0 == 4 { "mm" } else { "inch" }
    }
    pub fn precision(self) -> String {
        let (a, b) = self.digits();
        format!("{a}.{b}")
    }
    pub fn nm(self) -> i64 {
        match self {
            Self::Mm42 => 10000,
            Self::Mm43 => 1000,
            Self::Mm44 => 100,
            Self::Mm46 => 1,
            Self::Inch23 => 25400,
            Self::Inch24 => 2540,
            Self::Inch25 => 254,
        }
    }
}
impl Registration {
    pub fn reference(self) -> &'static str {
        if self.absolute {
            "absolute"
        } else {
            "relative"
        }
    }
    pub fn valid(self) -> bool {
        (!self.absolute || self.origin_nm == [0, 0])
            && self
                .origin_nm
                .iter()
                .all(|n| n.unsigned_abs() <= 1_000_000_000_000)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Publication {
    pub separate: bool,
    pub variants: std::collections::BTreeMap<Generator, Option<Id>>,
    pub reports: std::collections::BTreeMap<Generator, Report>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Report {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pdf: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<ReportTemplate>,
    /// Snapshot in the native output frame. Placement never follows CAM edits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement_origin_nm: Option<[i64; 2]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub probe_mils: bool,
    /// Snapshot the PCB work origin in native coordinates for repeatable output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe_origin: Option<crate::Point>,
    pub columns: Vec<String>,
    pub designators: Vec<String>,
    pub bottom: Option<bool>,
    pub exclude_filter: bool,
    pub flat: bool,
    pub no_bom: bool,
    pub show_units: bool,
    pub space: bool,
    pub text: bool,
    pub omit_csv: bool,
}
impl Generator {
    pub fn print(self) -> bool {
        matches!(
            self,
            Self::SchematicPrints | Self::PcbPrints | Self::Draftsman
        )
    }
    pub fn compatible(self, pdf: bool) -> bool {
        if pdf {
            self.print() || self == Self::Bom
        } else {
            !self.print()
        }
    }
    pub fn population(self) -> bool {
        matches!(
            self,
            Self::Gerber
                | Self::Bom
                | Self::PickPlace
                | Self::Drawings
                | Self::Variants
                | Self::Draftsman
        )
    }
}
impl OutputJob {
    pub fn population(&self, generator: Generator) -> Option<Id> {
        if let Some(layout) = &self.layout
            && layout.active.publication.separate
            && generator.population()
        {
            return layout
                .active
                .publication
                .variants
                .get(&generator)
                .copied()
                .flatten();
        }
        self.variant_id
    }
    pub fn report(&self, generator: Generator) -> Option<&Report> {
        self.layout
            .as_ref()?
            .active
            .publication
            .reports
            .get(&generator)
    }
}

impl Folder {
    pub fn managed(&self) -> bool {
        self.pdf
            .as_ref()
            .map_or(!self.manual, |p| p.release_managed)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportTemplate {
    pub source: String,
    pub content: BomLayout,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BomLayout {
    pub format: String,
    pub title: String,
    pub revision: String,
    pub columns: Vec<BomField>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BomField {
    pub field: String,
    pub heading: String,
}
impl ReportTemplate {
    pub const LIMIT: usize = 16384;
    pub fn check(&self, columns: &[String]) -> Result<(), &'static str> {
        fn text(s: &str, max: usize) -> bool {
            !s.is_empty()
                && s.trim() == s
                && s.chars().count() <= max
                && !s.chars().any(char::is_control)
        }
        let t = &self.content;
        if !text(&self.source, 128)
            || self.source.contains(['/', '\\', ':'])
            || matches!(self.source.as_str(), "." | "..")
        {
            return Err("Choose a local template filename up to 128 characters");
        }
        if t.format != "copperfold-bom-1" {
            return Err("Expected copperfold-bom-1 format");
        }
        if !text(&t.title, 64) || !text(&t.revision, 24) {
            return Err("Supply title (1–64 characters) and revision (1–24)");
        }
        if !(2..=16).contains(&t.columns.len()) {
            return Err("Select 2–16 template columns");
        }
        let mut names = HashSet::new();
        let mut headings = HashSet::new();
        for c in &t.columns {
            if !text(&c.field, 64)
                || !text(&c.heading, 32)
                || !names.insert(c.field.as_str())
                || !headings.insert(c.heading.to_lowercase())
            {
                return Err("Use unique column fields and headings of 1–32 characters");
            }
            if !columns.is_empty() && !columns.contains(&c.field) {
                return Err("A template field is absent from Columns");
            }
        }
        if !names.contains("Designators") || !names.contains("Quantity") {
            return Err("Include Designators and Quantity");
        }
        Ok(())
    }
}
