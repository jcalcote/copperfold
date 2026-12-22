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
        // A braced value is one operand. Concatenating digits here
        // would silently turn e.g. {R}2 into a different exponent.
        ensure!(
            head.chars()
                .next_back()
                .is_none_or(|c| c.is_ascii_whitespace() || "=,(+-*/".contains(c))
                && r.chars()
                    .next()
                    .is_none_or(|c| c.is_ascii_whitespace() || ",)+-*/".contains(c)),
            "Missing operator around {{{expr}}}"
        );
        out.push_str(head);
        out += &format!("{:E}", eval(expr, params, 0)?);
        s = r;
    }
    out.push_str(s);
    Ok(out)
}

fn assignments(args: &[&str]) -> Result<Vec<(String, String)>> {
    ensure!(args != ["PARAMS:"], "Expected parameter assignment");
    let mut seen = BTreeSet::new();
    let mut pairs = vec![];
    for a in args.strip_prefix(&["PARAMS:"]).unwrap_or(args) {
        let (k, v) = a.split_once('=').context("Expected name=value")?;
        ensure!(
            k.len() <= 96
                && k.starts_with(|c: char| c.is_ascii_alphabetic())
                && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "Invalid parameter {k}"
        );
        ensure!(seen.insert(k), "Duplicate parameter {k}");
        pairs.push((k.into(), v.into()));
    }
    Ok(pairs)
}

fn assign(args: &[&str], p: &mut Params) -> Result<()> {
    ensure!(!args.is_empty(), "Expected parameter assignment");
    for (k, v) in assignments(args)? {
        ensure!(!p.contains_key(&k), "Duplicate parameter {k}");
        let val = eval(&substitute(&v, p)?, p, 0)?;
        p.insert(k, val);
    }
    Ok(())
}

struct Sub {
    pins: Vec<String>,
    globals: Params,
    defaults: Vec<(String, String)>,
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
        // Keep formal expressions ordered. An override must be visible to
        // subsequent defaults, and globals are never override targets.
        let mut supplied = assignments(overrides)?
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        let mut params = sub.globals.clone();
        for (key, default) in &sub.defaults {
            let expr = supplied.remove(key).unwrap_or_else(|| default.clone());
            let value = eval(&substitute(&expr, &params)?, &params, 0)
                .with_context(|| format!("{name} parameter {key}"))?;
            params.insert(key.clone(), value);
        }
        if let Some(key) = supplied.keys().next() {
            bail!("Unknown parameter {key} for {name}")
        }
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
            if let Some(rest) = line.strip_prefix(".PARAM ") {
                assign(&rest.split_whitespace().collect::<Vec<_>>(), &mut params)?;
                continue;
            }
            let line = substitute(line, &params)?;
            let mut args = line.split_whitespace().collect::<Vec<_>>();
            let id = args.remove(0);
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
                self.instance(args[end - 1], &nodes, &args[end..], depth + 1)
                    .with_context(|| format!("{name} instance {id}"))?;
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
        ensure!(
            !upper.contains("__CF"),
            "Reserved internal SPICE identifier"
        );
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
            let defaults = assignments(&args[end..])?;
            let sub = Sub {
                pins: args[2..end].iter().map(|s| s.to_string()).collect(),
                globals: global.clone(),
                defaults,
                body: vec![],
            };
            ensure!(
                lib.subs.insert(args[1].into(), sub).is_none(),
                "Duplicate subcircuit"
            );
            active = Some(args[1].into());
        } else if cmd == ".PARAM" {
            assign(&args[1..], &mut global)?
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
    let (kind, rest) = s.split_once('=').context("Expected B source V= or I=")?;
    let kind = kind.trim();
    ensure!(matches!(kind, "V" | "I"), "Expected B source V= or I=");
    ensure!(
        rest.is_ascii() && rest.len() <= 1024,
        "Invalid behavioral expression"
    );
    let mut parser = Behavior {
        rest,
        out: format!("{kind}="),
        nodes,
    };
    parser.expression(0, 0)?;
    ensure!(
        parser.rest.is_empty(),
        "Unexpected behavioral expression suffix {}",
        parser.rest
    );
    Ok(parser.out)
}

