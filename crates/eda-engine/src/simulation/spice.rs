//! Parse a deliberately small numeric SPICE dialect. A downloaded file is data.
//! Only allow-listed devices, generated identifiers and parsed numbers reach ngspice.
mod expand;
use super::*;
pub use eda_model::schematic::SpiceAsset;
use sha2::{Digest, Sha256};
use std::io::Read;

pub const LIMIT: usize = 256 * 1024;
pub const EXTENSIONS: &[&str] = &[
    "lib", "mod", "mdl", "ckt", "sub", "cir", "sp", "spi", "spice",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub asset: SpiceAsset,
    pub pins: Vec<String>,
    pub reviewed: bool,
}

#[derive(Debug)]
pub struct Definition {
    pub name: String,
    pub terminals: Vec<String>,
    devices: Vec<Device>,
    models: BTreeMap<String, Primitive>,
}
#[derive(Debug)]
struct Device {
    id: String,
    kind: char,
    nodes: Vec<String>,
    value: String,
}
#[derive(Debug, Clone)]
struct Primitive {
    kind: &'static str,
    pins: &'static [&'static str],
    device: char,
    params: String,
}

pub fn read(path: &Path) -> Result<Vec<SpiceAsset>> {
    let mut text = String::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)?;
    discover(
        path.file_name()
            .and_then(|s| s.to_str())
            .context("Missing model filename")?,
        &text,
    )
}

pub fn discover(source: &str, text: &str) -> Result<Vec<SpiceAsset>> {
    ensure!(!source.trim().is_empty(), "Missing SPICE source");
    let defs = parse(text).with_context(|| format!("Cannot parse {source}"))?;
    let sha256 = format!("{:x}", Sha256::digest(text.as_bytes()));
    Ok(defs
        .into_iter()
        .map(|d| SpiceAsset {
            pin_hints: Default::default(),
            source: source.into(),
            sha256: sha256.clone(),
            definition: d.name,
            contents: text.into(),
        })
        .collect())
}
pub fn definition(asset: &SpiceAsset) -> Result<Definition> {
    ensure!(
        !asset.source.trim().is_empty() && asset.contents.len() <= LIMIT,
        "Missing source or oversized model"
    );
    ensure!(
        asset.sha256 == format!("{:x}", Sha256::digest(asset.contents.as_bytes())),
        "SPICE source digest mismatch"
    );
    let defs = parse(&asset.contents)?;

    defs.into_iter()
        .find(|d| d.name == asset.definition)
        .context("Model definition missing")
}

impl Definition {
    // Current KiCad imports store terminal names. Older experiments may
    // store one-based positions. A numeric name always wins over a position.
    fn hint<'a>(&self, asset: &'a SpiceAsset, i: usize) -> Option<&'a String> {
        asset.pin_hints.get(&self.terminals[i]).or_else(|| {
            let number = (i + 1).to_string();
            if self.terminals.contains(&number) {
                None
            } else {
                asset.pin_hints.get(&number)
            }
        })
    }
}
impl Assignment {
    pub fn suggest(asset: SpiceAsset, part: &Part) -> Result<Self> {
        let d = definition(&asset)?;
        let mut used = BTreeSet::new();
        let mut pins: Vec<_> = d
            .terminals
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let number = (i + 1).to_string();
                if let Some(hint) = d.hint(&asset, i) {
                    hint.clone()
                } else if part.pins.contains_key(name) {
                    name.clone()
                } else if part.pins.contains_key(&number) {
                    number
                } else {
                    String::new()
                }
            })
            .collect();
        // Hints and named pins take precedence. A positional fallback must
        // never silently introduce a second target or a MOS body tie.
        for priority in 0..3 {
            for (i, (terminal, pin)) in d.terminals.iter().zip(&mut pins).enumerate() {
                let hinted = d.hint(&asset, i).is_some();
                let rank = if hinted {
                    0
                } else if terminal == pin {
                    1
                } else {
                    2
                };
                if rank == priority && !used.insert(pin.clone()) {
                    pin.clear();
                }
            }
        }
        Ok(Self {
            asset,
            pins,
            reviewed: false,
        })
    }
    /// Library suggestions may be overridden. Keep divergences visible even
    /// after an experiment was explicitly reviewed.
    pub fn mapping_warnings(&self, def: &Definition) -> Vec<String> {
        def.terminals
            .iter()
            .zip(&self.pins)
            .enumerate()
            .filter_map(|(index, (terminal, actual))| {
                let suggested = def.hint(&self.asset, index)?;
                (actual != suggested).then(|| {
                    format!(
                        "{terminal} maps to pin {actual}. Library mapping specifies {suggested}."
                    )
                })
            })
            .collect()
    }
    pub(super) fn validate(&self) -> Result<Definition> {
        let d = definition(&self.asset)?;
        ensure!(
            d.valid_mapping(&self.pins),
            "Assign a distinct schematic pin to every model terminal"
        );
        ensure!(
            self.reviewed,
            "Review the SPICE definition and terminal mapping"
        );
        Ok(d)
    }
}

