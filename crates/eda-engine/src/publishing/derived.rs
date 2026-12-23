//! A child keeps its own page position. Its source marker is in board coordinates.
use super::*;
use board::Board;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Projection {
    #[serde(skip_serializing_if = "unlabeled")]
    pub label: u32,
    pub circle: bool,
    pub vertical: bool,
    pub reverse: bool,
    pub source: Option<Kind>,
    /// Origin of the picked board-relative offset, in physical X and downwards Y.
    pub reference: Option<XY>,
}
fn unlabeled(label: &u32) -> bool {
    *label == 0
}
impl Projection {
    /// The cut and its tails extend this far past the board or the cut axis.
    pub const CUT_REACH: f64 = 4.;
    pub fn identifier(self) -> String {
        let mut n = self.label;
        let mut name = String::new();
        while n > 0 {
            n -= 1;
            name.insert(0, (b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        name
    }
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Object {
    pub fn accepts_parent(&self, parent: Kind) -> bool {
        match self.kind {
            Kind::Section => parent == Kind::Assembly,
            Kind::Detail => matches!(parent, Kind::Assembly | Kind::Fabrication | Kind::Drill),
            _ => false,
        }
    }
    pub fn center(&self) -> XY {
        std::array::from_fn(|i| self.at[i] + self.size[i] / 2.)
    }
    pub fn source_scale(&self, s: &ProjectState) -> Option<f64> {
        Some(views::placement(Board::new(s, self.bottom).ok()?, self).1)
    }
    pub fn source_extent(&self, s: &ProjectState) -> Option<[XY; 2]> {
        let b = Board::new(s, self.bottom).ok()?;
        let (a, z) = views::placement(b, self);
        Some([a, [a[0] + z * b.size[0], a[1] + z * b.size[1]]])
    }
    pub fn locate(&mut self, s: &ProjectState, v: &Object, at: XY) -> Result<()> {
        ensure!(
            self.accepts_parent(v.kind),
            "Select a compatible source view"
        );
        let z = v.source_scale(s).context("No board outline")?;
        let c = v.center();
        self.focus = [
            (at[0] - c[0]) / z * if v.bottom { -1. } else { 1. },
            (at[1] - c[1]) / z,
        ];
        let board = Board::new(s, false)?;
        self.projection.reference = Some(std::array::from_fn(|i| {
            board.origin[i] + board.size[i] / 2.
        }));
        self.view = Some(v.id);
        self.projection.source = Some(v.kind);
        self.bottom = v.bottom;
        self.film = v.film;
        Ok(())
    }
    pub(super) fn offset(&self, b: Board) -> XY {
        if let Some(reference) = self.projection.reference {
            std::array::from_fn(|i| self.focus[i] + (reference[i] - (b.origin[i] + b.size[i] / 2.)))
        } else {
            self.focus
        }
    }
    pub fn marker(&self, s: &ProjectState, v: &Object) -> Option<XY> {
        let c = v.center();
        let z = v.source_scale(s)?;
        let offset = self.offset(Board::new(s, false).ok()?);
        Some([
            c[0] + offset[0] * z * if v.bottom { -1. } else { 1. },
            c[1] + offset[1] * z,
        ])
    }
}
impl DrawingSheet {
    pub fn has_section(&self, parent: Id) -> bool {
        self.items
            .iter()
            .any(|o| o.kind == Kind::Section && o.view == Some(parent))
    }
    pub fn next_label(&self) -> u32 {
        let used: std::collections::HashSet<_> =
            self.items.iter().map(|o| o.projection.label).collect();
        (1..).find(|v| !used.contains(v)).unwrap()
    }
    pub fn sync_projections(&mut self) {
        if !self
            .items
            .iter()
            .any(|o| o.view.is_some() && matches!(o.kind, Kind::Detail | Kind::Section))
        {
            return;
        }
        let parents: std::collections::HashMap<_, _> = self
            .items
            .iter()
            .filter(|o| o.kind.planar())
            .map(|o| (o.id, (o.kind, o.bottom, o.film)))
            .collect();
        for o in &mut self.items {
            if let Some(&(kind, bottom, film)) = o.view.and_then(|id| parents.get(&id))
                && o.accepts_parent(kind)
            {
                o.bottom = bottom;
                o.film = film;
                o.projection.source = Some(kind);
            }
        }
    }
}
pub(super) fn draw(
    page: &mut Page,
    s: &ProjectState,
    o: &Object,
    sh: &DrawingSheet,
    floating: bool,
) -> Result<()> {
    let start = page.svg.len();
    let v = sh
        .items
        .iter()
        .find(|v| Some(v.id) == o.view && o.accepts_parent(v.kind))
        .context("Source view missing. Select a compatible parent in Properties.")?;
    let focus = o.marker(s, v).context("Missing target")?;
    let [a, b] = v.source_extent(s).context("Missing parent outline")?;
    let color = "#275984";
    let label = o.projection.identifier();
    let on_sheet =
        |pt: XY, margin: f64| (0..2).all(|i| pt[i] >= margin && pt[i] + margin <= sh.size[i]);
    if o.kind == Kind::Section {
        let i = usize::from(!o.projection.vertical);
        let mut ends = [a, b];
        for (k, pt) in ends.iter_mut().enumerate() {
            pt[i] = focus[i];
            pt[1 - i] += if k == 0 {
                -Projection::CUT_REACH
            } else {
                Projection::CUT_REACH
            };
            let sign = if o.projection.reverse { -1. } else { 1. };
            let mut tail = *pt;
            tail[i] += sign * Projection::CUT_REACH;
            ensure!(
                on_sheet(*pt, 1.) && on_sheet(tail, 0.13),
                "Section marker outside paper"
            );
            if !label.is_empty() {
                let mut at = tail;
                at[0] += if i == 0 && sign < 0. {
                    -1. - 2. * label.len() as f64
                } else {
                    1.
                };
                at[1] += 1.;
                ensure!(on_sheet(at, 2.), "Section label outside paper");
                page.text(at, &label, 2.6, color);
            }
            page.line(*pt, tail, color, 0.25);
            for wing in [-0.8, 0.8] {
                let mut p = *pt;
                p[i] += sign * 1.6;
                p[1 - i] += wing;
                page.line(*pt, p, color, 0.25);
            }
        }
        page.line(ends[0], ends[1], color, 0.22);
        if floating {
            page.svg.truncate(start);
        }
        return views::draw(page, s, o, &mut Default::default(), false);
    }
    ensure!(
        (0..2).all(|i| focus[i] >= a[i] && focus[i] <= b[i]),
        "Detail center outside source"
    );
    let board = Board::new(s, false)?;
    let offset = o.offset(board);
    let [x, y] = [0, 1].map(|i| (board.origin[i] + board.size[i] / 2. + offset[i]) / MM);
    let outline = s
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(Into::into)
        .collect::<Vec<_>>();
    ensure!(
        crate::geometry::inside_polygon(crate::geometry::P { x, y: -y }, &outline),
        "Detail center outside board outline"
    );
    let factor = o.source_scale(s).unwrap() / v.source_scale(s).unwrap();
    let [w, h] = o.size;
    let [cx, cy] = o.center();
    let [fx, fy] = focus;
    let id = o.id.simple();
    let [x, y] = o.at;
    for sign in [-1., 1.] {
        ensure!(
            on_sheet(
                [fx + sign * w / 2. / factor, fy + sign * h / 2. / factor],
                0.11
            ),
            "Detail marker outside paper"
        );
    }
    if !label.is_empty() {
        let label_at = [fx + w / 2. / factor + 1., fy + 1.];
        ensure!(on_sheet(label_at, 2.), "Detail label outside paper");
        page.text(label_at, &label, 2.6, color);
    }
    let shape = if o.projection.circle {
        page.circle(focus, w / 2. / factor, color, "none");
        format!(r#"<circle cx="{cx}" cy="{cy}" r="{}"/>"#, w / 2.)
    } else {
        page.rect(
            [fx - w / 2. / factor, fy - h / 2. / factor],
            [w / factor, h / factor],
            color,
            "none",
        );
        format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}"/>"#)
    };
    let (dx, dy) = (cx - fx, cy - fy);
    let extent = if o.projection.circle {
        2. * dx.hypot(dy) / w
    } else {
        (2. * dx.abs() / w).max(2. * dy.abs() / h)
    };
    if extent > 1. + 1. / factor {
        page.line(
            [fx + dx / extent / factor, fy + dy / extent / factor],
            [cx - dx / extent, cy - dy / extent],
            color,
            0.18,
        );
    }
    if floating {
        page.svg.truncate(start);
    }
    // Reuse the entire parent representation including its layer and caption choices.
    write!(
        page.svg,
        r#"<defs><clipPath id="detail{id}">{shape}</clipPath></defs><g clip-path="url(#detail{id})"><g transform="translate({cx} {cy}) scale({factor}) translate({} {})">"#,
        -fx, -fy
    )?;
    let n = page.captions.len();
    views::draw(page, s, v, &mut Default::default(), false)?;
    page.captions.truncate(n);
    page.svg.push_str("</g></g>");
    if o.projection.circle {
        page.circle([cx, cy], w / 2., color, "none");
    } else {
        page.rect(o.at, o.size, color, "none");
    }
    Ok(())
}
