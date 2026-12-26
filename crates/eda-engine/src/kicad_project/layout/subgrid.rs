//! A KiCad route can contain a nonzero link shorter than one native unit.
//! Preserve only redundant links whose two validated neighbours already
//! meet. Source comparisons here are exact integer nanometres.
use super::*;
use crate::{
    geometry::{self, Shape},
    pours,
};
use std::collections::HashMap;

pub(super) fn nm(raw: &str) -> Result<i64> {
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let frac = frac.trim_end_matches('0');
    ensure!(
        !whole.is_empty()
            && whole
                .bytes()
                .chain(frac.bytes())
                .all(|b| b.is_ascii_digit())
            && frac.len() <= 6,
        "Expected KiCad nanometre precision"
    );
    let value = format!("{whole}{frac:0<6}").parse::<i64>()?;
    Ok(if raw.starts_with('-') { -value } else { value })
}
pub(super) fn source(n: &Node, tag: &str) -> Result<[i64; 2]> {
    let p = n.one(tag)?;
    Ok([nm(p.atom(1)?)?, nm(p.atom(2)?)?])
}

pub(super) struct Join<'a> {
    node: &'a Node,
    id: Id,
    at: Point,
    net: Id,
    layer: Layer,
    width: i64,
    ends: [[i64; 2]; 2],
    covered: [bool; 2],
    witnesses: [Id; 2],
}
#[derive(Default)]
pub(super) struct Joins<'a>(HashMap<(Point, u64), Join<'a>>);
impl<'a> Joins<'a> {
    pub(super) fn add(
        &mut self,
        node: &'a Node,
        at: Point,
        net: Id,
        layer: Layer,
        width: i64,
    ) -> Result<()> {
        standalone::validate_route(node, "segment")?;
        let ends = [source(node, "start")?, source(node, "end")?];
        ensure!(ends[0] != ends[1], "Zero-length track");
        ensure!(
            !copper_locked(node)? && node.children("tstamp").next().is_none(),
            "Cannot normalize a locked or legacy sub-grid track"
        );
        let id = node.scalar("uuid")?.parse::<Id>()?;
        ensure!(!id.is_nil(), "Missing sub-grid track identity");
        let join = Join {
            node,
            id,
            at,
            net,
            layer,
            width,
            ends,
            covered: [false; 2],
            witnesses: [Id::nil(); 2],
        };
        ensure!(
            self.0.insert((at, layer.bit()), join).is_none(),
            "Ambiguous sub-grid copper junction"
        );
        Ok(())
    }

