//! Read the source a second way, using only occurrence identities recorded
//! by the translator. No correspondence by nearest geometry or net name.
use super::*;

#[derive(Clone)]
pub(crate) struct SourceGeometry {
    doc: Node,
    origin: Point,
    routes: Vec<Id>,
    bindings: BTreeMap<Id, (Id, Id, String, Option<Id>)>,
    arcs: Vec<Id>,
    vias: Vec<Id>,
    propagated: BTreeMap<Id, Id>,
    cache: zones::Saved,
    polygons: Vec<eda_model::pcb::Polygon>,
}

fn matches_length(field: &Node, index: usize, native: i64) -> Result<bool> {
    Ok(mm(field.atom(index)?.parse()?)? == native)
}

impl SourceGeometry {
    pub(super) fn new(
        doc: Node,
        origin: Point,
        s: &ProjectState,
        cache: zones::Saved,
        vias: Vec<Id>,
        propagated: BTreeMap<Id, Id>,
    ) -> Self {
        Self {
            doc,
            origin,
            cache,
            polygons: s.pcb.board.pours.polygons.clone(),
            bindings: s
                .pcb
                .pads
                .iter()
                .map(|p| {
                    (
                        p.id,
                        (
                            p.component_id,
                            p.footprint_pad_id,
                            p.number.clone(),
                            p.net_id,
                        ),
                    )
                })
                .collect(),
            routes: s.pcb.tracks.iter().map(|t| t.id).collect(),
            arcs: s
                .pcb
                .board
                .primitives
                .iter()
                .filter(|p| p.routed && p.arc())
                .map(|p| p.id)
                .collect(),
            vias,
            propagated,
        }
    }
    fn world(&self, p: &Node) -> Result<Point> {
        let q = xy(p)?;
        Ok(Point::new(q.x - self.origin.x, q.y - self.origin.y))
    }
    fn placement(
        &self,
        doc: &Node,
        c: &eda_model::BoardComponent,
        lib: &eda_model::Footprint,
    ) -> Result<usize> {
        let at = doc.one("at")?;
        ensure!(
            c.position == self.world(at)?
                && c.bottom == (doc.scalar("layer")? == "B.Cu")
                && c.rotation == placement_angle(at.atom(3).unwrap_or("0"))?,
            "Origin, side or rotation changed"
        );
        let mut lands = lib.pads.iter().collect::<Vec<_>>();
        let mut holes = lib.holes.iter().collect::<Vec<_>>();
        for (index, p) in doc.children("pad").enumerate() {
            let at = p.one("at")?;
            let local = xy(at)?;
            let number = p.atom(1)?;
            if p.atom(2)? == "np_thru_hole" {
                let bore = length(p, "drill")?;
                let i = holes
                    .iter()
                    .position(|h| rotate(h.position, 0, c.bottom) == local && h.diameter == bore)
                    .with_context(|| format!("Hole {} position or drill changed", index + 1))?;
                holes.swap_remove(i);
                continue;
            }
            if p.one("layers")?.items().iter().skip(1).all(|l| matches!(l,Node::Atom(v) if matches!(v.as_str(),"F.Mask"|"B.Mask"|"F.Paste"|"B.Paste"))){continue}
            let mask = p.one("layers")?.items().iter().skip(1).fold(0, |m, n| {
                m | match n {
                    Node::Atom(layer) if layer == "*.Cu" => 3,
                    Node::Atom(layer) if layer == "F.Cu" => {
                        if c.bottom {
                            2
                        } else {
                            1
                        }
                    }
                    Node::Atom(layer) if layer == "B.Cu" => {
                        if c.bottom {
                            1
                        } else {
                            2
                        }
                    }
                    _ => 0,
                }
            });
            let target = placement_angle(at.atom(3).unwrap_or("0"))?;
            let size = p.one("size")?;
            let (width, height) = (mm(size.atom(1)?.parse()?)?, mm(size.atom(2)?.parse()?)?);
            let i = lands
                .iter()
                .position(|land| {
                    land.layer_mask == mask
                        && mask != 0
                        && land.width == width
                        && land.height == height
                        && land.number == number
                        && rotate(land.position, 0, c.bottom) == local
                        && eda_model::Angle::import(land.frame.angle(c.rotation, c.bottom)).ok()
                            == Some(target)
                })
                .with_context(|| {
                    format!(
                        "Pad {number}, site {} · center, foil, size or rotation changed",
                        index + 1
                    )
                })?;
            let land = lands.swap_remove(i);

            if let Some(drill) = p.children("drill").next() {
                if drill.atom(1)? == "oval" {
                    let slot = lib
                        .details
                        .slots
                        .iter()
                        .find(|s| s.pad == land.id)
                        .context("Missing plated slot")?;
                    ensure!(
                        matches_length(drill, 2, slot.width)?
                            && matches_length(drill, 3, slot.height)?,
                        "Pad {number} slot changed"
                    );
                } else {
                    ensure!(
                        matches_length(drill, 1, land.drill)?,
                        "Pad {number} drill changed"
                    );
                }
            } else {
                ensure!(land.drill == 0, "Pad {number} gained a drill");
            }
        }
        ensure!(
            lands.is_empty() && holes.is_empty(),
            "Extra native pad or hole"
        );
        Ok(lib.pads.len())
    }

