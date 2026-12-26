//! Manufacturer selection is independent of the CAD provider and its model revisions.
pub mod digikey;
pub mod mouser;
use crate::commands::{ApplyEffects, EngineError};
use eda_model::schematic::{CatalogPart, FixedResistor, PadShape, ResistorMount};
use eda_model::{ElectricalType, Footprint, Id, ProjectState, Symbol};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub sku: String,
    pub packing: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Product {
    pub supplier: String,
    pub resistor: FixedResistor,
    pub offers: Vec<Offer>,
    pub source: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub mount: Option<ResistorMount>,
    pub package: String,
    pub tolerance_ppm: Option<u32>,
    pub power_milliwatts: Option<u32>,
}
#[derive(Default)]
pub struct Page {
    pub products: Vec<Product>,
    pub next: Option<usize>,
    pub skipped: usize,
}
pub trait Supplier {
    fn search(&self, query: &Query, offset: usize) -> anyhow::Result<Page>;
    fn lookup(&self, number: &str) -> anyhow::Result<Page>;
}
pub(crate) fn scaled_decimal(s: &str, scale: u64) -> Option<u64> {
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() && frac.is_empty()
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let denominator = 10u128.checked_pow(frac.len().try_into().ok()?)?;
    let numerator = format!("{whole}{frac}")
        .parse::<u128>()
        .ok()?
        .checked_mul(scale.into())?;
    if !numerator.is_multiple_of(denominator) {
        return None;
    }
    (numerator / denominator).try_into().ok()
}
pub fn resistance(text: &str) -> Option<u64> {
    let compact = text.trim().replace(['Ω', 'Ω', ' '], "");
    let lower = compact.to_ascii_lowercase();
    let end = lower
        .strip_suffix("ohms")
        .or_else(|| lower.strip_suffix("ohm"))
        .map_or(compact.len(), str::len);
    let s = &compact[..end];
    for (marker, scale) in [
        ('k', 1_000_000),
        ('K', 1_000_000),
        ('M', 1_000_000_000),
        ('m', 1),
        ('r', 1000),
        ('R', 1000),
    ] {
        if let Some((a, b)) = s.split_once(marker) {
            return if b.is_empty() {
                scaled_decimal(a, scale)
            } else {
                scaled_decimal(&format!("{a}.{b}"), scale)
            };
        }
    }
    scaled_decimal(s, 1000)
}
impl Query {
    fn accepts(&self, p: &Product) -> bool {
        let r = &p.resistor;
        let q = self.text.trim();
        (q.is_empty()
            || resistance(q) == Some(r.resistance_milliohms)
            || r.mpn.eq_ignore_ascii_case(q)
            || p.offers.iter().any(|o| o.sku.eq_ignore_ascii_case(q)))
            && self.accepts_specs(r)
    }
    pub fn accepts_specs(&self, r: &FixedResistor) -> bool {
        self.mount.is_none_or(|v| v == r.mount)
            && self
                .power_milliwatts
                .is_none_or(|v| v == r.power_milliwatts)
            && self.tolerance_ppm.is_none_or(|v| v == r.tolerance_ppm)
            && package_matches(&self.package, &r.package)
    }
}
fn metric_code(code: &str) -> Option<&'static str> {
    Some(match code {
        "0100" => "0402",
        "0201" => "0603",
        "0402" => "1005",
        "0603" => "1608",
        "0805" => "2012",
        "1206" => "3216",
        "1210" => "3225",
        "2010" => "5025",
        "2512" => "6432",
        _ => return None,
    })
}

/// An imperial size may be followed by its metric equivalent. The two
/// codes are not interchangeable, even if they are both four digits.
pub(crate) fn chip_case(package: &str) -> Option<&str> {
    let mut fields = package.split_whitespace();
    let code = fields.next()?;
    if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(second) = fields.next() {
        let metric = metric_code(code)?;
        if second.strip_prefix('(') != Some(metric)
            || !fields.next()?.eq_ignore_ascii_case("metric)")
            || fields.next().is_some()
        {
            return None;
        }
    }
    Some(code)
}

