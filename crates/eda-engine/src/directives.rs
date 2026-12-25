//! Resolve graphical scope after logical sheet occurrences have been expanded.
//! This is a read-only join against compiled islands. Markers never participate
//! in the electrical union-find and cannot connect crossing wires.
pub(crate) mod variables;
use crate::{
    EngineError, bus, channels,
    connectivity::{self, CompiledNet},
    parameters,
};
use eda_model::{
    Component, Id, Point, ProjectState,
    directives::*,
    schematic::{Sheet, TextAnchor},
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Default, Debug, serde::Serialize)]
pub struct Scope {
    pub fields: BTreeMap<Id, String>,
    pub nets: BTreeSet<String>,
    pub parts: BTreeSet<String>,
    pub wires: BTreeSet<Id>,
    pub warning: Option<String>,
    pub targets: Vec<Id>,
}
#[derive(Default, Debug, serde::Serialize)]
pub struct Membership {
    pub scopes: BTreeMap<Id, Scope>,
    pub nets: BTreeMap<String, BTreeSet<String>>,
    pub components: BTreeMap<String, BTreeSet<Id>>,
    pub exclusions: BTreeMap<Id, Exclusions>,
    pub warnings: BTreeSet<String>,
}
fn plus(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}
fn in_box(p: Point, lo: Point, hi: Point) -> bool {
    (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y)
}
fn bounds(s: &ProjectState, c: &Component, source: bool) -> [Point; 4] {
    let mut lo = c.position;
    let mut hi = lo;
    let mut add = |p: Point| {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y)
    };
    if let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) {
        if !source {
            for p in crate::alignment::symbol_body_corners(sym)
                .into_iter()
                .chain(sym.pins.iter().map(|p| p.position))
            {
                add(connectivity::pin_position(c, p))
            }
        } else {
            // KiCad includes artwork stroke, visible pin boxes (without pin
            // lettering), and visible fields. CLI 10.0.6 puts the default
            // pin target and pen margin at exactly 15 mil from the hotspot.
            let mut pad = |p: Point, r: i64| {
                let p = connectivity::pin_position(c, p);
                add(plus(p, Point::new(-r, -r)));
                add(plus(p, Point::new(r, r)));
            };
            for stroke in &sym.artwork {
                for &point in &stroke.vertices {
                    pad(point, stroke.width / 2)
                }
            }
            for pin in sym.pins.iter().filter(|p| !p.hidden) {
                pad(pin.position, 150_000)
            }
            for f in parameters::fields(sym, &c.part_options).filter(|f| !f.hidden) {
                let label = parameters::field_label(
                    sym,
                    f,
                    &c.part_options,
                    (c.rotation, c.mirrored),
                    &c.designator,
                    &c.value,
                );
                if label.text.is_empty() {
                    continue;
                }
                let dim = |a: TextAnchor, w: i64| match a {
                    TextAnchor::Start => [0, w],
                    TextAnchor::Center => [-w / 2, w / 2],
                    TextAnchor::End => [-w, 0],
                };
                let origin = plus(c.position, label.offset);
                for x in dim(
                    label.horizontal,
                    label.font.width * label.text.chars().count() as i64 * 968 / 1000,
                ) {
                    // Stroke extents are 1.375 times the text height plus
                    // 17% leading, verified at 0.5, 1 and 2 mm.
                    for y in dim(label.vertical, label.font.height * 11 * 117 / 800) {
                        add(plus(
                            origin,
                            crate::geometry::rotate(Point::new(x, y), label.angle, false),
                        ))
                    }
                }
            }
        }
    }
    [lo, Point::new(hi.x, lo.y), hi, Point::new(lo.x, hi.y)]
}
fn hit_part(s: &ProjectState, c: &Component, b: &Blanket, source: bool) -> bool {
    let rect = bounds(s, c, source);
    if source {
        rect.iter().any(|&p| b.contains(p))
            || b.vertices.iter().any(|&p| in_box(p, rect[0], rect[2]))
            || edges(&rect).any(|(a, z)| edges(&b.vertices).any(|(x, y)| intersects(a, z, x, y)))
    } else {
        rect.iter().all(|&p| b.contains(p))
            && !b
                .vertices
                .iter()
                .any(|p| p.x > rect[0].x && p.x < rect[2].x && p.y > rect[0].y && p.y < rect[2].y)
            && edges(&rect).all(|(a, z)| whole(b, a, z))
    }
}
fn whole(b: &Blanket, a: Point, z: Point) -> bool {
    if !b.contains(a) || !b.contains(z) {
        return false;
    }
    // Split at vertices on the segment. Reject any proper crossing and test
    // each interval, including a line through a pair of concave vertices.
    let mut pts = vec![a, z];
    for (p, q) in edges(&b.vertices) {
        if on(p, a, z) {
            pts.push(p)
        } else if !on(q, a, z) && !on(a, p, q) && !on(z, p, q) && intersects(p, q, a, z) {
            return false;
        }
    }
    pts.sort_by_key(|p| (p.x, p.y));
    pts.windows(2)
        .all(|w| b.contains(Point::new((w[0].x + w[1].x) / 2, (w[0].y + w[1].y) / 2)))
}
fn exclusions(s: &ProjectState) -> BTreeMap<Id, Exclusions> {
    let mut result = BTreeMap::<Id, Exclusions>::new();
    for page in &s.schematic.sheets {
        for d in &page.directives {
            let Kind::Blanket(b) = &d.kind else { continue };
            if b.collapsed || b.exclude == Exclusions::default() {
                continue;
            }
            for c in s
                .schematic
                .components
                .iter()
                .filter(|c| c.sheet_id == page.id && hit_part(s, c, b, d.source.is_some()))
            {
                let entry = result.entry(c.physical_id()).or_default();
                entry.bom |= b.exclude.bom;
                entry.board |= b.exclude.board;
                entry.dnp |= b.exclude.dnp;
                entry.simulation |= b.exclude.simulation;
            }
        }
    }
    result
}
pub(crate) fn project(s: &mut std::borrow::Cow<'_, ProjectState>) {
    let flags = exclusions(s);
    if flags.is_empty() {
        return;
    }
    for c in &mut s.to_mut().schematic.components {
        if let Some(x) = flags.get(&c.physical_id()) {
            let o = &mut c.part_options;
            o.exclude_from_bom |= x.bom;
            o.schematic_only |= x.board;
            o.dnp |= x.dnp;
            o.exclude_from_sim |= x.simulation;
        }
    }
}
fn identifiers(s: &ProjectState, page: &Sheet) -> impl Iterator<Item = (Id, Point)> {
    s.schematic
        .labels
        .iter()
        .filter(move |l| l.sheet_id == page.id)
        .map(|l| (l.id, l.position))
        .chain(
            page.ports
                .iter()
                .chain(page.symbols.iter().flat_map(|sym| &sym.entries))
                .map(|t| (t.id, t.position)),
        )
}
pub fn targets(s: &ProjectState, sheet: Id, p: Point) -> Vec<(Id, String)> {
    let mut result = vec![];
    let Some(page) = s.schematic.sheets.iter().find(|v| v.id == sheet) else {
        return result;
    };
    for d in &page.directives {
        if let Kind::Blanket(b) = &d.kind
            && b.boundary(p)
        {
            result.push((d.id, d.name().into()))
        }
    }
    for sym in &page.symbols {
        let hi = plus(sym.position, sym.dimensions());
        if in_box(p, sym.position, hi)
            && (p.x == sym.position.x || p.y == sym.position.y || p.x == hi.x || p.y == hi.y)
        {
            result.push((sym.id, "Sheet Symbol".into()))
        }
    }
    for b in &page.buses {
        if !b.entry && bus::hit(b, p) {
            result.push((b.id, "Bus / Harness".into()))
        }
    }
    for w in &s.schematic.wires {
        if w.sheet_id == sheet && w.vertices.windows(2).any(|e| on(p, e[0], e[1])) {
            result.push((
                w.id,
                format!("Wire · {}, {}", w.vertices[0].x, w.vertices[0].y),
            ))
        }
    }
    for (id, a) in identifiers(s, page) {
        if a == p {
            result.push((id, "Label / Port".into()))
        }
    }
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.sheet_id == sheet)
    {
        if let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
            && sym
                .pins
                .iter()
                .any(|pin| connectivity::pin_position(c, pin.position) == p)
        {
            result.push((c.id, format!("Pin · {}", c.designator)))
        }
    }
    result
}
struct Circuit<'a> {
    state: &'a ProjectState,
    nets: Vec<CompiledNet>,
    buses: Vec<bus::Group>,
    sheet: HashMap<Id, Id>,
}
impl Circuit<'_> {
    fn scope(&self, page: &Sheet, d: &Directive) -> (Scope, BTreeSet<Id>) {
        let s = self.state;
        let mut result = Scope::default();
        let mut parts = BTreeSet::new();
        let mut ids = HashSet::new();
        let mut pins = vec![];
        let mut add_part = |c: &Component| {
            result.parts.insert(c.designator.clone());
            if c.part_options.on_board() {
                parts.insert(c.physical_id());
            }
        };
        let mut regions = vec![];
        match &d.kind {
            Kind::Set(p) => {
                let mut hits = targets(s, page.id, p.position);
                if let Some(target) = p.target {
                    hits.retain(|(id, _)| *id == target)
                }
                if hits.is_empty() {
                    result.warning=Some("Unattached directive · snap to a wire, pin, label, bus, sheet symbol or Blanket edge".into())
                }
                for (id, _) in hits {
                    result.targets.push(id);
                    if let Some(region) = page.directives.iter().find(|r| r.id == id) {
                        regions.push(region)
                    } else if let Some(sym) = page.symbols.iter().find(|v| v.id == id) {
                        let mut pending = vec![sym.child];
                        let mut seen = HashSet::new();
                        while let Some(child) = pending.pop() {
                            if !seen.insert(child) {
                                continue;
                            }
                            for c in s
                                .schematic
                                .components
                                .iter()
                                .filter(|c| c.sheet_id == child)
                            {
                                add_part(c)
                            }
                            if let Some(pg) = s.schematic.sheets.iter().find(|v| v.id == child) {
                                pending.extend(pg.symbols.iter().map(|v| v.child))
                            }
                        }
                    } else {
                        ids.insert(id);
                        pins.push((id, p.position))
                    }
                }
            }
            Kind::Blanket(_) => regions.push(d),
        }
        for area in regions {
            let Kind::Blanket(b) = &area.kind else {
                continue;
            };
            if b.collapsed {
                continue;
            }
            let source = area.source.is_some();
            for c in s
                .schematic
                .components
                .iter()
                .filter(|c| c.sheet_id == page.id)
            {
                if hit_part(s, c, b, source) {
                    add_part(c)
                }
            }
            for (id, p) in identifiers(s, page) {
                if b.contains(p) {
                    ids.insert(id);
                }
            }
            for (id, v) in s
                .schematic
                .wires
                .iter()
                .filter(|w| w.sheet_id == page.id)
                .map(|w| (w.id, &w.vertices))
                .chain(
                    page.buses
                        .iter()
                        .filter(|w| !w.entry)
                        .map(|w| (w.id, &w.vertices)),
                )
            {
                if v.first().is_some_and(|&p| b.contains(p))
                    || v.last().is_some_and(|&p| b.contains(p))
                    || v.windows(2).any(|e| {
                        if source {
                            edges(&b.vertices).any(|(a, z)| intersects(a, z, e[0], e[1]))
                        } else {
                            whole(b, e[0], e[1])
                        }
                    })
                {
                    ids.insert(id);
                }
            }
            for pin in self.nets.iter().flat_map(|n| &n.pins) {
                if self.sheet.get(&pin.component_id) == Some(&page.id) && b.contains(pin.position) {
                    pins.push((pin.component_id, pin.position))
                }
            }
        }
        for group in &self.buses {
            if !ids.is_disjoint(&group.drawings) {
                ids.extend(&group.members)
            }
        }
        for n in &self.nets {
            if n.drawing_ids.iter().any(|i| ids.contains(i))
                || n.pins
                    .iter()
                    .any(|pin| pins.contains(&(pin.component_id, pin.position)))
            {
                result.nets.extend(n.names.iter().cloned());
                result.wires.extend(n.drawing_ids.iter().copied())
            }
        }
        (result, parts)
    }
}
pub fn analyze(state: &ProjectState) -> Membership {
    let physical = channels::expanded(state);
    let s = physical.as_ref();
    let context = variables::Context::read(s);
    let mut result = Membership {
        exclusions: exclusions(s),
        ..Default::default()
    };
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board())
    {
        let o = &c.part_options;
        for name in o.source_classes.iter().map(String::as_str).chain(
            o.class_name
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty()),
        ) {
            let value = context.resolve(s, c.sheet_id, Some(c), None, name);
            if value.trim().is_empty() || variables::unresolved(&value) {
                result.warnings.insert(format!(
                    "{} · unresolved component class {name:?}. Resolve in Properties before transfer.",
                    c.designator
                ));
                if value.trim().is_empty() {
                    continue;
                }
            }
            result
                .components
                .entry(value)
                .or_default()
                .insert(c.physical_id());
        }
    }
    if s.schematic.sheets.iter().all(|p| p.directives.is_empty()) {
        return result;
    }
    let circuit = Circuit {
        state: s,
        nets: connectivity::compile_islands(s, true),
        buses: bus::groups(s),
        sheet: s
            .schematic
            .components
            .iter()
            .map(|c| (c.id, c.sheet_id))
            .collect(),
    };
    for page in &s.schematic.sheets {
        for d in &page.directives {
            let (mut scope, parts) = circuit.scope(page, d);
            if let Kind::Set(p) = &d.kind {
                for f in &p.fields {
                    let value = context.resolve(s, page.id, None, Some(&scope), &f.value);
                    scope.fields.insert(f.id, value.clone());
                    if value.trim().is_empty() || variables::unresolved(&value) {
                        result.warnings.insert(format!(
                            "{} · unresolved {} = {:?}. Resolve in Properties before transfer.",
                            page.name, f.name, f.value
                        ));
                        if value.trim().is_empty() {
                            continue;
                        }
                    }
                    match f.key.as_str() {
                        "Net Class" | "Netclass" => result
                            .nets
                            .entry(value)
                            .or_default()
                            .extend(scope.nets.iter().cloned()),
                        "Component Class" if p.style != Marker::Label => {
                            if !scope.targets.iter().any(|id| {
                                page.symbols.iter().any(|v| v.id == *id)
                                    || page.directives.iter().any(|v| v.id == *id)
                            }) {
                                scope.warning = Some(
                                    "Component Class requires a Blanket or Sheet Symbol".into(),
                                );
                            }
                            result.components.entry(value).or_default().extend(&parts);
                        }
                        _ => (),
                    }
                }
            }
            if let Some(message) = &scope.warning {
                result
                    .warnings
                    .insert(format!("{} · {:?} · {message}", page.name, d.origin()));
            }
            result.scopes.insert(d.id, scope);
        }
    }
    result.nets.retain(|_, ids| !ids.is_empty());
    result.components.retain(|_, ids| !ids.is_empty());
    result
}
/// A sheet needs the circuit join for lettering only when its fields contain
/// active expressions. Keep the original text in the model and Properties.
pub fn display_overrides(s: &ProjectState) -> BTreeMap<Id, Directive> {
    let mut membership = None;
    let mut result = BTreeMap::new();
    for d in s.schematic.sheets.iter().flat_map(|p| &p.directives) {
        let Kind::Set(p) = &d.kind else { continue };
        if !p.fields.iter().any(|f| f.value.contains("${")) {
            continue;
        }
        let m = membership.get_or_insert_with(|| analyze(s));
        if let Some(scope) = m.scopes.get(&d.id) {
            let mut copy = d.clone();
            if let Kind::Set(p) = &mut copy.kind {
                for field in &mut p.fields {
                    if let Some(value) = scope.fields.get(&field.id) {
                        field.value.clone_from(value);
                    }
                }
            }
            result.insert(d.id, copy);
        }
    }
    result
}

