//! Single-device acquisition. The search index supplies candidate order codes,
//! while EasyEDA supplies both models and the authoritative pin/pad mapping.
mod geometry;
mod package;
use super::{LibraryEntry, LibraryPart, LibrarySource};
use anyhow::{Context, Result, ensure};
use eda_model::{Symbol, schematic::ImportOrigin};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, time::Duration};

pub(super) struct Catalog(ureq::Agent);

fn code(s: &str) -> Option<String> {
    let digits = s.trim().strip_prefix(['c', 'C'])?;
    (!digits.is_empty() && digits.len() <= 12 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("C{digits}"))
}

#[derive(Deserialize)]
struct Hit {
    lcsc: u64,
    mfr: String,
    package: Option<String>,
}
#[derive(Deserialize)]
struct Hits {
    components: Vec<Hit>,
}
fn matches(query: &str, bytes: &[u8]) -> Result<Vec<LibraryEntry>> {
    let mut hits: Hits = serde_json::from_slice(bytes).context("unexpected jlcsearch response")?;
    hits.components
        .sort_by_key(|h| !h.mfr.eq_ignore_ascii_case(query));
    let mut seen = BTreeSet::new();
    Ok(hits
        .components
        .into_iter()
        .filter(|h| seen.insert(h.lcsc))
        .map(|h| LibraryEntry {
            key: format!("C{}", h.lcsc),
            name: format!(
                "{} · {} · C{}",
                h.mfr,
                h.package.as_deref().unwrap_or("unspecified package"),
                h.lcsc
            ),
        })
        .collect())
}

impl Catalog {
    pub fn new() -> Self {
        Self(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .into(),
        )
    }
}
impl LibrarySource for Catalog {
    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>> {
        let query = query.trim();
        ensure!(
            (1..=128).contains(&query.len()) && !query.chars().any(char::is_control),
            "enter a part number (up to 128 bytes)"
        );
        if let Some(key) = code(query) {
            return Ok(vec![LibraryEntry {
                name: format!("Look up {key} in EasyEDA"),
                key,
            }]);
        }
        let mut res = self
            .0
            .get("https://jlcsearch.tscircuit.com/api/search")
            .query("q", query)
            .query("limit", "80")
            .call()
            .context(
                "tscircuit part search unavailable. You can enter an LCSC C-number directly",
            )?;
        let bytes = res
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()?;
        matches(query, &bytes)
    }

    fn search_page(&self, query: &str, offset: usize) -> Result<Vec<LibraryEntry>> {
        if offset >= 80 {
            return Ok(Vec::new());
        }
        Ok(self.search(query)?.into_iter().skip(offset).collect())
    }

    fn resolve(&self, key: &str) -> Result<LibraryPart> {
        let key = code(key).context("expected an LCSC part number such as C2838500")?;
        let mut res = self
            .0
            .get(format!("https://easyeda.com/api/products/{key}/components"))
            .query("version", "6.4.19.5")
            .call()
            .with_context(|| format!("EasyEDA lookup failed for {key}"))?;
        let bytes = res
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()?;
        convert(&key, &serde_json::from_slice(&bytes)?).with_context(|| format!("EasyEDA {key}"))
    }
}