fn package_matches(filter: &str, package: &str) -> bool {
    filter.is_empty() || package.eq_ignore_ascii_case(filter) || chip_case(package) == Some(filter)
}
pub struct LocalCatalog(pub Vec<Product>);
impl Supplier for LocalCatalog {
    fn search(&self, query: &Query, offset: usize) -> anyhow::Result<Page> {
        let matches: Vec<_> = self.0.iter().filter(|p| query.accepts(p)).collect();
        Ok(Page {
            products: matches
                .iter()
                .skip(offset)
                .take(25)
                .map(|p| (*p).clone())
                .collect(),
            next: (matches.len() > offset.saturating_add(25)).then(|| offset + 25),
            skipped: 0,
        })
    }
    fn lookup(&self, number: &str) -> anyhow::Result<Page> {
        let number = number.trim();
        let products = self
            .0
            .iter()
            .filter(|p| {
                p.resistor.mpn.eq_ignore_ascii_case(number)
                    || p.offers.iter().any(|o| o.sku.eq_ignore_ascii_case(number))
            })
            .cloned()
            .collect();
        Ok(Page {
            products,
            ..Default::default()
        })
    }
}
pub fn merge_product(rows: &mut Vec<Product>, p: Product) {
    if let Some(existing) = rows.iter_mut().find(|v| {
        !p.resistor.manufacturer.trim().is_empty()
            && !p.resistor.mpn.trim().is_empty()
            && !p.resistor.package.trim().is_empty()
            && v.resistor.package.eq_ignore_ascii_case(&p.resistor.package)
            && v.resistor.mount == p.resistor.mount
            && v.resistor.resistance_milliohms == p.resistor.resistance_milliohms
            && v.resistor.tolerance_ppm == p.resistor.tolerance_ppm
            && v.resistor.power_milliwatts == p.resistor.power_milliwatts
            && v.supplier == p.supplier
            && v.resistor
                .manufacturer
                .eq_ignore_ascii_case(&p.resistor.manufacturer)
            && v.resistor.mpn.eq_ignore_ascii_case(&p.resistor.mpn)
    }) {
        for o in p.offers {
            if !existing.offers.iter().any(|v| v.sku == o.sku) {
                existing.offers.push(o);
            }
        }
    } else {
        rows.push(p);
    }
}
impl From<&CatalogPart> for Product {
    fn from(p: &CatalogPart) -> Self {
        Self {
            supplier: p.supplier.clone(),
            resistor: p.resistor.clone(),
            offers: vec![Offer {
                sku: p.order_code.clone(),
                packing: p.packing.clone(),
            }],
            source: p.source.clone(),
        }
    }
}
pub fn project_catalog(state: &ProjectState) -> LocalCatalog {
    let mut rows = vec![];
    for p in &state.symbols.catalog_parts {
        merge_product(&mut rows, p.into());
    }
    LocalCatalog(rows)
}

