//! Retain KiCad group spelling on the drawing. Inline fields split on
//! spaces after unescaping. Each alias member is already one literal field.
use super::*;
use crate::kicad_project::names::schematic_name;
use eda_model::project::BusAlias;

pub fn group_expression(name: &str) -> bool {
    group_start(name).is_some()
}

fn group_start(name: &str) -> Option<usize> {
    name.match_indices('{').find_map(|(i, _)| {
        if name[..i].ends_with(['~', '_', '^', '$']) {
            return None;
        }
        // Ignore escape sequences in the prefix, including a lone escaped brace.
        let token = name[i..]
            .split_once('}')
            .map(|(body, _)| format!("{body}}}"));
        if token
            .as_ref()
            .is_some_and(|t| !t[1..].contains('{') && schematic_name(t) != *t)
        {
            return None;
        }
        Some(i)
    })
}

fn words(body: &str) -> Result<Vec<String>, String> {
    let decoded = schematic_name(body);
    let mut result = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    for c in decoded.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c == ' ' && !quoted {
            if !field.is_empty() {
                result.push(std::mem::take(&mut field));
            }
        } else {
            field.push(c)
        }
    }
    if quoted {
        return Err("Unclosed quote".into());
    }
    if !field.is_empty() {
        result.push(field);
    }
    if result.is_empty() {
        return Err("Empty bus group".into());
    }
    Ok(result)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Key {
    pub name: String,
    // A vector is one field of the group. Its full spelling must agree
    // at both ends before any bit can cross this interface.
    pub(super) vector: Option<String>,
    pub(super) offset: u32,
}

#[derive(Default)]
pub struct Expression {
    pub prefix: String,
    pub members: Vec<String>,
    pub aliases: Vec<String>,
    pub(super) keys: Vec<Key>,
    pub(super) grouped: bool,
}

struct Expansion<'a> {
    aliases: &'a [BusAlias],
    names: HashSet<String>,
    result: Expression,
    budget: usize,
}

impl Expansion<'_> {
    fn push(&mut self, name: String, vector: Option<String>, offset: u32) -> Result<(), String> {
        let full = if self.result.prefix.is_empty() {
            name.clone()
        } else {
            format!("{}.{name}", self.result.prefix)
        };
        self.budget = self
            .budget
            .checked_sub(full.len() + vector.as_ref().map_or(0, String::len))
            .ok_or("Bus member names exceed 4 MiB")?;
        if !self.names.insert(name.clone()) {
            return Err(format!("Duplicate member {name}"));
        }
        if self.names.len() > 65536 {
            return Err("More than 65536 bus members".into());
        }
        self.result.keys.push(Key {
            name,
            vector,
            offset,
        });
        self.result.members.push(full);
        Ok(())
    }
    fn field(&mut self, raw: &str) -> Result<(), String> {
        if raw.trim().is_empty() || !eda_model::schematic::valid_signal(raw, true) {
            return Err("Enter a nonempty member".into());
        }
        let mut defs = self.aliases.iter().filter(|a| a.name == raw);
        if let Some(alias) = defs.next() {
            for other in defs {
                let sorted = |a: &BusAlias| {
                    let mut m = a.members.clone();
                    m.sort();
                    m
                };
                if sorted(alias) != sorted(other) {
                    return Err(format!(
                        "Conflicting alias {raw} in {} and {}",
                        alias.owner, other.owner
                    ));
                }
            }
            if alias.members.is_empty() {
                return Err(format!("Alias {raw} needs members"));
            }
            self.result.aliases.push(raw.into());
            for item in &alias.members {
                self.member(item)?;
            }
            return Ok(());
        }
        self.member(raw)
    }
    fn member(&mut self, raw: &str) -> Result<(), String> {
        if raw.trim().is_empty() || !eda_model::schematic::valid_signal(raw, true) {
            return Err("Enter a nonempty member".into());
        }
        if group_expression(raw) {
            return Err(format!("Malformed group member {raw}"));
        }
        // The one remaining electrical escape in literal alias fields is
        // slash, just as for schematic signals at the path boundary.
        let name = crate::kicad_project::names::resolve_slashes(raw.replace('/', "{slash}"));
        if name.trim().is_empty() {
            return Err("Empty decoded member".into());
        }
        if indexed(&name) || name.contains(['[', ']']) {
            let r = parse(&name).ok_or_else(|| format!("Invalid vector {name}"))?;
            for i in 0..=r.first.abs_diff(r.last) {
                let n = if r.first <= r.last {
                    r.first + i
                } else {
                    r.first - i
                };
                self.push(
                    format!("{}{n}", r.base),
                    self.result.grouped.then(|| name.clone()),
                    n - r.first.min(r.last),
                )?;
            }
            Ok(())
        } else {
            self.push(name, None, 0)
        }
    }
}

