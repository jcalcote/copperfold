//! DigiKey Product Information v4. Production distribution is pending provider clarification.
use super::*;
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Sandbox,
    Production,
}

impl Environment {
    fn settings(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Sandbox => (
                "https://sandbox-api.digikey.com",
                "DIGIKEY_CLIENT_ID",
                "DIGIKEY_CLIENT_SECRET",
                "digikey-product-information-sandbox",
            ),
            Self::Production => (
                "https://api.digikey.com",
                "DIGIKEY_PRODUCTION_CLIENT_ID",
                "DIGIKEY_PRODUCTION_CLIENT_SECRET",
                "digikey-product-information-production",
            ),
        }
    }
}
const PAGE: usize = 20;
const CHIP: &str = "52";
const THROUGH: &str = "53";
pub struct DigiKey {
    host: String,
    agent: ureq::Agent,
    client: String,
    token: String,
}
impl DigiKey {
    pub fn sandbox() -> Result<Self> {
        Self::open(Environment::Sandbox)
    }
    pub fn open(environment: Environment) -> Result<Self> {
        let (host, id_var, secret_var, _wallet_service) = environment.settings();
        let read_env = |key| match std::env::var(key) {
            Ok(s) => Ok(Some(s)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(anyhow!("Invalid environment value for {key}")),
        };
        let credentials = match (read_env(id_var)?, read_env(secret_var)?) {
            (Some(client_id), Some(client_secret)) => Credentials {
                client_id,
                client_secret,
            },
            #[cfg(target_os = "linux")]
            (None, None) => wallet_credentials(_wallet_service)?,
            _ => bail!("Set both {id_var} and {secret_var} for this DigiKey application"),
        };
        ensure!(
            !credentials.client_id.trim().is_empty()
                && !credentials.client_secret.trim().is_empty(),
            "Both DigiKey credentials are required"
        );
        Self::connect(host, credentials.client_id, credentials.client_secret)
    }
    fn connect(host: &str, client: String, secret: String) -> Result<Self> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        static CACHE: OnceLock<Mutex<Option<CachedToken>>> = OnceLock::new();
        let mut cache = CACHE
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| anyhow!("Token cache unavailable"))?;
        let token = if let Some(c) = cache
            .as_ref()
            .filter(|c| c.host == host && c.client == client && c.until > Instant::now())
        {
            c.token.clone()
        } else {
            let response = agent
                .post(format!("{host}/v1/oauth2/token"))
                .send_form([
                    ("grant_type", "client_credentials"),
                    ("client_id", &client),
                    ("client_secret", &secret),
                ])
                .context("DigiKey token request failed")?;
            let data = read(response)?;
            let token = data["access_token"]
                .as_str()
                .context("No access token in DigiKey response")?
                .to_owned();
            let seconds = data["expires_in"]
                .as_u64()
                .or_else(|| data["expires_in"].as_str()?.parse().ok())
                .unwrap_or(0)
                .saturating_sub(30)
                .min(86400);
            *cache = Some(CachedToken {
                host: host.into(),
                client: client.clone(),
                token: token.clone(),
                until: Instant::now() + Duration::from_secs(seconds),
            });
            token
        };
        Ok(Self {
            host: host.into(),
            agent,
            client,
            token,
        })
    }
    fn keyword(&self, body: &Value) -> Result<Value> {
        read(
            self.agent
                .post(format!("{}/products/v4/search/keyword", self.host))
                .header("Authorization", format!("Bearer {}", self.token))
                .header("X-DIGIKEY-Client-Id", &self.client)
                .header("Content-Type", "application/json")
                .send(body.to_string())
                .context("DigiKey Product Information V4 keyword search failed")?,
        )
    }
}
#[derive(serde::Deserialize)]
struct Credentials {
    client_id: String,
    client_secret: String,
}

