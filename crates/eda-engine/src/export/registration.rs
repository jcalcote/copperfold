//! All encoded points and tool widths pass through the same integer grid.
use super::*;
use eda_model::{
    Point,
    outputs::{Registration, Zeroes},
};

#[derive(Clone, Copy, Default)]
pub(crate) struct Cam(pub Option<Registration>);
impl Cam {
    pub fn settings(self) -> Registration {
        self.0.unwrap_or_default()
    }
    pub fn nm(self) -> i64 {
        self.settings().format.nm()
    }
    fn ticks(self, x: f64, offset: i64) -> Result<i64, ExportError> {
        let (a, b) = self.settings().format.digits();
        // 1 native unit is exactly 127/50 nm. Subtract before rounding.
        let n = ((x * 127. - offset as f64 * 50.) / (50 * self.nm()) as f64).round();
        if !n.is_finite() || n.abs() >= 10_f64.powi((a + b) as i32) {
            return Err(ExportError::CoordinateRange);
        }
        Ok(n as i64)
    }
    pub fn size(self, x: f64) -> Result<i64, ExportError> {
        let n = self.ticks(x, 0)?;
        if n <= 0 {
            return Err(ExportError::Layout(
                "Dimension vanished. Choose a finer output grid or repair the feature",
            ));
        }
        Ok(n)
    }
    /// Reconstruct flashes and draws in file ticks. Gerber rounds the
    /// center and full dimensions independently, never the two corners.
    pub(crate) fn paste_shape(self, shape: Shape) -> Result<Shape, ExportError> {
        let diameter = |r| self.size(2. * r).map(|n| n as f64 / 2.);
        Ok(match shape {
            Shape::Circle(p, r) => Shape::Circle(self.point(p)?.into(), diameter(r)?),
            Shape::Capsule(a, b, r) => {
                Shape::Capsule(self.point(a)?.into(), self.point(b)?.into(), diameter(r)?)
            }
            Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
                let center = self.point(P {
                    x: (a.x + b.x) / 2.,
                    y: (a.y + b.y) / 2.,
                })?;
                let (w, h) = (b.x - a.x, b.y - a.y);
                let (x, y) = (self.size(w)? as f64 / 2., self.size(h)? as f64 / 2.);
                let lo = P {
                    x: center.x as f64 - x,
                    y: center.y as f64 - y,
                };
                let hi = P {
                    x: center.x as f64 + x,
                    y: center.y as f64 + y,
                };
                if let Shape::RoundedRect(_, _, r) = shape {
                    // Standard obround apertures derive their radius from the smaller diameter.
                    let radius = if (2. * r - w.min(h)).abs() < 0.01 {
                        x.min(y)
                    } else {
                        self.size(r)? as f64
                    };
                    if radius > x.min(y) {
                        return Err(ExportError::Layout(
                            "Rounded corners exceed land dimensions. Choose a finer grid",
                        ));
                    }
                    Shape::RoundedRect(lo, hi, radius)
                } else {
                    Shape::Rect(lo, hi)
                }
            }
        })
    }
    pub fn point(self, p: P) -> Result<Point, ExportError> {
        let [x, y] = self.settings().origin_nm;
        Ok(Point::new(self.ticks(p.x, x)?, self.ticks(p.y, y)?))
    }
    pub fn physical(self, p: Point) -> (i64, i64) {
        let [x, y] = self.settings().origin_nm;
        (p.x * self.nm() + x, p.y * self.nm() + y)
    }
    /// Apertures and drill tools are explicit decimal dimensions independent
    /// of coordinate precision. Keep the historical spelling when possible.
    pub(super) fn tool_decimal(self, nm: i64) -> String {
        if nm % self.nm() == 0 {
            return self.decimal(nm / self.nm());
        }
        if self.settings().format.units() == "mm" {
            format!("{:.6}", nm as f64 / 1e6)
        } else {
            format!("{:.8}", nm as f64 / 25_400_000.)
        }
    }
    pub fn decimal(self, n: i64) -> String {
        let d = self.settings().format.digits().1;
        let scale = 10i64.pow(d as u32);
        format!("{}.{:0d$}", n / scale, n % scale)
    }
    pub fn coord(self, p: P, plot: bool) -> Result<String, ExportError> {
        let q = self.point(p)?;
        let r = self.settings();
        let (a, b) = r.format.digits();
        let field = |v: i64| {
            if self.0.is_none() {
                return format!("{v:07}");
            }
            let sign = if v < 0 { "-" } else { "" };
            let width = a + b;
            let mut s = format!("{:0width$}", v.abs());
            match if plot {
                Zeroes::SuppressLeading
            } else {
                r.zeroes
            } {
                Zeroes::Keep => (),
                Zeroes::SuppressLeading => s = v.abs().to_string(),
                Zeroes::SuppressTrailing => {
                    s = if v == 0 {
                        "0".into()
                    } else {
                        s.trim_end_matches('0').into()
                    }
                }
            }
            if plot && r.x2 && v != 0 {
                s.push_str(&"0".repeat(6 - b));
            }
            format!("{sign}{s}")
        };
        Ok(format!("X{}Y{}", field(q.x), field(q.y)))
    }
    pub fn header(self, s: &ProjectState, title: &str) -> String {
        let r = self.settings();
        let (a, b) = r.format.digits();
        let d = if r.x2 { 6 } else { b };
        let u = if a == 4 { "MM" } else { "IN" };
        let mut header = format!("G04 {title}*\n%FSLAX{a}{d}Y{a}{d}*%\n%MO{u}*%\n");
        if r.x2 {
            let side = if title.starts_with("top") {
                "Top"
            } else {
                "Bot"
            };
            let layers = s.pcb.board.layers();
            let function = if let Some(i) = layers.iter().position(|l| l.gerber() == title) {
                format!(
                    "Copper,L{},{}",
                    i + 1,
                    if i == 0 {
                        "Top"
                    } else if i + 1 == layers.len() {
                        "Bot"
                    } else {
                        "Inr"
                    }
                )
            } else if title.ends_with("_mask") {
                format!("Soldermask,{side}")
            } else if title.ends_with("_paste") {
                format!("Paste,{side}")
            } else if title.ends_with("_silkscreen") {
                format!("Legend,{side}")
            } else if title == "board_outline" {
                "Profile,NP".into()
            } else {
                "Other,Mechanical".into()
            };
            let polarity = if title.ends_with("_mask") {
                "Negative"
            } else {
                "Positive"
            };
            header.push_str(&format!(
                "%TF.Part,Single*%\n%TF.FileFunction,{function}*%\n%TF.FilePolarity,{polarity}*%\n"
            ));
        }
        header.push_str("%LPD*%\n");
        header
    }
    pub fn check(self, s: &ProjectState) -> Result<(), ExportError> {
        if !s.pcb.valid_stack() {
            return Err(ExportError::Layout(
                "Invalid stack or drill span. Check foil order and adjacent laser endpoints",
            ));
        }
        let b = &s.pcb.board;
        if b.primitives
            .iter()
            .any(|p| (p.cut() || p.kind == eda_model::primitive::Kind::Pad) && !p.valid())
        {
            return Err(ExportError::Layout(
                "Invalid pad, cutout or slot. Check sizes and points",
            ));
        }
        if b.mounting_holes
            .iter()
            .any(|h| self.size(h.diameter as f64).is_err())
        {
            return Err(ExportError::DrillDiameter);
        }

        let mut contours: Vec<Vec<P>> = Vec::new();
        fn edges(p: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
            p.iter().copied().zip(p.iter().copied().cycle().skip(1))
        }
        for path in std::iter::once(b.outline.clone())
            .chain(b.primitives.iter().filter(|p| p.cut()).map(|p| p.path()))
        {
            let rounded = path
                .into_iter()
                .map(|p| self.point(p.into()))
                .collect::<Result<Vec<_>, _>>()?;
            if !crate::board_shape::valid_outline(&rounded) {
                return Err(ExportError::Layout(
                    "Invalid perimeter or cutout on output grid. Repair or increase precision",
                ));
            }
            let ring = rounded.into_iter().map(P::from).collect::<Vec<_>>();
            for (i, other) in contours.iter().enumerate() {
                use crate::geometry::{inside_polygon, segments_intersect};
                if inside_polygon(ring[0], other) != (i == 0)
                    || inside_polygon(other[0], &ring)
                    || edges(&ring)
                        .any(|(a, b)| edges(other).any(|(c, d)| segments_intersect(a, b, c, d)))
                {
                    return Err(ExportError::Layout(
                        "Outside, nested or touching profile boundaries. Repair or increase precision",
                    ));
                }
            }
            contours.push(ring);
        }
        // Rendering skips unresolved references so the editor can still
        // display a partial board. Never publish that incomplete artwork.
        // Match the placed footprint only, independently of pending ECOs.
        for fp in checked_footprints(s)?.values() {
            let mut ids = BTreeSet::new();
            if !fp.valid_process_geometry()
                || fp
                    .pads
                    .iter()
                    .any(|p| p.drill < 0 || p.drill > 0 && p.layer_mask != 3)
                || fp
                    .details
                    .slots
                    .iter()
                    .any(|t| t.width == t.height || !ids.insert(t.pad))
            {
                return Err(ExportError::Layout(
                    "Invalid footprint hole or slot. Check pad, diameter and slot dimensions",
                ));
            }
        }
        let art = crate::artwork::placed(s);
        for land in crate::geometry::lands(s) {
            let Some((p, r)) = land.drill else { continue };
            let tool = self.ticks(2. * r, 0)?;
            if tool <= 0 {
                return Err(ExportError::DrillDiameter);
            }
            let center = self.point(p)?;
            let (w, h) = match land.shape {
                Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => (b.x - a.x, b.y - a.y),
                Shape::Circle(_, r) | Shape::Capsule(_, _, r) => (2. * r, 2. * r),
            };
            let (mut dx, mut dy) = (0, 0);
            if let Some((_, Shape::Capsule(a, b, _))) =
                art.slots.iter().find(|t| t.0 == land.object_id)
            {
                let (a, b) = (self.point(*a)?, self.point(*b)?);
                if a == b {
                    return Err(ExportError::Layout(
                        "G85 slot endpoints coincide. Choose a finer grid",
                    ));
                }
                dx = 2 * (a.x - center.x).abs().max((b.x - center.x).abs());
                dy = 2 * (a.y - center.y).abs().max((b.y - center.y).abs());
            }
            if self.size(w)? <= tool + dx || self.size(h)? <= tool + dy {
                return Err(ExportError::Layout(
                    "Annular ring vanished. Increase precision or enlarge the land",
                ));
            }
        }
        Ok(())
    }
}

