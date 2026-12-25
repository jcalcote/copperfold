//! A closed grammar. References point into a flat arena of completed nodes.
//! No field is evaluated and no external resource is loaded.
use super::*;
use std::collections::{BTreeSet, HashSet};

pub(super) struct Scene<'a> {
    pub nodes: Vec<Node<'a>>,
    pub roots: Vec<usize>,
    pub notes: BTreeSet<&'static str>,
}
#[derive(Default)]
pub(super) struct Node<'a> {
    pub kind: &'a str,
    pub children: Vec<usize>,
    pub refs: HashMap<&'a str, usize>,
    pub nums: HashMap<&'a str, Vec<f64>>,
}
impl Node<'_> {
    pub fn values(&self, k: &str) -> &[f64] {
        self.nums.get(k).map_or(&[], Vec::as_slice)
    }
    pub fn num(&self, k: &str, d: f64) -> f64 {
        self.values(k).first().copied().unwrap_or(d)
    }
    pub fn xyz(&self, k: &str, d: V) -> V {
        self.values(k).try_into().unwrap_or(d)
    }
}
struct Parser<'a> {
    tokens: std::vec::IntoIter<&'a str>,
    names: HashMap<&'a str, usize>,
    scene: Scene<'a>,
}
pub(super) fn parse(bytes: &[u8]) -> Result<Scene<'_>> {
    let text = std::str::from_utf8(bytes).context("Corrupt VRML UTF-8")?;
    let (header, mut rest) = text.split_once('\n').context("Incomplete VRML file")?;
    ensure!(
        header.trim_end() == "#VRML V2.0 utf8" || header.starts_with("#VRML V2.0 utf8 "),
        "Invalid VRML97 header"
    );
    let mut tokens = Vec::new();
    while !rest.is_empty() {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if rest.is_empty() {
            break;
        }
        if rest.starts_with('#') {
            rest = rest.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        let len = if rest.starts_with('"') {
            let mut escaped = false;
            rest.char_indices()
                .skip(1)
                .find_map(|(i, c)| {
                    if !escaped && c == '"' {
                        return Some(i + 1);
                    }
                    escaped = !escaped && c == '\\';
                    None
                })
                .context("Incomplete VRML string")?
        } else if rest.starts_with(['{', '}', '[', ']']) {
            1
        } else {
            rest.find(|c: char| c.is_ascii_whitespace() || "{}[],#\"".contains(c))
                .unwrap_or(rest.len())
        };
        limit(
            tokens.len() < 2_000_000 && len <= 4096,
            "token count or length",
        )?;
        tokens.push(&rest[..len]);
        rest = &rest[len..];
    }
    let mut parser = Parser {
        tokens: tokens.into_iter(),
        names: HashMap::new(),
        scene: Scene {
            nodes: vec![],
            roots: vec![],
            notes: BTreeSet::new(),
        },
    };
    while !parser.tokens.as_slice().is_empty() {
        let root = parser.node(1)?;
        parser.scene.roots.push(root);
    }
    Ok(parser.scene)
}
impl<'a> Parser<'a> {
    fn next(&mut self) -> Result<&'a str> {
        self.tokens.next().context("Incomplete VRML node")
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.tokens.as_slice().first() == Some(&s) {
            self.tokens.next();
            true
        } else {
            false
        }
    }
    fn number(&mut self) -> Result<f64> {
        let x = self.next()?.parse::<f64>().context("Invalid VRML number")?;
        ensure!(x.is_finite(), "Nonfinite VRML number");
        Ok(x)
    }
    fn node(&mut self, depth: usize) -> Result<usize> {
        limit(depth <= 48, "depth")?;
        if self.eat("USE") {
            let key = self.next()?;
            return self
                .names
                .get(key)
                .copied()
                .context("Unknown or cyclic VRML USE");
        }
        let name = if self.eat("DEF") {
            Some(self.next()?)
        } else {
            None
        };
        let kind = self.next()?;
        ensure!(
            matches!(
                kind,
                "Transform"
                    | "Group"
                    | "Shape"
                    | "Appearance"
                    | "Material"
                    | "Box"
                    | "Cylinder"
                    | "Cone"
                    | "Sphere"
                    | "IndexedFaceSet"
                    | "Coordinate"
                    | "Color"
                    | "Normal"
                    | "TextureCoordinate"
                    | "ImageTexture"
                    | "TextureTransform"
                    | "WorldInfo"
            ),
            "Unsupported VRML construct {kind}"
        );
        ensure!(self.eat("{"), "Missing VRML node body");
        let mut node = Node {
            kind,
            ..Default::default()
        };
        let mut seen = HashSet::new();
        while !self.eat("}") {
            let k = self.next()?;
            ensure!(seen.insert(k), "Duplicate VRML field {k}");
            let mut values = Vec::new();
            let n = match (kind, k) {
                ("Group" | "Transform", "children") => {
                    let list = self.eat("[");
                    while !list || !self.eat("]") {
                        node.children.push(self.node(depth + 1)?);
                        if !list {
                            break;
                        }
                    }
                    continue;
                }
                ("Shape", "appearance" | "geometry")
                | ("Appearance", "material" | "texture" | "textureTransform")
                | ("IndexedFaceSet", "coord" | "color" | "normal" | "texCoord") => {
                    if self.eat("NULL") {
                        continue;
                    }
                    let id = self.node(depth + 1)?;
                    let ty = self.scene.nodes[id].kind;
                    let valid = match k {
                        "appearance" => ty == "Appearance",
                        "geometry" => matches!(
                            ty,
                            "IndexedFaceSet" | "Box" | "Sphere" | "Cylinder" | "Cone"
                        ),
                        "material" => ty == "Material",
                        "coord" => ty == "Coordinate",
                        "color" => ty == "Color",
                        "normal" => ty == "Normal",
                        "texCoord" => ty == "TextureCoordinate",
                        "texture" => ty == "ImageTexture",
                        _ => ty == "TextureTransform",
                    };
                    ensure!(valid, "Invalid VRML {k} type {ty}");
                    match k {
                        "normal" => {
                            self.scene.notes.insert("custom normals ignored");
                        }
                        "texture" | "textureTransform" | "texCoord" => {
                            self.scene.notes.insert("textures ignored");
                        }
                        _ => {}
                    }
                    node.refs.insert(k, id);
                    continue;
                }
                ("ImageTexture", "url") | ("WorldInfo", "title" | "info") => {
                    let list = self.eat("[");
                    while !list || !self.eat("]") {
                        ensure!(self.next()?.starts_with('"'), "Invalid VRML string");
                        if !list {
                            break;
                        }
                    }
                    continue;
                }
                ("Transform", "rotation" | "scaleOrientation") => 4,
                ("Transform", "scale" | "translation" | "center")
                | ("Group" | "Transform", "bboxCenter" | "bboxSize")
                | ("Box", "size")
                | ("Material", "diffuseColor") => 3,
                (
                    "Material",
                    "emissiveColor" | "specularColor" | "ambientIntensity" | "shininess",
                ) => {
                    self.scene.notes.insert("custom shading ignored");
                    if k.ends_with("Color") { 3 } else { 1 }
                }
                ("TextureTransform", "center" | "scale" | "translation") => 2,
                ("TextureTransform", "rotation")
                | ("Material", "transparency")
                | ("Cylinder" | "Sphere", "radius")
                | ("Cylinder" | "Cone", "height")
                | ("Cone", "bottomRadius") => 1,
                ("IndexedFaceSet", "creaseAngle") => {
                    self.scene.notes.insert("custom shading ignored");
                    1
                }
                (
                    "IndexedFaceSet",
                    "ccw" | "colorPerVertex" | "normalPerVertex" | "convex" | "solid",
                )
                | ("Cylinder", "top")
                | ("Cylinder" | "Cone", "bottom" | "side")
                | ("ImageTexture", "repeatS" | "repeatT") => {
                    values.push(match self.next()? {
                        "TRUE" => 1.,
                        "FALSE" => 0.,
                        _ => anyhow::bail!("Invalid VRML Boolean"),
                    });
                    0
                }
                ("Coordinate" | "TextureCoordinate", "point")
                | ("Normal", "vector")
                | ("Color", "color")
                | (
                    "IndexedFaceSet",
                    "coordIndex" | "normalIndex" | "colorIndex" | "texCoordIndex",
                ) => {
                    if self.eat("[") {
                        while !self.eat("]") {
                            values.push(self.number()?);
                        }
                        0
                    } else if k.ends_with("Index") {
                        1
                    } else if kind == "TextureCoordinate" {
                        2
                    } else {
                        3
                    }
                }
                _ => anyhow::bail!("Unsupported VRML field {kind}.{k}"),
            };
            for _ in 0..n {
                values.push(self.number()?);
            }
            if matches!(kind, "Material" | "Color") {
                ensure!(
                    values.iter().all(|x| (0.0..=1.0).contains(x)),
                    "Invalid VRML color or material"
                );
            }
            if k.ends_with("Index") {
                ensure!(
                    values
                        .iter()
                        .all(|v| v.fract() == 0. && (-1.0..=2_000_000.0).contains(v)),
                    "Invalid VRML index"
                );
            }
            node.nums.insert(k, values);
        }
        let id = self.scene.nodes.len();
        // Children finish before their parent. Charge each definition here,
        // after recursion, without counting USE references as new nodes.
        limit(id < 32_768, "node count")?;
        self.scene.nodes.push(node);
        if let Some(name) = name {
            self.names.insert(name, id);
        }
        Ok(id)
    }
}
