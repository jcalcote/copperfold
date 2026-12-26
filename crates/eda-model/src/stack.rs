//! Copper identities are independent of physical stack order. The two original
//! outside faces keep their file codes and bits. Inner slots start at one.
use crate::{Id, Layer, Microns, Pcb, pcb::Board};
use serde::{Deserialize, Serialize};
impl Layer {
    pub fn bit(self) -> u64 {
        match self {
            Self::TopCopper => 1,
            Self::BottomCopper => 2,
            Self::Inner(n @ 1..=62) => 1u64 << (n + 1),
            _ => 0,
        }
    }
    pub fn key(self) -> String {
        match self {
            Self::TopCopper => "top_copper".into(),
            Self::BottomCopper => "bottom_copper".into(),
            Self::Inner(n) => format!("inner_{n}"),
            Self::TopSilkscreen => "top_silkscreen".into(),
            Self::BottomSilkscreen => "bottom_silkscreen".into(),
            Self::Outline => "outline".into(),
        }
    }
    pub fn gerber(self) -> String {
        match self {
            Self::Inner(n) => format!("inner_{n}_copper"),
            _ => self.key(),
        }
    }
    pub fn from_plot(s: &str) -> Option<Self> {
        let l = match s {
            "top_copper" => Self::TopCopper,
            "bottom_copper" => Self::BottomCopper,
            _ => Self::Inner(
                s.strip_prefix("inner_")?
                    .strip_suffix("_copper")?
                    .parse()
                    .ok()?,
            ),
        };
        (l.bit() != 0 && l.gerber() == s).then_some(l)
    }
}
impl From<Layer> for String {
    fn from(l: Layer) -> Self {
        l.key()
    }
}
impl TryFrom<String> for Layer {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Ok(match s.as_str() {
            "top_copper" => Self::TopCopper,
            "bottom_copper" => Self::BottomCopper,
            "top_silkscreen" => Self::TopSilkscreen,
            "bottom_silkscreen" => Self::BottomSilkscreen,
            "outline" => Self::Outline,
            _ => Self::from_plot(&format!("{s}_copper"))
                .filter(|l| matches!(l, Layer::Inner(_)))
                .ok_or("Unknown layer")?,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViaType {
    pub end: Layer,
    #[serde(default)]
    pub micro: bool,
    #[serde(default)]
    pub lands_um: Vec<(Layer, u32)>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackLayer {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via_types: Vec<ViaType>,
    pub layer: Layer,
    pub name: String,
    pub copper_um: Microns,
    /// Dielectric below this foil. Zero only for the last row.
    pub dielectric_um: Microns,
    pub material: String,
    pub dk_milli: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Id>,
}
pub fn preset(count: u8) -> Vec<StackLayer> {
    if !(2..=64).contains(&count) {
        return vec![];
    }
    let gap = (1600u32.saturating_sub(count as u32 * 35)).max(50 * (count as u32 - 1));
    (0..count)
        .map(|i| {
            let (layer, name) = if i == 0 {
                (Layer::TopCopper, "Top Layer".into())
            } else if i == count - 1 {
                (Layer::BottomCopper, "Bottom Layer".into())
            } else {
                (Layer::Inner(i), format!("Mid-Layer {i}"))
            };
            let n = count as u32 - 1;
            StackLayer {
                via_types: vec![],
                layer,
                name,
                copper_um: Microns::whole(35),
                dielectric_um: Microns::whole(if i == count - 1 {
                    0
                } else {
                    gap / n + u32::from((i as u32) < gap % n)
                }),
                material: "FR-4".into(),
                dk_milli: 4200,
                plane: None,
            }
        })
        .collect()
}
/// Read-only import record. Layer names and order describe the original
/// document only, independent of subsequent layer or artwork edits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceProcess {
    pub stack: Vec<String>,
    pub board_mm: Option<String>,
    pub page_nm: [i64; 2],
    pub auxiliary_nm: Option<[i64; 2]>,
    pub grid_nm: Option<[i64; 2]>,
    pub plot: std::collections::BTreeMap<String, String>,
    pub setup: Vec<String>,
    pub review: Vec<String>,
}
impl SourceProcess {
    pub fn reference(&self, auxiliary: bool) -> Option<[i64; 2]> {
        let [x, y] = self.page_nm;
        if auxiliary {
            let [dx, dy] = self.auxiliary_nm?;
            Some([x.checked_add(dx)?, y.checked_sub(dy)?])
        } else {
            Some([x, y])
        }
    }
    pub fn summary(&self) -> Vec<String> {
        let mut rows = vec![format!(
            "Original board thickness {}",
            self.board_mm
                .as_ref()
                .map_or_else(|| "unspecified".into(), |t| format!("{t} mm"))
        )];
        rows.extend(self.stack.iter().cloned());
        rows.extend(self.setup.iter().cloned());
        for (name, value) in [("Grid", self.grid_nm), ("Drill/place", self.auxiliary_nm)] {
            rows.push(match value {
                Some([x, y]) => format!(
                    "{name} from page (Y down) · {}, {} mm",
                    x as f64 / 1e6,
                    y as f64 / 1e6
                ),
                None => format!("{name} · absent or invalid"),
            });
        }
        rows.extend(self.plot.iter().map(|(k, v)| format!("Plot · {k} = {v}")));
        rows.extend(self.review.iter().cloned());
        rows
    }
}
/// Physical labels are independent of electrical definitions and of explicit Z.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceProcess>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub finish: String,
    pub symmetry: bool,
    pub masks: [Mask; 2],
    pub foils: std::collections::BTreeMap<String, String>,
    pub implicit_gap: Option<String>,
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask {
    pub material: String,
    pub thickness_um: Option<Microns>,
}
impl StackDetails {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn mismatch(&self, rows: &[StackLayer]) -> Vec<String> {
        let mut pairs = vec![];
        if !rows.len().is_multiple_of(2) {
            return vec!["An even copper count is required".into()];
        }
        if self.masks[0] != self.masks[1] {
            pairs.push("Top / Bottom solder mask".into())
        }
        for i in 0..rows.len() / 2 {
            let j = rows.len() - 1 - i;
            let a = &rows[i];
            let b = &rows[j];
            if a.copper_um != b.copper_um
                || self.foils.get(&a.layer.key()) != self.foils.get(&b.layer.key())
            {
                pairs.push(format!("L{} / L{} copper", i + 1, j + 1))
            }
            let b = &rows[j - 1];
            if (a.dielectric_um, &a.material, a.dk_milli)
                != (b.dielectric_um, &b.material, b.dk_milli)
            {
                pairs.push(format!("Gap below L{} / L{}", i + 1, j))
            }
        }
        pairs
    }
}
impl Board {
    pub fn layers(&self) -> Vec<Layer> {
        if self.stack.is_empty() {
            vec![Layer::TopCopper, Layer::BottomCopper]
        } else {
            self.stack.iter().map(|r| r.layer).collect()
        }
    }
    pub fn stackup(&self) -> Vec<StackLayer> {
        if self.stack.is_empty() {
            let mut rows = preset(2);
            if let Some(name) = &self.stack_details.implicit_gap {
                rows[0].material = name.clone()
            }
            rows
        } else {
            self.stack.clone()
        }
    }
    pub fn mask(&self) -> u64 {
        self.stack.iter().fold(3, |m, r| m | r.layer.bit())
    }
    pub fn expand(&self, mask: u64) -> u64 {
        if mask == 3 { self.mask() } else { mask }
    }
    pub fn signal(&self, l: Layer) -> bool {
        l.bit() & self.mask() != 0 && !self.stack.iter().any(|r| r.layer == l && r.plane.is_some())
    }
    pub fn span(&self, a: Layer, b: Layer) -> Option<u64> {
        if a == b {
            return None;
        }
        let layers = self.layers();
        let (i, j) = (
            layers.iter().position(|l| *l == a)?,
            layers.iter().position(|l| *l == b)?,
        );
        let mask = layers[i.min(j)..=i.max(j)]
            .iter()
            .fold(0, |m, l| m | l.bit());
        Some(if mask & 3 == 3 { 3 } else { mask })
    }
    pub fn laser(&self, via: &crate::Via) -> bool {
        via.micro
            .unwrap_or_else(|| self.via_type(via.layer_mask).is_some_and(|ty| ty.micro))
    }
    pub fn via_type(&self, mask: u64) -> Option<&ViaType> {
        self.stack.iter().find_map(|r| {
            r.via_types
                .iter()
                .find(|v| self.span(r.layer, v.end) == Some(mask))
        })
    }
    pub fn transition(&self, a: Layer, b: Layer) -> u64 {
        let required = a.bit() | b.bit();
        self.stack
            .iter()
            .flat_map(|row| {
                row.via_types
                    .iter()
                    .filter_map(move |ty| self.span(row.layer, ty.end))
            })
            .filter(|m| *m != 3 && *m & required == required)
            .min_by_key(|m| m.count_ones())
            .unwrap_or(3)
    }

    pub fn terminals(&self, mask: u64) -> Option<[Layer; 2]> {
        let mut layers = self.layers().into_iter().filter(|l| l.bit() & mask != 0);
        Some([layers.next()?, layers.next_back()?])
    }

    pub fn via_name(&self, mask: u64) -> String {
        let Some([a, b]) = self.terminals(mask) else {
            return "Missing span".into();
        };
        let layers = self.layers();
        let number = |l| layers.iter().position(|x| *x == l).unwrap() + 1;
        let kind = if self.via_type(mask).is_some_and(|v| v.micro) {
            "Micro"
        } else if mask == 3 {
            "Through"
        } else if mask & 3 == 0 {
            "Buried"
        } else {
            "Blind"
        };
        format!(
            "{kind} {}:{} · {} to {}",
            number(a),
            number(b),
            self.title(a),
            self.title(b)
        )
    }

    pub fn retains_drill(&self, old: &Self, via: &crate::Via) -> bool {
        let mask = via.layer_mask;
        let Some([a, b]) = old.terminals(mask) else {
            return false;
        };
        if self.terminals(mask) != Some([a, b])
            || self.span(a, b) != Some(mask)
            || old.laser(via) != self.laser(via)
            || (self.laser(via) && self.expand(mask).count_ones() != 2)
        {
            return false;
        }
        // A through barrel grows with the stack. Only compare lands on retained foils.
        let before = old.via_type(mask);
        let after = self.via_type(mask);
        if before.is_some_and(|ty| ty.lands_um.iter().any(|(l, _)| self.mask() & l.bit() == 0)) {
            return false;
        }
        if mask != 3 && before.is_some() && after.is_none() {
            return false;
        }
        self.layers()
            .into_iter()
            .filter(|l| l.bit() & old.expand(mask) != 0)
            .all(|l| {
                before.map_or(via.diameter, |t| t.diameter(l, via.diameter))
                    == after.map_or(via.diameter, |t| t.diameter(l, via.diameter))
            })
    }
    pub fn title(&self, l: Layer) -> String {
        self.stack
            .iter()
            .find(|r| r.layer == l)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| match l {
                Layer::TopCopper => "Top Layer".into(),
                Layer::BottomCopper => "Bottom Layer".into(),
                _ => l.key(),
            })
    }
}
impl Pcb {
    pub fn valid_stack(&self) -> bool {
        let b = &self.board;
        let s = &b.stack;
        let d = &b.stack_details;
        if !b.land_policies.is_empty() {
            let mut seen = 0;
            for (id, span, pad) in self
                .vias
                .iter()
                .map(|v| (v.id, b.expand(v.layer_mask), false))
                .chain(self.pads.iter().map(|p| (p.id, b.mask(), true)))
                .chain(
                    b.primitives
                        .iter()
                        .filter(|p| p.kind == crate::primitive::Kind::Via)
                        .map(|p| (p.id, b.expand(p.via_mask(b)), false)),
                )
            {
                if let Some(policy) = b.land_policies.get(&id) {
                    if (policy.source_zones.unwrap_or(0) | policy.repoured) & !span != 0
                        || pad && policy.mode == crate::pcb::LandMode::EndsOnly
                    {
                        return false;
                    }
                    seen += 1;
                }
            }
            if seen != b.land_policies.len() {
                return false;
            }
        }
        let valid = |x: &str| !x.trim().is_empty() && !x.contains(['\n', '\r']);
        if d.finish.chars().any(char::is_control)
            || d.implicit_gap
                .as_ref()
                .is_some_and(|x| !s.is_empty() || !valid(x))
            || d.masks.iter().any(|m| {
                (!m.material.is_empty() && !valid(&m.material))
                    || m.thickness_um.is_some_and(|v| v > Microns::MAX)
            })
            || d.foils
                .iter()
                .any(|(k, x)| !valid(x) || !b.layers().iter().any(|l| l.key() == *k))
            || d.symmetry && !d.mismatch(&b.stackup()).is_empty()
        {
            return false;
        }
        if !s.is_empty() {
            if !(2..=64).contains(&s.len())
                || s.len() != b.copper_layers as usize
                || s[0].layer != Layer::TopCopper
                || s.last().unwrap().layer != Layer::BottomCopper
            {
                return false;
            }
            let mut seen = 0;
            let mut names = std::collections::HashSet::new();
            let mut thickness = 0u64;
            let mut spans = std::collections::HashSet::new();
            for (i, r) in s.iter().enumerate() {
                for v in &r.via_types {
                    let Some(span) = b.span(r.layer, v.end) else {
                        return false;
                    };
                    if !spans.insert(span)
                        || !s[i + 1..].iter().any(|q| q.layer == v.end)
                        || v.micro && b.expand(span).count_ones() != 2
                    {
                        return false;
                    }
                    let mut used = 0;
                    for &(l, d) in &v.lands_um {
                        if used & l.bit() != 0
                            || b.expand(span) & l.bit() == 0
                            || !(1..=50000).contains(&d)
                        {
                            return false;
                        }
                        used |= l.bit();
                    }
                }
                let bit = r.layer.bit();
                if bit == 0
                    || seen & bit != 0
                    || r.name.trim().is_empty()
                    || !names.insert(r.name.trim().to_lowercase())
                    || r.name.contains(['\n', '\r'])
                    || r.material.trim().is_empty()
                    || r.material.contains(['\n', '\r'])
                    || r.copper_um.nm() == 0
                    || (r.dielectric_um.nm() == 0) != (bit == 2)
                    || !(1000..=100000).contains(&r.dk_milli)
                    || r.plane
                        .is_some_and(|n| bit < 4 || !self.nets.iter().any(|net| net.id == n))
                {
                    return false;
                }
                seen |= bit;
                thickness += r.copper_um.nm() + r.dielectric_um.nm();
            }
            if !(10_000..=50_000_000).contains(&thickness) {
                return false;
            }
        } else if b.copper_layers != 2 {
            return false;
        }
        let mask = b.mask();
        self.tracks.iter().all(|t| b.signal(t.layer))
            && b.pours.polygons.iter().all(|p| p.bit() & mask != 0)
            && b.fixed_copper.iter().all(|f| b.signal(f.layer))
            && b.primitives.iter().all(|o| {
                (o.kind != crate::primitive::Kind::Via
                    || (o.via_protection.is_none() && !o.via_micro && o.span.is_none())
                    || {
                        let span = o.via_mask(b);
                        span != 0
                            && (span == 3 || b.via_type(span).is_some())
                            && (!o.via_micro
                                || (o.via_protection.is_some() && b.expand(span).count_ones() == 2))
                            && b.via_type(span).is_none_or(|ty| ty.lands_um.is_empty())
                    })
                    && o.layers() & !mask == 0
                    && o.lands_um.iter().all(|(l, _)| l.bit() & mask != 0)
                    && match o.face {
                        crate::primitive::Face::Inner(n) => {
                            let l = Layer::Inner(n);
                            l.bit() & mask != 0
                                && (o.keepout()
                                    || ((o.stroke()
                                        || o.copper_text()
                                        || o.mark.is_some()
                                        || o.kind == crate::primitive::Kind::Pad)
                                        && b.signal(l)))
                        }
                        _ => true,
                    }
            })
            && self.vias.iter().all(|v| {
                (!b.laser(v) || (!b.stack.is_empty() && b.expand(v.layer_mask).count_ones() == 2))
                    && b.via_type(v.layer_mask)
                        .is_none_or(|ty| ty.lands_um.iter().all(|(_, d)| native_um(*d) > v.drill))
                    && (v.layer_mask == 3 || {
                        let layers = b.layers();
                        let mut span = layers
                            .iter()
                            .copied()
                            .filter(|l| l.bit() & v.layer_mask != 0);
                        span.next()
                            .zip(span.next_back())
                            .and_then(|(a, c)| b.span(a, c))
                            == Some(v.layer_mask)
                    })
            })
    }
}

pub fn native_um(d: u32) -> i64 {
    (f64::from(d) / 0.00254).round() as i64
}
/// Approximate uniform transmission line with a continuous reference plane.
pub fn estimate(er: f64, h: f64, w: f64, t: f64, strip: bool) -> Option<(f64, f64)> {
    if [er, h, w, t].iter().any(|&x| !x.is_finite() || x <= 0.) || er < 1. {
        return None;
    }
    let (z, eff) = if strip {
        (
            60. / er.sqrt() * (1.9 * (2. * h + t) / (0.8 * w + t)).ln(),
            er,
        )
    } else {
        (
            87. / (er + 1.41).sqrt() * (5.98 * h / (0.8 * w + t)).ln(),
            0.475 * er + 0.67,
        )
    };
    (z.is_finite() && z > 0. && eff.is_finite()).then_some((z, eff.sqrt() / 0.299792458))
}
impl ViaType {
    pub fn diameter(&self, layer: Layer, base: i64) -> i64 {
        self.lands_um
            .iter()
            .find(|(l, _)| *l == layer)
            .map_or(base, |(_, d)| native_um(*d))
    }
}
