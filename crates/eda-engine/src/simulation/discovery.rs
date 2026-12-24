//! Offline model discovery. Match engineering identities separately from pin
//! compatibility. A suggestion is never an approval or a live file reference.
mod scan;
use super::{
    Part,
    spice::{self, Assignment, SpiceAsset},
};
use eda_model::{
    Id, ProjectState, Symbol,
    schematic::{Component, FixedResistor},
};
pub use scan::{Libraries, Scan, preview, read as read_file};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Local,
    Installed,
    Project,
    Acquired,
}
impl Tier {
    pub const ALL: [Self; 4] = [Self::Local, Self::Installed, Self::Project, Self::Acquired];
    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "Model Path",
            Self::Installed => "Installed",
            Self::Project => "Project",
            Self::Acquired => "Supplier · acquired only",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Device {
    pub symbol: Option<Id>,
    pub maker: String,
    pub mpn: String,
    pub package: String,
    name: String,
    reference: String,
}
impl Device {
    pub fn supplier(maker: &str, mpn: &str, package: &str) -> Self {
        Self {
            maker: maker.trim().into(),
            mpn: mpn.trim().into(),
            package: package.trim().into(),
            ..Default::default()
        }
    }
    pub fn resistor(r: &FixedResistor) -> Self {
        Self::supplier(&r.manufacturer, &r.mpn, &r.package)
    }
    pub fn symbol(s: &Symbol) -> Self {
        let mut d = Self::default();
        if let Some(o) = &s.import {
            let get = |k| o.parameters.get(k).map_or("", String::as_str);
            d = Self::supplier(
                get("Manufacturer"),
                o.parameters
                    .get("Manufacturer Part Number")
                    .map_or_else(|| get("MPN"), String::as_str),
                get("Package"),
            );
        }
        d.symbol = Some(s.id);
        if crate::generic::family_of(s).is_none() {
            d.name = s.name.trim().into();
        }
        d
    }
    fn conflicts(&self, other: &Self) -> bool {
        let incompatible_package = !self.package.is_empty()
            && !other.package.is_empty()
            && !self.package.eq_ignore_ascii_case(&other.package)
            && !matches!((crate::sourcing::chip_case(&self.package),crate::sourcing::chip_case(&other.package)),(Some(a),Some(b)) if a==b);
        incompatible_package
            || [(&self.maker, &other.maker), (&self.mpn, &other.mpn)]
                .into_iter()
                .any(|(x, y)| !x.is_empty() && !y.is_empty() && !x.eq_ignore_ascii_case(y))
    }
    fn same(&self, other: &Self) -> bool {
        !self.maker.is_empty()
            && !self.mpn.is_empty()
            && self.maker.eq_ignore_ascii_case(&other.maker)
            && self.mpn.eq_ignore_ascii_case(&other.mpn)
            && !self.conflicts(other)
    }
}

pub(super) struct Devices<'a> {
    symbols: BTreeMap<Id, &'a Symbol>,
    catalog: BTreeMap<Id, &'a FixedResistor>,
}
impl<'a> Devices<'a> {
    pub fn new(s: &'a ProjectState) -> Self {
        Self {
            symbols: s.symbols.symbols.iter().map(|s| (s.id, s)).collect(),
            catalog: s
                .symbols
                .catalog_parts
                .iter()
                .map(|p| (p.id, &p.resistor))
                .collect(),
        }
    }
    pub fn component(&self, c: &Component) -> Device {
        let mut d = self
            .symbols
            .get(&c.symbol_id)
            .map_or_else(Device::default, |s| Device::symbol(s));
        if let Some(r) = c
            .part_options
            .catalog_part
            .and_then(|id| self.catalog.get(&id))
        {
            d = Device::resistor(r);
            d.symbol = Some(c.symbol_id);
        } else if let Some(g) = &c.part_options.generic
            && !g.mpn.trim().is_empty()
        {
            d.maker = g.manufacturer.trim().into();
            d.mpn = g.mpn.trim().into();
        }
        d.reference = c.designator.clone();
        d
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub tier: Tier,
    pub path: Option<PathBuf>,
    pub device: Option<Device>,
    pub label: String,
}
#[derive(Debug)]
pub struct Entry {
    pub origin: Origin,
    pub asset: SpiceAsset,
    pub required: usize,
    pub terminals: usize,
}
impl Entry {
    pub fn title(&self) -> String {
        format!(
            "{} · {} · {} · {:.10}",
            self.origin.tier.label(),
            self.asset.definition,
            self.origin.label,
            self.asset.sha256
        )
    }
    fn reason(&self, d: &Device, value: &str) -> Option<&'static str> {
        if let Some(owner) = &self.origin.device {
            if d.symbol.is_some() && d.symbol == owner.symbol && !d.conflicts(owner) {
                return Some("Attached to this part");
            }
            if d.same(owner) {
                return Some("Exact manufacturer and MPN");
            }
            if self.origin.tier == Tier::Acquired || !owner.mpn.is_empty() || d.conflicts(owner) {
                return None;
            }
        }
        let name = &self.asset.definition;
        if name.eq_ignore_ascii_case(&d.reference)
            || matches!(
                name.as_str(),
                "R" | "C"
                    | "L"
                    | "D"
                    | "Q"
                    | "U"
                    | "J"
                    | "RESISTOR"
                    | "CAPACITOR"
                    | "INDUCTOR"
                    | "DIODE"
                    | "CONNECTOR"
                    | "TRANSISTOR"
            )
        {
            return None;
        }
        let identifier = if d.mpn.is_empty() {
            [value.trim(), d.name.as_str()]
        } else {
            [d.mpn.as_str(), ""]
        };
        identifier
            .iter()
            .any(|n| self.asset.definition.eq_ignore_ascii_case(n))
            .then_some("Exact device name · unqualified")
    }
    pub fn compatible(&self, part: &Part) -> bool {
        part.pins.len() >= self.required
            && part
                .pins
                .values()
                .any(|v| Some(v) != part.pins.values().next())
    }
    pub fn suggest(&self, part: &Part) -> anyhow::Result<Assignment> {
        Assignment::suggest(self.asset.clone(), part)
    }
}