pub fn examples() -> LocalCatalog {
    use ResistorMount::*;
    let make = |mpn: &str,
                package: &str,
                mount,
                power_milliwatts,
                offers: &[(&str, &str)],
                source: &str| Product {
        supplier: "DigiKey".into(),
        resistor: FixedResistor {
            manufacturer: "YAGEO".into(),
            mpn: mpn.into(),
            resistance_milliohms: 20_000_000,
            tolerance_ppm: 10_000,
            power_milliwatts,
            mount,
            package: package.into(),
        },
        offers: offers
            .iter()
            .map(|(sku, packing)| Offer {
                sku: (*sku).into(),
                packing: (*packing).into(),
            })
            .collect(),
        source: source.into(),
    };
    LocalCatalog(vec![
        make(
            "RC0603FR-0720KL",
            "0603 (1608 Metric)",
            Surface,
            100,
            &[
                ("311-20.0KHRCT-ND", "Cut tape"),
                ("311-20.0KHRTR-ND", "Tape & reel"),
                ("311-20.0KHRDKR-ND", "Digi-Reel"),
            ],
            "https://www.digikey.com/en/products/detail/yageo/RC0603FR-0720KL/727040",
        ),
        make(
            "MFR-25FBF52-20K",
            "Axial",
            Axial,
            250,
            &[("20.0KXBK-ND", "Bulk")],
            "https://www.digikey.com/en/products/detail/yageo/MFR-25FBF52-20K/13276",
        ),
    ])
}
/// Stable project-authored mounting patterns. Only acquired patterns enter a project.
pub fn pattern(mount: ResistorMount) -> Footprint {
    let (num, name, pitch, size, drill, shape) = match mount {
        ResistorMount::Surface => (
            1,
            "R_0603_1608",
            "1.70",
            ("0.90", "0.80"),
            "0",
            PadShape::Rectangle,
        ),
        ResistorMount::Axial => (
            2,
            "R_Axial_P10.16mm",
            "10.16",
            ("1.6", "1.6"),
            "0.8",
            PadShape::Circle,
        ),
    };
    let mut fp = crate::fixture::two_pad(name, pitch, size, drill, shape);
    let base = 0x028a800b_78cc_4aab_a993_723e861c2700 + num * 3;
    fp.id = Id::from_u128(base);
    for (idx, p) in fp.pads.iter_mut().enumerate() {
        p.id = Id::from_u128(base + 1 + idx as u128);
    }
    fp
}
pub const FIXED_SYMBOL_ID: Id = Id::from_u128(0x028a800b_78cc_4aab_a993_723e861c2740);

