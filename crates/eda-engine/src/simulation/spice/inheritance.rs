//! Resolve the per-instance declarations produced by expansion. A local
//! declaration shadows a global even if its own definition is invalid.
use super::*;

pub(super) struct Parameter {
    pub key: String,
    pub value: String,
    pub expression: String,
    pub key_line: usize,
    pub value_line: usize,
}
struct Declaration {
    line: usize,
    scope: String,
    parent: Option<(String, usize)>,
    kind: Option<(String, usize)>,
    attrs: Vec<Parameter>,
}

#[derive(Default)]
pub(super) struct Models(BTreeMap<String, Declaration>);

impl Models {
    pub(super) fn declare(&mut self, statement: &Statement, original: Option<&str>) -> Result<()> {
        let text = &statement.text;
        let line = statement.line;
        let name = text
            .split_whitespace()
            .nth(1)
            .with_context(|| format!("Missing .MODEL name at line {line}"))?;
        let key = format!("{}{name}", statement.scope);
        ensure!(
            !self.0.contains_key(&key),
            "Duplicate .MODEL {name} at line {line}"
        );
        let mut declaration = Declaration::parse(statement, name)
            .with_context(|| format!(".MODEL {name} at line {line}"))?;
        if statement.scope.is_empty()
            && let Some(text) = original
        {
            for (attr, value) in declaration.attrs.iter_mut().zip(text.split('=').skip(1)) {
                let value = value.trim_start();
                if let Some(end) = if value.starts_with('{') {
                    value.find('}').map(|n| n + 1)
                } else {
                    Some(
                        value
                            .find(|c: char| c.is_whitespace() || ",)".contains(c))
                            .unwrap_or(value.len()),
                    )
                } {
                    attr.expression = value[..end].to_owned();
                }
            }
        }
        self.0.insert(key, declaration);
        Ok(())
    }
    pub(super) fn resolve(&self) -> Result<BTreeMap<String, Primitive>> {
        let mut out = BTreeMap::new();
        let mut budget = 0;
        for start in self.0.keys() {
            let mut path = vec![];
            let mut next = start.clone();
            let mut seen = BTreeSet::new();
            while !out.contains_key(&next) {
                let d = &self.0[&next];
                ensure!(
                    seen.insert(next.clone()),
                    "Recursive AKO inheritance at line {} · {} -> {next}",
                    d.line,
                    path.join(" -> ")
                );
                path.push(next.clone());
                let Some((parent, line)) = &d.parent else {
                    break;
                };
                let local = format!("{}{parent}", d.scope);
                next = if self.0.contains_key(&local) {
                    local
                } else {
                    ensure!(
                        self.0.contains_key(parent),
                        ".MODEL {next} at line {line} · missing AKO parent {parent}"
                    );
                    parent.clone()
                };
            }
            let mut parent = out.get(&next);
            for key in path.into_iter().rev() {
                let d = &self.0[&key];
                let kind = d
                    .kind
                    .as_ref()
                    .map(|(kind, _)| kind.as_str())
                    .or_else(|| parent.map(|p: &Primitive| p.kind))
                    .context("Missing .MODEL type")?;
                let kind_line = d.kind.as_ref().map_or(d.line, |(_, n)| *n);
                let mut result = primitive(kind, kind_line, &d.attrs)
                    .with_context(|| format!(".MODEL {key}"))?;
                if let Some(base) = parent {
                    ensure!(
                        base.kind == kind,
                        ".MODEL {key} at line {} · type {kind} differs from AKO parent {} ({})",
                        kind_line,
                        d.parent.as_ref().unwrap().0,
                        base.kind
                    );
                    for (k, v) in &base.params {
                        result.params.entry(k.clone()).or_insert(*v);
                        result
                            .expressions
                            .entry(k.clone())
                            .or_insert_with(|| base.expressions[k].clone());
                    }
                }
                // Bound the normalized expansion separately from the source and
                // hierarchy. A short clone can otherwise replicate many values.
                budget += result.params.len() * 32
                    + result
                        .expressions
                        .values()
                        .map(|s| s.len().saturating_sub(32))
                        .sum::<usize>();
                ensure!(
                    budget <= 1024 * 1024,
                    "Excessive .MODEL expansion at {key} line {}",
                    d.line
                );
                parent = Some(out.entry(key).or_insert(result));
            }
        }
        Ok(out)
    }
}

impl Declaration {
    fn parse(statement: &Statement, name: &str) -> Result<Self> {
        ident(name)?;
        let text = &statement.text;
        let line = statement.line;
        let expanded = text
            .replace('(', " ( ")
            .replace(')', " ) ")
            .replace('=', " = ")
            .replace(',', " , ");
        let mut tokens = expanded
            .lines()
            .enumerate()
            .flat_map(|(i, s)| s.split_whitespace().map(move |v| (v, line + i)))
            .skip(2)
            .peekable();
        let parent = if let Some(&(token, n)) = tokens.peek()
            && let Some(base) = token.strip_prefix("AKO:")
        {
            tokens.next();
            let (id, n) = if base.is_empty() {
                tokens
                    .next()
                    .with_context(|| format!("Missing AKO parent at line {n}"))?
            } else {
                (base, n)
            };
            ident(id).with_context(|| format!("Invalid AKO parent at line {n}"))?;
            Some((id.to_owned(), n))
        } else {
            None
        };
        let kind = if let Some(&(t, n)) = tokens.peek()
            && t != "("
            && tokens.clone().nth(1).is_none_or(|(s, _)| s != "=")
        {
            tokens.next();
            ident(t).with_context(|| format!("Invalid .MODEL type at line {n}"))?;
            Some((t.to_owned(), n))
        } else {
            ensure!(parent.is_some(), "Expected .MODEL type");
            None
        };
        let parens = tokens.next_if(|(v, _)| *v == "(").is_some();
        let mut closed = false;
        let mut attrs = Vec::new();
        while let Some((key, n)) = tokens.next() {
            if parens && key == ")" {
                if let Some((extra, physical)) = tokens.next() {
                    bail!("Unexpected text {extra} after ')' at line {physical}");
                }
                closed = true;
                break;
            }
            ensure!(
                tokens.next_if(|(v, _)| *v == "=").is_some(),
                "Expected parameter=value for {key} at line {n}"
            );
            let (value, value_line) = tokens
                .next()
                .with_context(|| format!("Missing value for {key} at line {n}"))?;
            attrs.push(Parameter {
                key: key.into(),
                value: value.into(),
                expression: value.into(),
                key_line: n,
                value_line,
            });
            if let Some((_, n)) = tokens.next_if(|(v, _)| *v == ",") {
                ensure!(
                    tokens.peek().is_some_and(|(s, _)| *s != ")"),
                    "Trailing comma at line {n}"
                );
            }
        }
        ensure!(
            closed == parens,
            "Unbalanced .MODEL parameter list at line {}",
            line + text.lines().count() - 1
        );
        Ok(Self {
            line,
            scope: statement.scope.clone(),
            parent,
            kind,
            attrs,
        })
    }
}