    fn check(
        &self,
        s: &ProjectState,
        layers: &LayerMapping,
        repair: Option<&Track>,
    ) -> Result<Vec<String>> {
        let board = &s.pcb;
        let foil = |n: &Node| -> Result<Layer> {
            let from = copper_layer(n.scalar("layer")?).context("Missing source foil")?;
            layers
                .rows
                .iter()
                .find(|r| r.copper == Some(from))
                .and_then(|r| r.target)
                .context("Missing foil assignment")
        };
        ensure!(
            board.pads.len() == self.bindings.len()
                && board
                    .pads
                    .iter()
                    .all(|p| self
                        .bindings
                        .get(&p.id)
                        .is_some_and(|(owner, land, number, net)| *owner == p.component_id
                            && *land == p.footprint_pad_id
                            && number == &p.number
                            && *net == p.net_id)),
            "Placed pad or electrical binding changed"
        );
        let mut lands = 0;
        let mut owners = BTreeSet::new();
        for fp in self.doc.children("footprint") {
            let name = property(fp, "Reference")?;
            if let Some(c) = board.components.iter().find(|c| c.designator == name) {
                if fp.children("pad").next().is_none() && !graphic_owner(fp) {
                    continue;
                }
                let lib = s
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == c.footprint_id)
                    .context("Missing land pattern")?;
                lands += self
                    .placement(fp, c, lib)
                    .with_context(|| format!("Check {name}"))?;
                owners.insert(c.id);
            } else if let Ok(p) = fp.one("pad") {
                let point = self.world(fp.one("at")?)?;
                let drill = length(p, "drill")?;
                ensure!(
                    board
                        .board
                        .mounting_holes
                        .iter()
                        .any(|h| h.position == point && h.diameter == drill),
                    "Missing mounting hole {name}"
                );
            }
        }
        ensure!(
            owners.len() == board.components.len(),
            "Missing source placement"
        );
        let mut lines = self.routes.iter();
        let mut arcs = self.arcs.iter();
        for tag in ["segment", "arc"] {
            for (i, n) in self.doc.children(tag).enumerate() {
                let a = self.world(n.one("start")?)?;
                let b = self.world(n.one("end")?)?;
                let size = scalar(n, "width")?;
                let layer = foil(n)?;
                if tag == "segment" {
                    if a == b {
                        continue;
                    } // independently checked sub-grid witness
                    let id = lines.next().context("Missing track identity")?;
                    let t = board
                        .tracks
                        .iter()
                        .find(|t| t.id == *id)
                        .context("Missing track")?;
                    ensure!(
                        t.vertices == [a, b]
                            && t.width_nm == Some(size.nm() as i64)
                            && t.width == size.native()
                            && t.layer == layer,
                        "Track {} · endpoints, width or foil changed",
                        i + 1
                    );
                } else {
                    let id = arcs.next().context("Missing arc identity")?;
                    let p = board
                        .board
                        .primitives
                        .iter()
                        .find(|p| p.id == *id)
                        .context("Missing arc")?;
                    ensure!(
                        p.points.get(1) == Some(&a)
                            && p.points.last() == Some(&b)
                            && p.width_nm == Some(size.nm() as i64)
                            && p.width == size.native()
                            && p.face == zones::face(layer),
                        "Arc {} · endpoints, width or foil changed",
                        i + 1
                    );
                }
            }
        }
        ensure!(
            lines.next().is_none()
                && arcs.next().is_none()
                && board.tracks.len() == self.routes.len() + usize::from(repair.is_some())
                && repair.is_none_or(|t| board.tracks.last() == Some(t)),
            "Unexpected native routes"
        );
        ensure!(
            self.vias.len() == board.via_ids().count()
                && self.vias.len() == self.doc.children("via").count(),
            "Via inventory changed"
        );
        for (id, n) in self.vias.iter().zip(self.doc.children("via")) {
            let v = board
                .vias
                .iter()
                .find(|v| v.id == *id)
                .cloned()
                .or_else(|| {
                    board
                        .board
                        .primitives
                        .iter()
                        .find(|p| p.id == *id && p.kind == eda_model::primitive::Kind::Via)
                        .map(|p| crate::primitive::via_land(p, Some(p.via_mask(&board.board))))
                })
                .context("Missing via")?;
            ensure!(
                if pad_key(n).is_none() {
                    v.net_id == self.propagated.get(id).copied().unwrap_or_default()
                } else {
                    !v.net_id.is_nil()
                },
                "Via {id} assignment changed"
            );
            let span = n.one("layers")?;
            let mask = board.board.span(
                copper_layer(span.atom(1)?).context("Via start")?,
                copper_layer(span.atom(2)?).context("Via end")?,
            );
            let drill = scalar(n, "drill")?;
            let size = scalar(n, "size")?;
            ensure!(
                v.position == self.world(n.one("at")?)?
                    && v.drill == drill.native()
                    && v.diameter == size.native()
                    && v.drill_nm == Some(drill.nm() as i64)
                    && v.diameter_nm == Some(size.nm() as i64)
                    && Some(v.layer_mask) == mask,
                "Via {id} · center, land, bore or span changed"
            );
        }
        let (origin, outline, _, _) = edges::outline(&self.doc)?;
        ensure!(
            origin == self.origin && outline == board.board.outline,
            "Board outline changed"
        );
        ensure!(
            board.board.pours.polygons.len() == self.polygons.len(),
            "Zone inventory changed"
        );
        for zone in &self.polygons {
            let mut expected = zone.clone();
            expected.layer = layers
                .rows
                .iter()
                .find(|r| r.copper == Some(zone.layer))
                .and_then(|r| r.target)
                .context("Missing zone foil")?;
            ensure!(
                board.board.pours.polygons.contains(&expected),
                "{} · zone boundary, settings or foil changed",
                zone.name
            );
        }
        let available = self
            .cache
            .iter()
            .filter(|(_, paths)| !paths.is_empty())
            .count();
        let mut out = vec![
            format!(
                "Partial physical comparison · source origin ({:.6}, {:.6}) mm subtracted, Y reflected. Native grid 2.54 nm. Review rounded curves, cuts, slots, offset and custom land contours in CAM.",
                origin.x as f64 * 0.00000254,
                -origin.y as f64 * 0.00000254
            ),
            format!(
                "{} placements checked by physical reference, side, angle and origin · {lands} pad bindings, centers and angles in package frames, foils, sizes and drills checked",
                owners.len()
            ),
            format!(
                "{} segments and {} arc endpoints, widths and mapped foils checked · {} via centers, diameters, drills and spans checked · {} outer vertices checked",
                self.routes.len(),
                self.arcs.len(),
                self.vias.len(),
                outline.len()
            ),
            format!(
                "{} native polygons · {available} source fill comparisons by polygon and foil, including split zones. {} comparisons unavailable without cached copper. Independently review regenerated copper, teardrops, arc interiors and artwork before manufacture.",
                board.board.pours.polygons.len(),
                self.cache.len() - available
            ),
        ];
        if layers.changed {
            out.push(
                "Inner foil assignments changed · comparison uses the selected destinations."
                    .into(),
            );
        }
        if let Some(t) = repair {
            out.push(format!(
                "Additional repair track {:?} · {:?} · width {} native units. Not source copper.",
                t.vertices, t.layer, t.width
            ));
        }
        Ok(out)
    }
}