/// Both placement coordinates and fabrication plots require a bijection
/// between the placed lands and their footprint pad UUIDs. Numbers may repeat.
pub(crate) fn checked_footprints(
    s: &ProjectState,
) -> Result<BTreeMap<Id, &eda_model::schematic::Footprint>, ExportError> {
    let library: BTreeMap<_, _> = s.footprints.footprints.iter().map(|f| (f.id, f)).collect();
    let mut used = BTreeMap::new();
    let mut expected = BTreeMap::new();
    let mut components = BTreeMap::new();
    for c in &s.pcb.components {
        let fp = *library.get(&c.footprint_id).ok_or(ExportError::Layout(
            "Missing placed footprint. Restore the PCB library before generating files",
        ))?;
        used.insert(fp.id, fp);
        components.insert(c.id, c.designator.as_str());
        for p in &fp.pads {
            if expected.insert((c.id, p.id), &c.designator).is_some() {
                return Err(ExportError::Variant(format!(
                    "{}: duplicate PCB pad source in footprint",
                    c.designator
                )));
            }
        }
    }
    for p in &s.pcb.pads {
        if expected
            .remove(&(p.component_id, p.footprint_pad_id))
            .is_none()
        {
            let name = components
                .get(&p.component_id)
                .copied()
                .unwrap_or("Unknown component");
            let details = crate::assembly::population(s, eda_model::outputs::Generator::Gerber)
                .map(|v| crate::variants::placement_problems(s, v).join(", "))
                .unwrap_or_default();
            return Err(ExportError::Variant(format!(
                "{name}: Missing or duplicate PCB pad source. Update PCB. {details}"
            )));
        }
    }
    if let Some(name) = expected.values().next() {
        return Err(ExportError::Variant(format!(
            "{name}: PCB pad missing from a placed footprint. Restore its lands before generating files"
        )));
    }
    Ok(used)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_away_from_zero_and_carry_at_every_width() {
        for format in eda_model::outputs::Grid::ALL {
            let cam = Cam(Some(Registration {
                format,
                ..Default::default()
            }));
            let (i, d) = format.digits();
            let step = cam.nm() as f64 * 50. / 127.;
            for sign in [-1., 1.] {
                // 127/2 grid steps is exactly representable in native units.
                assert_eq!(
                    cam.ticks(sign * cam.nm() as f64 * 25., 0).unwrap(),
                    64 * sign as i64
                );
                let width = 10f64.powi((i + d) as i32);
                assert!(cam.ticks(sign * (width - 0.499) * step, 0).is_err());
                assert!(cam.ticks(sign * (width - 0.501) * step, 0).is_ok());
            }
            assert!(cam.size(f64::INFINITY).is_err());
            assert!(cam.size(f64::NAN).is_err());
        }
    }
}