struct Behavior<'a, 'b> {
    rest: &'a str,
    out: String,
    nodes: &'b mut Vec<String>,
}

impl Behavior<'_, '_> {
    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.out.push_str(token);
            self.rest = rest;
            true
        } else {
            false
        }
    }

    // Return the constant value when independent of node voltages, so
    // invalid arithmetic can be rejected before submitting the deck.
    fn expression(&mut self, min: u8, depth: usize) -> Result<Option<f64>> {
        ensure!(depth <= 24, "Invalid expression depth");
        self.rest = self.rest.trim_start();
        let mut lhs = self.atom(depth)?;
        self.rest = self.rest.trim_start();
        while let Some(op) = self.rest.chars().next() {
            let rank = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if rank < min {
                break;
            }
            self.out.push(op);
            self.rest = &self.rest[1..];
            let rhs = self.expression(rank + 1, depth + 1)?;
            ensure!(op != '/' || rhs != Some(0.), "Division by zero");
            lhs = lhs.zip(rhs).map(|(a, b)| match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                _ => a / b,
            });
            ensure!(
                lhs.is_none_or(f64::is_finite),
                "Non-finite behavioral expression"
            );
        }
        Ok(lhs)
    }

    fn atom(&mut self, depth: usize) -> Result<Option<f64>> {
        if self.take("-") {
            return Ok(self.expression(3, depth + 1)?.map(|x| -x));
        }
        if self.take("(") {
            let val = self.expression(0, depth + 1)?;
            ensure!(self.take(")"), "Expected closing parenthesis");
            return Ok(val);
        }
        if let Some(rest) = self
            .rest
            .strip_prefix('V')
            .and_then(|s| s.trim_start().strip_prefix('('))
        {
            let (args, tail) = rest.split_once(')').context("Expected voltage terminals")?;
            ensure!(
                (1..=2).contains(&args.split(',').count()),
                "Expected V(p) or V(p,n)"
            );
            self.out.push_str("v(");
            for (i, node) in args.split(',').map(str::trim).enumerate() {
                ident(node)?;
                if i > 0 {
                    self.out.push(',')
                }
                self.out += &format!("@{}@", self.nodes.len());
                self.nodes.push(node.into());
            }
            self.out.push(')');
            self.rest = tail;
            return Ok(None);
        }
        let s = self.rest;
        if s.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let (func, rest) = s.split_once('(').context("Expected function")?;
            let func = func.trim_end();
            self.out += func;
            self.out.push('(');
            self.rest = rest;
            let x = self.expression(0, depth + 1)?;
            let y = match func {
                "MIN" | "MAX" => {
                    ensure!(self.take(","), "Expected two arguments for {func}");
                    let b = self.expression(0, depth + 1)?;
                    x.zip(b)
                        .map(|(a, b)| if func == "MIN" { a.min(b) } else { a.max(b) })
                }
                "TANH" => x.map(f64::tanh),
                "ABS" => x.map(f64::abs),
                "SQRT" => x.map(f64::sqrt),
                "EXP" => x.map(f64::exp),
                "SIN" => x.map(f64::sin),
                "COS" => x.map(f64::cos),
                _ => bail!("Unsupported function {func}"),
            };
            ensure!(self.take(")"), "Invalid arguments for {func}");
            ensure!(y.is_none_or(f64::is_finite), "Invalid constant for {func}");
            return Ok(y);
        }
        let n = s
            .bytes()
            .enumerate()
            .take_while(|&(i, c)| {
                c.is_ascii_alphanumeric()
                    || c == b'.'
                    || matches!(c, b'+' | b'-') && i > 0 && s.as_bytes()[i - 1] == b'E'
            })
            .count();
        ensure!(n > 0, "Expected behavioral operand");
        let x = numeric(&s[..n])?;
        self.out += &format!("{x:e}");
        self.rest = &s[n..];
        Ok(Some(x))
    }
}
