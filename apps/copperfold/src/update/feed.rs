//! Only fixed GitHub endpoints can supply release data. A release description
//! is UI text. It cannot select a downloader, executable or trust root.
use super::*;
use ring::signature::{ED25519, UnparsedPublicKey};

const PROJECT: &str = "jcalcote/copperfold";
const HOST: &str = "https://github.com/jcalcote/copperfold/releases";
const MAX: u64 = 512 * 1024 * 1024;
#[cfg(not(update_fixture))]
const KEY: &str = include_str!("../../update-key.hex");
#[cfg(update_fixture)]
const KEY: &str = include_str!(concat!(env!("COPPERFOLD_TEST_FEED"), "/public.hex"));

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    project: String,
    version: String,
    target: String,
    package: String,
    size: u64,
    sha256: String,
}
pub struct Offer {
    pub version: String,
    pub size: u64,
    pub notes: String,
    pub identity: String,
    asset: Asset,
    sha256: String,
}

pub fn stable(value: &str) -> Result<semver::Version> {
    let v = semver::Version::parse(value).context("Invalid release version")?;
    ensure!(
        v.pre.is_empty() && v.build.is_empty(),
        "Expected a stable version"
    );
    Ok(v)
}
fn package(version: &str) -> Result<String> {
    let extension = match TARGET {
        "x86_64-pc-windows-msvc" => ".zip",
        "aarch64-apple-darwin" | "x86_64-unknown-linux-gnu" => ".tar.gz",
        _ => bail!("No package for {TARGET}"),
    };
    Ok(format!("copperfold-{version}-{TARGET}{extension}"))
}
impl Release {
    fn asset(&self, name: &str, limit: u64) -> Result<&Asset> {
        let mut matches = self
            .assets
            .iter()
            .filter(|a| a.name.eq_ignore_ascii_case(name));
        let a = matches
            .next()
            .with_context(|| format!("Missing release asset {name}"))?;
        ensure!(
            matches.next().is_none()
                && a.name == name
                && a.size > 0
                && a.size <= limit
                && a.browser_download_url == format!("{HOST}/download/{}/{name}", self.tag_name),
            "Ambiguous or invalid release asset {name}"
        );
        Ok(a)
    }
    fn verify(self, key: &[u8], mut read: impl FnMut(&Asset) -> Result<Vec<u8>>) -> Result<Offer> {
        let version = self
            .tag_name
            .strip_prefix('v')
            .context("Invalid release tag")?;
        stable(version)?;
        ensure!(
            !self.draft
                && !self.prerelease
                && self.html_url == format!("{HOST}/tag/{}", self.tag_name),
            "Unexpected release identity"
        );
        let name = package(version)?;
        let asset = self.asset(&name, MAX)?.clone();
        let metadata = self.asset(&format!("{name}.json"), 4096)?;
        let signature = self.asset(&format!("{name}.json.sig"), 64)?;
        ensure!(signature.size == 64, "Missing signature bytes");
        let bytes = read(metadata)?;
        let sig = read(signature)?;
        ensure!(
            bytes.len() as u64 == metadata.size
                && UnparsedPublicKey::new(&ED25519, key)
                    .verify(&bytes, &sig)
                    .is_ok(),
            "Release signature could not be verified"
        );
        let m: Manifest = serde_json::from_slice(&bytes)?;
        ensure!(
            m.project == PROJECT
                && m.target == TARGET
                && m.version == version
                && m.package == name
                && m.size == asset.size
                && decode(&m.sha256).is_some(),
            "Signed manifest does not match this release"
        );
        Ok(Offer {
            identity: digest(&bytes),
            version: m.version,
            size: m.size,
            notes: self.body.unwrap_or_default(),
            asset,
            sha256: m.sha256,
        })
    }
}
fn decode(hex: &str) -> Option<Vec<u8>> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect()
}
pub fn check(progress: &Progress) -> Result<Option<Offer>> {
    let mut bytes = Vec::new();
    request(None, progress, &mut bytes)?;
    let r: Release = serde_json::from_slice(&bytes).context("Invalid GitHub release metadata")?;
    if r.draft || r.prerelease {
        return Ok(None);
    }
    let version = r
        .tag_name
        .strip_prefix('v')
        .context("Invalid release tag")?;
    let release = semver::Version::parse(version)?;
    if !release.pre.is_empty() {
        return Ok(None);
    }
    stable(version)?;
    let current = stable(VERSION)?;
    if release < current {
        return Ok(None);
    }
    let key = decode(KEY.trim()).context("This build has no update verification key")?;
    let offer = r.verify(&key, |asset| {
        let mut buf = Vec::new();
        request(Some(asset), progress, &mut buf)?;
        Ok(buf)
    })?;
    progress.active()?;
    install::observe(&offer)?;
    Ok((release > current).then_some(offer))
}