#[cfg(target_os = "linux")]
fn wallet_credentials(service: &str) -> Result<Credentials> {
    use std::process::{Command, Stdio};
    let lookup = Command::new("secret-tool")
        .args([
            "lookup",
            "application",
            "org.copperfold.Copperfold",
            "service",
            service,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .context(
            "Linux wallet unavailable. Set the credentials for the selected DigiKey environment",
        )?;
    ensure!(
        lookup.status.success(),
        "Set up the selected DigiKey credentials in your Linux wallet or supply them through the environment"
    );
    serde_json::from_slice(&lookup.stdout)
        .map_err(|_| anyhow!("Invalid DigiKey credential entry in the Linux wallet"))
}

struct CachedToken {
    host: String,
    client: String,
    token: String,
    until: Instant,
}
fn read(mut response: ureq::http::Response<ureq::Body>) -> Result<Value> {
    Ok(serde_json::from_slice(
        &response
            .body_mut()
            .with_config()
            .limit(12 * 1024 * 1024)
            .read_to_vec()?,
    )?)
}
fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn tolerance(s: &str) -> Option<u32> {
    scaled_decimal(
        s.trim()
            .trim_start_matches("±")
            .trim_end_matches('%')
            .trim(),
        10_000,
    )?
    .try_into()
    .ok()
}
pub(crate) fn power(s: &str) -> Option<u32> {
    let s = s.split(',').next()?.trim();
    let (val, scale) = if let Some(mw) = s.strip_suffix("mW") {
        (mw, 1)
    } else {
        (s.strip_suffix('W')?, 1000)
    };
    let value = val.trim();
    if let Some((n, d)) = value.split_once('/') {
        let d = d.parse::<u64>().ok()?;
        let n = scaled_decimal(n, scale)?;
        if d == 0 || !n.is_multiple_of(d) {
            return None;
        }
        return (n / d).try_into().ok();
    }
    scaled_decimal(value, scale)?.try_into().ok()
}
fn in_category(category: &Value, id: i64) -> bool {
    category["CategoryId"].as_i64() == Some(id)
        || rows(&category["ChildCategories"])
            .iter()
            .any(|child| in_category(child, id))
}
fn product(v: &Value) -> Option<Product> {
    let params = rows(&v["Parameters"]);
    let param =
        |name: &str| params.iter().find(|p| p["ParameterText"] == name)?["ValueText"].as_str();
    let package = param("Package / Case")?;
    let mount = if in_category(&v["Category"], 53) && package.eq_ignore_ascii_case("Axial") {
        ResistorMount::Axial
    } else if in_category(&v["Category"], 52) {
        ResistorMount::Surface
    } else {
        return None;
    };
    let resistor = FixedResistor {
        manufacturer: v["Manufacturer"]["Name"].as_str()?.into(),
        mpn: v["ManufacturerProductNumber"].as_str()?.into(),
        resistance_milliohms: resistance(param("Resistance")?)?,
        tolerance_ppm: tolerance(param("Tolerance")?)?,
        power_milliwatts: power(param("Power (Watts)")?)?,
        package: package.into(),
        mount,
    };
    let offers: Vec<_> = rows(&v["ProductVariations"])
        .iter()
        .filter_map(|o| {
            Some(Offer {
                sku: o["DigiKeyProductNumber"].as_str()?.into(),
                packing: o["PackageType"]["Name"].as_str()?.into(),
            })
        })
        .collect();
    if offers.is_empty() {
        return None;
    }
    Some(Product {
        supplier: "DigiKey".into(),
        resistor,
        offers,
        source: v["ProductUrl"]
            .as_str()
            .unwrap_or("DigiKey Product Information v4")
            .into(),
    })
}
fn keyword_request(
    keyword: &str,
    category: &str,
    limit: usize,
    offset: usize,
    params: Vec<Value>,
) -> Value {
    let mut filters = json!({"CategoryFilter":[{"Id":category}]});
    if !params.is_empty() {
        filters["ParameterFilterRequest"] =
            json!({"CategoryFilter":{"Id":category},"ParameterFilters":params});
    }
    json!({"Keywords":keyword,"Limit":limit,"Offset":offset,"FilterOptionsRequest":filters})
}
fn result_count(data: &Value) -> Result<usize> {
    if let Some(total) = data["ProductsCount"].as_u64() {
        return Ok(usize::try_from(total)?);
    }
    // Product Information omits ProductsCount when a valid query has no matches.
    ensure!(
        data.get("ProductsCount").is_none()
            && data["Products"].as_array().is_some_and(Vec::is_empty),
        "Missing DigiKey result count"
    );
    Ok(0)
}
fn param_filters(data: &Value, q: &Query, category: &str) -> Result<Option<Vec<Value>>> {
    let mut result = vec![];
    for (name, wanted) in [
        ("Resistance", resistance(&q.text).is_some()),
        ("Tolerance", q.tolerance_ppm.is_some()),
        ("Power (Watts)", q.power_milliwatts.is_some()),
        (
            "Package / Case",
            !q.package.is_empty() || category == THROUGH,
        ),
    ] {
        if !wanted {
            continue;
        }
        let options = rows(&data["FilterOptions"]["ParametricFilters"]);
        let Some(f) = options.iter().find(|f| {
            f["ParameterName"] == name
                && f["Category"]["Id"]
                    .as_i64()
                    .is_none_or(|n| n.to_string() == category)
        }) else {
            if result_count(data)? == 0 {
                return Ok(None);
            }
            bail!("DigiKey did not return the {name} filter for this category");
        };
        let mut values = vec![];
        for v in rows(&f["FilterValues"]) {
            let Some(s) = v["ValueName"].as_str() else {
                continue;
            };
            let matches = match name {
                "Resistance" => resistance(s) == resistance(&q.text),
                "Tolerance" => tolerance(s) == q.tolerance_ppm,
                "Power (Watts)" => power(s) == q.power_milliwatts,
                _ => {
                    package_matches(&q.package, s)
                        && (category != THROUGH || s.eq_ignore_ascii_case("Axial"))
                }
            };
            if matches {
                values.push(
                    json!({"Id":v["ValueId"].as_str().context("Missing DigiKey filter value ID")?}),
                );
            }
        }
        if values.is_empty() {
            return Ok(None);
        }
        result.push(json!({"ParameterId":f["ParameterId"].as_i64().context("Missing DigiKey parameter ID")?,"FilterValues":values}));
    }
    Ok(Some(result))
}
impl Supplier for DigiKey {
    fn search(&self, q: &Query, offset: usize) -> Result<Page> {
        let ohms = resistance(&q.text).context("Enter a resistance, or use Exact part number")?;
        // DigiKey keyword search indexes the scaled label shown in its catalog.
        let (scale, unit) = match ohms {
            1_000_000_000.. => (1_000_000_000., "MOhms"),
            1_000_000.. => (1_000_000., "kOhms"),
            1..1000 => (1., "mOhms"),
            _ => (1000., "Ohms"),
        };
        let keyword = format!("{} {unit}", ohms as f64 / scale);
        let categories: &[&str] = match q.mount {
            Some(ResistorMount::Surface) => &[CHIP],
            Some(ResistorMount::Axial) => &[THROUGH],
            None => &[CHIP, THROUGH],
        };
        let mut page = Page::default();
        let mut skip = offset;
        let mut used = 0;
        for &cat in categories {
            let meta = self.keyword(&keyword_request(&keyword, cat, 1, 0, vec![]))?;
            let Some(params) = param_filters(&meta, q, cat)? else {
                continue;
            };
            let available = PAGE - used;
            let data = self.keyword(&keyword_request(
                &keyword,
                cat,
                available.max(1),
                skip,
                params,
            ))?;
            let count = result_count(&data)?;
            if skip >= count {
                skip -= count;
                continue;
            }
            let products = rows(&data["Products"]);
            let take = products.len().min(available);
            for v in &products[..take] {
                if let Some(p) = product(v).filter(|p| q.accepts(p)) {
                    merge_product(&mut page.products, p);
                } else {
                    page.skipped += 1;
                }
            }
            used += take;
            if skip + take < count {
                ensure!(
                    used > 0,
                    "DigiKey returned an empty page before the end of the results"
                );
                page.next = Some(offset + used);
                break;
            }
            skip = 0;
        }
        Ok(page)
    }
    fn lookup(&self, number: &str) -> Result<Page> {
        let n = number.trim();
        ensure!(!n.is_empty(), "Enter an exact MPN or DigiKey order code");
        let path = n
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect::<String>();
        let data = read(
            self.agent
                .get(format!(
                    "{}/products/v4/search/{path}/productdetails",
                    self.host
                ))
                .header("Authorization", format!("Bearer {}", self.token))
                .header("X-DIGIKEY-Client-Id", &self.client)
                .call()
                .context("DigiKey Product Information V4 part lookup failed")?,
        )?;
        let mut p = product(&data["Product"]).context(
            "DigiKey returned no supported fixed-resistor record with orderable variations",
        )?;
        ensure!(
            p.resistor.mpn.eq_ignore_ascii_case(n)
                || p.offers.iter().any(|o| o.sku.eq_ignore_ascii_case(n)),
            "DigiKey did not return an exact match"
        );
        p.offers.sort_by_key(|o| !o.sku.eq_ignore_ascii_case(n));
        Ok(Page {
            products: vec![p],
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_resistance_without_confusing_milliohms_with_megohms() {
        for (s, value) in [
            ("20k", 20_000_000),
            ("20 kOhms", 20_000_000),
            ("4K7", 4_700_000),
            ("4R7", 4700),
            ("0.1 MΩ", 100_000_000),
            ("100 mOhms", 100),
            ("0 Ω", 0),
        ] {
            assert_eq!(resistance(s), Some(value));
        }
        assert_eq!(resistance("311-20.0KHRCT-ND"), None);
    }
    #[test]
    fn sends_returned_parameter_ids_and_category_before_paging() {
        let facet = |id, name, vid, value| json!({"Category":{"Id":52},"ParameterName":name,"ParameterId":id,"FilterValues":[{"ValueId":vid,"ValueName":value}]});
        let response = json!({"ProductsCount":1200,"FilterOptions":{"ParametricFilters":[facet(1,"Resistance","a","20 kOhms"),facet(2,"Tolerance","b","±1%"),facet(3,"Power (Watts)","c","0.1W, 1/10W"),facet(4,"Package / Case","d","0603 (1608 Metric)")]}});
        let mut q = Query {
            text: "20k".into(),
            package: "0603".into(),
            mount: Some(ResistorMount::Surface),
            power_milliwatts: Some(100),
            tolerance_ppm: Some(10000),
        };
        let params = param_filters(&response, &q, CHIP).unwrap().unwrap();
        let req = keyword_request("20000 ohms", CHIP, 20, 40, params);
        assert_eq!(req["Offset"], 40);
        let filters = &req["FilterOptionsRequest"]["ParameterFilterRequest"];
        assert_eq!(filters["CategoryFilter"]["Id"], CHIP);
        assert_eq!(
            filters["ParameterFilters"][2],
            json!({"ParameterId":3,"FilterValues":[{"Id":"c"}]})
        );
        q.text = "22k".into();
        assert!(param_filters(&response, &q, CHIP).unwrap().is_none());
    }
    #[test]
    fn product_response_keeps_packaging_separate_and_omits_volatile_data() {
        let val = |k, v| json!({"ParameterText":k,"ValueText":v});
        let choice = |sku, name| json!({"DigiKeyProductNumber":sku,"PackageType":{"Name":name}});
        let data = json!({"Manufacturer":{"Name":"Example"},"ManufacturerProductNumber":"R1-20K","ProductUrl":"https://example.test/R1","UnitPrice":0.5,"Category":{"CategoryId":52},"Parameters":[val("Package / Case","0603"),val("Power (Watts)","0.1W, 1/10W"),val("Tolerance","±1%"),val("Resistance","20 kOhms")],"ProductVariations":[choice("A-CT","Cut Tape"),choice("A-TR","Reel")]});
        let p = product(&data).unwrap();
        assert_eq!(p.resistor.power_milliwatts, 100);
        assert_eq!(p.offers.len(), 2);
        let mut bad = data;
        bad["Parameters"][0] = val("Package / Case", "Axial");
        bad["Parameters"][1] = val("Power (Watts)", "-");
        assert!(product(&bad).is_none());
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    #[ignore = "requires a designer-owned DigiKey sandbox application"]
    fn live_sandbox_product_information() -> Result<()> {
        let api = DigiKey::sandbox()?;
        let data = api.keyword(&keyword_request("20000 ohms", CHIP, 1, 0, vec![]))?;
        ensure!(
            data["Products"].is_array() && data["ProductsCount"].is_u64(),
            "Product Information did not return a keyword-search result"
        );
        Ok(())
    }

    #[test]
    #[ignore = "reads from production using the maintainer's local credentials"]
    fn live_production_resistor_search() -> Result<()> {
        let api = DigiKey::open(Environment::Production)?;
        for (mount, package, power, sku) in [
            (ResistorMount::Surface, "0603", 100, "311-20.0KHRCT-ND"),
            (ResistorMount::Axial, "Axial", 250, "20.0KXBK-ND"),
        ] {
            let query = Query {
                text: "20k".into(),
                mount: Some(mount),
                package: package.into(),
                power_milliwatts: Some(power),
                tolerance_ppm: Some(10_000),
            };
            let exact = api.lookup(sku)?;
            ensure!(
                exact
                    .products
                    .first()
                    .is_some_and(|p| query.accepts(p) && p.offers[0].sku == sku),
                "Unexpected part returned for {sku}"
            );
            let page = api.search(&query, 0)?;
            ensure!(
                !page.products.is_empty() && page.products.iter().all(|p| query.accepts(p)),
                "No matching {package} resistors"
            );
            println!(
                "{package}: {} manufacturer parts on first page",
                page.products.len()
            );
        }
        Ok(())
    }

    #[test]
    fn authenticated_requests_filter_before_paging_and_select_exact_order_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let parameter = |name, value| json!({"ParameterText":name,"ValueText":value});
            let product = json!({"Category":{"CategoryId":2,"ChildCategories":[{"CategoryId":52}]},"Manufacturer":{"Name":"Example"},"ManufacturerProductNumber":"R-20K","Parameters":[
                parameter("Resistance","20 kOhms"),parameter("Tolerance","±1%"),parameter("Power (Watts)","100mW"),parameter("Package / Case","0603")],
                "ProductVariations":[{"DigiKeyProductNumber":"REEL","PackageType":{"Name":"Tape & reel"}},{"DigiKeyProductNumber":"CT/1","PackageType":{"Name":"Cut tape"}}]});
            for step in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut input = BufReader::new(&mut stream);
                let mut method = String::new();
                input.read_line(&mut method).unwrap();
                let mut headers = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    input.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let line = line.to_ascii_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    headers.push_str(&line);
                }
                let mut body = vec![0; length];
                input.read_exact(&mut body).unwrap();
                if step > 0 {
                    assert!(headers.contains("authorization: bearer demo-token"));
                    assert!(headers.contains("x-digikey-client-id: demo-client"));
                }
                let response=match step {
                    0=>{assert!(method.starts_with("POST /v1/oauth2/token "));let form=String::from_utf8(body).unwrap();assert!(form.contains("grant_type=client_credentials") && form.contains("client_secret=demo-secret"));json!({"access_token":"demo-token","expires_in":600})}
                    1=>{assert!(method.starts_with("POST /products/v4/search/keyword "));json!({"ProductsCount":27,"FilterOptions":{"ParametricFilters":[{"ParameterId":5,"ParameterName":"Resistance","Category":{"Id":52},"FilterValues":[{"ValueName":"20 kOhms","ValueId":"20K"}]}]}})}
                    2=>{let req:Value=serde_json::from_slice(&body).unwrap();assert_eq!(req["Offset"],20);assert_eq!(req["FilterOptionsRequest"]["ParameterFilterRequest"]["ParameterFilters"][0]["FilterValues"][0]["Id"],"20K");json!({"ProductsCount":21,"Products":[product.clone()]})}
                    _=>{assert!(method.starts_with("GET /products/v4/search/CT%2F1/productdetails "));json!({"Product":product.clone()})}
                }.to_string();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",response.len(),response).unwrap();
            }
        });
        let client = DigiKey::connect(&host, "demo-client".into(), "demo-secret".into()).unwrap();
        let page = client
            .search(
                &Query {
                    text: "20k".into(),
                    mount: Some(ResistorMount::Surface),
                    ..Default::default()
                },
                20,
            )
            .unwrap();
        assert_eq!(page.products.len(), 1);
        assert!(page.next.is_none());
        let exact = client.lookup("CT/1").unwrap();
        assert_eq!(exact.products[0].offers[0].sku, "CT/1");
        assert_eq!(exact.products[0].resistor, page.products[0].resistor);
        server.join().unwrap();
    }
}
