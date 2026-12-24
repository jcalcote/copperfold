//! Parse a deliberately small numeric SPICE dialect. A downloaded file is data.
//! Only allow-listed devices, generated identifiers and parsed numbers reach ngspice.
mod expand;
use super::*;
pub use eda_model::schematic::SpiceAsset;
use sha2::{Digest, Sha256};
use std::io::Read;

mod source;
pub use source::*;
mod inheritance;
mod parameters;
pub use parameters::*;
pub const EXTENSIONS: &[&str] = &[
    "lib", "mod", "mdl", "ckt", "sub", "cir", "sp", "spi", "spice", "model",
];

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    pub parameters: Vec<Parameter>,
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
    params: BTreeMap<String, f64>,
    expressions: BTreeMap<String, String>,
}

impl Definition {
    pub fn kind(&self) -> &'static str {
        match &self.devices[..] {
            [device] if device.id == "primitive" => self.models[&device.value].kind,
            _ => ".SUBCKT",
        }
    }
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
    pub(super) fn validate(&self, settings: &[Setting]) -> Result<Definition> {
        let d = configured(&self.asset, settings)?;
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
    // Both decimal parsing and suffix scaling can silently round to ±0.
    // Only digits in the significand distinguish exact zero from underflow.
    if x == 0. {
        let mantissa = s[..end].split(['E', 'e']).next().unwrap_or_default();
        ensure!(
            !mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')),
            "SPICE value underflow {s}"
        );
    }
    Ok(x)
}
fn primitive(kind: &str, kind_line: usize, attrs: &[inheritance::Parameter]) -> Result<Primitive> {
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
        _ => bail!("Unsupported .MODEL type {kind} at line {kind_line}"),
    };
    let mut params = BTreeMap::new();
    let mut expressions = BTreeMap::new();
    for attr in attrs {
        let mut key = attr.key.as_str();
        if device == 'Q' && key == "VA" {
            key = "VAF";
        }
        let key_line = attr.key_line;
        let line = attr.value_line;
        ensure!(
            keys.split_whitespace().any(|k| k == key) && !params.contains_key(key),
            "Unknown or repeated {kind} parameter {key} at line {key_line}"
        );
        let v = numeric(&attr.value).with_context(|| format!("{key} at line {line}"))?;
        validate_range(key, v)
            .with_context(|| format!("Invalid {kind} range for {key} at line {line}"))?;
        expressions.insert(key.to_owned(), attr.expression.clone());
        params.insert(key.to_owned(), v);
    }
    Ok(Primitive {
        kind,
        device,
        pins,
        params,
        expressions,
    })
}
fn validate_range(key: &str, v: f64) -> Result<()> {
    let valid = match key {
        "LEVEL" => v == 1.,
        "RON" | "ROFF" | "IS" | "N" | "BF" | "BR" | "KP" | "BETA" | "VJ" | "BV" | "IBV" | "NF"
        | "NR" | "NE" | "NC" | "VAF" | "VAR" | "VJE" | "VJC" | "VJS" | "PHI" | "PB" | "TOX"
        | "UO" | "EG" => v > 0.,
        "FC" => (0.0..1.0).contains(&v),
        "M" | "MJE" | "MJC" | "MJS" | "MJ" | "MJSW" | "XCJC" => (0.0..=1.0).contains(&v),
        "TNOM" => v > -273.15,
        "VT" | "IT" | "VTO" | "XTB" | "XTI" | "PTF" => true,
        _ => v >= 0.,
    };
    ensure!(valid, "{key} outside supported range");
    Ok(())
}