/// IEC rectangular resistor with electrical hotspots on the 100 mil grid.
pub fn resistor_symbol(footprint_id: Id) -> Symbol {
    use eda_model::{
        Pin, Point,
        schematic::{ImportOrigin, SymbolStroke},
    };
    let id = |offset| Id::from_u128(FIXED_SYMBOL_ID.as_u128() + offset);
    let point = |x: i64, y: i64| Point::new(x * 10_000, y * 10_000);
    let pin = |offset, number: &str, x| Pin {
        id: id(offset),
        number: number.into(),
        name: String::new(),
        electrical_type: ElectricalType::Passive,
        position: point(x, 0),
        required: true,
        lead: None,
        additional_pad_numbers: vec![],
        shared: false,
        hidden: false,
        hidden_net: None,
        inversion: None,
    };
    let stroke = |offset, vertices| SymbolStroke {
        ink: Default::default(),
        id: id(offset),
        vertices,
        width: 60_000,
        filled: false,
    };
    Symbol {
        display: Default::default(),
        view: None,
        id: FIXED_SYMBOL_ID,
        name: "Fixed resistor".into(),
        unit: None,
        pin_name_offset: None,
        import: Some(ImportOrigin {
            parameters: Default::default(),
            references: Default::default(),
            datasheet_pdf: vec![],
            bodies: vec![],
            spice_models: vec![],
            provider: crate::fixture::STARTER_PROVIDER.into(),
            device_key: "fixed-resistor".into(),
            prefix: "R".into(),
            revision: "1".into(),
            footprint_id,
            alternate_footprint_ids: vec![],
            source_notice: None,
            step_model: None,
        }),
        pins: vec![pin(1, "1", -200), pin(2, "2", 200)],
        annotations: vec![],
        artwork: vec![
            stroke(
                3,
                vec![
                    point(-100, -40),
                    point(100, -40),
                    point(100, 40),
                    point(-100, 40),
                    point(-100, -40),
                ],
            ),
            stroke(4, vec![point(-200, 0), point(-100, 0)]),
            stroke(5, vec![point(200, 0), point(100, 0)]),
        ],
    }
}
pub fn compatible(symbol: &Symbol, fp: &Footprint, mount: ResistorMount) -> bool {
    symbol.unit.is_none()
        && crate::generic::family_of(symbol).is_none_or(|f| f.key == "r")
        && symbol.pins.len() == 2
        && fp.pads.len() == 2
        && symbol.pins[0].number != symbol.pins[1].number
        && fp.pads[0].position != fp.pads[1].position
        && symbol.pins.iter().all(|p| {
            p.electrical_type == ElectricalType::Passive
                && p.additional_pad_numbers.is_empty()
                && fp.pads.iter().any(|pad| {
                    pad.number == p.number
                        && !pad.footprint_only
                        && pad.width > 0
                        && pad.height > 0
                        && match mount {
                            ResistorMount::Surface => pad.drill == 0 && pad.layer_mask == 1,
                            ResistorMount::Axial => pad.drill > 0 && pad.layer_mask == 3,
                        }
                })
        })
        && symbol.import.as_ref().is_none_or(|o| {
            o.provider == crate::fixture::STARTER_PROVIDER
                || o.footprint_id == fp.id
                || o.alternate_footprint_ids.contains(&fp.id)
        })
}
pub(crate) fn acquire(
    state: &mut ProjectState,
    part: CatalogPart,
) -> Result<ApplyEffects, EngineError> {
    let fail = |msg: &str| EngineError::LibraryImport(msg.into());
    if [
        &part.resistor.mpn,
        &part.resistor.manufacturer,
        &part.resistor.package,
        &part.supplier,
        &part.order_code,
        &part.source,
    ]
    .iter()
    .any(|s| s.trim().is_empty())
        || part.resistor.power_milliwatts == 0
        || part.resistor.tolerance_ppm == 0
    {
        return Err(fail("Incomplete fixed resistor or supplier identity"));
    }
    let reference_symbol = resistor_symbol(part.footprint_id);
    let local = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == part.symbol_id);
    let symbol = local
        .or_else(|| (part.symbol_id == FIXED_SYMBOL_ID).then_some(&reference_symbol))
        .ok_or(EngineError::MissingLibraryObject)?;
    let reference = pattern(part.resistor.mount);
    let existing = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == part.footprint_id);
    let fp = existing
        .or_else(|| (reference.id == part.footprint_id).then_some(&reference))
        .ok_or(EngineError::MissingLibraryObject)?;
    if !compatible(symbol, fp, part.resistor.mount) {
        return Err(fail(
            "Choose a compatible two-terminal symbol and land pattern",
        ));
    }
    if let Some(old) = state.symbols.catalog_parts.iter().find(|p| p.id == part.id) {
        return if old == &part {
            Ok(Default::default())
        } else {
            Err(fail("Catalog part ID already in use"))
        };
    }
    let mut docs = vec![state.symbols.id];
    let mut objects = vec![part.id];
    if local.is_none() {
        objects.push(reference_symbol.id);
        objects.extend(reference_symbol.pins.iter().map(|p| p.id));
        objects.extend(reference_symbol.artwork.iter().map(|g| g.id));
        state.symbols.symbols.push(reference_symbol);
    } else if part.symbol_id == FIXED_SYMBOL_ID
        && let Some(origin) = state
            .symbols
            .symbols
            .iter_mut()
            .find(|s| s.id == FIXED_SYMBOL_ID)
            .and_then(|s| s.import.as_mut())
        && origin.footprint_id != part.footprint_id
        && !origin.alternate_footprint_ids.contains(&part.footprint_id)
    {
        origin.alternate_footprint_ids.push(part.footprint_id);
        objects.push(FIXED_SYMBOL_ID);
    }
    if existing.is_none() {
        docs.push(state.footprints.id);
        objects.push(reference.id);
        objects.extend(reference.pads.iter().map(|p| p.id));
        state.footprints.footprints.push(reference);
    }
    state.symbols.catalog_parts.push(part);
    eda_format::project_io::validate_project(state).map_err(|e| fail(&e.to_string()))?;
    Ok((objects, docs, vec![]))
}