#[derive(Debug)]
pub struct Candidate<'a> {
    pub entry: &'a Entry,
    pub reason: &'static str,
    pub aliases: Vec<&'a Entry>,
    pub eligible: bool,
}
#[derive(Default, Debug)]
pub struct Matches<'a> {
    pub rows: Vec<Candidate<'a>>,
    pub winners: usize,
}
impl<'a> Matches<'a> {
    pub fn first(&self) -> Option<&'a Entry> {
        self.rows.iter().find(|r| r.eligible).map(|r| r.entry)
    }
}
#[derive(Default)]
pub struct Index {
    pub legacy: BTreeMap<PathBuf, spice::Preview>,
    pub entries: Vec<Entry>,
    pub diagnostics: Vec<String>,
    pub omitted: usize,
    pub inspected: usize,
    pub incomplete: bool,
}
impl Index {
    /// An unqualified name match is never a manufacturer claim.
    pub fn supplier_models<'a>(&'a self, d: &Device) -> Vec<&'a Entry> {
        self.entries
            .iter()
            .filter(|e| e.origin.device.as_ref().is_some_and(|owner| d.same(owner)))
            .collect()
    }
    pub fn symbol_models<'a>(&'a self, d: &Device) -> Vec<&'a Entry> {
        self.entries
            .iter()
            .filter(|e| e.reason(d, "").is_some())
            .collect()
    }
    pub fn search(&self, d: &Device, part: &Part) -> Matches<'_> {
        let mut result = Matches::default();
        let mut grouped = BTreeMap::new();
        let mut top = None;
        for entry in &self.entries {
            let Some(reason) = entry.reason(d, &part.value) else {
                continue;
            };
            let a = &entry.asset;
            let key = (&a.sha256, &a.definition, &a.pin_hints);
            let next = result.rows.len();
            let index = *grouped.entry(key).or_insert(next);
            if index < next {
                result.rows[index].aliases.push(entry);
                continue;
            }
            let eligible = entry.compatible(part);
            if eligible && *top.get_or_insert(entry.origin.tier) == entry.origin.tier {
                result.winners += 1;
            }
            result.rows.push(Candidate {
                entry,
                reason,
                aliases: vec![],
                eligible,
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn part() -> Part {
        Part {
            value: "DEV-1".into(),
            pins: [("1".into(), "V".into()), ("2".into(), "0".into())].into(),
        }
    }
    fn build(libs: &Libraries) -> Index {
        Scan::default().run(libs, Index::default()).unwrap()
    }
    #[test]
    fn precedence_aliases_incompatible_and_lower_choices() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("nested");
        fs::create_dir(&folder).unwrap();
        let a = folder.join("a.lib");
        let b = folder.join("b.LIB");
        let installed = root.path().join("installed.lib");
        let libs = Libraries {
            folder: Some(folder),
            installed: vec![installed.clone()],
            show: false,
        };
        fs::write(&installed, ".model DEV-1 D(IS=1e-15)").unwrap();
        fs::write(&a, ".model DEV-1 D").unwrap();
        let d = Device::default();
        let index = build(&libs);
        let found = index.search(&d, &part());
        assert_eq!((found.winners, found.rows.len()), (1, 2));
        assert_eq!(found.first().unwrap().origin.tier, Tier::Local);
        fs::copy(&a, &b).unwrap();
        let index = build(&libs);
        let found = index.search(&d, &part());
        assert_eq!(found.rows[0].aliases.len(), 1);
        assert_eq!(found.winners, 1);
        fs::write(&b, ".model DEV-1 D(IS=1e-8)").unwrap();
        let index = build(&libs);
        assert_eq!(index.search(&d, &part()).winners, 2);
        fs::write(&a, ".model DEV-1 NPN").unwrap();
        fs::write(&b, ".model DEV-10 D").unwrap();
        let index = build(&libs);
        let found = index.search(&d, &part());
        assert_eq!(found.rows.len(), 2);
        assert!(!found.rows[0].eligible);
        assert_eq!(found.first().unwrap().origin.tier, Tier::Installed);
        let designator = Device {
            reference: "DEV-1".into(),
            ..Default::default()
        };
        assert!(index.search(&designator, &part()).rows.is_empty());
        assert!(
            index
                .supplier_models(&Device::supplier("A", "DEV-1", "X"))
                .is_empty()
        );
    }
    #[test]
    fn acquired_only_by_full_identity_or_actual_attachment() {
        let mut index = Index::default();
        let mut owner = Device::supplier("Maker", "ABC-1", "0603");
        owner.symbol = Some(Id::new_v4());
        for tier in [Tier::Acquired, Tier::Project] {
            let mut asset = spice::discover("lib.lib", ".model DEV-1 D")
                .unwrap()
                .remove(0);
            if tier == Tier::Project {
                asset.pin_hints.insert("A".into(), "2".into());
            }
            index.entries.push(Entry {
                origin: Origin {
                    tier,
                    device: Some(owner.clone()),
                    path: None,
                    label: "vendor".into(),
                },
                asset,
                required: 2,
                terminals: 2,
            });
        }
        let index = Scan::default().run(&Libraries::default(), index).unwrap();
        let good = Device::supplier("maker", "ABC-1", "0603");
        assert_eq!(index.supplier_models(&good).len(), 2);
        let m = index.search(&good, &part());
        assert_eq!(m.rows.len(), 2);
        assert_eq!(m.first().unwrap().origin.tier, Tier::Project);
        assert_eq!(m.first().unwrap().suggest(&part()).unwrap().pins, ["2", ""]);
        for mut d in [
            Device::supplier("Other", "ABC-1", "0603"),
            Device::supplier("Maker", "ABC-1R", "0603"),
            Device::supplier("Maker", "ABC-1", "0805"),
            Device::supplier("", "ABC-1", "0603"),
        ] {
            assert!(index.supplier_models(&d).is_empty());
            assert!(index.search(&d, &part()).rows.is_empty());
            if !d.maker.is_empty() {
                d.symbol = owner.symbol;
                assert!(index.search(&d, &part()).rows.is_empty());
            }
        }
        let d = Device {
            symbol: owner.symbol,
            ..Default::default()
        };
        assert_eq!(index.search(&d, &part()).rows.len(), 2);
    }
    #[test]
    fn bounded_scan_recovers_after_bad_neighbors_and_cancel() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("folder");
        let nested = folder.join("sub");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("valid.lib"), ".model DEV-1 D").unwrap();
        for n in 0..105 {
            fs::write(folder.join(format!("{n}.lib")), ".control").unwrap();
        }
        fs::write(folder.join("large.lib"), vec![b'x'; spice::LIMIT + 1]).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&folder, folder.join("loop")).unwrap();
            std::os::unix::fs::symlink(nested.join("valid.lib"), folder.join("link.lib")).unwrap();
        }
        let mut libs = Libraries {
            folder: Some(folder),
            ..Default::default()
        };
        let token = Scan::default();
        token.cancel();
        assert!(token.run(&libs, Index::default()).is_none());
        let index = build(&libs);
        assert_eq!(index.entries.len(), 1);
        assert_eq!(index.diagnostics.len(), 100);
        assert!(index.omitted >= 6);
        libs.folder = Some(root.path().join("missing"));
        let index = build(&libs);
        assert!(index.incomplete && index.entries.is_empty());
    }
}