fn ident(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.len() <= 96
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b)),
        "Unsupported SPICE identifier {s}"
    );
    Ok(())
}

/// Analysis fields follow SPICE suffix rules, unlike component markings.
pub fn analysis_number(s: &str) -> Result<f64> {
    numeric(&s.trim().replace(['µ', 'μ'], "U").to_ascii_uppercase())
}

fn numeric(s: &str) -> Result<f64> {
    let end = s.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
    let multiplier = match &s[end..] {
        "" => 1.,
        "T" => 1e12,
        "G" => 1e9,
        "MEG" => 1e6,
        "K" => 1e3,
        "M" => 1e-3,
        "U" => 1e-6,
        "N" => 1e-9,
        "P" => 1e-12,
        "F" => 1e-15,
        _ => bail!("Unsupported SPICE value {s}"),
    };
    let x = s[..end]
        .parse::<f64>()
        .context("Expected a numeric SPICE parameter")?
        * multiplier;
    ensure!(x.is_finite(), "Non-finite SPICE value");
    Ok(x)
}
fn primitive(kind: &str, attrs: &[&str]) -> Result<Primitive> {
    let (kind, device, pins, keys): (&'static str, char, &'static [&'static str], &str) = match kind
    {
        "NJF" | "PJF" => (
            if kind == "NJF" { "NJF" } else { "PJF" },
            'J',
            &["D", "G", "S"],
            "VTO BETA LAMBDA RD RS CGS CGD PB IS FC B KF AF TNOM",
        ),
        "SW" => ("SW", 'S', &["P", "N", "CP", "CN"], "RON ROFF VT VH"),
        "CSW" => ("CSW", 'W', &[], "RON ROFF IT IH"),
        "D" => (
            "D",
            'D',
            &["A", "K"],
            "IS N RS TT CJO VJ M EG XTI KF AF FC BV IBV TNOM",
        ),
        "NPN" | "PNP" => (
            if kind == "NPN" { "NPN" } else { "PNP" },
            'Q',
            &["C", "B", "E"],
            "IS BF NF VAF IKF ISE NE BR NR VAR IKR ISC NC RB IRB RBM RE RC CJE VJE MJE TF XTF VTF ITF PTF CJC VJC MJC XCJC TR CJS VJS MJS XTB EG XTI KF AF FC TNOM",
        ),
        "NMOS" | "PMOS" => (
            if kind == "NMOS" { "NMOS" } else { "PMOS" },
            'M',
            &["D", "G", "S", "B"],
            "LEVEL VTO KP GAMMA PHI LAMBDA RD RS CBD CBS IS PB CGSO CGDO CGBO RSH CJ MJ CJSW MJSW JS TOX LD UO FC TNOM",
        ),
        _ => bail!("Unsupported .MODEL type {kind}"),
    };
    ensure!(
        attrs.len().is_multiple_of(2),
        "Expected parameter=value pairs"
    );
    let mut used = BTreeSet::new();
    let mut params = String::new();
    for pair in attrs.as_chunks::<2>().0 {
        let key = pair[0];
        ensure!(
            keys.split_whitespace().any(|k| k == key) && used.insert(key),
            "Unknown or repeated {kind} parameter {key}"
        );
        let v = numeric(pair[1])?;
        if key == "LEVEL" {
            ensure!(v == 1., "Only level 1 MOS models supported")
        }
        if matches!(key, "RON" | "ROFF" | "IS" | "N" | "BF" | "BR" | "KP") {
            ensure!(v > 0., "{key} must be positive")
        }
        params += &format!(" {key}={v:e}");
    }
    Ok(Primitive {
        kind,
        device,
        pins,
        params,
    })
}

fn parse(text: &str) -> Result<Vec<Definition>> {
    ensure!(text.len() <= LIMIT, "Model exceeds 256 KiB");
    let mut lines: Vec<String> = vec![];
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        ensure!(
            !line.contains('\0'),
            "Expected UTF-8 text at line {}",
            index + 1
        );
        let line = line.split(';').next().unwrap_or_default().trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            let prev = lines.last_mut().context("Orphan SPICE continuation")?;
            prev.push(' ');
            prev.push_str(rest);
        } else {
            let cmd = line.split_whitespace().next().unwrap();
            if cmd.starts_with('.') {
                ensure!(
                    matches!(
                        cmd.to_ascii_uppercase().as_str(),
                        ".MODEL" | ".SUBCKT" | ".ENDS" | ".PARAM"
                    ),
                    "Unsupported {cmd} at line {}",
                    index + 1
                );
            }
            lines.push(line.into())
        }
    }
    ensure!(lines.len() <= 4096, "Too many SPICE statements");
    let mut globals = BTreeMap::new();
    let mut subs = vec![];
    let mut current: Option<Definition> = None;
    let mut names = BTreeSet::new();
    let mut devices = BTreeSet::new();
    for line in expand::flatten(lines)? {
        let upper = line.to_ascii_uppercase();
        let mut tokens = upper.split_whitespace();
        let cmd = tokens.next().context("Empty SPICE statement")?;
        let args = tokens.collect::<Vec<_>>();
        match cmd {
            ".MODEL" => {
                let raw = upper[cmd.len()..].trim();
                ensure!(
                    !raw.split_whitespace()
                        .nth(1)
                        .is_some_and(|kind| kind.starts_with("AKO:")),
                    "Unsupported AKO model inheritance"
                );
                if raw.contains(['(', ')']) {
                    ensure!(
                        raw.ends_with(')')
                            && raw.matches('(').count() == 1
                            && raw.matches(')').count() == 1,
                        "Unbalanced .MODEL parameter list"
                    );
                }
                if let Some((header, _)) = raw.split_once('(') {
                    ensure!(
                        header.split_whitespace().count() == 2,
                        "Expected .MODEL name and type before '('"
                    );
                }
                let body = raw.replace(['(', ')', ','], " ").replace('=', " = ");
                let tokens = body.split_whitespace().collect::<Vec<_>>();
                ensure!(
                    tokens.len() >= 2
                        && (tokens.len() - 2).is_multiple_of(3)
                        && tokens[2..]
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .all(|pair| pair[1] == "="),
                    "Expected .MODEL name, type and parameter=value pairs"
                );
                let parts = &tokens[..2];
                let attrs = tokens[2..]
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|pair| [pair[0], pair[2]])
                    .collect::<Vec<_>>();
                ident(parts[0])?;
                let local = current.is_some();
                let models = if let Some(d) = &mut current {
                    &mut d.models
                } else {
                    &mut globals
                };
                ensure!(
                    (local || names.insert(parts[0].to_owned())) && !models.contains_key(parts[0]),
                    "Duplicate model name"
                );
                models.insert(
                    parts[0].to_owned(),
                    primitive(parts[1], &attrs).with_context(|| format!(".MODEL {}", parts[0]))?,
                );
            }
            ".SUBCKT" => {
                ensure!(
                    current.is_none() && (3..=33).contains(&args.len()),
                    "Expected a subcircuit with 2–32 terminals"
                );
                for s in &args {
                    ident(s)?
                }
                ensure!(names.insert(args[0].to_owned()), "Duplicate definition");
                let terminals = args[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>();
                ensure!(
                    !args[1..].contains(&"0")
                        && terminals.iter().collect::<BTreeSet<_>>().len() == terminals.len(),
                    "Duplicate or grounded subcircuit terminal"
                );
                devices.clear();
                current = Some(Definition {
                    name: args[0].into(),
                    terminals,
                    devices: vec![],
                    models: BTreeMap::new(),
                });
            }
            ".ENDS" => {
                let d = current.take().context("Unexpected .ENDS")?;
                ensure!(
                    (args.is_empty() || args == [d.name.as_str()]) && !d.devices.is_empty(),
                    "Mismatched or empty .SUBCKT"
                );
                subs.push(d);
            }
            _ => {
                let d = current
                    .as_mut()
                    .with_context(|| format!("Unexpected statement {cmd}"))?;
                ident(cmd)?;
                ensure!(devices.insert(cmd.to_owned()), "Duplicate device {cmd}");
                let kind = cmd.chars().next().unwrap();
                let count = match kind {
                    'R' | 'C' | 'L' | 'D' | 'B' | 'V' | 'I' | 'W' => 2,
                    'Q' | 'J' => 3,
                    'E' | 'G' | 'M' | 'S' => 4,
                    _ => bail!("Unsupported subcircuit statement {cmd}"),
                };
                ensure!(
                    if kind == 'B' {
                        args.len() > count
                    } else {
                        args.len() == count + 1 + usize::from(kind == 'W')
                    },
                    "Expected {count} nodes and one value or model for {cmd}"
                );
                for arg in &args[..count] {
                    ident(arg)?
                }
                let mut nodes = args[..count]
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>();
                let value = if kind == 'B' {
                    let expr = args[count..].join(" ");
                    expand::behavior(&expr, &mut nodes)
                        .with_context(|| format!("{} behavioral source {cmd}", d.name))?
                } else if matches!(kind, 'D' | 'J' | 'Q' | 'M' | 'S' | 'W') {
                    if kind == 'W' {
                        ident(args[2])?;
                        nodes.push(args[2].into());
                    }
                    let key = args.last().unwrap();
                    ident(key)?;
                    key.to_string()
                } else {
                    let v = numeric(args[count])?;
                    ensure!(
                        matches!(kind, 'E' | 'G' | 'V' | 'I') || v > 0.,
                        "Expected positive passive value"
                    );
                    format!("{v:e}")
                };
                d.devices.push(Device {
                    id: cmd.into(),
                    kind,
                    nodes,
                    value,
                });
            }
        }
    }
    ensure!(current.is_none(), "Missing .ENDS");
    for d in &mut subs {
        // Sense terminals and behavioral voltage reads do not create
        // electrical nodes. Collect connections first for forward references.
        let mut connected: BTreeSet<&str> = d.terminals.iter().map(String::as_str).collect();
        connected.insert("0");
        for device in &d.devices {
            for (i, node) in device.nodes.iter().enumerate() {
                match device.kind {
                    'B' | 'S' | 'E' | 'G' | 'W' if i >= 2 => continue,
                    'M' | 'J' if i == 1 => continue,
                    _ => {
                        connected.insert(node);
                    }
                }
            }
        }
        for device in &d.devices {
            if matches!(device.kind, 'B' | 'S' | 'E' | 'G') {
                for node in &device.nodes[2..] {
                    ensure!(
                        connected.contains(node.as_str()),
                        "{} · {} senses undefined node {node}",
                        d.name,
                        device.id
                    );
                }
            }
            if matches!(device.kind, 'D' | 'J' | 'Q' | 'M' | 'S' | 'W') {
                if device.kind == 'W' {
                    ensure!(
                        d.devices
                            .iter()
                            .any(|x| x.kind == 'V' && x.id == device.nodes[2]),
                        "Expected current sensing voltage source"
                    );
                }
                let key = &device.value;
                let m = d
                    .models
                    .get(key)
                    .or_else(|| globals.get(key))
                    .with_context(|| format!("Missing device model {key}"))?;
                ensure!(m.device == device.kind, "Wrong model type for {key}");
                if !d.models.contains_key(key) {
                    d.models.insert(key.clone(), m.clone());
                }
            }
        }
    }
    for (name, m) in globals {
        if m.device == 'W' {
            continue;
        }
        let terminals = m.pins.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        subs.push(Definition {
            name: name.clone(),
            devices: vec![Device {
                id: "primitive".into(),
                kind: m.device,
                nodes: terminals.clone(),
                value: name.clone(),
            }],
            terminals,
            models: [(name, m)].into(),
        });
    }
    ensure!(!subs.is_empty(), "No SPICE model definitions found");
    ensure!(
        subs.len() <= 64 && subs.len() * text.len() <= 2 * 1024 * 1024,
        "Split this model library into smaller files (64 definitions or 2 MiB maximum)"
    );
    Ok(subs)
}

