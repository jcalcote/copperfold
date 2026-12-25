//! Bounded, side-effect free display expressions for imported sheet text.
//! Cell references always address the original grid, including after rotation.
use eda_model::{
    Sheet,
    schematic::{SymbolText, TextTable, TextVariables},
};
pub mod layout;

pub fn variables(sheet: &Sheet) -> &TextVariables {
    static EMPTY: TextVariables = TextVariables::new();
    sheet.text_variables.get(&sheet.id).unwrap_or(&EMPTY)
}

#[derive(Default)]
pub struct DisplayText {
    pub values: Vec<String>,
    pub warnings: Vec<String>,
}
pub fn evaluate(note: &SymbolText, vars: &TextVariables) -> DisplayText {
    let table = note.table();
    let mut out = DisplayText::default();
    let mut budget = 1_048_576usize;
    let mut work = 131_072usize;
    for i in 0..table.map_or(1, |t| t.cells.len()) {
        let text = table.map_or(note, |t| &t.cells[i].text);
        let raw = &text.value;
        let display = if text.sheet.as_ref().is_some_and(|d| d.kicad) {
            let mut eval = Eval {
                table,
                vars,
                stack: vec![i],
                fuel: work.min(4096),
                warnings: vec![],
            };
            let result = eval.expand(i, raw, 0);
            work -= work.min(4096) - eval.fuel;
            let display = match result {
                Ok(s) if s.len() <= budget => {
                    budget -= s.len();
                    s
                }
                other => {
                    eval.warn(other.err().unwrap_or("table output limit"), raw);
                    raw.clone()
                }
            };
            let location =
                table.map_or_else(|| "Text".to_string(), |t| format!("Cell {}", t.address(i)));
            out.warnings.extend(
                eval.warnings
                    .into_iter()
                    .map(|message| format!("{location} · {message}")),
            );
            display
        } else {
            raw.clone()
        };
        if !display.contains("${")
            && display.contains('{')
            && crate::library::kicad::annotation_spans(&display).is_err()
        {
            out.warnings.push(format!(
                "Unsupported markup · {}",
                raw.chars().take(96).collect::<String>()
            ));
        }
        out.values.push(display);
    }
    out
}

