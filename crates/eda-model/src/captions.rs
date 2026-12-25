//! PCB text expressions are evaluated only against this document's snapshot.
//! Keep the result on the primitive for hit tests and previews. Never trust a
//! serialised result without comparing it to a fresh expansion.
use crate::{
    Id, Pcb,
    primitive::{Face, Kind, Primitive},
    schematic::TextAnchor,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameters {
    pub project: BTreeMap<String, String>,
    pub board: BTreeMap<String, String>,
}
impl Parameters {
    pub fn empty(&self) -> bool {
        self.project.is_empty() && self.board.is_empty()
    }
    pub fn valid(&self) -> bool {
        self.project
            .iter()
            .chain(&self.board)
            .all(|(k, v)| !k.is_empty() && k.len() <= 4096 && v.len() <= 1048576)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caption {
    /// Signed sub-degree portion of Primitive::rotation, in microdegrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation_residual: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper_source: Option<Box<CopperSource>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    pub owner: Option<Id>,
    /// Empty for independent user strings, including literal copies.
    pub field: String,
    pub original: Option<String>,
    pub kicad: bool,
    pub hidden: bool,
    pub upright: bool,
    pub horizontal: TextAnchor,
    pub vertical: TextAnchor,
    /// Nominal character width. Zero follows height.
    pub advance: i64,
    pub unsupported: Option<String>,
    pub display: Result<String, String>,
}
fn is_zero(value: &i32) -> bool {
    *value == 0
}
impl Default for Caption {
    fn default() -> Self {
        Self {
            owner: None,
            rotation_residual: 0,
            copper_source: None,
            review: None,
            field: String::new(),
            original: None,
            kicad: false,
            hidden: false,
            upright: false,
            horizontal: TextAnchor::Start,
            vertical: TextAnchor::End,
            advance: 0,
            unsupported: None,
            display: Ok(String::new()),
        }
    }
}
/// Original KiCad node, including unrounded dimensions, signed source
/// angle and optional cached drawing data. Footprint anchors are local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopperSource {
    pub face: Face,
    pub record: String,
    pub resolved: Result<String, String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Metal,
    ExteriorNote,
    Exclude,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub disposition: Disposition,
    pub digest: String,
}

impl Face {
    pub fn signal_layer(self) -> Option<crate::Layer> {
        match self {
            Self::Top => Some(crate::Layer::TopCopper),
            Self::Bottom => Some(crate::Layer::BottomCopper),
            Self::Inner(n) if crate::Layer::Inner(n).bit() != 0 => Some(crate::Layer::Inner(n)),
            _ => None,
        }
    }
}
impl Primitive {
    pub fn text_angle(&self) -> f64 {
        let fraction = self.caption.as_deref().map_or(0, |c| c.rotation_residual);
        (i32::from(self.rotation % 360) * 1_000_000 + fraction).rem_euclid(360_000_000) as f64
            / 1_000_000.
    }
    pub fn set_text_angle(&mut self, degrees: f64) {
        if let Some(c) = &mut self.caption {
            let micro = ((degrees % 360.) * 1_000_000.).round() as i32;
            self.rotation = (micro / 1_000_000).rem_euclid(360) as u16;
            c.rotation_residual = micro % 1_000_000;
        }
    }
    pub fn copper_text(&self) -> bool {
        self.kind == Kind::Text && self.face.signal_layer().is_some()
    }
    pub fn copper_dimension(&self) -> bool {
        self.mark.as_ref().is_some_and(|m| {
            !m.target()
                && m.film == crate::marks::Film::Drawing
                && (self.layers() != 0 || m.source_layer.ends_with(".Cu"))
                && !m.source_layer.is_empty()
        })
    }
    pub fn migrated_metal(&self) -> bool {
        if self.copper_dimension() {
            return true;
        }
        self.caption.as_ref().is_some_and(|c| {
            c.copper_source.is_some() || self.copper_text() && c.original.is_some()
        })
    }
    pub fn caption_owner(&self) -> Option<Id> {
        self.caption
            .as_ref()
            .and_then(|c| c.owner)
            .or_else(|| self.mark.as_ref().and_then(|m| m.owner))
    }
    pub fn hidden_text(&self) -> bool {
        self.ink.hidden || self.caption.as_ref().is_some_and(|c| c.hidden)
    }
    pub fn lettering(&self) -> &str {
        self.caption
            .as_ref()
            .map_or(&self.text, |c| c.display.as_deref().unwrap_or("[?]"))
    }
    pub fn valid_caption(&self) -> bool {
        self.caption.as_ref().is_none_or(|c| {
            c.rotation_residual.unsigned_abs() < 1_000_000
                && c.review
                    .as_ref()
                    .is_none_or(|r| self.migrated_metal() && r.digest.len() == 64)
                && c.copper_source.as_ref().is_none_or(|src| {
                    c.original.is_some()
                        && src.face.signal_layer().is_some()
                        && !src.record.is_empty()
                })
                && self.kind == Kind::Text
                && !matches!(self.face, Face::Drawing(_))
                && c.display.as_ref().ok().is_none_or(|v| v.len() <= 4096)
                && c.unsupported.as_ref().is_none_or(|s| !s.is_empty())
                && c.owner.is_none_or(|id| !id.is_nil())
                && c.field.len() <= 4096
                && c.original.as_ref().is_none_or(|s| s.len() <= 1048576)
                && (0..=400000000).contains(&c.advance)
                && (c.advance == 0 || c.advance > self.width)
                && self.text.len() <= 1048576
                && (!self.text.trim().is_empty()
                    || c.original.as_deref() == Some(self.text.as_str())
                    || c.hidden)
        })
    }
}
pub fn layer(face: Face, kicad: bool) -> String {
    match (face, kicad) {
        (Face::Top, true) => "F.Cu",
        (Face::Bottom, true) => "B.Cu",
        (Face::Inner(n), true) => return format!("In{n}.Cu"),
        (Face::Top, false) => "Top Layer",
        (Face::Bottom, false) => "Bottom Layer",
        (Face::Inner(n), false) => return format!("Mid-Layer {n}"),
        (Face::TopOverlay, true) => "F.Silkscreen",
        (Face::BottomOverlay, true) => "B.Silkscreen",
        (Face::TopOverlay, false) => "Top Overlay",
        (Face::BottomOverlay, false) => "Bottom Overlay",
        _ => "Mechanical 1",
    }
    .into()
}

pub struct Context<'a> {
    params: &'a Parameters,
    owners: HashMap<Id, &'a crate::BoardComponent>,
    fields: HashMap<Id, HashMap<&'a str, &'a Primitive>>,
}
impl<'a> Context<'a> {
    pub fn new(pcb: &'a Pcb) -> Self {
        let mut ctx = Self {
            params: &pcb.board.parameters,
            owners: pcb.components.iter().map(|c| (c.id, c)).collect(),
            fields: Default::default(),
        };
        for p in &pcb.board.primitives {
            if let Some(c) = &p.caption
                && let Some(id) = c.owner
                && !c.field.is_empty()
            {
                ctx.fields.entry(id).or_default().insert(&c.field, p);
            }
        }
        ctx
    }
    pub fn describe(&self, p: &Primitive, reason: &str) -> String {
        let owner = p
            .caption_owner()
            .and_then(|id| self.owners.get(&id).map(|o| o.designator.as_str()))
            .unwrap_or("PCB");
        let field = p.caption.as_deref().map_or("", |c| c.field.as_str());
        let owner = if field.is_empty() {
            owner.to_owned()
        } else {
            format!("{owner} {field}")
        };
        format!(
            "{owner} · {} · {:?} · {reason}. Edit the text or parameters, or hide the string.",
            layer(p.face, false),
            p.text
        )
    }
    pub fn resolve(&self, p: &Primitive) -> Result<String, String> {
        let mut text = String::new();
        self.expand(p, &p.text, &mut vec![], &mut 1024, &mut text)?;
        if let Some(ch) = text
            .chars()
            .find(|ch| !ch.is_ascii_graphic() && !matches!(ch, ' ' | '\n' | 'µ'))
        {
            return Err(format!("Unsupported character {ch:?}"));
        }
        Ok(text)
    }
    fn expand(
        &self,
        p: &Primitive,
        s: &str,
        stack: &mut Vec<String>,
        budget: &mut usize,
        out: &mut String,
    ) -> Result<(), String> {
        let c = p.caption.as_deref().ok_or("Missing caption")?;
        if stack.len() > 24 || *budget == 0 || s.len() > 4096 {
            return Err("Text expansion limit exceeded".into());
        }
        *budget -= 1;
        let append = |out: &mut String, v: &str| -> Result<(), String> {
            if out.len() + v.len() > 4096 {
                return Err("Text expansion limit exceeded".into());
            }
            out.push_str(v);
            Ok(())
        };
        if let Some(reason) = &c.unsupported {
            return Err(reason.clone());
        }
        if !c.kicad {
            if s.eq_ignore_ascii_case(".Layer_Name") {
                return append(out, &layer(p.face, false));
            }
            if s.eq_ignore_ascii_case(".Designator") {
                return append(
                    out,
                    self.owners
                        .get(&c.owner.ok_or("Missing component")?)
                        .ok_or("Unknown component")?
                        .designator
                        .as_str(),
                );
            }
            if s.eq_ignore_ascii_case(".Comment") {
                let v = self
                    .fields
                    .get(&c.owner.ok_or("Missing component")?)
                    .and_then(|f| f.get("Value"))
                    .ok_or("Missing Comment")?;
                if stack.iter().any(|k| k == "VALUE") {
                    return Err("Cyclic Comment".into());
                }
                stack.push("VALUE".into());
                self.expand(v, &v.text, stack, budget, out)?;
                stack.pop();
                return Ok(());
            }
            return append(out, s);
        }
        if ["~{", "_{", "^{", "${=", "@{", "$(", "%R", "%V"]
            .iter()
            .any(|m| s.contains(m))
        {
            return Err("Unsupported KiCad markup or expression".into());
        }
        let mut rest = s;
        while let Some((prefix, tail)) = rest.split_once("${") {
            append(out, prefix)?;
            let (name, next) = tail.split_once('}').ok_or("Unclosed KiCad variable")?;
            if name.contains([':', '{']) {
                return Err(format!("Unsupported reference {name}"));
            }
            if stack.iter().any(|k| k == name) {
                return Err(format!("Cyclic variable {name}"));
            }
            stack.push(name.into());
            let owner = c.owner.and_then(|id| self.owners.get(&id));
            if name == "LAYER" {
                append(out, &layer(p.face, true))?
            } else if matches!(name, "FOOTPRINT_NAME" | "FOOTPRINT_LIBRARY") && c.owner.is_some() {
                let source = owner
                    .and_then(|o| o.kicad_id.as_deref())
                    .ok_or_else(|| format!("Missing source identity for {name}"))?;
                let (library, item) = source.split_once(':').unwrap_or(("", source));
                append(
                    out,
                    if name == "FOOTPRINT_NAME" {
                        item
                    } else {
                        library
                    },
                )?
            } else if owner.is_some()
                && ["NET_NAME(", "SHORT_NET_NAME(", "NET_CLASS(", "PIN_NAME("]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            {
                return Err(format!("Unsupported footprint variable {name}"));
            } else if matches!(name, "REFERENCE" | "Reference")
                && let Some(reference) = owner
            {
                append(out, &reference.designator)?
            } else if let Some(v) = c
                .owner
                .and_then(|id| self.fields.get(&id))
                .and_then(|m| m.get(if name == "VALUE" { "Value" } else { name }))
            {
                self.expand(v, &v.text, stack, budget, out)?
            } else if owner.is_some() && matches!(name, "VALUE" | "Value") {
                return Err("Missing component Value".into());
            } else {
                let v = self
                    .params
                    .project
                    .get(name)
                    .or_else(|| self.params.board.get(name))
                    .ok_or_else(|| format!("Unknown variable {name}"))?;
                self.expand(p, v, stack, budget, out)?
            }
            stack.pop();
            rest = next;
        }
        append(out, rest)
    }
}
impl Pcb {
    pub fn refresh_captions(&mut self) {
        if !self.board.primitives.iter().any(|p| p.caption.is_some()) {
            return;
        }
        let ctx = Context::new(self);
        let results: Vec<_> = self
            .board
            .primitives
            .iter()
            .filter(|p| p.caption.is_some())
            .map(|p| ctx.resolve(p))
            .collect();
        for (c, result) in self
            .board
            .primitives
            .iter_mut()
            .filter_map(|p| p.caption.as_mut())
            .zip(results)
        {
            c.display = result
        }
    }
    pub fn valid_captions(&self) -> bool {
        if !self.board.parameters.valid() {
            return false;
        }
        if !self.board.primitives.iter().any(|p| p.caption.is_some()) {
            return true;
        }
        let ctx = Context::new(self);
        let mut fields = std::collections::HashSet::new();
        self.board.primitives.iter().all(|p| {
            p.caption.as_ref().is_none_or(|c| {
                p.face.signal_layer().is_none_or(|l| self.board.signal(l))
                    && c.owner.is_none_or(|id| ctx.owners.contains_key(&id))
                    && (c.field.is_empty()
                        || c.owner.is_some() && fields.insert((c.owner, &c.field)))
                    && c.display == ctx.resolve(p)
            })
        })
    }
}