impl Definition {
    pub fn is_mosfet(&self) -> bool {
        self.devices.len() == 1
            && self.devices[0].kind == 'M'
            && self.terminals == ["D", "G", "S", "B"]
            && self.devices[0].nodes == self.terminals
    }
    pub fn valid_mapping(&self, pins: &[String]) -> bool {
        if pins.len() != self.terminals.len() || pins.iter().any(String::is_empty) {
            return false;
        }
        let distinct = pins.iter().collect::<BTreeSet<_>>().len();
        distinct == pins.len() || self.is_mosfet() && distinct == 3 && pins[2] == pins[3]
    }
    pub(super) fn emit(&self, index: usize, terminals: &[String]) -> String {
        let mut deck = String::new();
        let mut nodes: BTreeMap<_, _> = self
            .terminals
            .iter()
            .cloned()
            .zip(terminals.iter().cloned())
            .collect();
        nodes.insert("0".into(), "0".into());
        let mut models = BTreeMap::new();
        for (j, (name, m)) in self.models.iter().enumerate() {
            let id = format!("sm{index}_{j}");
            deck += &format!(".model {id} {}({})\n", m.kind, m.params);
            models.insert(name, id);
        }
        for (j, device) in self.devices.iter().enumerate() {
            deck += &format!("{}s{index}_{j}", device.kind);
            let mut expr = device.value.clone();
            for (k, pin) in device.nodes.iter().enumerate() {
                if k == 2 && device.kind == 'W' {
                    let sensor = self.devices.iter().position(|x| x.id == *pin).unwrap();
                    deck += &format!(" Vs{index}_{sensor}");
                    continue;
                }
                let n = nodes.len();
                let id = nodes
                    .entry(pin.clone())
                    .or_insert_with(|| format!("u{index}_{n}"));
                if k >= 2 && device.kind == 'B' {
                    expr = expr.replace(&format!("@{k}@"), id);
                } else {
                    deck += &format!(" {id}");
                }
            }
            let value = if matches!(device.kind, 'D' | 'J' | 'Q' | 'M' | 'S' | 'W') {
                &models[&device.value]
            } else {
                &expr
            };
            deck += &format!(" {value}\n");
        }
        deck
    }
}

