//! LibrePCB record reader. Decimal coordinates and identifiers retain their spelling.
use anyhow::{Result, anyhow, bail, ensure};

#[derive(Clone, PartialEq, serde::Serialize)]
pub enum Node {
    Atom(String),
    List(Vec<Node>),
}

impl Node {
    pub(crate) fn items(&self) -> &[Node] {
        match self {
            Self::List(items) => items,
            Self::Atom(_) => &[],
        }
    }

    pub fn atom(&self, index: usize) -> Result<&str> {
        match self.items().get(index) {
            Some(Self::Atom(value)) => Ok(value),
            _ => bail!("expected atom at position {index}"),
        }
    }

    pub fn children<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Node> {
        self.items()
            .iter()
            .filter(move |n| n.atom(0).ok() == Some(tag))
    }

    pub fn one(&self, tag: &str) -> Result<&Node> {
        let mut found = self.items().iter().filter(|n| n.atom(0).ok() == Some(tag));
        let value = found.next().ok_or_else(|| anyhow!("missing {tag}"))?;
        ensure!(found.next().is_none(), "ambiguous {tag}");
        Ok(value)
    }

    /// A single field with exactly one atomic argument.
    pub(crate) fn scalar(&self, tag: &str) -> Result<&str> {
        let field = self.one(tag)?;
        ensure!(field.items().len() == 2, "expected one value for {tag}");
        field.atom(1)
    }

    pub fn value(&self, tag: &str) -> Result<&str> {
        self.one(tag)?.atom(1)
    }

    pub fn parse(input: &str) -> Result<Self> {
        let mut chars = input.chars().peekable();
        let mut stack: Vec<Vec<Node>> = Vec::new();
        let mut root = None;
        while let Some(ch) = chars.next() {
            let node = match ch {
                c if c.is_whitespace() => continue,
                '(' => {
                    ensure!(stack.len() < 64, "excessive list nesting");
                    stack.push(Vec::new());
                    continue;
                }
                ')' => Self::List(stack.pop().ok_or_else(|| anyhow!("unmatched ')'"))?),
                '"' => {
                    let mut value = String::new();
                    loop {
                        match chars.next().ok_or_else(|| anyhow!("unterminated string"))? {
                            '"' => break,
                            '\\' => value.push(match chars.next() {
                                Some('n') => '\n',
                                Some('r') => '\r',
                                Some('t') => '\t',
                                Some(c @ ('"' | '\\')) => c,
                                c => bail!("unsupported string escape {c:?}"),
                            }),
                            c => value.push(c),
                        }
                    }
                    Self::Atom(value)
                }
                c => {
                    let mut value = String::from(c);
                    while let Some(c) =
                        chars.next_if(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '"'))
                    {
                        value.push(c);
                    }
                    Self::Atom(value)
                }
            };
            if let Some(list) = stack.last_mut() {
                list.push(node);
            } else {
                ensure!(root.replace(node).is_none(), "multiple root expressions");
            }
        }
        ensure!(stack.is_empty(), "unterminated list");
        root.ok_or_else(|| anyhow!("empty record"))
    }
}
