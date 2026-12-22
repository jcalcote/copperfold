//! Live Search API results. These do not enter native documents or the offline library.
use anyhow::{Result, anyhow, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

pub const PAGE_SIZE: usize = 20;

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Part {
    pub manufacturer: Option<String>,
    pub manufacturer_part_number: Option<String>,
    pub mouser_part_number: Option<String>,
    pub description: Option<String>,
    pub lifecycle_status: Option<String>,
    pub product_attributes: Option<Vec<Attribute>>,
    pub availability: Option<String>,
    pub product_detail_url: Option<String>,
    pub data_sheet_url: Option<String>,
    pub price_breaks: Option<Vec<Price>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Attribute {
    pub attribute_name: Option<String>,
    pub attribute_value: Option<String>,
}

impl Part {
    /// Require positive package evidence, including any explicit case and mount claims.
    pub fn matches_local(&self, r: &eda_model::schematic::FixedResistor) -> bool {
        use eda_model::schematic::ResistorMount;
        let Some(mpn) = self.manufacturer_part_number.as_deref() else {
            return false;
        };
        let Some(mfr) = self.manufacturer.as_deref() else {
            return false;
        };
        if mpn.trim().is_empty()
            || mfr.trim().is_empty()
            || !mpn.eq_ignore_ascii_case(&r.mpn)
            || !mfr.eq_ignore_ascii_case(&r.manufacturer)
        {
            return false;
        }
        let package = match r.mount {
            ResistorMount::Surface => match super::chip_case(&r.package) {
                Some(case) => case,
                None => return false,
            },
            ResistorMount::Axial if r.package.eq_ignore_ascii_case("Axial") => "Axial",
            _ => return false,
        };
        let mut known = false;
        for attr in self.product_attributes.iter().flatten() {
            let value = attr.attribute_value.as_deref().unwrap_or_default().trim();
            match attr
                .attribute_name
                .as_deref()
                .unwrap_or_default()
                .trim_end_matches(':')
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase()
                .as_str()
            {
                "casecodemm" | "casecodemetric" | "metriccasecode" => {
                    if super::metric_code(package) != Some(value) {
                        return false;
                    }
                    known = true;
                }
                "packagecase"
                | "package"
                | "casecodein"
                | "casecodeimperial"
                | "imperialcasecode"
                | "supplierdevicepackage" => {
                    if !super::package_matches(package, value) {
                        return false;
                    }
                    known = true;
                }
                "mountingstyle" | "mountingtype" | "mount" | "mounting"
                    if !matches!(
                        (r.mount, value),
                        (ResistorMount::Surface, "SMD/SMT" | "Surface Mount" | "SMD")
                            | (ResistorMount::Axial, "Through Hole" | "Through-Hole")
                    ) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        let description = self
            .description
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let tokens = description
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>();
        let through = tokens
            .iter()
            .any(|t| matches!(*t, "axial" | "tht" | "through" | "thru"));
        let surface = tokens
            .iter()
            .any(|t| matches!(*t, "smd" | "smt" | "surface"));
        if (r.mount == ResistorMount::Surface && through)
            || (r.mount == ResistorMount::Axial && surface)
        {
            return false;
        }
        for (index, &token) in tokens.iter().enumerate() {
            if token.eq_ignore_ascii_case(package) {
                if tokens.get(index + 1) == Some(&"metric")
                    || (index > 0 && tokens[index - 1] == "metric")
                {
                    return false;
                }
                known = true;
            } else if token.len() == 4 && token.bytes().all(|b| b.is_ascii_digit()) {
                // Do not interpret a metric suffix as an independent case.
                if index == 0
                    || tokens[index - 1] != package
                    || tokens.get(index + 1) != Some(&"metric")
                    || super::metric_code(package) != Some(token)
                {
                    return false;
                }
            }
        }
        known
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Price {
    pub quantity: u64,
    pub price: String,
    pub currency: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Results {
    pub number_of_result: usize,
    pub parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Response {
    errors: Vec<Value>,
    search_results: Option<Results>,
}

fn request(text: &str, exact: bool, offset: usize) -> Result<(&'static str, Value)> {
    let text = text.trim();
    ensure!(!text.is_empty(), "Enter a keyword or part number");
    Ok(if exact {
        (
            "partnumber",
            json!({"SearchByPartRequest": {"mouserPartNumber":text,"partSearchOptions":"Exact"}}),
        )
    } else {
        (
            "keyword",
            json!({"SearchByKeywordRequest": {"keyword":text,"records":PAGE_SIZE,"startingRecord":offset}}),
        )
    })
}

pub fn search(key: &str, text: &str, exact: bool, offset: usize) -> Result<Results> {
    let (path, body) = request(text, exact, offset)?;
    ensure!(
        !key.trim().is_empty(),
        "Configure your Mouser Search API key in Preferences"
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    // The provider requires a query-string credential. Never propagate request URLs
    // or remote error text, either of which could contain it.
    let mut reply = agent
        .post(format!("https://api.mouser.com/api/v1/search/{path}"))
        .query("apiKey", key)
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|_| anyhow!("Could not contact Mouser. Check the connection and retry."))?;
    match reply.status().as_u16() {
        200 => (),
        401 | 403 => bail!("Mouser denied access. Check your Search API key in Preferences."),
        429 => bail!("Mouser search quota reached. Try again later."),
        status => bail!("Mouser search failed (HTTP {status})."),
    }
    let bytes = reply
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| anyhow!("Could not read Mouser search results"))?;
    parse_page(&bytes, text, exact)
}

fn parse_page(bytes: &[u8], text: &str, exact: bool) -> Result<Results> {
    let mut page = parse(bytes)?;
    if exact {
        page.parts.retain(|part| {
            [
                part.manufacturer_part_number.as_deref(),
                part.mouser_part_number.as_deref(),
            ]
            .into_iter()
            .flatten()
            .any(|n| n.eq_ignore_ascii_case(text.trim()))
        });
        page.number_of_result = page.parts.len();
    }
    Ok(page)
}
fn parse(bytes: &[u8]) -> Result<Results> {
    let reply: Response =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Unexpected Mouser response format"))?;
    ensure!(
        reply.errors.is_empty(),
        "Mouser rejected the search. Check your Search API key and query."
    );
    reply
        .search_results
        .ok_or_else(|| anyhow!("Missing Mouser search results"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_page_and_exact_number_use_distinct_api_methods() {
        let (path, data) = request(" gate ", false, 20).unwrap();
        assert_eq!(path, "keyword");
        assert_eq!(data["SearchByKeywordRequest"]["keyword"], "gate");
        assert_eq!(data["SearchByKeywordRequest"]["startingRecord"], 20);
        let (path, data) = request("AB12", true, 0).unwrap();
        assert_eq!(path, "partnumber");
        assert_eq!(data["SearchByPartRequest"]["partSearchOptions"], "Exact");
        assert!(request(" ", false, 0).is_err());
    }

    #[test]
    fn catalog_rows_keep_display_fields_and_allow_missing_optional_details() {
        let page = parse(
            br#"{
            "Errors":[],
            "SearchResults":{"NumberOfResult":2,"Parts":[
                {"Manufacturer":"Example","ManufacturerPartNumber":"A1","MouserPartNumber":"EX-A1",
                 "PriceBreaks":[{"Quantity":10,"Price":"$0.10","Currency":"USD"}]},
                {"ManufacturerPartNumber":"A2","PriceBreaks":null}
            ]}
        }"#,
        )
        .unwrap();
        assert_eq!(page.number_of_result, 2);
        assert_eq!(page.parts[0].mouser_part_number.as_deref(), Some("EX-A1"));
        assert_eq!(page.parts[0].price_breaks.as_ref().unwrap()[0].quantity, 10);
        assert!(page.parts[1].price_breaks.is_none());
    }

    #[test]
    fn exact_and_keyword_results_require_package_evidence_for_local_handoff() {
        let body=br#"{"Errors":[],"SearchResults":{"NumberOfResult":42,"Parts":[
        {"Manufacturer":"YAGEO","ManufacturerPartNumber":"RC0603FR-0720KL","MouserPartNumber":"XYZ","Description":"Chip resistor 0603","PriceBreaks":[{"Quantity":10,"Price":"$0.19"}],"ProductDetailUrl":"https://example.org/XYZ"},
        {"Manufacturer":"YAGEO","ManufacturerPartNumber":"RC0603FR-0720KLX","Description":"Chip resistor 0603"}]}}"#;
        let page = parse_page(body, "resistor", false).unwrap();
        assert_eq!((page.parts.len(), page.number_of_result), (2, 42));
        let r = &super::super::examples().0[0].resistor;
        assert!(!page.parts[1].matches_local(r));
        for text in ["XYZ", &r.mpn] {
            let mut exact = parse_page(body, text, true).unwrap();
            assert_eq!(exact.parts.len(), 1);
            let part = &mut exact.parts[0];
            assert!(part.matches_local(r));
            assert_eq!(
                part.product_detail_url.as_deref(),
                Some("https://example.org/XYZ")
            );
            assert_eq!(part.price_breaks.as_ref().unwrap()[0].quantity, 10);
            part.description = None;
            assert!(!part.matches_local(r));
            for description in [
                "0603 0805",
                "0603 Metric",
                "0603 through hole",
                "0603 (0201 Metric)",
                "0603 thru-hole",
            ] {
                part.description = Some(description.into());
                assert!(!part.matches_local(r));
            }
            part.description = Some("0603 (1608 Metric)".into());
            assert!(part.matches_local(r));
            part.description = Some("0603".into());
            part.manufacturer = Some("Other".into());
            assert!(!part.matches_local(r));
        }
    }

    #[test]
    fn structured_case_and_mount_must_agree_with_each_other_and_the_description() {
        let r = &super::super::examples().0[0].resistor;
        for (field, value, ok) in [
            ("Case Code - mm", "2012", false),
            ("Case Code - mm", "1608", true),
            ("Package / Case", "0805 (2012 Metric)", false),
            ("Mounting Type", "Through Hole", false),
            ("Mounting Style", "SMD/SMT", true),
        ] {
            let part:Part=serde_json::from_value(json!({
                "Manufacturer":r.manufacturer,"ManufacturerPartNumber":r.mpn,
                "Description":"Chip resistor 0603",
                "ProductAttributes":[{"AttributeName":"Case Code - in","AttributeValue":"0603"},{"AttributeName":field,"AttributeValue":value}]
            })).unwrap();
            assert_eq!(part.matches_local(r), ok, "{field} {value}");
        }
    }

    #[test]
    fn provider_error_is_redacted_and_empty_success_is_distinct() {
        let error = parse(br#"{"Errors":[{"Message":"private-token"}],"SearchResults":null}"#);
        assert!(!error.err().unwrap().to_string().contains("private-token"));
        assert!(
            parse(br#"{"Errors":[],"SearchResults":{"NumberOfResult":0,"Parts":[]}}"#)
                .unwrap()
                .parts
                .is_empty()
        );
    }
}