impl Definition {
    // Collapse only DC-connected internal nodes. A controlled input or an
    // insulated gate cannot provide a DC reference to the output.
    pub(super) fn dc_paths(&self) -> Vec<(usize, Option<usize>)> {
        let mut graph: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for d in &self.devices {
            let pairs: &[(usize, usize)] = match d.kind {
                'B' if d.value.starts_with("V=") => &[(0, 1)],
                'R' | 'L' | 'D' | 'E' | 'V' | 'S' | 'W' => &[(0, 1)],
                'Q' => &[(0, 1), (1, 2)],
                'J' => &[(0, 2)],
                'M' => &[(0, 2), (2, 3)],
                _ => &[],
            };
            for &(a, b) in pairs {
                graph.entry(&d.nodes[a]).or_default().push(&d.nodes[b]);
                graph.entry(&d.nodes[b]).or_default().push(&d.nodes[a]);
            }
        }
        let mut seen = BTreeSet::new();
        let mut paths = vec![];
        for (i, pin) in self.terminals.iter().enumerate() {
            if seen.contains(pin.as_str()) {
                continue;
            }
            let mut todo = vec![pin.as_str()];
            while let Some(n) = todo.pop() {
                if !seen.insert(n) {
                    continue;
                }
                if n == "0" {
                    paths.push((i, None))
                } else if let Some(j) = self.terminals.iter().position(|s| s == n)
                    && i != j
                {
                    paths.push((i, Some(j)))
                }
                if let Some(next) = graph.get(n) {
                    todo.extend(next.iter().copied())
                }
            }
        }
        paths
    }
}

/// Agent and GUI use the same reproducible two-point fit. Never auto-review a fit.
pub fn fitted_diode(fit: &Fit) -> Result<SpiceAsset> {
    let (is, n) = fit.parameters()?;
    let source = fit.source.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = format!(
        "* Copperfold forward estimate at 27 C, zero series resistance. Review required.\n* {source}\n* Points (V, A): {:?} and {:?}\n.model CF_ESTIMATE D(IS={is:e} N={n:e})\n",
        (fit.volts[0], fit.amps[0]),
        (fit.volts[1], fit.amps[1])
    );
    Ok(discover("Copperfold estimate.lib", &text)?.remove(0))
}