fn id(key: &str, kind: &str, number: &str) -> eda_model::Id {
    let hash = Sha256::digest(format!("copperfold/easyeda/{key}\0{kind}\0{number}"));
    uuid::Builder::from_custom_bytes(hash[..16].try_into().unwrap()).into_uuid()
}
fn records(data: &Value) -> Result<impl Iterator<Item = Result<&str>>> {
    let shapes = data["shape"].as_array().context("missing shape array")?;
    ensure!(shapes.len() <= 16384, "too many shapes");
    Ok(shapes
        .iter()
        .map(|v| v.as_str().context("invalid shape record")))
}
fn convert(key: &str, response: &Value) -> Result<LibraryPart> {
    let result = &response["result"];
    ensure!(
        result["lcsc"]["number"].as_str() == Some(key),
        "missing CAD models or mismatched LCSC number"
    );
    let sch = &result["dataStr"];
    let pcb = &result["packageDetail"]["dataStr"];
    ensure!(
        sch["subparts"].as_array().is_none_or(Vec::is_empty)
            && result["subparts"].as_array().is_none_or(Vec::is_empty),
        "multipart EasyEDA device unsupported"
    );
    let mut notes = BTreeSet::new();
    let (pins, artwork) = geometry::symbol(key, sch, &mut notes)?;
    let footprint = package::footprint(key, pcb, &mut notes)?;
    let params = &sch["head"]["c_para"];
    let name = result["title"].as_str().context("missing device name")?;
    let prefix = params["pre"]
        .as_str()
        .context("missing designator prefix")?
        .trim_end_matches('?');
    ensure!(!prefix.is_empty(), "missing designator prefix");
    let mut source_notice = String::new();
    for data in [sch, pcb] {
        if let Some(license) = data["head"]["license"].as_str()
            && !license.is_empty()
            && !source_notice.contains(license)
        {
            if !source_notice.is_empty() {
                source_notice.push('\n');
            }
            source_notice.push_str(license);
        }
    }
    notes.insert(format!(
        "EasyEDA library · {key} · https://easyeda.com · https://lceda.cn/"
    ));
    if let Some(model) = pcb["head"]["c_para"]["3DModel"].as_str() {
        notes.insert(format!(
            "Source references 3D model {model}. Only the 2D models are imported."
        ));
    }
    let revision = Sha256::digest(serde_json::to_vec(&(name, sch, pcb))?);
    let part = LibraryPart {
        symbol: Symbol {
            display: Default::default(),
            view: None,
            id: id(key, "symbol", ""),
            name: name.into(),
            pins,
            annotations: vec![],
            artwork,
            unit: None,
            pin_name_offset: Some(200_000),
            import: Some(ImportOrigin {
                parameters: Default::default(),
                references: Default::default(),
                datasheet_pdf: vec![],
                bodies: vec![],
                spice_models: vec![],
                source_notice: (!source_notice.is_empty()).then_some(source_notice),
                provider: "easyeda".into(),
                device_key: key.into(),
                prefix: prefix.into(),
                revision: format!("{revision:x}"),
                footprint_id: footprint.id,
                alternate_footprint_ids: vec![],
                step_model: None,
            }),
        },
        footprint,
        other_units: vec![],
        alternates: vec![],
        notices: notes.into_iter().collect(),
    };
    part.validate()?;
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Coordinate, Engine, eco, fixture};
    use eda_model::{Point, Unit, schematic::Aperture};
    use serde_json::json;

    // Project-authored records use distinct symbol and package origins and two
    // different physical and SPICE pin numbers.
    fn device() -> Value {
        json!({"result": {
            "lcsc":{"number":"C123"}, "title":"Example IC",
            "dataStr":{"head":{"x":80,"y":60,"c_para":{"pre":"U?"},"license":"Symbol terms"},"shape":[
                "R~75~55~~~10~10~black~1~0~none",
                "P~show~1~20~70~60~180^^70~60^^M70,60h5~red^^1~0~0~0~IN^^1~0~0~0~1^^0~0~0^^0~",
                "P~show~2~30~90~60~0^^90~60^^M90,60h-5~red^^1~0~0~0~OUT^^1~0~0~0~2^^0~0~0^^0~"]},
            "packageDetail":{"dataStr":{"head":{"x":100,"y":200,"c_para":{"package":"Test-2"},"license":"Footprint terms"},"shape":[
                "PAD~RECT~97~198~2~4~1~~1~0~~90~a~0~~Y~0~-100~0.2",
                "PAD~ELLIPSE~103~202~3~3~11~~2~0.5~~0~b~0~~Y~0~~~103,202",
                "SOLIDREGION~5~~M96,197.5 L98,197.5 L98,198.5 L96,198.5 Z~solid"
            ]}}
        }})
    }

    #[test]
    fn query_matches_and_code_lookup() {
        assert_eq!(code(" c123 ").as_deref(), Some("C123"));
        assert!(code("C123/../").is_none());
        let list=matches("TEST",br#"{"components":[{"lcsc":22,"mfr":"TEST-X","package":"DIP"},{"lcsc":33,"mfr":"Test","package":"QFN"},{"lcsc":22,"mfr":"TEST-X","package":"DIP"}]}"#).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].key, "C33");
        assert!(list[0].name.contains("QFN"));
        let source = Catalog::new();
        assert_eq!(source.search("c123").unwrap()[0].key, "C123");
        assert!(source.search("").is_err());
        assert!(source.resolve("some/other/resource").is_err());
    }

    #[test]
    fn place_transfer_and_reopen_with_source_geometry() {
        let part = convert("C123", &device()).unwrap();
        assert_eq!(part, convert("C123", &device()).unwrap());
        assert!(
            crate::appearance::body_candidate(&part.symbol)
                .unwrap()
                .review_only
        );
        let p = &part.footprint.pads[0];
        assert_eq!(
            (p.position, p.width, p.height),
            (Point::new(-300_000, 200_000), 400_000, 200_000)
        );
        assert_eq!(
            p.process.unwrap().paste,
            Aperture::Window {
                width: 200_000,
                height: 100_000,
                radius: 0
            }
        );
        assert_eq!(part.footprint.pads[1].drill, 100_000);
        assert_eq!(part.symbol.pins[0].position, Point::new(-1_000_000, 0));
        assert_eq!(part.symbol.pins[0].number, "1");
        let mut engine = Engine::new(fixture::empty_project("EasyEDA"));
        engine
            .execute(
                engine.revision(),
                Command::ImportLibraryPart {
                    part: Box::new(part.clone()),
                },
            )
            .unwrap();
        engine
            .execute(
                engine.revision(),
                Command::AddComponent {
                    catalog_part: None,
                    package_id: None,
                    mirrored: false,
                    cut_wire: None,
                    footprint_id: None,
                    sheet_id: engine.snapshot().schematic.sheets[0].id,
                    symbol_id: part.symbol.id,
                    position: Coordinate {
                        x: "10".into(),
                        y: "10".into(),
                        unit: Unit::Millimeter,
                    },
                    rotation: 0,
                    designator: "U1".into(),
                    value: "Example IC".into(),
                },
            )
            .unwrap();
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
        engine
            .execute(
                engine.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("Test.edaproj");
        eda_format::project_io::save_all(&file, engine.snapshot()).unwrap();
        let reopened = eda_format::project_io::load_project(&file).unwrap();
        assert!(reopened.symbols.symbols.contains(&part.symbol));
        assert!(reopened.footprints.footprints.contains(&part.footprint));
        assert_eq!(reopened.pcb.pads.len(), 2);
        assert_eq!(
            part.symbol.import.unwrap().source_notice.unwrap(),
            "Symbol terms\nFootprint terms"
        );
    }

    #[test]
    fn curved_pin_one_mark_survives_as_a_closed_legend_outline() {
        let mut r = device();
        let doc = &mut r["result"]["packageDetail"]["dataStr"];
        let x = doc["head"]["x"].as_f64().unwrap();
        let y = doc["head"]["y"].as_f64().unwrap();
        let path = format!("M {x} {y} a 1 1 0 1 0 2 0 a 1 1 0 1 0 -2 0 Z");
        doc["shape"]
            .as_array_mut()
            .unwrap()
            .push(json!(format!("SOLIDREGION~3~~{path}~solid")));
        let part = convert("C123", &r).unwrap();
        let mark = &part.footprint.legend.last().unwrap().vertices;
        assert_eq!(mark.first(), mark.last());
        assert!(mark.len() > 6);
        assert!(mark.iter().any(|p| p.y > 90_000));
        assert!(mark.iter().any(|p| p.y < -90_000));
        let c = geometry::Coordinates::new(&r["result"]["packageDetail"]["dataStr"], true).unwrap();
        assert!(c.path(&path).is_err());
        assert!(c.legend_path("M0 0 L1 0 M3 0 L4 0").is_err());
    }

    #[test]
    fn reject_incomplete_or_unrepresentable_models() {
        let mut r = device();
        assert!(convert("C456", &r).is_err());
        let shapes = &mut r["result"]["packageDetail"]["dataStr"]["shape"];
        shapes[2] = json!("SOLIDREGION~5~~M0,0 L1,0 L1,1 L0,1 Z~solid");
        assert!(
            convert("C123", &r)
                .unwrap_err()
                .to_string()
                .contains("pad center")
        );
        r["result"]["packageDetail"]["dataStr"]["shape"]
            .as_array_mut()
            .unwrap()
            .truncate(1);
        assert!(
            convert("C123", &r)
                .unwrap_err()
                .to_string()
                .contains("unmatched")
        );
        let mut r = device();
        r["result"]["dataStr"]["shape"][0] = json!("R~4");
        assert!(convert("C123", &r).is_err());
    }
}