pub fn expression(name: &str, aliases: &[BusAlias]) -> Result<Expression, String> {
    if let Some(h) = Harness::read(name) {
        return Ok(Expression {
            prefix: h.link,
            keys: h
                .members
                .iter()
                .map(|name| Key {
                    name: name.clone(),
                    vector: None,
                    offset: 0,
                })
                .collect(),
            grouped: true,
            members: h.members,
            ..Default::default()
        });
    }
    let mut exp = Expansion {
        aliases,
        names: HashSet::new(),
        result: Expression::default(),
        budget: 4 * 1024 * 1024,
    };
    if let Some(i) = group_start(name) {
        let body = name[i + 1..]
            .strip_suffix('}')
            .ok_or("Missing closing group brace")?;
        exp.result.prefix = schematic_name(&name[..i]);
        exp.result.grouped = true;
        for member in words(body)? {
            exp.field(&member)?
        }
    } else {
        parse(name).ok_or_else(|| format!("Invalid bus range {name}"))?;
        exp.member(name)?;
    }
    Ok(exp.result)
}

/// Count the exact label and interface sites used by the compiler,
/// including grouped ports without a bus graphic and invalid drafts.
pub fn alias_uses(
    sch: &eda_model::Schematic,
    symbols: &eda_model::schematic::SymbolLibrary,
    name: &str,
) -> Vec<String> {
    let mut uses = vec![];
    for page in &sch.sheets {
        for (point, expr, virtual_site) in sch
            .labels
            .iter()
            .filter(|l| l.sheet_id == page.id && l.power.is_none())
            .map(|l| (l.position, &l.name, l.global))
            .chain(
                page.ports
                    .iter()
                    .chain(page.symbols.iter().flat_map(|s| &s.entries))
                    .map(|t| (t.position, &t.name, true)),
            )
        {
            let Some(i) = group_start(expr) else { continue };
            let Some(body) = expr[i + 1..].strip_suffix('}') else {
                continue;
            };
            if (on_trunk(&page.buses, point)
                || virtual_site && detached_group(sch, symbols, page.id, point, expr))
                && words(body).is_ok_and(|fields| fields.iter().any(|m| m == name))
            {
                uses.push(format!(
                    "{} · {expr} · {:.3}, {:.3} mm",
                    page.name,
                    point.x as f64 * 0.00000254,
                    point.y as f64 * 0.00000254
                ));
            }
        }
    }
    uses
}
pub fn validate_aliases(aliases: &[BusAlias]) -> Result<(), (usize, usize, String)> {
    for (i, a) in aliases.iter().enumerate() {
        if a.name.trim().is_empty() || a.name.contains(['{', '}', '"']) || a.members.is_empty() {
            return Err((
                i,
                0,
                "A bus alias needs a name and at least one member".into(),
            ));
        }
        let mut exp = Expansion {
            aliases,
            names: HashSet::new(),
            result: Expression::default(),
            budget: 4 * 1024 * 1024,
        };
        for (j, m) in a.members.iter().enumerate() {
            exp.member(m).map_err(|e| (i, j, e))?;
        }
        exp.names.clear();
        exp.budget = 4 * 1024 * 1024;
        exp.field(&a.name).map_err(|e| (i, 0, e))?;
    }
    Ok(())
}