type EvalResult<T> = Result<T, &'static str>;
struct Eval<'a> {
    table: Option<&'a TextTable>,
    vars: &'a TextVariables,
    stack: Vec<usize>,
    fuel: usize,
    warnings: Vec<String>,
}
impl Eval<'_> {
    fn warn(&mut self, reason: &str, token: &str) {
        if self.warnings.len() < 16 {
            self.warnings.push(format!(
                "{reason} · {}",
                token.chars().take(96).collect::<String>()
            ));
        }
    }
    fn token(&mut self, i: usize, kind: u8, key: &str, depth: usize) -> EvalResult<String> {
        let next = if kind == b'@' {
            let expr = self.expand(i, key, depth + 1)?;
            math(&expr).ok_or("unsupported arithmetic")?.to_string()
        } else if let Some(t) = self.table
            && !t.columns.is_empty()
        {
            let w = t.columns.len();
            match key {
                "ROW" => (i / w).to_string(),
                "COL" => (i % w).to_string(),
                "ADDR" => t.address(i),
                _ if key.starts_with("CELL(") && key.ends_with(')') => {
                    let args = self.expand(i, &key[5..key.len() - 1], depth + 1)?;
                    let (r, c) = coordinates(args.trim()).ok_or("invalid cell address")?;
                    if r >= t.rows.len() || c >= w {
                        let addr = format!("{}{r}", (b'A' + (c % 26) as u8) as char);
                        self.warn("unresolved cell address", key);
                        return Ok(format!("<Unresolved: Cell {addr} not found>"));
                    }
                    let target = r
                        .checked_mul(w)
                        .and_then(|n| n.checked_add(c))
                        .ok_or("missing cell")?;
                    let cell = t.cells.get(target).ok_or("missing cell")?;
                    if self.stack.contains(&target) {
                        self.warn("circular reference", key);
                        return Ok("<Circular reference>".into());
                    }
                    self.stack.push(target);
                    let v = self.expand(target, &cell.text.value, depth + 1);
                    self.stack.pop();
                    v?
                }
                _ => self.expand(
                    i,
                    self.vars.get(key).ok_or("unresolved variable")?,
                    depth + 1,
                )?,
            }
        } else {
            self.expand(
                i,
                self.vars.get(key).ok_or("unresolved variable")?,
                depth + 1,
            )?
        };
        Ok(next)
    }
    fn expand(&mut self, i: usize, mut raw: &str, depth: usize) -> EvalResult<String> {
        if depth >= 16 || raw.len() > 65536 {
            return Err("expression depth or length limit");
        }
        let mut out = String::new();
        while let Some(start) = raw.find(['$', '@']) {
            self.fuel = self.fuel.checked_sub(1).ok_or("expression work limit")?;
            let (prefix, rest) = raw.split_at(start);
            let escaped = prefix.ends_with('\\') && rest.as_bytes().get(1) == Some(&b'{');
            out.push_str(if escaped {
                &prefix[..prefix.len() - 1]
            } else {
                prefix
            });
            let kind = rest.as_bytes()[0];
            raw = &rest[1..];
            if escaped || !raw.starts_with('{') {
                out.push(kind as char);
                continue;
            }
            let mut level = 0;
            let end = raw
                .char_indices()
                .find_map(|(j, c)| {
                    match c {
                        '{' => level += 1,
                        '}' => level -= 1,
                        _ => (),
                    }
                    (level == 0).then_some(j)
                })
                .ok_or("unclosed expression")?;
            let key = &raw[1..end];
            raw = &raw[end + 1..];
            let next = match self.token(i, kind, key, depth) {
                Ok(value) => value,
                Err(reason) => {
                    let source = &rest[..end + 2];
                    self.warn(reason, source);
                    source.to_owned()
                }
            };
            if out.len() + next.len() > 65536 {
                return Err("expression output limit");
            }
            out.push_str(&next);
        }
        if out.len() + raw.len() > 65536 {
            return Err("expression output limit");
        }
        out.push_str(raw);
        Ok(out)
    }
}
fn coordinates(args: &str) -> Option<(usize, usize)> {
    if let Some((r, c)) = args.split_once(',') {
        return Some((r.trim().parse().ok()?, c.trim().parse().ok()?));
    }
    let addr = args.strip_prefix('"')?.strip_suffix('"')?;
    let (a, b) = addr.split_at(addr.bytes().take_while(u8::is_ascii_alphabetic).count());
    let c = a.bytes().try_fold(0usize, |v, k| {
        v.checked_mul(26)?
            .checked_add((k.to_ascii_uppercase() - b'A' + 1) as usize)
    })?;
    Some((b.parse().ok()?, c.checked_sub(1)?))
}

/// Decimal arithmetic only. No names, function calls or external evaluator.
fn math(s: &str) -> Option<f64> {
    fn expr(s: &mut &str, prec: u8, depth: u8) -> Option<f64> {
        if depth > 32 {
            return None;
        }
        *s = s.trim_start();
        let mut n = match s.as_bytes().first()? {
            b'(' => {
                *s = &s[1..];
                let n = expr(s, 0, depth + 1)?;
                *s = s.trim_start().strip_prefix(')')?;
                n
            }
            b'+' | b'-' => {
                let sign = if s.starts_with('-') { -1. } else { 1. };
                *s = &s[1..];
                sign * expr(s, 2, depth + 1)?
            }
            _ => {
                let (num, rest) = s.split_at(
                    s.bytes()
                        .take_while(|c| c.is_ascii_digit() || *c == b'.')
                        .count(),
                );
                *s = rest;
                num.parse().ok()?
            }
        };
        loop {
            *s = s.trim_start();
            let Some(&op) = s.as_bytes().first() else {
                break;
            };
            let p = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                b'^' => 3,
                _ => break,
            };
            if p <= prec {
                break;
            }
            *s = &s[1..];
            // Powers associate right to left and bind more tightly than unary signs.
            let arg = expr(s, if op == b'^' { p - 1 } else { p }, depth + 1)?;
            n = match op {
                b'+' => n + arg,
                b'-' => n - arg,
                b'*' => n * arg,
                b'^' => n.powf(arg),
                _ => n / arg,
            };
        }
        n.is_finite().then_some(n)
    }
    if s.len() > 4096 {
        return None;
    }
    let mut rest = s;
    let n = expr(&mut rest, 0, 0)?;
    rest.is_empty().then_some(n)
}