#[derive(Clone)]
struct Statement {
    scope: String,
    line: usize,
    text: String,
}
fn parse(text: &str) -> Result<Vec<Definition>> {
    parse_with(text, "", &BTreeMap::new())
}
fn parse_with(text: &str, target: &str, custom: &BTreeMap<String, f64>) -> Result<Vec<Definition>> {
    ensure!(text.len() <= LIMIT, "Model exceeds 256 KiB");
    let mut lines: Vec<Statement> = vec![];
    let mut last_line = 0;
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.split(';').next().unwrap_or_default().trim_ascii();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        ensure!(
            line.is_ascii(),
            "Unsupported non-ASCII SPICE token at line {} · use ASCII outside comments",
            index + 1
        );
        if let Some(rest) = line.strip_prefix('+') {
            let prev = lines
                .last_mut()
                .with_context(|| format!("Orphan SPICE continuation at line {}", index + 1))?;
            prev.text
                .extend(std::iter::repeat_n('\n', index + 1 - last_line));
            prev.text.push_str(rest);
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
            lines.push(Statement {
                line: index + 1,
                text: line.into(),
                scope: String::new(),
            })
        }
        last_line = index + 1;
    }
    ensure!(lines.len() <= 4096, "Too many SPICE statements");
    let mut globals = BTreeMap::new();
    let mut models = inheritance::Models::default();
    let mut subs = vec![];
    let mut current: Option<Definition> = None;
    let mut names = BTreeSet::new();
    let mut devices = BTreeSet::new();
    let mut formals = BTreeMap::new();
    // Preserve the supplier spelling alongside expanded numeric attributes.
    // This display data is never interpreted by the solver.
    let original = lines
        .iter()
        .filter(|s| {
            s.text
                .split_whitespace()
                .next()
                .is_some_and(|t| t.eq_ignore_ascii_case(".MODEL"))
        })
        .map(|s| (s.line, s.text.clone()))
        .collect::<BTreeMap<_, _>>();
    let expanded = expand::flatten(lines, target, custom, &mut formals)?;
    for statement in &expanded {
        if statement.text.split_whitespace().next() == Some(".MODEL") {
            models.declare(statement, original.get(&statement.line).map(String::as_str))?;
        }
    }
    let mut resolved = models.resolve()?;
    for statement in expanded {
        let upper = statement.text;
        let mut tokens = upper.split_whitespace();
        let cmd = tokens.next().context("Empty SPICE statement")?;
        let args = tokens.collect::<Vec<_>>();
        match cmd {
            ".MODEL" => {
                let name = format!("{}{}", statement.scope, args[0]);
                let model = resolved.remove(&name).context("Missing resolved model")?;
                if let Some(d) = &mut current {
                    d.models.insert(name, model);
                } else {
                    ensure!(
                        names.insert(name.to_owned()),
                        "Duplicate definition {name} at line {}",
                        statement.line
                    );
                    globals.insert(name, model);
                }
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
                    parameters: formals.remove(args[0]).unwrap_or_default(),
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
        let parameters = m
            .params
            .iter()
            .map(|(key, &value)| Parameter {
                name: key.clone(),
                expression: m.expressions[key].clone(),
                value,
                unit: unit(key),
            })
            .collect();
        subs.push(Definition {
            parameters,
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
            deck += &format!(".model {id} {}(", m.kind);
            for (key, v) in &m.params {
                deck += &format!(" {key}={v:e}");
            }
            deck += ")\n";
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

#[cfg(test)]
mod vendor {
    use super::*;

    #[test]
    fn inherited_devices_are_flat_independent_and_scoped() {
        let defs=parse(".model third ako: lower (N=1.2)\n.model Lower AKO:Base D\n+ (IS=100p)\n.model BASE D(IS=1p N=1 RS=0)\n.model clone AKO: THIRD").unwrap();
        for (name, is, n) in [
            ("BASE", 1e-12, 1.),
            ("LOWER", 1e-10, 1.),
            ("THIRD", 1e-10, 1.2),
            ("CLONE", 1e-10, 1.2),
        ] {
            let def = defs.iter().find(|d| d.name == name).unwrap();
            let flat = parse(&format!(".model flat D(IS={is} N={n} RS=0)")).unwrap();
            assert_eq!(def.emit(2, &def.terminals), flat[0].emit(2, &def.terminals));
        }
        let pnp = parse(".MODEL A PNP (BF=200 VA=20 CJE=1p)\n.MODEL B AKO:A PNP (BF=61)").unwrap();
        let p = &pnp[1].models["B"].params;
        assert_eq!((p["VAF"], p["CJE"], p["BF"]), (20., 1e-12, 61.));
        let nested=parse(".model base D(N=3)\n.subckt cell p n params: F=2\nD1 p n child\n.model child ako:base (IS=1p)\n.model base D(N={F})\n.ends\n.subckt pair p n\nX1 p n cell F=1\nX2 p n cell F=1.5\n.ends").unwrap();
        let pair = nested.iter().find(|d| d.name == "PAIR").unwrap();
        let factors = pair
            .devices
            .iter()
            .map(|d| pair.models[&d.value].params["N"])
            .collect::<Vec<_>>();
        assert_eq!(factors, [1., 1.5]);
    }

    #[test]
    fn reject_unsafe_dependencies_and_locate_continuations() {
        for bad in [
            ".model X AKO:absent",
            ".model 1E0 D\n.model X AKO: {1}",
            ".model X AKO:A D(N={unsupported})",
            ".model X AKO:y\n.model Y AKO:x",
            ".model X AKO:x",
            ".model X AKO:A PNP",
            ".model X AKO:A D(N=-1)",
            ".model X AKO:A (RS=-1)",
            ".model X AKO:A D(N=1 N=2)",
            ".model X AKO:A D(N={injected})",
            ".model X AKO:A D(N=1) .include other",
            ".model T PNP(VA=13 VAF=22)",
            ".model X AKO:A (FOO=12)",
            ".model X AKO:A (N=1\u{a0}RS=2)",
            ".subckt C p n\n.model A AKO:missing\n.model X AKO:A\nD1 p n X\n.ends",
            ".subckt C p n\n.model loc D\nD1 p n loc\n.ends\n.model X AKO:loc",
        ] {
            assert!(
                discover("bad.lib", &format!(".model A D\n{bad}")).is_err(),
                "{bad}"
            );
        }
        let err = discover(
            "sample.lib",
            ".model A D\n.model X AKO:A (N=1\n* comment\n+ RS=-1)",
        )
        .unwrap_err();
        let text = format!("{err:#}");
        assert!(
            text.contains("line 4") && text.contains("X") && text.contains("sample.lib"),
            "{text}"
        );
    }

    #[test]
    fn continuation_errors_identify_the_offending_token() {
        for (tail, expected) in [
            ("+ PNP", "line 4 · type PNP"),
            ("+ D(N=1)\n+ .include foo", "after ')' at line 5"),
            ("+ D(N=1\n+ FOO=\n+ 2)", "FOO at line 5"),
            ("+ D(N=1\n+ RS=\n* skipped\n\n+ -1)", "RS at line 8"),
            ("* skipped\n\n+ unsupported", "type UNSUPPORTED at line 6"),
        ] {
            let text = format!("* €\n.model A D\n.model THIRD ako:A\n{tail}");
            let err = discover("test.lib", &text).unwrap_err();
            assert!(format!("{err:#}").contains(expected), "{err:#}");
        }
    }

    #[test]
    fn literal_underflow_never_becomes_a_zero_override() {
        for bad in [
            "-1e-999",
            "1.0e-999",
            "1e-320f",
            "-5e-324m",
            "{1e-320*1e-10}",
            "{1e-320/1e10}",
        ] {
            assert!(
                discover(
                    "bad.lib",
                    &format!(".model A D(RS=5)\n.model B ako:A (RS={bad})")
                )
                .is_err(),
                "{bad}"
            );
        }
        for zero in ["0", "-0.00e+8", "0.0e-999f", "0e10m"] {
            assert_eq!(analysis_number(zero).unwrap(), 0.);
        }
        assert!(analysis_number("1e-320").unwrap() > 0.);
    }

    #[test]
    fn encoding_round_trip_is_explicit_and_lossless() {
        let legacy = b"* Caf\xe9 \x80\r\n.model A D\r\n.model B ako: A\r\n";
        let p = Preview::decode("part.lib", legacy).unwrap();
        assert!(p.discover(None).is_err());
        assert!(p.discover(Some("stale")).is_err());
        let mut a = p.discover(Some(&p.sha256)).unwrap().remove(0);
        assert!(a.contents.starts_with("* Café €\r\n"));
        assert_eq!(original_bytes(&a).unwrap(), legacy);
        assert_eq!(
            siblings(&a).unwrap()[1].encoding,
            SpiceEncoding::Windows1252
        );
        let json = serde_json::to_vec(&a).unwrap();
        assert_eq!(serde_json::from_slice::<SpiceAsset>(&json).unwrap(), a);
        let mut setup = Setup::default();
        setup.parts.push(Binding {
            instance: Default::default(),
            reference: "D1".into(),
            positive: String::new(),
            negative: String::new(),
            model: Model::Spice(Box::new(Assignment {
                asset: a.clone(),
                pins: vec!["2".into(), "1".into()],
                reviewed: true,
            })),
        });
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("offline.cfsim");
        save(&path, &setup).unwrap();
        assert_eq!(load(&path).unwrap(), setup);
        if let Model::Spice(m) = &mut setup.parts[0].model {
            m.asset.contents.push(' ');
        }
        assert!(save(&path, &setup).is_err());
        assert_ne!(load(&path).unwrap(), setup);
        a.encoding = SpiceEncoding::Utf8;
        assert!(definition(&a).is_err());
        let text = "\u{feff}* Café\r\n.model C D ; €\r\n";
        let a = discover("a.lib", text).unwrap().remove(0);
        assert!(!serde_json::to_string(&a).unwrap().contains("encoding"));
        assert_eq!(original_bytes(&a).unwrap(), text.as_bytes());
        for b in [0, 1, 127, 129, 141, 143, 144, 157] {
            assert!(Preview::decode("bad.lib", &[42, b]).is_err());
        }
        let mut huge = vec![0x80; LIMIT / 3 + 1];
        assert!(Preview::decode("large.lib", &huge).is_err());
        huge.resize(LIMIT + 1, b' ');
        assert!(Preview::decode("large.lib", &huge).is_err());
        let mut forged = discover("bad.lib", "* Ã©\n.model A D").unwrap().remove(0);
        forged.encoding = SpiceEncoding::Windows1252;
        forged.sha256 = format!("{:x}", Sha256::digest("* é\n.model A D"));
        assert!(original_bytes(&forged).is_err());
    }
}
