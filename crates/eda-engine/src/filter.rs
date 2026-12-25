//! Selection queries over editable schematic and PCB objects.
use eda_model::{Id, ProjectState, Unit, units::parse_length};
use std::collections::HashMap;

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
    Length(String, String, i64),
}
struct Parser {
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
        if self.take(&Token::L) {
            let expr = self.or()?;
            self.expect(Token::R)?;
            return Ok(expr);
        }
        let key = self.word()?;
        match key.as_str() {
            "not" => Ok(Expr::Not(Box::new(self.term()?))),
            "all"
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
            | "testpointbottom" => {
                let flag = Expr::Flag(key);
                if self.take(&Token::Op("=".into())) {
                    let truth = match self.tokens.next() {
                        Some(Token::Text(v) | Token::Word(v)) => v.to_ascii_lowercase(),
                        _ => return Err("Expected True or False".into()),
                    };
                    match truth.as_str() {
                        "true" => Ok(flag),
                        "false" => Ok(Expr::Not(Box::new(flag))),
                        _ => Err("Expected True or False".into()),
                    }
                } else {
                    Ok(flag)
                }
            }
            "iscustompadshapeonlayer" | "innet" | "incomponent" | "onlayer" | "existsonlayer" => {
                self.expect(Token::L)?;
                let text = self.string()?;
                self.expect(Token::R)?;
                Ok(Expr::Text(key, "=".into(), text))
            }
            "asmils" | "asmm" => {
                self.expect(Token::L)?;
                let field = self.word()?;
                self.expect(Token::R)?;
                if !matches!(field.as_str(), "width" | "holediameter") {
                    return Err("Supported dimensions are Width and HoleDiameter".into());
                }
                let Some(Token::Op(op)) = self.tokens.next() else {
                    return Err("Expected a numeric comparison".into());
                };
                let number = parse_length(
                    &self.word()?,
                    if key == "asmm" {
                        Unit::Millimeter
                    } else {
                        Unit::Mil
                    },
                )
                .map_err(|e| e.to_string())?;
                Ok(Expr::Length(field, op, number))
            }
            "objectkind" | "net" | "name" | "footprint" | "layer" | "designator" | "comment" => {
                let op = match self.tokens.next() {
                    Some(Token::Op(v)) if matches!(v.as_str(), "=" | "<>") => v,
                    Some(Token::Word(v)) if v == "like" => v,
                    _ => return Err("Expected =, <> or Like".into()),
                };
                Ok(Expr::Text(key, op, self.string()?))
            }
            _ => Err(format!("Unsupported query keyword '{key}'")),
        }
    }
}
#[derive(Default)]
struct Row<'a> {
    custom: bool,
    jumper: bool,
    kind: &'static str,
    name: Option<&'a str>,
    net: Option<&'a str>,
    owner: Option<&'a str>,
    footprint: Option<&'a str>,
    comment: Option<&'a str>,
    layers: u64,
    width: Option<i64>,
    hole: Option<i64>,
    test: [bool; 4],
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
impl Expr {
    fn matches(&self, r: &Row<'_>, exact: bool) -> bool {
        match self {
            Self::And(a, b) => a.matches(r, exact) && b.matches(r, exact),
            Self::Or(a, b) => a.matches(r, exact) || b.matches(r, exact),
            Self::Not(a) => !a.matches(r, exact),
            Self::Flag(k) => match k.as_str() {
                "all" => true,
                "iscustomshapepad" => r.custom,
                "isjumpercomponent" => r.jumper,
                "inanynet" => r.net.is_some(),
                "istestpoint" | "testpoint" => r.test.contains(&true),
                "isfabtestpoint" | "testpointfab" => r.test[0] || r.test[1],
                "isassytestpoint" | "testpointassy" => r.test[2] || r.test[3],
                "testpointfabtop" => r.test[0],
                "testpointfabbottom" => r.test[1],
                "testpointassytop" => r.test[2],
                "testpointassybottom" => r.test[3],
                "testpointtop" => r.test[0] || r.test[2],
                "testpointbottom" => r.test[1] || r.test[3],
                "issmtpin" => r.kind == "Pad" && r.hole == Some(0),
                "isthrupin" => r.kind == "Pad" && r.hole.is_some_and(|h| h > 0),
                "isblanket" => matches!(r.kind, "Blanket" | "KiCad rule area"),
                "isparameterset" => matches!(r.kind, "Parameter Set" | "Label parameters"),
                "iscompilemask" => r.kind == "Compile Mask",
                "isnetlabel" => r.kind == "Net Label",
                _ => k
                    .strip_prefix("is")
                    .is_some_and(|v| v.eq_ignore_ascii_case(r.kind)),
            },
            Self::Length(k, op, n) => {
                let value = if k == "width" { r.width } else { r.hole };
                value.is_some_and(|v| match op.as_str() {
                    "=" => v == *n,
                    "<>" => v != *n,
                    "<" => v < *n,
                    "<=" => v <= *n,
                    ">" => v > *n,
                    _ => v >= *n,
                })
            }
            Self::Text(k, op, s) => {
                if k == "iscustompadshapeonlayer" && !r.custom {
                    return false;
                }
                if k == "existsonlayer" {
                    return match s.to_ascii_lowercase().as_str() {
                        "top layer" => r.layers & 1 != 0,
                        "bottom layer" => r.layers & 2 != 0,
                        "multi-layer" => r.layers == 3,
                        _ => false,
                    };
                }
                let v = match k.as_str() {
                    "innet" | "net" => r.net,
                    "incomponent" => r.owner,
                    "footprint" => r.footprint,
                    "objectkind" => Some(r.kind),
                    "name" => r.name,
                    "designator" => r.name.filter(|_| matches!(r.kind, "Component" | "Part")),
                    "comment" => r.comment,
                    _ => match r.layers {
                        1 => Some("Top Layer"),
                        2 => Some("Bottom Layer"),
                        3 => Some("Multi-Layer"),
                        _ => None,
                    },
                };
                if exact
                    && (matches!(k.as_str(), "innet" | "net")
                        || (k == "name" && matches!(r.kind, "Net Label" | "Power Port")))
                {
                    return v.is_some_and(|v| match op.as_str() {
                        "like" => like_exact(v, s),
                        "<>" => v != s,
                        _ => v == s,
                    });
                }
                v.is_some_and(|v| match op.as_str() {
                    "like" => like(v, s),
                    "<>" => !v.eq_ignore_ascii_case(s),
                    _ => v.eq_ignore_ascii_case(s),
                })
            }
        }
    }
}

