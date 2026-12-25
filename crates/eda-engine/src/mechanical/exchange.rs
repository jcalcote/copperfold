//! STEP AP214 assembly. Share each imported product across occurrences.
use super::*;
use std::fmt::Write;
pub const STEP_LIMITS: &str =
    "Polygonal drills · no blind bores, arbitrary milled cutouts or display layers";

/// Stage next to the destination. Never truncate an existing file or leave
/// a short write at the requested export path.
pub fn save_new(path: &Path, data: &str) -> Result<()> {
    use std::io::Write;
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().context("Choose a STEP filename")?)?;
    file.write_all(data.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)
        .with_context(|| format!("Cannot save {} · choose a new file", path.display()))?;
    Ok(())
}
const OUTPUT_LIMIT: usize = 256 * 1024 * 1024;
type Product = (usize, usize);
struct Writer {
    text: String,
    n: usize,
}
fn label(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || " _-.".contains(*c))
        .collect()
}
fn diff(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn cross([a, b, c]: V, [x, y, z]: V) -> V {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

// STEP points use ten fractional digits in mm. Reject collapsed facets
// both before normalizing directions and at the actual written precision.
pub(super) fn usable([a, b, c]: Tri) -> bool {
    let u = diff(b, a);
    let v = diff(c, a);
    let n = cross(u, v);
    let area = n.iter().map(|x| x * x).sum::<f64>();
    if !area.is_finite() || area == 0. {
        return false;
    }
    // Each component of a rounded edge differs by at most one decimal
    // unit plus floating-point error. For well separated points the two
    // products in a determinant cannot cancel even at this error bound.
    let peak = |[x, y, z]: V| x.abs().max(y.abs()).max(z.abs());
    let edge = peak(u).max(peak(v));
    let error = 1e-10 + 4. * f64::EPSILON * edge;
    if peak(n) > 8. * error * (edge + error) {
        return true;
    }
    // Near the boundary compare the actual decimal products exactly.
    let mut q = [[0i128; 3]; 3];
    for (row, point) in q.iter_mut().zip([a, b, c]) {
        for (out, x) in row.iter_mut().zip(point) {
            let Ok(k) = format!("{x:.10}").replace('.', "").parse::<i128>() else {
                return false;
            };
            *out = k;
        }
    }
    let [o, p, r] = q;
    let Some(u) = decimal_edge(p, o) else {
        return false;
    };
    let Some(v) = decimal_edge(r, o) else {
        return false;
    };
    (0..3).any(|i| {
        let j = (i + 1) % 3;
        matches!((u[i].checked_mul(v[j]), u[j].checked_mul(v[i])), (Some(x),Some(y)) if x!=y)
    })
}
fn decimal_edge([x, y, z]: [i128; 3], [a, b, c]: [i128; 3]) -> Option<[i128; 3]> {
    Some([x.checked_sub(a)?, y.checked_sub(b)?, z.checked_sub(c)?])
}

impl Writer {
    fn add(&mut self, s: &str) -> usize {
        self.n += 1;
        if self.text.len() <= OUTPUT_LIMIT {
            writeln!(self.text, "#{} = {s};", self.n).unwrap();
        }
        self.n
    }
    fn xyz(&mut self, kind: &str, [x, y, z]: V) -> usize {
        self.add(&format!("{kind}('',({x:.10},{y:.10},{z:.10}))"))
    }
    fn axis(&mut self, origin: V, x: V, z: V) -> usize {
        let o = self.xyz("CARTESIAN_POINT", origin);
        let a = self.xyz("DIRECTION", z);
        let b = self.xyz("DIRECTION", x);
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{a},#{b})"))
    }
    fn product(&mut self, name: &str, items: &[usize]) -> Product {
        let name = label(name);
        let product = self.add(&format!("PRODUCT('{name}','{name}','',(#2))"));
        let form = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let def = self.add(&format!("PRODUCT_DEFINITION('design','',#{form},#3)"));
        let shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
        let kind = if items.is_empty() {
            ""
        } else {
            "ADVANCED_BREP_"
        };
        let mut refs = String::from("#12");
        for id in items {
            write!(refs, ",#{id}").unwrap()
        }
        let rep = self.add(&format!("{kind}SHAPE_REPRESENTATION('',({refs}),#8)"));
        self.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
        (def, rep)
    }
    fn place(&mut self, (parent, pr): Product, (child, cr): Product, name: &str, axis: usize) {
        let name = label(name);
        let use_id = self.add(&format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{name}','{name}','',#{parent},#{child},'{name}')"
        ));
        let shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{use_id})"));
        let transform = self.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#12,#{axis})"));
        let rel=self.add(&format!("(REPRESENTATION_RELATIONSHIP('','',#{cr},#{pr}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{transform}) SHAPE_REPRESENTATION_RELATIONSHIP())"));
        self.add(&format!(
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rel},#{shape})"
        ));
    }
    fn facets(&mut self, loops: &[Vec<Vec<V>>]) -> usize {
        let mut vertices = HashMap::new();
        let mut edges = HashMap::new();
        let mut faces = Vec::new();
        let norm = |v: V| v.iter().map(|a| a * a).sum::<f64>().sqrt();
        let unit = |v: V| v.map(|x| x / norm(v));
        for face in loops {
            let ring = &face[0];
            let x = unit(diff(ring[1], ring[0]));
            let normal = unit(ring.iter().zip(ring.iter().cycle().skip(1)).fold(
                [0.; 3],
                |sum, (a, b)| {
                    let v = cross(diff(*a, ring[0]), diff(*b, ring[0]));
                    std::array::from_fn(|i| sum[i] + v[i])
                },
            ));
            let axis = self.axis(ring[0], x, normal);
            let plane = self.add(&format!("PLANE('',#{axis})"));
            let mut bounds = Vec::new();
            for (idx, r) in face.iter().enumerate() {
                let mut oriented = Vec::new();
                for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                    let [(pa, va), (_, vb)] = [*a, *b].map(|v| {
                        *vertices
                            .entry(v.map(|x| if x == 0. { 0 } else { x.to_bits() }))
                            .or_insert_with(|| {
                                let p = self.xyz("CARTESIAN_POINT", v);
                                (p, self.add(&format!("VERTEX_POINT('',#{p})")))
                            })
                    });
                    let (e, forward) = if let Some(e) = edges.get(&(vb, va)) {
                        (*e, "F")
                    } else {
                        let d = diff(*b, *a);
                        let dir = self.xyz("DIRECTION", unit(d));
                        let vector = self.add(&format!("VECTOR('',#{dir},1.)"));
                        let line = self.add(&format!("LINE('',#{pa},#{vector})"));
                        let edge = self.add(&format!("EDGE_CURVE('',#{va},#{vb},#{line},.T.)"));
                        edges.insert((va, vb), edge);
                        (edge, "T")
                    };
                    oriented.push(format!(
                        "#{}",
                        self.add(&format!("ORIENTED_EDGE('',*,*,#{e},.{forward}.)"))
                    ))
                }
                let wire = self.add(&format!("EDGE_LOOP('',({}))", oriented.join(",")));
                let kind = if idx == 0 {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                };
                bounds.push(format!("#{}", self.add(&format!("{kind}('',#{wire},.T.)"))))
            }
            faces.push(format!(
                "#{}",
                self.add(&format!(
                    "ADVANCED_FACE('',({}),#{plane},.T.)",
                    bounds.join(",")
                ))
            ));
        }
        let shell = self.add(&format!("CLOSED_SHELL('',({}))", faces.join(",\n")));
        self.add(&format!("MANIFOLD_SOLID_BREP('',#{shell})"))
    }
    // Copy a single product's exact B-rep. Renumber entity tokens only outside literals.
    fn embed(&mut self, source: &str) -> Option<Product> {
        let (_, rest) = source.split_once("\nDATA;")?;
        let (data, _) = rest.rsplit_once("ENDSEC;")?;
        let mut result = String::new();
        let mut quoted = false;
        let mut remap = HashMap::new();
        let mut chars = data.chars().peekable();
        let mut record = String::new();
        let mut ids = Vec::new();
        let mut refs = None;
        let mut links = HashMap::new();
        while let Some(c) = chars.next() {
            if c == '\'' {
                quoted = !quoted
            }
            if !quoted && c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                while let Some(d) = chars.next() {
                    if d == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        break;
                    }
                }
                continue;
            }
            if !quoted && c == '#' {
                let mut s = String::new();
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    s.push(chars.next()?)
                }
                let next = self.n + 1 + remap.len();
                let id = *remap.entry(s.parse::<usize>().ok()?).or_insert(next);
                ids.push(id);
                write!(result, "#{id}").ok()?;
                continue;
            }
            result.push(c);
            if !quoted && !c.is_whitespace() {
                record.push(c)
            }
            if c == ';' && !quoted {
                if record.starts_with("=SHAPE_DEFINITION_REPRESENTATION(") {
                    if refs.is_some() {
                        return None;
                    }
                    refs = Some((*ids.get(1)?, *ids.get(2)?))
                }
                if record.starts_with("=PRODUCT_DEFINITION_SHAPE(") {
                    links.insert(*ids.first()?, *ids.get(1)?);
                }
                if !record.starts_with('=') {
                    return None;
                }
                record.clear();
                ids.clear();
            }
        }
        if quoted || !record.is_empty() {
            return None;
        }
        let (shape, rep) = refs?;
        let def = *links.get(&shape)?;
        if self.text.len() <= OUTPUT_LIMIT {
            self.text.push_str(&result);
        }
        self.text.push('\n');
        self.n += remap.len();
        Some((def, rep))
    }
}
impl Writer {
    fn header(file: &str) -> Self {
        let mut w = Writer {
            n: 0,
            text: format!(
                "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Copperfold PCB'),'2;1');
FILE_NAME('{file}','',('Copperfold'),('Copperfold'),'Copperfold','Copperfold','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
"
            ),
        };
        for item in [
            "APPLICATION_CONTEXT('automotive design')",
            "PRODUCT_CONTEXT('',#1,'mechanical')",
            "PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design')",
            "(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))",
            "(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))",
            "(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())",
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#4,'distance_accuracy_value','')",
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#7)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#4,#5,#6)) REPRESENTATION_CONTEXT('','3D'))",
        ] {
            w.add(item);
        }
        w
    }
    fn triangles(&mut self, faces: &[Tri]) -> Result<usize> {
        ensure!(
            !faces.is_empty() && faces.iter().copied().all(usable),
            "Invalid or degenerate STEP facet"
        );
        Ok(self.facets(&faces.iter().map(|t| vec![t.to_vec()]).collect::<Vec<_>>()))
    }
}

/// Single local product. No board rotation, placement or alignment is baked in.
impl Model {
    pub fn package_step(&self, name: &str) -> Result<String> {
        ensure!(!self.solids.is_empty(), "No solids to export");
        let mut w = Writer::header("package.step");
        w.axis([0.; 3], [1., 0., 0.], [0., 0., 1.]);
        let items = self
            .solids
            .iter()
            .map(|s| w.triangles(s))
            .collect::<Result<Vec<_>>>()?;
        w.product(name, &items);
        w.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        ensure!(
            w.text.len() <= 16 * 1024 * 1024,
            "Generated package exceeds STEP import limit"
        );
        Ok(w.text)
    }
}
impl Scene {
    /// Returns STEP data and names of mesh approximations. Unmodelled parts are in report().
    pub fn step(&self, s: &ProjectState) -> Result<(String, Vec<String>)> {
        let mut w = Writer::header("board.step");
        let identity = w.axis([0.; 3], [1., 0., 0.], [0., 0., 1.]);
        let root = w.product(&s.manifest.name, &[]);
        let mut cache = HashMap::new();
        let mut approx = Vec::new();
        for area in &self.contours {
            let top: Vec<Vec<V>> = area
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|[x, y]| [x * length(1), y * length(1), 0.])
                        .collect()
                })
                .collect();
            let bottom = |[x, y, _]: V| [x, y, -self.rules[0]];
            let mut faces = vec![
                top.clone(),
                top.iter()
                    .map(|r| r.iter().rev().copied().map(bottom).collect())
                    .collect(),
            ];
            for r in &top {
                for (&a, &b) in r.iter().zip(r.iter().cycle().skip(1)) {
                    faces.push(vec![vec![a, bottom(a), bottom(b), b]])
                }
            }
            let solid = w.facets(&faces);
            let board = w.product("PCB", &[solid]);
            w.place(root, board, "PCB", identity)
        }
        for part in self.parts.iter().filter(|p| p.solids() > 0) {
            let c = s
                .pcb
                .components
                .iter()
                .find(|c| c.id == part.id)
                .context("Refresh 3D view before export")?;
            let mut faceted = false;
            for body in part.bodies.iter().filter(|b| b.solid()) {
                let p = body.placement;
                let label = if part.bodies.len() > 1 {
                    format!("{} body {}", part.name, body.number)
                } else {
                    part.name.clone()
                };
                if let Some(m) = linked(s, c.footprint_id) {
                    let data = m
                        .asset(body.asset)
                        .and_then(|(_, data)| data)
                        .context("Refresh 3D view before export")?;
                    ensure!(
                        body.model.as_ref().is_some_and(|m| !m.preview_only()),
                        "Refresh 3D view before export"
                    );
                    use sha2::{Digest, Sha256};
                    let digest = format!("{:x}", Sha256::digest(step_bytes(data)?));
                    ensure!(
                        body.sha256.as_ref() == Some(&digest),
                        "Refresh 3D view before export"
                    );
                    if p.scale == [1.; 3]
                        && let Some(child) = *cache
                            .entry((c.footprint_id, body.asset))
                            .or_insert_with(|| w.embed(data))
                    {
                        let at = |v| p.mounted(c, self.rules[0], v);
                        let o = at([0.; 3]);
                        let dir = |v| {
                            let a = at(v);
                            std::array::from_fn(|i| a[i] - o[i])
                        };
                        let axis = w.axis(o, dir([1., 0., 0.]), dir([0., 0., 1.]));
                        w.place(root, child, &label, axis);
                        continue;
                    }
                }
                faceted = true;
                let solids = self
                    .surfaces
                    .iter()
                    .filter(|s| s.owner == Some(part.id) && s.occurrence + 1 == body.number)
                    .map(|a| w.triangles(&a.triangles))
                    .collect::<Result<Vec<_>>>()?;
                let child = w.product(&label, &solids);
                w.place(root, child, &label, identity)
            }
            if faceted {
                approx.push(part.name.clone())
            }
        }
        w.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        ensure!(
            w.text.len() <= OUTPUT_LIMIT,
            "STEP assembly exceeds 256 MiB output limit"
        );
        Ok((w.text, approx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_products_rebase_ids_without_rewriting_quoted_names() {
        let mut w = Writer {
            text: String::new(),
            n: 40,
        };
        let data = "HEADER;\nDATA;\n#12=SHAPE_DEFINITION_REPRESENTATION(#7,#9);/* #55 */#7=PRODUCT_DEFINITION_SHAPE('A''s #2;','',#1);#1=PRODUCT_DEFINITION('','','','');#9=SHAPE_REPRESENTATION('',(),$);ENDSEC;";
        assert_eq!(w.embed(data), Some((44, 43)));
        assert!(w.text.contains("'A''s #2;'"));
        assert_eq!(w.embed(data), Some((48, 47)));
        let len = w.text.len();
        assert_eq!(
            w.embed(&data.replace(
                "ENDSEC;",
                "#40=SHAPE_DEFINITION_REPRESENTATION(#7,#9);ENDSEC;"
            )),
            None
        );
        assert_eq!(w.text.len(), len);
    }
}