impl Conversion {
    pub fn check_geometry(&self, s: &ProjectState, repair: Option<&Track>) -> Result<Vec<String>> {
        let Some(source) = &self.physical else {
            return Ok(vec![]);
        };
        let board = self
            .board_path
            .as_deref()
            .unwrap_or_else(|| Path::new("PCB"));
        source.check(s, &self.layers, repair).map_err(|e| {
            anyhow::anyhow!(
                "{} · {e:#}. Check source geometry before retrying.",
                board.display()
            )
        })
    }

    pub fn refresh_geometry(&mut self, s: &ProjectState, repair: Option<&Track>) -> Result<()> {
        self.geometry = self.check_geometry(s, repair)?;
        if repair.is_some() {
            self.notices.retain(|n| !n.starts_with("DRC_"));
            let findings = crate::checks::drc(s);
            summarize_board(s, self, &findings);
        }
        let Some(source) = &self.physical else {
            return Ok(());
        };
        for note in self.fill_notes.iter() {
            self.notices.remove(note);
            self.notice_sources.remove(note);
        }
        self.fill_notes.clear();
        zones::compare(s, &source.cache, &mut self.fill_notes);
        for note in &self.fill_notes {
            if let Some(board) = &self.board_path {
                self.notice_sources
                    .entry(note.clone())
                    .or_default()
                    .insert(board.clone());
            }
            self.notices.insert(note.clone());
        }
        Ok(())
    }
}
