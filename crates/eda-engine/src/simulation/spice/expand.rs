//! Resolve a bounded hierarchy before the ordinary device and node checks.
//! Only computed numeric values survive parameter evaluation.
use super::*;
type Params = BTreeMap<String, f64>;

fn eval(expr: &str, params: &Params, depth: usize) -> Result<f64> {
    ensure!(depth < 32 && expr.len() <= 512, "Expression too complex");
    let s = expr.trim();
    ensure!(
        !s.is_empty() && s.is_ascii(),
        "Expected parameter expression"
    );
    if let Some(x) = params.get(s) {
        return Ok(*x);
    }
    if let Ok(x) = numeric(s) {
        return Ok(x);
    }
    let mut level = 0;
    let mut split = None;
    for (i, ch) in s.bytes().enumerate() {
        match ch {
            b'(' => level += 1,
            b')' => {
                level -= 1;
                ensure!(level >= 0, "Invalid expression")
            }
            b'+' | b'-' | b'*' | b'/' if i > 0 && level == 0 => {
                let prev = s[..i].trim_end().as_bytes().last().copied();
                if matches!(prev, Some(b'+' | b'-' | b'*' | b'/'))
                    || prev == Some(b'E')
                        && s.as_bytes()
                            .get(i.wrapping_sub(2))
                            .is_some_and(u8::is_ascii_digit)
                {
                    continue;
                }
                let rank = usize::from(matches!(ch, b'*' | b'/'));
                if split.is_none_or(|(_, r)| rank <= r) {
                    split = Some((i, rank))
                }
            }
            _ => {}
        }
    }
    ensure!(level == 0, "Invalid expression");
    let rec = |x: &str| eval(x, params, depth + 1);
    let v = if let Some((i, _)) = split {
        let (a, b) = (rec(&s[..i])?, rec(&s[i + 1..])?);
        match s.as_bytes()[i] {
            b'+' => a + b,
            b'-' => a - b,
            b'*' => a * b,
            _ => a / b,
        }
    } else if let Some(rest) = s.strip_prefix('-') {
        -rec(rest)?
    } else if let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        rec(inner)?
    } else {
        bail!("Unknown parameter or expression {s}")
    };
    ensure!(v.is_finite(), "Non-finite expression");
    Ok(v)
}

fn substitute(line: &str, params: &Params) -> Result<String> {
    let mut s = line;
    let mut out = String::new();
    while let Some((head, tail)) = s.split_once('{') {
        let (expr, r) = tail.split_once('}').context("Unclosed expression")?;
        out.push_str(head);
        out += &format!("{:E}", eval(expr, params, 0)?);
        s = r;
    }
    out.push_str(s);
    Ok(out)
}

fn assign(args: &[&str], p: &mut Params, allowed: Option<&Params>) -> Result<()> {
    for a in args {
        if *a == "PARAMS:" {
            continue;
        }
        let (k, v) = a.split_once('=').context("Expected name=value")?;
        ident(k)?;
        ensure!(
            k.starts_with(|c: char| c.is_ascii_alphabetic())
                && allowed.is_none_or(|a| a.contains_key(k)),
            "Invalid parameter {k}"
        );
        let val = eval(&substitute(v, p)?, p, 0)?;
        p.insert(k.into(), val);
    }
    Ok(())
}

struct Sub {
    pins: Vec<String>,
    defaults: Params,
    body: Vec<String>,
}
#[derive(Default)]
struct Library {
    subs: BTreeMap<String, Sub>,
    output: Vec<String>,
    count: usize,
    bytes: usize,
}

impl Library {
    fn push(&mut self, s: String) -> Result<()> {
        self.bytes += s.len();
        ensure!(
            self.bytes <= 1024 * 1024 && self.output.len() < 8192,
            "Expanded library too large"
        );
        self.output.push(s);
        Ok(())
    }

    fn instance(
        &mut self,
        name: &str,
        pins: &[String],
        overrides: &[&str],
        depth: usize,
    ) -> Result<()> {
        self.count += 1;
        ensure!(
            depth <= 12 && self.count <= 512,
            "Recursive or excessive subcircuit expansion"
        );
        let sub = self
            .subs
            .get(name)
            .with_context(|| format!("Unknown subcircuit {name}"))?;
        ensure!(
            pins.len() == sub.pins.len(),
            "Wrong terminal count for {name}"
        );
        let prefix = format!("__CF{}_", self.count);
        let mut params = sub.defaults.clone();
        assign(overrides, &mut params, Some(&sub.defaults))?;
        let mapped: BTreeMap<_, _> = sub.pins.iter().cloned().zip(pins.iter().cloned()).collect();
        let map = |s: &str| {
            if s == "0" || depth == 0 {
                s.to_owned()
            } else {
                mapped
                    .get(s)
                    .cloned()
                    .unwrap_or_else(|| format!("{prefix}{s}"))
            }
        };
        let body = sub.body.clone();
        let local = body
            .iter()
            .filter_map(|line| line.strip_prefix(".MODEL ")?.split_whitespace().next())
            .collect::<BTreeSet<_>>();
        let mut ids = BTreeSet::new();
        for line in &body {
            let line = substitute(line, &params)?;
            let mut args = line.split_whitespace().collect::<Vec<_>>();
            let id = args.remove(0);
            if id == ".PARAM" {
                assign(&args, &mut params, None)?;
                continue;
            }
            if id == ".MODEL" {
                let key = args.first().context("Missing model name")?;
                self.push(format!(".MODEL {prefix}{key} {}", args[1..].join(" ")))?;
                continue;
            }
            ident(id)?;
            ensure!(ids.insert(id.to_string()), "Duplicate device {id}");
            let kind = id.chars().next().unwrap();
            if kind == 'X' {
                let end = args
                    .iter()
                    .position(|v| v.contains('=') || *v == "PARAMS:")
                    .unwrap_or(args.len());
                ensure!(end >= 3, "Malformed subcircuit call {id}");
                let nodes = args[..end - 1].iter().map(|s| map(s)).collect::<Vec<_>>();
                self.instance(args[end - 1], &nodes, &args[end..], depth + 1)?;
                continue;
            }
            let n = match kind {
                'M' | 'E' | 'G' | 'S' => 4,
                'Q' | 'J' => 3,
                _ => 2,
            };
            ensure!(args.len() > n, "Incomplete device {id}");
            let nodes = args[..n]
                .iter()
                .map(|s| map(s))
                .collect::<Vec<_>>()
                .join(" ");
            let mut tail = args[n..].iter().map(|s| s.to_string()).collect::<Vec<_>>();
            if matches!(kind, 'D' | 'M' | 'J' | 'Q' | 'S' | 'W')
                && local.contains(tail.last().unwrap().as_str())
            {
                let key = tail.last_mut().unwrap();
                *key = format!("{prefix}{key}");
            }
            if kind == 'W' {
                tail[0] = format!("V{prefix}{}", tail[0])
            }
            if kind == 'B' && depth > 0 {
                bail!("Nested behavioral source {id} needs explicit flattening")
            }
            self.push(format!("{kind}{prefix}{id} {nodes} {}", tail.join(" ")))?;
        }
        Ok(())
    }
}