pub fn attached(page: &Sheet, p: &ParameterSet, id: Id) -> bool {
    p.style != Marker::Label
        && p.target.is_none_or(|t| t == id)
        && page
            .directives
            .iter()
            .any(|a| a.id == id && matches!(&a.kind,Kind::Blanket(b) if b.boundary(p.position)))
}
pub(crate) fn carry(page: &Sheet, ids: &mut HashSet<Id>) {
    for d in &page.directives {
        if let Kind::Set(p) = &d.kind
            && (p.style == Marker::Label && p.target.is_some_and(|i| ids.contains(&i))
                || ids.iter().any(|&id| attached(page, p, id)))
        {
            ids.insert(d.id);
        }
    }
}
pub fn orient(p: &mut ParameterSet, angle: u16, mirror: bool) {
    let rotate = |a: u16| ((if mirror { 540 - a } else { a }) + angle) % 360;
    p.rotation = ((if mirror { 360 - p.rotation } else { p.rotation }) + angle) % 360;
    p.caption_offset = crate::geometry::rotate(p.caption_offset, angle, mirror);
    for f in &mut p.fields {
        f.offset = crate::geometry::rotate(f.offset, angle, mirror);
        f.rotation = rotate(f.rotation);
    }
}
fn conflict(msg: &str) -> EngineError {
    EngineError::Signal(msg.into())
}
/// Evaluate against the final transformed geometry, including the rest of the
/// block. Pasted owners have already been remapped. A missing owner cannot
/// silently turn a native, single-target marker into a multi-target one.
pub(crate) fn reattach(s: &mut ProjectState, sheet: Id, changed: &[Id]) -> Result<(), EngineError> {
    let page = s
        .schematic
        .sheets
        .iter()
        .position(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?;
    if s.schematic.sheets[page].directives.is_empty() {
        return Ok(());
    }
    let moved: HashSet<_> = changed.iter().copied().collect();
    let mut updates = vec![];
    for (index, original) in s.schematic.sheets[page].directives.iter().enumerate() {
        if !moved.contains(&original.id) {
            continue;
        }
        let mut d = original.clone();
        let Kind::Set(p) = &mut d.kind else { continue };
        if p.style == Marker::Label {
            if !p.target.is_some_and(|i| moved.contains(&i)) {
                return Err(conflict(
                    "Include the electrical label when moving or copying its parameters",
                ));
            }
            continue;
        }
        if d.source.is_some() && p.target.is_none() {
            continue;
        }
        if !p.target.is_some_and(|i| moved.contains(&i)) {
            let hits = targets(s, sheet, p.position);
            match hits.as_slice() {
                [] => p.target = None,
                [(id, _)] => p.target = Some(*id),
                _ => {
                    return Err(conflict(
                        "Several attachment targets. Include the owner in the selection or place on one target and drag the Parameter Set separately.",
                    ));
                }
            }
        }
        check_target(s, &d)?;
        updates.push((index, d));
    }
    for (index, d) in updates {
        s.schematic.sheets[page].directives[index] = d;
    }
    Ok(())
}
pub fn check_target(s: &ProjectState, d: &Directive) -> Result<(), EngineError> {
    let Kind::Set(p) = &d.kind else { return Ok(()) };
    if d.source.is_some() || p.fields.is_empty() {
        return Ok(());
    }
    let hits = targets(s, d.sheet_id, p.position);
    if p.target.is_none() && hits.len() > 1 {
        return Err(conflict("Choose an attachment in Properties"));
    }
    let Some((_, role)) = hits
        .iter()
        .find(|(id, _)| p.target.is_none_or(|t| *id == t))
    else {
        return Err(conflict(
            "Snap the class directive to a target or Blanket edge",
        ));
    };
    for f in &p.fields {
        if f.value.trim().is_empty() {
            return Err(conflict("Enter a class name"));
        }
        if f.key == "Component Class"
            && !matches!(
                role.as_str(),
                "Sheet Symbol" | "KiCad rule area" | "Blanket"
            )
        {
            return Err(conflict(
                "Attach Component Class to a Blanket edge or sheet symbol",
            ));
        }
        if f.key == "Net Class" && role == "Sheet Symbol" {
            return Err(conflict("Attach Net Class to a signal or Blanket edge"));
        }
    }
    Ok(())
}
/// Transfer a marker along the same edge. An unrepresentable lattice
/// intersection is a failed edit, never a silently disconnected directive.
fn transfer(old: &Blanket, new: &Blanket, p: Point) -> Result<Point, EngineError> {
    let invalid = || {
        conflict(
            "Cannot preserve directive attachment. Move the marker before reshaping this edge.",
        )
    };
    let (index, (a, b)) = edges(&old.vertices)
        .enumerate()
        .find(|(_, (a, b))| on(p, *a, *b))
        .ok_or_else(invalid)?;
    let (c, d) = edges(&new.vertices).nth(index).ok_or_else(invalid)?;
    let (u, v) = if a.x != b.x {
        (p.x - a.x, b.x - a.x)
    } else {
        (p.y - a.y, b.y - a.y)
    };
    let interpolate = |x: i64, y: i64| x + ((y - x) as f64 * u as f64 / v as f64).round() as i64;
    let at = Point::new(interpolate(c.x, d.x), interpolate(c.y, d.y));
    if !on(at, c, d) {
        return Err(invalid());
    }
    Ok(at)
}
pub(crate) fn edit(s: &mut ProjectState, mut d: Directive) -> Result<Vec<Id>, EngineError> {
    let insert = d.id.is_nil();
    if insert {
        if d.source.is_some() || matches!(&d.kind,Kind::Set(p) if p.style==Marker::Label) {
            return Err(conflict("Only import creates source directives"));
        }
        d.id = Id::new_v4();
    }
    if d.source.is_none()
        && matches!(&d.kind,Kind::Blanket(b) if b.exclude != Exclusions::default())
    {
        return Err(conflict(
            "Only an imported KiCad rule area can change participation flags",
        ));
    }
    if !d.valid() {
        return Err(conflict(
            "Check geometry. Blanket edges cannot intersect or overlap.",
        ));
    }
    let page = s
        .schematic
        .sheets
        .iter()
        .find(|v| v.id == d.sheet_id)
        .ok_or(EngineError::UnknownId)?;
    let mut changed = vec![d.id];
    let mut updated = page.directives.clone();
    if !insert {
        let index = updated
            .iter()
            .position(|x| x.id == d.id)
            .ok_or(EngineError::UnknownId)?;
        let old = &page.directives[index];
        if old.source != d.source
            || old.locked
                && (Directive {
                    locked: true,
                    ..d.clone()
                }) != *old
        {
            return Err(conflict("Unlock this directive in Properties first"));
        }
        match (&old.kind, &d.kind) {
            (Kind::Blanket(a), Kind::Blanket(b)) if a.vertices != b.vertices => {
                for marker in &mut updated {
                    if let Kind::Set(p) = &mut marker.kind
                        && attached(page, p, d.id)
                    {
                        let at = transfer(a, b, p.position)?;
                        if at != p.position {
                            if marker.locked
                                || page
                                    .directives
                                    .iter()
                                    .any(|x| x.id != d.id && attached(page, p, x.id))
                            {
                                return Err(conflict(
                                    "Resolve locked or shared attachments before changing this Blanket",
                                ));
                            }
                            if p.target.is_none()
                                && page.directives.iter().any(|x| {
                                    x.id != d.id
                                        && matches!(&x.kind,Kind::Blanket(bb) if bb.boundary(at))
                                })
                            {
                                return Err(conflict(
                                    "Move would transfer a directive to another area",
                                ));
                            }
                            p.position = at;
                            changed.push(marker.id);
                        }
                    }
                }
            }
            (Kind::Blanket(_), Kind::Blanket(_)) => (),
            (Kind::Set(a), Kind::Set(b)) => {
                if (a.style == Marker::Label || b.style == Marker::Label)
                    && (a.style != b.style || a.target != b.target || a.position != b.position)
                {
                    return Err(conflict(
                        "Move the electrical label to relocate its parameters",
                    ));
                }
                for f in a.fields.iter().filter(|f| f.locked) {
                    if !b.fields.iter().any(|x| {
                        x.id == f.id
                            && eda_model::schematic::SymbolField {
                                locked: true,
                                ..x.clone()
                            } == *f
                    }) {
                        return Err(conflict("Unlock the parameter first"));
                    }
                }
            }
            _ => return Err(EngineError::InvalidGeometry),
        }
        updated[index] = d.clone();
    } else {
        updated.push(d.clone());
    }
    check_target(s, &d)?;
    s.schematic
        .sheets
        .iter_mut()
        .find(|p| p.id == d.sheet_id)
        .unwrap()
        .directives = updated;
    Ok(changed)
}
pub(crate) fn sync_labels(s: &mut eda_model::Schematic) {
    for page in &mut s.sheets {
        page.directives.retain_mut(|d| {
            if let Kind::Set(p) = &mut d.kind
                && p.style == Marker::Label
            {
                let Some(at) = s
                    .labels
                    .iter()
                    .filter(|l| l.sheet_id == page.id)
                    .map(|l| (l.id, l.position))
                    .chain(page.ports.iter().map(|t| (t.id, t.position)))
                    .find_map(|(i, x)| (Some(i) == p.target).then_some(x))
                else {
                    return false;
                };
                p.position = at;
            }
            true
        });
    }
}
/// Sheet-space marker and lettering shared by the editor and publishing.
pub fn marker(p: &ParameterSet) -> Vec<Point> {
    let (x, y, l) = match p.style {
        Marker::Label => return vec![],
        Marker::Diamond => (400000, 200000, p.length),
        Marker::Rectangle => (320000, 160000, 0),
        Marker::Round => (200000, 200000, 0),
        Marker::Dot => (120000, 120000, 0),
        Marker::Small => (230000, 185000, p.length),
        Marker::Large => (420000, 330000, p.length),
    };
    let map = |x, y| {
        plus(
            p.position,
            crate::geometry::rotate(Point::new(x, y - l), p.rotation, false),
        )
    };
    match p.style {
        Marker::Round | Marker::Dot => (0..24)
            .map(|i| {
                let (a, b) = (i as f64 * std::f64::consts::TAU / 24.).sin_cos();
                map((x as f64 * a) as i64, (y as f64 * b) as i64)
            })
            .collect(),
        Marker::Rectangle => vec![map(-x, y), map(x, y), map(x, -y), map(-x, -y)],
        _ => vec![map(0, y), map(x, 0), map(0, -y), map(-x, 0)],
    }
}
pub fn labels(p: &ParameterSet, color: [u8; 3]) -> Vec<(Option<usize>, parameters::Label)> {
    let mut result = vec![];
    if !p.hidden && !p.caption.is_empty() {
        result.push((
            None,
            parameters::Label {
                text: p.caption.clone(),
                offset: p.caption_offset,
                angle: 0,
                horizontal: TextAnchor::Start,
                vertical: TextAnchor::Center,
                font: eda_model::schematic::Lettering {
                    color: Some(color),
                    ..Default::default()
                },
            },
        ))
    }
    for (i, f) in p.fields.iter().enumerate().filter(|(_, f)| !f.hidden) {
        let mut font = f.font.clone();
        font.color = Some(font.color.unwrap_or(color));
        result.push((
            Some(i),
            parameters::Label {
                text: if f.show_name {
                    format!("{}: {}", f.name, f.value)
                } else {
                    f.value.clone()
                },
                offset: f.offset,
                angle: f.rotation,
                horizontal: f.horizontal,
                vertical: f.vertical,
                font,
            },
        ))
    }
    result
}
