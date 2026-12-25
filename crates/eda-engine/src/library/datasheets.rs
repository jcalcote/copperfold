//! Anonymous Datasheets.md catalogue. Public UUIDs scope document and CAD requests.
mod resistors;
use super::{LibraryEntry, LibraryPart, LibrarySource, SEARCH_LIMIT, kicad::Package};
use anyhow::{Context, Result, ensure};
pub use resistors::ResistorPage;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path, time::Duration};
use uuid::Uuid;

const API: &str = "https://api.datasheets.md/api/v1/public";
const JSON_LIMIT: u64 = 16 << 20;

pub struct Catalog(ureq::Agent);
impl Default for Catalog {
    fn default() -> Self {
        Self(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .into(),
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Hit {
    pub uuid: Uuid,
    pub manufacturer: String,
    pub part_number: String,
    #[serde(default)]
    pub category: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Page {
    pub components: Vec<Hit>,
    pub total_count: usize,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Document {
    pub uuid: Uuid,
    pub filename: String,
    #[serde(default)]
    pub is_main_datasheet: bool,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Metadata {
    pub manufacturer: String,
    pub part_number: String,
    pub category: Option<String>,
    pub package: Option<String>,
    pub description: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Detail {
    pub uuid: Uuid,
    pub metadata: Vec<Metadata>,
    pub documents: Vec<Document>,
    #[serde(default)]
    param_data: serde_json::Value,
}
#[derive(Deserialize)]
struct Rendering {
    component_uuid: Uuid,
    symbol_name: Option<String>,
    manifest: Manifest,
    kicad_sym: Option<String>,
    kicad_mod: Option<String>,
}
#[derive(Deserialize)]
struct Manifest {
    items: Vec<Item>,
    metadata: Identity,
}
#[derive(Deserialize)]
struct Identity {
    manufacturer: String,
    part_number: String,
}
#[derive(Deserialize)]
struct Item {
    kind: String,
    status: String,
    #[serde(default)]
    files: Vec<Member>,
    license: Option<String>,
    attribution: Option<String>,
}
#[derive(Deserialize)]
struct Member {
    name: String,
    sha256: String,
}

pub struct Asset {
    pub name: String,
    bytes: Vec<u8>,
    rights: String,
}
impl Asset {
    /// Keep a nonempty source notice with its asset when downloaded independently.
    pub fn download_name(&self) -> String {
        if self.rights.is_empty() {
            self.name.clone()
        } else {
            format!("{}.zip", self.name)
        }
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut output =
            tempfile::NamedTempFile::new_in(path.parent().context("no destination directory")?)?;
        if self.rights.is_empty() {
            output.write_all(&self.bytes)?;
        } else {
            let mut zip = zip::ZipWriter::new(output.as_file_mut());
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(self.name.as_str(), options)?;
            zip.write_all(&self.bytes)?;
            zip.start_file("SOURCE.txt", options)?;
            zip.write_all(self.rights.as_bytes())?;
            zip.finish()?;
        }
        output.persist(path)?;
        Ok(())
    }
}

pub struct Cad {
    uuid: Uuid,
    key: Option<String>,
    manufacturer: String,
    mpn: String,
    pub symbol: Result<Asset>,
    pub footprint: Result<Asset>,
}
fn asset(items: &[Item], kind: &str, ext: &str, data: Option<String>) -> Result<Asset> {
    let mut candidates = items.iter().filter(|i| i.kind == kind && i.status == "ok");
    let item = candidates
        .next()
        .with_context(|| format!("No {kind} in this rendering"))?;
    ensure!(candidates.next().is_none(), "Ambiguous {kind} export");
    let [member] = item.files.as_slice() else {
        anyhow::bail!("Ambiguous {kind} export")
    };
    ensure!(
        member.name.ends_with(ext)
            && member.name.len() <= 240
            && !member.name.contains(['/', '\\', ':'])
            && !member.name.chars().any(char::is_control),
        "Invalid {kind} filename"
    );
    let bytes = data
        .filter(|s| !s.is_empty())
        .with_context(|| format!("Missing {kind} file"))?
        .into_bytes();
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&member.sha256),
        "{kind} SHA-256 mismatch"
    );
    let rights = [item.license.as_deref(), item.attribution.as_deref()]
        .into_iter()
        .flatten()
        .filter(|v| !v.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Asset {
        name: member.name.clone(),
        bytes,
        rights,
    })
}
impl Cad {
    fn from_render(uuid: Uuid, render: Rendering) -> Result<Self> {
        ensure!(
            uuid == render.component_uuid,
            "CAD belongs to a different catalog record"
        );
        let items = &render.manifest.items;
        let identity = render.manifest.metadata;
        ensure!(
            !identity.part_number.trim().is_empty() && !identity.manufacturer.trim().is_empty(),
            "Missing manufacturer part number"
        );
        Ok(Self {
            uuid,
            key: render.symbol_name,
            manufacturer: identity.manufacturer,
            mpn: identity.part_number,
            symbol: asset(items, "symbol", ".kicad_sym", render.kicad_sym),
            footprint: asset(items, "footprint", ".kicad_mod", render.kicad_mod),
        })
    }
    pub fn matches(&self, hit: &Hit) -> bool {
        self.uuid == hit.uuid
            && self.manufacturer.eq_ignore_ascii_case(&hit.manufacturer)
            && self.mpn.eq_ignore_ascii_case(&hit.part_number)
    }
    /// Preview and import must agree on the same catalog record and ratings.
    pub fn reviewed_preview(&self, detail: &Detail) -> Result<LibraryPart> {
        ensure!(
            detail.uuid == self.uuid
                && !detail.metadata.is_empty()
                && detail
                    .metadata
                    .iter()
                    .all(|m| m.manufacturer.eq_ignore_ascii_case(&self.manufacturer)
                        && m.part_number.eq_ignore_ascii_case(&self.mpn)),
            "CAD and catalog identity disagree or are incomplete"
        );
        let mut part = self.preview()?;
        if let Some(r) = detail.fixed_resistor() {
            let fp = &part.footprint;
            ensure!(
                fp.pads.len() == 2
                    && fp.pads.iter().all(|pad| match r.mount {
                        eda_model::schematic::ResistorMount::Surface => pad.drill == 0,
                        eda_model::schematic::ResistorMount::Axial => pad.drill > 0,
                    }),
                "Resistor model and mounting type disagree"
            );
            if let Some(case) = crate::sourcing::chip_case(&r.package) {
                for token in fp.name.split(|c: char| !c.is_ascii_alphanumeric()) {
                    if token.len() == 4 && token.bytes().all(|b| b.is_ascii_digit()) {
                        ensure!(token == case, "Resistor footprint and package disagree");
                    }
                }
            }
            for unit in std::iter::once(&mut part.symbol).chain(&mut part.other_units) {
                let origin = unit.import.as_mut().context("Missing source record")?;
                let fields = &mut origin.parameters;
                for (name, value) in [
                    ("Manufacturer", r.manufacturer.clone()),
                    ("Manufacturer Part Number", r.mpn.clone()),
                    ("Resistance", r.value_label()),
                    ("Resistance (mΩ)", r.resistance_milliohms.to_string()),
                    ("Tolerance (ppm)", r.tolerance_ppm.to_string()),
                    ("Power (mW)", r.power_milliwatts.to_string()),
                    ("Package", r.package.clone()),
                ] {
                    fields.insert(name.into(), value);
                }
                origin.revision = format!(
                    "{:x}",
                    Sha256::digest(serde_json::to_vec(&(&origin.revision, fields))?)
                );
            }
        }
        part.validate()?;
        Ok(part)
    }

    pub fn preview(&self) -> Result<LibraryPart> {
        let sym = self.symbol.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
        let fp = self
            .footprint
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let package = Package::from_catalog(
            format!("datasheets/{}", self.uuid),
            &[(&sym.name, &sym.bytes), (&fp.name, &fp.bytes)],
        )?;
        let mut part = package.resolve(
            self.key
                .as_deref()
                .context("missing exported symbol name")?,
        )?;
        let source = format!(
            "{} · {}\nhttps://app.datasheets.md/public/uuid/{}",
            self.manufacturer, self.mpn, self.uuid
        );
        let notice = [source.as_str(), &sym.rights, &fp.rights]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        for unit in std::iter::once(&mut part.symbol).chain(&mut part.other_units) {
            unit.name.clone_from(&self.mpn);
            let origin = unit
                .import
                .as_mut()
                .context("missing KiCad source identity")?;
            origin.provider = "datasheets".into();
            origin.device_key = self.uuid.to_string();
            origin.source_notice = Some(notice.clone());
        }
        part.validate()?;
        Ok(part)
    }
}

/// Only reuse reviewed resistor data on its original model and matching value.
pub fn placement_value(symbol: &eda_model::Symbol) -> &str {
    if let Some(value) = &symbol.display.placement_value {
        return value;
    }
    if symbol.simulation_only()
        && let Some(value) = symbol
            .import
            .as_ref()
            .and_then(|o| o.parameters.get("Simulation Value"))
    {
        return value;
    }
    if super::authoring::custom(symbol)
        && let Some(comment) = symbol
            .import
            .as_ref()
            .and_then(|o| o.parameters.get("Comment"))
    {
        return comment;
    }
    symbol
        .import
        .as_ref()
        .filter(|o| o.provider == "datasheets")
        .and_then(|o| o.parameters.get("Resistance"))
        .unwrap_or(&symbol.name)
}

impl Catalog {
    fn bytes(&self, path: &str, params: &[(&str, &str)], limit: u64) -> Result<Vec<u8>> {
        let mut request = self.0.get(format!("{API}/{path}"));
        for &(key, value) in params {
            request = request.query(key, value);
        }
        Ok(request
            .call()
            .with_context(|| format!("Datasheets.md {path}"))?
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()?)
    }
    pub fn find(&self, q: &str, offset: usize, limit: usize) -> Result<Page> {
        let q = q.trim();
        ensure!(
            !q.is_empty() && q.chars().count() <= 200,
            "Enter a part number or keyword (up to 200 characters)"
        );
        Ok(serde_json::from_slice(&self.bytes(
            "search/",
            &[
                ("q", q),
                ("offset", &offset.to_string()),
                ("limit", &limit.to_string()),
                ("resolve_on_miss", "false"),
            ],
            JSON_LIMIT,
        )?)?)
    }
    pub fn detail(&self, id: Uuid) -> Result<Detail> {
        let d: Detail =
            serde_json::from_slice(&self.bytes(&format!("components/{id}/"), &[], JSON_LIMIT)?)?;
        ensure!(d.uuid == id, "Details belong to a different catalog record");
        Ok(d)
    }
    pub fn cad(&self, id: Uuid) -> Result<Cad> {
        let bytes = self.bytes(
            &format!("components/{id}/cad/realize/"),
            &[("tool", "kicad")],
            JSON_LIMIT,
        )?;
        Cad::from_render(id, serde_json::from_slice(&bytes)?)
    }
    pub fn download_pdf(&self, id: Uuid, doc: Uuid, path: &Path) -> Result<()> {
        let bytes = self.bytes(
            &format!("components/{id}/download-pdf/"),
            &[("document_uuid", &doc.to_string())],
            64 << 20,
        )?;
        ensure!(bytes.starts_with(b"%PDF-"), "Datasheets.md returned no PDF");
        let mut output =
            tempfile::NamedTempFile::new_in(path.parent().context("no destination directory")?)?;
        output.write_all(&bytes)?;
        output.persist(path)?;
        Ok(())
    }
}
impl LibrarySource for Catalog {
    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>> {
        self.search_page(query, 0)
    }
    fn search_page(&self, query: &str, offset: usize) -> Result<Vec<LibraryEntry>> {
        Ok(self
            .find(query, offset, SEARCH_LIMIT)?
            .components
            .into_iter()
            .map(|h| LibraryEntry {
                key: h.uuid.to_string(),
                name: format!("{} · {}", h.part_number, h.manufacturer),
            })
            .collect())
    }
    fn resolve(&self, key: &str) -> Result<LibraryPart> {
        let id = key
            .parse()
            .context("expected a Datasheets.md component UUID")?;
        let detail = self.detail(id)?;
        self.cad(id)?.reviewed_preview(&detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::io::Read;

    const SYMBOL: &str =
        include_str!("../../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym");
    const FOOTPRINT: &str =
        include_str!("../../../../fixtures/libraries/copperfold-kicad-sample/CF-AXIAL.kicad_mod");

    fn rendering(id: Uuid) -> Value {
        let member = |kind: &str, name: &str, text: &str| {
            json!({
                "kind":kind,"status":"ok","files":[{"name":name,"sha256":format!("{:x}",Sha256::digest(text.as_bytes()))}]
            })
        };
        json!({"component_uuid":id,"symbol_name":"CF-D2","kicad_sym":SYMBOL,"kicad_mod":FOOTPRINT,
          "manifest":{"metadata":{"manufacturer":"Copperfold","part_number":"CF-D2"},
          "items":[member("symbol","CF-D2.kicad_sym",SYMBOL),member("footprint","CF-AXIAL.kicad_mod",FOOTPRINT)]}})
    }
    fn decode(id: Uuid, v: Value) -> Result<Cad> {
        Cad::from_render(id, serde_json::from_value(v)?)
    }
    #[test]
    fn preview_scopes_geometry_to_record_and_retains_source_rights() {
        let id = Uuid::new_v4();
        let mut wire = rendering(id);
        wire["manifest"]["items"][0]["attribution"] = "Example author".into();
        let cad = decode(id, wire.clone()).unwrap();
        let preview = cad.preview().unwrap();
        assert_eq!(preview, cad.preview().unwrap());
        let origin = preview.symbol.import.as_ref().unwrap();
        assert_eq!(origin.device_key, id.to_string());
        assert_eq!(origin.provider, "datasheets");
        assert!(
            origin
                .source_notice
                .as_ref()
                .unwrap()
                .contains("Example author")
        );
        let dir = tempfile::tempdir().unwrap();
        let sym = cad.symbol.unwrap();
        let path = dir.path().join(sym.download_name());
        sym.save(&path).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut text = String::new();
        zip.by_name("SOURCE.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.contains("Example author"));
        text.clear();
        zip.by_name("CF-D2.kicad_sym")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, SYMBOL);
        let other = Uuid::new_v4();
        assert!(decode(other, wire.clone()).is_err());
        wire["component_uuid"] = json!(other);
        assert_ne!(
            decode(other, wire).unwrap().preview().unwrap().symbol.id,
            preview.symbol.id
        );
    }
    #[test]
    fn conflicting_identity_and_duplicate_members_are_not_selectable() {
        let id = Uuid::new_v4();
        let mut wire = rendering(id);
        let fp = wire["manifest"]["items"][1].clone();
        wire["manifest"]["items"].as_array_mut().unwrap().push(fp);
        let cad = decode(id, wire).unwrap();
        assert!(cad.footprint.is_err());
        assert!(cad.symbol.is_ok());
        let mut hit = Hit {
            uuid: id,
            manufacturer: "Copperfold".into(),
            part_number: "CF-D2".into(),
            category: None,
        };
        assert!(cad.matches(&hit));
        hit.part_number.push('X');
        assert!(!cad.matches(&hit));
    }

    #[test]
    fn missing_or_corrupt_footprint_leaves_symbol_downloadable() {
        let id = Uuid::new_v4();
        for failure in ["missing", "digest", "path"] {
            let mut wire = rendering(id);
            let fp = &mut wire["manifest"]["items"][1];
            match failure {
                "missing" => fp["status"] = "missing".into(),
                "digest" => fp["files"][0]["sha256"] = "bad".into(),
                _ => fp["files"][0]["name"] = "../bad.kicad_mod".into(),
            }
            let cad = decode(id, wire).unwrap();
            assert!(cad.footprint.is_err());
            assert!(cad.preview().is_err());
            assert_eq!(cad.symbol.unwrap().bytes, SYMBOL.as_bytes());
        }
    }

    #[test]
    fn resistor_values_require_matching_record_and_package_evidence() {
        let mut wire = json!({"uuid":Uuid::new_v4(),"metadata":[{"part_number":"R20K","manufacturer":"Example","category":"Chip Resistors","package":"0201"}],"documents":[],
          "param_data":{"package_information":[{"name":"Mounting Type","value":"Surface Mount"},{"name":"Supplier Device Package","value":"RC0201"}],
          "electrical_characteristics":[
          {"name":"Resistance","typ":20000,"unit":"Ohm","_status":"canonical","_pn_derived":{"token":"20K"}},
          {"name":"Tolerance","typ":"±5","unit":"%","_status":"canonical","_pn_derived":{"token":"J"}},
          {"name":"Power","typ":"1/20","unit":"W","_status":"canonical","condition":"Package = RC0201"},
          {"name":"Power","typ":1,"unit":"W","_status":"canonical","condition":"Package = RC1210"}]}});
        let read = |v: &Value| {
            serde_json::from_value::<Detail>(v.clone())
                .unwrap()
                .fixed_resistor()
        };
        let r = read(&wire).unwrap();
        let mut bad = wire.clone();
        bad["metadata"][0]["package"] = "Axial".into();
        assert!(read(&bad).is_none());
        bad["metadata"][0]["package"] = "0805 (2012 Metric)".into();
        assert!(read(&bad).is_none());
        assert_eq!(
            (r.resistance_milliohms, r.tolerance_ppm, r.power_milliwatts),
            (20_000_000, 50_000, 50)
        );
        wire["param_data"]["electrical_characteristics"][3]["condition"] =
            "Package = RC0201".into();
        assert!(read(&wire).is_none());
        wire["param_data"]["electrical_characteristics"][2]["condition"] =
            "Package = RC1210".into();
        wire["param_data"]["electrical_characteristics"][0]["_pn_derived"] = Value::Null;
        assert!(read(&wire).is_none());
    }

    #[test]
    fn reviewed_record_survives_offline_reuse_without_supplier_claims() -> Result<()> {
        use crate::{Command, Coordinate, Engine, assembly, fixture, variants};
        let id = Uuid::new_v4();
        let cad = decode(id, rendering(id))?;
        let mut detail: Detail = serde_json::from_value(json!({
            "uuid":id,"metadata":[{"manufacturer":"Copperfold","part_number":"CF-D2","category":"Fixed Resistors","package":"Axial"}],"documents":[],
            "param_data":{"package_information":[{"name":"Mounting Type","value":"Through Hole"}],
            "electrical_characteristics":[
                {"name":"Resistance","typ":20,"unit":"kOhm","_status":"canonical","_pn_derived":true},
                {"name":"Tolerance","typ":"±1","unit":"%","_status":"canonical","_pn_derived":true},
                {"name":"Power","typ":100,"unit":"mW","_status":"canonical","_pn_derived":true}
            ]}
        }))?;
        let part = cad.reviewed_preview(&detail)?;
        assert_eq!(part.footprint, cad.preview()?.footprint);
        let mut e = Engine::new(fixture::empty_project("Review"));
        e.execute(
            e.revision(),
            Command::ImportLibraryPart {
                part: Box::new(part),
            },
        )?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Review.edaproj");
        for i in 1..=2 {
            eda_format::project_io::save_all(&path, e.snapshot())?;
            e = Engine::new(eda_format::project_io::load_project(&path)?);
            let symbol = e
                .snapshot()
                .symbols
                .symbols
                .iter()
                .find(|s| s.name == "CF-D2")
                .unwrap();
            assert_eq!(placement_value(symbol), "20 kΩ");
            e.execute(
                e.revision(),
                Command::AddComponent {
                    sheet_id: e.snapshot().schematic.sheets[0].id,
                    symbol_id: symbol.id,
                    package_id: None,
                    catalog_part: None,
                    footprint_id: None,
                    designator: format!("R{i}"),
                    value: placement_value(symbol).into(),
                    position: Coordinate {
                        x: (10 * i).to_string(),
                        y: "10".into(),
                        unit: eda_model::Unit::Millimeter,
                    },
                    mirrored: false,
                    rotation: 0,
                    cut_wire: None,
                },
            )?;
        }
        eda_format::project_io::save_all(&path, e.snapshot())?;
        let state = eda_format::project_io::load_project(&path)?;
        for bom in [
            assembly::bom_csv(&state),
            variants::consolidated_bom(&state),
        ] {
            assert!(
                bom.contains("10000,100,") && bom.contains("Copperfold,CF-D2,,"),
                "{bom}"
            );
        }
        // A local offer on the same BOM must retain its own ratings and order.
        use crate::sourcing;
        let local = sourcing::examples().0.remove(1);
        let selection = eda_model::schematic::CatalogPart {
            id: Uuid::new_v4(),
            supplier: local.supplier,
            source: local.source,
            symbol_id: sourcing::FIXED_SYMBOL_ID,
            footprint_id: sourcing::pattern(local.resistor.mount).id,
            order_code: local.offers[0].sku.clone(),
            packing: local.offers[0].packing.clone(),
            resistor: local.resistor,
        };
        let mut mixed = Engine::new(state);
        mixed.execute(
            mixed.revision(),
            Command::AcquireResistor {
                part: Box::new(selection.clone()),
            },
        )?;
        mixed.execute(
            mixed.revision(),
            Command::AddComponent {
                sheet_id: mixed.snapshot().schematic.sheets[0].id,
                symbol_id: selection.symbol_id,
                package_id: None,
                catalog_part: Some(selection.id),
                footprint_id: Some(selection.footprint_id),
                designator: "R3".into(),
                value: selection.resistor.value_label(),
                position: Coordinate {
                    x: "30".into(),
                    y: "10".into(),
                    unit: eda_model::Unit::Millimeter,
                },
                mirrored: false,
                rotation: 0,
                cut_wire: None,
            },
        )?;
        for bom in [
            assembly::bom_csv(mixed.snapshot()),
            variants::consolidated_bom(mixed.snapshot()),
        ] {
            assert!(
                bom.lines()
                    .any(|l| l.contains("Copperfold,CF-D2,,") && l.contains(",10000,100,")),
                "{bom}"
            );
            assert!(
                bom.lines()
                    .any(|l| l.contains(&selection.order_code) && l.contains(",10000,250,")),
                "{bom}"
            );
        }
        detail.metadata[0].part_number.push('X');
        assert!(cad.reviewed_preview(&detail).is_err());
        detail.metadata[0].part_number.pop();
        detail.metadata[0].manufacturer = "Other".into();
        assert!(cad.reviewed_preview(&detail).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "explicit live Datasheets.md contract check"]
    fn public_stm32_downloads_and_preview() -> Result<()> {
        let service = Catalog::default();
        let hit = service
            .find("STM32F103C8T6", 0, 10)?
            .components
            .into_iter()
            .find(|h| h.part_number == "STM32F103C8T6")
            .context("exact part")?;
        let dir = tempfile::tempdir()?;
        let detail = service.detail(hit.uuid)?;
        let doc = detail
            .documents
            .iter()
            .find(|d| d.is_main_datasheet)
            .context("main datasheet")?;
        let path = dir.path().join("stm32.pdf");
        service.download_pdf(hit.uuid, doc.uuid, &path)?;
        assert!(std::fs::read(path)?.starts_with(b"%PDF-"));
        let cad = service.cad(hit.uuid)?;
        let part = cad.preview()?;
        assert_eq!(
            (part.symbol.pins.len(), part.footprint.pads.len()),
            (48, 48)
        );
        for asset in [cad.symbol?, cad.footprint?] {
            let path = dir.path().join(asset.download_name());
            asset.save(&path)?;
            if asset.rights.is_empty() {
                assert_eq!(std::fs::read(path)?, asset.bytes);
            }
        }
        Ok(())
    }
}