pub(super) fn flatten(lines: Vec<String>) -> Result<Vec<String>> {
    let mut lib = Library::default();
    let mut global = Params::new();
    let mut active: Option<String> = None;
    for line in lines {
        let upper = line.to_ascii_uppercase();
        let args = upper.split_whitespace().collect::<Vec<_>>();
        let cmd = args[0];
        if let Some(name) = &active {
            ensure!(cmd != ".SUBCKT", "Nested declaration");
            if cmd == ".ENDS" {
                ensure!(
                    args.len() == 1 || args.len() == 2 && args[1] == name,
                    "Mismatched .ENDS"
                );
                active = None;
            } else {
                lib.subs.get_mut(name).unwrap().body.push(args.join(" "))
            }
        } else if cmd == ".SUBCKT" {
            let end = args
                .iter()
                .position(|v| v.contains('=') || *v == "PARAMS:")
                .unwrap_or(args.len());
            ensure!((4..=34).contains(&end), "Expected 2–32 terminals");
            let mut defaults = global.clone();
            assign(&args[end..], &mut defaults, None)?;
            let sub = Sub {
                pins: args[2..end].iter().map(|s| s.to_string()).collect(),
                defaults,
                body: vec![],
            };
            ensure!(
                lib.subs.insert(args[1].into(), sub).is_none(),
                "Duplicate subcircuit"
            );
            active = Some(args[1].into());
        } else if cmd == ".PARAM" {
            assign(&args[1..], &mut global, None)?
        } else {
            lib.push(substitute(&upper, &global)?)?
        }
    }
    ensure!(active.is_none(), "Missing .ENDS");
    for name in lib.subs.keys().cloned().collect::<Vec<_>>() {
        let pins = lib.subs[&name].pins.clone();
        lib.push(format!(".SUBCKT {name} {}", pins.join(" ")))?;
        lib.instance(&name, &pins, &[], 0)?;
        lib.push(".ENDS".into())?;
    }
    Ok(lib.output)
}

// Preserve only numeric literals, allowlisted functions, arithmetic and remapped voltage probes.
pub(super) fn behavior(s: &str, nodes: &mut Vec<String>) -> Result<String> {
    let mut s = s
        .strip_prefix("V=")
        .or_else(|| s.strip_prefix("I="))
        .context("Expected B source V= or I=")?;
    ensure!(
        s.is_ascii() && s.len() <= 1024 && !s.is_empty(),
        "Invalid behavioral expression"
    );
    let mut out = String::new();
    let mut depth = 0;
    while !s.is_empty() {
        if let Some(rest) = s.strip_prefix("V(") {
            let (args, tail) = rest.split_once(')').context("Expected voltage terminals")?;
            ensure!(
                (1..=2).contains(&args.split(',').count()),
                "Expected V(p) or V(p,n)"
            );
            out += "v(";
            for (i, node) in args.split(',').enumerate() {
                ident(node)?;
                if i > 0 {
                    out += ","
                }
                out += &format!("@{}@", nodes.len());
                nodes.push(node.into());
            }
            out += ")";
            s = tail;
        } else if s.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let (func, rest) = s.split_once('(').context("Invalid function")?;
            ensure!(
                matches!(
                    func,
                    "TANH" | "ABS" | "MIN" | "MAX" | "SQRT" | "EXP" | "SIN" | "COS"
                ),
                "Unsupported function {func}"
            );
            out += func;
            out += "(";
            depth += 1;
            s = rest;
        } else if s.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            let n = s
                .bytes()
                .enumerate()
                .take_while(|&(i, c)| {
                    c.is_ascii_alphanumeric()
                        || c == b'.'
                        || matches!(c, b'+' | b'-') && i > 0 && s.as_bytes()[i - 1] == b'E'
                })
                .count();
            out += &format!("{:e}", numeric(&s[..n])?);
            s = &s[n..];
        } else {
            let ch = s.as_bytes()[0] as char;
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                '+' | '-' | '*' | '/' | ',' => {}
                _ => bail!("Unsupported behavioral operator"),
            }
            out.push(ch);
            s = &s[1..];
        }
        ensure!((0..=24).contains(&depth), "Invalid expression depth");
    }
    ensure!(depth == 0, "Unbalanced expression");
    Ok(out)
}