impl Offer {
    pub(super) fn download(&self, progress: &Progress, mut output: File) -> Result<File> {
        request(Some(&self.asset), progress, &mut output)?;
        output.rewind()?;
        ensure!(
            file_hash(&mut output)? == self.sha256,
            "Archive digest mismatch"
        );
        output.rewind()?;
        Ok(output)
    }
}
#[cfg(not(update_fixture))]
fn stream(asset: Option<&Asset>, large: bool) -> Result<Box<dyn Read>> {
    use ureq::Agent;
    let agent: Agent = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent("Copperfold")
        .timeout_global(Some(Duration::from_secs(if large { 300 } else { 10 })))
        .timeout_per_read(Some(Duration::from_secs(10)))
        .build()
        .into();
    let url = asset.map_or(
        "https://api.github.com/repos/jcalcote/copperfold/releases/latest",
        |a| a.browser_download_url.as_str(),
    );
    let mut r = agent
        .get(url)
        .call()
        .context("GitHub unreachable or access denied")?;
    if asset.is_some() && matches!(r.status().as_u16(), 302 | 307) {
        let next = url::Url::parse(
            r.headers()
                .get("location")
                .context("Missing redirect")?
                .to_str()?,
        )?;
        ensure!(
            next.scheme() == "https"
                && next.host_str() == Some("release-assets.githubusercontent.com")
                && next.port().is_none()
                && next.username().is_empty()
                && next.password().is_none(),
            "Unexpected release redirect"
        );
        r = agent
            .get(next.as_str())
            .call()
            .context("Could not download from GitHub")?;
    }
    ensure!(
        r.status().as_u16() == 200,
        "Unexpected GitHub response {}",
        r.status()
    );
    Ok(Box::new(r.into_body().into_reader()))
}
#[cfg(update_fixture)]
fn stream(asset: Option<&Asset>, _: bool) -> Result<Box<dyn Read>> {
    let name = asset.map_or("latest.json", |a| a.name.as_str());
    Ok(Box::new(
        File::open(Path::new(env!("COPPERFOLD_TEST_FEED")).join(name))
            .context("Fixture offline")?,
    ))
}
fn request(asset: Option<&Asset>, progress: &Progress, out: &mut impl Write) -> Result<()> {
    progress.active()?;
    let large = asset.is_some_and(|a| !a.name.ends_with(".json") && !a.name.ends_with(".sig"));
    let mut input = stream(asset, large)?;
    let mut n = 0;
    let mut buf = vec![0; 128 * 1024];
    loop {
        progress.active()?;
        let got = input.read(&mut buf)?;
        if got == 0 {
            break;
        }
        n += got as u64;
        ensure!(
            n <= asset.map_or(1024 * 1024, |a| a.size),
            "Response exceeded size limit"
        );
        out.write_all(&buf[..got])?;
        if large {
            progress.bytes.store(n, Ordering::Relaxed);
            #[cfg(update_fixture)]
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    ensure!(asset.is_none_or(|a| a.size == n), "Incomplete response");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    use serde_json::json;

    #[test]
    fn versions_are_exact_and_stable() {
        assert!(stable("0.10.0").unwrap() > stable("0.9.7").unwrap());
        for invalid in [
            "1",
            "v1.0.0",
            "01.0.0",
            "1.0.1-rc",
            "1.0.1+other",
            "1.0.0/extra",
        ] {
            assert!(stable(invalid).is_err())
        }
    }
    #[test]
    fn release_verification_binds_every_asset_and_identity() {
        let Ok(name) = package("1.2.3") else { return };
        let key = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                .unwrap()
                .as_ref(),
        )
        .unwrap();
        let manifest = json!({"project":PROJECT,"version":"1.2.3","target":TARGET,"size":24,"sha256":digest(b"release"),"package":name});
        let check = |value: &serde_json::Value, flag: &str| -> Result<Offer> {
            let bytes = serde_json::to_vec(value)?;
            let mut sig = key.sign(&bytes).as_ref().to_vec();
            let mut assets = [("", 24), (".json", bytes.len() as u64), (".json.sig", 64)]
                .map(|(suffix, size)| Asset {
                    name: format!("{name}{suffix}"),
                    size,
                    browser_download_url: format!("{HOST}/download/v1.2.3/{name}{suffix}"),
                })
                .to_vec();
            match flag {
                "missing" => {
                    assets.pop();
                }
                "duplicate" => assets.push(assets[0].clone()),
                "duplicate signature" => assets.push(assets[2].clone()),
                "duplicate manifest" => assets.push(assets[1].clone()),
                "wrong size" => assets[0].size += 1,
                "oversize" => assets[0].size = MAX + 1,
                "other URL" => assets[1].browser_download_url.push('?'),
                "truncated" => assets[1].size += 1,
                "signature" => sig[0] ^= 1,
                _ => {}
            }
            let r = Release {
                tag_name: "v1.2.3".into(),
                draft: flag == "draft",
                prerelease: flag == "prerelease",
                html_url: format!("{HOST}/tag/v1.2.3"),
                body: Some("<a>literal</a>".to_string()),
                assets,
            };
            r.verify(key.public_key().as_ref(), |a| {
                assert!(a.name.ends_with(".sig") || a.name.ends_with(".json"));
                Ok(if a.name.ends_with(".sig") {
                    sig.clone()
                } else {
                    bytes.clone()
                })
            })
        };
        assert_eq!(check(&manifest, "").unwrap().notes, "<a>literal</a>");
        for flag in [
            "missing",
            "duplicate",
            "duplicate manifest",
            "duplicate signature",
            "wrong size",
            "oversize",
            "other URL",
            "truncated",
            "signature",
            "draft",
            "prerelease",
        ] {
            assert!(check(&manifest, flag).is_err(), "{flag}");
        }
        for field in ["target", "project", "sha256", "version", "package", "other"] {
            let mut wrong = manifest.clone();
            wrong[field] = json!("wrong");
            assert!(check(&wrong, "").is_err(), "{field}");
        }
    }
}