    // Call only for tracks already accepted by the native geometry checks.
    pub(super) fn witness(
        &mut self,
        node: &Node,
        layer: Layer,
        requested: [Point; 2],
        actual: [Point; 2],
        native: Id,
    ) -> Result<()> {
        for ((tag, at), cap) in ["start", "end"].into_iter().zip(requested).zip(actual) {
            let Some(join) = self.0.get_mut(&(at, layer.bit())) else {
                continue;
            };
            standalone::validate_route(node, node.atom(0)?)?;
            ensure!(
                node.scalar("net")? == join.node.scalar("net")?
                    && node.scalar("layer")? == join.node.scalar("layer")?
                    && nm(node.scalar("width")?)? == nm(join.node.scalar("width")?)?,
                "Mismatched route at sub-grid junction"
            );
            let end = source(node, tag)?;
            let i = join
                .ends
                .iter()
                .position(|p| *p == end)
                .context("Sub-grid track lacks an exact source join")?;
            ensure!(!join.covered[i], "Ambiguous sub-grid track witness");
            // A native arc's sampled final vertex can differ from its
            // requested endpoint. Check the actual round cap, including the
            // source segment's entire centerline before grid rounding.
            let dx = cap.x.abs_diff(at.x);
            let dy = cap.y.abs_diff(at.y);
            ensure!(
                dx <= 2
                    && dy <= 2
                    && (dx as f64).hypot(dy as f64) + std::f64::consts::FRAC_1_SQRT_2
                        <= join.width as f64 / 2.,
                "Native route does not cover sub-grid track"
            );
            join.covered[i] = true;
            join.witnesses[i] = native;
        }
        Ok(())
    }
    pub(super) fn witnesses(&self, id: Id) -> Result<Vec<Id>> {
        Ok(self
            .0
            .values()
            .find(|j| j.id == id)
            .context("Missing normalized tuning member")?
            .witnesses
            .to_vec())
    }
    pub(super) fn review(
        &self,
        doc: &Node,
        report: &mut Conversion,
        normalized: &BTreeSet<Id>,
    ) -> Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        // Include references (e.g. group membership), duplicate identifiers
        // and rewritten UUID spellings in the identity check.
        let mut uses = HashMap::new();
        let mut todo = vec![doc];
        while let Some(n) = todo.pop() {
            match n {
                Node::List(items) => todo.extend(items),
                Node::Atom(s) | Node::QuotedNet(s) => {
                    if let Ok(id) = s.parse::<Id>() {
                        *uses.entry(id).or_insert(0usize) += 1;
                    }
                }
            }
        }
        for join in self.0.values() {
            ensure!(
                uses.get(&join.id) == Some(&(1 + usize::from(normalized.contains(&join.id)))),
                "Duplicate or referenced sub-grid track {}",
                join.id
            );
            ensure!(
                join.covered == [true; 2],
                "Uncovered sub-grid track {}",
                join.id
            );
            let [[x, y], [u, v]] = join.ends;
            report.notices.insert(format!("Normalized sub-grid track {} on {} from ({x}, {y}) to ({u}, {v}) nm. Both ends round to one point covered by the two retained routes. No separate segment created.",join.id,join.node.scalar("layer")?));
        }
        Ok(())
    }
    pub(super) fn check_contacts(&self, state: &ProjectState) -> Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let copper = geometry::copper(state);
        let fill = pours::fill(state);
        let artwork = crate::artwork::placed(state);
        for join in self.0.values() {
            let bit = join.layer.bit();
            let cap = Shape::Circle(join.at.into(), join.width as f64 / 2.);
            let conflict = copper.iter().any(|c| {
                c.layers & bit != 0
                    && c.net_id != Some(join.net)
                    && geometry::separation(cap, c.shape) <= 0.
            }) || fill
                .iter()
                .any(|f| f.bit == bit && f.net != join.net && pours::touches(cap, &f.outline()))
                || artwork.regions.iter().any(|r| {
                    if r.legend || r.bit != bit || r.net == Some(join.net) || r.points.is_empty() {
                        return false;
                    }
                    let points: Vec<_> = r.points.iter().copied().map(Into::into).collect();
                    (r.filled && geometry::inside_polygon(join.at.into(), &points))
                        || points
                            .iter()
                            .zip(points.iter().cycle().skip(1))
                            .take(if r.filled {
                                points.len()
                            } else {
                                points.len() - 1
                            })
                            .any(|(&a, &b)| {
                                geometry::separation(cap, Shape::Capsule(a, b, r.width as f64 / 2.))
                                    <= 0.
                            })
                });
            ensure!(!conflict, "Foreign copper at sub-grid track {}", join.id);
        }
        Ok(())
    }
}

pub(super) fn covered_dot(n: &Node, doc: &Node, report: &mut Conversion) -> Result<bool> {
    let [x, y] = source(n, "start")?;
    if [x, y] != source(n, "end")? {
        return Ok(false);
    }
    standalone::validate_route(n, "segment")?;
    ensure!(
        !copper_locked(n)?
            && n.children("uuid").next().is_none()
            && n.children("tstamp").next().is_none(),
        "Referenced or locked zero-length track"
    );
    for other in doc.children("segment") {
        if n.scalar("net")? != other.scalar("net")?
            || n.scalar("layer")? != other.scalar("layer")?
            || nm(n.scalar("width")?)? != nm(other.scalar("width")?)?
        {
            continue;
        }
        let [a, b] = source(other, "start")?;
        let [c, d] = source(other, "end")?;
        if [a, b] != [c, d]
            && (a.min(c)..=a.max(c)).contains(&x)
            && (b.min(d)..=b.max(d)).contains(&y)
            && (i128::from(c) - i128::from(a)) * (i128::from(y) - i128::from(b))
                == (i128::from(d) - i128::from(b)) * (i128::from(x) - i128::from(a))
        {
            standalone::validate_route(other, "segment")?;
            report.notices.insert(format!("Normalized zero-length track at ({x}, {y}) nm on {} net {}. Same-width retained segment covers its copper. Review the source dangling end.",n.scalar("layer")?,n.scalar("net")?));
            return Ok(true);
        }
    }
    bail!("Uncovered zero-length track at ({x}, {y}) nm. Repair and retry.")
}
