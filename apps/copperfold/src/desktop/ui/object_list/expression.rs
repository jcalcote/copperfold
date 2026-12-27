//! Evaluate only the List expression grammar, always against one original row.
use super::*;
use eda_model::dimension::Microns;

const OUT: usize = 16 * 1024;
type Eval<T> = Result<T, &'static str>;
fn check(text: &str) -> Eval<()> {
    if text.len() > 4096 {
        return Err("Expression exceeds 4096 bytes");
    }
    Ok(())
}
fn append(out: &mut String, text: &str) -> Eval<()> {
    if text.len() + out.len() > OUT {
        return Err("Result exceeds 16 KiB");
    }
    out.push_str(text);
    Ok(())
}
pub(super) fn replace(mut old: String, pairs: &[(String, String)]) -> Eval<String> {
    let mut bytes = 0;
    for (from, to) in pairs {
        bytes += from.len() + to.len() + 3;
        if bytes > 4096 {
            return Err("Replacement exceeds 4096 bytes");
        }
        if from.is_empty() {
            return Err("Enter a nonempty From value");
        }
        let mut next = String::new();
        for (i, piece) in old.split(from).enumerate() {
            if i > 0 {
                append(&mut next, to)?;
            }
            append(&mut next, piece)?;
        }
        old = next;
    }
    Ok(old)
}
pub(super) fn direct(row: &Row, col: &str, input: &str) -> Eval<String> {
    if col == WIDTH {
        return width(row, input);
    }
    if let Some(literal) = input.strip_prefix("\\{") {
        return Ok(format!("{{{literal}"));
    }
    if !input.starts_with('{') || !input.ends_with('}') {
        return Ok(input.into());
    }
    check(input)?;
    let mut pairs = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        let (pair, tail) = rest
            .strip_prefix('{')
            .and_then(|s| s.split_once('}'))
            .ok_or("Use {old=new} or prefix with \\ for literal braces")?;
        let (from, to) = pair
            .split_once('=')
            .ok_or("Use {old=new} or prefix with \\ for literal braces")?;
        pairs.push((from.into(), to.into()));
        rest = tail;
    }
    replace(row.text(col), &pairs)
}
pub(super) fn formula(row: &Row, col: &str, input: &str) -> Eval<String> {
    if col == WIDTH {
        return width(row, input);
    }
    check(input)?;
    let mut p = Parser {
        rest: input,
        row,
        col,
    };
    let out = p.string(0)?;
    p.end()?;
    Ok(out)
}
pub(super) fn width_literal(input: &str) -> Eval<String> {
    let value = Microns::parse(input.trim().trim_start_matches('+'), "mm")
        .filter(|n| n.valid() && n.native() > 0)
        .ok_or("Enter a positive width in mm or mil")?;
    Ok(value.mm().to_string())
}
fn width(row: &Row, input: &str) -> Eval<String> {
    check(input)?;
    let mut p = Parser {
        rest: input,
        row,
        col: WIDTH,
    };
    let (number, _) = p.number(0, 0)?;
    p.end()?;
    // Decimal rounding at the physical nanometre boundary, including half-nm ties.
    width_literal(&format!("{number:.12}"))
}
struct Parser<'a> {
    rest: &'a str,
    row: &'a Row,
    col: &'a str,
}
impl Parser<'_> {
    fn eat(&mut self, s: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(rest) = self.rest.strip_prefix(s) {
            self.rest = rest;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Eval<()> {
        self.eat(s)
            .then_some(())
            .ok_or("Expected comma or matching bracket")
    }
    fn end(&self) -> Eval<()> {
        self.rest
            .trim()
            .is_empty()
            .then_some(())
            .ok_or("Unexpected input after expression")
    }
    fn token(&mut self, f: impl Fn(char) -> bool) -> String {
        self.rest = self.rest.trim_start();
        let n = self.rest.find(|c| !f(c)).unwrap_or(self.rest.len());
        let (s, rest) = self.rest.split_at(n);
        self.rest = rest;
        s.to_ascii_lowercase()
    }
    fn name(&mut self) -> String {
        self.token(|c| c.is_ascii_alphabetic() || c == '_')
    }
    fn string(&mut self, depth: u8) -> Eval<String> {
        if depth > 32 {
            return Err("Nesting exceeds 32 levels");
        }
        let mut result = String::new();
        loop {
            if self.eat("'") {
                loop {
                    let (text, rest) = self.rest.split_once('\'').ok_or("Unterminated quote")?;
                    append(&mut result, text)?;
                    self.rest = rest;
                    if let Some(rest) = rest.strip_prefix('\'') {
                        self.rest = rest;
                        append(&mut result, "'")?;
                    } else {
                        break;
                    }
                }
            } else if self.eat("!") {
                append(&mut result, &self.row.text(self.col))?;
            } else {
                let name = self.name();
                if name == "length" {
                    self.need("(")?;
                    let len = self.string(depth + 1)?.chars().count();
                    self.need(")")?;
                    append(&mut result, &len.to_string())?;
                } else if name == "copy" {
                    self.need("(")?;
                    let text = self.string(depth + 1)?;
                    self.need(",")?;
                    let start = self.index(depth + 1)?;
                    self.need(",")?;
                    let length = self.index(depth + 1)?;
                    self.need(")")?;
                    if start == 0 {
                        return Err("Copy starts at character 1");
                    }
                    append(
                        &mut result,
                        &text
                            .chars()
                            .skip(start - 1)
                            .take(length)
                            .collect::<String>(),
                    )?;
                } else {
                    let key = match name.as_str() {
                        "text" | "name" if self.col == "Name" => "Name",
                        "designator" => "Designator",
                        "value" => "Value",
                        _ => return Err("Use !, a supported field, quoted text or Copy"),
                    };
                    self.row
                        .field(key)
                        .ok_or("Field unavailable on this object")?;
                    append(&mut result, &self.row.text(key))?;
                }
            }
            if !self.eat("+") {
                break;
            }
        }
        Ok(result)
    }
    fn index(&mut self, depth: u8) -> Eval<usize> {
        let (n, dim) = self.number(depth, 0)?;
        if dim || n.fract() != 0. || !(0.0..=i32::MAX as f64).contains(&n) {
            return Err("Expected a non-negative integer index");
        }
        Ok(n as usize)
    }
    // Bare numbers are scalars until added to a length or assigned to Width.
    fn number(&mut self, depth: u8, priority: u8) -> Eval<(f64, bool)> {
        if depth > 32 {
            return Err("Nesting exceeds 32 levels");
        }
        let (mut value, mut length) = if self.eat("(") {
            let n = self.number(depth + 1, 0)?;
            self.need(")")?;
            n
        } else if self.eat("[") {
            let n = self.number(depth + 1, 0)?;
            self.need("]")?;
            n
        } else if self.eat("-") {
            let (v, l) = self.number(depth + 1, 3)?;
            (-v, l)
        } else if self.eat("+") {
            self.number(depth + 1, 3)?
        } else {
            let token = self.token(|c| c.is_ascii_digit() || c == '.');
            if token.is_empty() {
                let name = if self.eat("!") {
                    "!".into()
                } else {
                    self.name()
                };
                match name.as_str() {
                    "width" | "width_mm" | "!" if self.col == WIDTH => (
                        self.row.text(WIDTH).parse().map_err(|_| "Missing Width")?,
                        true,
                    ),
                    "length" if self.col != WIDTH => {
                        self.need("(")?;
                        let n = self.string(depth + 1)?.chars().count();
                        self.need(")")?;
                        (n as f64, false)
                    }
                    "sqrt" if self.col == WIDTH => {
                        self.need("(")?;
                        let (n, l) = self.number(depth + 1, 0)?;
                        self.need(")")?;
                        if l || n < 0. {
                            return Err("sqrt requires a non-negative scalar");
                        }
                        (n.sqrt(), false)
                    }
                    _ => return Err("Expected a number or supported function"),
                }
            } else {
                let n = token.parse::<f64>().map_err(|_| "Invalid decimal")?;
                match self.name().as_str() {
                    "" => (n, false),
                    "mm" => (n, true),
                    "mil" => (n * 0.0254, true),
                    _ => return Err("Use mm or mil"),
                }
            }
        };
        loop {
            if !value.is_finite() || value.abs() > 9_007_199_254_740_991. {
                return Err("Numeric overflow");
            }
            self.rest = self.rest.trim_start();
            let Some(op) = self.rest.chars().next() else {
                break;
            };
            let level = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if priority >= level {
                break;
            }
            self.rest = &self.rest[1..];
            let (rhs, unit) = self.number(depth + 1, level)?;
            value = match op {
                '+' => value + rhs,
                '-' => value - rhs,
                '*' if length && unit => return Err("Cannot multiply two lengths"),
                '*' => value * rhs,
                '/' if rhs == 0. => return Err("Division by zero"),
                '/' if unit => return Err("Divide by a scalar"),
                _ => value / rhs,
            };
            length |= unit;
        }
        Ok((value, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(name: &str) -> Row {
        let mut r = Row::new(
            Id::new_v4(),
            "Component",
            name.into(),
            Point::new(0, 0),
            0,
            ["Value", "Name", WIDTH],
            ["α'β".into(), name.into(), "0.2".into()],
        );
        r.tab = Tab::Schematic;
        r.designator = Some(name.into());
        r
    }
    #[test]
    fn cab_cyb_collision_and_unicode_copy() {
        for name in ["CAB", "CYB"] {
            assert_eq!(
                formula(&row(name), "Designator", "Copy(!,1,1) + 'X' + Copy(!,3,1)").unwrap(),
                "CXB"
            );
        }
        assert_eq!(
            formula(
                &row("CY123B"),
                "Designator",
                "Copy(!, 1, Length(!)-2) + 'X' + Copy(!, Length(!),1)"
            )
            .unwrap(),
            "CY12XB"
        );
        assert_eq!(
            formula(
                &row("C1"),
                "Value",
                "Copy(Value, 3, 1) + 'It''s' + Designator"
            )
            .unwrap(),
            "βIt'sC1"
        );
        assert!(formula(&row("CAB"), "Designator", "Copy(!,0,1)").is_err());
        assert!(formula(&row("CAB"), "Designator", "missing + !").is_err());
        assert!(formula(&row("CAB"), "Designator", "'abc").is_err());
        assert!(formula(&row("CAB"), "Designator", &"!".repeat(4097)).is_err());
        assert!(direct(&row(&"x".repeat(8193)), "Designator", "{x=xx}").is_err());
    }
    #[test]
    fn wb_port_and_literal_input() {
        let mut r = row("XPort8x_Out[7..0]");
        r.kind = "Net Label";
        assert_eq!(
            direct(&r, "Name", "{X=Y}{8=32}{7=31}").unwrap(),
            "YPort32x_Out[31..0]"
        );
        assert_eq!(
            formula(
                &r,
                "Name",
                "'Y' + Copy(Text,2,4) + '32' + Copy(Text,7,6) + '31..0]'"
            )
            .unwrap(),
            "YPort32x_Out[31..0]"
        );
        for (input, result) in [
            ("! + 'a'", "! + 'a'"),
            ("\\{X=Y}", "{X=Y}"),
            ("X{A=B}", "X{A=B}"),
        ] {
            assert_eq!(direct(&r, "Name", input).unwrap(), result);
        }
    }
    #[test]
    fn numeric_units_precedence_bounds_and_depth() {
        let r = row("A");
        for (input, result) in [
            ("! + 1mil", "0.2254"),
            ("width_mm*2", "0.4"),
            ("! + 1", "1.2"),
            ("sqrt(100)", "10"),
            ("-(1-2)*Width + 1mil / 2", "0.2127"),
            ("+.2004005mm", "0.200401"),
        ] {
            assert_eq!(direct(&r, WIDTH, input).unwrap(), result);
        }
        for expr in [
            "! / 0",
            "! * 2mil",
            "sqrt(!)",
            "-1",
            "0",
            "1mm * 2mm",
            "sqrt(-1)",
            "! / 2mm",
            "! + x",
            "2mm!",
            "Width+",
            "1e10",
            "100001",
            "99999999999999999999999999999",
        ] {
            assert!(direct(&r, WIDTH, expr).is_err(), "{expr}");
        }
        assert!(direct(&r, WIDTH, &format!("{}1{}", "(".repeat(33), ")".repeat(33))).is_err());
    }
}