pub fn matching(s: &ProjectState, doc: Id, expression: &str) -> Result<Vec<Id>, String> {
    let mut parser = Parser {
        tokens: lex(expression)?.into_iter(),
    };
    let expr = parser.or()?;
    if parser.tokens.next().is_some() {
        return Err("Unexpected text after expression".into());
    }
    let mut ids = Vec::new();
    let mut add = |id, r: Row<'_>| {
        if expr.matches(&r, s.manifest.exact_names()) {
            ids.push(id);
        }
    };
    let footprints: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f.name.as_str()))
        .collect();
    if let Some(sheet) = s.schematic.document(doc) {
        for c in &sheet.components {
            let display = s
                .symbols
                .symbols
                .iter()
                .find(|v| v.id == c.symbol_id)
                .map(|v| v.part_designator(&c.designator));
            add(
                c.id,
                Row {
                    kind: "Part",
                    name: display.as_deref(),
                    owner: Some(&c.designator),
                    footprint: c.footprint_id.and_then(|id| footprints.get(&id).copied()),
                    comment: Some(&c.value),
                    ..Default::default()
                },
            );
        }
        for d in sheet.sheets.iter().flat_map(|p| &p.directives) {
            add(
                d.id,
                Row {
                    kind: d.name(),
                    ..Default::default()
                },
            );
        }
        for m in sheet.sheets.iter().flat_map(|p| &p.masks) {
            add(
                m.id,
                Row {
                    kind: "Compile Mask",
                    ..Default::default()
                },
            );
        }
        for w in &sheet.wires {
            add(
                w.id,
                Row {
                    kind: "Wire",
                    ..Default::default()
                },
            );
        }
        for j in &sheet.junctions {
            add(
                j.id,
                Row {
                    kind: "Junction",
                    ..Default::default()
                },
            );
        }
        for l in &sheet.labels {
            add(
                l.id,
                Row {
                    kind: l.kind(),
                    name: Some(&l.name),
                    ..Default::default()
                },
            );
        }
    } else if doc == s.pcb.id {
        let nets: HashMap<_, _> = s.pcb.nets.iter().map(|n| (n.id, n.name.as_str())).collect();
        let comps: HashMap<_, _> = s.pcb.components.iter().map(|c| (c.id, c)).collect();
        let lands: HashMap<_, _> = s
            .footprints
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .map(|p| (p.id, p))
            .collect();
        let values: HashMap<_, _> = s
            .schematic
            .components
            .iter()
            .map(|c| (c.physical_id(), c.value.as_str()))
            .collect();
        for c in &s.pcb.components {
            add(
                c.id,
                Row {
                    kind: "Component",
                    jumper: c.connections.discrete,
                    name: Some(&c.designator),
                    footprint: footprints.get(&c.footprint_id).copied(),
                    comment: c
                        .connections
                        .comment
                        .as_deref()
                        .or_else(|| values.get(&c.source_component_id).copied()),
                    layers: if c.bottom { 2 } else { 1 },
                    ..Default::default()
                },
            );
        }
        for p in &s.pcb.pads {
            let owner = comps.get(&p.component_id);
            let land = lands.get(&p.footprint_pad_id);
            let mask = land.map_or(0, |l| l.layer_mask & 3);
            add(
                p.id,
                Row {
                    kind: "Pad",
                    custom: land.is_some_and(|p| p.custom.is_some()),
                    name: Some(&p.number),
                    owner: owner.map(|c| c.designator.as_str()),
                    net: p.net_id.and_then(|id| nets.get(&id).copied()),
                    layers: if owner.is_some_and(|c| c.bottom) {
                        ((mask & 1) << 1) | ((mask & 2) >> 1)
                    } else {
                        mask
                    },
                    hole: land.map(|l| l.drill),
                    test: p.testpoints,
                    ..Default::default()
                },
            );
        }
        for v in &s.pcb.vias {
            add(
                v.id,
                Row {
                    kind: "Via",
                    net: nets.get(&v.net_id).copied(),
                    layers: v.layer_mask,
                    hole: Some(v.drill),
                    test: v.testpoints,
                    ..Default::default()
                },
            );
        }
        for t in &s.pcb.tracks {
            add(
                t.id,
                Row {
                    kind: "Track",
                    net: nets.get(&t.net_id).copied(),
                    layers: t.layer.bit(),
                    width: Some(t.width),
                    ..Default::default()
                },
            );
        }
        for h in &s.pcb.board.mounting_holes {
            add(
                h.id,
                Row {
                    kind: "Mounting Hole",
                    hole: Some(h.diameter),
                    layers: 3,
                    ..Default::default()
                },
            );
        }
    } else {
        return Err("Choose a schematic or PCB document".into());
    }
    ids.sort_unstable();
    Ok(ids)
}
