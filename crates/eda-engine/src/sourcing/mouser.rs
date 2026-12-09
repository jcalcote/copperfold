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
    pub availability: Option<String>,
    pub product_detail_url: Option<String>,
    pub data_sheet_url: Option<String>,
    pub price_breaks: Option<Vec<Price>>,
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
    parse(&bytes)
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
