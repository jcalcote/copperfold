//! Selection queries over editable schematic and PCB objects.
use eda_model::{Id, ProjectState, Unit, units::parse_length};
use std::collections::{HashMap, HashSet};
mod rows;
pub use rows::*;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    L,
    R,
    Op(String),
}
fn lex(input: &str) -> Result<Vec<Token>, String> {
    if input.len() > 4096 {
        return Err("Expression exceeds 4096 bytes".into());
    }
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        tokens.push(match c {
            '(' => Token::L,
            ')' => Token::R,
            '\'' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        None => return Err("Unclosed string literal".into()),
                        Some('\'') if chars.next_if_eq(&'\'').is_some() => s.push('\''),
                        Some('\'') => break,
                        Some(ch) => s.push(ch),
                    }
                }
                Token::Text(s)
            }
            '=' | '<' | '>' => {
                let mut op = c.to_string();
                if let Some(ch) =
                    chars.next_if(|&ch| (c != '=' && ch == '=') || (c == '<' && ch == '>'))
                {
                    op.push(ch);
                }
                Token::Op(op)
            }
            _ if c.is_alphanumeric() || matches!(c, '_' | '-' | '.') => {
                let mut s = c.to_string();
                while let Some(ch) =
                    chars.next_if(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.'))
                {
                    s.push(ch);
                }
                Token::Word(s.to_ascii_lowercase())
            }
            _ => return Err(format!("Unexpected character {c}")),
        });
        if tokens.len() > 256 {
            return Err("Use at most 256 terms and operators".into());
        }
    }
    Ok(tokens)
}
enum Expr {
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
    Flag(String),
    Text(String, String, String),
    Number(String, String, i64),
    Present(String),
    Boolean(String, bool),
}
struct Parser {
    depth: usize,
    interactive: bool,
    tokens: std::vec::IntoIter<Token>,
}
impl Parser {
    fn take(&mut self, t: &Token) -> bool {
        if self.tokens.as_slice().first() == Some(t) {
            self.tokens.next();
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> Result<String, String> {
        match self.tokens.next() {
            Some(Token::Word(w)) => Ok(w),
            _ => Err("Expected a keyword or number".into()),
        }
    }
    fn string(&mut self) -> Result<String, String> {
        match self.tokens.next() {
            Some(Token::Text(s)) => Ok(s),
            _ => Err("Expected a single-quoted string".into()),
        }
    }
    fn expect(&mut self, t: Token) -> Result<(), String> {
        if self.take(&t) {
            Ok(())
        } else {
            Err(format!(
                "Expected {}",
                if t == Token::L { "(" } else { ")" }
            ))
        }
    }
    fn or(&mut self) -> Result<Expr, String> {
        let mut expr = self.and()?;
        while self.take(&Token::Word("or".into())) {
            expr = Expr::Or(Box::new(expr), Box::new(self.and()?));
        }
        Ok(expr)
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut expr = self.term()?;
        while self.take(&Token::Word("and".into())) {
            expr = Expr::And(Box::new(expr), Box::new(self.term()?));
        }
        Ok(expr)
    }
    fn term(&mut self) -> Result<Expr, String> {
        if self.depth >= 32 {
            return Err("Limit nesting to 32 levels".into());
        }
        self.depth += 1;
        let expr = self.atom();
        self.depth -= 1;
        expr
    }
    fn atom(&mut self) -> Result<Expr, String> {
        if self.take(&Token::L) {
            let expr = self.or()?;
            self.expect(Token::R)?;
            return Ok(expr);
        }
        let key = self.word()?;
        match key.as_str() {
            "not" => Ok(Expr::Not(Box::new(self.term()?))),
            "has" => {
                self.expect(Token::L)?;
                let field = self.word()?;
                self.expect(Token::R)?;
                self.check(&field)?;
                Ok(Expr::Present(field))
            }
            "iscustompadshapeonlayer" | "innet" | "incomponent" | "onlayer" | "existsonlayer" => {
                self.expect(Token::L)?;
                let text = self.string()?;
                self.expect(Token::R)?;
                self.boolean(Expr::Text(key, "=".into(), text))
            }
            "asmils" | "asmm" => {
                self.expect(Token::L)?;
                let field = self.word()?;
                self.expect(Token::R)?;
                if !DIMENSIONS.contains(&field.as_str()) {
                    return Err("Expected a dimension such as Width or HoleDiameter".into());
                }
                self.number(
                    field,
                    if key == "asmm" {
                        Unit::Millimeter
                    } else {
                        Unit::Mil
                    },
                )
            }
            "all"
            | "true"
            | "false"
            | "isjumpercomponent"
            | "iscomponent"
            | "ispart"
            | "iscustomshapepad"
            | "ispad"
            | "isvia"
            | "istrack"
            | "isblanket"
            | "isparameterset"
            | "iscompilemask"
            | "iswire"
            | "isjunction"
            | "isnetlabel"
            | "inanynet"
            | "issmtpin"
            | "isthrupin"
            | "istestpoint"
            | "testpoint"
            | "isassytestpoint"
            | "isfabtestpoint"
            | "testpointfab"
            | "testpointassy"
            | "testpointfabtop"
            | "testpointfabbottom"
            | "testpointassytop"
            | "testpointassybottom"
            | "testpointtop"
            | "testpointbottom"
            | "ispin"
            | "isport"
            | "isbus"
            | "isbusentry"
            | "issheetentry"
            | "issheetsymbol"
            | "ispowerport"
            | "ispowerflag"
            | "isarc"
            | "isfill"
            | "isregion"
            | "isstring"
            | "ispolygon"
            | "ismountinghole"
            | "iskeepout"
            | "isdimension"
            | "ismask"
            | "ispaste"
            | "isslot"
            | "iscutout"
            | "isteardrop"
            | "inanycomponent" => self.boolean(Expr::Flag(key)),
            _ => {
                self.check(&key)?;
                if BOOL.contains(&key.as_str()) {
                    return self.boolean(Expr::Boolean(key, true));
                }
                if NUMBERS.contains(&key.as_str()) {
                    return self.number(key, Unit::Native);
                }
                if DIMENSIONS.contains(&key.as_str()) {
                    return Err(format!("Specify AsMM({key}) or AsMils({key})"));
                }
                let op = match self.tokens.next() {
                    Some(Token::Op(v)) if matches!(v.as_str(), "=" | "<>") => v,
                    Some(Token::Word(v)) if v == "like" => v,
                    _ => return Err("Expected =, <> or Like".into()),
                };
                Ok(Expr::Text(key, op, self.string()?))
            }
        }
    }
    fn check(&self, key: &str) -> Result<(), String> {
        if key == "selected" && !self.interactive {
            return Err("Selected requires a desktop selection snapshot".into());
        }
        if [TEXT, DIMENSIONS, NUMBERS, BOOL]
            .iter()
            .any(|v| v.contains(&key))
        {
            Ok(())
        } else {
            Err(format!("Unsupported query keyword '{key}'"))
        }
    }
    fn boolean(&mut self, expr: Expr) -> Result<Expr, String> {
        let neq = self.take(&Token::Op("<>".into()));
        if !neq && !self.take(&Token::Op("=".into())) {
            return Ok(expr);
        }
        let truth = match self.tokens.next() {
            Some(Token::Text(v) | Token::Word(v)) if v.eq_ignore_ascii_case("true") => !neq,
            Some(Token::Text(v) | Token::Word(v)) if v.eq_ignore_ascii_case("false") => neq,
            _ => return Err("Expected True or False".into()),
        };
        Ok(match expr {
            Expr::Boolean(k, _) => Expr::Boolean(k, truth),
            _ if truth => expr,
            _ => Expr::Not(Box::new(expr)),
        })
    }
    fn number(&mut self, field: String, unit: Unit) -> Result<Expr, String> {
        let Some(Token::Op(op)) = self.tokens.next() else {
            return Err("Expected a numeric comparison".into());
        };
        let n = self.word()?;
        let number = if unit == Unit::Native {
            let val = n.parse::<f64>().map_err(|_| "Expected decimal number")?;
            if !val.is_finite()
                || val.abs() > 1e10
                || n.contains('e')
                || n.split_once('.').is_some_and(|(_, s)| s.len() > 6)
            {
                return Err(
                    "Use a decimal number up to 10¹⁰ with at most six fractional places".into(),
                );
            }
            (val * 1e6).round() as i64
        } else {
            parse_length(&n, unit).map_err(|e| e.to_string())?
        };
        Ok(Expr::Number(field, op, number))
    }
}
const DIMENSIONS: &[&str] = &[
    "width",
    "height",
    "holediameter",
    "diameter",
    "x",
    "y",
    "clearance",
    "gap",
    "length",
];
const NUMBERS: &[&str] = &["rotation", "vertices", "priority"];
const BOOL: &[&str] = &[
    "locked",
    "selected",
    "mirrored",
    "collapsed",
    "custom",
    "jumper",
    "tentedtop",
    "tentedbottom",
];
const TEXT: &[&str] = &[
    "io",
    "objectkind",
    "designator",
    "value",
    "symbol",
    "footprint",
    "layer",
    "net",
    "name",
    "comment",
    "owner",
    "sheet",
    "source",
    "shape",
    "pinname",
    "symbolid",
    "footprintid",
    "sheetid",
    "netid",
    "ownerid",
    "layerid",
    "pour",
];
pub fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
pub fn like(value: &str, pattern: &str) -> bool {
    like_exact(&value.to_lowercase(), &pattern.to_lowercase())
}
pub(crate) fn like_exact(value: &str, pattern: &str) -> bool {
    let value: Vec<_> = value.chars().collect();
    let pattern: Vec<_> = pattern.chars().collect();
    let (mut a, mut b, mut star, mut retry) = (0, 0, None, 0);
    while a < value.len() {
        if b < pattern.len() && (pattern[b] == '?' || pattern[b] != '*' && pattern[b] == value[a]) {
            a += 1;
            b += 1;
        } else if b < pattern.len() && pattern[b] == '*' {
            star = Some(b);
            retry = a;
            b += 1;
        } else if let Some(p) = star {
            retry += 1;
            a = retry;
            b = p + 1;
        } else {
            return false;
        }
    }
    pattern[b..].iter().all(|c| *c == '*')
}

pub struct Query(Expr);
impl Query {
    pub fn parse(expression: &str, interactive: bool) -> Result<Self, String> {
        let mut parser = Parser {
            tokens: lex(expression)?.into_iter(),
            depth: 0,
            interactive,
        };
        let expr = parser.or()?;
        if parser.tokens.next().is_some() {
            return Err("Unexpected text after expression".into());
        }
        Ok(Self(expr))
    }
    pub fn matches(&self, r: &Row, exact: bool) -> bool {
        self.0.matches(r, exact)
    }
}
impl Expr {
    fn matches(&self, r: &Row, exact: bool) -> bool {
        match self {
            Self::And(a, b) => a.matches(r, exact) && b.matches(r, exact),
            Self::Or(a, b) => a.matches(r, exact) || b.matches(r, exact),
            Self::Not(a) => !a.matches(r, exact),
            Self::Present(k) => r.get(k).is_some(),
            Self::Boolean(k, b) => r.get(k) == Some(&Value::Bool(*b)),
            Self::Flag(k) => match k.as_str() {
                "all" | "true" => true,
                "false" => false,
                "iscustomshapepad" => r.get("Custom") == Some(&Value::Bool(true)),
                "isjumpercomponent" => r.get("Jumper") == Some(&Value::Bool(true)),
                "inanynet" => r.get("Net").is_some(),
                "inanycomponent" => r.get("Owner").is_some(),
                "istestpoint" | "testpoint" => r.test.contains(&true),
                "isfabtestpoint" | "testpointfab" => r.test[0] || r.test[1],
                "isassytestpoint" | "testpointassy" => r.test[2] || r.test[3],
                "testpointfabtop" => r.test[0],
                "testpointfabbottom" => r.test[1],
                "testpointassytop" => r.test[2],
                "testpointassybottom" => r.test[3],
                "testpointtop" => r.test[0] || r.test[2],
                "testpointbottom" => r.test[1] || r.test[3],
                "issmtpin" => r.kind == "Pad" && r.get("HoleDiameter") == Some(&Value::Length(0)),
                "isthrupin" => {
                    r.kind == "Pad"
                        && matches!(r.get("HoleDiameter"),Some(Value::Length(n)) if *n>0)
                }
                "isblanket" => matches!(r.kind, "Blanket" | "KiCad rule area"),
                "isparameterset" => matches!(r.kind, "Parameter Set" | "Label parameters"),
                _ => k
                    .strip_prefix("is")
                    .is_some_and(|v| v.eq_ignore_ascii_case(&r.kind.replace(' ', ""))),
            },
            Self::Number(k, op, n) => {
                let Some(Value::Length(v) | Value::Number(v)) = r.get(k) else {
                    return false;
                };
                match op.as_str() {
                    "=" => v == n,
                    "<>" => v != n,
                    "<" => v < n,
                    "<=" => v <= n,
                    ">" => v > n,
                    _ => v >= n,
                }
            }
            Self::Text(k, op, s) => {
                let key = match k.as_str() {
                    "innet" => "net",
                    "incomponent" => "owner",
                    "onlayer" => "layer",
                    "iscustompadshapeonlayer" if r.get("Custom") != Some(&Value::Bool(true)) => {
                        return false;
                    }
                    "iscustompadshapeonlayer" => "layer",
                    "existsonlayer" if r.spans.iter().any(|name| name.eq_ignore_ascii_case(s)) => {
                        return true;
                    }
                    "existsonlayer" => "layer",
                    _ => k,
                };
                let Some(Value::Text(v)) = r.get(key) else {
                    return false;
                };
                if exact
                    && (key == "net"
                        || (key == "name" && matches!(r.kind, "Net Label" | "Power Port")))
                {
                    return match op.as_str() {
                        "like" => like_exact(v, s),
                        "<>" => v != s,
                        _ => v == s,
                    };
                }
                match op.as_str() {
                    "like" => like(v, s),
                    "<>" => !v.eq_ignore_ascii_case(s),
                    _ => v.eq_ignore_ascii_case(s),
                }
            }
        }
    }
}

pub fn matching(s: &ProjectState, doc: Id, expression: &str) -> Result<Vec<Id>, String> {
    let query = Query::parse(expression, false)?;
    let mut ids = vec![];
    visit(s, &s.schematic, doc, None, |id, row| {
        if query.matches(&row, s.manifest.exact_names()) {
            ids.push(id)
        }
    })?;
    ids.sort_unstable();
    Ok(ids)
}
